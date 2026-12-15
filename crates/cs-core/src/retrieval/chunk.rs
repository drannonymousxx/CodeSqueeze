use cs_storage::retrieval::IndexedFile;
use std::ops::Range;

pub(super) const MAX_CHUNK: usize = 4096;

pub(super) fn select(
    text: &str,
    file: &IndexedFile,
    terms: &[String],
    limit: usize,
) -> (Range<usize>, bool) {
    let folded: Vec<_> = terms.iter().map(|term| term.to_lowercase()).collect();
    let mut offset = 0;
    let mut anchor = 0..0;
    let mut best = 0;
    for line in text.split_inclusive('\n') {
        let lower = line.to_lowercase();
        let matches = folded
            .iter()
            .filter(|term| lower.contains(term.as_str()))
            .count();
        if matches > best {
            anchor = offset..offset + line.len();
            best = matches;
        }
        offset += line.len();
    }
    let mut node = None;
    for fact in &file.facts {
        if matches!(fact.kind.as_str(), "import" | "export") {
            continue;
        }
        let (Ok(start), Ok(end)) = (usize::try_from(fact.start), usize::try_from(fact.end)) else {
            continue;
        };
        if start >= end || end - start > limit || text.get(start..end).is_none() {
            continue;
        }
        let exact = terms.contains(&fact.name);
        let contains_anchor = best > 0 && start < anchor.end && end > anchor.start;
        if exact || contains_anchor {
            let key = (!exact, end - start, start);
            if node.as_ref().is_none_or(|(previous, _)| key < *previous) {
                node = Some((key, start..end));
            }
        }
    }
    if let Some((_, range)) = node {
        return (range, true);
    }
    let mut start = anchor.start;
    let mut end = start;
    for line in text[start..].split_inclusive('\n').take(12) {
        if end - start + line.len() > limit {
            break;
        }
        end += line.len();
    }
    if end == start {
        if let Some(hit) = terms
            .iter()
            .filter_map(|term| text[anchor.clone()].find(term))
            .min()
        {
            start = text.floor_char_boundary(start + hit.saturating_sub(limit / 4));
        }
        end = text.floor_char_boundary((start + limit).min(text.len()));
    }
    (start..end, false)
}
