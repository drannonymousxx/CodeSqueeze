use crate::{Corpus, Error, Result, runners::Mode};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Success,
    Partial,
    Failure,
    Timeout,
    InfrastructureFailure,
    ProductFailure,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Metrics {
    pub input_bytes: Option<usize>,
    pub output_bytes: Option<usize>,
    pub context_bytes: Option<usize>,
    pub retrieved_bytes: Option<usize>,
    pub input_tokens_reported: Option<u64>,
    pub output_tokens_reported: Option<u64>,
    pub input_tokens_estimated: Option<u64>,
    pub output_tokens_estimated: Option<u64>,
    pub wall_time_us: Option<u64>,
    pub index_time_us: Option<u64>,
    pub preparation_time_us: Option<u64>,
    pub session_save_time_us: Option<u64>,
    pub stale_check_time_us: Option<u64>,
    pub stale_check_passed: Option<bool>,
    pub retrieval_time_us: Option<u64>,
    pub compression_time_us: Option<u64>,
    pub cpu_time_us: Option<u64>,
    pub peak_memory_bytes: Option<u64>,
    pub tool_calls: Option<u64>,
    pub context_retrievals: Option<u64>,
    pub tests_total: Option<usize>,
    pub tests_passed: Option<usize>,
    pub tests_failed: Option<usize>,
    pub task_success: Option<bool>,
    pub critical_truncated: Option<bool>,
    pub expected_items: Option<usize>,
    pub found_items: Option<usize>,
    pub returned_paths: Option<usize>,
    pub relevant_paths: Option<usize>,
    pub first_relevant_rank: Option<usize>,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Trial {
    pub task: String,
    pub kind: &'static str,
    pub repository: Option<String>,
    pub repository_commit: Option<String>,
    pub mode: Mode,
    pub budget: Option<usize>,
    pub trial: u8,
    pub status: Status,
    pub metrics: Metrics,
}

// A worker returns only measurements. Identity strings come from the parent corpus.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub repository_commit: Option<String>,
    pub metrics: Metrics,
}

impl Trial {
    /// Apply the bounded result from a completed local trial.
    pub fn accept(&mut self, observation: Observation) {
        self.repository_commit = observation
            .repository_commit
            .filter(|hash| digest(hash, 40));
        self.metrics = observation.metrics;
        if let (Some(found), Some(expected)) =
            (self.metrics.found_items, self.metrics.expected_items)
        {
            self.checked(found, expected);
        }
    }

    pub(crate) fn checked(&mut self, found: usize, expected: usize) {
        self.metrics.expected_items = Some(expected);
        self.metrics.found_items = Some(found);
        self.metrics.task_success = Some(found == expected);
        self.status = if found == expected {
            Status::Success
        } else if found == 0 {
            Status::Failure
        } else {
            Status::Partial
        };
    }
}

#[derive(Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub benchmark_id: String,
    pub corpus_version: u32,
    pub corpus_blake3: String,
    pub benchmark_class: &'static str,
    pub product_version: &'static str,
    pub product_commit: Option<String>,
    pub os: &'static str,
    pub arch: &'static str,
    pub logical_cpus: Option<usize>,
    pub timestamp_unix_seconds: Option<u64>,
    pub timeout_ms: u64,
    pub trials_per_case: u8,
    pub agent_experiment_blake3: Option<String>,
    pub trials: Vec<Trial>,
}

impl Report {
    pub fn new(corpus: &Corpus, class: &'static str, commit: Option<String>, trials: u8) -> Self {
        Self {
            schema_version: 1,
            benchmark_id: corpus.benchmark_id.clone(),
            corpus_version: corpus.corpus_version,
            corpus_blake3: crate::corpus_hash(),
            benchmark_class: class,
            product_version: env!("CARGO_PKG_VERSION"),
            product_commit: commit,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            logical_cpus: std::thread::available_parallelism().ok().map(usize::from),
            timestamp_unix_seconds: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs()),
            timeout_ms: corpus.timeout_ms,
            trials_per_case: trials,
            agent_experiment_blake3: None,
            trials: Vec::new(),
        }
    }

    pub fn markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# ContextSqueeze benchmark\n\nClass {} on {} {}. Corpus v{}.\n\nCorpus BLAKE3 {}.\n",
            self.benchmark_class, self.os, self.arch, self.corpus_version, self.corpus_blake3
        );
        let _ = writeln!(
            out,
            "Task, platform and runner IDs refer to the published fixture. Times are medians and nearest-rank p95 in milliseconds. A dash means unavailable.\n"
        );
        out.push_str("| Task | Budget (B) | Runner | Trials | Success | Partial | Failure | Timeout | Infra | Product | Median / p95 (ms) | Median delivered (B) | Median recall | Median reported input / output tokens |\n|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for row in &self.trials {
            groups
                .entry((&row.task, row.budget, row.mode))
                .or_default()
                .push(row);
        }
        for ((task, budget, mode), rows) in &groups {
            let count = |status| rows.iter().filter(|r| r.status == status).count();
            let field = |extract: fn(&Metrics) -> Option<u64>| {
                median(rows.iter().filter_map(|r| extract(&r.metrics)))
                    .map_or("-".into(), |n| format!("{n}"))
            };
            let times: Vec<_> = rows.iter().filter_map(|r| r.metrics.wall_time_us).collect();
            let percentiles = match (median(times.iter().copied()), percentile(times, 95)) {
                (Some(mid), Some(tail)) => {
                    format!("{:.3} / {:.3}", mid / 1000.0, tail as f64 / 1000.0)
                }
                _ => "-".into(),
            };
            let delivered = delivery(rows).map_or("-".into(), |n| format!("{n}"));
            let recall = median(
                rows.iter()
                    .filter_map(|r| r.metrics.recall.map(|v| (v * 1000.0).round() as u64)),
            )
            .map_or("-".into(), |v| format!("{:.1}%", v / 10.0));
            let _ = writeln!(
                out,
                "| {task} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {percentiles} | {delivered} | {recall} | {} / {} |",
                budget.map_or("-".into(), |b| b.to_string()),
                mode.label(),
                rows.len(),
                count(Status::Success),
                count(Status::Partial),
                count(Status::Failure),
                count(Status::Timeout),
                count(Status::InfrastructureFailure),
                count(Status::ProductFailure),
                field(|m| m.input_tokens_reported),
                field(|m| m.output_tokens_reported)
            );
        }
        out.push_str("\n## Paired byte comparisons\n\nReduction uses the ratio of delivered-byte medians. Check success and recall above before interpreting a reduction.\n\n");
        out.push_str("| Task | Budget (B) | ContextSqueeze reduction |\n|---|---:|---:|\n");
        for ((task, budget, mode), baseline) in &groups {
            if *mode != Mode::Baseline {
                continue;
            }
            let Some(other) = groups.get(&(*task, *budget, Mode::ContextSqueeze)) else {
                continue;
            };
            let reduction = match (delivery(baseline), delivery(other)) {
                (Some(base), Some(current)) if base > 0.0 => {
                    format!("{:.2}%", 100.0 * (1.0 - current / base))
                }
                _ => "-".into(),
            };
            let _ = writeln!(
                out,
                "| {task} | {} | {reduction} |",
                budget.map_or("-".into(), |b| b.to_string())
            );
        }
        out
    }
}

fn delivery(rows: &[&Trial]) -> Option<f64> {
    median(
        rows.iter()
            .filter_map(|r| r.metrics.context_bytes.or(r.metrics.output_bytes))
            .map(|n| n as u64),
    )
}

fn median(iter: impl Iterator<Item = u64>) -> Option<f64> {
    let mut values: Vec<_> = iter.collect();
    values.sort_unstable();
    let mid = values.len() / 2;
    let upper = *values.get(mid)? as f64;
    Some(if values.len().is_multiple_of(2) {
        (values[mid - 1] as f64 + upper) / 2.0
    } else {
        upper
    })
}

fn percentile(mut values: Vec<u64>, percent: usize) -> Option<u64> {
    values.sort_unstable();
    let rank = (values.len() * percent).div_ceil(100);
    values.get(rank.saturating_sub(1)).copied()
}

/// Submitted navigation answers and measurements from a separately operated model client.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentExchange {
    pub schema_version: u32,
    pub corpus_blake3: String,
    pub experiment_blake3: String,
    pub trials: Vec<AgentTrial>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentTrial {
    task: String,
    mode: Mode,
    trial: u8,
    outcome: AgentOutcome,
    answer: Option<Answer>,
    context_bytes: Option<usize>,
    input_tokens_reported: Option<u64>,
    output_tokens_reported: Option<u64>,
    input_tokens_estimated: Option<u64>,
    output_tokens_estimated: Option<u64>,
    wall_time_us: Option<u64>,
    tool_calls: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AgentOutcome {
    Answered,
    NoAnswer,
    Timeout,
    InfrastructureFailure,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    source: String,
    value: i64,
}

pub(crate) fn digest(raw: &str, len: usize) -> bool {
    raw.len() == len
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl AgentExchange {
    pub fn grade(self, corpus: &Corpus) -> Result<Report> {
        if self.schema_version != 1
            || self.corpus_blake3 != crate::corpus_hash()
            || !digest(&self.experiment_blake3, 64)
            || !(1..=300).contains(&self.trials.len())
        {
            return Err(Error::Exchange);
        }
        let mut report = Report::new(corpus, "agent", None, 0);
        report.agent_experiment_blake3 = Some(self.experiment_blake3);
        let mut seen = std::collections::BTreeSet::new();
        for record in self.trials {
            let expected = corpus
                .agent_tasks
                .iter()
                .find(|case| case.id == record.task)
                .ok_or(Error::Exchange)?;
            if !(1..=25).contains(&record.trial)
                || !seen.insert((expected.id.as_str(), record.mode, record.trial))
                || (matches!(record.outcome, AgentOutcome::Answered) != record.answer.is_some())
            {
                return Err(Error::Exchange);
            }
            let mut trial = Trial {
                task: expected.id.clone(),
                kind: "navigation",
                repository: Some(expected.repository.clone()),
                repository_commit: None,
                mode: record.mode,
                budget: None,
                trial: record.trial,
                status: Status::Failure,
                metrics: Metrics {
                    context_bytes: record.context_bytes,
                    input_tokens_reported: record.input_tokens_reported,
                    output_tokens_reported: record.output_tokens_reported,
                    input_tokens_estimated: record.input_tokens_estimated,
                    output_tokens_estimated: record.output_tokens_estimated,
                    wall_time_us: record.wall_time_us,
                    tool_calls: record.tool_calls,
                    ..Metrics::default()
                },
            };
            match record.outcome {
                AgentOutcome::Answered => {
                    let answer = record.answer.ok_or(Error::Exchange)?;
                    let verified = usize::from(answer.source == expected.source)
                        + usize::from(answer.value == expected.value);
                    trial.checked(verified, 2);
                }
                AgentOutcome::NoAnswer => trial.checked(0, 2),
                AgentOutcome::Timeout => trial.status = Status::Timeout,
                AgentOutcome::InfrastructureFailure => trial.status = Status::InfrastructureFailure,
            }
            report.trials.push(trial);
        }
        report
            .trials
            .sort_by(|a, b| (&a.task, a.mode, a.trial).cmp(&(&b.task, b.mode, b.trial)));
        Ok(report)
    }
}
