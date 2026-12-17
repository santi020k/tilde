//! Languages that `tilde install` downloads, because their licenses or sizes keep them out of the
//! binary. Each tilde release names one exact package for each, so a repository needs no lock file.

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha512};

use crate::dictionary::{self, Dictionary};

/// Changes when the compiled files do, so that a new release does not read old ones.
const FORMAT: &str = "1";
const DEFAULT_REGISTRY: &str = "https://registry.npmjs.org";
/// Far above the largest package, and low enough to stop a runaway download.
const LIMIT: u64 = 64 * 1024 * 1024;

pub struct Language {
    pub id: &'static str,
    pub name: &'static str,
    pub license: &'static str,
    /// The package name after `@cspell/`.
    package: &'static str,
    version: &'static str,
    /// The word list inside the package.
    file: &'static str,
    sha512: &'static str,
}

pub const LANGUAGES: &[Language] = &[
    Language {
        id: "ca",
        name: "Catalan",
        license: "MIT",
        package: "dict-ca",
        version: "3.1.4",
        file: "ca.trie.gz",
        sha512: "03372bceb06303ef5242894981282c274d2f5d5ac58d7dfa42912f8e4f2bf6904ec7ac7ee5daede3e40159f8174b7272abd46d5d1caa854c4e26b7297fed7e56",
    },
    Language {
        id: "es",
        name: "Spanish",
        license: "LGPL-3.0",
        package: "dict-es-es",
        version: "3.0.10",
        file: "Spanish.trie.gz",
        sha512: "2fb17f5b260b75d4881ef25be4eb2a02284c410fd484620fb16c8c1d26d85e30687fe5982151c93bdb843eef3a2cb8c04357520461d1f8f8a01c7f84f3599743",
    },
    Language {
        id: "fr",
        name: "French",
        license: "MIT",
        package: "dict-fr-fr",
        version: "2.3.3",
        file: "fr-fr.trie.gz",
        sha512: "678cf01fe683f6049755a97bdc6ba8bdd2003660c216c5c0df0d4d1d7b6fdffe102af19e7953dfcd0af687ad26febd4474b872946ada8b1932e4498755ff28ce",
    },
    Language {
        id: "it",
        name: "Italian",
        license: "GPL-3.0-or-later",
        package: "dict-it-it",
        version: "3.1.8",
        file: "dict/it-it.trie",
        sha512: "a87803568551fe5ef2cfabca5c4079af89766c691305b0763b573048f153ceffcca6ff692e3ebf4851db4fe6fd366de26ffa02505a67f51080bb5f1ab25f2976",
    },
    Language {
        id: "pt",
        name: "Portuguese (Portugal)",
        license: "LGPL-3.0",
        package: "dict-pt-pt",
        version: "3.0.9",
        file: "dict/Portuguese-European.trie.gz",
        sha512: "cd6f1c50c0e0a950b7d1ffa0cd02212815f8b5697408e1a0b8fa4cc15a6bb3175c914769f4b8b298c97300b97dbd990ae1443fdec31835565a190c64c9844b55",
    },
    Language {
        id: "pt-br",
        name: "Portuguese (Brazil)",
        license: "GPL-3.0-or-later",
        package: "dict-pt-br",
        version: "2.4.5",
        file: "pt_BR.trie.gz",
        sha512: "f3712c1ef537ba6b33b32c82db2d4e866198194800e3a9284da480e42819ee4a4c36ea723f1b000188802e100997eb4f3d906cf0d48ad1da642ef155f43e9410",
    },
];

/// The languages inside the binary, with their names.
pub const BUILT_IN: &[(&str, &str)] = &[("en", "English (US)"), ("en-gb", "English (UK)")];

/// A language that a configuration may name.
#[derive(Clone, Copy)]
pub enum Known {
    BuiltIn(&'static str),
    Installable(&'static Language),
}

impl Known {
    pub const fn id(self) -> &'static str {
        match self {
            Self::BuiltIn(id) => id,
            Self::Installable(language) => language.id,
        }
    }
}

/// Finds a language by its name, in any case, also by a locale like `es_ES`.
pub fn find(name: &str) -> Option<Known> {
    let name = name.trim().to_lowercase().replace('_', "-");
    let id = match name.as_str() {
        "en-us" => "en",
        "ca-es" => "ca",
        "es-es" => "es",
        "fr-fr" => "fr",
        "it-it" => "it",
        "pt-pt" => "pt",
        other => other,
    };
    if let Some((id, _)) = BUILT_IN.iter().find(|(known, _)| *known == id) {
        return Some(Known::BuiltIn(id));
    }
    LANGUAGES
        .iter()
        .find(|language| language.id == id)
        .map(Known::Installable)
}

pub fn require(name: &str) -> Result<Known> {
    find(name).with_context(|| {
        let known: Vec<_> = BUILT_IN
            .iter()
            .map(|(id, _)| *id)
            .chain(LANGUAGES.iter().map(|language| language.id))
            .collect();
        format!(
            "unknown language `{name}`; tilde has {}. Add a word list for another one under [[dictionaries]]",
            known.join(", ")
        )
    })
}

/// Where installed languages live, shared by every repository of this user.
#[derive(Clone)]
pub struct Store {
    directory: PathBuf,
}

impl Store {
    pub fn open() -> Result<Self> {
        let variable = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let cache = variable("TILDE_CACHE_DIR")
            .or_else(|| variable("XDG_CACHE_HOME").map(|path| path.join("tilde")))
            .or_else(|| {
                if cfg!(windows) {
                    variable("LOCALAPPDATA").map(|path| path.join("tilde"))
                } else {
                    variable("HOME").map(|path| path.join(".cache/tilde"))
                }
            })
            .context("could not find a directory for languages; set TILDE_CACHE_DIR")?;
        Ok(Self {
            directory: cache.join("languages").join(FORMAT),
        })
    }

    fn path(&self, language: &Language, require_accents: bool) -> PathBuf {
        let suffix = if require_accents { "" } else { "-unaccented" };
        self.directory
            .join(format!("{}-{}{suffix}.fst", language.id, language.version))
    }

    pub fn has(&self, language: &Language) -> bool {
        [true, false]
            .iter()
            .all(|accents| self.path(language, *accents).is_file())
    }

    /// Whether a language is installed and its files are whole.
    pub fn is_usable(&self, language: &Language) -> bool {
        [true, false].iter().all(|accents| {
            std::fs::read(self.path(language, *accents))
                .ok()
                .and_then(|bytes| fst::Set::new(bytes).ok())
                .is_some_and(|words| words.as_fst().verify().is_ok())
        })
    }

    pub fn load(&self, language: &Language, require_accents: bool) -> Result<Dictionary> {
        let path = self.path(language, require_accents);
        std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(Dictionary::compiled)
            .with_context(|| {
                format!(
                    "could not read {}; run `tilde install` to replace it",
                    path.display()
                )
            })
    }

    /// Downloads, verifies, and compiles a language.
    pub fn install(&self, language: &Language) -> Result<()> {
        let registry = std::env::var("TILDE_NPM_REGISTRY")
            .ok()
            .filter(|registry| !registry.is_empty())
            .unwrap_or_else(|| DEFAULT_REGISTRY.to_owned());
        let url = language.url(&registry);
        let archive = download(&url).with_context(|| format!("could not download {url}"))?;
        verify(&archive, language.sha512).with_context(|| format!("refused {url}"))?;
        let words = unpack(&archive, language.file).with_context(|| format!("in {url}"))?;
        std::fs::create_dir_all(&self.directory)
            .with_context(|| format!("could not create {}", self.directory.display()))?;
        let [strict, unaccented] = dictionary::compile_language(&words)?;
        replace(&self.path(language, true), &strict)?;
        replace(&self.path(language, false), &unaccented)?;
        Ok(())
    }
}

impl Language {
    fn url(&self, registry: &str) -> String {
        format!(
            "{}/@cspell/{package}/-/{package}-{}.tgz",
            registry.trim_end_matches('/'),
            self.version,
            package = self.package,
        )
    }
}

fn download(url: &str) -> Result<Vec<u8>> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(concat!("tilde/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent();
    Ok(agent
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()?)
}

fn verify(archive: &[u8], expected: &str) -> Result<()> {
    let mut actual = String::new();
    for byte in Sha512::digest(archive) {
        write!(actual, "{byte:02x}")?;
    }
    if actual != expected {
        bail!("the SHA-512 checksum does not match: expected {expected}, got {actual}");
    }
    Ok(())
}

/// Reads one file of an npm package, where every path starts with `package/`.
fn unpack(archive: &[u8], file: &str) -> Result<Vec<u8>> {
    let wanted = Path::new("package").join(file);
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.path()? == wanted {
            let mut bytes = Vec::new();
            entry.take(LIMIT).read_to_end(&mut bytes)?;
            return Ok(bytes);
        }
    }
    bail!("the package has no {file}")
}

/// Another process may be reading or writing the same file, so it changes all at once.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension(format!("{}.partial", std::process::id()));
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })
        .with_context(|| format!("could not write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_languages_by_locale() {
        for (name, id) in [
            ("ES", "es"),
            ("es_ES", "es"),
            ("en-US", "en"),
            ("pt_BR", "pt-br"),
            ("pt", "pt"),
        ] {
            assert_eq!(find(name).unwrap().id(), id);
        }
        assert!(find("tlh").is_none());
        let error = require("tlh").err().unwrap().to_string();
        assert!(error.contains("en, en-gb, ca, es"));
    }

    #[test]
    fn verifies_before_unpacking() {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(6);
        header.set_cksum();
        builder
            .append_data(&mut header, "package/dict/a.txt", &b"words\n"[..])
            .unwrap();
        let tar = builder.into_inner().unwrap();
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &tar).unwrap();
        let archive = encoder.finish().unwrap();

        assert_eq!(unpack(&archive, "dict/a.txt").unwrap(), b"words\n");
        assert!(unpack(&archive, "a.txt").is_err());
        assert!(verify(&archive, LANGUAGES[0].sha512).is_err());
    }
}
