//! Translates a cspell configuration into `tilde.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;

use crate::config::{Accents, Config, CustomDictionary, Files, Override};
use crate::dictionary;
use crate::language::{self, Known};
use crate::script::{self, Scripts};

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn as_slice(&self) -> &[String] {
        match self {
            Self::One(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }

    fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(value) => vec![value],
            Self::Many(values) => values,
        }
    }
}

/// Settings this importer does not read, kept so that it can report them.
type Unread = BTreeMap<String, yaml_serde::Value>;

/// Unread settings that do not change which words are accepted.
const HARMLESS: &[&str] = &["$schema", "cache", "description", "id", "name", "version"];

/// Whether leaving a setting out can change which words are reported.
fn matters(key: &str, value: &yaml_serde::Value) -> bool {
    // tilde always skips the files that Git ignores.
    let already_true = key == "useGitignore" && value.as_bool() == Some(true);
    !already_true && !HARMLESS.contains(&key)
}

/// Patterns that cspell defines by name. Any other entry is a regular expression.
const PATTERN_NAMES: &[&str] = &[
    "Base64",
    "Base64MultiLine",
    "Base64SingleLine",
    "CommitHash",
    "CommitHashLink",
    "CSSHexValue",
    "CStyleComment",
    "CStyleHexValue",
    "Email",
    "EscapeCharacters",
    "Everything",
    "HashStrings",
    "HexValues",
    "href",
    "PhpHereDoc",
    "PublicKey",
    "RsaCert",
    "SHA",
    "SshRsa",
    "string",
    "UnicodeRef",
    "Urls",
    "UUID",
];

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Cspell {
    language: String,
    words: Vec<String>,
    ignore_words: Vec<String>,
    flag_words: Vec<String>,
    ignore_paths: Vec<String>,
    ignore_reg_exp_list: Vec<String>,
    dictionaries: Vec<String>,
    dictionary_definitions: Vec<Definition>,
    import: Option<OneOrMany>,
    case_sensitive: Option<bool>,
    language_settings: Vec<LanguageSetting>,
    overrides: Vec<CspellOverride>,
    files: Vec<String>,
    enable_glob_dot: bool,
    min_word_length: Option<usize>,
    #[serde(flatten)]
    unread: Unread,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LanguageSetting {
    #[serde(default)]
    language_id: Option<OneOrMany>,
    #[serde(default)]
    case_sensitive: Option<bool>,
    #[serde(default)]
    locale: Option<OneOrMany>,
    #[serde(flatten)]
    unread: Unread,
}

impl LanguageSetting {
    /// Whether the setting is for every file of a project in these languages.
    fn applies(&self, languages: &str) -> bool {
        let every_file = match &self.language_id {
            None => true,
            Some(ids) => ids.as_slice().iter().any(|id| id == "*"),
        };
        let in_use =
            |locale: &str| locale == "*" || locales(languages).any(|language| language == locale);
        every_file
            && self.locale.as_ref().is_none_or(|names| {
                names
                    .as_slice()
                    .iter()
                    .flat_map(|names| locales(names))
                    .any(|locale| in_use(&locale))
            })
    }

    /// Names the files or locales the setting is for.
    fn describe(&self) -> String {
        let names: Vec<_> = [&self.language_id, &self.locale]
            .into_iter()
            .flatten()
            .flat_map(OneOrMany::as_slice)
            .map(|name| format!("`{name}`"))
            .collect();
        if names.is_empty() {
            "every file".to_owned()
        } else {
            names.join(", ")
        }
    }
}

#[derive(Deserialize)]
struct Definition {
    name: String,
    path: PathBuf,
    #[serde(flatten)]
    unread: Unread,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CspellOverride {
    filename: OneOrMany,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    ignore_words: Vec<String>,
    #[serde(default)]
    flag_words: Vec<String>,
    #[serde(default)]
    ignore_reg_exp_list: Vec<String>,
    #[serde(default)]
    dictionaries: Vec<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(flatten)]
    unread: Unread,
}

/// Returns the configuration and notes about what did not carry over.
pub fn import(path: &Path) -> Result<(Config, Vec<String>)> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("could not read {}", path.display()))?;
    // JSON is also YAML.
    let source: Cspell = yaml_serde::from_str(&text)
        .with_context(|| format!("could not parse {}", path.display()))?;
    let mut notes = Vec::new();

    let mut languages = Vec::new();
    for name in locales(&source.language) {
        match language::find(&name) {
            Some(known) => add_language(&mut languages, known.id()),
            None => notes.push(format!("tilde does not have the language `{name}`")),
        }
    }

    // cspell's `caseSensitive` covers accents too. These packages turn it on where a
    // configuration names their language, and only for that language's words there.
    let strict_in = |names: &str| -> Vec<&'static str> {
        locales(names)
            .filter_map(|name| language::find(&name))
            .map(Known::id)
            .filter(|id| needs_accents(id))
            .collect()
    };
    let strict_on_top = strict_in(&source.language);
    let strict_in_overrides: Vec<(&'static str, String)> = source
        .overrides
        .iter()
        .filter_map(|entry| {
            let files = entry.filename.as_slice().join("`, `");
            Some((entry.language.as_deref()?, files))
        })
        .flat_map(|(names, files)| {
            strict_in(names)
                .into_iter()
                .map(move |id| (id, files.clone()))
        })
        .collect();
    let case_settings: Vec<bool> = source
        .language_settings
        .iter()
        .filter(|setting| setting.applies(&source.language))
        .filter_map(|setting| setting.case_sensitive)
        .collect();
    if case_settings.last().copied().or(source.case_sensitive) == Some(true) {
        notes.push(
            "tilde accepts words in any case, so `caseSensitive` carries over only as whether installed languages need their accents"
                .to_owned(),
        );
    }
    if languages.is_empty() {
        languages.push("en".to_owned());
    }

    for definition in &source.dictionary_definitions {
        for (key, value) in &definition.unread {
            // `addWords` only tells an editor where to save words.
            if key != "addWords" && matters(key, value) {
                notes.push(format!(
                    "`{key}` in the dictionary `{}` was not carried over",
                    definition.name
                ));
            }
        }
    }
    let dictionaries: Vec<_> = source
        .dictionary_definitions
        .into_iter()
        .map(|definition| CustomDictionary {
            enabled: source.dictionaries.contains(&definition.name),
            name: definition.name,
            path: definition.path,
            require_accents: true,
        })
        .collect();
    for import in source.import.map(OneOrMany::into_vec).unwrap_or_default() {
        let language = import
            .split(['/', '\\'])
            .find_map(|part| part.strip_prefix("dict-"))
            .and_then(installable);
        let Some(id) = language else {
            notes.push(format!("import `{import}` was not followed"));
            continue;
        };
        // An imported language may be meant only for the files of an override.
        let is_for_some_files = source.overrides.iter().any(|entry| {
            let locales = entry.language.iter().flat_map(|names| names.split(','));
            locales
                .chain(entry.dictionaries.iter().map(String::as_str))
                .any(|name| installable(name) == Some(id))
        });
        if !is_for_some_files {
            add_language(&mut languages, id);
        }
    }

    let is_custom = |name: &String| dictionaries.iter().any(|custom| custom.name == *name);
    // A cspell dictionary becomes the built-in one that has its words. Those that tilde uses in
    // every file need no mention.
    let known = |names: Vec<String>, skip_custom: bool, notes: &mut Vec<String>| -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for name in names {
            let translated = if is_custom(&name) {
                if skip_custom {
                    continue;
                }
                name
            } else if let Some(built_in) = dictionary::from_cspell(&name) {
                if dictionary::ALWAYS.contains(&built_in) {
                    continue;
                }
                built_in.to_owned()
            } else {
                notes.push(format!("dictionary `{name}` has no equivalent"));
                continue;
            };
            if !found.contains(&translated) {
                found.push(translated);
            }
        }
        found
    };
    let (named, others) = split_languages(source.dictionaries, &is_custom);
    for id in named {
        add_language(&mut languages, id);
    }
    let use_dictionaries = known(others, true, &mut notes);

    for (key, value) in &source.unread {
        if matters(key, value) {
            notes.push(format!("setting `{key}` was not carried over"));
        }
    }
    for setting in &source.language_settings {
        let ignores_case_setting =
            setting.case_sensitive.is_some() && !setting.applies(&source.language);
        let keys = setting
            .unread
            .keys()
            .map(String::as_str)
            .chain(ignores_case_setting.then_some("caseSensitive"));
        for key in keys {
            notes.push(format!(
                "`{key}` in the language settings for {} was not carried over",
                setting.describe()
            ));
        }
    }

    let mut overrides = Vec::new();
    for entry in source.overrides {
        let files = entry.filename.into_vec();
        let place = format!("the override for `{}`", files.join("`, `"));
        for (key, value) in &entry.unread {
            if matters(key, value) {
                notes.push(format!("`{key}` in {place} was not carried over"));
            }
        }
        let mut replacement = None;
        if let Some(language) = &entry.language {
            let mut found = Vec::new();
            for name in locales(language) {
                match language::find(&name) {
                    Some(known) => add_language(&mut found, known.id()),
                    None => notes.push(format!(
                        "tilde does not have the language `{name}` in {place}"
                    )),
                }
            }
            if !found.is_empty() {
                replacement = Some(found);
            }
        }
        let (named, others) = split_languages(entry.dictionaries, &is_custom);
        for id in named {
            add_language(replacement.get_or_insert_with(|| languages.clone()), id);
        }
        let use_dictionaries = known(others, false, &mut notes);
        overrides.push(Override {
            files: globs(&files, &mut notes),
            // An override that names the main languages may undo one before it.
            languages: replacement,
            words: entry.words.into_iter().chain(entry.ignore_words).collect(),
            flag_words: entry.flag_words,
            ignore_patterns: translate_patterns(entry.ignore_reg_exp_list, &mut notes),
            use_dictionaries,
        });
    }

    let ignore_patterns = translate_patterns(source.ignore_reg_exp_list, &mut notes);
    let (include, left_out) = select(&source.files, source.enable_glob_dot, "`files`", &mut notes);
    let mut files = Files {
        include,
        exclude: globs(&source.ignore_paths, &mut notes),
        hidden: source.enable_glob_dot,
    };
    files.exclude.extend(left_out);
    if source.files.is_empty() {
        match script::read(path) {
            Scripts::Found(name, selection) => {
                files.hidden |= selection.hidden;
                notes.push(format!(
                    "the files to check come from the `{name}` script in package.json"
                ));
                let place = format!("the `{name}` script");
                let (include, left_out) =
                    select(&selection.include, files.hidden, &place, &mut notes);
                files.include = include;
                files
                    .exclude
                    .extend(globs(&selection.exclude, &mut notes));
                files.exclude.extend(left_out);
            }
            Scripts::Conflict(names) => notes.push(format!(
                "tilde checks every file, because the scripts `{}` pass different files to cspell; set `include` under `[files]`",
                names.join("`, `")
            )),
            Scripts::Unreadable(names) => notes.push(format!(
                "tilde checks every file, because the files that the scripts `{}` pass to cspell could not be read; set `include` under `[files]`",
                names.join("`, `")
            )),
            Scripts::Missing => notes.push(
                "tilde checks every file; if you pass file patterns to cspell on its command line, add them to `include` under `[files]`"
                    .to_owned(),
            ),
        }
    }

    let config = Config {
        languages,
        require_accents: Accents::default(),
        min_word_length: source
            .min_word_length
            .unwrap_or(Config::default().min_word_length),
        use_dictionaries,
        ignore_patterns,
        words: source
            .words
            .into_iter()
            .chain(source.ignore_words)
            .collect(),
        flag_words: source.flag_words,
        files,
        dictionaries,
        overrides,
    };
    let installable = config.installable_languages()?;
    if !installable.is_empty() {
        let names: Vec<_> = installable.iter().map(|language| language.name).collect();
        notes.push(format!(
            "run `tilde install` to download {}",
            names.join(", ")
        ));
    }
    // Without installed languages, cspell's own setting decides, which is off by default.
    let require_accents = match case_settings.last() {
        Some(required) => Accents::All(*required),
        None => {
            // A language that every file uses keeps cspell's policy for every file. Where an
            // override also names it, cspell needs its accents there alone, which tilde cannot
            // say, so they stay optional and the note tells where.
            let everywhere: Vec<&str> = config
                .languages
                .iter()
                .filter_map(|name| language::find(name))
                .map(Known::id)
                .collect();
            for (id, files) in &strict_in_overrides {
                if everywhere.contains(id) && !strict_on_top.contains(id) {
                    let name = language::find(id).map_or(*id, |known| match known {
                        Known::Installable(language) => language.name,
                        Known::BuiltIn(id) => id,
                    });
                    notes.push(format!(
                        "{name} needs its accents in `{files}` in cspell; tilde accepts {name} without them in every file"
                    ));
                }
            }
            let is_strict = |id: &&str| {
                strict_on_top.contains(id)
                    || strict_in_overrides
                        .iter()
                        .any(|(strict, _)| strict == id && !everywhere.contains(id))
            };
            let strict: Vec<String> = installable
                .iter()
                .map(|language| language.id)
                .filter(is_strict)
                .map(str::to_owned)
                .collect();
            if source.case_sensitive == Some(true)
                || (!strict.is_empty() && strict.len() == installable.len())
            {
                Accents::All(true)
            } else if strict.is_empty() {
                Accents::All(false)
            } else {
                Accents::Only(strict)
            }
        }
    };
    let everywhere = require_accents.everywhere();
    let dictionaries = config
        .dictionaries
        .into_iter()
        .map(|dictionary| CustomDictionary {
            require_accents: everywhere,
            ..dictionary
        })
        .collect();
    Ok((
        Config {
            require_accents,
            dictionaries,
            ..config
        },
        notes,
    ))
}

/// Translates the patterns that select files into what to include and what to leave out.
fn select(
    patterns: &[String],
    hidden: bool,
    place: &str,
    notes: &mut Vec<String>,
) -> (Vec<String>, Vec<String>) {
    // Here `!` leaves files out, wherever they are.
    let (left_out, selected): (Vec<_>, Vec<_>) = globs(patterns, notes)
        .into_iter()
        .partition(|glob| glob.starts_with('!'));
    let mut include: Vec<_> = selected.into_iter().map(rooted).collect();
    if !hidden {
        for glob in include.iter().filter(|glob| names_hidden_path(glob)) {
            notes.push(format!(
                "`{glob}` selects hidden files, which tilde checks only with `hidden = true` under `[files]`"
            ));
        }
    }
    let untranslated = |glob: &String| !glob.starts_with('!') && is_unsupported(glob);
    if patterns.iter().any(untranslated) {
        // The rest of the list alone would leave files unchecked.
        include.clear();
        notes.push(format!(
            "tilde checks every file, because part of {place} is not supported; set `include` under `[files]`"
        ));
    }
    let left_out = left_out.iter().map(|glob| glob[1..].to_owned()).collect();
    (include, left_out)
}

/// Whether cspell's package for a language requires accents where a configuration names it.
/// Whether the cspell package of a language turns on `caseSensitive`, which covers accents too.
fn needs_accents(id: &str) -> bool {
    language::find(id).is_some_and(|known| match known {
        Known::Installable(language) => language.requires_accents_in_cspell,
        Known::BuiltIn(_) => false,
    })
}

fn add_language(languages: &mut Vec<String>, id: &str) {
    if !languages.iter().any(|known| known == id) {
        languages.push(id.to_owned());
    }
}

/// The language that a cspell dictionary like `es-es` covers, if `tilde install` has it.
fn installable(name: &str) -> Option<&'static str> {
    match language::find(name)? {
        Known::Installable(language) => Some(language.id),
        Known::BuiltIn(_) => None,
    }
}

/// Separates the dictionaries that are languages in tilde from the others.
fn split_languages(
    names: Vec<String>,
    is_custom: &impl Fn(&String) -> bool,
) -> (Vec<&'static str>, Vec<String>) {
    let mut languages = Vec::new();
    let mut others = Vec::new();
    for name in names {
        match installable(&name) {
            Some(id) if !is_custom(&name) => languages.push(id),
            _ => others.push(name),
        }
    }
    (languages, others)
}

fn translate_patterns(patterns: Vec<String>, notes: &mut Vec<String>) -> Vec<String> {
    let mut translated = Vec::new();
    for pattern in patterns {
        let regex = match pattern
            .strip_prefix('/')
            .and_then(|rest| rest.rsplit_once('/'))
        {
            Some((body, flags)) => {
                let flags: String = flags.chars().filter(|flag| "ims".contains(*flag)).collect();
                if flags.is_empty() {
                    body.to_owned()
                } else {
                    format!("(?{flags}){body}")
                }
            }
            None if PATTERN_NAMES
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&pattern)) =>
            {
                notes.push(format!("named pattern `{pattern}` was not carried over"));
                continue;
            }
            None => pattern.clone(),
        };
        if Regex::new(&regex).is_ok() {
            translated.push(regex);
        } else {
            notes.push(format!("pattern `{pattern}` is not supported"));
        }
    }
    translated
}

/// Splits cspell's comma-separated locales, like `en,es_ES`.
fn locales(list: &str) -> impl Iterator<Item = String> + '_ {
    list.split(',')
        .map(|locale| locale.trim().to_lowercase().replace('_', "-"))
        .filter(|locale| !locale.is_empty())
}

/// Translates cspell globs to `.gitignore` syntax, where a leading `/` means the root.
fn globs(globs: &[String], notes: &mut Vec<String>) -> Vec<String> {
    let mut translated = Vec::new();
    for glob in globs {
        if is_unsupported(glob) {
            notes.push(format!("file pattern `{glob}` is not supported"));
            continue;
        }
        translated.extend(braces(glob).into_iter().map(|glob| {
            let (negation, path) = match glob.strip_prefix('!') {
                Some(path) => ("!", path),
                None => ("", glob.as_str()),
            };
            match path.strip_prefix("./") {
                Some(rest) => format!("{negation}/{rest}"),
                None => glob,
            }
        }));
    }
    translated
}

/// cspell matches `files` from the root, where `.gitignore` syntax matches a name at any depth.
fn rooted(glob: String) -> String {
    if glob.starts_with('/') || glob.starts_with("**/") || glob == "**" {
        glob
    } else {
        format!("/{glob}")
    }
}

fn names_hidden_path(glob: &str) -> bool {
    glob.split('/')
        .any(|part| part.starts_with('.') && part != "." && part != "..")
}

/// `.gitignore` patterns have no `{a,b}`, so each choice becomes its own pattern. Braces without
/// choices, like `{draft}`, are part of the name.
fn braces(glob: &str) -> Vec<String> {
    for (open, _) in glob.match_indices('{') {
        if let Some((choices, close)) = choices(glob, open) {
            let (before, after) = (&glob[..open], &glob[close + 1..]);
            return choices
                .iter()
                .flat_map(|choice| braces(&format!("{before}{choice}{after}")))
                .collect();
        }
    }
    vec![glob.replace('{', "\\{").replace('}', "\\}")]
}

/// The choices of the group that opens at `open`, and where it closes.
fn choices(glob: &str, open: usize) -> Option<(Vec<&str>, usize)> {
    let mut depth = 0;
    let mut start = open + 1;
    let mut choices = Vec::new();
    for (index, character) in glob.char_indices().skip_while(|(index, _)| *index < open) {
        match character {
            '{' => depth += 1,
            ',' if depth == 1 => {
                choices.push(&glob[start..index]);
                start = index + 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if choices.is_empty() {
                        return None;
                    }
                    choices.push(&glob[start..index]);
                    return Some((choices, index));
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether a glob uses syntax that this does not translate: `!(*.test).ts`, `(a|b).ts`, `{1..3}`
/// or an escape.
fn is_unsupported(glob: &str) -> bool {
    let extended = ["!(", "@(", "+(", "*(", "?(", "|", "\\"];
    let range = glob.split('{').skip(1).any(|group| {
        group
            .split_once('}')
            .is_some_and(|(body, _)| body.split(',').any(|choice| choice.contains("..")))
    });
    range || extended.iter().any(|open| glob.contains(open))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Rules;

    #[test]
    fn translates_a_cspell_configuration() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.config.yaml");
        std::fs::write(
            &path,
            "language: en,en-GB\nfiles: ['**/*.{md,mdx}', ./README.txt]\nwords: [qwxzy]\nignorePaths: ['{a,b}.md']\nignoreRegExpList: ['/ab+/gi', '/(?<=x)y/']\ndictionaries: [python, unknown]\noverrides:\n  - filename: docs/**\n    words: [zzqx]\n",
        )
        .unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.languages, ["en", "en-gb"]);
        assert_eq!(config.words, ["qwxzy"]);
        assert_eq!(config.files.include, ["**/*.md", "**/*.mdx", "/README.txt"]);
        assert_eq!(config.files.exclude, ["a.md", "b.md"]);
        assert_eq!(config.ignore_patterns, ["(?i)ab+"]);
        assert_eq!(config.use_dictionaries, ["python"]);
        assert_eq!(config.overrides[0].files, ["docs/**"]);
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn cspell_dictionaries_become_built_in_ones() {
        let (config, notes) = import_text(
            "files: ['**']\ndictionaries: [golang, typescript, node, softwareTerms, companies, csharp, en-common-misspellings]\noverrides: [{filename: 'db/**', dictionaries: [sql]}]\n",
        );
        // `softwareTerms` and `companies` apply to every file in tilde already.
        assert_eq!(config.use_dictionaries, ["go", "web", "dotnet"]);
        assert_eq!(config.overrides[0].use_dictionaries, ["sql"]);
        assert_eq!(
            notes,
            ["dictionary `en-common-misspellings` has no equivalent"]
        );
    }

    #[test]
    fn carries_over_or_reports_every_setting() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.json");
        std::fs::write(
            &path,
            r#"{
                "version": "0.2",
                "minWordLength": 5,
                "enableGlobDot": true,
                "flagWords": ["hte"],
                "ignoreRegExpList": ["urls", "c2patool"],
                "languageSettings": [{"languageId": "markdown", "dictionaries": ["x"]}],
                "overrides": [{
                    "filename": "es.json",
                    "language": "en-GB,es,fr,ru",
                    "ignoreRegExpList": ["/\"slug\": \"[a-z\\d-]+\"/g"],
                    "enabled": false
                }]
            }"#,
        )
        .unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.min_word_length, 5);
        assert_eq!(config.flag_words, ["hte"]);
        assert!(config.files.hidden);
        assert_eq!(config.ignore_patterns, ["c2patool"]);
        assert_eq!(
            config.overrides[0].ignore_patterns,
            [r#""slug": "[a-z\d-]+""#]
        );
        assert_eq!(config.languages, ["en"]);
        assert_eq!(
            config.overrides[0].languages.as_deref().unwrap(),
            ["en-gb", "es", "fr"]
        );
        let place = "the override for `es.json`";
        assert_eq!(
            notes[..notes.len() - 2],
            [
                "`dictionaries` in the language settings for `markdown` was not carried over"
                    .to_owned(),
                format!("`enabled` in {place} was not carried over"),
                format!("tilde does not have the language `ru` in {place}"),
                "named pattern `urls` was not carried over".to_owned(),
            ]
        );
        assert!(notes[notes.len() - 2].contains("`include`"));
        assert_eq!(
            notes.last().unwrap(),
            "run `tilde install` to download Spanish, French"
        );
    }

    #[test]
    fn takes_file_patterns_from_the_cspell_script() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.json");
        std::fs::write(
            temp.path().join("package.json"),
            r#"{"scripts": {"spell": "cspell --dot \"**/*.{md,mdx}\" --exclude dist"}}"#,
        )
        .unwrap();
        std::fs::write(&path, r#"{"ignorePaths": ["old"]}"#).unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.files.include, ["**/*.md", "**/*.mdx"]);
        assert_eq!(config.files.exclude, ["old", "dist"]);
        assert!(config.files.hidden);
        assert_eq!(
            notes,
            ["the files to check come from the `spell` script in package.json"]
        );

        // Part of a selection would leave files unchecked.
        std::fs::write(
            temp.path().join("package.json"),
            r#"{"scripts": {"spell": "cspell '*.md' 'src/!(*.test).ts' '.github/*.yml' '!old'"}}"#,
        )
        .unwrap();
        std::fs::write(&path, "{}").unwrap();
        let (config, notes) = import(&path).unwrap();
        assert!(config.files.include.is_empty());
        assert_eq!(config.files.exclude, ["/old"]);
        assert_eq!(notes.len(), 4);
        assert!(notes[1].contains("is not supported"));
        assert!(notes[2].contains("`hidden = true`"));
        assert!(notes[3].contains("part of the `spell` script"));

        // `files` in the configuration wins.
        std::fs::write(&path, r#"{"files": ["docs/**"]}"#).unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.files.include, ["/docs/**"]);
        assert!(notes.is_empty());
    }

    fn import_text(text: &str) -> (Config, Vec<String>) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.config.yaml");
        std::fs::write(&path, text).unwrap();
        import(&path).unwrap()
    }

    #[test]
    fn translates_file_patterns() {
        let (config, notes) = import_text(
            "files: ['*.md', 'src/{a,{b,c}}.ts', '.github/**/*.yml']\nignorePaths: ['*.txt', '+(a|b)/**']\n",
        );
        assert_eq!(
            config.files.include,
            [
                "/*.md",
                "/src/a.ts",
                "/src/b.ts",
                "/src/c.ts",
                "/.github/**/*.yml"
            ]
        );
        assert_eq!(config.files.exclude, ["*.txt"]);
        assert_eq!(
            notes,
            [
                "`/.github/**/*.yml` selects hidden files, which tilde checks only with `hidden = true` under `[files]`",
                "file pattern `+(a|b)/**` is not supported",
            ]
        );
    }

    #[test]
    fn file_patterns_select_the_files_that_cspell_would() {
        let (config, notes) = import_text(
            "files: ['**/*.md', '**.txt', '!fixtures', '!./old', '!(a|b)', 'src/note{book}.ts', 'src/{x{1,2}}.ts']\n",
        );
        assert_eq!(config.files.exclude, ["fixtures", "/old"]);
        assert_eq!(notes, ["file pattern `!(a|b)` is not supported"]);
        let rules = Rules::compile(config, PathBuf::from("/project")).unwrap();
        for (path, checked) in [
            ("docs/a.md", true),
            ("fixtures/a.md", false),
            ("docs/fixtures/a.md", false),
            ("old/a.md", false),
            ("docs/old/a.md", true),
            ("a.txt", true),
            ("docs/a.txt", false),
            ("src/note{book}.ts", true),
            ("src/notebook.ts", false),
            ("src/{x1}.ts", true),
            ("src/{x2}.ts", true),
            ("src/x1.ts", false),
        ] {
            assert_eq!(rules.excludes(Path::new(path), false), !checked, "{path}");
        }
    }

    #[test]
    fn checks_every_file_when_part_of_the_selection_is_unsupported() {
        for glob in [
            "**/!(*.test).ts",
            "src/(a|b).ts",
            "src/file{1..3}.ts",
            r"src/{a\,b,c}.ts",
        ] {
            let (config, notes) = import_text(&format!("files: ['*.md', '{glob}', '!fixtures']\n"));
            assert!(config.files.include.is_empty(), "{glob}");
            assert_eq!(config.files.exclude, ["fixtures"]);
            assert_eq!(notes.len(), 2);
            assert_eq!(notes[0], format!("file pattern `{glob}` is not supported"));
            assert!(notes[1].starts_with("tilde checks every file"));
            let (_, notes) = import_text(&format!("files: ['{glob}']\n"));
            assert_eq!(notes.len(), 2);
        }
    }

    #[test]
    fn reports_hidden_files_even_when_it_checks_every_file() {
        let (config, notes) = import_text("files: ['.github/**/*.yml', 'src/@(a|b).ts']\n");
        assert!(config.files.include.is_empty());
        assert!(notes.iter().any(|note| note.contains("`hidden = true`")));
        assert!(
            notes
                .iter()
                .any(|note| note.starts_with("tilde checks every file"))
        );
    }

    #[test]
    fn reports_settings_that_tilde_cannot_follow() {
        let (_, notes) = import_text(
            "files: ['**']\nuseGitignore: false\ncaseSensitive: true\ndictionaryDefinitions: [{name: team, path: words.txt, noSuggest: true, addWords: true}]\n",
        );
        assert_eq!(notes.len(), 3);
        assert!(notes[0].contains("`caseSensitive`"));
        assert!(notes[1].contains("`noSuggest` in the dictionary `team`"));
        assert!(notes[2].contains("`useGitignore`"));
        let (_, notes) = import_text("files: ['**']\nuseGitignore: true\ncaseSensitive: false\n");
        assert!(notes.is_empty());
    }

    #[test]
    fn keeps_the_accent_policy_of_each_language_package() {
        let require_accents = |languages: &str| {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("cspell.config.yaml");
            std::fs::write(&path, format!("language: {languages}\n")).unwrap();
            import(&path).unwrap().0.require_accents
        };
        // German's package turns on `caseSensitive`, and Swedish's does not.
        assert_eq!(require_accents("en,de"), Accents::All(true));
        assert_eq!(require_accents("en,sv"), Accents::All(false));
        assert_eq!(
            require_accents("en,de,sv"),
            Accents::Only(vec!["de".to_owned()])
        );
    }

    #[test]
    fn carries_over_whether_spanish_needs_its_accents() {
        let accents = |settings: &str| {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("cspell.config.yaml");
            std::fs::write(
                &path,
                format!("import: '@cspell/dict-es-es/cspell-ext.json'\n{settings}\n"),
            )
            .unwrap();
            let config = import(&path).unwrap().0;
            assert_eq!(config.languages, ["en", "es"]);
            config.require_accents
        };
        let require_accents = |settings: &str| accents(settings).required("es");
        assert!(!require_accents("language: en"));
        assert!(require_accents("language: en,es"));
        assert!(require_accents("language: en\ncaseSensitive: true"));
        assert!(!require_accents(
            "language: en,es\nlanguageSettings: [{languageId: '*', caseSensitive: false}]"
        ));
        assert!(require_accents(
            "language: en,es\nlanguageSettings: [{languageId: markdown, caseSensitive: false}]"
        ));
        assert!(require_accents(
            "language: en,es\nlanguageSettings: [{languageId: '*', locale: fr, caseSensitive: false}]"
        ));
        assert!(!require_accents(
            "language: en,es\nlanguageSettings: [{languageId: '*', locale: 'es,fr', caseSensitive: false}]"
        ));
        // French named in an override needs its accents, and Spanish still does not.
        assert_eq!(
            accents("language: en\noverrides: [{filename: 'fr/**', language: fr}]"),
            Accents::Only(vec!["fr".to_owned()])
        );
    }

    #[test]
    fn requires_accents_only_in_the_languages_that_cspell_did() {
        let text = |language| {
            format!(
                "files: ['**']\nlanguage: {language}\noverrides: [{{filename: 'fr/**', language: fr}}]\n"
            )
        };
        let (config, notes) = import_text(&text("en,it"));
        assert_eq!(config.require_accents, Accents::Only(vec!["fr".to_owned()]));
        assert_eq!(notes, ["run `tilde install` to download Italian, French"]);
        let written = toml::to_string(&config).unwrap();
        assert!(written.contains("require-accents = [\"fr\"]"));
        let (config, _) = import_text(&text("en"));
        assert_eq!(config.require_accents, Accents::default());
        let (config, _) = import_text("files: ['**']\nlanguage: en,it\n");
        assert_eq!(config.require_accents, Accents::All(false));
    }

    #[test]
    fn a_language_of_every_file_keeps_its_policy_where_an_override_names_it() {
        // Spanish applies to every file without its accents, and cspell requires them only in
        // the override, which tilde cannot say.
        let (config, notes) = import_text(
            "files: ['**']\nlanguage: en\nimport: '@cspell/dict-es-es/cspell-ext.json'\ndictionaries: [es-es]\noverrides: [{filename: '**/i18n/es.json', language: 'es,en'}]\n",
        );
        assert_eq!(config.languages, ["en", "es"]);
        assert_eq!(config.require_accents, Accents::All(false));
        assert!(notes.iter().any(|note| note
            == "Spanish needs its accents in `**/i18n/es.json` in cspell; tilde accepts Spanish without them in every file"));
    }

    #[test]
    fn a_script_that_cannot_be_read_checks_every_file() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.json");
        std::fs::write(
            temp.path().join("package.json"),
            r#"{"scripts": {"spell": "cspell '**/*.md'", "spell:all": "cspell $FILES"}}"#,
        )
        .unwrap();
        std::fs::write(&path, "{}").unwrap();
        let (config, notes) = import(&path).unwrap();
        assert!(config.files.include.is_empty());
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("`spell:all`"));
    }

    #[test]
    fn an_imported_language_may_be_for_some_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.json");
        std::fs::write(
            &path,
            r#"{
                "import": ["@cspell/dict-fr-fr/cspell-ext.json", "@cspell/dict-ru_ru"],
                "overrides": [
                    {"filename": "fr/**", "dictionaries": ["fr-fr", "python"]},
                    {"filename": "b/**", "language": "en"}
                ]
            }"#,
        )
        .unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.languages, ["en"]);
        assert_eq!(
            config.overrides[0].languages.as_deref().unwrap(),
            ["en", "fr"]
        );
        assert_eq!(config.overrides[0].use_dictionaries, ["python"]);
        assert_eq!(config.overrides[1].languages.as_deref().unwrap(), ["en"]);
        assert_eq!(notes[0], "import `@cspell/dict-ru_ru` was not followed");
    }
}
