#![forbid(unsafe_code)]
use cs_benchmark::{
    AgentExchange, Corpus, Error, Mode, Report, Result, SOURCE, Status, Workload, suite, trial,
};
use std::{
    env,
    fs::File,
    io::{self, BufWriter, Read, Write},
    path::Path,
    process::{self, Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const USAGE: &str = "Usage: cs-benchmark run json|markdown [--quick] [--commit SHA] [--export NEW_DIRECTORY]\n       cs-benchmark prepare TASK NEW_DIRECTORY\n       cs-benchmark grade json|markdown EXCHANGE.json\n       cs-benchmark corpus\n       cs-benchmark --version";
const CAPTURE: u64 = 64 * 1024;

fn main() -> process::ExitCode {
    match run() {
        Ok(true) => process::ExitCode::SUCCESS,
        Ok(false) => process::ExitCode::from(3),
        Err(message) => {
            eprintln!("{message}");
            process::ExitCode::from(2)
        }
    }
}

fn run() -> std::result::Result<bool, String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.as_slice() == ["--help"] || args.is_empty() {
        println!("{USAGE}");
        return Ok(true);
    }
    if args.as_slice() == ["--version"] {
        println!("cs-benchmark {}", env!("CARGO_PKG_VERSION"));
        return Ok(true);
    }
    let corpus = Corpus::parse(SOURCE).map_err(|e| e.to_string())?;
    if args.as_slice() == ["corpus"] {
        println!("{SOURCE}");
        return Ok(true);
    }
    match args.as_slice() {
        [command, task, directory] if command == "prepare" => {
            let task = corpus
                .agent_tasks
                .iter()
                .find(|case| task == case.id.as_str())
                .ok_or(USAGE)?;
            let fixture = corpus
                .fixture(&task.repository)
                .map_err(|e| e.to_string())?;
            let commit = fixture
                .materialize(Path::new(directory), false)
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::json!({"prompt": task.prompt, "repository_commit": commit})
            );
            Ok(true)
        }
        [command, index, mode, directory] if command == "--worker" => {
            let index = index
                .to_str()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or(USAGE)?;
            let workload = *suite(&corpus).get(index).ok_or(USAGE)?;
            let mode = if mode == "baseline" {
                Mode::Baseline
            } else {
                Mode::ContextSqueeze
            };
            match trial(&corpus, workload, mode, Path::new(directory)) {
                Ok(result) => serde_json::to_writer(io::stdout().lock(), &result)
                    .map_err(|e| e.to_string())?,
                Err(Error::Product(_) | Error::Compression(_)) => process::exit(12),
                Err(_) => process::exit(13),
            }
            Ok(true)
        }
        [command, format, path] if command == "grade" => {
            let format = output_format(format.to_str())?;
            let reader = File::open(path).map_err(|_| "cannot open benchmark exchange")?;
            let mut raw = Vec::new();
            reader
                .take(CAPTURE + 1)
                .read_to_end(&mut raw)
                .map_err(|_| "cannot read benchmark exchange")?;
            if raw.len() as u64 > CAPTURE {
                return Err("exchange exceeds 64 KiB".into());
            }
            let input: AgentExchange =
                serde_json::from_slice(&raw).map_err(|_| "invalid benchmark exchange")?;
            let report = input.grade(&corpus).map_err(|e| e.to_string())?;
            emit(&report, format)?;
            Ok(true)
        }
        [command, format, rest @ ..] if command == "run" => {
            let format = output_format(format.to_str())?;
            let mut trials = corpus.trials;
            let mut commit = None;
            let mut export = None;
            let mut flags = rest.iter();
            let mut quick = false;
            while let Some(flag) = flags.next() {
                match flag.to_str() {
                    Some("--quick") if !quick => {
                        quick = true;
                        trials = 1;
                    }
                    Some("--commit") if commit.is_none() => {
                        let hash = flags.next().and_then(|s| s.to_str()).ok_or(USAGE)?;
                        if hash.len() != 40
                            || !hash
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        {
                            return Err("expected a lowercase 40-character commit hash".into());
                        }
                        commit = Some(hash.to_owned());
                    }
                    Some("--export") if export.is_none() => {
                        export = Some(Path::new(flags.next().ok_or(USAGE)?));
                    }
                    _ => return Err(USAGE.into()),
                }
            }
            let report = execute(&corpus, trials, commit).map_err(|e| e.to_string())?;
            if let Some(path) = export {
                write_export(path, &report)
                    .map_err(|_| "could not export benchmark to a new directory")?;
            }
            emit(&report, format)?;
            Ok(!report.trials.iter().any(|t| {
                matches!(
                    t.status,
                    Status::InfrastructureFailure | Status::Timeout | Status::ProductFailure
                )
            }))
        }
        _ => Err(USAGE.into()),
    }
}

fn write_export(path: &Path, report: &Report) -> io::Result<()> {
    std::fs::create_dir(path)?;
    let mut results = tempfile::NamedTempFile::new_in(path)?;
    let mut summary = tempfile::NamedTempFile::new_in(path)?;
    {
        let mut buffered = BufWriter::new(results.as_file_mut());
        serde_json::to_writer_pretty(&mut buffered, report)?;
        buffered.flush()?;
    }
    summary.write_all(report.markdown().as_bytes())?;
    summary.as_file().sync_all()?;
    results.as_file().sync_all()?;
    summary.persist_noclobber(path.join("report.md"))?;
    // Publish the machine-readable result last so it also marks a complete export.
    results.persist_noclobber(path.join("results.json"))?;
    Ok(())
}

fn output_format(arg: Option<&str>) -> std::result::Result<bool, String> {
    match arg {
        Some("json") => Ok(true),
        Some("markdown") => Ok(false),
        _ => Err(USAGE.into()),
    }
}

fn emit(report: &Report, json: bool) -> std::result::Result<(), String> {
    let mut out = BufWriter::new(io::stdout().lock());
    if json {
        serde_json::to_writer_pretty(&mut out, report)
            .map_err(|_| "benchmark JSON write failed")?;
        writeln!(out).map_err(|_| "benchmark JSON write failed")?;
    } else {
        out.write_all(report.markdown().as_bytes())
            .map_err(|_| "benchmark Markdown write failed")?;
    }
    out.flush()
        .map_err(|_| "benchmark output flush failed".into())
}

fn execute(corpus: &Corpus, count: u8, commit: Option<String>) -> Result<Report> {
    let mut report = Report::new(corpus, "deterministic", commit, count);
    let binary = env::current_exe()?;
    let timeout = Duration::from_millis(corpus.timeout_ms);
    for (index, workload) in suite(corpus).into_iter().enumerate() {
        for number in 1..=count {
            let mut pair = [Mode::Baseline, Mode::ContextSqueeze];
            if number % 2 == 0 {
                pair.reverse();
            }
            for mode in pair {
                report.trials.push(isolated(
                    corpus, workload, mode, number, index, &binary, timeout,
                ));
            }
        }
    }
    report.trials.sort_by(|a, b| {
        (&a.task, a.budget, a.mode, a.trial).cmp(&(&b.task, b.budget, b.mode, b.trial))
    });
    Ok(report)
}

fn isolated(
    corpus: &Corpus,
    workload: Workload,
    mode: Mode,
    number: u8,
    index: usize,
    binary: &Path,
    timeout: Duration,
) -> cs_benchmark::Trial {
    let mut record = workload.record(corpus, mode, number);
    match worker(binary, index, mode, timeout) {
        Ok(observation) => record.accept(observation),
        Err(status) => record.status = status,
    }
    record
}

fn worker(
    binary: &Path,
    index: usize,
    mode: Mode,
    timeout: Duration,
) -> std::result::Result<cs_benchmark::Observation, Status> {
    let failed = |_| Status::InfrastructureFailure;
    let temp = tempfile::Builder::new()
        .prefix("contextsqueeze benchmark ")
        .tempdir()
        .map_err(failed)?;
    let output = temp.path().join("measurements.json");
    let file = File::create_new(&output).map_err(failed)?;
    let mut command = Command::new(binary);
    command
        .arg("--worker")
        .arg(index.to_string())
        .arg(if mode == Mode::Baseline {
            "baseline"
        } else {
            "contextsqueeze"
        })
        .arg(temp.path())
        .current_dir(temp.path())
        .env_clear()
        .env("HOME", temp.path())
        .env("USERPROFILE", temp.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::null());
    #[cfg(windows)]
    for field in ["SYSTEMROOT", "WINDIR"] {
        if let Some(value) = env::var_os(field) {
            command.env(field, value);
        }
    }
    let mut child = command.spawn().map_err(failed)?;
    let status = wait_for_worker(&mut child, timeout)?;
    if !status.success() {
        return Err(if status.code() == Some(12) {
            Status::ProductFailure
        } else {
            Status::InfrastructureFailure
        });
    }
    // The only child is this executable. Its schema emits a single bounded object.
    let mut raw = Vec::new();
    File::open(output)
        .map_err(failed)?
        .take(CAPTURE + 1)
        .read_to_end(&mut raw)
        .map_err(failed)?;
    if raw.len() as u64 > CAPTURE {
        return Err(Status::InfrastructureFailure);
    }
    serde_json::from_slice(&raw).map_err(|_| Status::InfrastructureFailure)
}

fn wait_for_worker(
    child: &mut Child,
    timeout: Duration,
) -> std::result::Result<ExitStatus, Status> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(2)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if result.is_err() {
                    Status::InfrastructureFailure
                } else {
                    Status::Timeout
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_commits_both_reports_and_refuses_an_existing_destination() {
        let fixture = tempfile::tempdir().unwrap();
        let dest = fixture.path().join("résumé report");
        let corpus = Corpus::parse(SOURCE).unwrap();
        let mut report = Report::new(&corpus, "deterministic", None, 1);
        write_export(&dest, &report).unwrap();
        let result = std::fs::read(dest.join("results.json")).unwrap();
        assert_eq!(serde_json::to_vec_pretty(&report).unwrap(), result);
        let summary = std::fs::read_to_string(dest.join("report.md")).unwrap();
        assert_eq!(summary, report.markdown());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2);
        report.trials_per_case = 7;
        assert!(write_export(&dest, &report).is_err());
        assert_eq!(std::fs::read(dest.join("results.json")).unwrap(), result);
    }

    #[test]
    fn worker_timeout_is_classified_and_reaped() {
        if env::var_os("CS_BENCHMARK_SLEEP_FOR_TEST").is_some() {
            thread::sleep(Duration::from_secs(30));
            return;
        }
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "tests::worker_timeout_is_classified_and_reaped"])
            .env("CS_BENCHMARK_SLEEP_FOR_TEST", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert_eq!(
            wait_for_worker(&mut child, Duration::from_millis(5)),
            Err(Status::Timeout)
        );
        assert!(child.try_wait().unwrap().is_some());
    }
}
