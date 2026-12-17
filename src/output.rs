//! Report formats.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use clap::ValueEnum;
use serde::Serialize;

use crate::check::Rule;
use crate::config::{Rules, Scope};
use crate::dictionary;
use crate::run::Report;
use crate::suggest::suggest;

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum Format {
    #[default]
    Human,
    /// One JSON object per finding, then a summary.
    Json,
    /// GitHub workflow annotations.
    Github,
}

/// The JSON report. The summary comes last and counts the findings, so a reader can tell a
/// complete report from one that was cut short.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Record<'a> {
    Finding {
        path: &'a str,
        line: usize,
        column: usize,
        rule: &'static str,
        word: &'a str,
        /// What is wrong, without the suggestions, so it stays the same when dictionaries change.
        message: &'a str,
        suggestions: &'a [String],
    },
    Summary {
        version: u32,
        files: usize,
        findings: usize,
    },
}

pub fn write(
    report: &Report,
    rules: &Rules,
    format: Format,
    output: &mut impl Write,
) -> Result<()> {
    let suggested = suggest_all(report, rules);
    for file in &report.files {
        let scope = rules.scope(&file.relative);
        let path = file.path.to_string_lossy().replace('\\', "/");
        for finding in &file.findings {
            let (line, column, word, rule) =
                (finding.line, finding.column, &finding.word, finding.rule);
            let replacements;
            let suggestions: &[String] = match rule {
                Rule::UnknownWord => &suggested[word.as_str()],
                Rule::ForbiddenWord => {
                    replacements = scope
                        .flagged(&dictionary::normalize(word))
                        .unwrap_or_default();
                    replacements
                }
            };
            let message = match rule {
                Rule::UnknownWord => format!("Unknown word `{word}`"),
                Rule::ForbiddenWord => format!("Forbidden word `{word}`"),
            };
            match format {
                Format::Human => {
                    let mut label = message.clone();
                    label.replace_range(..1, &label[..1].to_lowercase());
                    write!(output, "{path}:{line}:{column}: {label}")?;
                    if !suggestions.is_empty() {
                        write!(output, " (did you mean {}?)", suggestions.join(", "))?;
                    }
                    writeln!(output)?;
                }
                Format::Github => {
                    let path = path
                        .replace('%', "%25")
                        .replace(',', "%2C")
                        .replace(':', "%3A");
                    let mut message = message.clone();
                    if !suggestions.is_empty() {
                        message.push_str(&format!("; did you mean {}?", suggestions.join(", ")));
                    }
                    let message = message.replace('%', "%25");
                    writeln!(
                        output,
                        "::warning file={path},line={line},col={column},title={}::{message}",
                        rule.name()
                    )?;
                }
                Format::Json => {
                    serde_json::to_writer(
                        &mut *output,
                        &Record::Finding {
                            path: &path,
                            line,
                            column,
                            rule: rule.name(),
                            word,
                            message: &message,
                            suggestions,
                        },
                    )?;
                    writeln!(output)?;
                }
            }
        }
    }
    if matches!(format, Format::Json) {
        serde_json::to_writer(
            &mut *output,
            &Record::Summary {
                version: 1,
                files: report.checked,
                findings: report.total(),
            },
        )?;
        writeln!(output)?;
    }
    Ok(())
}

/// The corrections for each unknown word, worked out on every core: a project that has not added
/// its own words yet can have tens of thousands to look up. A word gets the corrections of the
/// first file it appears in.
fn suggest_all<'a>(report: &'a Report, rules: &Rules) -> HashMap<&'a str, Vec<String>> {
    let mut seen = HashSet::new();
    let mut words: Vec<(&Path, &str)> = Vec::new();
    for file in &report.files {
        for finding in &file.findings {
            if finding.rule == Rule::UnknownWord && seen.insert(finding.word.as_str()) {
                words.push((&file.relative, &finding.word));
            }
        }
    }
    let threads = std::thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(words.len());
    let next = AtomicUsize::new(0);
    let mut found = vec![Vec::new(); words.len()];
    std::thread::scope(|threads_scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                threads_scope.spawn(|| {
                    let mut done = Vec::new();
                    // Words come in file order, so the scope of the last file usually fits.
                    let mut last: Option<(&Path, Scope<'_>)> = None;
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&(relative, word)) = words.get(index) else {
                            break;
                        };
                        if !matches!(&last, Some((path, _)) if *path == relative) {
                            last = Some((relative, rules.scope(relative)));
                        }
                        let (_, scope) = last.as_ref().expect("set just above");
                        done.push((index, suggest(word, scope)));
                    }
                    done
                })
            })
            .collect();
        for worker in workers {
            for (index, suggestions) in worker.join().expect("no thread panicked") {
                found[index] = suggestions;
            }
        }
    });
    words.into_iter().map(|(_, word)| word).zip(found).collect()
}

/// Each unknown word once, most frequent first, ready to review for `words`.
pub fn write_words(report: &Report, plain: bool, output: &mut impl Write) -> Result<()> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let unknown = report
        .files
        .iter()
        .flat_map(|file| &file.findings)
        .filter(|finding| finding.rule == Rule::UnknownWord);
    for finding in unknown {
        *counts.entry(finding.word.to_lowercase()).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|left, right| right.1.cmp(&left.1));
    for (word, count) in counts {
        if plain {
            writeln!(output, "{word}")?;
        } else {
            writeln!(output, "{count:>5} {word}")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::check::Finding;
    use crate::config::Config;
    use crate::run::FileReport;

    #[test]
    fn suggests_for_each_unknown_word_once_across_files() {
        let rules = Rules::compile(Config::default(), PathBuf::from("/project")).unwrap();
        let file = |path: &str, words: &[&str]| FileReport {
            path: PathBuf::from(path),
            relative: PathBuf::from(path),
            findings: words
                .iter()
                .map(|word| Finding {
                    line: 1,
                    column: 1,
                    word: (*word).to_owned(),
                    rule: Rule::UnknownWord,
                })
                .collect(),
        };
        let report = Report {
            files: vec![
                file("a.md", &["recieve", "prefrences"]),
                file("b.md", &["prefrences", "wrods", "zzqx"]),
            ],
            ..Report::default()
        };
        let suggested = suggest_all(&report, &rules);
        assert_eq!(suggested.len(), 4);
        let scope = rules.scope(Path::new("a.md"));
        for word in ["recieve", "prefrences", "wrods", "zzqx"] {
            assert_eq!(suggested[word], suggest(word, &scope), "{word}");
        }
        assert_eq!(
            suggested["recieve"].first().map(String::as_str),
            Some("receive")
        );
    }
}
