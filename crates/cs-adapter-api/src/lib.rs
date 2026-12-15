//! Operations shared by local host adapters.
#![deny(unsafe_code)]

pub mod json_patch;
pub mod probe;
pub mod storage;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

use std::path::Path;

/// Tools furnished by the shared release MCP server.
pub const MCP_TOOLS: &[&str] = &[
    "context",
    "search",
    "symbol",
    "project",
    "session_save",
    "session_resume",
    "session_forget",
];

/// Features the adapter provides. Connectivity is reported separately by doctor.
#[derive(Clone, Copy)]
pub struct Capabilities {
    pub transport: &'static str,
    pub tools: &'static [&'static str],
    pub operations: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Updated,
    Unchanged,
}

pub trait HostAdapter {
    type Detection;
    type Backup;
    type Error: std::error::Error;

    fn capabilities(&self) -> Capabilities;
    fn detect(&self) -> Self::Detection;
    fn preview(&self, root: &Path) -> Result<Change, Self::Error>;
    fn install(&self, root: &Path) -> Result<Change, Self::Error>;
    fn doctor(&self) -> Self::Detection;
    fn uninstall(&self) -> Result<Change, Self::Error>;
    fn config_backup(&self) -> Result<Self::Backup, Self::Error>;
    fn restore(&self) -> Result<Change, Self::Error>;
}
