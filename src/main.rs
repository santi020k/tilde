//! A fast spell checker for source code and documentation.

mod cache;
mod check;
mod config;
mod dictionary;
mod import;
mod language;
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

use crate::cache::Cache;
use crate::check::Rule;
use crate::config::{Config, Rules};
use crate::language::{Known, Store};
use crate::output::Format;

#[derive(Parser)]
// The package is `tilde-cli`, so the name is set, or `--version` would print that.
#[command(name = "tilde", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report unknown and forbidden words. Exits with 1 when it finds any, and 2 when it cannot run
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
        /// Print only the words, one per line, without their counts
        #[arg(long)]
        plain: bool,
    },
    /// Accept words that this project uses, like names: adds them to `words` in tilde.toml
    Ignore {
        /// Words to accept, in any case. `tilde ignore $(tilde words --plain)` accepts every
        /// unknown word, so review that list first
        #[arg(required = true)]
        words: Vec<String>,
    },
    /// Install languages and add them to tilde.toml
    Add {
        /// Languages like `es` or `pt-br`. `tilde languages` lists them
        #[arg(required = true)]
        languages: Vec<String>,
    },
    /// Download the languages that tilde.toml names
    Install {
        /// Use this configuration instead of the nearest tilde.toml
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// List the languages tilde can check
    Languages,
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
    /// Check only the files that changed since the last run with the cache, and reuse the results
    /// of the rest
    #[arg(long)]
    cache: bool,
    /// Keep the cache in this file, or in a directory, instead of TILDE_CACHE_DIR. Turns on
    /// `--cache`
    #[arg(long, value_name = "PATH")]
    cache_location: Option<PathBuf>,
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
        let mut rules = Rules::compile(config, root)?;
        rules.inputs.extend(file.clone());
        // The results are the same without the cache, so a cache that cannot work only says so.
        let cache = (self.cache || self.cache_location.is_some())
            .then(|| {
                Cache::open(
                    self.cache_location.as_deref(),
                    &directory,
                    &rules.root,
                    file.as_deref(),
                    &rules.inputs,
                )
            })
            .transpose()
            .unwrap_or_else(|error| {
                eprintln!("note: running without the cache: {error:#}");
                None
            });
        let report = run::run(&rules, &directory, &self.paths, cache.as_ref())?;
        if let Some(cache) = cache {
            if let Err(error) = cache.save() {
                eprintln!("note: {error:#}");
            }
        }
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
                if let Some(input) = &report.widened_by {
                    eprintln!(
                        "note: {} applies to every file, so every file was checked",
                        input.display()
                    );
                }
                let forbidden = report.count(Rule::ForbiddenWord);
                let found = match forbidden {
                    0 => format!("{} unknown words", report.total()),
                    _ => format!(
                        "{} unknown and {forbidden} forbidden words",
                        report.total() - forbidden
                    ),
                };
                eprintln!(
                    "{found} in {} of {} files",
                    report.files.len(),
                    report.checked
                );
            }
            return Ok(ExitCode::from(u8::from(report.total() > 0)));
        }
        Command::Words { target, plain } => {
            output::write_words(&target.run()?.1, plain, &mut output)?;
        }
        Command::Ignore { words } => ignore(&words)?,
        Command::Add { languages } => add(&languages)?,
        Command::Install { config } => {
            let directory =
                std::env::current_dir().context("could not read the current directory")?;
            let config = config
                .or_else(|| Config::find(&directory))
                .map_or_else(|| Ok(Config::default()), |path| Config::read(&path))?;
            let languages = config.installable_languages()?;
            if languages.is_empty() {
                eprintln!("nothing to install; `tilde add` adds a language");
            }
            install(&languages)?;
        }
        Command::Languages => {
            for (id, name) in language::BUILT_IN {
                writeln!(output, "{id:<8} {name:<22} built in")?;
            }
            let store = Store::open()?;
            for language in language::LANGUAGES {
                let state = if store.is_usable(language) {
                    "installed"
                } else {
                    "not installed"
                };
                writeln!(
                    output,
                    "{:<8} {:<22} {state:<14} {}",
                    language.id, language.name, language.license
                )?;
            }
        }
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

/// The `tilde.toml` that applies here, or a new one in this directory.
fn nearest_config() -> Result<PathBuf> {
    let directory = std::env::current_dir().context("could not read the current directory")?;
    Ok(Config::find(&directory).unwrap_or_else(|| directory.join(config::FILE_NAMES[0])))
}

/// The text of a valid `tilde.toml`, or nothing when there is none yet.
fn read_config(path: &Path) -> Result<String> {
    if path.exists() {
        Config::read(path)?;
        Ok(std::fs::read_to_string(path)?)
    } else {
        Ok(String::new())
    }
}

fn ignore(words: &[String]) -> Result<()> {
    let path = nearest_config()?;
    let before = read_config(&path)?;
    let (after, added) = config::add_words(&before, words)
        .with_context(|| format!("could not edit {}", path.display()))?;
    if added.is_empty() {
        eprintln!("{} already accepts {}", path.display(), words.join(", "));
    } else {
        config::write(&path, &after)?;
        eprintln!("added {} to {}", added.join(", "), path.display());
    }
    Ok(())
}

/// Installs first, so a failed download leaves `tilde.toml` as it was.
fn add(names: &[String]) -> Result<()> {
    let known: Vec<Known> = names
        .iter()
        .map(|name| language::require(name))
        .collect::<Result<_>>()?;
    let path = nearest_config()?;
    let ids: Vec<_> = known.iter().map(|language| language.id()).collect();
    let edit = || -> Result<(String, String)> {
        let before = read_config(&path)?;
        let after = config::add_languages(&before, &ids)
            .with_context(|| format!("could not edit {}", path.display()))?;
        Ok((before, after))
    };
    // A configuration that cannot be edited is worth no download.
    edit()?;
    let installable: Vec<_> = known
        .iter()
        .filter_map(|language| match language {
            Known::Installable(language) => Some(*language),
            Known::BuiltIn(_) => None,
        })
        .collect();
    install(&installable)?;
    // The file may have changed during the download.
    let (before, after) = edit()?;
    if after == before {
        eprintln!("{} already names {}", path.display(), ids.join(", "));
    } else {
        config::write(&path, &after)?;
        eprintln!("added {} to {}", ids.join(", "), path.display());
    }
    Ok(())
}

fn install(languages: &[&language::Language]) -> Result<()> {
    if languages.is_empty() {
        return Ok(());
    }
    let store = Store::open()?;
    for language in languages {
        if store.is_usable(language) {
            eprintln!("{} is already installed", language.name);
        } else {
            store
                .install(language)
                .with_context(|| format!("could not install {}", language.name))?;
            eprintln!("installed {} ({})", language.name, language.license);
        }
    }
    Ok(())
}
