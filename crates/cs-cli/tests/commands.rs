use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU32, Ordering},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "cs тест {} {}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_contextsqueeze"));
        cmd.current_dir(&self.0)
            .env("HOME", &self.0)
            .env("APPDATA", self.0.join("config"))
            .env("LOCALAPPDATA", self.0.join("data"))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"));
        cmd
    }

    fn config(&self) -> PathBuf {
        let base = if cfg!(target_os = "macos") {
            self.0.join("Library").join("Application Support")
        } else {
            self.0.join("config")
        };
        base.join("contextsqueeze").join("config.toml")
    }

    fn run(&self, args: &[&str], code: i32) -> Output {
        let output = self.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        if code == 0 {
            assert!(output.stderr.is_empty());
        } else {
            assert!(output.stdout.is_empty());
        }
        output
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn context_reports_evidence_and_rejects_bad_options() {
    let f = Fixture::new();
    let checkout = f.0.join("checkout");
    fs::create_dir(&checkout).unwrap();
    fs::write(
        checkout.join("réponse.rs"),
        "fn answer() { println!(\"<answer>\"); }\n",
    )
    .unwrap();
    let output = f
        .command()
        .current_dir(&checkout)
        .args(["context", "answer", "--budget", "64"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("evidence \"réponse.rs\" 0.."));
    assert!(stdout.contains("syntax_boundary=true"));
    assert!(stdout.contains("source \"fn answer()"));
    f.run(&["context", "answer", "--budget", "0"], 2);
    f.run(&["context", "answer", "--continue", "wrong"], 2);
    f.run(
        &["context", "answer", "--budget", "64", "--budget", "128"],
        2,
    );
}

#[test]
fn doctor_checks_existing_data_location() {
    let f = Fixture::new();
    let data = if cfg!(target_os = "macos") {
        f.config().parent().unwrap().to_owned()
    } else {
        f.0.join("data").join("contextsqueeze")
    };
    fs::create_dir_all(&data).unwrap();
    assert!(
        String::from_utf8(f.run(&["doctor"], 0).stdout)
            .unwrap()
            .contains("Data directory: present")
    );
    fs::remove_dir(&data).unwrap();
    fs::write(&data, b"keep").unwrap();
    f.run(&["doctor"], 1);
    assert_eq!(fs::read(data).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn doctor_rejects_dangling_config_link() {
    let f = Fixture::new();
    let file = f.config();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(f.0.join("missing"), file).unwrap();
    assert!(
        String::from_utf8(f.run(&["doctor"], 1).stderr)
            .unwrap()
            .contains("regular config file")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn relative_xdg_paths_use_home_defaults() {
    let f = Fixture::new();
    let output = f
        .command()
        .env("XDG_CONFIG_HOME", "relative")
        .env_remove("XDG_DATA_HOME")
        .arg("paths")
        .output()
        .unwrap();
    assert!(output.status.success());
    let paths = String::from_utf8(output.stdout).unwrap();
    assert!(paths.contains(&format!(
        "{:?}",
        f.0.join(".config/contextsqueeze/config.toml")
    )));
    assert!(paths.contains(&format!("{:?}", f.0.join(".local/share/contextsqueeze"))));
}

#[test]
fn help_version_and_usage_contract() {
    let f = Fixture::new();
    let help = f.run(&[], 0).stdout;
    for flag in ["--help", "-h", "help"] {
        assert_eq!(f.run(&[flag], 0).stdout, help);
    }
    use cs_core::retrieval::{DEFAULT_BUDGET, MAX_BUDGET, MIN_BUDGET};
    assert!(String::from_utf8_lossy(&help).contains(&format!(
        "Source budget: {MIN_BUDGET}–{MAX_BUDGET} bytes (default {DEFAULT_BUDGET})"
    )));
    let version = format!("contextsqueeze {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "version"] {
        assert_eq!(f.run(&[flag], 0).stdout, version.as_bytes());
    }
    for args in [&["unknown"][..], &["paths", "extra"], &["doctor", "--bad"]] {
        assert!(
            String::from_utf8(f.run(args, 2).stderr)
                .unwrap()
                .contains("--help")
        );
    }
}

#[test]
fn paths_and_default_doctor_are_read_only() {
    let f = Fixture::new();
    let paths = String::from_utf8(f.run(&["paths"], 0).stdout).unwrap();
    assert!(paths.contains(&format!("{:?}", f.config())));
    let health = String::from_utf8(f.run(&["doctor"], 0).stdout).unwrap();
    assert!(health.contains("built-in defaults"));
    assert!(health.contains("Data directory: absent"));
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
}

#[test]
fn doctor_validates_config_and_redacts_input() {
    let f = Fixture::new();
    let file = f.config();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "# global\nschema_version = 1\n").unwrap();
    assert!(
        String::from_utf8(f.run(&["doctor"], 0).stdout)
            .unwrap()
            .contains("valid file")
    );
    for contents in [
        "",
        "schema_version = 2",
        "schema_version = 'private-value'",
        "private-value =",
        "schema_version=1\nprivate-value=1",
        "schema_version=1\nsession_max_age_days=0",
        "schema_version=1\nsession_max_entries=33",
    ] {
        fs::write(&file, contents).unwrap();
        let error = String::from_utf8(f.run(&["doctor"], 1).stderr).unwrap();
        assert!(error.contains("configuration"));
        assert!(!error.contains("private-value"));
    }
    fs::write(&file, vec![b' '; 16 * 1024 + 1]).unwrap();
    assert!(
        String::from_utf8(f.run(&["doctor"], 1).stderr)
            .unwrap()
            .contains("16 KiB")
    );
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(
        String::from_utf8(f.run(&["doctor"], 1).stderr)
            .unwrap()
            .contains("regular config file")
    );
}

#[test]
fn invalid_environment_never_falls_back_to_repository() {
    let f = Fixture::new();
    let output = f
        .command()
        .env("APPDATA", "relative")
        .env("HOME", "relative")
        .env_remove("XDG_CONFIG_HOME")
        .arg("paths")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("environment")
    );
}

#[test]
fn incremental_index_ignores_reconciles_and_isolates_projects() {
    let f = Fixture::new();
    let a = f.0.join("checkout a");
    let b = f.0.join("checkout b");
    for root in [&a, &b] {
        fs::create_dir(root).unwrap();
    }
    let invoke = |root: &std::path::Path, args: &[&str], code: i32| {
        let out = f.command().current_dir(root).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    fs::write(a.join("λ.txt"), "sample red").unwrap();
    fs::write(a.join("z.txt"), "sample blue").unwrap();
    fs::write(a.join(".gitignore"), "*.tmp\n!keep.tmp\n").unwrap();
    fs::write(a.join(".contextsqueezeignore"), "private.txt\n").unwrap();
    fs::create_dir(a.join("vendor")).unwrap();
    for name in ["secret.tmp", "private.txt", "vendor/third.txt", "keep.tmp"] {
        fs::write(a.join(name), "sample").unwrap();
    }
    fs::write(a.join("large"), vec![b'a'; 1024 * 1024 + 1]).unwrap();
    fs::write(a.join("binary"), b"sample\0").unwrap();
    fs::write(a.join("malformed"), [0xff]).unwrap();
    assert!(invoke(&a, &["index"], 0).contains("files=3 changed=3 removed=0"));
    assert_eq!(
        invoke(&a, &["search", "sample"], 0),
        "\"keep.tmp\"\n\"z.txt\"\n\"λ.txt\"\n"
    );
    assert!(invoke(&a, &["index"], 0).contains("changed=0 removed=0"));
    fs::write(a.join("λ.txt"), "sample tan").unwrap();
    fs::remove_file(a.join("z.txt")).unwrap();
    fs::rename(a.join("keep.tmp"), a.join("now.tmp")).unwrap();
    assert!(invoke(&a, &["index"], 0).contains("changed=1 removed=2"));
    assert!(invoke(&a, &["search", "red"], 0).is_empty());
    assert_eq!(invoke(&a, &["search", "tan"], 0), "\"λ.txt\"\n");
    fs::write(a.join(".gitignore"), vec![b'x'; 65537]).unwrap();
    invoke(&a, &["index"], 1);
    assert_eq!(invoke(&a, &["search", "tan"], 0), "\"λ.txt\"\n");
    invoke(&b, &["search", "sample"], 1);
    fs::write(b.join("b"), "sample separate").unwrap();
    invoke(&b, &["index"], 0);
    assert!(invoke(&a, &["clean"], 0).contains("removed=1"));
    invoke(&a, &["gc"], 0);
    assert!(invoke(&a, &["search", "sample"], 0).is_empty());
    assert_eq!(invoke(&b, &["search", "sample"], 0), "\"b\"\n");
    assert_eq!(fs::read(a.join("λ.txt")).unwrap(), b"sample tan");
}

#[cfg(unix)]
#[test]
fn scanner_skips_external_links_and_preserves_snapshot_on_unsafe_ignore_file() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let root = f.0.join("repo");
    fs::create_dir(&root).unwrap();
    let private = f.0.join("outside");
    fs::write(&private, "outside").unwrap();
    fs::write(root.join("inside"), "inside").unwrap();
    symlink(&private, root.join("file-link")).unwrap();
    symlink(&f.0, root.join("dir-link")).unwrap();
    let invoke = |args: &[&str]| f.command().current_dir(&root).args(args).output().unwrap();
    assert!(invoke(&["index"]).status.success());
    let out = invoke(&["search", "outside"]);
    assert!(out.status.success() && out.stdout.is_empty());
    symlink(&private, root.join(".contextsqueezeignore")).unwrap();
    assert_eq!(invoke(&["index"]).status.code(), Some(1));
    assert_eq!(invoke(&["search", "inside"]).stdout, b"\"inside\"\n");
}

#[test]
fn inspect_is_scoped_to_indexed_keys_and_escapes_names() {
    let f = Fixture::new();
    let root = f.0.join("repo");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("main.ts"),
        "import './util';\nexport function greet() {}",
    )
    .unwrap();
    fs::write(root.join("util.ts"), "export const x = 42;").unwrap();
    fs::write(root.join("notes.txt"), "searchable").unwrap();
    fs::create_dir(root.join("module space")).unwrap();
    fs::write(root.join("module space/λ.rs"), "fn greeting_λ() {}").unwrap();
    let invoke = |args: &[&str]| f.command().current_dir(&root).args(args).output().unwrap();
    assert!(invoke(&["index"]).status.success());
    let out = invoke(&["inspect", "main.ts"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("import \"./util\" -> \"util.ts\""));
    assert!(text.contains("function \"greet\""));
    let unicode = invoke(&["inspect", "module space/λ.rs"]);
    assert!(unicode.status.success());
    let text = String::from_utf8(unicode.stdout).unwrap();
    assert!(text.starts_with("analysis=parsed\n"));
    assert!(text.contains("function \"greeting_λ\""));
    assert_eq!(
        invoke(&["inspect", "notes.txt"]).stdout,
        b"analysis=unsupported\n"
    );
    assert_eq!(invoke(&["inspect", "../outside"]).status.code(), Some(1));
    assert_eq!(invoke(&["inspect"]).status.code(), Some(2));
}

#[test]
fn git_is_optional_and_file_filter_is_an_exact_index_key() {
    let f = Fixture::new();
    assert_eq!(f.run(&["git"], 0).stdout, b"git=absent\n");
    f.run(&["git", "../escape"], 2);
    f.run(&["git", "file", "extra"], 2);
    let root = f.0.join("checkout");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let result = Command::new("git")
            .current_dir(&root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", f.0.join("missing-config"))
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    };
    let invoke = |args: &[&str]| {
        let output = f.command().current_dir(&root).args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-b", "fixture"]);
    fs::write(root.join("one"), "sensitive file contents").unwrap();
    fs::write(root.join("two"), "data").unwrap();
    git(&["add", "one", "two"]);
    git(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "-m",
        "sensitive message",
    ]);
    fs::write(root.join("one"), "modified").unwrap();
    fs::write(root.join("other"), "new").unwrap();
    let out = invoke(&["git", "one"]);
    assert!(out.contains("branch=\"fixture\""));
    assert!(out.contains("unstaged=modified"));
    assert!(out.contains("together 1 \"one\" \"two\""));
    assert!(!out.contains("sensitive") && !out.contains("other"));
    assert!(invoke(&["git", "unknown"]).contains("changes=0 partial_status=false revisions=0"));
    let context = invoke(&["context", "modified"]);
    let seed = context
        .lines()
        .find(|line| line.starts_with("evidence \"one\""))
        .unwrap();
    assert!(seed.contains("current_change: true") && seed.contains("recent_revision: true"));
    let related = context
        .lines()
        .find(|line| line.starts_with("evidence \"two\""))
        .unwrap();
    assert!(related.contains("co_changes: 1") && related.contains("lexical_terms: 0"));
}
