//! `tilde.toml`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

use aho_corasick::AhoCorasick;
use anyhow::{Context, Result, bail};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::dictionary::{self, Dictionary};
use crate::language::{self, Known, Language, Store};
use crate::tokenize::Scripts;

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
    /// `en` and `en-gb`, which are built in, or languages that `tilde install` downloads.
    pub languages: Vec<String>,
    /// Set to false to accept words without their accents, like `codigo` for `código` and
    /// `Pérez` for `Perez`, in every dictionary and in `words`. A list, like `["fr"]`, requires
    /// them only in those installed languages.
    #[serde(skip_serializing_if = "Accents::is_default")]
    pub require_accents: Accents,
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
    /// Words to report even where a dictionary has them, like `hte` or `whitelist->allowlist`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flag_words: Vec<String>,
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
            require_accents: Accents::default(),
            min_word_length: 4,
            use_dictionaries: Vec::new(),
            ignore_patterns: Vec::new(),
            words: Vec::new(),
            flag_words: Vec::new(),
            files: Files::default(),
            dictionaries: Vec::new(),
            overrides: Vec::new(),
        }
    }
}

/// `true`, `false`, or the languages that need their accents, like `["fr"]`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Accents {
    All(bool),
    Only(Vec<String>),
}

impl Default for Accents {
    fn default() -> Self {
        Self::All(true)
    }
}

impl Accents {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether every word needs its accents, also in `words`, word lists, and the built-in
    /// dictionaries. A list of languages leaves the rest optional, as cspell does.
    pub fn everywhere(&self) -> bool {
        *self == Self::All(true)
    }

    /// Whether words of a language need their accents.
    pub fn required(&self, id: &str) -> bool {
        match self {
            Self::All(required) => *required,
            Self::Only(names) => names
                .iter()
                .any(|name| language::find(name).is_some_and(|known| known.id() == id)),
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
    /// Replaces the languages of the whole configuration in these files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub languages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flag_words: Vec<String>,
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

    /// The languages to install, each once, from the whole configuration and its overrides.
    pub fn installable_languages(&self) -> Result<Vec<&'static Language>> {
        let named = self.overrides.iter().flat_map(|entry| &entry.languages);
        let mut found: Vec<&'static Language> = Vec::new();
        for name in self.languages.iter().chain(named.flatten()) {
            if let Known::Installable(language) = language::require(name)? {
                if !found.iter().any(|known| known.id == language.id) {
                    found.push(language);
                }
            }
        }
        Ok(found)
    }
}

/// Replaces `tilde.toml` at once, so that an interruption leaves the old one whole.
pub fn write(path: &Path, text: &str) -> Result<()> {
    // Writes through a symbolic link instead of replacing it.
    let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target).map(|metadata| metadata.permissions());
    language::replace(&target, text.as_bytes())?;
    if let Ok(permissions) = permissions {
        std::fs::set_permissions(&target, permissions)
            .with_context(|| format!("could not set the permissions of {}", target.display()))?;
    }
    Ok(())
}

/// Adds languages to the text of a `tilde.toml`, keeping its comments and layout.
pub fn add_languages(text: &str, ids: &[&str]) -> Result<String> {
    let mut document: toml_edit::DocumentMut = text.parse()?;
    if !document.contains_key("languages") {
        let defaults: toml_edit::Array = Config::default().languages.into_iter().collect();
        document.insert("languages", toml_edit::value(defaults));
    }
    let languages = document["languages"]
        .as_array_mut()
        .context("`languages` is not a list")?;
    for id in ids {
        let listed = languages.iter().any(|entry| {
            entry
                .as_str()
                .and_then(language::find)
                .is_some_and(|known| known.id() == *id)
        });
        if !listed {
            languages.push(*id);
        }
    }
    Ok(document.to_string())
}

/// Adds words to `words` in the text of a `tilde.toml`, keeping its comments and layout. Returns
/// the new text and the words that were not there yet, in any case.
pub fn add_words(text: &str, words: &[String]) -> Result<(String, Vec<String>)> {
    let mut document: toml_edit::DocumentMut = text.parse()?;
    if !document.contains_key("words") {
        document.insert("words", toml_edit::value(toml_edit::Array::new()));
    }
    let list = document["words"]
        .as_array_mut()
        .context("`words` is not a list")?;
    let mut present: HashSet<String> = list
        .iter()
        .filter_map(toml_edit::Value::as_str)
        .map(dictionary::normalize)
        .collect();
    // A list written one word per line gets each new word on its own line too.
    let prefix = list
        .iter()
        .last()
        .and_then(|last| last.decor().prefix())
        .and_then(|prefix| prefix.as_str())
        .filter(|prefix| prefix.contains('\n'))
        .map(str::to_owned);
    // A comment after the last word stays with it.
    let trailing = list.trailing().as_str().unwrap_or_default().to_owned();
    let (comment, closing) = trailing.split_at(trailing.rfind('\n').unwrap_or(trailing.len()));
    let mut added = Vec::new();
    for word in words.iter().map(|word| word.trim()) {
        if word.is_empty() || !present.insert(dictionary::normalize(word)) {
            continue;
        }
        let mut value = toml_edit::Value::from(word);
        if let Some(prefix) = &prefix {
            let comment = if added.is_empty() { comment } else { "" };
            value.decor_mut().set_prefix(format!("{comment}{prefix}"));
        }
        list.push_formatted(value);
        added.push(word.to_owned());
    }
    if prefix.is_some() && !added.is_empty() {
        list.set_trailing(closing);
    }
    let text = document.to_string();
    toml::from_str::<Config>(&text).context("the result would not be a valid configuration")?;
    Ok((text, added))
}

/// Accepted words. Entries with digits or punctuation, like `c2patool`, match a whole token.
#[derive(Default)]
pub struct WordSet {
    words: HashSet<String>,
    tokens: Vec<String>,
    /// Finds every entry of `tokens` in a token at once. A `tilde:words` comment on a long
    /// generated line can bring in thousands of entries, too many to try one by one for each word.
    finder: OnceLock<Option<AhoCorasick>>,
    /// Whether `código` also accepts `codigo`, as cspell does unless it is case sensitive.
    without_accents: bool,
}

impl WordSet {
    pub fn new<S: AsRef<str>>(entries: impl IntoIterator<Item = S>, require_accents: bool) -> Self {
        let mut set = Self::empty(require_accents);
        for entry in entries {
            set.insert(entry.as_ref());
        }
        set
    }

    pub fn empty(require_accents: bool) -> Self {
        Self {
            without_accents: !require_accents,
            ..Self::default()
        }
    }

    pub fn insert(&mut self, entry: &str) {
        let entry = dictionary::normalize(entry.trim());
        if entry.is_empty() {
            return;
        }
        if self.without_accents && !entry.is_ascii() {
            let plain: String = entry.chars().map(dictionary::unaccented).collect();
            if plain != entry {
                self.insert_normalized(plain);
            }
        }
        self.insert_normalized(entry);
    }

    fn insert_normalized(&mut self, entry: String) {
        if entry.chars().all(dictionary::is_word_character) {
            self.words.insert(entry);
        } else {
            self.tokens.push(entry);
            self.finder = OnceLock::new();
        }
    }

    pub fn contains(&self, lower: &str) -> bool {
        self.words.contains(lower)
    }

    pub fn has_tokens(&self) -> bool {
        !self.tokens.is_empty()
    }

    /// Whether an entry with digits or punctuation that holds `lower` appears in `token`.
    pub fn token_holds(&self, token: &str, lower: &str) -> bool {
        if self.tokens.is_empty() {
            return false;
        }
        let finder = self
            .finder
            .get_or_init(|| AhoCorasick::new(&self.tokens).ok());
        match finder {
            Some(finder) => finder
                .find_overlapping_iter(token)
                .any(|found| self.tokens[found.pattern().as_usize()].contains(lower)),
            None => self
                .tokens
                .iter()
                .any(|entry| entry.contains(lower) && token.contains(entry.as_str())),
        }
    }
}

/// Words that are reported wherever they appear, each with the replacements to suggest:
/// `whitelist->allowlist` or `hte:the`.
#[derive(Default)]
pub struct FlagSet(HashMap<String, Vec<String>>);

impl FlagSet {
    pub fn new<S: AsRef<str>>(entries: impl IntoIterator<Item = S>) -> Self {
        let mut set = Self::default();
        for entry in entries {
            let entry = entry.as_ref();
            let (word, replacements) = entry
                .split_once("->")
                .or_else(|| entry.split_once(':'))
                .unwrap_or((entry, ""));
            let word = dictionary::normalize(word.trim());
            if word.is_empty() {
                continue;
            }
            let replacements = replacements
                .split(',')
                .map(str::trim)
                .filter(|replacement| !replacement.is_empty())
                .map(str::to_owned);
            set.0.entry(word).or_default().extend(replacements);
        }
        set
    }

    /// The replacements for a flagged word, given in lowercase.
    pub fn get(&self, lower: &str) -> Option<&[String]> {
        self.0.get(lower).map(Vec::as_slice)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// npm runs `prelint` before `lint`, so `package.json` names its hooks this way. cspell skips
/// them too.
static NPM_SCRIPT_HOOKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*"(?:pre|post)[^"]+":"#).expect("valid npm hook pattern")
});

/// The dictionaries of some languages, and the scripts that they write.
struct Languages {
    dictionaries: Vec<usize>,
    scripts: Scripts,
}

struct CompiledOverride {
    files: Gitignore,
    languages: Option<Languages>,
    words: WordSet,
    flagged: FlagSet,
    ignore_patterns: Vec<Regex>,
    dictionaries: Vec<usize>,
}

/// A configuration ready for checking, shared by every thread.
pub struct Rules {
    pub root: PathBuf,
    pub hidden: bool,
    pub min_word_length: usize,
    pub require_accents: bool,
    ignore_patterns: Vec<Regex>,
    words: WordSet,
    flagged: FlagSet,
    include: Option<Gitignore>,
    exclude: Gitignore,
    dictionaries: Vec<Dictionary>,
    always: Vec<usize>,
    languages: Languages,
    /// The built-in dictionaries, which files get by their kind.
    built_in: HashMap<&'static str, usize>,
    overrides: Vec<CompiledOverride>,
    /// The files that decide how every other file is read: the configuration and its word lists.
    pub inputs: Vec<PathBuf>,
}

/// What applies to one file.
pub struct Scope<'a> {
    pub dictionaries: Vec<&'a Dictionary>,
    pub words: Vec<&'a WordSet>,
    pub flagged: Vec<&'a FlagSet>,
    pub ignore_patterns: Vec<&'a Regex>,
    /// Latin, and the other scripts of the file's languages.
    pub scripts: Scripts,
}

impl Scope<'_> {
    /// The replacements for a flagged word, given in lowercase.
    pub fn flagged(&self, lower: &str) -> Option<&[String]> {
        self.flagged.iter().find_map(|flagged| flagged.get(lower))
    }
}

impl Rules {
    pub fn compile(config: Config, root: PathBuf) -> Result<Self> {
        let mut dictionaries = Vec::new();
        let mut built_in = HashMap::new();
        for name in dictionary::BUILT_IN {
            built_in.insert(*name, dictionaries.len());
            dictionaries.push(dictionary::built_in(name)?);
        }
        // The names that `use-dictionaries` may give. A project's own dictionary may take the name
        // of a built-in one, as in cspell, and then that name means the project's.
        let mut by_name: HashMap<String, usize> = built_in
            .iter()
            .map(|(name, index)| ((*name).to_owned(), *index))
            .collect();

        let mut always: Vec<usize> = dictionary::ALWAYS
            .iter()
            .map(|name| built_in[*name])
            .collect();
        // Kept apart from `by_name`, so that a custom dictionary may be named `es`.
        let mut by_language: HashMap<&str, usize> = language::BUILT_IN
            .iter()
            .map(|(id, _)| (*id, built_in[*id]))
            .collect();
        if let Accents::Only(names) = &config.require_accents {
            for name in names {
                language::require(name).context("in `require-accents`")?;
            }
        }
        let installable = config.installable_languages()?;
        if !installable.is_empty() {
            let store = Store::open()?;
            let missing: Vec<_> = installable
                .iter()
                .filter(|language| !store.has(language))
                .map(|language| language.name)
                .collect();
            if !missing.is_empty() {
                bail!("not installed: {}; run `tilde install`", missing.join(", "));
            }
            for language in installable {
                by_language.insert(language.id, dictionaries.len());
                dictionaries
                    .push(store.load(language, config.require_accents.required(language.id))?);
            }
        }
        let resolve_languages = |names: &[String]| -> Result<Languages> {
            let mut languages = Languages {
                dictionaries: Vec::new(),
                scripts: Scripts::LATIN,
            };
            for name in names {
                let known = language::require(name)?;
                languages.dictionaries.push(by_language[known.id()]);
                languages.scripts = languages.scripts.with(known.script());
            }
            Ok(languages)
        };
        let languages = resolve_languages(&config.languages)?;
        let mut inputs = Vec::new();
        let mut custom_names = HashSet::new();
        for custom in &config.dictionaries {
            let path = root.join(&custom.path);
            let dictionary = Dictionary::load(&path, custom.require_accents)
                .with_context(|| format!("dictionary `{}`", custom.name))?;
            inputs.push(path);
            if !custom_names.insert(custom.name.as_str()) {
                bail!("two dictionaries are named `{}`", custom.name);
            }
            by_name.insert(custom.name.clone(), dictionaries.len());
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
        let everywhere = config.require_accents.everywhere();

        let overrides = config
            .overrides
            .iter()
            .map(|entry| {
                Ok(CompiledOverride {
                    files: patterns(&root, entry.files.iter().map(String::as_str))?,
                    languages: entry
                        .languages
                        .as_deref()
                        .map(resolve_languages)
                        .transpose()?,
                    words: WordSet::new(&entry.words, everywhere),
                    flagged: FlagSet::new(&entry.flag_words),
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
            require_accents: everywhere,
            ignore_patterns,
            words: WordSet::new(&config.words, everywhere),
            flagged: FlagSet::new(&config.flag_words),
            include,
            exclude,
            dictionaries,
            always,
            languages,
            built_in,
            overrides,
            inputs,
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
        let mut languages = &self.languages;
        let mut words = vec![&self.words];
        let mut flagged = vec![&self.flagged];
        let mut ignore_patterns: Vec<_> = self.ignore_patterns.iter().collect();
        if relative
            .file_name()
            .is_some_and(|name| name == "package.json")
        {
            ignore_patterns.push(&NPM_SCRIPT_HOOKS);
        }
        let name = relative
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        indexes.extend(
            dictionary::for_file(name)
                .iter()
                .map(|name| self.built_in[*name]),
        );
        for entry in &self.overrides {
            if entry
                .files
                .matched_path_or_any_parents(relative, false)
                .is_ignore()
            {
                if let Some(replacement) = &entry.languages {
                    languages = replacement;
                }
                words.push(&entry.words);
                flagged.push(&entry.flagged);
                ignore_patterns.extend(&entry.ignore_patterns);
                indexes.extend(&entry.dictionaries);
            }
        }
        indexes.extend(&languages.dictionaries);
        let mut seen = HashSet::new();
        indexes.retain(|index| seen.insert(*index));
        Scope {
            dictionaries: indexes
                .into_iter()
                .map(|index| &self.dictionaries[index])
                .collect(),
            words,
            flagged,
            ignore_patterns,
            scripts: languages.scripts,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_words_once_in_the_layout_of_the_list() {
        let words = |list: &[&str]| {
            list.iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        let (text, added) = add_words("", &words(&["Qwxzy", "qwxzy", " "])).unwrap();
        assert_eq!(text, "words = [\"Qwxzy\"]\n");
        assert_eq!(added, ["Qwxzy"]);

        let listed =
            "# Ours\nwords = [\n  \"alpha\",\n  \"beta\", # second\n]\n\n[files]\nhidden = true\n";
        let (text, added) = add_words(listed, &words(&["BETA", "gamma"])).unwrap();
        assert_eq!(added, ["gamma"]);
        assert_eq!(
            text,
            "# Ours\nwords = [\n  \"alpha\",\n  \"beta\", # second\n  \"gamma\",\n]\n\n[files]\nhidden = true\n"
        );
        let config: Config = toml::from_str(&text).unwrap();
        assert_eq!(config.words, ["alpha", "beta", "gamma"]);
        assert!(add_words("words = 3\n", &words(&["a"])).is_err());
    }

    #[test]
    fn entries_with_punctuation_match_inside_a_token() {
        let mut set = WordSet::new(["zz2qxtool", "a.b-qwxzy"], true);
        assert!(set.has_tokens());
        assert!(set.token_holds("run-zz2qxtool-now", "qxtool"));
        assert!(set.token_holds("x.a.b-qwxzy", "qwxzy"));
        // The entry must be in the token, and hold the word.
        assert!(!set.token_holds("qxtool", "qxtool"));
        assert!(!set.token_holds("zz2qxtool", "zzqx"));
        // An entry added after a lookup is found too.
        set.insert("pre.zzqx");
        assert!(set.token_holds("pre.zzqx", "zzqx"));
        assert!(!WordSet::new(["qwxzy"], true).has_tokens());
    }

    #[test]
    fn words_accept_their_unaccented_form_when_accents_are_optional() {
        let strict = WordSet::new(["selección"], true);
        assert!(strict.contains("selección"));
        assert!(!strict.contains("seleccion"));
        let lenient = WordSet::new(["Selección"], false);
        assert!(lenient.contains("selección"));
        assert!(lenient.contains("seleccion"));
    }

    #[test]
    fn flagged_words_carry_their_replacements() {
        let flagged = FlagSet::new(["Whitelist->allowlist, safelist", "hte:the", "teh"]);
        assert_eq!(
            flagged.get("whitelist").unwrap(),
            ["allowlist".to_owned(), "safelist".to_owned()]
        );
        assert_eq!(flagged.get("hte").unwrap(), ["the".to_owned()]);
        assert!(flagged.get("teh").unwrap().is_empty());
        assert!(flagged.get("the").is_none());
    }

    #[test]
    fn accents_may_be_required_in_some_languages() {
        let read = |text: &str| toml::from_str::<Config>(text).unwrap().require_accents;
        assert!(read("").required("es"));
        assert!(!read("require-accents = false").required("es"));
        let some = read("require-accents = [\"fr_FR\"]");
        assert!(some.required("fr"));
        assert!(!some.required("it"));
        let config: Config = toml::from_str("require-accents = [\"tlh\"]").unwrap();
        let error = Rules::compile(config, PathBuf::from("/project"))
            .err()
            .unwrap();
        assert!(format!("{error:#}").contains("unknown language `tlh`"));
    }

    #[test]
    fn adds_languages_without_touching_the_rest() {
        assert_eq!(
            add_languages("", &["es"]).unwrap(),
            "languages = [\"en\", \"es\"]\n"
        );
        let text = "# Ours\nlanguages = [\"en-GB\", \"es_ES\"] # two\n\n[files]\nhidden = true\n";
        assert_eq!(add_languages(text, &["es", "en-gb"]).unwrap(), text);
        assert_eq!(
            add_languages(text, &["fr"]).unwrap(),
            text.replace("\"es_ES\"]", "\"es_ES\", \"fr\"]")
        );
        let added = add_languages("words = [\"a\"]\n\n[files]\nhidden = true\n", &["es"]).unwrap();
        let config: Config = toml::from_str(&added).unwrap();
        assert_eq!(config.languages, ["en", "es"]);
        assert!(config.files.hidden);
    }
}
