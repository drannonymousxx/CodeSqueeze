use crate::{
    Corpus, Error, Result, Status, Trial,
    corpus::{Evidence, Fixture},
    metrics::{Metrics, Observation},
};
use cs_core::{
    AppPaths,
    project::Project,
    retrieval::Request,
    sessions::{Handoff, Reference, SourceState},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialOrd, Ord, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Baseline,
    #[serde(rename = "contextsqueeze")]
    ContextSqueeze,
    Competitor,
}

impl Mode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::ContextSqueeze => "contextsqueeze",
            Self::Competitor => "competitor",
        }
    }
}

#[derive(Clone, Copy)]
enum Case {
    Compression(usize),
    Retrieval(usize),
    Session(usize),
}

/// One comparison case with its shared budget.
#[derive(Clone, Copy)]
pub struct Workload {
    case: Case,
    budget: usize,
}

pub fn suite(corpus: &Corpus) -> Vec<Workload> {
    let mut cases = Vec::new();
    for i in 0..corpus.compression.len() {
        cases.push(Workload {
            case: Case::Compression(i),
            budget: 4096,
        });
    }
    for i in 0..corpus.retrieval.len() {
        for budget in &corpus.budgets {
            cases.push(Workload {
                case: Case::Retrieval(i),
                budget: *budget,
            });
        }
    }
    for i in 0..corpus.sessions.len() {
        cases.push(Workload {
            case: Case::Session(i),
            budget: 1024,
        });
    }
    cases
}

impl Workload {
    pub fn record(self, corpus: &Corpus, mode: Mode, number: u8) -> Trial {
        let (task, kind, repo) = match self.case {
            Case::Compression(i) => (&corpus.compression[i].id, "compression", None),
            Case::Retrieval(i) => (
                &corpus.retrieval[i].id,
                "retrieval",
                Some(&corpus.retrieval[i].repository),
            ),
            Case::Session(i) => (
                &corpus.sessions[i].id,
                "session",
                Some(&corpus.sessions[i].repository),
            ),
        };
        Trial {
            task: task.clone(),
            kind,
            repository: repo.cloned(),
            repository_commit: None,
            mode,
            budget: Some(self.budget),
            trial: number,
            status: Status::InfrastructureFailure,
            metrics: Metrics::default(),
        }
    }
}

fn micros(elapsed: Duration) -> u64 {
    elapsed.as_micros().try_into().unwrap_or(u64::MAX)
}

fn compare(metrics: &mut Metrics, found: usize, expected: usize) {
    metrics.expected_items = Some(expected);
    metrics.found_items = Some(found);
}

struct Checkout {
    _temp: tempfile::TempDir,
    root: PathBuf,
    project: Project,
    commit: String,
}

impl Checkout {
    fn new(parent: &Path, fixture: &Fixture, edited: bool) -> Result<Self> {
        let temp = tempfile::Builder::new()
            .prefix("trial résumé ")
            .tempdir_in(parent)?;
        let root = temp.path().join("source tree");
        let commit = fixture.materialize(&root, edited)?;
        let project = Project::locate(
            &AppPaths {
                config_file: temp.path().join("config.toml"),
                data_dir: temp.path().join("state"),
            },
            &root,
        )?;
        Ok(Self {
            _temp: temp,
            root,
            project,
            commit,
        })
    }
}

struct Item {
    path: String,
    text: String,
}

fn lexical(root: &Path, query: &str, budget: usize) -> Result<Vec<Item>> {
    let terms: BTreeSet<_> = query
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut matching = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.file_name().into_string().map_err(|_| Error::Corpus)?;
        let text = fs::read_to_string(entry.path())?;
        let folded = text.to_lowercase();
        let score = terms
            .iter()
            .filter(|term| folded.contains(term.as_str()))
            .count();
        if score > 0 {
            matching.push((std::cmp::Reverse(score), path, text));
        }
    }
    matching.sort_unstable();
    let mut remaining = budget;
    let mut items = Vec::new();
    for (_, path, mut text) in matching.into_iter().take(8) {
        let end = text.floor_char_boundary(text.len().min(remaining));
        if end == 0 {
            break;
        }
        text.truncate(end);
        remaining -= end;
        items.push(Item { path, text });
    }
    Ok(items)
}

fn context(project: &Project, query: &str, budget: usize) -> Result<cs_core::retrieval::Page> {
    let request = Request {
        task: query,
        budget,
        continuation: None,
        weights: Default::default(),
    };
    Ok(project.context(&request, &AtomicBool::new(false))?)
}

fn grade_retrieval(items: &[Item], truth: &[Evidence], metrics: &mut Metrics) {
    let mut returned = BTreeMap::<&str, bool>::new();
    let mut found = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        let path = item.path.as_str();
        let relevant = truth.iter().any(|e| e.path == path);
        returned.insert(path, relevant);
        if relevant {
            metrics.first_relevant_rank.get_or_insert(index + 1);
        }
        if truth
            .iter()
            .any(|e| e.path == path && item.text.contains(&e.contains))
        {
            found.insert(path);
        }
    }
    let relevant = returned.values().filter(|r| **r).count();
    metrics.returned_paths = Some(returned.len());
    metrics.relevant_paths = Some(relevant);
    metrics.precision = (!returned.is_empty()).then(|| relevant as f64 / returned.len() as f64);
    metrics.recall = Some(relevant as f64 / truth.len() as f64);
    compare(metrics, found.len(), truth.len());
}

/// Run one pinned workload in a fresh checkout. The command enforces the hard deadline.
pub fn trial(
    corpus: &Corpus,
    workload: Workload,
    mode: Mode,
    parent: &Path,
) -> Result<Observation> {
    if mode == Mode::Competitor {
        return Err(Error::Corpus);
    }
    let mut metrics = Metrics::default();
    let mut commit = None;
    match workload.case {
        Case::Compression(i) => {
            let case = &corpus.compression[i];
            let input = case.input();
            metrics.input_bytes = Some(input.len());
            let start = Instant::now();
            let compressed;
            let delivered = if mode == Mode::Baseline {
                input.as_str()
            } else {
                compressed = cs_compress::compress(
                    input.as_bytes(),
                    cs_compress::Options {
                        format: case.mode(),
                        budget: workload.budget,
                    },
                )?;
                metrics.critical_truncated = Some(compressed.critical_truncated);
                &compressed.body
            };
            let elapsed = micros(start.elapsed());
            metrics.wall_time_us = Some(elapsed);
            metrics.compression_time_us = (mode == Mode::ContextSqueeze).then_some(elapsed);
            metrics.output_bytes = Some(delivered.len());
            compare(
                &mut metrics,
                case.checks
                    .iter()
                    .filter(|check| delivered.contains(check.as_str()))
                    .count(),
                case.checks.len(),
            );
        }
        Case::Retrieval(i) => {
            let case = &corpus.retrieval[i];
            let fixture = corpus.fixture(&case.repository)?;
            let checkout = Checkout::new(parent, fixture, case.git_edit)?;
            commit = Some(checkout.commit);
            if mode == Mode::ContextSqueeze {
                let start = Instant::now();
                checkout.project.index()?;
                metrics.index_time_us = Some(micros(start.elapsed()));
            }
            let start = Instant::now();
            let items = if mode == Mode::Baseline {
                lexical(&checkout.root, &case.query, workload.budget)?
            } else {
                context(&checkout.project, &case.query, workload.budget)?
                    .evidence
                    .into_iter()
                    .map(|e| Item {
                        path: e.path,
                        text: e.text,
                    })
                    .collect()
            };
            let elapsed = micros(start.elapsed());
            metrics.wall_time_us = Some(elapsed);
            metrics.retrieval_time_us = Some(elapsed);
            metrics.context_retrievals = Some(1);
            let total = items.iter().map(|item| item.text.len()).sum();
            metrics.context_bytes = Some(total);
            metrics.retrieved_bytes = Some(total);
            grade_retrieval(&items, &case.evidence, &mut metrics);
        }
        Case::Session(i) => {
            let case = &corpus.sessions[i];
            let fixture = corpus.fixture(&case.repository)?;
            let checkout = Checkout::new(parent, fixture, false)?;
            session(corpus, i, workload.budget, mode, &checkout, &mut metrics)?;
            commit = Some(checkout.commit);
        }
    }
    Ok(Observation {
        repository_commit: commit,
        metrics,
    })
}

fn session(
    corpus: &Corpus,
    index: usize,
    budget: usize,
    mode: Mode,
    checkout: &Checkout,
    metrics: &mut Metrics,
) -> Result<()> {
    let case = &corpus.sessions[index];
    let project = &checkout.project;
    let fixture = corpus.fixture(&case.repository)?;
    let start = Instant::now();
    let prior = context(project, &case.query, budget)?;
    metrics.preparation_time_us = Some(micros(start.elapsed()));
    let prior = prior.evidence.into_iter().find(|item| {
        item.path == case.evidence.path && item.text.contains(&case.evidence.contains)
    });
    let Some(prior) = prior else {
        compare(metrics, 0, 2);
        return Ok(());
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if mode == Mode::ContextSqueeze {
        let start = Instant::now();
        project.save_session(
            "fixture",
            None,
            &Handoff {
                note: "Trace the currently selected implementation.".to_owned(),
                references: vec![Reference {
                    path: prior.path,
                    source_hash: prior.source_hash,
                    start_byte: prior.range.start,
                    end_byte: prior.range.end,
                }],
            },
            Arc::clone(&cancel),
        )?;
        metrics.session_save_time_us = Some(micros(start.elapsed()));
    }
    let start = Instant::now();
    let (bytes, verified) = if mode == Mode::Baseline {
        let page = context(project, &case.query, budget)?;
        (
            page.used_bytes,
            page.evidence
                .iter()
                .any(|e| e.path == case.evidence.path && e.text.contains(&case.evidence.contains)),
        )
    } else {
        let result = project
            .resume_session("fixture", Arc::clone(&cancel))?
            .ok_or(Error::Corpus)?;
        let verified = result.sources.iter().any(|e| {
            matches!(e.state, SourceState::Verified)
                && e.text
                    .as_ref()
                    .is_some_and(|text| text.contains(&case.evidence.contains))
        });
        (
            result
                .sources
                .iter()
                .filter_map(|e| e.text.as_ref())
                .map(String::len)
                .sum(),
            verified,
        )
    };
    metrics.wall_time_us = Some(micros(start.elapsed()));
    metrics.context_retrievals = Some(u64::from(mode == Mode::Baseline));
    metrics.context_bytes = Some(bytes);
    metrics.retrieved_bytes = Some(bytes);
    fixture.apply_edit(&checkout.root)?;
    let start = Instant::now();
    let rejected_stale = if mode == Mode::Baseline {
        let fresh = context(project, &case.query, budget)?;
        fresh
            .evidence
            .iter()
            .any(|e| e.path == case.evidence.path && !e.text.contains(&case.evidence.contains))
    } else {
        project.resume_session("fixture", cancel)?.is_some_and(|r| {
            r.sources.len() == 1
                && matches!(r.sources[0].state, SourceState::Changed)
                && r.sources[0].text.is_none()
        })
    };
    metrics.stale_check_time_us = Some(micros(start.elapsed()));
    metrics.stale_check_passed = Some(rejected_stale);
    compare(
        metrics,
        usize::from(verified) + usize::from(rejected_stale),
        2,
    );
    Ok(())
}
