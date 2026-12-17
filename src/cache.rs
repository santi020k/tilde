//! Results of earlier runs, so that a file that has not changed is not checked again.
//!
//! A file's findings depend only on its text, its path from the root, the configuration with its
//! word lists, and the release of tilde. The cache keeps the findings of each file by its path,
//! with a hash of its text, under a fingerprint of the rest. A file whose size, times, and identity
//! are those it had when it was read is not read again; any other file is read, and checked again
//! only when its text changed. So a cache that comes from another checkout, as in CI, still saves
//! the checking. On Unix the stamp holds the time of the file's last change, which no tool can set
//! back; on Windows it is the size and the time of the last write, as in ESLint and cspell.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::check::{Finding, Rule};
use crate::language;

/// Changes when the layout of the file or the meaning of an entry does.
const FORMAT: u32 = 1;

/// A file that changed this shortly before a run may change again within the same tick of the file
/// system's clock without its times showing it, so its times are not trusted.
const RACY: Duration = Duration::from_secs(2);

#[derive(Deserialize, Serialize)]
struct Stored {
    format: u32,
    fingerprint: String,
    files: BTreeMap<String, Entry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Entry {
    /// The size, times, and identity of the file when it was read, unless they were too recent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    /// Of the text, or none for a binary file, which is not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
    /// Line, column, word, and the name of the rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    findings: Vec<(usize, usize, String, String)>,
}

impl Entry {
    pub fn binary(stamp: Option<String>) -> Self {
        Self {
            stamp,
            hash: None,
            findings: Vec::new(),
        }
    }

    pub fn text(stamp: Option<String>, hash: String, findings: &[Finding]) -> Self {
        let findings = findings
            .iter()
            .map(|finding| {
                let rule = finding.rule.name().to_owned();
                (finding.line, finding.column, finding.word.clone(), rule)
            })
            .collect();
        Self {
            stamp,
            hash: Some(hash),
            findings,
        }
    }

    /// The findings, or nothing when a rule has a name this release does not know.
    fn findings(&self) -> Option<Vec<Finding>> {
        self.findings
            .iter()
            .map(|(line, column, word, rule)| {
                Some(Finding {
                    line: *line,
                    column: *column,
                    word: word.clone(),
                    rule: rule_named(rule)?,
                })
            })
            .collect()
    }
}

fn rule_named(name: &str) -> Option<Rule> {
    [Rule::UnknownWord, Rule::ForbiddenWord]
        .into_iter()
        .find(|rule| rule.name() == name)
}

/// The cache of one root and configuration, shared by every thread of a run.
pub struct Cache {
    path: PathBuf,
    fingerprint: String,
    started: SystemTime,
    entries: BTreeMap<String, Entry>,
    /// The files this run reached, by key, with a new entry for each one that changed.
    reached: Mutex<HashMap<String, Option<Entry>>>,
    /// The directories and files this run walked, from the root.
    walked: Mutex<Vec<PathBuf>>,
}

impl Cache {
    /// Opens the cache of a root and its configuration. `location` is the file, or a directory to
    /// keep it in, relative to `directory`; without one it is in the directory for languages.
    pub fn open(
        location: Option<&Path>,
        directory: &Path,
        root: &Path,
        config: Option<&Path>,
        inputs: &[PathBuf],
    ) -> Result<Self> {
        let name = format!("{}.json", name(root, config));
        let path = match location {
            Some(location) => {
                let location = directory.join(location);
                let text = location.as_os_str().to_string_lossy();
                if location.is_dir() || text.ends_with(['/', std::path::MAIN_SEPARATOR]) {
                    location.join(name)
                } else {
                    location
                }
            }
            None => language::cache_directory()
                .context(
                    "found no directory for the cache; set TILDE_CACHE_DIR or --cache-location",
                )?
                .join("checks")
                .join(name),
        };
        let fingerprint = fingerprint(inputs)?;
        let entries = read(&path)
            .filter(|stored| stored.format == FORMAT && stored.fingerprint == fingerprint)
            .map(|stored| stored.files)
            .unwrap_or_default();
        Ok(Self {
            path,
            fingerprint,
            started: SystemTime::now(),
            entries,
            reached: Mutex::new(HashMap::new()),
            walked: Mutex::new(Vec::new()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Notes a directory or file that the run walks, relative to the root, so that the entries
    /// below it that the run does not reach can go.
    pub fn walk(&self, relative: &Path) {
        self.walked
            .lock()
            .expect("no thread panicked")
            .push(relative.to_path_buf());
    }

    /// What identifies the file as it is now, unless it changed too recently to tell.
    pub fn stamp(&self, metadata: &Metadata) -> Option<String> {
        let modified = nanoseconds(metadata.modified().ok()?);
        let mut stamp = format!("{}:{modified}", metadata.len());
        let mut latest = modified;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // Unlike the time of the last change, no tool can set this one back.
            let changed =
                i128::from(metadata.ctime()) * 1_000_000_000 + i128::from(metadata.ctime_nsec());
            latest = latest.max(changed);
            write!(stamp, ":{changed}:{}:{}", metadata.ino(), metadata.dev())
                .expect("a string takes any text");
        }
        let trusted = nanoseconds(self.started.checked_sub(RACY)?);
        (latest < trusted).then_some(stamp)
    }

    /// The findings of a file whose stamp shows that it has not changed since they were stored:
    /// `Some(None)` for a binary file.
    pub fn unchanged(&self, key: &str, stamp: Option<&str>) -> Option<Option<Vec<Finding>>> {
        let entry = self.entries.get(key)?;
        if stamp.is_none() || entry.stamp.as_deref() != stamp {
            return None;
        }
        let findings = match entry.hash {
            Some(_) => Some(entry.findings()?),
            None => None,
        };
        self.reach(key, None);
        Some(findings)
    }

    /// The findings stored for a file with this text.
    pub fn findings(&self, key: &str, hash: &str) -> Option<Vec<Finding>> {
        let entry = self.entries.get(key)?;
        if entry.hash.as_deref() == Some(hash) {
            entry.findings()
        } else {
            None
        }
    }

    pub fn store(&self, key: &str, entry: Entry) {
        let changed = self.entries.get(key) != Some(&entry);
        self.reach(key, changed.then_some(entry));
    }

    fn reach(&self, key: &str, entry: Option<Entry>) {
        self.reached
            .lock()
            .expect("no thread panicked")
            .insert(key.to_owned(), entry);
    }

    /// Writes what changed, and drops the entries of files that the run walked past without
    /// reaching, because they are gone or left out now. Another run may have saved since this one
    /// started, as the tasks of a monorepo do, so the file is read again and only changed.
    pub fn save(self) -> Result<()> {
        let reached = self.reached.into_inner().expect("no thread panicked");
        let walked = self.walked.into_inner().expect("no thread panicked");
        let gone: Vec<&String> = self
            .entries
            .keys()
            .filter(|key| !reached.contains_key(*key))
            .filter(|key| walked.iter().any(|path| Path::new(key).starts_with(path)))
            .collect();
        let changed: Vec<(String, Entry)> = reached
            .into_iter()
            .filter_map(|(key, entry)| Some((key, entry?)))
            .collect();
        if gone.is_empty() && changed.is_empty() {
            return Ok(());
        }
        let mut files = read(&self.path)
            .filter(|stored| stored.format == FORMAT && stored.fingerprint == self.fingerprint)
            .map(|stored| stored.files)
            .unwrap_or_default();
        for key in gone {
            files.remove(key);
        }
        files.extend(changed);
        let stored = Stored {
            format: FORMAT,
            fingerprint: self.fingerprint,
            files,
        };
        let save = || -> Result<()> {
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            language::replace(&self.path, &serde_json::to_vec(&stored)?)
        };
        save().with_context(|| format!("could not save the cache in {}", self.path.display()))
    }
}

/// A damaged or unreadable cache is as good as none: the run rebuilds it.
fn read(path: &Path) -> Option<Stored> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The hash of a file's text, as the cache keeps it.
pub fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes)[..16])
}

/// Names the cache file of a root and its configuration, so that projects, and configurations
/// named with `--config`, do not overwrite each other's.
fn name(root: &Path, config: Option<&Path>) -> String {
    let identity = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut hasher = Sha256::new();
    hasher.update(identity(root).as_os_str().as_encoded_bytes());
    hasher.update([0]);
    if let Some(config) = config {
        hasher.update(identity(config).as_os_str().as_encoded_bytes());
    }
    hex(&hasher.finalize()[..16])
}

/// What every file's findings depend on besides its text and path: this release of tilde, and the
/// configuration with its word lists, byte for byte. Languages come with the release.
fn fingerprint(inputs: &[PathBuf]) -> Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(format!(
        "tilde {} cache {FORMAT}\0",
        env!("CARGO_PKG_VERSION")
    ));
    // A development build keeps its version while its code changes.
    if cfg!(debug_assertions) {
        if let Ok(metadata) = std::env::current_exe().and_then(std::fs::metadata) {
            let modified = metadata.modified().map(nanoseconds).unwrap_or_default();
            hasher.update(format!("build {} {modified}\0", metadata.len()));
        }
    }
    for input in inputs {
        let bytes =
            std::fs::read(input).with_context(|| format!("could not read {}", input.display()))?;
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hex(&hasher.finalize()))
}

fn nanoseconds(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i128::try_from(after.as_nanos()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("a string takes any text");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(directory: &Path) -> Cache {
        Cache::open(
            Some(Path::new("cache.json")),
            directory,
            directory,
            None,
            &[],
        )
        .unwrap()
    }

    #[test]
    fn entries_keep_their_findings() {
        let finding = Finding {
            line: 3,
            column: 4,
            word: "recieve".to_owned(),
            rule: Rule::ForbiddenWord,
        };
        let entry = Entry::text(None, hash(b"text"), std::slice::from_ref(&finding));
        assert_eq!(entry.findings().unwrap(), [finding]);
        let unknown = Entry {
            findings: vec![(1, 1, "word".to_owned(), "a-later-rule".to_owned())],
            ..entry
        };
        assert!(unknown.findings().is_none());
    }

    #[test]
    fn recent_changes_leave_no_stamp() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("a.md");
        std::fs::write(&path, "text").unwrap();
        let mut cache = cache(temp.path());
        let metadata = std::fs::metadata(&path).unwrap();
        assert!(cache.stamp(&metadata).is_none());
        cache.started = SystemTime::now() + Duration::from_secs(60);
        assert!(cache.stamp(&metadata).is_some());
    }

    #[test]
    fn a_stamp_or_a_hash_finds_an_entry() {
        let temp = tempfile::tempdir().unwrap();
        let mut cache = cache(temp.path());
        cache.entries.insert(
            "a.md".to_owned(),
            Entry::text(Some("1:2".to_owned()), hash(b"old"), &[]),
        );
        cache
            .entries
            .insert("b.bin".to_owned(), Entry::binary(Some("3:4".to_owned())));
        assert_eq!(cache.unchanged("a.md", Some("1:2")), Some(Some(Vec::new())));
        assert_eq!(cache.unchanged("a.md", Some("1:3")), None);
        assert_eq!(cache.unchanged("a.md", None), None);
        assert_eq!(cache.unchanged("b.bin", Some("3:4")), Some(None));
        assert_eq!(cache.findings("a.md", &hash(b"old")), Some(Vec::new()));
        assert_eq!(cache.findings("a.md", &hash(b"new")), None);
        assert_eq!(cache.findings("c.md", &hash(b"old")), None);
    }

    #[test]
    fn saving_drops_what_the_run_walked_past() {
        let temp = tempfile::tempdir().unwrap();
        let entry = |text: &[u8]| Entry::text(None, hash(text), &[]);
        let first = cache(temp.path());
        for key in ["docs/a.md", "docs/b.md", "src/c.rs"] {
            first.store(key, entry(key.as_bytes()));
        }
        first.save().unwrap();

        let second = cache(temp.path());
        assert_eq!(second.entries.len(), 3);
        second.walk(Path::new("docs"));
        second.store("docs/a.md", entry(b"docs/a.md"));
        second.store("docs/new.md", entry(b"new"));
        second.save().unwrap();
        let keys: Vec<_> = cache(temp.path()).entries.into_keys().collect();
        assert_eq!(keys, ["docs/a.md", "docs/new.md", "src/c.rs"]);
    }

    #[test]
    fn another_configuration_starts_over() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("tilde.toml");
        std::fs::write(&config, "words = []\n").unwrap();
        let open = || {
            Cache::open(
                Some(Path::new("cache.json")),
                temp.path(),
                temp.path(),
                Some(&config),
                std::slice::from_ref(&config),
            )
            .unwrap()
        };
        let cache = open();
        cache.store("a.md", Entry::binary(None));
        cache.save().unwrap();
        assert_eq!(open().entries.len(), 1);
        std::fs::write(&config, "words = [\"qwxzy\"]\n").unwrap();
        assert!(open().entries.is_empty());
    }
}
