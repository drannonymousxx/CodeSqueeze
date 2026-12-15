use crate::{tools, wire};
use cs_core::{IndexError, project::Project};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CURRENT: &str = "2026-07-28";
const LEGACY: &str = "2025-11-25";
const VERSIONS: &[&str] = &[CURRENT, LEGACY];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

pub(super) enum Event {
    Frame(wire::Frame),
    Close(Option<io::Error>),
    Finished(Instant, Result<Value, &'static str>),
}

enum RequestState {
    Running,
    Deadline,
    Cancelled,
}

struct Active {
    id: Value,
    modern: bool,
    deadline: Instant,
    flag: Arc<AtomicBool>,
    worker: JoinHandle<()>,
    state: RequestState,
}

impl Active {
    fn stop(&mut self, state: RequestState) {
        self.state = state;
        self.flag.store(true, Ordering::Relaxed);
    }
}

#[derive(PartialEq, Eq)]
enum Legacy {
    New,
    Initializing,
    Ready,
}

pub(super) struct Session {
    project: Arc<Project>,
    sender: SyncSender<Event>,
    active: Option<Active>,
    legacy: Legacy,
    window: Instant,
    calls: u16,
}

impl Session {
    pub(super) fn new(project: Project, sender: SyncSender<Event>) -> Self {
        Self {
            project: Arc::new(project),
            sender,
            active: None,
            legacy: Legacy::New,
            window: Instant::now(),
            calls: 0,
        }
    }

    pub(super) fn run(mut self, receiver: Receiver<Event>, out: &mut impl Write) -> io::Result<()> {
        let result = self.process(&receiver, out);
        drop(receiver);
        if let Some(mut active) = self.active.take() {
            active.stop(RequestState::Cancelled);
            let _ = active.worker.join();
        }
        match result {
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            result => result,
        }
    }

    fn process(&mut self, receiver: &Receiver<Event>, out: &mut impl Write) -> io::Result<()> {
        loop {
            if let Some(active) = self.active.as_mut()
                && matches!(active.state, RequestState::Running)
                && Instant::now() >= active.deadline
            {
                active.stop(RequestState::Deadline);
            }
            let event = match &self.active {
                Some(active) if matches!(active.state, RequestState::Running) => match receiver
                    .recv_timeout(active.deadline.saturating_duration_since(Instant::now()))
                {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                },
                _ => match receiver.recv() {
                    Ok(event) => event,
                    Err(_) => return Ok(()),
                },
            };
            let response = match event {
                Event::Close(error) => return error.map_or(Ok(()), Err),
                Event::Finished(finished, result) => self.finish(finished, result),
                Event::Frame(frame) => match wire::parse(frame) {
                    Ok(request) => self.request(request),
                    Err(error) if !error.is_null() => Some(error),
                    Err(_) => None,
                },
            };
            if let Some(response) = response {
                wire::send(out, &response)?;
            }
        }
    }

    fn finish(
        &mut self,
        finished: Instant,
        response: Result<Value, &'static str>,
    ) -> Option<Value> {
        let active = self.active.take()?;
        let _ = active.worker.join();
        match active.state {
            RequestState::Cancelled => None,
            _ if finished >= active.deadline => {
                Some(wire::error(active.id, -32003, "Tool request timed out"))
            }
            RequestState::Deadline | RequestState::Running => Some(match response {
                Ok(payload) => {
                    let text = payload.to_string();
                    wire::result(
                        active.id,
                        active.modern,
                        json!({"structuredContent":payload,"isError":false,"content":[{"type":"text","text":text}]}),
                    )
                }
                Err(message) => tool_error(active.id, active.modern, message),
            }),
        }
    }

    fn request(&mut self, request: wire::Request) -> Option<Value> {
        let wire::Request { id, method, params } = request;
        let Some(id) = id else {
            match method.as_str() {
                "notifications/initialized" if self.legacy == Legacy::Initializing => {
                    self.legacy = Legacy::Ready
                }
                "notifications/cancelled" => {
                    if let Some(active) = self.active.as_mut()
                        && params.get("requestId") == Some(&active.id)
                    {
                        active.stop(RequestState::Cancelled);
                    }
                }
                _ => {}
            }
            return None;
        };
        if self.active.as_ref().is_some_and(|active| active.id == id) {
            return Some(wire::error(
                Value::Null,
                -32600,
                "Request ID is already in use",
            ));
        }
        let meta = params.get("_meta");
        let modern = meta.and_then(|m| m.get(VERSION_KEY)).is_some() || method == "server/discover";
        if modern {
            let Some(version) = meta
                .and_then(|m| m.get(VERSION_KEY))
                .and_then(Value::as_str)
                .filter(|s| {
                    s.len() == 10
                        && s.bytes().enumerate().all(|(i, c)| {
                            if i == 4 || i == 7 {
                                c == b'-'
                            } else {
                                c.is_ascii_digit()
                            }
                        })
                })
            else {
                return Some(wire::error(
                    id,
                    -32602,
                    "A modern request requires a protocol version",
                ));
            };
            if version != CURRENT {
                let mut response = wire::error(id, -32022, "Unsupported protocol version");
                response["error"]["data"] = json!({"supported":VERSIONS,"requested":version});
                return Some(response);
            }
            if !meta
                .and_then(|m| m.get("io.modelcontextprotocol/clientCapabilities"))
                .is_some_and(Value::is_object)
            {
                return Some(wire::error(
                    id,
                    -32602,
                    "A modern request requires client capabilities",
                ));
            }
        } else if method == "initialize" {
            if self.legacy != Legacy::New {
                return Some(wire::error(id, -32600, "Already initialized"));
            }
            if !params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty() && s.len() <= 32)
                || !params.get("capabilities").is_some_and(Value::is_object)
                || !params.get("clientInfo").is_some_and(|info| {
                    ["name", "version"].iter().all(|key| {
                        info.get(key)
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty() && s.len() <= 128)
                    })
                })
            {
                return Some(wire::error(
                    id,
                    -32602,
                    "Expected protocolVersion, capabilities and clientInfo",
                ));
            }
            self.legacy = Legacy::Initializing;
            return Some(wire::result(
                id,
                false,
                json!({
                    "protocolVersion":LEGACY,"capabilities":{"tools":{"listChanged":false}},
                    "serverInfo":wire::server_info()
                }),
            ));
        } else if self.legacy != Legacy::Ready
            && !(self.legacy == Legacy::Initializing && method == "ping")
        {
            return Some(wire::error(
                id,
                -32000,
                "Initialize the session before calling tools",
            ));
        }

        match method.as_str() {
            "server/discover" => Some(wire::result(
                id,
                modern,
                json!({
                    "supportedVersions":VERSIONS,"capabilities":{"tools":{"listChanged":false}},
                    "ttlMs":60000,"cacheScope":"private"
                }),
            )),
            "ping" => Some(wire::result(id, modern, json!({}))),
            "tools/list" if params.contains_key("cursor") => {
                Some(wire::error(id, -32602, "No further tool listing page"))
            }
            "tools/list" => {
                let mut list = tools::list();
                if modern {
                    list["ttlMs"] = json!(60000);
                    list["cacheScope"] = json!("private");
                }
                Some(wire::result(id, modern, list))
            }
            "tools/call" => {
                let progress = meta
                    .and_then(|m| m.get("progressToken"))
                    .filter(|v| wire::valid_id(v))
                    .cloned();
                self.start(id, modern, progress, tools::parse(params))
            }
            _ => Some(wire::error(id, -32601, "Method not found")),
        }
    }

    fn start(
        &mut self,
        id: Value,
        modern: bool,
        progress: Option<Value>,
        call: Result<tools::Call, tools::CallError>,
    ) -> Option<Value> {
        let call = match call {
            Ok(call) => call,
            Err(tools::CallError::Envelope(msg)) => return Some(wire::error(id, -32602, msg)),
            Err(tools::CallError::Arguments(field)) => {
                return Some(tool_error(id, modern, &format!("Invalid {field}")));
            }
        };
        if self.active.is_some() {
            return Some(wire::error(
                id,
                -32004,
                "Another tool request is still running",
            ));
        }
        let now = Instant::now();
        if now.duration_since(self.window) >= Duration::from_secs(1) {
            self.window = now;
            self.calls = 0;
        }
        if self.calls >= 128 {
            return Some(wire::error(id, -32005, "Tool request rate limit exceeded"));
        }
        self.calls += 1;
        let flag = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&flag);
        let project = Arc::clone(&self.project);
        let sender = self.sender.clone();
        let worker = thread::Builder::new()
            .name("mcp-tool".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| {
                    tools::execute(&project, call.tool, cancel).map_err(public_error)
                })
                .unwrap_or(Err("Tool worker failed"));
                let _ = sender.send(Event::Finished(Instant::now(), result));
            });
        let Ok(worker) = worker else {
            return Some(wire::error(id, -32603, "Could not start request worker"));
        };
        self.active = Some(Active {
            id,
            modern,
            deadline: now + Duration::from_millis(call.timeout_ms),
            flag,
            worker,
            state: RequestState::Running,
        });
        progress.map(|token| json!({
            "jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":token,"progress":0}
        }))
    }
}

fn public_error(error: IndexError) -> &'static str {
    match error {
        IndexError::Invalid(message) => message,
        IndexError::Incompatible => "Project index is incompatible",
        IndexError::Io(_) | IndexError::Sql(_) => {
            "Could not read or update the local project index"
        }
    }
}

fn tool_error(id: Value, modern: bool, message: &str) -> Value {
    wire::result(
        id,
        modern,
        json!({"isError":true,"content":[{"type":"text","text":message}]}),
    )
}
