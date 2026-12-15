//! Strip complete CSI sequences and represent other controls as printable data.
use crate::Error;
use std::{borrow::Cow, fmt::Write};

const NORMALIZED_LIMIT: usize = 16 * 1024 * 1024;

fn unsafe_control(ch: char) -> bool {
    (ch.is_control() && !matches!(ch, '\t' | '\r' | '\n'))
        || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}')
}

fn csi_len(text: &str) -> Option<usize> {
    let rest = text
        .strip_prefix("\x1b[")
        .or_else(|| text.strip_prefix('\u{9b}'))?;
    let prefix = text.len() - rest.len();
    let mut intermediate = false;
    for (index, byte) in rest.bytes().take(64).enumerate() {
        match byte {
            0x40..=0x7e => return Some(prefix + index + 1),
            0x30..=0x3f if !intermediate => {}
            0x20..=0x2f => intermediate = true,
            _ => return None,
        }
    }
    None
}

pub(super) fn text(input: &str) -> Result<Cow<'_, str>, Error> {
    normalize(input, false)
}

pub(super) fn json(input: &str) -> Result<Cow<'_, str>, Error> {
    normalize(input, true)
}

fn normalize(input: &str, json: bool) -> Result<Cow<'_, str>, Error> {
    // A common ASCII input needs no owned copy or per-character processing.
    if !input
        .bytes()
        .any(|b| b >= 127 || (b < 32 && !matches!(b, b'\t' | b'\n')))
    {
        return Ok(Cow::Borrowed(input));
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek().is_some_and(|(_, next)| *next == '\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\x1b' | '\u{9b}' if !json => {
                if let Some(length) = csi_len(&input[index..]) {
                    let end = index + length;
                    while chars.peek().is_some_and(|(offset, _)| *offset < end) {
                        chars.next();
                    }
                } else {
                    let _ = write!(out, "\\u{{{:x}}}", u32::from(ch));
                }
            }
            ch if unsafe_control(ch) => {
                if json {
                    let _ = write!(out, "\\u{:04x}", u32::from(ch));
                } else {
                    let _ = write!(out, "\\u{{{:x}}}", u32::from(ch));
                }
            }
            ch => out.push(ch),
        }
        if out.len() > NORMALIZED_LIMIT {
            return Err(Error::NormalizationLimit);
        }
    }
    Ok(if out == input {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(out)
    })
}
