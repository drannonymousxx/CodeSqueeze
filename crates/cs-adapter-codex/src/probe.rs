use crate::{Error, Launch};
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

pub fn verify(launch: &Launch) -> Result<(), Error> {
    let process = Command::new(&launch.executable)
        .args(["mcp", "--root", &launch.root])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::Mcp)?;
    let mut process = Process(process);
    let mut input = process.0.stdin.take().ok_or(Error::Mcp)?;
    let output = process.0.stdout.take().ok_or(Error::Mcp)?;
    let (send, receive) = mpsc::sync_channel(8);
    let reader = thread::Builder::new()
        .name("codex-adapter-probe".into())
        .spawn(move || {
            let mut reader = BufReader::new(output.take(LIMIT));
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                let message = serde_json::from_slice::<Value>(&line).map_err(|_| Error::Mcp);
                if send.send(message).is_err() {
                    return;
                }
                line.clear();
            }
        })
        .map_err(|_| Error::Mcp)?;
    let deadline = Instant::now() + DEADLINE;
    let result = (|| {
        let mut send = |method: &str, id: Option<i32>, params: Value| {
            let mut request = json!({"jsonrpc":"2.0","method":method,"params":params});
            if let Some(id) = id {
                request["id"] = json!(id);
            }
            writeln!(input, "{request}").map_err(|_| Error::Mcp)
        };
        let response = |id: i32| {
            let message = receive
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| Error::Mcp)??;
            if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
                || message.get("id") != Some(&json!(id))
            {
                return Err(Error::Mcp);
            }
            message.get("result").cloned().ok_or(Error::Mcp)
        };
        send(
            "initialize",
            Some(1),
            json!({
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"contextsqueeze-codex-adapter","version":env!("CARGO_PKG_VERSION")}
            }),
        )?;
        if response(1)?["protocolVersion"] != "2025-11-25" {
            return Err(Error::Mcp);
        }
        send("notifications/initialized", None, json!({}))?;
        send("tools/list", Some(2), json!({}))?;
        let listed = response(2)?;
        let names = listed["tools"].as_array().ok_or(Error::Mcp)?;
        if !crate::TOOLS.iter().all(|expected| {
            names
                .iter()
                .any(|tool| tool.get("name").and_then(Value::as_str) == Some(expected))
        }) {
            return Err(Error::Mcp);
        }
        send(
            "tools/call",
            Some(3),
            json!({"name":"project","arguments":{}}),
        )?;
        let result = response(3)?;
        if result["isError"] != false || !result["structuredContent"].is_object() {
            return Err(Error::Mcp);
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
                    Err(Error::Mcp)
                };
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    drop(receive);
    drop(process);
    let _ = reader.join();
    Err(Error::Mcp)
}
