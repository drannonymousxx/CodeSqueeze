use cs_storage::retrieval::IndexedFile;
use std::ops::Range;

pub(super) const MAX_CHUNK: usize = 4096;

// Supply a complete declaration line when the remaining budget cannot fit the full chunk.
pub(super) fn compact_declaration(
    text: &str,
    file: &IndexedFile,
    terms: &[String],
    limit: usize,
) -> Option<Range<usize>> {
    file.facts
        .iter()
        .filter(|fact| !matches!(fact.kind.as_str(), "import" | "export"))
        .filter_map(|fact| {
            let start = usize::try_from(fact.start).ok()?;
            let end = usize::try_from(fact.end).ok()?;
            let declaration = text.get(start..end)?.lines().next()?;
            let matches = terms
                .iter()
                .filter(|term| {
                    fact.name.eq_ignore_ascii_case(term)
                        || fact
                            .name
                            .split('_')
                            .any(|part| part.eq_ignore_ascii_case(term))
                })
                .count();
            if matches == 0 || declaration.is_empty() || declaration.len() > limit {
                return None;
            }
            let range = start..start + declaration.len();
            Some(((std::cmp::Reverse(matches), start), range))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, range)| range)
}

pub(super) fn select(
    text: &str,
    file: &IndexedFile,
    terms: &[String],
    limit: usize,
) -> (Range<usize>, bool) {
    let declarations = || {
        file.facts.iter().filter_map(|fact| {
            if matches!(fact.kind.as_str(), "import" | "export") {
                return None;
            }
            let start = usize::try_from(fact.start).ok()?;
            let end = usize::try_from(fact.end).ok()?;
            (start < end && end - start <= limit && text.get(start..end).is_some())
                .then_some((&fact.name, start..end))
        })
    };
    let narrowest = |range: &Range<usize>| (range.len(), range.start);
    // A fitting exact declaration always outranks a lexical anchor.
    if let Some(range) = declarations()
        .filter(|(name, _)| terms.contains(name))
        .map(|(_, range)| range)
        .min_by_key(narrowest)
    {
        return (range, true);
    }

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
    if best > 0
        && let Some(range) = declarations()
            .map(|(_, range)| range)
            .filter(|range| range.start < anchor.end && range.end > anchor.start)
            .min_by_key(narrowest)
    {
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
        if let Some(hit) = folded_hit(&text[anchor], &folded) {
            start = text.floor_char_boundary(start + hit.saturating_sub(limit / 4));
        }
        end = text.floor_char_boundary((start + limit).min(text.len()));
    }
    (start..end, false)
}

fn folded_hit(line: &str, terms: &[String]) -> Option<usize> {
    let lower = line.to_lowercase();
    let hit = terms.iter().filter_map(|term| lower.find(term)).min()?;
    // Lowercasing can change a character's byte length. Locate the hit in the original line.
    let mut folded_offset = 0;
    for (offset, character) in line.char_indices() {
        folded_offset += character.to_lowercase().map(char::len_utf8).sum::<usize>();
        if hit < folded_offset {
            return Some(offset);
        }
    }
    None
}
