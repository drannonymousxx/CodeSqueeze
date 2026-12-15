//! Gemini's user settings and the private journal for the owned member.
use crate::Error;
use cs_adapter_api::{json_patch, storage};
use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 1024 * 1024;
pub const BACKUP_LIMIT: usize = 8 * 1024 * 1024;
pub const NAME: &str = "contextsqueeze";
pub const KEYS: &[&str] = &["mcpServers", NAME];
pub const LAYOUT: storage::Layout = storage::Layout {
    config: "settings.json",
    backup: "contextsqueeze-gemini-backup.json",
    config_recovery: "contextsqueeze-gemini-settings-recovery",
    backup_recovery: "contextsqueeze-gemini-backup-recovery",
    lock: "contextsqueeze-gemini.lock",
    temp_prefix: ".contextsqueeze-gemini",
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub command: String,
    pub args: [String; 3],
}

impl Entry {
    fn valid(&self) -> bool {
        self.args[..2] == ["mcp", "--root"]
            && [&self.command, &self.args[2]]
                .into_iter()
                .all(|s| crate::literal_path(std::path::Path::new(s)).is_ok())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    format: String,
    source: Option<String>,
    pub before: Option<Entry>,
    pub after: Option<Entry>,
    result_hash: String,
    pub restorable: bool,
}

fn hash(text: Option<&str>) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(&[u8::from(text.is_some())]);
    hash.update(text.unwrap_or_default().as_bytes());
    hash.finalize().to_hex().to_string()
}

impl Backup {
    const FORMAT: &str = "contextsqueeze-gemini-v1";

    pub fn new(
        source: Option<String>,
        before: Option<Entry>,
        after: Option<Entry>,
        result: Option<&str>,
        restorable: bool,
    ) -> Self {
        Self {
            format: Self::FORMAT.into(),
            source,
            before,
            after,
            result_hash: hash(result),
            restorable,
        }
    }

    pub fn decode(raw: &str) -> Result<Self, Error> {
        let record: Self = serde_json::from_str(raw).map_err(|_| Error::Backup)?;
        if record.format != Self::FORMAT
            || record.result_hash.len() != 64
            || !record.result_hash.bytes().all(|b| b.is_ascii_hexdigit())
            || record.source.as_ref().is_some_and(|s| s.len() > LIMIT)
            || [&record.before, &record.after]
                .into_iter()
                .flatten()
                .any(|e| !e.valid())
            || entry(record.source.as_deref().unwrap_or("{}")).map_err(|_| Error::Backup)?
                != record.before
        {
            return Err(Error::Backup);
        }
        Ok(record)
    }

    pub fn exact_restore(&self, current: Option<&str>) -> Option<Option<&str>> {
        (self.result_hash == hash(current)).then_some(self.source.as_deref())
    }

    pub fn owns(&self, config: Option<&str>, entry: &Entry) -> bool {
        self.after.as_ref() == Some(entry)
            || (self.before.as_ref() == Some(entry) && self.source.as_deref() == config)
    }
}

pub fn entry(text: &str) -> Result<Option<Entry>, Error> {
    let masked = mask_comments(text)?;
    json_patch::lookup(&masked, KEYS)?
        .map(|raw| {
            json_patch::unique_object(raw).map_err(|_| Error::Conflict)?;
            let value: Entry = serde_json::from_str(raw).map_err(|_| Error::Conflict)?;
            if value.valid() {
                Ok(value)
            } else {
                Err(Error::Conflict)
            }
        })
        .transpose()
}

pub fn policy_blocks(text: &str) -> Result<bool, Error> {
    let masked = mask_comments(text)?;
    let names = |key| {
        json_patch::lookup(&masked, &["mcp", key])?
            .map(|raw| serde_json::from_str::<Vec<String>>(raw).map_err(|_| Error::InvalidConfig))
            .transpose()
    };
    Ok(
        names("allowed")?.is_some_and(|names| !names.iter().any(|x| x == NAME))
            || names("excluded")?.is_some_and(|names| names.iter().any(|x| x == NAME)),
    )
}

pub fn patch(text: &str, target: Option<&Entry>) -> Result<String, Error> {
    let encoded = target
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| Error::InvalidConfig)?;
    let masked = mask_comments(text)?;
    let patched = json_patch::edit(&masked, KEYS, encoded.as_deref())?;
    let prefix = masked
        .bytes()
        .zip(patched.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = masked.as_bytes()[prefix..]
        .iter()
        .rev()
        .zip(patched.as_bytes()[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (mut start, mut end) = (prefix, masked.len() - suffix);
    let mut patched_end = patched.len() - suffix;
    while !text.is_char_boundary(start) || !patched.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) || !patched.is_char_boundary(patched_end) {
        end += 1;
        patched_end += 1;
    }
    let next = format!(
        "{}{}{}",
        &text[..start],
        &patched[start..patched_end],
        &text[end..]
    );
    if next.len() > LIMIT {
        return Err(storage::Error::TooLarge.into());
    }
    if entry(&next)?.as_ref() != target {
        return Err(Error::InvalidConfig);
    }
    Ok(next)
}

/// Replace comments by same-length whitespace while serde validates structure.
fn mask_comments(text: &str) -> Result<String, Error> {
    let mut bytes = text.as_bytes().to_vec();
    let mut i = 0;
    let mut quoted = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quoted => i += 2,
            b'"' => {
                quoted = !quoted;
                i += 1;
            }
            b'/' if !quoted && bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                    bytes[i] = b' ';
                    i += 1;
                }
            }
            b'/' if !quoted && bytes.get(i + 1) == Some(&b'*') => {
                let start = i;
                i += 2;
                while i + 1 < bytes.len() && bytes[i..i + 2] != *b"*/" {
                    i += 1;
                }
                if i + 1 >= bytes.len() {
                    return Err(Error::InvalidConfig);
                }
                i += 2;
                for byte in &mut bytes[start..i] {
                    if !matches!(*byte, b'\r' | b'\n') {
                        *byte = b' ';
                    }
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(bytes).map_err(|_| Error::InvalidConfig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_outside_the_edited_member_survive() {
        let before = "{\n  // Réglage\n  \"model\": { \"name\": \"https://example.invalid/*x*/\" },\n  \"mcpServers\": {/* keep */\"other\": {}}\n}";
        let path = if cfg!(windows) {
            "C:/fixture"
        } else {
            "/fixture"
        };
        let item = Entry {
            command: path.into(),
            args: ["mcp".into(), "--root".into(), path.into()],
        };
        let added = patch(before, Some(&item)).unwrap();
        assert_eq!(entry(&added).unwrap(), Some(item));
        let removed = patch(&added, None).unwrap();
        assert!(entry(&removed).unwrap().is_none());
        assert!(removed.contains("// Réglage") && removed.contains("/* keep */"));
    }

    #[test]
    fn malformed_comments_and_duplicate_registration_fail() {
        assert!(entry("{/* unclosed").is_err());
        assert!(entry(r#"{"mcpServers":{"contextsqueeze":{},"contextsqueeze":{}}}"#).is_err());
        assert!(policy_blocks(r#"{"mcp":{"allowed":["another"]}}"#).unwrap());
    }
}
