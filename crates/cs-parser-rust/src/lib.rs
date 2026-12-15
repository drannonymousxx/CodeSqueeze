//! Rust declarations, visibility, module imports and test attributes.
#![forbid(unsafe_code)]
use cs_parser::{Adapter, Analysis, Node, field, text};
/// Rust grammar and extraction policy.
pub fn adapter() -> Adapter {
    Adapter {
        grammar: tree_sitter_rust::LANGUAGE.into(),
        extract,
    }
}
fn extract(node: Node<'_>, src: &str, out: &mut Analysis) {
    let kind = match node.kind() {
        "function_item" => "function",
        "struct_item" => "struct",
        "enum_item" => "enum",
        "trait_item" => "trait",
        "type_item" => "type",
        "const_item" => "constant",
        "mod_item" => "module",
        "use_declaration" => "import",
        _ => return,
    };
    let name = field(
        node,
        src,
        if kind == "import" { "argument" } else { "name" },
    );
    out.add(kind, name, node);
    if node
        .named_child(0)
        .is_some_and(|v| v.kind() == "visibility_modifier" && text(v, src) == "pub")
    {
        out.add("export", name, node);
    }
    if kind == "module" && node.child_by_field_name("body").is_none() {
        out.add("import", name, node);
    }
    if kind == "function" {
        let mut previous = node.prev_named_sibling();
        while let Some(attr) = previous.filter(|n| n.kind() == "attribute_item") {
            let value = text(attr, src);
            if value == "#[test]" || value.contains("::test]") || value.contains("::test(") {
                out.add("test", name, node);
                break;
            }
            previous = attr.prev_named_sibling();
        }
    }
}
