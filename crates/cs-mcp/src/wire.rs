use serde_json::{Map, Value, json};
use std::io::{self, BufRead, Write};

pub(super) const INPUT_LIMIT: usize = 16 * 1024;
const OUTPUT_LIMIT: usize = 1024 * 1024;

pub(super) enum Frame {
    Data(Vec<u8>),
    TooLarge,
}

pub(super) fn read(reader: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut bytes = Vec::new();
    let mut oversized = false;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let line_end = buffer.iter().position(|b| *b == b'\n');
        let count = line_end.unwrap_or(buffer.len());
        if !oversized && bytes.len() + count <= INPUT_LIMIT {
            bytes.extend_from_slice(&buffer[..count]);
        } else {
            oversized = true;
        }
        reader.consume(count + usize::from(line_end.is_some()));
        if line_end.is_some() {
            return Ok(Some(if oversized {
                Frame::TooLarge
            } else {
                Frame::Data(bytes)
            }));
        }
    }
}

pub(super) fn valid_id(id: &Value) -> bool {
    id.as_str().is_some_and(|s| s.len() <= 128)
        || id
            .as_i64()
            .is_some_and(|n| n.unsigned_abs() <= 9_007_199_254_740_991)
}

pub(super) fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub(super) fn result(id: Value, modern: bool, mut data: Value) -> Value {
    if modern {
        data["resultType"] = json!("complete");
        data["_meta"] = json!({"io.modelcontextprotocol/serverInfo":server_info()});
    }
    json!({"jsonrpc":"2.0","id":id,"result":data})
}

pub(super) fn server_info() -> Value {
    json!({"name":"contextsqueeze","version":env!("CARGO_PKG_VERSION")})
}

pub(super) struct Request {
    pub id: Option<Value>,
    pub method: String,
    pub params: Map<String, Value>,
}

pub(super) fn parse(frame: Frame) -> Result<Request, Value> {
    let Frame::Data(bytes) = frame else {
        return Err(error(
            Value::Null,
            -32001,
            "Message exceeds the 16384 byte limit",
        ));
    };
    let value =
        serde_json::from_slice(&bytes).map_err(|_| error(Value::Null, -32700, "Parse error"))?;
    let Value::Object(mut object) = value else {
        return Err(error(Value::Null, -32600, "Invalid request"));
    };
    let id = object.remove("id");
    if id.as_ref().is_some_and(|id| !valid_id(id))
        || object
            .remove("jsonrpc")
            .and_then(|v| v.as_str().map(|s| s == "2.0"))
            != Some(true)
    {
        return Err(error(Value::Null, -32600, "Invalid request"));
    }
    let Some(Value::String(method)) = object.remove("method") else {
        return Err(error(Value::Null, -32600, "Expected a method"));
    };
    let params = match object.remove("params") {
        None => Map::new(),
        Some(Value::Object(params)) => params,
        _ => {
            return Err(if let Some(id) = id {
                error(id, -32602, "Expected a params object")
            } else {
                Value::Null
            });
        }
    };
    if method.is_empty() || method.len() > 128 || !object.is_empty() {
        return Err(error(id.unwrap_or_default(), -32600, "Invalid request"));
    }
    Ok(Request { id, method, params })
}

struct Capped(Vec<u8>);

impl Write for Capped {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > OUTPUT_LIMIT {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Buffer the whole response before writing so a size failure cannot emit half a frame.
pub(super) fn send(out: &mut impl Write, message: &Value) -> io::Result<()> {
    let mut bytes = Capped(Vec::new());
    if serde_json::to_writer(&mut bytes, message).is_err() {
        bytes.0.clear();
        let fallback = error(
            message.get("id").cloned().unwrap_or_default(),
            -32002,
            "Response exceeds the byte limit",
        );
        serde_json::to_writer(&mut bytes, &fallback).map_err(io::Error::other)?;
    }
    bytes.0.push(b'\n');
    out.write_all(&bytes.0)?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_and_line_recovery() {
        let mut bytes = vec![b'a'; INPUT_LIMIT + 1];
        bytes.extend_from_slice(b"\n{}\r\n");
        let mut input = bytes.as_slice();
        assert!(matches!(read(&mut input).unwrap(), Some(Frame::TooLarge)));
        assert!(matches!(read(&mut input).unwrap(), Some(Frame::Data(data)) if data == b"{}\r"));
        assert!(read(&mut input).unwrap().is_none());
        let mut written = Vec::new();
        send(
            &mut written,
            &json!({"id":"limit","result":"\u{0001}".repeat(OUTPUT_LIMIT)}),
        )
        .unwrap();
        let response: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(response["error"]["code"], -32002);
        assert_eq!(response["id"], "limit");
    }

    #[test]
    fn mutated_frames_cannot_consume_the_next_request() {
        let valid = br#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#;
        for index in 0..valid.len() {
            for replacement in [0, b' ', b'"', b'{', b'}', 0x7f, 0xff] {
                let mut bytes = valid.to_vec();
                bytes[index] = replacement;
                bytes.push(b'\n');
                bytes.extend_from_slice(valid);
                bytes.push(b'\n');
                let mut reader = io::BufReader::with_capacity(7, bytes.as_slice());
                if let Err(response) = parse(read(&mut reader).unwrap().unwrap()) {
                    assert!(response.is_null() || response["error"]["code"].is_number());
                }
                let request = parse(read(&mut reader).unwrap().unwrap()).ok().unwrap();
                assert_eq!(request.id, Some(json!(9)));
                assert_eq!(request.method, "tools/list");
                assert!(read(&mut reader).unwrap().is_none());
            }
        }
    }
}
