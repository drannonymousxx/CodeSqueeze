use cs_storage::Result;
use cs_storage::retrieval::{ContextIndex, IndexedFile};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use super::checkpoint;

/// Ranking feature weights. The default profile is versioned independently of the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weights {
    pub lexical: u16,
    pub exact_symbol: u16,
    pub reference: u16,
    pub dependency: u16,
    pub current_change: u16,
    pub recent_revision: u16,
    pub co_change: u16,
    pub related_test: u16,
    pub generated_penalty: u16,
    pub large_file_penalty: u16,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            lexical: 12,
            exact_symbol: 60,
            reference: 16,
            dependency: 14,
            current_change: 7,
            recent_revision: 4,
            co_change: 3,
            related_test: 8,
            generated_penalty: 25,
            large_file_penalty: 8,
        }
    }
}

/// Ranking profile used in reports and continuation verification.
pub const RANKING_VERSION: u8 = 2;

/// Evidence available for a file. Counts describe the bounded candidate search.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Signals {
    pub lexical_terms: u8,
    pub exact_symbols: u8,
    pub references: u8,
    pub dependency: bool,
    pub current_change: bool,
    pub recent_revision: bool,
    pub co_changes: u8,
    pub related_test: bool,
    pub generated: bool,
    pub large_file: bool,
}

impl Signals {
    fn score(&self, w: Weights) -> i32 {
        let weighted = |weight: u16, value: u8| i32::from(value) * i32::from(weight);
        weighted(w.lexical, self.lexical_terms)
            + weighted(w.exact_symbol, self.exact_symbols)
            + weighted(w.reference, self.references)
            + weighted(w.dependency, self.dependency.into())
            + weighted(w.current_change, self.current_change.into())
            + weighted(w.recent_revision, self.recent_revision.into())
            + weighted(w.co_change, self.co_changes.min(4))
            + weighted(w.related_test, self.related_test.into())
            - weighted(w.generated_penalty, self.generated.into())
            - weighted(w.large_file_penalty, self.large_file.into())
    }
}

pub(super) struct Candidate {
    pub path: String,
    pub file: IndexedFile,
    pub signals: Signals,
    pub score: i32,
}

const MAX_SEEDS: usize = 24;
pub(super) const MAX_CANDIDATES: usize = 48;
const MAX_TERM_HITS: usize = 16;
const LINK_LIMIT: usize = 8;

fn related(index: &ContextIndex<'_>, path: &str, target: &str) -> Result<bool> {
    for fact in index
        .file(path)?
        .into_iter()
        .flat_map(|file| file.facts)
        .filter(|f| f.kind == "import")
        .take(LINK_LIMIT)
    {
        let candidates = cs_graph::candidates(path, &fact.name);
        if candidates.iter().any(|p| p == target) {
            for possible in candidates {
                if possible != path && index.contains(&possible)? {
                    if possible == target {
                        return Ok(true);
                    }
                    break;
                }
            }
        }
    }
    Ok(false)
}

pub(super) fn candidates(
    index: &ContextIndex<'_>,
    terms: &[String],
    weights: Weights,
    git: Option<&cs_git::Snapshot>,
    cancel: &AtomicBool,
) -> Result<(Vec<Candidate>, bool)> {
    let mut hits = BTreeMap::<String, Signals>::new();
    let mut limited = false;
    for term in terms {
        checkpoint(cancel)?;
        let lexical = index.lexical(term)?;
        let named = index.named(term)?;
        limited |= lexical.len() > MAX_TERM_HITS || named.len() > MAX_TERM_HITS;
        for path in lexical.into_iter().take(MAX_TERM_HITS) {
            hits.entry(path).or_default().lexical_terms += 1;
        }
        for (path, definition) in named.into_iter().take(MAX_TERM_HITS) {
            let signal = hits.entry(path).or_default();
            if definition {
                signal.exact_symbols += 1;
            } else {
                signal.references += 1;
            }
        }
    }
    let mut seeds: Vec<_> = hits.into_iter().collect();
    sort_signals(&mut seeds, weights);
    limited |= seeds.len() > MAX_SEEDS;
    seeds.truncate(MAX_SEEDS);
    let mut hits: BTreeMap<_, _> = seeds.iter().cloned().collect();
    for (path, _) in seeds.iter().take(6) {
        checkpoint(cancel)?;
        if let Some(file) = index.file(path)? {
            let mut imports = file.facts.iter().filter(|f| f.kind == "import");
            for import in imports.by_ref().take(LINK_LIMIT) {
                for key in cs_graph::candidates(path, &import.name) {
                    if key != *path && index.contains(&key)? {
                        hits.entry(key).or_default().dependency = true;
                        break;
                    }
                }
            }
            limited |= imports.next().is_some();
        }
        // Importers can mention the module stem without mentioning the task symbol.
        let leaf = path.rsplit('/').next().unwrap_or(path);
        if let Some((stem, _)) = leaf.rsplit_once('.')
            && !matches!(stem, "index" | "mod" | "__init__" | "lib" | "main")
        {
            let reverse = index.lexical(stem)?;
            limited |= reverse.len() > LINK_LIMIT;
            for other in reverse.into_iter().take(LINK_LIMIT) {
                checkpoint(cancel)?;
                if other != *path && related(index, &other, path)? {
                    hits.entry(other).or_default().dependency = true;
                }
            }
        }
    }
    if let Some(git) = git {
        let mut related = BTreeMap::<&str, usize>::new();
        for ((a, b), count) in &git.history.pairs {
            for (seed, other) in [(a, b), (b, a)] {
                if seeds.iter().any(|(p, _)| p == seed) {
                    let previous = related.entry(other).or_default();
                    *previous = (*previous).max(*count);
                }
            }
        }
        let mut related: Vec<_> = related.into_iter().collect();
        related.sort_by_key(|(path, count)| (std::cmp::Reverse(*count), *path));
        limited |= related.len() > 12 || git.history.incomplete || git.partial_status;
        for (path, count) in related.into_iter().take(12) {
            checkpoint(cancel)?;
            if index.contains(path)? {
                hits.entry(path.to_owned()).or_default().co_changes = count.min(32) as u8;
            }
        }
    }
    let mut shortlist: Vec<_> = hits.into_iter().collect();
    sort_signals(&mut shortlist, weights);
    limited |= shortlist.len() > MAX_CANDIDATES;
    let mut ranked = Vec::new();
    for (path, mut signals) in shortlist.into_iter().take(MAX_CANDIDATES) {
        checkpoint(cancel)?;
        let Some(file) = index.file(&path)? else {
            continue;
        };
        if let Some(git) = git {
            signals.current_change = git.changes.iter().any(|c| c.path == path);
            signals.recent_revision = git
                .history
                .revisions
                .iter()
                .take(8)
                .any(|r| r.paths.contains(&path));
        }
        signals.related_test = file.facts.iter().any(|f| f.kind == "test");
        signals.large_file = file.size > 128 * 1024;
        signals.generated = path
            .split('/')
            .any(|p| matches!(p, "generated" | "gen" | "vendor"))
            || path.contains(".generated.");
        ranked.push(Candidate {
            path,
            file,
            score: signals.score(weights),
            signals,
        });
    }
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    Ok((ranked, limited))
}

fn sort_signals(rows: &mut [(String, Signals)], weights: Weights) {
    rows.sort_by(|a, b| {
        b.1.score(weights)
            .cmp(&a.1.score(weights))
            .then_with(|| a.0.cmp(&b.0))
    });
}
