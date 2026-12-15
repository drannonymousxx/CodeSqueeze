use super::Error;
use cs_core::{
    AppPaths, diagnose,
    project::Project,
    retrieval::{self, Request},
};
use std::{ffi::OsString, io::Write, path::Path, sync::atomic::AtomicBool};

pub(super) fn run(
    mut args: impl Iterator<Item = OsString>,
    out: &mut impl Write,
) -> Result<(), Error> {
    let task = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or(Error::Usage)?;
    let mut budget = None;
    let mut continuation = None;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .and_then(|arg| arg.into_string().ok())
            .ok_or(Error::Usage)?;
        match flag.to_str() {
            Some("--budget") if budget.is_none() => {
                budget = Some(value.parse().map_err(|_| Error::Usage)?)
            }
            Some("--continue") if continuation.is_none() => continuation = Some(value),
            _ => return Err(Error::Usage),
        }
    }
    let request = Request {
        task: &task,
        budget: budget.unwrap_or(retrieval::DEFAULT_BUDGET),
        continuation: continuation.as_deref(),
        weights: Default::default(),
    };
    request.validate().map_err(|_| Error::Usage)?;
    let paths = AppPaths::discover().map_err(Error::Application)?;
    diagnose(&paths).map_err(Error::Application)?;
    let project = Project::locate(&paths, Path::new(".")).map_err(Error::Index)?;
    let page = project
        .context(&request, &AtomicBool::new(false))
        .map_err(Error::Index)?;
    writeln!(out, "ranking={} indexed_files={} source_bytes={} candidates_limited={} source_changed={} git_unavailable={} recommend_source={}",
        retrieval::RANKING_VERSION, page.indexed_files, page.used_bytes, page.candidates_limited,
        page.source_changed, page.git_unavailable, page.recommend_source).map_err(Error::Output)?;
    for evidence in page.evidence {
        writeln!(out, "evidence {:?} {}..{} score={} syntax_boundary={} parsed={} truncated={} {:?}\nsource {:?}",
            evidence.path, evidence.range.start, evidence.range.end, evidence.score, evidence.syntax_boundary,
            evidence.parsed, evidence.truncated, evidence.signals, evidence.text).map_err(Error::Output)?;
    }
    if let Some(handle) = page.continuation {
        writeln!(out, "continuation={handle}").map_err(Error::Output)?;
    }
    Ok(())
}
