use crate::{Error, Result};
use git2::{Repository, Signature, Time};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::Path};

pub const SOURCE: &str = include_str!("../../../benchmarks/phase12/corpus.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corpus {
    pub schema_version: u32,
    pub benchmark_id: String,
    pub corpus_version: u32,
    pub trials: u8,
    pub timeout_ms: u64,
    pub budgets: Vec<usize>,
    pub repositories: Vec<Fixture>,
    pub retrieval: Vec<Retrieval>,
    pub sessions: Vec<Session>,
    pub compression: Vec<Compression>,
    pub agent_tasks: Vec<AgentTask>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: String,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub id: String,
    pub files: Vec<File>,
    pub edit: File,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub path: String,
    pub contains: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retrieval {
    pub id: String,
    pub repository: String,
    pub query: String,
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub git_edit: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub repository: String,
    pub query: String,
    pub evidence: Evidence,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum CompressionFormat {
    Log,
    Json,
    Test,
    Lint,
    StackTrace,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compression {
    pub id: String,
    pub format: CompressionFormat,
    pub repeat: String,
    pub copies: usize,
    #[serde(default)]
    pub prefix: String,
    pub failure: String,
    pub checks: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentTask {
    pub id: String,
    pub repository: String,
    pub prompt: String,
    pub source: String,
    pub value: i64,
}

fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 40
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn safe_path(value: &str) -> bool {
    // The shipped fixture format uses portable, single-component source filenames.
    value.len() <= 96
        && !value.starts_with('.')
        && value.split_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && !matches!(
                    stem.to_ascii_uppercase().as_str(),
                    "CON" | "PRN" | "AUX" | "NUL"
                )
                && !["COM", "LPT"].iter().any(|prefix| {
                    let upper = stem.to_ascii_uppercase();
                    upper
                        .strip_prefix(prefix)
                        .is_some_and(|tail| tail.len() == 1 && tail.as_bytes()[0].is_ascii_digit())
                })
                && !ext.is_empty()
                && !stem.ends_with(' ')
                && ext.bytes().all(|b| b.is_ascii_lowercase())
                && stem
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        })
}

fn query(value: &str) -> bool {
    value.len() <= 512
        && !value.contains(char::is_control)
        && value.chars().any(char::is_alphanumeric)
}

impl Corpus {
    pub fn parse(raw: &str) -> Result<Self> {
        if raw.len() > 128 * 1024 {
            return Err(Error::Corpus);
        }
        let corpus: Self = serde_json::from_str(raw).map_err(|_| Error::Corpus)?;
        if corpus.schema_version != 1
            || corpus.corpus_version == 0
            || !id(&corpus.benchmark_id)
            || !(1..=25).contains(&corpus.trials)
            || !(100..=60_000).contains(&corpus.timeout_ms)
            || corpus.budgets.is_empty()
            || corpus.budgets.len() > 4
            || corpus.budgets.iter().any(|b| !(256..=4096).contains(b))
            || !corpus.budgets.windows(2).all(|p| p[0] < p[1])
        {
            return Err(Error::Corpus);
        }
        corpus.validate_fixtures()?;
        corpus.validate_cases()?;
        Ok(corpus)
    }

    fn validate_fixtures(&self) -> Result<()> {
        let mut fixtures = BTreeSet::new();
        if !(2..=8).contains(&self.repositories.len()) {
            return Err(Error::Corpus);
        }
        for fixture in &self.repositories {
            if !id(&fixture.id)
                || !fixtures.insert(&fixture.id)
                || !(1..=32).contains(&fixture.files.len())
            {
                return Err(Error::Corpus);
            }
            let mut paths = BTreeSet::new();
            for file in &fixture.files {
                if !safe_path(&file.path)
                    || file.text.is_empty()
                    || file.text.len() > 8192
                    || !paths.insert(file.path.to_lowercase())
                {
                    return Err(Error::Corpus);
                }
            }
            if !fixture.files.iter().any(|f| f.path == fixture.edit.path)
                || fixture.edit.text.len() > 8192
            {
                return Err(Error::Corpus);
            }
        }
        Ok(())
    }

    fn validate_cases(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut unique = |name: &str| id(name) && ids.insert(name.to_owned());
        if self.retrieval.len()
            + self.sessions.len()
            + self.compression.len()
            + self.agent_tasks.len()
            > 40
            || self.retrieval.is_empty()
            || self.sessions.is_empty()
            || self.compression.is_empty()
        {
            return Err(Error::Corpus);
        }
        for case in &self.retrieval {
            let fixture = self.fixture(&case.repository)?;
            let mut paths = BTreeSet::new();
            if !unique(&case.id)
                || !query(&case.query)
                || !(1..=8).contains(&case.evidence.len())
                || !case
                    .evidence
                    .iter()
                    .all(|item| paths.insert(&item.path) && fixture.knows(item, case.git_edit))
            {
                return Err(Error::Corpus);
            }
        }
        for case in &self.sessions {
            let fixture = self.fixture(&case.repository)?;
            if !unique(&case.id)
                || !query(&case.query)
                || !fixture.knows(&case.evidence, false)
                || case.evidence.path != fixture.edit.path
                || fixture.edit.text.contains(&case.evidence.contains)
            {
                return Err(Error::Corpus);
            }
        }
        for case in &self.compression {
            if !unique(&case.id)
                || case.copies == 0
                || case.repeat.is_empty()
                || case
                    .input_size()
                    .is_none_or(|n| n > cs_compress::MAX_INPUT_BYTES)
                || !(1..=12).contains(&case.checks.len())
                || case.checks.iter().any(|c| {
                    c.is_empty()
                        || !(case.prefix.contains(c)
                            || case.failure.contains(c)
                            || case.repeat.contains(c))
                })
            {
                return Err(Error::Corpus);
            }
            if matches!(case.format, CompressionFormat::Json)
                && (!case.prefix.is_empty()
                    || serde_json::from_str::<serde_json::Value>(&case.repeat).is_err()
                    || serde_json::from_str::<serde_json::Value>(&case.failure).is_err())
            {
                return Err(Error::Corpus);
            }
        }
        for case in &self.agent_tasks {
            let fixture = self.fixture(&case.repository)?;
            if !unique(&case.id)
                || !query(&case.prompt)
                || !fixture.files.iter().any(|f| f.path == case.source)
            {
                return Err(Error::Corpus);
            }
        }
        Ok(())
    }

    pub fn fixture(&self, name: &str) -> Result<&Fixture> {
        self.repositories
            .iter()
            .find(|f| f.id == name)
            .ok_or(Error::Corpus)
    }
}

impl Fixture {
    fn knows(&self, item: &Evidence, edited: bool) -> bool {
        !item.contains.is_empty()
            && self.files.iter().any(|file| {
                file.path == item.path
                    && if edited && self.edit.path == item.path {
                        self.edit.text.contains(&item.contains)
                    } else {
                        file.text.contains(&item.contains)
                    }
            })
    }

    pub fn materialize(&self, root: &Path, edited: bool) -> Result<String> {
        fs::create_dir(root)?;
        let repo = Repository::init_opts(
            root,
            git2::RepositoryInitOptions::new().external_template(false),
        )?;
        repo.config()?.set_bool("core.autocrlf", false)?;
        for file in &self.files {
            fs::write(root.join(&file.path), &file.text)?;
        }
        let mut builder = repo.treebuilder(None)?;
        for file in &self.files {
            builder.insert(&file.path, repo.blob(file.text.as_bytes())?, 0o100644)?;
        }
        let tree = repo.find_tree(builder.write()?)?;
        let mut index = repo.index()?;
        index.read_tree(&tree)?;
        index.write()?;
        let author = Signature::new(
            "ContextSqueeze fixture",
            "fixture@example.invalid",
            &Time::new(1_700_000_000, 0),
        )?;
        let commit = repo.commit(
            Some("HEAD"),
            &author,
            &author,
            "Pinned benchmark fixture",
            &tree,
            &[],
        )?;
        if edited {
            self.apply_edit(root)?;
        }
        Ok(commit.to_string())
    }

    pub fn apply_edit(&self, root: &Path) -> Result<()> {
        fs::write(root.join(&self.edit.path), &self.edit.text)?;
        Ok(())
    }
}

impl Compression {
    fn input_size(&self) -> Option<usize> {
        self.repeat
            .len()
            .checked_add(1)?
            .checked_mul(self.copies)?
            .checked_add(self.failure.len() + self.prefix.len() + 2)
    }

    pub fn input(&self) -> String {
        if matches!(self.format, CompressionFormat::Json) {
            format!(
                "[{}{}]",
                format!("{},", self.repeat).repeat(self.copies),
                self.failure
            )
        } else {
            format!(
                "{}{}{}",
                self.prefix,
                self.repeat.repeat(self.copies),
                self.failure
            )
        }
    }

    pub fn mode(&self) -> cs_compress::Format {
        match self.format {
            CompressionFormat::Log => cs_compress::Format::Log,
            CompressionFormat::Json => cs_compress::Format::Json,
            CompressionFormat::Test => cs_compress::Format::Test,
            CompressionFormat::Lint => cs_compress::Format::Lint,
            CompressionFormat::StackTrace => cs_compress::Format::StackTrace,
        }
    }
}
