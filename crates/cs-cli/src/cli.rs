mod adapter;
mod context;
use cs_core::{AppPaths, ConfigSource, diagnose};
use std::{
    ffi::OsString,
    fmt,
    io::{self, Write},
};

fn write_help(out: &mut impl Write) -> io::Result<()> {
    use cs_core::retrieval::{DEFAULT_BUDGET, MAX_BUDGET, MIN_BUDGET};
    writeln!(
        out,
        "Usage: contextsqueeze [COMMAND]

Commands:
  version    Show the application version
  paths      Show global configuration and data locations
  doctor     Validate local configuration and inspect the data directory
  detect codex|claude|gemini
             Report host availability and ContextSqueeze configuration
  setup [codex|claude|gemini] [--root DIRECTORY] [--dry-run]
             Configure a host to launch the local ContextSqueeze server
  doctor codex|claude|gemini
             Check the host configuration and verify MCP connectivity
  uninstall codex|claude|gemini
             Remove the managed MCP entry
  restore codex|claude|gemini
             Restore the configuration from before the last adapter mutation
  index      Refresh the index for the current directory
  search Q   Find indexed paths matching one literal phrase
  context Q [--budget BYTES] [--continue HANDLE]
             Retrieve ranked source with provenance and a continuation
             Source budget: {MIN_BUDGET}–{MAX_BUDGET} bytes (default {DEFAULT_BUDGET})
  mcp [--root DIRECTORY]
             Serve repository tools over MCP stdio
  inspect P  Show syntax and imports for an indexed relative path
  git [P]    Show Git changes, recent revisions and co-changes, optionally for a path
  clean      Clear the current directory's index and session handoffs
  gc         Prune session handoffs and reclaim unused index space

Options:
  -h, --help    Show this help
  --version     Show the application version"
    )
}

pub enum Error {
    Usage,
    Adapter(Box<dyn std::error::Error>),
    Application(cs_core::Error),
    Index(cs_core::IndexError),
    Git(cs_core::git::Error),
    Output(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => f.write_str("invalid command or arguments. Run contextsqueeze --help"),
            Self::Adapter(error) => error.fmt(f),
            Self::Application(error) => error.fmt(f),
            Self::Index(error) => error.fmt(f),
            Self::Git(error) => error.fmt(f),
            Self::Output(error) => write!(f, "write output: {}", error.kind()),
        }
    }
}

pub fn run(args: impl Iterator<Item = OsString>, out: &mut impl Write) -> Result<(), Error> {
    let mut args = args.peekable();
    let first = args.next();
    if let Some(command @ ("setup" | "detect" | "uninstall" | "restore")) =
        first.as_deref().and_then(|s| s.to_str())
    {
        return adapter::dispatch(command, args, out);
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("doctor")) && args.peek().is_some() {
        return adapter::dispatch("doctor", args, out);
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("mcp")) {
        let root = match args.next() {
            None => std::path::PathBuf::from("."),
            Some(flag) if flag == "--root" => args
                .next()
                .map(std::path::PathBuf::from)
                .ok_or(Error::Usage)?,
            _ => return Err(Error::Usage),
        };
        if args.next().is_some() {
            return Err(Error::Usage);
        }
        let paths = AppPaths::discover().map_err(Error::Application)?;
        let health = diagnose(&paths).map_err(Error::Application)?;
        let project = cs_core::project::Project::locate(&paths, &root)
            .map_err(Error::Index)?
            .with_session_policy(health.sessions);
        return cs_mcp::serve(project, out).map_err(Error::Output);
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("context")) {
        return context::run(args, out);
    }
    let query = if let Some(op @ ("search" | "inspect")) = first.as_deref().and_then(|s| s.to_str())
    {
        Some(
            args.next()
                .and_then(|s| s.into_string().ok())
                .filter(|s| {
                    !s.trim().is_empty() && s.len() <= if op == "search" { 512 } else { 4096 }
                })
                .ok_or(Error::Usage)?,
        )
    } else if first.as_deref() == Some(std::ffi::OsStr::new("git")) {
        args.next()
            .map(|arg| arg.into_string().map_err(|_| Error::Usage))
            .transpose()?
    } else {
        None
    };
    if args.next().is_some() {
        return Err(Error::Usage);
    }
    let command = first
        .as_deref()
        .map(|s| s.to_str().ok_or(Error::Usage))
        .transpose()?;
    match command {
        Some("git") => {
            if query
                .as_deref()
                .is_some_and(|key| !cs_core::git::valid_key(key))
            {
                return Err(Error::Usage);
            }
            let report = cs_core::git::report(
                std::path::Path::new("."),
                query.as_deref(),
                &std::sync::atomic::AtomicBool::new(false),
            )
            .map_err(Error::Git)?;
            render_git(out, report)
        }
        Some(op @ ("index" | "search" | "clean" | "gc" | "inspect")) => {
            let paths = AppPaths::discover().map_err(Error::Application)?;
            let health = cs_core::diagnose(&paths).map_err(Error::Application)?;
            let project = cs_core::project::Project::locate(&paths, std::path::Path::new("."))
                .map_err(Error::Index)?
                .with_session_policy(health.sessions);
            match (op, query) {
                ("index", _) => {
                    let (stats, changes) = project.index().map_err(Error::Index)?;
                    writeln!(
                        out,
                        "files={} changed={} removed={} visited={} bytes={} analyzed={}",
                        stats.files,
                        changes.changed,
                        changes.removed,
                        stats.visited,
                        stats.bytes,
                        changes.analyzed
                    )
                }
                ("inspect", Some(path)) => {
                    let structure = project.structure(&path).map_err(Error::Index)?;
                    writeln!(out, "analysis={}", structure.status).map_err(Error::Output)?;
                    for fact in structure.facts {
                        write!(
                            out,
                            "{}..{} {} {:?}",
                            fact.start, fact.end, fact.kind, fact.name
                        )
                        .map_err(Error::Output)?;
                        if let Some(target) = fact.target {
                            write!(out, " -> {target:?}").map_err(Error::Output)?;
                        }
                        writeln!(out).map_err(Error::Output)?;
                    }
                    Ok(())
                }
                ("search", Some(q)) => {
                    for path in project.search(&q).map_err(Error::Index)? {
                        writeln!(out, "{path:?}").map_err(Error::Output)?;
                    }
                    Ok(())
                }
                ("clean", _) => writeln!(out, "removed={}", project.clean().map_err(Error::Index)?),
                ("gc", _) => {
                    project.gc().map_err(Error::Index)?;
                    writeln!(out, "Index compacted")
                }
                _ => return Err(Error::Usage),
            }
        }
        None | Some("-h" | "--help" | "help") => write_help(out),
        Some("version" | "--version") => {
            writeln!(out, "contextsqueeze {}", env!("CARGO_PKG_VERSION"))
        }
        Some("paths") => {
            let paths = AppPaths::discover().map_err(Error::Application)?;
            // Debug quoting escapes embedded newlines and terminal control characters.
            writeln!(
                out,
                "config_file = {:?}\ndata_dir = {:?}",
                paths.config_file, paths.data_dir
            )
        }
        Some("doctor") => {
            let paths = AppPaths::discover().map_err(Error::Application)?;
            let report = diagnose(&paths).map_err(Error::Application)?;
            let config = match report.config {
                ConfigSource::Defaults => "built-in defaults (schema 1)",
                ConfigSource::File => "valid file (schema 1)",
            };
            let data = if report.data_exists {
                "present"
            } else {
                "absent"
            };
            writeln!(
                out,
                "Configuration: {config}\nData directory: {data}\nSupported index schema: {}",
                cs_core::project::SCHEMA_VERSION
            )
        }
        _ => return Err(Error::Usage),
    }
    .map_err(Error::Output)
}

fn render_git(out: &mut impl Write, report: Option<cs_core::git::Snapshot>) -> io::Result<()> {
    let Some(report) = report else {
        return writeln!(out, "git=absent");
    };
    writeln!(
        out,
        "branch={:?} head={}",
        report.branch.as_deref().unwrap_or("(detached)"),
        report.head.as_deref().unwrap_or("unborn")
    )?;
    writeln!(
        out,
        "changes={} partial_status={} revisions={} partial_history={} broad_changes={}",
        report.changes.len(),
        report.partial_status,
        report.history.revisions.len(),
        report.history.incomplete,
        report.history.broad_changes
    )?;
    for item in report.changes {
        writeln!(
            out,
            "change {:?} staged={} unstaged={} conflict={}",
            item.path,
            item.staged.unwrap_or("-"),
            item.unstaged.unwrap_or("-"),
            item.conflict
        )?;
    }
    for rev in report.history.revisions {
        writeln!(
            out,
            "commit {} time={} paths={} partial={}",
            rev.id,
            rev.timestamp,
            rev.paths.len(),
            rev.incomplete
        )?;
    }
    let mut pairs: Vec<_> = report.history.pairs.iter().collect();
    pairs.sort_by_key(|(key, count)| (std::cmp::Reverse(**count), *key));
    for ((a, b), count) in pairs.into_iter().take(20) {
        writeln!(out, "together {count} {a:?} {b:?}")?;
    }
    Ok(())
}
