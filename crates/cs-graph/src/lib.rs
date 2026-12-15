//! Static dependency edges over project-relative, slash-separated file keys.
#![forbid(unsafe_code)]

/// Return ordered local module candidates. Candidates are index keys only.
pub fn candidates(file: &str, module: &str) -> Vec<String> {
    let parent = file.rsplit_once('/').map_or("", |p| p.0);
    let mut parts: Vec<_> = parent.split('/').filter(|s| !s.is_empty()).collect();
    let ext = file.rsplit_once('.').map_or("", |p| p.1);
    let mut result = Vec::new();
    match ext {
        "py" | "pyi" => {
            let rest = module.trim_start_matches('.');
            let dots = module.len() - rest.len();
            if dots == 0 {
                parts.clear();
            }
            for _ in 1..dots {
                if parts.pop().is_none() {
                    return result;
                }
            }
            if rest.is_empty() {
                return result;
            }
            parts.extend(rest.split('.'));
            let base = parts.join("/");
            result.extend([
                format!("{base}.py"),
                format!("{base}/__init__.py"),
                format!("{base}.pyi"),
            ]);
        }
        "rs" => {
            let path = module.split_whitespace().next().unwrap_or_default();
            let mut pieces = path.split("::").peekable();
            if pieces.peek() == Some(&"crate") {
                pieces.next();
                parts.clear();
                if file.starts_with("src/") {
                    parts.push("src");
                }
            } else {
                let stem = file
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches(".rs");
                if !matches!(stem, "lib" | "main" | "mod") {
                    parts.push(stem);
                }
                while matches!(pieces.peek().copied(), Some("super" | "self")) {
                    if pieces.next() == Some("super") && parts.pop().is_none() {
                        return result;
                    }
                }
            }
            let min = parts.len();
            for piece in pieces.take(32) {
                if !piece.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    break;
                }
                parts.push(piece);
            }
            while parts.len() > min {
                let base = parts.join("/");
                result.extend([format!("{base}.rs"), format!("{base}/mod.rs")]);
                parts.pop();
            }
        }
        _ => {
            if !module.starts_with("./") && !module.starts_with("../") {
                return result;
            }
            for part in module.split('/') {
                match part {
                    "." | "" => {}
                    ".." => {
                        if parts.pop().is_none() {
                            return result;
                        }
                    }
                    _ => parts.push(part),
                }
            }
            let base = parts.join("/");
            result.push(base.clone());
            for suffix in ["ts", "tsx", "js", "jsx", "mts", "cts", "mjs", "cjs"] {
                result.push(format!("{base}.{suffix}"));
                result.push(format!("{base}/index.{suffix}"));
            }
        }
    }
    result
}
