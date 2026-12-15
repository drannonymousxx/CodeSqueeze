//! Bounded, local verification of the current ContextSqueeze executable.
#[derive(Debug, thiserror::Error)]
#[error("ContextSqueeze MCP probe failed")]
pub struct ProbeError;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(8);
const LIMIT: u64 = 64 * 1024;

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn verify(
    executable: &str,
    root: &str,
    client_name: &str,
    tools: &[&str],
) -> Result<(), ProbeError> {
    let process = Command::new(executable)
        .args(["mcp", "--root", root])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ProbeError)?;
    let mut process = Process(process);
    let mut input = process.0.stdin.take().ok_or(ProbeError)?;
    let output = process.0.stdout.take().ok_or(ProbeError)?;
    let (send, receive) = mpsc::sync_channel(8);
    let reader = thread::Builder::new()
        .name("adapter-mcp-probe".into())
        .spawn(move || {
            let mut reader = BufReader::new(output.take(LIMIT));
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let message = serde_json::from_slice::<Value>(&line).map_err(|_| ProbeError);
                if send.send(message).is_err() {
                    return;
                }
                line.clear();
            }
        })
        .map_err(|_| ProbeError)?;
    let deadline = Instant::now() + DEADLINE;
    let result = (|| {
        let mut send = |method: &str, id: Option<i32>, params: Value| {
            let mut request = json!({"jsonrpc":"2.0","method":method,"params":params});
            if let Some(id) = id {
                request["id"] = json!(id);
            }
            writeln!(input, "{request}").map_err(|_| ProbeError)
        };
        let response = |id: i32| {
            let message = receive
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| ProbeError)??;
            if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
                || message.get("id") != Some(&json!(id))
            {
                return Err(ProbeError);
            }
            message.get("result").cloned().ok_or(ProbeError)
        };
        send(
            "initialize",
            Some(1),
            json!({
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":client_name,"version":env!("CARGO_PKG_VERSION")}
            }),
        )?;
        if response(1)?["protocolVersion"] != "2025-11-25" {
            return Err(ProbeError);
        }
        send("notifications/initialized", None, json!({}))?;
        send("tools/list", Some(2), json!({}))?;
        let listed = response(2)?;
        let names = listed["tools"].as_array().ok_or(ProbeError)?;
        if !tools.iter().all(|expected| {
            names
                .iter()
                .any(|tool| tool.get("name").and_then(Value::as_str) == Some(expected))
        }) {
            return Err(ProbeError);
        }
        send(
            "tools/call",
            Some(3),
            json!({"name":"project","arguments":{}}),
        )?;
        let result = response(3)?;
        if result["isError"] != false || !result["structuredContent"].is_object() {
            return Err(ProbeError);
        }
        Ok(())
    })();
    drop(input);
    if result.is_ok() {
        while Instant::now() < deadline {
            if let Ok(Some(status)) = process.0.try_wait() {
                drop(receive);
                let _ = reader.join();
                return if status.success() {
                    Ok(())
                } else {
                    Err(ProbeError)
                };
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    drop(receive);
    drop(process);
    let _ = reader.join();
    Err(ProbeError)
}
