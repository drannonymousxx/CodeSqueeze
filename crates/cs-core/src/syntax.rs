use cs_parser::{Analysis, analyze};
use std::sync::atomic::AtomicBool;

pub(crate) fn parse(path: &str, source: &str, cancel: &AtomicBool) -> Analysis {
    let ext = path.rsplit_once('.').map_or("", |pair| pair.1);
    let adapter = match ext {
        "js" | "jsx" | "cjs" | "mjs" | "ts" | "tsx" | "cts" | "mts" => cs_parser_ts::adapter(ext),
        "py" | "pyi" => return cs_parser_python::parse(source, cancel),
        "rs" => cs_parser_rust::adapter(),
        _ => return Analysis::lexical("unsupported"),
    };
    analyze(adapter, source, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_source_mutations_only_produce_valid_ranges_or_lexical_fallback() {
        let cancel = AtomicBool::new(false);
        for (path, source) in [
            ("example.py", "def calibrate(é):\n    return é + 1\n"),
            ("example.rs", "fn calibrate(é: i32) -> i32 { é + 1 }"),
            (
                "example.ts",
                "export function calibrate(é: number) { return é + 1; }",
            ),
        ] {
            for (offset, character) in source.char_indices() {
                for replacement in ["", "(", "🌿", "\0"] {
                    let mut input = source.to_owned();
                    input.replace_range(offset..offset + character.len_utf8(), replacement);
                    let analysis = parse(path, &input, &cancel);
                    let again = parse(path, &input, &cancel);
                    assert_eq!(analysis.fallback, again.fallback);
                    assert_eq!(analysis.facts, again.facts);
                    if analysis.fallback.is_some() {
                        assert!(analysis.facts.is_empty());
                    }
                    for fact in analysis.facts {
                        assert!(input.get(fact.start..fact.end).is_some());
                        assert!(fact.name.len() <= 512);
                    }
                }
            }
        }
    }
}
