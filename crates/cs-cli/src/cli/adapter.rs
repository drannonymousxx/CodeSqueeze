use super::Error;
use cs_adapter_api::{Change, HostAdapter};
use cs_adapter_codex::{Codex, Detection, State};
use std::{
    ffi::{OsStr, OsString},
    io::Write,
    path::PathBuf,
};

pub(super) fn dispatch(
    command: &str,
    mut args: impl Iterator<Item = OsString>,
    out: &mut impl Write,
) -> Result<(), Error> {
    let first = args.next();
    if command != "setup" && first.as_deref() != Some(OsStr::new("codex")) {
        return Err(Error::Usage);
    }
    let mut first_flag = first.filter(|value| value != "codex");
    let mut root = None;
    let mut preview = false;
    if command == "setup" {
        while let Some(flag) = first_flag.take().or_else(|| args.next()) {
            match flag.to_str() {
                Some("--root") if root.is_none() => {
                    root = Some(PathBuf::from(args.next().ok_or(Error::Usage)?));
                }
                Some("--dry-run") if !preview => preview = true,
                _ => return Err(Error::Usage),
            }
        }
    } else if args.next().is_some() {
        return Err(Error::Usage);
    }
    let adapter = Codex::discover().map_err(Error::Adapter)?;
    match command {
        "detect" => render(out, adapter.detect(), &adapter),
        "doctor" => render(out, adapter.doctor(), &adapter),
        "setup" => {
            let root = root.unwrap_or_else(|| PathBuf::from("."));
            let proposed = adapter.preview(&root).map_err(Error::Adapter)?;
            match proposed {
                Change::Updated => writeln!(out,
                    "Codex setup will back up config.toml and write the managed contextsqueeze MCP entry for checkout {:?}.", root),
                Change::Unchanged => writeln!(out, "Codex setup found the same managed MCP entry."),
            }.map_err(Error::Output)?;
            out.flush().map_err(Error::Output)?;
            if preview {
                return Ok(());
            }
            let changed = adapter.install(&root).map_err(Error::Adapter)?;
            writeln!(
                out,
                "Codex setup {}. MCP initialized and the project tool responded.",
                if changed == Change::Updated {
                    "applied"
                } else {
                    "unchanged"
                }
            )
            .map_err(Error::Output)
        }
        "uninstall" => {
            let changed = adapter.uninstall().map_err(Error::Adapter)?;
            writeln!(
                out,
                "Codex uninstall {}.",
                if changed == Change::Updated {
                    "removed the managed entry"
                } else {
                    "found no managed entry"
                }
            )
            .map_err(Error::Output)
        }
        "restore" => {
            let changed = adapter.restore().map_err(Error::Adapter)?;
            writeln!(
                out,
                "Codex restore {}.",
                if changed == Change::Updated {
                    "restored the preceding config"
                } else {
                    "found the preceding config already in place"
                }
            )
            .map_err(Error::Output)
        }
        _ => Err(Error::Usage),
    }
}

fn render(out: &mut impl Write, detection: Detection, adapter: &Codex) -> Result<(), Error> {
    let caps = adapter.capabilities();
    let state = match detection.state {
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
    writeln!(
        out,
        "codex={} integration={} home={:?}",
        if detection.available {
            "available"
        } else {
            "unavailable"
        },
        state,
        detection.home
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
    if matches!(
        detection.state,
        State::MissingExecutable | State::StaleExecutable | State::InvalidRoot
    ) {
        writeln!(
            out,
            "Run contextsqueeze setup codex --root DIRECTORY from the current installation."
        )
        .map_err(Error::Output)?;
    }
    Ok(())
}
