//! TypeScript, TSX, JavaScript and JSX syntax.
#![forbid(unsafe_code)]
use cs_parser::{Adapter, Analysis, Node, field, text};

/// Select the grammar for a supported JS-family extension.
pub fn adapter(ext: &str) -> Adapter {
    let grammar = match ext {
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "ts" | "mts" | "cts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        _ => tree_sitter_javascript::LANGUAGE.into(),
    };
    Adapter { grammar, extract }
}
fn literal<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    text(node, source).trim_matches(['\'', '"'])
}
fn extract(node: Node<'_>, src: &str, out: &mut Analysis) {
    let kind = match node.kind() {
        "function_declaration" | "generator_function_declaration" => "function",
        "method_definition" => "method",
        "class_declaration" | "abstract_class_declaration" => "class",
        "interface_declaration" => "interface",
        "type_alias_declaration" => "type",
        "enum_declaration" => "enum",
        "variable_declarator" => match node.child_by_field_name("value").map(|n| n.kind()) {
            Some("arrow_function" | "function_expression") => "function",
            _ => "variable",
        },
        "import_statement" | "export_statement" => {
            if let Some(module) = node.child_by_field_name("source") {
                out.add("import", literal(module, src), node);
            }
            if node.kind() == "export_statement"
                && node.child(1).is_some_and(|n| n.kind() == "default")
            {
                out.add("export", "default", node);
            }
            return;
        }
        "assignment_expression" => {
            let left = field(node, src, "left");
            if left == "module.exports" {
                out.add("export", "module.exports", node);
            } else if let Some(member) = left
                .strip_prefix("exports.")
                .or_else(|| left.strip_prefix("module.exports."))
            {
                out.add("export", member, node);
            }
            return;
        }
        "export_specifier" => {
            let alias = field(node, src, "alias");
            out.add(
                "export",
                if alias.is_empty() {
                    field(node, src, "name")
                } else {
                    alias
                },
                node,
            );
            return;
        }
        "call_expression" => {
            let callee = field(node, src, "function");
            if let Some(arg) = node
                .child_by_field_name("arguments")
                .and_then(|a| a.named_child(0))
                .filter(|a| a.kind() == "string")
            {
                match callee {
                    "require" | "import" => out.add("import", literal(arg, src), node),
                    "test" | "it" | "test.only" | "it.only" | "test.skip" | "it.skip" => {
                        out.add("test", literal(arg, src), node)
                    }
                    _ => {}
                }
            }
            return;
        }
        _ => return,
    };
    let name = field(node, src, "name");
    out.add(kind, name, node);
    let parent = node.parent().and_then(|p| {
        if matches!(p.kind(), "lexical_declaration" | "variable_declaration") {
            p.parent()
        } else {
            Some(p)
        }
    });
    if parent.is_some_and(|p| {
        p.kind() == "export_statement" && !p.child(1).is_some_and(|n| n.kind() == "default")
    }) {
        out.add("export", name, node);
    }
}
