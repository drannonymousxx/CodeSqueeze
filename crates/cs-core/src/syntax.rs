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
