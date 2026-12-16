//! Translates a cspell configuration into `tilde.toml`.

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
    fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(value) => vec![value],
            Self::Many(values) => values,
        }
    }
}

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
    overrides: Vec<CspellOverride>,
}

#[derive(Deserialize)]
struct Definition {
    name: String,
    path: PathBuf,
}

#[derive(Deserialize)]
struct CspellOverride {
    filename: OneOrMany,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default, rename = "ignoreWords")]
    ignore_words: Vec<String>,
    #[serde(default)]
    dictionaries: Vec<String>,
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

    let mut languages = Vec::new();
    for language in source.language.split(',').map(str::trim) {
        match language.to_lowercase().replace('_', "-").as_str() {
            "" => {}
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

    let mut dictionaries: Vec<_> = source
        .dictionary_definitions
        .into_iter()
        .map(|definition| CustomDictionary {
            enabled: source.dictionaries.contains(&definition.name),
            name: definition.name,
            path: definition.path,
        })
        .collect();
    for import in source.import.map(OneOrMany::into_vec).unwrap_or_default() {
        if import.contains("dict-es-es") {
            let path = PathBuf::from("node_modules/@cspell/dict-es-es/Spanish.trie.gz");
            if !root.join(&path).is_file() {
                notes.push(format!("{} is not installed", path.display()));
            }
            dictionaries.push(CustomDictionary {
                name: "es-es".to_owned(),
                path,
                enabled: true,
            });
        } else {
            notes.push(format!("import `{import}` was not followed"));
        }
    }

    let is_custom = |name: &String| dictionaries.iter().any(|custom| custom.name == *name);
    let mut known = |names: Vec<String>, skip_custom: bool| -> Vec<String> {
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
    let use_dictionaries = known(source.dictionaries, true);
    let overrides = source
        .overrides
        .into_iter()
        .map(|entry| Override {
            files: entry
                .filename
                .into_vec()
                .iter()
                .flat_map(|glob| braces(glob))
                .collect(),
            words: entry.words.into_iter().chain(entry.ignore_words).collect(),
            use_dictionaries: known(entry.dictionaries, false),
        })
        .collect();

    let mut ignore_patterns = Vec::new();
    for pattern in source.ignore_reg_exp_list {
        let translated = match pattern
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
            None => pattern.clone(),
        };
        if Regex::new(&translated).is_ok() {
            ignore_patterns.push(translated);
        } else {
            notes.push(format!("pattern `{pattern}` is not supported"));
        }
    }

    Ok((
        Config {
            languages,
            use_dictionaries,
            ignore_patterns,
            words: source
                .words
                .into_iter()
                .chain(source.ignore_words)
                .collect(),
            files: Files {
                exclude: source
                    .ignore_paths
                    .iter()
                    .flat_map(|glob| braces(glob))
                    .collect(),
                hidden: false,
            },
            dictionaries,
            overrides,
            ..Config::default()
        },
        notes,
    ))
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
            "language: en,en-GB\nwords: [qwxzy]\nignorePaths: ['{a,b}.md']\nignoreRegExpList: ['/ab+/gi', '/(?<=x)y/']\ndictionaries: [python, unknown]\noverrides:\n  - filename: docs/**\n    words: [zzqx]\n",
        )
        .unwrap();
        let (config, notes) = import(&path).unwrap();
        assert_eq!(config.languages, ["en", "en-gb"]);
        assert_eq!(config.words, ["qwxzy"]);
        assert_eq!(config.files.exclude, ["a.md", "b.md"]);
        assert_eq!(config.ignore_patterns, ["(?i)ab+"]);
        assert_eq!(config.use_dictionaries, ["python"]);
        assert_eq!(config.overrides[0].files, ["docs/**"]);
        assert_eq!(notes.len(), 2);
    }
}
