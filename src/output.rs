//! Report formats.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use anyhow::Result;
use clap::ValueEnum;
use serde::Serialize;

use crate::check::Rule;
use crate::config::Rules;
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
    let mut suggestions: HashMap<&str, Vec<String>> = HashMap::new();
    for file in &report.files {
        let scope = rules.scope(&file.relative);
        let path = file.path.to_string_lossy().replace('\\', "/");
        for finding in &file.findings {
            let (line, column, word, rule) =
                (finding.line, finding.column, &finding.word, finding.rule);
            let replacements;
            let suggestions: &[String] = match rule {
                Rule::UnknownWord => suggestions
                    .entry(word)
                    .or_insert_with(|| suggest(word, &scope)),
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
