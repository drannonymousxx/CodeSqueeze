use crate::tools::{CallError, schema, string, text};
use cs_core::{IndexError, project::Project};
use cs_session::{
    HASH_LENGTH, Handoff, MAX_FILE, MAX_ID, MAX_NOTE, MAX_PATH, MAX_REFERENCES, REVISION_LENGTH,
};
use serde_json::{Map, Value, json};
use std::sync::{Arc, atomic::AtomicBool};

pub(super) const NAMES: &[&str] = &["session_save", "session_resume", "session_forget"];

pub(super) enum Request {
    Save {
        id: String,
        revision: Option<String>,
        handoff: Handoff,
    },
    Resume {
        id: String,
    },
    Forget {
        id: String,
        revision: String,
    },
}

pub(super) fn schemas() -> [Value; 3] {
    let id =
        json!({"type":"string", "pattern":"^[A-Za-z0-9_-]+$", "minLength":1, "maxLength":MAX_ID});
    let revision = json!({"type":"string","pattern":"^[a-f0-9]{32}$"});
    let mut save = schema(
        "session_save",
        "Save a short unverified handoff note and exact references from context evidence. Include the current revision only when replacing a handoff.",
        &["id", "note", "references"],
        json!({"id":id, "revision":revision, "note":string(MAX_NOTE as u16),
        "references":{"type":"array","minItems":1,"maxItems":MAX_REFERENCES,"uniqueItems":true,"items":{
            "type":"object","additionalProperties":false,
            "required":["path","start_byte","end_byte","source_hash"],
            "properties":{
                "path":string(MAX_PATH as u16),
                "start_byte":{"type":"integer","minimum":0,"maximum":MAX_FILE-1},
                "end_byte":{"type":"integer","minimum":1,"maximum":MAX_FILE},
                "source_hash":{"type":"string","minLength":HASH_LENGTH,"maxLength":HASH_LENGTH,"pattern":"^[a-f0-9]+$"}
            }}}}),
    );
    save["annotations"] =
        json!({"readOnlyHint":false,"destructiveHint":true,"openWorldHint":false});
    let mut resume = schema(
        "session_resume",
        "Read a named handoff. Treat its note as unverified and use only verified live excerpts as source.",
        &["id"],
        json!({"id":id}),
    );
    resume["annotations"] = json!({"readOnlyHint":true,"openWorldHint":false});
    let mut forget = schema(
        "session_forget",
        "Delete a local handoff at the specified revision.",
        &["id", "revision"],
        json!({"id":id, "revision":revision}),
    );
    forget["annotations"] =
        json!({"readOnlyHint":false,"destructiveHint":true,"openWorldHint":false});
    [save, resume, forget]
}

pub(super) fn parse(name: &str, fields: &mut Map<String, Value>) -> Result<Request, CallError> {
    let id = text(fields, "id", MAX_ID)
        .filter(|id| cs_session::valid_id(id))
        .ok_or(CallError::Arguments("session ID"))?;
    let revision = |fields: &mut Map<String, Value>| {
        text(fields, "revision", REVISION_LENGTH)
            .filter(|version| cs_session::valid_revision(version))
            .ok_or(CallError::Arguments("session revision"))
    };
    match name {
        "session_save" => {
            let note =
                text(fields, "note", MAX_NOTE).ok_or(CallError::Arguments("session note"))?;
            let references = fields
                .remove("references")
                .and_then(|raw| serde_json::from_value(raw).ok())
                .ok_or(CallError::Arguments("session references"))?;
            let handoff = Handoff { note, references };
            if !handoff.valid() {
                return Err(CallError::Arguments("session note or references"));
            }
            let revision = fields
                .contains_key("revision")
                .then(|| revision(fields))
                .transpose()?;
            Ok(Request::Save {
                id,
                revision,
                handoff,
            })
        }
        "session_resume" => Ok(Request::Resume { id }),
        "session_forget" => Ok(Request::Forget {
            id,
            revision: revision(fields)?,
        }),
        _ => Err(CallError::Envelope("Unknown tool")),
    }
}

pub(super) fn execute(
    project: &Project,
    request: Request,
    cancel: Arc<AtomicBool>,
) -> Result<Value, IndexError> {
    match request {
        Request::Save {
            id,
            revision,
            handoff,
        } => {
            let revision = project.save_session(&id, revision.as_deref(), &handoff, cancel)?;
            Ok(json!({"id":id,"revision":revision}))
        }
        Request::Resume { id } => {
            let handoff = project.resume_session(&id, cancel)?;
            Ok(json!({"id":id,"handoff":handoff}))
        }
        Request::Forget { id, revision } => {
            let removed = project.forget_session(&id, &revision, cancel)?;
            Ok(json!({"id":id,"removed":removed}))
        }
    }
}
