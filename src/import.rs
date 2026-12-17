//! Translates a cspell configuration into `tilde.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;

use crate::config::{Config, CustomDictionary, Files, Override};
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
const HARMLESS: &[&str] = &[
    "$schema",
    "cache",
    "description",
    "id",
    "name",
    "useGitignore",
    "version",
];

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
    fn applies_to_every_file(&self) -> bool {
        match &self.language_id {
            None => true,
            Some(OneOrMany::One(id)) => id == "*",
            Some(OneOrMany::Many(ids)) => ids.iter().any(|id| id == "*"),
        }
    }

    /// Names the files or locales the setting is for.
    fn describe(&self) -> String {
        let names: Vec<_> = [&self.language_id, &self.locale]
            .into_iter()
            .flatten()
            .flat_map(|names| match names {
                OneOrMany::One(name) => std::slice::from_ref(name),
                OneOrMany::Many(names) => names.as_slice(),
            })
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
    let mut notes = Vec::new();

    let mut languages = Vec::new();
    for name in source.language.split(',').filter_map(language_name) {
        match language::find(&name) {
            Some(known) => add_language(&mut languages, known.id()),
            None => notes.push(format!("tilde does not have the language `{name}`")),
        }
    }

    // cspell's `caseSensitive` covers accents too. These packages turn it on when the
    // configuration names their language.
    let is_strict = languages
        .iter()
        .any(|id| matches!(id.as_str(), "es" | "fr" | "pt-br"));
    let require_accents = source
        .language_settings
        .iter()
        .filter(|setting| setting.applies_to_every_file())
        .filter_map(|setting| setting.case_sensitive)
        .next_back()
        .or_else(|| is_strict.then_some(true))
        .or(source.case_sensitive)
        .unwrap_or(false);
    if languages.is_empty() {
        languages.push("en".to_owned());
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
    let (named, others) = split_languages(source.dictionaries, &is_custom);
    for id in named {
        add_language(&mut languages, id);
    }
    let use_dictionaries = known(others, true, &mut notes);

    for key in source.unread.keys() {
        if !HARMLESS.contains(&key.as_str()) {
            notes.push(format!("setting `{key}` was not carried over"));
        }
    }
    for setting in &source.language_settings {
        let ignores_case_setting =
            setting.case_sensitive.is_some() && !setting.applies_to_every_file();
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
        for key in entry.unread.keys() {
            if !HARMLESS.contains(&key.as_str()) {
                notes.push(format!("`{key}` in {place} was not carried over"));
            }
        }
        let mut replacement = None;
        if let Some(language) = &entry.language {
            let mut found = Vec::new();
            for name in language.split(',').filter_map(language_name) {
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
            files: globs(&files),
            languages: replacement.filter(|replacement| *replacement != languages),
            words: entry.words.into_iter().chain(entry.ignore_words).collect(),
            ignore_patterns: translate_patterns(entry.ignore_reg_exp_list, &mut notes),
            use_dictionaries,
        });
    }

    let ignore_patterns = translate_patterns(source.ignore_reg_exp_list, &mut notes);
    let mut files = Files {
        include: globs(&source.files),
        exclude: globs(&source.ignore_paths),
        hidden: source.enable_glob_dot,
    };
    if source.files.is_empty() {
        match script::read(path) {
            Scripts::Found(name, selection) => {
                files.include = globs(&selection.include);
                files.exclude.extend(globs(&selection.exclude));
                files.hidden |= selection.hidden;
                notes.push(format!(
                    "the files to check come from the `{name}` script in package.json"
                ));
            }
            Scripts::Conflict(names) => notes.push(format!(
                "tilde checks every file, because the scripts `{}` pass different files to cspell; set `include` under `[files]`",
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
        require_accents: true,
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
    Ok((
        Config {
            require_accents: require_accents || installable.is_empty(),
            ..config
        },
        notes,
    ))
}

/// One of cspell's locales, or nothing for a stray comma.
fn language_name(locale: &str) -> Option<String> {
    let locale = locale.trim().to_lowercase().replace('_', "-");
    (!locale.is_empty()).then_some(locale)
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

/// Translates cspell globs to `.gitignore` syntax, where a leading `/` means the root.
fn globs(globs: &[String]) -> Vec<String> {
    globs
        .iter()
        .flat_map(|glob| braces(glob))
        .map(|glob| match glob.strip_prefix("./") {
            Some(rest) => format!("/{rest}"),
            None => glob,
        })
        .collect()
}

/// `.gitignore` patterns have no `{a,b}`, so each choice becomes its own pattern.
fn braces(glob: &str) -> Vec<String> {
    let Some((before, rest)) = glob.split_once('{') else {
        return vec![glob.to_owned()];
    };
    let Some((choices, after)) = rest.split_once('}') else {
        return vec![glob.to_owned()];
    };
    choices
        .split(',')
        .flat_map(|choice| braces(&format!("{before}{choice}{after}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    "language": "en-GB,es,fr,de",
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
        assert_eq!(config.languages, ["en"]);
        assert_eq!(
            config.overrides[0].languages.as_deref().unwrap(),
            ["en-gb", "es", "fr"]
        );
        let place = "the override for `es.json`";
        assert_eq!(
            notes[..notes.len() - 2],
            [
                "setting `flagWords` was not carried over".to_owned(),
                "`dictionaries` in the language settings for `markdown` was not carried over"
                    .to_owned(),
                format!("`enabled` in {place} was not carried over"),
                format!("tilde does not have the language `de` in {place}"),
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

        // `files` in the configuration wins.
        std::fs::write(&path, r#"{"files": ["docs/**"]}"#).unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.files.include, ["docs/**"]);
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
            let config = import(&path).unwrap().0;
            assert_eq!(config.languages, ["en", "es"]);
            config.require_accents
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
    }

    #[test]
    fn an_imported_language_may_be_for_some_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cspell.json");
        std::fs::write(
            &path,
            r#"{
                "import": ["@cspell/dict-fr-fr/cspell-ext.json", "@cspell/dict-de-de"],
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
        assert_eq!(config.overrides[1].languages, None);
        assert_eq!(notes[0], "import `@cspell/dict-de-de` was not followed");
    }
}
