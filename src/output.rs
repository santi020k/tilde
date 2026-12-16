//! Report formats.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use anyhow::Result;
use clap::ValueEnum;
use serde::Serialize;

use crate::config::Rules;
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
            let suggestions = suggestions
                .entry(&finding.word)
                .or_insert_with(|| suggest(&finding.word, &scope));
            let (line, column, word) = (finding.line, finding.column, &finding.word);
            match format {
                Format::Human => {
                    write!(output, "{path}:{line}:{column}: unknown word `{word}`")?;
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
                    writeln!(
                        output,
                        "::warning file={path},line={line},col={column},title=unknown-word::Unknown word `{word}`"
                    )?;
                }
                Format::Json => {
                    serde_json::to_writer(
                        &mut *output,
                        &Record::Finding {
                            path: &path,
                            line,
                            column,
                            rule: "unknown-word",
                            word,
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
pub fn write_words(report: &Report, output: &mut impl Write) -> Result<()> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for finding in report.files.iter().flat_map(|file| &file.findings) {
        *counts.entry(finding.word.to_lowercase()).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|left, right| right.1.cmp(&left.1));
    for (word, count) in counts {
        writeln!(output, "{count:>5} {word}")?;
    }
    Ok(())
}
