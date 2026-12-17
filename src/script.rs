//! Reads which files a project's `package.json` scripts ask cspell to check.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

/// What one cspell command line selects. No patterns means every file.
#[derive(Debug, Default, PartialEq)]
pub struct Selection {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub hidden: bool,
}

#[derive(Debug, PartialEq)]
pub enum Scripts {
    /// The script's name and what it selects.
    Found(String, Selection),
    /// Scripts that select different files.
    Conflict(Vec<String>),
    /// Scripts that run cspell in a way this cannot read.
    Unreadable(Vec<String>),
    /// No script that selects files for cspell.
    Missing,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Package {
    scripts: BTreeMap<String, String>,
}

/// What may come before `cspell` in a command.
const RUNNERS: &[&str] = &[
    "bun", "bunx", "dlx", "exec", "npm", "npx", "pnpm", "run", "yarn", "--", "--yes", "-y",
];

const FLAGS: &[&str] = &[
    "--cache",
    "--color",
    "--fail-fast",
    "--gitignore",
    "--no-cache",
    "--no-color",
    "--no-exit-code",
    "--no-fail-fast",
    "--no-gitignore",
    "--no-issues",
    "--no-must-find-files",
    "--no-progress",
    "--no-show-context",
    "--no-show-suggestions",
    "--no-summary",
    "--quiet",
    "--relative",
    "--show-context",
    "--show-suggestions",
    "--silent",
    "--unique",
    "--verbose",
    "--words-only",
    "-q",
    "-u",
    "-v",
];

const IGNORED_OPTIONS: &[&str] = &["--cache-location", "--cache-strategy", "--reporter"];

/// Reads the scripts of the `package.json` beside the cspell configuration.
pub fn read(configuration: &Path) -> Scripts {
    let directory = configuration.parent().unwrap_or_else(|| Path::new("."));
    let Some(package) = std::fs::read_to_string(directory.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Package>(&text).ok())
    else {
        return Scripts::Missing;
    };

    let mut found: Vec<(String, Selection)> = Vec::new();
    let mut unreadable = Vec::new();
    for (name, script) in package.scripts {
        let Some(commands) = commands(&script) else {
            if script
                .split(|character: char| character.is_whitespace() || "&|;()".contains(character))
                .any(|word| word == "cspell")
            {
                unreadable.push(name);
            }
            continue;
        };
        for command in commands {
            match selection(&command, configuration) {
                Command::Selects(selection) => found.push((name.clone(), selection)),
                Command::Unreadable => unreadable.push(name.clone()),
                Command::Unrelated => {}
            }
        }
    }
    if !unreadable.is_empty() {
        // The readable scripts alone would leave files unchecked.
        unreadable.dedup();
        return Scripts::Unreadable(unreadable);
    }
    if found.is_empty() {
        return Scripts::Missing;
    }
    if found.iter().any(|(_, selection)| *selection != found[0].1) {
        let mut names: Vec<_> = found.into_iter().map(|(name, _)| name).collect();
        names.dedup();
        return Scripts::Conflict(names);
    }
    let (name, selection) = found.swap_remove(0);
    Scripts::Found(name, selection)
}

enum Command {
    Selects(Selection),
    /// A cspell check with an option that this does not know.
    Unreadable,
    /// Not a check with this configuration, or one that names no files.
    Unrelated,
}

fn selection(command: &[String], configuration: &Path) -> Command {
    let Some(start) = command.iter().position(|word| word == "cspell") else {
        return Command::Unrelated;
    };
    if !command[..start]
        .iter()
        .all(|word| RUNNERS.contains(&word.as_str()) || word.contains('='))
    {
        // Like `env cspell`, which may still check files.
        return Command::Unreadable;
    }
    let mut words = command[start + 1..].iter().peekable();
    words.next_if(|word| *word == "lint");

    let mut selection = Selection::default();
    let mut patterns = Vec::new();
    while let Some(word) = words.next() {
        if !word.starts_with('-') {
            patterns.push(word.clone());
            continue;
        }
        if word == "--dot" {
            selection.hidden = true;
            continue;
        }
        if FLAGS.contains(&word.as_str()) {
            continue;
        }
        let (option, value) = match word.split_once('=') {
            Some((option, value)) => (option, value.to_owned()),
            None => match words.next() {
                Some(value) => (word.as_str(), value.clone()),
                None => return Command::Unreadable,
            },
        };
        match option {
            "--exclude" | "-e" => selection.exclude.push(value),
            "--config" | "-c" => {
                let directory = configuration.parent().unwrap_or_else(|| Path::new("."));
                if !is_same_file(&directory.join(value), configuration) {
                    return Command::Unrelated;
                }
            }
            _ if IGNORED_OPTIONS.contains(&option) => {}
            _ => return Command::Unreadable,
        }
    }
    if patterns.is_empty() {
        return Command::Unrelated;
    }

    let (excluded, included): (Vec<_>, Vec<_>) = patterns
        .into_iter()
        .partition(|pattern| pattern.starts_with('!'));
    selection
        .exclude
        .extend(excluded.iter().map(|pattern| rooted(&pattern[1..])));
    let every_file = |pattern: &String| matches!(pattern.as_str(), "." | "./" | "**" | "**/*");
    if !included.iter().any(every_file) {
        selection.include = included.iter().map(|pattern| rooted(pattern)).collect();
    }
    Command::Selects(selection)
}

fn is_same_file(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        // Comparing components ignores `./`.
        _ => left.components().eq(right.components()),
    }
}

/// A command line pattern starts at the project root, where `.gitignore` syntax needs a `/`.
fn rooted(pattern: &str) -> String {
    if pattern.starts_with("**/") || pattern.starts_with('/') {
        pattern.to_owned()
    } else {
        format!("/{}", pattern.strip_prefix("./").unwrap_or(pattern))
    }
}

/// Splits a script into commands and their words. Returns nothing for a script whose words
/// depend on the shell, such as one that reads a variable.
fn commands(script: &str) -> Option<Vec<Vec<String>>> {
    let mut commands = vec![Vec::new()];
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut characters = script.chars();
    while let Some(character) = characters.next() {
        match character {
            '$' | '`' if quote != Some('\'') => return None,
            '\\' if quote != Some('\'') => {
                word.get_or_insert_default().push(characters.next()?);
            }
            _ if quote == Some(character) => quote = None,
            '"' | '\'' if quote.is_none() => {
                quote = Some(character);
                word.get_or_insert_default();
            }
            ' ' | '\t' | '\n' | '&' | '|' | ';' if quote.is_none() => {
                commands.last_mut()?.extend(word.take());
                if !matches!(character, ' ' | '\t') {
                    commands.push(Vec::new());
                }
            }
            '<' | '>' | '(' | ')' if quote.is_none() => return None,
            _ => word.get_or_insert_default().push(character),
        }
    }
    commands.last_mut()?.extend(word);
    quote.is_none().then_some(commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_scripts(scripts: &serde_json::Value) -> Scripts {
        let temp = tempfile::tempdir().unwrap();
        let package = serde_json::json!({ "scripts": scripts });
        std::fs::write(temp.path().join("package.json"), package.to_string()).unwrap();
        read(&temp.path().join("cspell.config.yaml"))
    }

    fn select(script: &str) -> Option<Selection> {
        match read_scripts(&serde_json::json!({ "spell": script })) {
            Scripts::Found(name, selection) => {
                assert_eq!(name, "spell");
                Some(selection)
            }
            _ => None,
        }
    }

    #[test]
    fn reads_patterns_and_options() {
        let selection = select(
            r#"astro check && pnpm exec cspell lint --config cspell.config.yaml --no-progress --dot "**/*.{md,mdx}" README.txt ./docs '!docs/old/**' --exclude '**/dist/**' --cache-location=.cache"#,
        )
        .unwrap();
        assert_eq!(selection.include, ["**/*.{md,mdx}", "/README.txt", "/docs"]);
        assert_eq!(selection.exclude, ["**/dist/**", "/docs/old/**"]);
        assert!(selection.hidden);
    }

    #[test]
    fn a_pattern_for_every_file_needs_no_include() {
        for script in ["cspell .", "cspell '**' --gitignore", "npx cspell \"**/*\""] {
            assert_eq!(select(script), Some(Selection::default()), "{script}");
        }
    }

    #[test]
    fn skips_what_it_cannot_read() {
        for script in [
            "cspell --quiet",
            "cspell $FILES",
            "cspell '**/*.md' --unheard-of value",
            "cspell '**/*.md' --config other.yaml",
            "cspell 'unclosed",
            "echo cspell docs",
        ] {
            assert_eq!(select(script), None, "{script}");
        }
    }

    #[test]
    fn tells_unreadable_scripts_from_unrelated_ones() {
        let read_beside = |script: &str| {
            read_scripts(&serde_json::json!({ "all": script, "spell": "cspell '**/*.md'" }))
        };
        for script in [
            "cspell $FILES",
            "tsc && cspell '**' --file-list files.txt",
            "env cspell '**/*.ts'",
        ] {
            assert_eq!(
                read_beside(script),
                Scripts::Unreadable(vec!["all".to_owned()]),
                "{script}"
            );
        }
        for script in [
            "echo $HOME",
            "cspell '**' --config other/cspell.config.yaml",
        ] {
            assert!(
                matches!(read_beside(script), Scripts::Found(..)),
                "{script}"
            );
        }
        assert!(select("cspell docs --config ./cspell.config.yaml").is_some());
    }

    #[test]
    fn reports_scripts_that_disagree() {
        assert_eq!(
            read_scripts(&serde_json::json!({
                "spell": "cspell '**/*.md'",
                "spell:all": "cspell .",
                "test": "vitest",
            })),
            Scripts::Conflict(vec!["spell".to_owned(), "spell:all".to_owned()])
        );
        assert!(matches!(
            read_scripts(&serde_json::json!({
                "spell": "cspell '**/*.md'",
                "spell:quiet": "cspell --quiet '**/*.md'",
            })),
            Scripts::Found(..)
        ));
    }
}
