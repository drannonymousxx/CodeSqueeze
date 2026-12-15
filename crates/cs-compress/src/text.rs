use crate::{Format, Report, Segment, lines, report};
use std::fmt::Write;

const GAP: &str = "[ContextSqueeze: lines omitted]\n";
const FOOTER_RESERVE: usize = 96;
const REPEAT_MAX: usize = 88;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rank {
    Ordinary,
    Boundary,
    Nearby,
    Critical,
}

struct Unit {
    start: u32,
    end: u32,
    line: u32,
    line_count: u32,
    copies: u32,
    rank: Rank,
    keep: bool,
}

impl Unit {
    fn length(&self) -> usize {
        (self.end - self.start) as usize
    }

    fn repeats(&self) -> bool {
        self.copies > 1 && self.length() * (self.copies - 1) as usize > REPEAT_MAX
    }

    fn cost(&self) -> usize {
        if self.repeats() {
            self.length() + REPEAT_MAX
        } else {
            self.length() * self.copies as usize
        }
    }

    fn end_line(&self) -> usize {
        self.line as usize + (self.line_count * self.copies) as usize
    }
}

fn head(line: &str) -> String {
    let line = line.trim_start();
    let end = line.floor_char_boundary(line.len().min(256));
    line[..end].to_ascii_lowercase()
}

fn prefixed(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|rest| {
        rest.is_empty() || rest.starts_with([' ', '\t', '\n', ':', '[', ']', '(', '!', '='])
    })
}

fn severity(text: &str) -> bool {
    const LEVELS: &[&str] = &["error", "fatal", "warn", "warning", "critical", "panic"];
    if LEVELS.iter().any(|level| prefixed(text, level)) {
        return true;
    }
    let first = text.as_bytes().first();
    // Bare levels, bracketed levels and common timestamp/file prefixes.
    if !matches!(first, Some(b'[' | b'0'..=b'9')) && !text.contains(':') {
        return false;
    }
    for (index, token) in text.split_ascii_whitespace().take(5).enumerate() {
        let word = token.trim_matches(['[', ']', ':']);
        if LEVELS.contains(&word) {
            let preceding = text.get(..text.find(token).unwrap_or(0)).unwrap_or("");
            if token.starts_with('[')
                || (index > 0 && matches!(first, Some(b'[' | b'0'..=b'9')))
                || preceding.trim_end().ends_with(':')
            {
                return true;
            }
        }
    }
    false
}

fn trace_header(text: &str) -> bool {
    text.starts_with("traceback (")
        || text.starts_with("stack backtrace:")
        || text.starts_with("caused by:")
        || text.starts_with("suppressed:")
        || text.starts_with("the above exception")
        || text.starts_with("during handling of")
        || text.starts_with("exception in thread")
        || text.split_once(':').is_some_and(|(name, _)| {
            !name.contains(char::is_whitespace)
                && (name.ends_with("error") || name.ends_with("exception"))
        })
}

fn frame(line: &str, text: &str) -> bool {
    text.starts_with("at ")
        || text.starts_with("file \"")
        || text.starts_with("... ") && text.contains(" more")
        || (line.starts_with(char::is_whitespace)
            && text.split_once(':').is_some_and(|(index, _)| {
                !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())
            }))
        || text.starts_with("frame #")
        || (line.starts_with([' ', '\t'])
            && text.rsplit_once(':').is_some_and(|(path, location)| {
                path.contains(['/', '\\']) && location.starts_with(|ch: char| ch.is_ascii_digit())
            }))
}

fn test_failure(text: &str) -> bool {
    prefixed(text, "failed")
        || prefixed(text, "fail")
        || text.starts_with("--- fail:")
        || text.starts_with("not ok ")
        || text.starts_with("failures:")
        || text.starts_with("test result:")
        || text.starts_with("assertion")
        || text.starts_with("assert ")
        || text.starts_with("expected:")
        || text.starts_with("actual:")
        || text.starts_with("received:")
        || text.starts_with("left:")
        || text.starts_with("right:")
        || text.starts_with("exit code")
        || text.starts_with("exit status")
        || (text.starts_with("test ") && text.trim_end().ends_with("... failed"))
        || (text.starts_with("thread '") && text.contains("panicked"))
        || (text.starts_with("___") && text.trim_end().ends_with("___"))
        || (text.starts_with('e') && text[1..].starts_with("   "))
        || text.starts_with("● ")
        || (text.starts_with('=') && (text.contains("failed") || text.contains("passed")))
}

pub(super) fn detect(input: &str) -> Format {
    for line in input.split_inclusive('\n').take(128) {
        let text = head(line);
        if test_failure(&text) || text.starts_with("running ") && text.contains(" tests") {
            return Format::Test;
        }
        if trace_header(&text) || text.starts_with("goroutine ") {
            return Format::StackTrace;
        }
        if text.starts_with("error[")
            || text.starts_with("warning[")
            || text.starts_with("--> ")
            || text.contains(": error:")
            || text.contains(": warning:")
        {
            return Format::Lint;
        }
    }
    Format::Log
}

fn diagnostic(line: &str) -> bool {
    severity(&head(line))
}

fn attachment(line: &str) -> bool {
    let text = line.trim_start();
    let numbered = text.trim_start_matches(|ch: char| ch.is_ascii_digit());
    !text.is_empty()
        && (line.starts_with([' ', '\t'])
            || ["--> ", "= ", "|", "help:", "note:", "fix:", "suggestion:"]
                .iter()
                .any(|prefix| text.starts_with(prefix))
            || (numbered.len() != text.len() && numbered.trim_start().starts_with(['|', '+', '-'])))
}

fn one_line(input: &str) -> &str {
    input.split_inclusive('\n').next().unwrap_or("")
}

fn block(input: &str, format: Format) -> (&str, u32) {
    let first = one_line(input);
    if format == Format::StackTrace {
        return frame_block(input, first);
    }
    if format != Format::Lint || !diagnostic(first) {
        return (first, 1);
    }
    let mut size = first.len();
    let mut count = 1;
    for line in input[size..].split_inclusive('\n') {
        if line.trim().is_empty() {
            size += line.len();
            count += 1;
            break;
        }
        if !attachment(line) || diagnostic(line) {
            break;
        }
        size += line.len();
        count += 1;
    }
    (&input[..size], count)
}

fn frame_block<'a>(input: &'a str, first: &'a str) -> (&'a str, u32) {
    if input[first.len()..].starts_with(first) || !frame(first, &head(first)) {
        return (first, 1);
    }
    let mut end = first.len();
    for (index, line) in input[end..].split_inclusive('\n').take(3).enumerate() {
        if !line.ends_with('\n') || !frame(line, &head(line)) {
            break;
        }
        end += line.len();
        if input[end..].starts_with(&input[..end]) {
            return (&input[..end], index as u32 + 2);
        }
    }
    (first, 1)
}

fn critical(first: &str, format: Format) -> bool {
    let text = head(first);
    severity(&text)
        || trace_header(&text)
        || test_failure(&text)
        || [
            "segfault",
            "segmentation fault",
            "permission denied",
            "unauthorized",
            "timed out",
            "timeout",
        ]
        .iter()
        .any(|prefix| prefixed(&text, prefix))
        || (format == Format::StackTrace && (frame(first, &text) || text.starts_with("goroutine ")))
        || (first.starts_with([' ', '\t']) && frame(first, &text))
        || (format == Format::Lint
            && ["help:", "note:", "fix:", "suggestion:"]
                .iter()
                .any(|prefix| text.starts_with(prefix)))
}

fn units(input: &str, format: Format) -> Vec<Unit> {
    let mut parts = Vec::new();
    let mut offset = 0;
    let mut line = 1;
    let mut failure = false;
    while offset < input.len() {
        let source = &input[offset..];
        let (body, line_count) = block(source, format);
        let first = one_line(body);
        let is_critical = critical(first, format);
        let start = offset;
        offset += body.len();
        let mut copies = 1;
        while input[offset..].starts_with(body) {
            // Without a newline the final source line is never a prefix of a second record.
            if !body.ends_with('\n') {
                break;
            }
            if format == Format::Lint && is_critical {
                let (candidate, _) = block(&input[offset..], format);
                if candidate != body {
                    break;
                }
            }
            copies += 1;
            offset += body.len();
        }
        if format == Format::Test && is_critical {
            failure = true;
        }
        let first_text = first.trim_start();
        if first_text.starts_with("test result:") || first_text.starts_with("running ") {
            failure = false;
        }
        let rank = if is_critical || failure {
            Rank::Critical
        } else {
            Rank::Ordinary
        };
        parts.push(Unit {
            start: start as u32,
            end: (start + body.len()) as u32,
            line,
            line_count,
            copies,
            rank,
            keep: true,
        });
        line += line_count * copies;
    }
    parts
}

pub(super) fn compress(input: &str, format: Format, budget: usize) -> Report {
    if input.len() <= budget {
        let mut out = report(format);
        out.body.push_str(input);
        if !input.is_empty() {
            out.segments.push(Segment::Retained {
                output: 0..input.len(),
                lines: 1..lines(input) + 1,
            });
        }
        return out;
    }
    let mut parts = units(input, format);
    if parts.iter().map(Unit::cost).sum::<usize>() <= budget {
        return render(input, &parts, format);
    }
    select(&mut parts, budget);
    let has_critical = parts.iter().any(|part| part.rank == Rank::Critical);
    let retained_critical = parts
        .iter()
        .any(|part| part.keep && part.rank == Rank::Critical);
    if parts.iter().any(|part| part.keep) && (!has_critical || retained_critical) {
        render(input, &parts, format)
    } else {
        preview(input, &parts, format, budget)
    }
}

fn select(parts: &mut [Unit], budget: usize) {
    let count = parts.len();
    for index in 0..count {
        parts[index].keep = false;
        if parts[index].rank == Rank::Critical {
            for neighbor in &mut parts[index.saturating_sub(2)..(index + 3).min(count)] {
                if neighbor.rank == Rank::Ordinary {
                    neighbor.rank = Rank::Nearby;
                }
            }
        }
    }
    for index in [
        0,
        1,
        parts.len().saturating_sub(2),
        parts.len().saturating_sub(1),
    ] {
        if let Some(part) = parts.get_mut(index)
            && part.rank == Rank::Ordinary
        {
            part.rank = Rank::Boundary;
        }
    }

    let mut cost = FOOTER_RESERVE + GAP.len();
    for rank in [Rank::Critical, Rank::Nearby, Rank::Boundary, Rank::Ordinary] {
        // Prefer both ends when a flood fills an entire priority tier.
        for step in 0..parts.len() {
            let index = if step % 2 == 0 {
                step / 2
            } else {
                parts.len() - 1 - step / 2
            };
            if parts[index].rank != rank {
                continue;
            }
            let left = index > 0 && !parts[index - 1].keep;
            let right = index + 1 < parts.len() && !parts[index + 1].keep;
            let next =
                cost + parts[index].cost() + GAP.len() * (usize::from(left) + usize::from(right))
                    - GAP.len();
            if next <= budget {
                parts[index].keep = true;
                cost = next;
            }
        }
    }
}

fn render(input: &str, parts: &[Unit], format: Format) -> Report {
    let mut out = report(format);
    let mut iter = parts.iter().peekable();
    while let Some(part) = iter.next() {
        let start = out.body.len();
        if !part.keep {
            let first = part.line as usize;
            let mut end = part.end_line();
            out.critical_truncated |= part.rank == Rank::Critical;
            while let Some(next) = iter.next_if(|next| !next.keep) {
                end = next.end_line();
                out.critical_truncated |= next.rank == Rank::Critical;
            }
            out.items_omitted += end - first;
            out.body.push_str(GAP);
            out.segments.push(Segment::Omitted {
                output: start..out.body.len(),
                lines: first..end,
            });
            continue;
        }
        let length = if part.repeats() {
            part.length()
        } else {
            part.length() * part.copies as usize
        };
        let end_line = if part.repeats() {
            (part.line + part.line_count) as usize
        } else {
            part.end_line()
        };
        let source = part.start as usize;
        out.body.push_str(&input[source..source + length]);
        out.segments.push(Segment::Retained {
            output: start..out.body.len(),
            lines: part.line as usize..end_line,
        });
        if part.repeats() {
            let start = out.body.len();
            let repeated = part.end_line() - end_line;
            if part.line_count == 1 {
                let _ = writeln!(
                    out.body,
                    "[ContextSqueeze: {repeated} identical lines omitted]"
                );
            } else {
                let _ = writeln!(
                    out.body,
                    "[ContextSqueeze: {repeated} repeated lines omitted ({} block copies)]",
                    part.copies - 1
                );
            }
            out.repeated_lines += repeated;
            out.segments.push(Segment::Repeated {
                output: start..out.body.len(),
                lines: end_line..part.end_line(),
            });
        }
    }
    if out.items_omitted > 0 {
        append_footer(&mut out);
    }
    out
}

fn append_footer(out: &mut Report) {
    out.truncated = true;
    let critical = if out.critical_truncated {
        "; critical evidence truncated"
    } else {
        ""
    };
    // The final input line may have no newline.
    let start = out.body.len();
    if !out.body.ends_with('\n') {
        out.body.push('\n');
    }
    let _ = writeln!(
        out.body,
        "[ContextSqueeze: {} lines omitted or incomplete{critical}]",
        out.items_omitted
    );
    out.segments.push(Segment::Notice {
        output: start..out.body.len(),
    });
}

fn preview(input: &str, parts: &[Unit], format: Format, budget: usize) -> Report {
    let mut out = report(format);
    out.items_omitted = lines(input);
    if let Some((index, unit)) = parts
        .iter()
        .enumerate()
        .find(|(_, part)| part.rank == Rank::Critical)
        .or_else(|| parts.first().map(|part| (0, part)))
    {
        let fragment = &input[unit.start as usize..unit.end as usize];
        let end = fragment.floor_char_boundary(fragment.len().min(budget - FOOTER_RESERVE));
        let first = unit.line as usize;
        let prefix = &fragment[..end];
        let complete_end = if end == fragment.len() {
            end
        } else {
            prefix.rfind('\n').map_or(0, |offset| offset + 1)
        };
        let complete_lines = lines(&prefix[..complete_end]);
        out.items_omitted -= complete_lines;
        out.body.push_str(prefix);
        if complete_end != 0 {
            out.segments.push(Segment::Retained {
                output: 0..complete_end,
                lines: first..first + complete_lines,
            });
        }
        if complete_end < end {
            let line = first + complete_lines;
            out.segments.push(Segment::Excerpt {
                output: complete_end..end,
                lines: line..line + 1,
            });
        }
        out.critical_truncated = parts.iter().enumerate().any(|(at, part)| {
            part.rank == Rank::Critical && (at != index || end != fragment.len() || part.copies > 1)
        });
    }
    append_footer(&mut out);
    out
}
