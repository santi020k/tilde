//! Walks a repository and checks its files in parallel.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};

use crate::cache::{self, Cache, Entry};
use crate::check::{self, Finding};
use crate::config::Rules;

/// A file with a zero byte this early is binary, and is not checked.
const BINARY_PREFIX: u64 = 8192;

pub struct FileReport {
    /// Relative to the directory the command ran in.
    pub path: PathBuf,
    pub relative: PathBuf,
    pub findings: Vec<Finding>,
}

#[derive(Default)]
pub struct Report {
    pub files: Vec<FileReport>,
    pub checked: usize,
    /// A path named on the command line that made the run check every file, as it was typed.
    pub widened_by: Option<PathBuf>,
}

impl Report {
    pub fn total(&self) -> usize {
        self.files.iter().map(|file| file.findings.len()).sum()
    }

    pub fn count(&self, rule: check::Rule) -> usize {
        self.files
            .iter()
            .flat_map(|file| &file.findings)
            .filter(|finding| finding.rule == rule)
            .count()
    }
}

/// Checks the named paths, or everything under `directory` without any. A change to the
/// configuration or one of its word lists can turn any file's words unknown, so naming one of them,
/// as a hook that passes changed files does, checks everything. With a cache, files that have not
/// changed since it saw them are not checked again.
pub fn run(
    rules: &Rules,
    directory: &Path,
    paths: &[PathBuf],
    cache: Option<&Cache>,
) -> Result<Report> {
    let inputs: Vec<PathBuf> = rules.inputs.iter().map(|path| identity(path)).collect();
    let widened_by = paths
        .iter()
        .find(|path| inputs.contains(&identity(&directory.join(path))))
        .cloned();
    let paths = if widened_by.is_some() { &[][..] } else { paths };
    let targets: Vec<PathBuf> = if paths.is_empty() {
        vec![directory.to_path_buf()]
    } else {
        paths
            .iter()
            .map(|path| clean(&directory.join(path)))
            .collect()
    };
    for target in &targets {
        target
            .symlink_metadata()
            .with_context(|| format!("could not read {}", target.display()))?;
        if let Some(cache) = cache {
            if let Ok(walked) = target.strip_prefix(&rules.root) {
                cache.walk(walked);
            }
        }
    }
    // The cache may be kept among the files it describes, and holds the words it found.
    let cache_file = cache.map(|cache| clean(cache.path()));

    let mut builder = WalkBuilder::new(&targets[0]);
    for target in &targets[1..] {
        builder.add(target);
    }
    // `Rules::excludes` handles hidden files for walked and named paths alike.
    builder.hidden(false).require_git(false);

    let checked = AtomicUsize::new(0);
    let files = Mutex::new(Vec::new());
    // Overlapping targets reach the same file more than once.
    let seen = Mutex::new(HashSet::new());
    let failure = Mutex::new(None);
    builder.build_parallel().run(|| {
        Box::new(|entry| {
            let result = entry.map_err(anyhow::Error::from).and_then(|entry| {
                let path = entry.path();
                let relative = relative(path, &rules.root);
                let kind = entry.file_type();
                let is_directory = kind.is_some_and(|kind| kind.is_dir());
                if !relative.as_os_str().is_empty() && rules.excludes(relative, is_directory) {
                    return Ok(WalkState::Skip);
                }
                if !kind.is_some_and(|kind| kind.is_file()) {
                    return Ok(WalkState::Continue);
                }
                if cache_file.as_deref() == Some(path)
                    || !seen
                        .lock()
                        .expect("no thread panicked")
                        .insert(path.to_path_buf())
                {
                    return Ok(WalkState::Continue);
                }
                // Only files under the root have a path that says what applies to them.
                let cached = cache.zip(path.strip_prefix(&rules.root).ok().and_then(Path::to_str));
                let Some(findings) = examine(path, relative, rules, cached)? else {
                    return Ok(WalkState::Continue);
                };
                checked.fetch_add(1, Ordering::Relaxed);
                if !findings.is_empty() {
                    let report = FileReport {
                        path: path.strip_prefix(directory).unwrap_or(path).to_path_buf(),
                        relative: relative.to_path_buf(),
                        findings,
                    };
                    files.lock().expect("no thread panicked").push(report);
                }
                Ok(WalkState::Continue)
            });
            result.unwrap_or_else(|error| {
                failure
                    .lock()
                    .expect("no thread panicked")
                    .get_or_insert(error);
                WalkState::Quit
            })
        })
    });
    if let Some(error) = failure.into_inner().expect("no thread panicked") {
        return Err(error);
    }
    let mut files = files.into_inner().expect("no thread panicked");
    files.sort_by(|left: &FileReport, right| left.path.cmp(&right.path));
    Ok(Report {
        files,
        checked: checked.into_inner(),
        widened_by,
    })
}

/// The findings of one file, or nothing for a binary file. With a cache, a file whose stamp has not
/// changed is not read, and one whose text has not changed is not checked.
fn examine(
    path: &Path,
    relative: &Path,
    rules: &Rules,
    cached: Option<(&Cache, &str)>,
) -> Result<Option<Vec<Finding>>> {
    let check = |bytes: &[u8]| {
        check::check(
            &String::from_utf8_lossy(bytes),
            rules,
            &rules.scope(relative),
        )
    };
    let Some((cache, key)) = cached else {
        return Ok(read(path)?.map(|bytes| check(&bytes)));
    };
    let metadata =
        std::fs::metadata(path).with_context(|| format!("could not read {}", path.display()))?;
    let stamp = cache.stamp(&metadata);
    if let Some(known) = cache.unchanged(key, stamp.as_deref()) {
        return Ok(known);
    }
    let Some(bytes) = read(path)? else {
        cache.store(key, Entry::binary(stamp));
        return Ok(None);
    };
    let hash = cache::hash(&bytes);
    let findings = cache.findings(key, &hash).unwrap_or_else(|| check(&bytes));
    cache.store(key, Entry::text(stamp, hash, &findings));
    Ok(Some(findings))
}

/// The bytes of a text file, or nothing for a binary file, which is read no further than it takes
/// to tell.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    let read = || -> std::io::Result<Option<Vec<u8>>> {
        let mut file = File::open(path)?;
        let mut bytes = Vec::new();
        file.by_ref().take(BINARY_PREFIX).read_to_end(&mut bytes)?;
        if bytes.contains(&0) {
            return Ok(None);
        }
        file.read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    };
    read().with_context(|| format!("could not read {}", path.display()))
}

/// A path as the file system resolves it, so `../x`, links, and `./x` compare equal.
fn identity(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| clean(path))
}

/// The path that patterns apply to. A file outside the root goes by its name alone.
fn relative<'a>(path: &'a Path, root: &Path) -> &'a Path {
    path.strip_prefix(root)
        .unwrap_or_else(|_| path.file_name().map_or(path, Path::new))
}

/// Drops `.` components so paths compare equal however they were typed.
fn clean(path: &Path) -> PathBuf {
    path.components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect()
}
