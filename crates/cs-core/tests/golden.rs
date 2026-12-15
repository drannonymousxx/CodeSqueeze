use cs_core::{AppPaths, project::Project};
use std::fs;

fn fixture() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("src");
    fs::create_dir(&root).unwrap();
    let paths = AppPaths {
        data_dir: dir.path().join("data"),
        config_file: dir.path().join("config"),
    };
    let project = Project::locate(&paths, &root).unwrap();
    (dir, project)
}

#[test]
fn golden_declarations_ranges_and_local_edges() {
    let (dir, p) = fixture();
    let root = dir.path().join("src");
    let cases = [
        (
            "pkg/__init__.py",
            "from . import item\n__all__ = ['item']\ndef helper(): pass\n",
            "import:.item->pkg/item.py|export:item|function:helper",
        ),
        (
            "pkg/item.py",
            "# π\nimport json as js, os\n",
            "import:json|import:os",
        ),
        ("common.cjs", "exports.answer = 42;", "export:answer"),
        (
            "api.ts",
            "import {go} from './lib';\nexport interface User {}\nexport const call = () => go();",
            "import:./lib->lib.ts|export:User|interface:User|export:call|function:call",
        ),
        ("lib.ts", "export function go() {}", "export:go|function:go"),
        (
            "ui.tsx",
            "export const View = () => <div/>;",
            "export:View|function:View",
        ),
        (
            "case.js",
            "const lib = require('./lib');\nit('works', () => {});",
            "variable:lib|import:./lib->lib.ts|test:works",
        ),
        (
            "widget.jsx",
            "export default function View() { return <p/>; }",
            "export:default|function:View",
        ),
        (
            "case.py",
            "from util import run\nclass Suite:\n    def test_run(self):\n        run()\n",
            "import:util->util.py|class:Suite|export:Suite|function:test_run|test:test_run",
        ),
        (
            "util.py",
            "def run():\n    pass\n",
            "export:run|function:run",
        ),
        (
            "lib.rs",
            "mod worker;\nuse crate::worker::run;\n#[test]\nfn smoke() { run(); }",
            "import:worker->worker.rs|module:worker|import:crate::worker::run->worker.rs|function:smoke|test:smoke",
        ),
        ("worker.rs", "pub fn run() {}", "export:run|function:run"),
    ];
    for (path, src, _) in cases {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), src).unwrap();
    }
    assert_eq!(p.index().unwrap().1.analyzed, cases.len());
    for (path, src, expected) in cases {
        let result = p.structure(path).unwrap();
        assert_eq!(result.status, "parsed", "{path}");
        let mut labels = Vec::new();
        for fact in result.facts {
            let span = &src[fact.start as usize..fact.end as usize];
            assert!(
                span.contains(&fact.name) || (fact.name == ".item" && span == "from . import item"),
                "{path} {span}"
            );
            let edge = fact.target.map(|s| format!("->{s}")).unwrap_or_default();
            labels.push(format!("{}:{}{edge}", fact.kind, fact.name));
        }
        assert_eq!(labels.join("|"), expected, "{path}");
    }
    assert_eq!(p.index().unwrap().1.analyzed, 0);
}

#[test]
fn incremental_edges_are_resolved_against_current_snapshot() {
    let (dir, p) = fixture();
    let root = dir.path().join("src");
    fs::write(root.join("a.js"), "import './b';").unwrap();
    p.index().unwrap();
    let target = || p.structure("a.js").unwrap().facts.remove(0).target;
    assert_eq!(target(), None);
    fs::write(root.join("b.js"), "function before() {}").unwrap();
    assert_eq!(p.index().unwrap().1.analyzed, 1);
    assert_eq!(target().as_deref(), Some("b.js"));
    fs::write(root.join("b.js"), "function after() {}").unwrap();
    p.index().unwrap();
    assert_eq!(p.structure("b.js").unwrap().facts[0].name, "after");
    fs::remove_file(root.join("b.js")).unwrap();
    p.index().unwrap();
    assert_eq!(target(), None);
    p.clean().unwrap();
    assert!(p.structure("a.js").is_err());
}

#[test]
fn unsupported_broken_and_over_budget_sources_remain_searchable() {
    let (dir, p) = fixture();
    let root = dir.path().join("src");
    fs::write(root.join("a.go"), "package marker").unwrap();
    fs::write(root.join("b.py"), "def marker(:").unwrap();
    fs::write(
        root.join("c.rs"),
        format!("// marker {}", "x ".repeat(140000)),
    )
    .unwrap();
    fs::write(root.join("d.js"), "// marker\nfunction marker(){}").unwrap();
    p.index().unwrap();
    for (file, status) in [
        ("a.go", "unsupported"),
        ("b.py", "syntax"),
        ("c.rs", "limit"),
    ] {
        let s = p.structure(file).unwrap();
        assert_eq!(s.status, status);
        assert!(s.facts.is_empty());
    }
    assert_eq!(
        p.search("marker").unwrap(),
        ["a.go", "b.py", "c.rs", "d.js"]
    );
    assert_eq!(p.structure("d.js").unwrap().facts.len(), 1);
}
