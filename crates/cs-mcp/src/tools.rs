use crate::handoff;
use cs_core::{
    IndexError,
    project::{IndexState, Project},
    retrieval::{self, Request},
};
use serde_json::{Map, Value, json};
use std::sync::{Arc, atomic::AtomicBool};

const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const MAX_TIMEOUT_MS: u64 = 30_000;
const MAX_FACTS: u16 = 128;
const MAX_PATHS: u16 = 50;

pub(super) enum Tool {
    Context {
        query: String,
        budget: usize,
        continuation: Option<String>,
    },
    Search {
        query: String,
        limit: usize,
    },
    Symbol {
        path: String,
        limit: u16,
    },
    Project,
    Session(handoff::Request),
}

pub(super) struct Call {
    pub tool: Tool,
    pub timeout_ms: u64,
}

pub(super) enum CallError {
    Envelope(&'static str),
    Arguments(&'static str),
}

pub(super) fn string(max: u16) -> Value {
    json!({"type":"string","minLength":1,"maxLength":max})
}

fn integer(min: u64, max: u64, default: u64) -> Value {
    json!({"type":"integer","minimum":min,"maximum":max,"default":default})
}

pub(super) fn schema(name: &str, description: &str, required: &[&str], mut fields: Value) -> Value {
    fields["timeout_ms"] = integer(1, MAX_TIMEOUT_MS, DEFAULT_TIMEOUT_MS);
    json!({
        "name": name, "description": description,
        "inputSchema": {"type":"object","required":required,"properties":fields,"additionalProperties":false}
    })
}

pub(super) fn list() -> Value {
    let mut tools = vec![
        schema(
            "context",
            "Refresh the local index and return ranked source with provenance and continuation.",
            &["query"],
            json!({"query":string(512),
                "budget":integer(retrieval::MIN_BUDGET as u64, retrieval::MAX_BUDGET as u64, retrieval::DEFAULT_BUDGET as u64),
                "continuation":string(67)}),
        ),
        schema(
            "search",
            "Find paths matching a literal phrase in the last committed index.",
            &["query"],
            json!({"query":string(512),"limit":integer(1, MAX_PATHS.into(), MAX_PATHS.into())}),
        ),
        schema(
            "symbol",
            "Read facts and resolved local imports for an indexed relative file path.",
            &["path"],
            json!({"path":string(4096),"limit":integer(1, MAX_FACTS.into(), 64)}),
        ),
        schema(
            "project",
            "Report index readiness and local Git HEAD without returning absolute paths.",
            &[],
            json!({}),
        ),
    ];
    tools.extend(handoff::schemas());
    json!({"tools":tools})
}

pub(super) fn text(arguments: &mut Map<String, Value>, key: &str, max: usize) -> Option<String> {
    match arguments.remove(key)? {
        Value::String(text)
            if !text.trim().is_empty() && text.len() <= max && !text.contains('\0') =>
        {
            Some(text)
        }
        _ => None,
    }
}

fn number(
    arguments: &mut Map<String, Value>,
    key: &'static str,
    min: u64,
    max: u64,
    default: u64,
) -> Result<u64, CallError> {
    match arguments.remove(key) {
        None => Ok(default),
        Some(value) => value
            .as_u64()
            .filter(|n| (min..=max).contains(n))
            .ok_or(CallError::Arguments(key)),
    }
}

fn valid_path(key: &str) -> bool {
    cs_core::git::valid_key(key)
        && !key.contains(['\\', ':'])
        && !key.chars().any(char::is_control)
        && key.split('/').count() <= 65
}

pub(super) fn parse(mut params: Map<String, Value>) -> Result<Call, CallError> {
    let name = params
        .remove("name")
        .ok_or(CallError::Envelope("Missing tool name"))?;
    params.remove("_meta");
    let mut args = match params.remove("arguments") {
        None => Map::new(),
        Some(Value::Object(args)) => args,
        _ => return Err(CallError::Envelope("Expected an arguments object")),
    };
    if !params.is_empty() {
        return Err(CallError::Envelope("Unexpected tools/call field"));
    }
    let name = name
        .as_str()
        .ok_or(CallError::Envelope("Expected a tool name string"))?;
    if !matches!(name, "context" | "search" | "symbol" | "project")
        && !handoff::NAMES.contains(&name)
    {
        return Err(CallError::Envelope("Unknown tool"));
    }
    let timeout_ms = number(
        &mut args,
        "timeout_ms",
        1,
        MAX_TIMEOUT_MS,
        DEFAULT_TIMEOUT_MS,
    )?;
    let tool = match name {
        "context" => {
            let query = text(&mut args, "query", 512).ok_or(CallError::Arguments("query"))?;
            let budget = number(
                &mut args,
                "budget",
                retrieval::MIN_BUDGET as u64,
                retrieval::MAX_BUDGET as u64,
                retrieval::DEFAULT_BUDGET as u64,
            )? as usize;
            let continuation = if args.contains_key("continuation") {
                Some(
                    text(&mut args, "continuation", 67)
                        .ok_or(CallError::Arguments("continuation"))?,
                )
            } else {
                None
            };
            Request {
                task: &query,
                budget,
                continuation: continuation.as_deref(),
                weights: Default::default(),
            }
            .validate()
            .map_err(|_| CallError::Arguments("context query or continuation"))?;
            Tool::Context {
                query,
                budget,
                continuation,
            }
        }
        "search" => Tool::Search {
            query: text(&mut args, "query", 512).ok_or(CallError::Arguments("query"))?,
            limit: number(&mut args, "limit", 1, MAX_PATHS.into(), MAX_PATHS.into())? as usize,
        },
        "symbol" => Tool::Symbol {
            path: text(&mut args, "path", 4096)
                .filter(|path| valid_path(path))
                .ok_or(CallError::Arguments("path"))?,
            limit: number(&mut args, "limit", 1, MAX_FACTS.into(), 64)? as u16,
        },
        "project" => Tool::Project,
        _ => Tool::Session(handoff::parse(name, &mut args)?),
    };
    if !args.is_empty() {
        return Err(CallError::Arguments("unexpected tool argument"));
    }
    Ok(Call { tool, timeout_ms })
}

pub(super) fn execute(
    project: &Project,
    tool: Tool,
    cancel: Arc<AtomicBool>,
) -> Result<Value, IndexError> {
    match tool {
        Tool::Context {
            query,
            budget,
            continuation,
        } => {
            let page = project.context_cancellable(
                &Request {
                    task: &query,
                    budget,
                    continuation: continuation.as_deref(),
                    weights: Default::default(),
                },
                cancel,
            )?;
            let evidence: Vec<_> = page.evidence.into_iter().map(|item| {
                let s = item.signals;
                json!({
                    "path":item.path,"start_byte":item.range.start,"end_byte":item.range.end,
                    "text":item.text,"source_hash":item.source_hash,"score":item.score,"syntax_boundary":item.syntax_boundary,
                    "parsed":item.parsed,"truncated":item.truncated,
                    "signals":{"lexical_terms":s.lexical_terms,"exact_symbols":s.exact_symbols,
                        "references":s.references,"dependency":s.dependency,"current_change":s.current_change,
                        "recent_revision":s.recent_revision,"co_changes":s.co_changes,
                        "related_test":s.related_test,"generated":s.generated,"large_file":s.large_file}
                })
            }).collect();
            Ok(json!({
                "ranking":retrieval::RANKING_VERSION,"indexed_files":page.indexed_files,
                "source_bytes":page.used_bytes,"candidates_limited":page.candidates_limited,
                "source_changed":page.source_changed,"git_unavailable":page.git_unavailable,
                "recommend_source":page.recommend_source,"evidence":evidence,
                "continuation":page.continuation
            }))
        }
        Tool::Search { query, limit } => {
            let mut paths = project.search_cancellable(&query, cancel)?;
            let limited = paths.len() > limit || paths.len() == usize::from(MAX_PATHS);
            paths.truncate(limit);
            Ok(json!({"paths":paths,"limited":limited,"snapshot":"committed"}))
        }
        Tool::Symbol { path, limit } => {
            let (structure, limited) = project.symbols_cancellable(&path, limit, cancel)?;
            let facts: Vec<_> = structure.facts.into_iter().map(|f| json!({
                "kind":f.kind,"name":f.name,"start_byte":f.start,"end_byte":f.end,"target":f.target
            })).collect();
            Ok(
                json!({"path":path,"analysis":structure.status,"facts":facts,"limited":limited,"snapshot":"committed"}),
            )
        }
        Tool::Project => {
            let index = match project.index_state()? {
                IndexState::Missing => "missing",
                IndexState::Unready => "unready",
                IndexState::Ready => "ready",
            };
            let git = match project.checkout_head() {
                Ok(Some(head)) => {
                    json!({"status":"available","branch":head.branch,"head":head.commit})
                }
                Ok(None) => json!({"status":"absent"}),
                Err(_) => json!({"status":"unavailable"}),
            };
            Ok(json!({"index":index,"git":git}))
        }
        Tool::Session(request) => handoff::execute(project, request, cancel),
    }
}
