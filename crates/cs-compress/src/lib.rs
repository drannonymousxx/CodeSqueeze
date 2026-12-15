//! Deterministic, bounded previews of tool output. Source evidence stays outside this API.
#![forbid(unsafe_code)]
mod json;
mod terminal;
mod text;

use std::borrow::Cow;
use std::ops::Range;

/// Maximum raw input bytes accepted by the compressor.
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
/// Smallest body budget, including any omission markers or JSON envelope.
pub const MIN_BUDGET: usize = 256;
/// Maximum body budget. Report metadata is returned separately.
pub const MAX_BUDGET: usize = 128 * 1024;
/// Bump when the layout or selection order changes.
pub const VERSION: u16 = 1;

/// Interpretation of the supplied output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Recognize JSON containers and common diagnostic headers.
    Auto,
    /// Generic text and logs.
    Log,
    /// Valid JSON, including scalar JSON.
    Json,
    /// Test runner output.
    Test,
    /// Compiler and linter diagnostic output.
    Lint,
    /// Exception and stack trace output.
    StackTrace,
}

/// Compression settings.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Text interpretation or conservative detection.
    pub format: Format,
    /// Hard UTF-8 byte limit for the returned body.
    pub budget: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            format: Format::Auto,
            budget: 4096,
        }
    }
}

/// An output fragment. Offsets address the UTF-8 body, excluding external metadata.
#[derive(Debug, PartialEq, Eq)]
pub enum Segment {
    /// Copied from the normalized text, identified by its one-based line range.
    Retained {
        output: Range<usize>,
        lines: Range<usize>,
    },
    /// Identical adjacent material represented by the preceding copy.
    Repeated {
        output: Range<usize>,
        lines: Range<usize>,
    },
    /// Input lines omitted for the budget.
    Omitted {
        output: Range<usize>,
        lines: Range<usize>,
    },
    /// JSON envelope and selected raw values. The envelope carries source offsets.
    JsonProjection,
    /// A bounded prefix of a source line or region that could not fit whole.
    Excerpt {
        output: Range<usize>,
        lines: Range<usize>,
    },
    /// Budget summary appended after the final retained or omitted region.
    Notice { output: Range<usize> },
}

/// One bounded preview and explicit accounting.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub body: String,
    pub format: Format,
    pub input_bytes: usize,
    pub input_lines: usize,
    pub output_lines: usize,
    /// True if terminal or JSON-safe normalization changed the input representation.
    pub normalized: bool,
    /// True if a JSON-looking auto input was handled as ordinary text.
    pub json_fallback: bool,
    /// Text lines or top-level JSON entries omitted for space. Exact repeats are separate.
    pub items_omitted: usize,
    /// Number of identical input lines represented by repetition markers.
    pub repeated_lines: usize,
    /// True if the budget required lossy selection.
    pub truncated: bool,
    /// True if recognized critical material could not be reproduced in full.
    pub critical_truncated: bool,
    pub segments: Vec<Segment>,
}

impl Report {
    /// UTF-8 byte count of the preview, including body markers.
    pub fn output_bytes(&self) -> usize {
        self.body.len()
    }
}

/// Input rejected without including its contents in diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("compression budget must be between 256 and 131072 bytes")]
    Budget,
    #[error("compression input exceeds 4 MiB")]
    InputLimit,
    #[error("compression input is not valid UTF-8")]
    Utf8,
    #[error("safe normalized output exceeds 16 MiB")]
    NormalizationLimit,
    #[error("invalid JSON or JSON nesting exceeds 64 levels")]
    Json,
}

/// Produce a local preview. Input, options and compressor version determine the result.
pub fn compress(input: &[u8], options: Options) -> Result<Report, Error> {
    if !(MIN_BUDGET..=MAX_BUDGET).contains(&options.budget) {
        return Err(Error::Budget);
    }
    if input.len() > MAX_INPUT_BYTES {
        return Err(Error::InputLimit);
    }
    let raw = std::str::from_utf8(input).map_err(|_| Error::Utf8)?;
    let json_candidate = options.format == Format::Json
        || (options.format == Format::Auto && raw.trim_start().starts_with(['{', '[']));
    let normalized = if json_candidate {
        if json::valid(raw) {
            let safe = terminal::json(raw)?;
            return Ok(finish(
                json::compress(&safe, options.budget)?,
                raw,
                safe,
                false,
            ));
        }
        if options.format == Format::Json {
            return Err(Error::Json);
        }
        terminal::text(raw)?
    } else {
        terminal::text(raw)?
    };
    let format = match options.format {
        Format::Auto => text::detect(&normalized),
        format => format,
    };
    Ok(finish(
        text::compress(&normalized, format, options.budget),
        raw,
        normalized,
        json_candidate,
    ))
}

fn lines(text: &str) -> usize {
    text.split_inclusive('\n').count()
}

fn finish(mut report: Report, raw: &str, safe: Cow<'_, str>, json_fallback: bool) -> Report {
    report.input_bytes = raw.len();
    report.input_lines = lines(&safe);
    report.output_lines = lines(&report.body);
    report.normalized = matches!(safe, Cow::Owned(_));
    report.json_fallback = json_fallback;
    report
}

fn report(format: Format) -> Report {
    Report {
        body: String::new(),
        format,
        input_bytes: 0,
        input_lines: 0,
        output_lines: 0,
        normalized: false,
        json_fallback: false,
        items_omitted: 0,
        repeated_lines: 0,
        truncated: false,
        critical_truncated: false,
        segments: Vec::new(),
    }
}
