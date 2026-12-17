//! Translates a cspell configuration into `tilde.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;

use crate::config::{Config, CustomDictionary, Files, Override};
use crate::dictionary;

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
    let root = path.parent().unwrap_or_else(|| Path::new("."));
    let mut notes = Vec::new();

    // cspell's `caseSensitive` covers accents too. Its Spanish package turns it on when the
    // configuration names Spanish as a language.
    let names_spanish =
        locales(&source.language).any(|language| matches!(language.as_str(), "es" | "es-es"));
    let case_settings: Vec<bool> = source
        .language_settings
        .iter()
        .filter(|setting| setting.applies(&source.language))
        .filter_map(|setting| setting.case_sensitive)
        .collect();
    let require_accents = case_settings
        .last()
        .copied()
        .or_else(|| names_spanish.then_some(true))
        .or(source.case_sensitive)
        .unwrap_or(false);
    if case_settings.last().copied().or(source.case_sensitive) == Some(true) {
        notes.push(
            "tilde accepts words in any case, so `caseSensitive` carries over only as whether Spanish needs its accents"
                .to_owned(),
        );
    }

    let mut languages = Vec::new();
    for language in locales(&source.language) {
        match language.as_str() {
            name @ ("en" | "en-gb") => languages.push(name.to_owned()),
            "en-us" => languages.push("en".to_owned()),
            // Spanish arrives through the import below.
            "es" | "es-es" => {}
            other => notes.push(format!("language `{other}` has no built-in dictionary")),
        }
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
    let mut dictionaries: Vec<_> = source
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
        if import.contains("dict-es-es") {
            let path = PathBuf::from("node_modules/@cspell/dict-es-es/Spanish.trie.gz");
            if !root.join(&path).is_file() {
                notes.push(
                    "the Spanish dictionary is not installed; add `@cspell/dict-es-es` to your dev dependencies before removing cspell"
                        .to_owned(),
                );
            }
            dictionaries.push(CustomDictionary {
                name: "es-es".to_owned(),
                path,
                enabled: true,
                require_accents,
            });
        } else {
            notes.push(format!("import `{import}` was not followed"));
        }
    }

    let has_spanish = dictionaries.iter().any(|custom| custom.name == "es-es");
    if names_spanish && !has_spanish {
        notes.push(
            "Spanish was not set up, because `@cspell/dict-es-es` is not imported".to_owned(),
        );
    }

    let is_custom = |name: &String| dictionaries.iter().any(|custom| custom.name == *name);
    let known = |names: Vec<String>, skip_custom: bool, notes: &mut Vec<String>| -> Vec<String> {
        names
            .into_iter()
            .filter(|name| !(skip_custom && is_custom(name)))
            .filter(|name| {
                let found = is_custom(name) || dictionary::BUILT_IN.contains(&name.as_str());
                if !found {
                    notes.push(format!("dictionary `{name}` has no equivalent"));
                }
                found
            })
            .collect()
    };
    let use_dictionaries = known(source.dictionaries, true, &mut notes);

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
        let mut use_dictionaries = known(entry.dictionaries, false, &mut notes);
        if let Some(language) = &entry.language {
            let named: Vec<_> = language.split(',').filter_map(language_name).collect();
            for name in &named {
                match name.as_str() {
                    "en" | "en-gb" if languages.contains(name) => {}
                    "en" | "en-gb" => use_dictionaries.push(name.clone()),
                    // The Spanish dictionary already applies to every file.
                    "es" if has_spanish => {}
                    _ => notes.push(format!("language `{name}` in {place} has no dictionary")),
                }
            }
            for name in languages.iter().filter(|name| !named.contains(name)) {
                notes.push(format!("{place} still accepts `{name}` words"));
            }
        }
        overrides.push(Override {
            files: globs(&files, &mut notes),
            words: entry.words.into_iter().chain(entry.ignore_words).collect(),
            ignore_patterns: translate_patterns(entry.ignore_reg_exp_list, &mut notes),
            use_dictionaries,
        });
    }

    let ignore_patterns = translate_patterns(source.ignore_reg_exp_list, &mut notes);
    // In `files`, `!` leaves files out, wherever they are.
    let (left_out, selected): (Vec<_>, Vec<_>) = globs(&source.files, &mut notes)
        .into_iter()
        .partition(|glob| glob.starts_with('!'));
    let mut include: Vec<_> = selected.into_iter().map(rooted).collect();
    if !source.enable_glob_dot {
        for glob in include.iter().filter(|glob| names_hidden_path(glob)) {
            notes.push(format!(
                "`{glob}` selects hidden files, which tilde checks only with `hidden = true` under `[files]`"
            ));
        }
    }
    let untranslated = |glob: &String| !glob.starts_with('!') && is_unsupported(glob);
    if source.files.iter().any(untranslated) {
        // The rest of the list alone would leave files unchecked.
        include.clear();
        notes.push(
            "tilde checks every file, because part of `files` is not supported; set `include` under `[files]`"
                .to_owned(),
        );
    }
    let mut exclude = globs(&source.ignore_paths, &mut notes);
    exclude.extend(left_out.iter().map(|glob| glob[1..].to_owned()));
    if source.files.is_empty() {
        notes.push(
            "tilde checks every file; if you pass file patterns to cspell on its command line, add them to `include` under `[files]`"
                .to_owned(),
        );
    }

    Ok((
        Config {
            languages,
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
            files: Files {
                include,
                exclude,
                hidden: source.enable_glob_dot,
            },
            dictionaries,
            overrides,
        },
        notes,
    ))
}

/// The name tilde gives to one of cspell's locales.
fn language_name(locale: &str) -> Option<String> {
    let locale = locale.trim().to_lowercase().replace('_', "-");
    match locale.as_str() {
        "" => None,
        "en-us" => Some("en".to_owned()),
        "es-es" => Some("es".to_owned()),
        _ => Some(locale),
    }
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
                    "language": "en-GB,es,fr",
                    "ignoreRegExpList": ["/\"slug\": \"[a-z\\d-]+\"/g"],
                    "enabled": false
                }]
            }"#,
        )
        .unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.min_word_length, 5);
        assert!(config.files.hidden);
        assert_eq!(config.ignore_patterns, ["c2patool"]);
        assert_eq!(
            config.overrides[0].ignore_patterns,
            [r#""slug": "[a-z\d-]+""#]
        );
        assert_eq!(config.overrides[0].use_dictionaries, ["en-gb"]);
        let place = "the override for `es.json`";
        assert_eq!(
            notes[..notes.len() - 1],
            [
                "setting `flagWords` was not carried over".to_owned(),
                "`dictionaries` in the language settings for `markdown` was not carried over"
                    .to_owned(),
                format!("`enabled` in {place} was not carried over"),
                format!("language `es` in {place} has no dictionary"),
                format!("language `fr` in {place} has no dictionary"),
                format!("{place} still accepts `en` words"),
                "named pattern `urls` was not carried over".to_owned(),
            ]
        );
        assert!(notes.last().unwrap().contains("`include`"));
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
    fn carries_over_whether_spanish_needs_its_accents() {
        let require_accents = |settings: &str| {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("cspell.config.yaml");
            std::fs::write(
                &path,
                format!("import: '@cspell/dict-es-es/cspell-ext.json'\n{settings}\n"),
            )
            .unwrap();
            import(&path).unwrap().0.dictionaries[0].require_accents
        };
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
    }
}
