//! Edit a JSON object member while keeping all surrounding source bytes.
/// JSON object could not be read or edited unambiguously.
#[derive(Debug, thiserror::Error)]
#[error("invalid or ambiguous JSON object")]
pub struct Error;
use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use std::{fmt, ops::Range};

struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de> serde::Deserialize<'de> for Members<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Members<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with unique member names")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut seen = std::collections::BTreeSet::new();
                let mut fields = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, &'de RawValue>()? {
                    if !seen.insert(key.clone()) {
                        return Err(de::Error::custom("duplicate object member"));
                    }
                    fields.push((key, value));
                }
                Ok(Members(fields))
            }
        }
        deserializer.deserialize_map(Object)
    }
}

fn object(text: &str) -> Result<Members<'_>, Error> {
    serde_json::from_str(text).map_err(|_| Error)
}

pub fn unique_object(text: &str) -> Result<(), Error> {
    object(text).map(|_| ())
}

pub fn lookup<'a>(mut text: &'a str, keys: &[&str]) -> Result<Option<&'a str>, Error> {
    for key in keys {
        let fields = object(text)?;
        let Some((_, raw)) = fields.0.into_iter().find(|(name, _)| name == *key) else {
            return Ok(None);
        };
        text = raw.get();
    }
    Ok(Some(text))
}

fn position(parent: &str, child: &str) -> Range<usize> {
    // RawValue borrows the underlying text from the current object.
    let start = child.as_ptr() as usize - parent.as_ptr() as usize;
    start..start + child.len()
}

fn splice(text: &str, range: Range<usize>, replacement: &str) -> String {
    format!(
        "{}{replacement}{}",
        &text[..range.start],
        &text[range.end..]
    )
}

fn find_byte(text: &str, byte: char) -> Result<usize, Error> {
    text.find(byte).ok_or(Error)
}

pub fn edit(text: &str, keys: &[&str], new: Option<&str>) -> Result<String, Error> {
    let (&key, tail) = keys.split_first().ok_or(Error)?;
    let fields = object(text)?.0;
    if let Some(at) = fields.iter().position(|(name, _)| name == key) {
        let range = position(text, fields[at].1.get());
        if !tail.is_empty() {
            return Ok(splice(text, range, &edit(fields[at].1.get(), tail, new)?));
        }
        if let Some(new) = new {
            return Ok(splice(text, range, new));
        }
        // Adjacent raw value bounds let us locate structural commas without scanning
        // quoted key names or nested values for delimiters.
        let start = if at == 0 {
            find_byte(text, '{')? + 1
        } else {
            let previous = position(text, fields[at - 1].1.get()).end;
            previous + find_byte(&text[previous..range.start], ',')?
        };
        let end = if at == 0 && fields.len() > 1 {
            range.end + find_byte(&text[range.end..], ',')? + 1
        } else {
            range.end
        };
        return Ok(splice(text, start..end, ""));
    }
    let Some(new) = new else {
        return Ok(text.to_owned());
    };
    let mut value = new.to_owned();
    for segment in tail.iter().rev() {
        value = format!("{{{}:{value}}}", serde_json::json!(segment));
    }
    let end = text.rfind('}').ok_or(Error)?;
    let comma = if fields.is_empty() { "" } else { "," };
    Ok(splice(
        text,
        end..end,
        &format!("{comma}\n{}: {value}\n", serde_json::json!(key)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unrelated_raw_values_and_handles_member_positions() {
        for text in [
            r#"{"owned":1, "é,":123456789012345678901234567890,"last":{"a":4}}"#,
            r#"{"é,":123456789012345678901234567890,"owned":1,"last":{"a":4}}"#,
            r#"{"é,":123456789012345678901234567890,"last":{"a":4},"owned":1}"#,
        ] {
            let replaced = edit(text, &["owned"], Some("2")).unwrap();
            assert_eq!(replaced, text.replace("\"owned\":1", "\"owned\":2"));
            let removed = edit(text, &["owned"], None).unwrap();
            assert!(lookup(&removed, &["owned"]).unwrap().is_none());
            assert_eq!(
                lookup(&removed, &["é,"]).unwrap(),
                Some("123456789012345678901234567890")
            );
            assert_eq!(lookup(&removed, &["last"]).unwrap(), Some(r#"{"a":4}"#));
        }
    }

    #[test]
    fn adds_nested_objects_and_rejects_duplicate_keys() {
        let value = edit(
            " { \"keep\" : true } ",
            &["projects", "with space", "mcpServers"],
            Some("{}"),
        )
        .unwrap();
        assert!(value.contains("\"keep\" : true"));
        assert_eq!(
            lookup(&value, &["projects", "with space", "mcpServers"]).unwrap(),
            Some("{}")
        );
        assert!(edit(r#"{"a": {"x": 1,"x": 2}}"#, &["a", "x"], None).is_err());
        assert!(lookup(r#"{"a":{},"a":[]}"#, &["a"]).is_err());
        assert!(lookup(r#"{"a":[]} "#, &["a", "b"]).is_err());
    }
}
