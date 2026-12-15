//! Reproducible offline benchmarks over ContextSqueeze's public library boundaries.
#![forbid(unsafe_code)]
mod corpus;
mod metrics;
mod runners;

pub use corpus::{Corpus, SOURCE};
pub use metrics::{AgentExchange, Observation, Report, Status, Trial};
pub use runners::{Mode, Workload, suite, trial};

use std::io;

/// Content-free errors suitable for the benchmark command.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid or unsupported benchmark manifest")]
    Corpus,
    #[error("invalid or unsupported benchmark exchange")]
    Exchange,
    #[error("fixture storage or process operation failed")]
    Io(#[from] io::Error),
    #[error("fixture Git operation failed")]
    Git(#[from] git2::Error),
    #[error("ContextSqueeze project operation failed")]
    Product(#[from] cs_core::IndexError),
    #[error("ContextSqueeze compression failed")]
    Compression(#[from] cs_compress::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Hash of the exact corpus after normalizing checkout line endings.
pub fn corpus_hash() -> String {
    blake3::hash(SOURCE.replace("\r\n", "\n").as_bytes())
        .to_hex()
        .to_string()
}
