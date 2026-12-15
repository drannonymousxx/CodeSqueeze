use super::Error;
use cs_adapter_api::{Change, HostAdapter};
use cs_adapter_claude::Claude;
use cs_adapter_codex::{Codex, Detection as CodexDetection, State};
use cs_adapter_gemini::Gemini;
use std::{ffi::OsString, io::Write, path::PathBuf};

struct Report {
    available: bool,
    home: PathBuf,
    label: &'static str,
    repair: bool,
}

impl From<CodexDetection> for Report {
    fn from(detection: CodexDetection) -> Self {
        let label = match detection.state {
            State::NotConfigured => "not-configured",
            State::Configured => "configured",
            State::Healthy => "healthy",
            State::MissingExecutable => "missing-executable",
            State::StaleExecutable => "stale-executable",
            State::InvalidRoot => "invalid-root",
            State::MalformedEntry => "malformed-entry",
            State::UserOwnedOrEdited => "user-owned-or-edited",
            State::InvalidConfig => "invalid-config",
            State::Unreadable => "unreadable",
            State::InvalidBackup => "invalid-backup",
            State::RecoveryRequired => "recovery-required",
            State::McpFailed => "mcp-failed",
        };

        Self {
            available: detection.available,
            home: detection.home,
            label,
            repair: matches!(
                detection.state,
                State::MissingExecutable | State::StaleExecutable | State::InvalidRoot
            ),
        }
    }
}

impl From<cs_adapter_claude::Detection> for Report {
    fn from(detection: cs_adapter_claude::Detection) -> Self {
        use cs_adapter_claude::State as ClaudeState;
        let label = match detection.state {
            ClaudeState::NotConfigured => "not-configured",
            ClaudeState::Configured => "configured",
            ClaudeState::Healthy => "healthy",
            ClaudeState::MissingExecutable => "missing-executable",
            ClaudeState::StaleExecutable => "stale-executable",
            ClaudeState::InvalidRoot => "invalid-root",
            ClaudeState::Conflict => "user-owned-or-edited",
            ClaudeState::InvalidConfig => "invalid-config",
            ClaudeState::InvalidBackup => "invalid-backup",
            ClaudeState::Unreadable => "unreadable",
            ClaudeState::RecoveryRequired => "recovery-required",
            ClaudeState::McpFailed => "mcp-failed",
        };
        Self {
            available: detection.available,
            home: detection.home,
            label,
            repair: matches!(
                detection.state,
                ClaudeState::MissingExecutable
                    | ClaudeState::StaleExecutable
                    | ClaudeState::InvalidRoot
            ),
        }
    }
}

struct Host {
    key: &'static str,
    name: &'static str,
    config: &'static str,
}

impl From<cs_adapter_gemini::Detection> for Report {
    fn from(detection: cs_adapter_gemini::Detection) -> Self {
        Self {
            available: detection.available,
            home: detection.home,
            label: detection.label,
            repair: detection.repair,
        }
    }
}

fn adapter_error(error: impl std::error::Error + 'static) -> Error {
    Error::Adapter(Box::new(error))
}

pub(super) fn dispatch(
    command: &str,
    mut args: impl Iterator<Item = OsString>,
    out: &mut impl Write,
) -> Result<(), Error> {
    let first = args.next();
    let key = match first.as_deref().and_then(|value| value.to_str()) {
        Some("codex") => "codex",
        Some("claude") => "claude",
        Some("gemini") => "gemini",
        _ if command == "setup" => "codex",
        _ => return Err(Error::Usage),
    };
    let mut first_flag = first.filter(|value| value != key);
    let mut root = None;
    let mut preview = false;
    if command == "setup" || key == "claude" {
        while let Some(flag) = first_flag.take().or_else(|| args.next()) {
            match flag.to_str() {
                Some("--root") if root.is_none() => {
                    root = Some(PathBuf::from(args.next().ok_or(Error::Usage)?));
                }
                Some("--dry-run") if command == "setup" && !preview => preview = true,
                _ => return Err(Error::Usage),
            }
        }
    } else if args.next().is_some() {
        return Err(Error::Usage);
    }
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    if key == "gemini" {
        let host = Host {
            key,
            name: "Gemini CLI",
            config: "settings.json",
        };
        let adapter = Gemini::discover().map_err(adapter_error)?;
        run(command, &root, preview, host, adapter, out)
    } else if key == "claude" {
        let host = Host {
            key,
            name: "Claude Code",
            config: ".claude.json",
        };
        let adapter = Claude::discover(root.clone()).map_err(adapter_error)?;
        run(command, &root, preview, host, adapter, out)
    } else {
        let host = Host {
            key,
            name: "Codex",
            config: "config.toml",
        };
        let adapter = Codex::discover().map_err(adapter_error)?;
        run(command, &root, preview, host, adapter, out)
    }
}

fn run<A: HostAdapter<Backup = bool>>(
    command: &str,
    root: &std::path::Path,
    preview: bool,
    host: Host,
    adapter: A,
    out: &mut impl Write,
) -> Result<(), Error>
where
    A::Error: 'static,
    A::Detection: Into<Report>,
{
    let name = host.name;
    match command {
        "detect" | "doctor" => {
            let report: Report = if command == "doctor" {
                adapter.doctor()
            } else {
                adapter.detect()
            }
            .into();
            let caps = adapter.capabilities();
            writeln!(
                out,
                "{}={} integration={} home={:?}",
                host.key,
                if report.available {
                    "available"
                } else {
                    "unavailable"
                },
                report.label,
                report.home
            )
            .map_err(Error::Output)?;
            writeln!(
                out,
                "transport={} tools={} operations={} restore_available={}",
                caps.transport,
                caps.tools.join(","),
                caps.operations.join(","),
                adapter.config_backup().is_ok_and(|exists| exists)
            )
            .map_err(Error::Output)?;
            if report.repair {
                writeln!(
                    out,
                    "Run contextsqueeze setup {} --root DIRECTORY from the current installation.",
                    host.key
                )
                .map_err(Error::Output)?;
            }
            Ok(())
        }
        "setup" => {
            let proposed = adapter.preview(root).map_err(adapter_error)?;
            if host.key == "gemini" {
                writeln!(out, "The user-scope registration is visible across Gemini CLI sessions and points to one checkout.")
                    .map_err(Error::Output)?;
            }
            match proposed {
                Change::Updated => writeln!(out, "{name} setup will back up {} and write the managed contextsqueeze MCP entry for checkout {:?}.", host.config, root),
                Change::Unchanged => writeln!(out, "{name} setup found the same managed MCP entry."),
            }.map_err(Error::Output)?;
            out.flush().map_err(Error::Output)?;
            if preview {
                return Ok(());
            }
            let changed = adapter.install(root).map_err(adapter_error)?;
            writeln!(
                out,
                "{name} setup {}. MCP initialized and the project tool responded.",
                if changed == Change::Updated {
                    "applied"
                } else {
                    "unchanged"
                }
            )
            .map_err(Error::Output)
        }
        "uninstall" => {
            let changed = adapter.uninstall().map_err(adapter_error)?;
            writeln!(
                out,
                "{name} uninstall {}.",
                if changed == Change::Updated {
                    "removed the managed entry"
                } else {
                    "found no managed entry"
                }
            )
            .map_err(Error::Output)
        }
        "restore" => {
            let changed = adapter.restore().map_err(adapter_error)?;
            let message = match (host.key, changed) {
                ("codex", Change::Updated) => "restored the preceding config",
                ("codex", Change::Unchanged) => "found the preceding config already in place",
                (_, Change::Updated) => "restored the preceding MCP registration",
                (_, Change::Unchanged) => "found the preceding MCP registration already in place",
            };
            writeln!(out, "{name} restore {message}.").map_err(Error::Output)
        }
        _ => Err(Error::Usage),
    }
}
