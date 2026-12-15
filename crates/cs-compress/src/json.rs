//! Project validated JSON using raw spans, retaining numeric spellings and repeated keys.
use crate::{Error, Format, Report, Segment, VERSION, report};
use serde::de::IgnoredAny;
use std::{borrow::Cow, collections::BTreeMap, fmt::Write};

const MAX_DEPTH: usize = 64;
const ENVELOPE_RESERVE: usize = 168;

#[derive(Clone, Copy)]
enum Kind {
    Object,
    Array,
    String,
    Number,
    Boolean,
    Null,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Object => "object",
            Self::Array => "array",
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Null => "null",
        }
    }

    fn container(self) -> bool {
        matches!(self, Self::Object | Self::Array)
    }
}

#[derive(Clone, Copy)]
enum Part<'a> {
    Key(&'a str),
    Index(usize),
}

#[derive(Clone, Copy)]
struct Node {
    start: usize,
    end: usize,
    kind: Kind,
    count: usize,
}

fn string_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    at += 1;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' => return Some(at + 1),
            b'\\' => at = escape_end(bytes, at)?,
            0..=31 => return None,
            _ => at += 1,
        }
    }
    None
}

fn code_unit(bytes: &[u8], start: usize) -> Option<u16> {
    let hex = std::str::from_utf8(bytes.get(start..start + 4)?).ok()?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(hex, 16).ok()
}

fn escape_end(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at + 1)? {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => Some(at + 2),
        b'u' => match code_unit(bytes, at + 2)? {
            0xD800..=0xDBFF => (bytes.get(at + 6..at + 8)? == b"\\u"
                && matches!(code_unit(bytes, at + 8)?, 0xDC00..=0xDFFF))
            .then_some(at + 12),
            0xDC00..=0xDFFF => None,
            _ => Some(at + 6),
        },
        _ => None,
    }
}

pub(super) fn valid(input: &str) -> bool {
    let bytes = input.as_bytes();
    let (mut at, mut depth) = (0, 0usize);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' => {
                let Some(end) = string_end(bytes, at) else {
                    return false;
                };
                at = end;
                continue;
            }
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return false;
                }
            }
            b'}' | b']' => {
                let Some(next) = depth.checked_sub(1) else {
                    return false;
                };
                depth = next;
            }
            _ => {}
        }
        at += 1;
    }
    depth == 0 && serde_json::from_str::<IgnoredAny>(input).is_ok()
}

struct Sample {
    body: String,
    node: Node,
    root_item: Option<usize>,
    exact: bool,
}

struct Picks {
    samples: BTreeMap<usize, Sample>,
    used: usize,
    limit: usize,
    lost: bool,
}

impl Picks {
    fn add(
        &mut self,
        input: &str,
        path: &[Part<'_>],
        node: Node,
        root_item: Option<usize>,
        critical: bool,
    ) -> bool {
        if self
            .samples
            .range(..=node.start)
            .next_back()
            .is_some_and(|(_, item)| {
                item.exact && item.node.start <= node.start && node.end <= item.node.end
            })
        {
            return true;
        }
        let path_size: usize = path
            .iter()
            .map(|part| match part {
                Part::Key(key) => key.len() + 1,
                Part::Index(_) => 12,
            })
            .sum();
        if path_size + 85 > self.limit {
            self.lost |= critical;
            return false;
        }
        let exact = node.end - node.start + path_size + 48 <= self.limit;
        if critical && !exact {
            self.lost = true;
        }
        let range = node.start..node.end;
        let reclaim: usize = if exact {
            self.samples
                .range(range.clone())
                .map(|(_, item)| item.body.len() + 1)
                .sum()
        } else {
            0
        };
        let available = self.limit - self.used + reclaim;
        let minimum = if exact {
            node.end - node.start + 30
        } else {
            55
        };
        if minimum > available {
            self.lost |= critical;
            return false;
        }
        let mut body = format!("{{\"start_byte\":{},\"path\":[", node.start);
        for (index, part) in path.iter().enumerate() {
            if index != 0 {
                body.push(',');
            }
            match part {
                Part::Key(key) => body.push_str(key),
                Part::Index(number) => {
                    let _ = write!(body, "{number}");
                }
            }
        }
        body.push(']');
        if exact {
            body.push_str(",\"value\":");
            body.push_str(&input[node.start..node.end]);
        } else {
            let _ = write!(
                body,
                ",\"omitted\":{{\"type\":\"{}\",\"items\":{},\"bytes\":{}}}",
                node.kind.name(),
                node.count,
                node.end - node.start
            );
        }
        body.push('}');
        let cost = body.len() + 1;
        if cost > available {
            self.lost |= critical;
            return false;
        }
        if exact && reclaim > 0 {
            let covered: Vec<_> = self.samples.range(range).map(|(start, _)| *start).collect();
            for start in covered {
                self.samples.remove(&start);
            }
        }
        if let Some(old) = self.samples.insert(
            node.start,
            Sample {
                body,
                node,
                root_item,
                exact,
            },
        ) {
            self.used -= old.body.len() + 1;
        }
        self.used += cost;
        self.used -= reclaim;
        exact
    }
}

fn word(raw: &str) -> Cow<'_, str> {
    if raw.len() > 128 {
        return Cow::Borrowed("");
    }
    let Some(value) = raw
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    else {
        return Cow::Borrowed(raw);
    };
    if !value.contains('\\') {
        return Cow::Borrowed(value);
    }
    serde_json::from_str::<String>(raw).map_or(Cow::Borrowed(""), Cow::Owned)
}

fn named(key: Option<Part<'_>>, names: &[&str]) -> bool {
    let Some(Part::Key(raw)) = key else {
        return false;
    };
    let value = word(raw);
    names.iter().any(|name| value.eq_ignore_ascii_case(name))
}

fn problem(key: Option<Part<'_>>, raw: &str, node: Node) -> bool {
    if named(
        key,
        &[
            "error",
            "errors",
            "fatal",
            "failure",
            "failures",
            "exception",
            "panic",
            "warning",
            "warnings",
            "traceback",
            "stacktrace",
        ],
    ) {
        return !matches!(raw, "null" | "false" | "0" | "\"\"")
            && (!node.kind.container() || node.count > 0);
    }
    if named(key, &["success", "ok"]) {
        return raw == "false";
    }
    if !named(key, &["level", "severity", "status", "result"]) {
        return false;
    }
    let value = word(raw);
    [
        "error",
        "failed",
        "failure",
        "fatal",
        "warning",
        "warn",
        "denied",
        "timeout",
        "cancelled",
    ]
    .iter()
    .any(|name| value.eq_ignore_ascii_case(name))
}

fn error_array_member(path: &[Part<'_>]) -> bool {
    matches!(path.last(), Some(Part::Index(_)))
        && path.len() >= 2
        && named(
            path.get(path.len() - 2).copied(),
            &["errors", "failures", "warnings", "traceback"],
        )
}

struct Scan<'a> {
    input: &'a str,
    at: usize,
    picks: Picks,
    edges: Vec<(Node, Part<'a>, usize)>,
}

impl<'a> Scan<'a> {
    fn current(&self) -> Option<u8> {
        self.input.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while self.current().is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn string(&mut self) -> Result<&'a str, Error> {
        let start = self.at;
        self.at = string_end(self.input.as_bytes(), start).ok_or(Error::Json)?;
        self.input.get(start..self.at).ok_or(Error::Json)
    }

    fn root_edge(&mut self, node: Node, part: Part<'a>, index: usize) {
        if self.edges.len() == 4 {
            self.edges.remove(2);
        }
        self.edges.push((node, part, index));
    }

    fn node(&mut self, path: &mut Vec<Part<'a>>, entry: usize) -> Result<(Node, bool), Error> {
        self.space();
        let start = self.at;
        let kind = match self.current() {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::Array,
            Some(b'"') => Kind::String,
            Some(b't' | b'f') => Kind::Boolean,
            Some(b'n') => Kind::Null,
            Some(b'0'..=b'9' | b'-') => Kind::Number,
            _ => return Err(Error::Json),
        };
        let mut count = 0;
        let mut child_problem = false;
        let mut details = Vec::new();
        if kind.container() {
            let closing = if matches!(kind, Kind::Object) {
                b'}'
            } else {
                b']'
            };
            self.at += 1;
            self.space();
            while self.current() != Some(closing) {
                let part = if matches!(kind, Kind::Object) {
                    let key = self.string()?;
                    self.space();
                    self.at += 1; // Validated colon.
                    Part::Key(key)
                } else {
                    Part::Index(count)
                };
                let top = if path.is_empty() { count } else { entry };
                path.push(part);
                let (child, important) = self.node(path, top)?;
                path.pop();
                if path.is_empty() {
                    self.root_edge(child, part, count);
                }
                if matches!(kind, Kind::Object) {
                    child_problem |= important;
                    if details.len() < 12
                        && named(
                            Some(part),
                            &[
                                "id", "code", "path", "file", "line", "column", "message",
                                "reason", "cause", "expected", "actual", "help", "fix",
                            ],
                        )
                    {
                        details.push((child, part));
                    }
                }
                count += 1;
                self.space();
                if self.current() != Some(b',') {
                    break;
                }
                self.at += 1;
                self.space();
            }
            self.at += 1;
        } else if matches!(kind, Kind::String) {
            self.string()?;
        } else {
            while self
                .current()
                .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b',' | b']' | b'}'))
            {
                self.at += 1;
            }
        }
        let node = Node {
            start,
            end: self.at,
            kind,
            count,
        };
        let important = problem(path.last().copied(), &self.input[start..self.at], node)
            || error_array_member(path);
        if (important || child_problem)
            && !self
                .picks
                .add(self.input, path, node, top_item(path, entry), true)
        {
            for (detail, part) in details {
                path.push(part);
                self.picks
                    .add(self.input, path, detail, top_item(path, entry), true);
                path.pop();
            }
        }
        Ok((node, important))
    }
}

fn top_item(path: &[Part<'_>], index: usize) -> Option<usize> {
    (path.len() == 1).then_some(index)
}

pub(super) fn compress(input: &str, budget: usize) -> Result<Report, Error> {
    let mut out = report(Format::Json);
    if input.len() <= budget {
        out.body.push_str(input);
        if !input.is_empty() {
            out.segments.push(Segment::Retained {
                output: 0..input.len(),
                lines: 1..crate::lines(input) + 1,
            });
        }
        return Ok(out);
    }
    let picks = Picks {
        samples: BTreeMap::new(),
        used: 0,
        limit: budget - ENVELOPE_RESERVE,
        lost: false,
    };
    let mut scan = Scan {
        input,
        at: 0,
        picks,
        edges: Vec::new(),
    };
    let root = scan.node(&mut Vec::new(), 0)?.0;
    for (node, part, entry) in scan.edges {
        scan.picks.add(input, &[part], node, Some(entry), false);
    }
    let samples = scan.picks.samples;
    let complete = samples
        .get(&root.start)
        .is_some_and(|item| item.exact && item.node.end == root.end);
    let kept = samples
        .values()
        .filter(|sample| sample.exact && sample.root_item.is_some())
        .count();
    out.items_omitted = if complete {
        0
    } else if root.kind.container() {
        root.count.saturating_sub(kept)
    } else {
        1
    };
    out.truncated = !complete;
    out.critical_truncated = scan.picks.lost;
    let _ = write!(
        out.body,
        "{{\"$contextsqueeze\":{{\"version\":{VERSION},\"root_type\":\"{}\",\"root_items\":{},\"items_omitted\":{},\"critical_truncated\":{}}},\"samples\":[",
        root.kind.name(),
        root.count,
        out.items_omitted,
        out.critical_truncated
    );
    for (index, sample) in samples.values().enumerate() {
        if index > 0 {
            out.body.push(',');
        }
        out.body.push_str(&sample.body);
    }
    out.body.push_str("]}");
    out.segments.push(Segment::JsonProjection);
    Ok(out)
}
