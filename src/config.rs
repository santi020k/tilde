//! `tilde.toml`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::dictionary::{self, Dictionary};

pub const FILE_NAMES: [&str; 2] = ["tilde.toml", ".tilde.toml"];

/// Files that hold no prose or names a person wrote.
const DEFAULT_EXCLUDES: &[&str] = &[
    "tilde.toml",
    "cspell.json",
    "cspell.config.*",
    "node_modules/",
    "*.lock",
    "*-lock.json",
    "*-lock.yaml",
    "bun.lockb",
    "go.sum",
    "*.map",
    "*.min.js",
    "*.min.css",
    "*.svg",
    "*.pbxproj",
];

#[derive(Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Config {
    /// Built-in languages: `en` and `en-gb`.
    pub languages: Vec<String>,
    /// Shortest word to check.
    pub min_word_length: usize,
    /// Built-in dictionaries to use in every file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub use_dictionaries: Vec<String>,
    /// Regular expressions whose matches are not checked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignore_patterns: Vec<String>,
    /// Extra accepted words, in any case.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    pub files: Files,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dictionaries: Vec<CustomDictionary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<Override>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            languages: vec!["en".to_owned()],
            min_word_length: 4,
            use_dictionaries: Vec::new(),
            ignore_patterns: Vec::new(),
            words: Vec::new(),
            files: Files::default(),
            dictionaries: Vec::new(),
            overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Files {
    /// The only paths to check, in `.gitignore` syntax. Empty means every file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    /// Paths to leave out, in `.gitignore` syntax.
    pub exclude: Vec<String>,
    /// Also check files and directories that start with a dot.
    pub hidden: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct CustomDictionary {
    pub name: String,
    /// A word list or a cspell trie, plain or gzipped, relative to `tilde.toml`.
    pub path: PathBuf,
    /// Set to false to use it only where an override names it.
    #[serde(default = "enabled", skip_serializing_if = "is_enabled")]
    pub enabled: bool,
    /// Set to false to accept words written without their accents, like `codigo`.
    #[serde(default = "enabled", skip_serializing_if = "is_enabled")]
    pub require_accents: bool,
}

const fn enabled() -> bool {
    true
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
const fn is_enabled(value: &bool) -> bool {
    *value
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Override {
    /// Files this applies to, in `.gitignore` syntax.
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Regular expressions whose matches are not checked in these files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore_patterns: Vec<String>,
    /// Names of built-in or custom dictionaries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub use_dictionaries: Vec<String>,
}

impl Config {
    /// Finds `tilde.toml` in this directory or the nearest one above it.
    pub fn find(start: &Path) -> Option<PathBuf> {
        start
            .ancestors()
            .flat_map(|directory| FILE_NAMES.iter().map(|name| directory.join(name)))
            .find(|path| path.is_file())
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        toml::from_str(&text)
            .with_context(|| format!("invalid configuration in {}", path.display()))
    }
}

/// Accepted words. Entries with digits or punctuation, like `c2patool`, match a whole token.
#[derive(Default)]
pub struct WordSet {
    words: HashSet<String>,
    tokens: Vec<String>,
}

impl WordSet {
    pub fn new<S: AsRef<str>>(entries: impl IntoIterator<Item = S>) -> Self {
        let mut set = Self::default();
        for entry in entries {
            set.insert(entry.as_ref());
        }
        set
    }

    pub fn insert(&mut self, entry: &str) {
        let entry = dictionary::normalize(entry.trim());
        if entry.is_empty() {
            return;
        }
        if entry
            .chars()
            .all(|character| character.is_alphabetic() || character == '\'')
        {
            self.words.insert(entry);
        } else {
            self.tokens.push(entry);
        }
    }

    pub fn contains(&self, lower: &str) -> bool {
        self.words.contains(lower)
    }

    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }
}

struct CompiledOverride {
    files: Gitignore,
    words: WordSet,
    ignore_patterns: Vec<Regex>,
    dictionaries: Vec<usize>,
}

/// A configuration ready for checking, shared by every thread.
pub struct Rules {
    pub root: PathBuf,
    pub hidden: bool,
    pub min_word_length: usize,
    ignore_patterns: Vec<Regex>,
    words: WordSet,
    include: Option<Gitignore>,
    exclude: Gitignore,
    dictionaries: Vec<Dictionary>,
    always: Vec<usize>,
    by_name: HashMap<String, usize>,
    overrides: Vec<CompiledOverride>,
}

/// What applies to one file.
pub struct Scope<'a> {
    pub dictionaries: Vec<&'a Dictionary>,
    pub words: Vec<&'a WordSet>,
    pub ignore_patterns: Vec<&'a Regex>,
}

impl Rules {
    pub fn compile(config: Config, root: PathBuf) -> Result<Self> {
        let mut dictionaries = Vec::new();
        let mut by_name = HashMap::new();
        for name in dictionary::BUILT_IN {
            by_name.insert((*name).to_owned(), dictionaries.len());
            dictionaries.push(dictionary::built_in(name)?);
        }

        let mut always = vec![by_name["software"]];
        for language in &config.languages {
            match language.to_lowercase().as_str() {
                name @ ("en" | "en-gb") => always.push(by_name[name]),
                _ => bail!(
                    "unknown language `{language}`; `en` and `en-gb` are built in. Add other languages under [[dictionaries]]"
                ),
            }
        }
        for custom in &config.dictionaries {
            let dictionary = Dictionary::load(&root.join(&custom.path), custom.require_accents)
                .with_context(|| format!("dictionary `{}`", custom.name))?;
            if by_name
                .insert(custom.name.clone(), dictionaries.len())
                .is_some()
            {
                bail!("two dictionaries are named `{}`", custom.name);
            }
            if custom.enabled {
                always.push(dictionaries.len());
            }
            dictionaries.push(dictionary);
        }

        let resolve = |names: &[String]| -> Result<Vec<usize>> {
            names
                .iter()
                .map(|name| {
                    by_name.get(name).copied().with_context(|| {
                        let mut known: Vec<_> = by_name.keys().map(String::as_str).collect();
                        known.sort_unstable();
                        format!("unknown dictionary `{name}`; known: {}", known.join(", "))
                    })
                })
                .collect()
        };
        always.extend(resolve(&config.use_dictionaries)?);

        let overrides = config
            .overrides
            .iter()
            .map(|entry| {
                Ok(CompiledOverride {
                    files: patterns(&root, entry.files.iter().map(String::as_str))?,
                    words: WordSet::new(&entry.words),
                    ignore_patterns: regexes(&entry.ignore_patterns)?,
                    dictionaries: resolve(&entry.use_dictionaries)?,
                })
            })
            .collect::<Result<_>>()?;
        let include = (!config.files.include.is_empty())
            .then(|| patterns(&root, config.files.include.iter().map(String::as_str)))
            .transpose()?;
        let exclude = patterns(
            &root,
            DEFAULT_EXCLUDES
                .iter()
                .copied()
                .chain(config.files.exclude.iter().map(String::as_str)),
        )?;
        let ignore_patterns = regexes(&config.ignore_patterns)?;

        Ok(Self {
            hidden: config.files.hidden,
            min_word_length: config.min_word_length,
            ignore_patterns,
            words: WordSet::new(&config.words),
            include,
            exclude,
            dictionaries,
            always,
            by_name,
            overrides,
            root,
        })
    }

    /// Whether a path, relative to the root, is left out. The same answer applies to a full run
    /// and to a path named on the command line, so checking changed files finds nothing extra.
    pub fn excludes(&self, relative: &Path, is_directory: bool) -> bool {
        let is_hidden = || {
            relative.components().any(|component| {
                component
                    .as_os_str()
                    .to_str()
                    .is_some_and(|name| name.starts_with('.') && name != "." && name != "..")
            })
        };
        (!self.hidden && is_hidden())
            || relative.starts_with(".git")
            || self
                .exclude
                .matched_path_or_any_parents(relative, is_directory)
                .is_ignore()
            // A directory that does not match may still hold files that do.
            || (!is_directory
                && self.include.as_ref().is_some_and(|include| {
                    !include
                        .matched_path_or_any_parents(relative, false)
                        .is_ignore()
                }))
    }

    pub fn scope(&self, relative: &Path) -> Scope<'_> {
        let mut indexes = self.always.clone();
        let mut words = vec![&self.words];
        let mut ignore_patterns: Vec<_> = self.ignore_patterns.iter().collect();
        let extension = relative
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        indexes.extend(
            dictionary::for_extension(extension)
                .iter()
                .map(|name| self.by_name[*name]),
        );
        for entry in &self.overrides {
            if entry
                .files
                .matched_path_or_any_parents(relative, false)
                .is_ignore()
            {
                words.push(&entry.words);
                ignore_patterns.extend(&entry.ignore_patterns);
                indexes.extend(&entry.dictionaries);
            }
        }
        let mut seen = HashSet::new();
        indexes.retain(|index| seen.insert(*index));
        Scope {
            dictionaries: indexes
                .into_iter()
                .map(|index| &self.dictionaries[index])
                .collect(),
            words,
            ignore_patterns,
        }
    }
}

fn regexes(patterns: &[String]) -> Result<Vec<Regex>> {
    patterns
        .iter()
        .map(|pattern| {
            Regex::new(pattern).with_context(|| format!("invalid ignore pattern `{pattern}`"))
        })
        .collect()
}

fn patterns<'a>(root: &Path, globs: impl Iterator<Item = &'a str>) -> Result<Gitignore> {
    let mut builder = GitignoreBuilder::new(root);
    for glob in globs {
        builder
            .add_line(None, glob)
            .with_context(|| format!("invalid file pattern `{glob}`"))?;
    }
    Ok(builder.build()?)
}
