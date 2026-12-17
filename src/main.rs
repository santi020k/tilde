//! A fast spell checker for source code and documentation.

mod check;
mod config;
mod dictionary;
mod import;
mod output;
mod run;
mod script;
mod suggest;
mod tokenize;
mod trie;

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use crate::config::{Config, Rules};
use crate::output::Format;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report unknown words. Exits with 1 when it finds any, and 2 when it cannot run
    Check {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_enum, default_value_t)]
        format: Format,
    },
    /// List each unknown word once, most frequent first
    Words {
        #[command(flatten)]
        target: Target,
    },
    /// Write tilde.toml from a cspell configuration
    Import {
        /// The cspell configuration
        source: PathBuf,
        /// Print the result instead of writing it
        #[arg(long)]
        stdout: bool,
    },
    /// Compile word lists into a dictionary to build into tilde
    #[command(hide = true)]
    CompileDictionary {
        #[arg(long)]
        output: PathBuf,
        /// Also accept words written without their accents
        #[arg(long)]
        unaccented: bool,
        /// Keep only words marked as joinable
        #[arg(long)]
        compounds: bool,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
    },
}

#[derive(Args)]
struct Target {
    /// Files and directories to check [default: the current directory]
    paths: Vec<PathBuf>,
    /// Use this configuration instead of the nearest tilde.toml, with paths relative to the
    /// current directory
    #[arg(long)]
    config: Option<PathBuf>,
}

impl Target {
    fn run(&self) -> Result<(Rules, run::Report)> {
        let directory = std::env::current_dir().context("could not read the current directory")?;
        let file = match &self.config {
            Some(path) => Some(directory.join(path)),
            None => Config::find(&directory),
        };
        let config = file
            .as_deref()
            .map_or_else(|| Ok(Config::default()), Config::read)?;
        // A configuration named explicitly may live anywhere, so its paths start here.
        let root = match &file {
            Some(path) if self.config.is_none() => path.parent().unwrap_or(&directory),
            _ => &directory,
        };
        let root = root.to_path_buf();
        let rules = Rules::compile(config, root)?;
        let report = run::run(&rules, &directory, &self.paths)?;
        Ok((rules, report))
    }
}

fn main() -> ExitCode {
    match execute(Cli::parse().command) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("tilde: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn execute(command: Command) -> Result<ExitCode> {
    let mut output = BufWriter::new(std::io::stdout().lock());
    match command {
        Command::Check { target, format } => {
            let (rules, report) = target.run()?;
            output::write(&report, &rules, format, &mut output)?;
            output.flush()?;
            if matches!(format, Format::Human) {
                eprintln!(
                    "{} unknown words in {} of {} files",
                    report.total(),
                    report.files.len(),
                    report.checked
                );
            }
            return Ok(ExitCode::from(u8::from(report.total() > 0)));
        }
        Command::Words { target } => output::write_words(&target.run()?.1, &mut output)?,
        Command::Import { source, stdout } => {
            let (config, notes) = import::import(&source)?;
            let text = toml::to_string_pretty(&config)?;
            if stdout {
                output.write_all(text.as_bytes())?;
            } else {
                let target = source
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(config::FILE_NAMES[0]);
                if target.exists() {
                    bail!("{} already exists", target.display());
                }
                std::fs::write(&target, text)
                    .with_context(|| format!("could not write {}", target.display()))?;
                eprintln!("wrote {}", target.display());
            }
            for note in notes {
                eprintln!("note: {note}");
            }
        }
        Command::CompileDictionary {
            output: target,
            unaccented,
            compounds,
            inputs,
        } => std::fs::write(
            &target,
            dictionary::compile(&inputs, unaccented, compounds)?,
        )
        .with_context(|| format!("could not write {}", target.display()))?,
    }
    output.flush()?;
    Ok(ExitCode::SUCCESS)
}
