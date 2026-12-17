//! Walks a repository and checks its files in parallel.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};

use crate::check::{self, Finding};
use crate::config::Rules;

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
}

impl Report {
    pub fn total(&self) -> usize {
        self.files.iter().map(|file| file.findings.len()).sum()
    }
}

pub fn run(rules: &Rules, directory: &Path, paths: &[PathBuf]) -> Result<Report> {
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
    }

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
                if !seen
                    .lock()
                    .expect("no thread panicked")
                    .insert(path.to_path_buf())
                {
                    return Ok(WalkState::Continue);
                }
                let bytes = std::fs::read(path)
                    .with_context(|| format!("could not read {}", path.display()))?;
                if bytes[..bytes.len().min(8192)].contains(&0) {
                    return Ok(WalkState::Continue);
                }
                checked.fetch_add(1, Ordering::Relaxed);
                let text = String::from_utf8_lossy(&bytes);
                let findings = check::check(&text, rules, &rules.scope(relative));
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
    })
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
