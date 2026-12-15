use crate::{Error, Launch};
use serde_json::{Value, json};
use toml::{Table, Value as Toml};

const OWNER: &str = "contextsqueeze";
const SIGNATURE: &str = "contextsqueeze-codex-backup-v1";
const BEGIN: &str = "# BEGIN ContextSqueeze managed MCP server";
const END: &str = "# END ContextSqueeze managed MCP server";
const MAX_BLOCK: usize = 26 * 1024;

pub struct Record {
    pub before: Option<String>,
    pub before_block: Option<String>,
    pub after_hash: String,
    pub after_block: Option<String>,
    pub restorable: bool,
}

fn opt_text(data: &Value, key: &str, max: usize) -> Result<Option<String>, Error> {
    match data.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.len() <= max => Ok(Some(s.clone())),
        _ => Err(Error::Backup),
    }
}

impl Record {
    pub fn decode(raw: &str) -> Result<Self, Error> {
        let data: Value = serde_json::from_str(raw).map_err(|_| Error::Backup)?;
        if data.get("format").and_then(Value::as_str) != Some(SIGNATURE) {
            return Err(Error::Backup);
        }
        let after_hash = data
            .get("after")
            .and_then(Value::as_str)
            .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or(Error::Backup)?
            .to_owned();
        let before = opt_text(&data, "before", crate::config_fs::MAX_CONFIG)?;
        let before_block = opt_text(&data, "before_block", MAX_BLOCK)?;
        let after_block = opt_text(&data, "after_block", MAX_BLOCK)?;
        for block in [&before_block, &after_block].into_iter().flatten() {
            if !block.starts_with("\n\n# BEGIN ContextSqueeze managed MCP server\n")
                || !block.ends_with("\n# END ContextSqueeze managed MCP server\n")
                || !matches!(entry(&parse(block)?), Ok(Some(_)))
            {
                return Err(Error::Backup);
            }
        }
        let restorable = data
            .get("restorable")
            .and_then(Value::as_bool)
            .ok_or(Error::Backup)?;
        Ok(Self {
            before,
            before_block,
            after_hash,
            after_block,
            restorable,
        })
    }

    pub fn encode(&self) -> String {
        json!({
            "format":SIGNATURE,"before":self.before,"before_block":self.before_block,
            "after":self.after_hash,"after_block":self.after_block,"restorable":self.restorable,
        })
        .to_string()
    }
}

pub fn digest(contents: Option<&str>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[u8::from(contents.is_some())]);
    hasher.update(contents.unwrap_or_default().as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub fn parse(text: &str) -> Result<Table, Error> {
    toml::from_str(text).map_err(|_| Error::InvalidConfig)
}

pub fn entry(doc: &Table) -> Result<Option<&Toml>, Error> {
    match doc.get("mcp_servers") {
        Some(Toml::Table(servers)) => Ok(servers.get(OWNER)),
        Some(_) => Err(Error::ConfigShape),
        None => Ok(None),
    }
}

pub fn managed<'a>(text: &str, journal: &'a Option<Record>) -> Result<Option<&'a str>, Error> {
    if text.matches(BEGIN).count() > 1 || text.matches(END).count() > 1 {
        return Err(Error::MalformedEntry);
    }
    let doc = parse(text)?;
    let present = entry(&doc)?.is_some();
    let block = journal.as_ref().and_then(|journal| {
        [&journal.after_block, &journal.before_block]
            .into_iter()
            .filter_map(Option::as_deref)
            .find(|block| text.matches(block).count() == 1)
    });
    match (present, block) {
        (true, Some(block))
            if text.matches(BEGIN).count() == 1 && text.matches(END).count() == 1 =>
        {
            if parse(block)
                .ok()
                .and_then(|doc| entry(&doc).ok().flatten().cloned())
                .as_ref()
                != entry(&doc)?
            {
                return Err(Error::Ownership);
            }
            Ok(Some(block))
        }
        (false, None) if !text.contains(BEGIN) && !text.contains(END) => Ok(None),
        _ => Err(Error::Ownership),
    }
}

pub fn build(launch: &Launch) -> String {
    format!(
        "\n\n{BEGIN}\n[mcp_servers.contextsqueeze]\ncommand = {}\nargs = [\"mcp\", \"--root\", {}]\n{END}\n",
        json!(launch.executable),
        json!(launch.root)
    )
}

pub fn read_launch(block: &str) -> Result<Launch, Error> {
    let table = parse(block)?;
    let server = entry(&table)?
        .and_then(Toml::as_table)
        .ok_or(Error::MalformedEntry)?;
    let executable = server
        .get("command")
        .and_then(Toml::as_str)
        .ok_or(Error::MalformedEntry)?;
    let items = server
        .get("args")
        .and_then(Toml::as_array)
        .ok_or(Error::MalformedEntry)?;
    let [verb, flag, root] = items.as_slice() else {
        return Err(Error::MalformedEntry);
    };
    if server.len() != 2 || verb.as_str() != Some("mcp") || flag.as_str() != Some("--root") {
        return Err(Error::MalformedEntry);
    }
    Ok(Launch {
        executable: executable.to_owned(),
        root: root.as_str().ok_or(Error::MalformedEntry)?.to_owned(),
    })
}

fn unrelated(mut doc: Table) -> Result<Table, Error> {
    if let Some(servers) = doc.get_mut("mcp_servers") {
        let servers = servers.as_table_mut().ok_or(Error::ConfigShape)?;
        servers.remove(OWNER);
        if servers.is_empty() {
            doc.remove("mcp_servers");
        }
    }
    Ok(doc)
}

pub fn edit(text: &str, old: Option<&str>, new: Option<&str>) -> Result<String, Error> {
    let next = match old {
        Some(old) => text.replacen(old, new.unwrap_or_default(), 1),
        None => format!("{text}{}", new.unwrap_or_default()),
    };
    let previous = unrelated(parse(text)?)?;
    let result = parse(&next)?;
    if entry(&result)?.is_some() != new.is_some() || unrelated(result)? != previous {
        return Err(Error::ConfigShape);
    }
    Ok(next)
}
