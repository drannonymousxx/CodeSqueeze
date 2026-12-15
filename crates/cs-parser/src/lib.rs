//! Bounded syntax extraction shared by language adapters.
#![forbid(unsafe_code)]
use std::sync::atomic::{AtomicBool, Ordering};
pub use tree_sitter::{Language, Node};
use tree_sitter::{ParseOptions, Parser};

/// One syntactic observation with a half-open byte range in the original UTF-8 file.
#[derive(Debug, PartialEq, Eq)]
pub struct Fact {
    /// Declaration category, import, export or test.
    pub kind: &'static str,
    /// Name or module specifier.
    pub name: String,
    /// Inclusive start.
    pub start: usize,
    /// Exclusive end.
    pub end: usize,
}

/// Per-file output. A lexical fallback contains no partial facts.
#[derive(Default)]
pub struct Analysis {
    /// Extracted declarations and relationships.
    pub facts: Vec<Fact>,
    /// Reason for lexical fallback, if any.
    pub fallback: Option<&'static str>,
}

impl Analysis {
    /// Produce an explicitly lexical-only result.
    pub fn lexical(reason: &'static str) -> Self {
        Self {
            facts: Vec::new(),
            fallback: Some(reason),
        }
    }
    /// Record a bounded observation without retaining source bodies.
    pub fn add(&mut self, kind: &'static str, name: &str, node: Node<'_>) {
        if name.is_empty() {
            return;
        }
        if name.len() > 512 || self.facts.len() >= 2048 {
            self.fallback = Some("limit");
            return;
        }
        self.facts.push(Fact {
            kind,
            name: name.to_owned(),
            start: node.start_byte(),
            end: node.end_byte(),
        });
    }
}

/// Tree-sitter grammar and per-node extraction policy.
pub struct Adapter {
    /// Language ABI supplied by the linked grammar.
    pub grammar: Language,
    /// Called in source order for named nodes.
    pub extract: fn(Node<'_>, &str, &mut Analysis),
}

/// Original text of a node in the parsed buffer.
pub fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    source.get(node.byte_range()).unwrap_or_default()
}

/// Name of a declaration, if present.
pub fn field<'a>(node: Node<'_>, source: &'a str, key: &str) -> &'a str {
    node.child_by_field_name(key)
        .map(|n| text(n, source))
        .unwrap_or_default()
}

/// Parse under fixed size, work and fact budgets. Traversal uses a cursor rather than recursion.
pub fn analyze(adapter: Adapter, source: &str, cancel: &AtomicBool) -> Analysis {
    if source.len() > 256 * 1024 {
        return Analysis::lexical("limit");
    }
    let mut parser = Parser::new();
    if parser.set_language(&adapter.grammar).is_err() {
        return Analysis::lexical("grammar");
    }
    let mut steps = 0;
    let mut stop = |_: &tree_sitter::ParseState| {
        steps += 1;
        steps > 20000 || cancel.load(Ordering::Relaxed)
    };
    let options = ParseOptions::new().progress_callback(&mut stop);
    let bytes = source.as_bytes();
    let Some(tree) = parser.parse_with_options(
        &mut |offset, _| bytes.get(offset..).unwrap_or_default(),
        None,
        Some(options),
    ) else {
        return Analysis::lexical("limit");
    };
    if tree.root_node().has_error() {
        return Analysis::lexical("syntax");
    }
    let mut result = Analysis::default();
    let mut cursor = tree.walk();
    for _ in 0..100_000 {
        if cancel.load(Ordering::Relaxed) || cursor.depth() > 256 {
            return Analysis::lexical("limit");
        }
        let node = cursor.node();
        if node.is_named() {
            (adapter.extract)(node, source, &mut result);
        }
        if let Some(reason) = result.fallback {
            return Analysis::lexical(reason);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return result;
            }
        }
    }
    Analysis::lexical("limit")
}
