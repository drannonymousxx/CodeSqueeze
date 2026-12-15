//! Python declarations and static imports.
#![forbid(unsafe_code)]
use cs_parser::{Adapter, Analysis, Node, field, text};
/// Python grammar and extraction policy.
fn adapter() -> Adapter {
    Adapter {
        grammar: tree_sitter_python::LANGUAGE.into(),
        extract,
    }
}
fn extract(node: Node<'_>, src: &str, out: &mut Analysis) {
    match node.kind() {
        "function_definition" | "class_definition" => {
            let name = field(node, src, "name");
            let function = node.kind() == "function_definition";
            out.add(if function { "function" } else { "class" }, name, node);
            if function && name.starts_with("test_") {
                out.add("test", name, node);
            }
            let parent = node.parent().and_then(|p| {
                if p.kind() == "decorated_definition" {
                    p.parent()
                } else {
                    Some(p)
                }
            });
            if parent.is_some_and(|n| n.kind() == "module") && !name.starts_with('_') {
                out.add("implicit_export", name, node);
            }
        }
        "import_from_statement" => {
            let module = field(node, src, "module_name");
            if !module.is_empty() && module.chars().all(|c| c == '.') {
                let mut cursor = node.walk();
                for item in node.children_by_field_name("name", &mut cursor) {
                    let original = item.child_by_field_name("name").unwrap_or(item);
                    out.add("import", &format!("{module}{}", text(original, src)), node);
                }
            } else {
                out.add("import", module, node);
            }
        }
        "import_statement" => {
            let mut cursor = node.walk();
            for item in node.children_by_field_name("name", &mut cursor) {
                let original = item.child_by_field_name("name").unwrap_or(item);
                out.add("import", text(original, src), item);
            }
        }
        "assignment"
            if field(node, src, "left") == "__all__"
                && node
                    .parent()
                    .and_then(|p| p.parent())
                    .is_some_and(|p| p.kind() == "module") =>
        {
            if let Some(list) = node
                .child_by_field_name("right")
                .filter(|n| matches!(n.kind(), "list" | "tuple"))
            {
                out.add("export_list", "__all__", node);
                let mut cursor = list.walk();
                for item in list
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() == "string")
                {
                    out.add("export", text(item, src).trim_matches(['\'', '"']), item);
                }
            }
        }
        _ => {}
    }
}

/// Apply static module export rules after walking all Python declarations.
pub fn parse(source: &str, cancel: &std::sync::atomic::AtomicBool) -> Analysis {
    let mut result = cs_parser::analyze(adapter(), source, cancel);
    let explicit = result.facts.iter().any(|f| f.kind == "export_list");
    result.facts.retain_mut(|fact| match fact.kind {
        "export_list" => false,
        "implicit_export" => {
            fact.kind = "export";
            !explicit
        }
        _ => true,
    });
    result
}
