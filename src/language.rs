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
    /// Locales and cspell dictionaries that mean the same language, in lowercase.
    aliases: &'static [&'static str],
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
        aliases: &["ca-es"],
        license: "MIT",
        package: "dict-ca",
        version: "3.1.4",
        file: "ca.trie.gz",
        sha512: "03372bceb06303ef5242894981282c274d2f5d5ac58d7dfa42912f8e4f2bf6904ec7ac7ee5daede3e40159f8174b7272abd46d5d1caa854c4e26b7297fed7e56",
    },
    Language {
        id: "cs",
        name: "Czech",
        aliases: &["cs-cz"],
        license: "GPL-3.0-or-later",
        package: "dict-cs-cz",
        version: "3.0.11",
        file: "Czech.trie.gz",
        sha512: "ba7e85b0ea5c680aa861ee7a0102137d5dd8e722229b52aca2533ee1a8ca33c8c892e0d12d13aeb32a5c94f8029d85c44c4d815d66e93caee46d19bf01bed12c",
    },
    Language {
        id: "da",
        name: "Danish",
        aliases: &["da-dk"],
        license: "LGPL-3.0",
        package: "dict-da-dk",
        version: "4.1.4",
        file: "da_DK.trie",
        sha512: "ce1fdaf6d1dd1c18d74e6d6e1ba00819f88aa1f1b3c97bd97324ceeff3f68c47eaedbe9a8e8205e8237e4dc9bf9f0c79fe78777f99ffb7e053405f943711ae83",
    },
    Language {
        id: "de",
        name: "German (Germany)",
        aliases: &["de-de"],
        license: "LGPL-3.0",
        package: "dict-de-de",
        version: "4.1.5",
        file: "de_DE.trie.gz",
        sha512: "7d21da10b06ccfacc5c04d201c0e7f801d7086a1176353d3be5e48f85ef12cccac8f259266029c49c6cc160ed001a03d43c821b7e3b38c5d866a7034147ffc15",
    },
    Language {
        id: "de-at",
        name: "German (Austria)",
        aliases: &[],
        license: "GPL-3.0-or-later",
        package: "dict-de-at",
        version: "1.2.5",
        file: "de_AT.trie.gz",
        sha512: "00ded47cd276b71cefdfc3c962d968f00c051e523720b4c3596794d6a905a187c081357083724bc48c00467376e0c6cc64e2771b90f14391be1729aaa2c99d61",
    },
    Language {
        id: "de-ch",
        name: "German (Switzerland)",
        aliases: &[],
        license: "GPL-3.0-or-later",
        package: "dict-de-ch",
        version: "1.3.5",
        file: "de_CH.trie.gz",
        sha512: "e963b1605c0c66f1efa170e71c820ece376769893c2f27b8fb20eca2b2c856e4c8af30cd3f1d550088dab8db9f22f6f61bf13db418371e3bc5b5b5854405883d",
    },
    Language {
        id: "eo",
        name: "Esperanto",
        aliases: &[],
        license: "GPL-3.0-or-later",
        package: "dict-eo",
        version: "3.0.10",
        file: "eo.trie.gz",
        sha512: "35735a5c2db204935f368a7ecee9a2f243b60f2eec08dff01f76ed8ed004b9a14aedc051e760531d432def6f1b532e74e35c7b18e4ab247fae5024c421761de4",
    },
    Language {
        id: "es",
        name: "Spanish",
        aliases: &["es-es"],
        license: "LGPL-3.0",
        package: "dict-es-es",
        version: "3.0.10",
        file: "Spanish.trie.gz",
        sha512: "2fb17f5b260b75d4881ef25be4eb2a02284c410fd484620fb16c8c1d26d85e30687fe5982151c93bdb843eef3a2cb8c04357520461d1f8f8a01c7f84f3599743",
    },
    Language {
        id: "et",
        name: "Estonian",
        aliases: &["et-ee"],
        license: "LGPL-3.0-or-later",
        package: "dict-et-ee",
        version: "3.1.8",
        file: "et_EE.trie.gz",
        sha512: "2601e99ad20e0188586aefdd15d6c4dac3db1fbb080ef289292ac651d55694455a9712f564635d53a90101889329dc39725faa2c320c2ea038ffb0ff390d5728",
    },
    Language {
        id: "eu",
        name: "Basque",
        aliases: &["eu-es"],
        license: "MIT",
        package: "dict-eu",
        version: "1.0.8",
        file: "dict/eu.trie",
        sha512: "131d3b7905eeb068ca85433263d0acbd7d4dc47759e9692e68e143f51e1071c47d0d4b9fad8e77d4a0e010e227e2f72e7224592843fc1b7e52290185d398b4bd",
    },
    Language {
        id: "fi",
        name: "Finnish",
        aliases: &["fi-fi"],
        license: "LGPL-3.0",
        package: "dict-fi-fi",
        version: "1.1.6",
        file: "dict/fi-fi.trie.gz",
        sha512: "f3361bfd938ed7e301fb27dd9f17cac221eec040738f4d92cb63617e3d3d1351482a0d67d8ca7a9bb9cbe899d1a60d25007ff0a3800814d996e3efbf3742f987",
    },
    Language {
        id: "fr",
        name: "French",
        aliases: &["fr-fr"],
        license: "MIT",
        package: "dict-fr-fr",
        version: "2.3.3",
        file: "fr-fr.trie.gz",
        sha512: "678cf01fe683f6049755a97bdc6ba8bdd2003660c216c5c0df0d4d1d7b6fdffe102af19e7953dfcd0af687ad26febd4474b872946ada8b1932e4498755ff28ce",
    },
    Language {
        id: "gl",
        name: "Galician",
        aliases: &["gl-es"],
        license: "MIT",
        package: "dict-gl-es",
        version: "1.1.5",
        file: "dict/gl_ES.trie.gz",
        sha512: "5402a5a83f019fd17c607312eb12fba928abb7943589848d80a739b7c61ed683b3ecc81fc43405f7142b5dfa6a71fff4738aa27a825853b586c1e33d79b77458",
    },
    Language {
        id: "hr",
        name: "Croatian",
        aliases: &["hr-hr"],
        license: "LGPL-3.0",
        package: "dict-hr-hr",
        version: "3.1.5",
        file: "dict/hr_HR.trie.gz",
        sha512: "c7777ecd15da2ac184fdd66380021db7e016e972c6524279a39bda7755e8283dac595a9fac708b4a736e09a51f98c5c5bf8dca395556dc58d8115052f9ff862e",
    },
    Language {
        id: "hu",
        name: "Hungarian",
        aliases: &["hu-hu"],
        license: "GPL-3.0",
        package: "dict-hu-hu",
        version: "1.1.4",
        file: "dict/hu-hu.trie.gz",
        sha512: "b5ed22860baff6b1f39b397282913159dbf080400680346d1f23b9b9de05e0c020082d6763c1a8a89a0f7e8fa44624f59e531613e3525caa4a068e4a80b60585",
    },
    Language {
        id: "id",
        name: "Indonesian",
        aliases: &["id-id"],
        license: "LGPL-3.0-only",
        package: "dict-id-id",
        version: "1.0.10",
        file: "dict/id-id.trie",
        sha512: "8e4233255ed801210e1299ca5a6c34538713c05ffa28d5b57a2d61d70bd57ed1ead88e8e43351ae6b85b30504beba9487e3094abbea9f04f6a0369d081d550be",
    },
    Language {
        id: "it",
        name: "Italian",
        aliases: &["it-it"],
        license: "GPL-3.0-or-later",
        package: "dict-it-it",
        version: "3.1.8",
        file: "dict/it-it.trie",
        sha512: "a87803568551fe5ef2cfabca5c4079af89766c691305b0763b573048f153ceffcca6ff692e3ebf4851db4fe6fd366de26ffa02505a67f51080bb5f1ab25f2976",
    },
    Language {
        id: "la",
        name: "Latin",
        aliases: &["la-va"],
        license: "GPL-3.0-or-later",
        package: "dict-la",
        version: "1.1.5",
        file: "la.trie.gz",
        sha512: "390bbada491cd8dd716b0d3becb8626aee6ccbe799eb8ddb9ab884b3f31db37a36306b94c91b13c06c168d0c8cbc3e1964f3c5eea37b6a48cb4de0431253c0c1",
    },
    Language {
        id: "lt",
        name: "Lithuanian",
        aliases: &["lt-lt"],
        license: "BSD-3-Clause",
        package: "dict-lt-lt",
        version: "4.0.9",
        file: "lt_LT.trie.gz",
        sha512: "5d413f9ec3490205e5269e038eb51b50b7c4ebb5c6c98d95e2b0667cbecbd9841f902676c26cb6163309006f93fb879dadc7ab7e2f7ad47949e9a98546896a84",
    },
    Language {
        id: "lv",
        name: "Latvian",
        aliases: &["lv-lv"],
        license: "LGPL-3.0-or-later",
        package: "dict-lv",
        version: "1.1.9",
        file: "dict/lv.trie.gz",
        sha512: "69cc860a6ceee04e79a0a864f1b9ecde43d4a62c5b6b766f1d0cb23c12118710872984263ef255ae504ed44cdcbf6904ac6971691568b9f8e2652daa9763ce9a",
    },
    Language {
        id: "nb",
        name: "Norwegian Bokmål",
        aliases: &["nb-no", "no", "no-no"],
        license: "GPL-3.0-or-later",
        package: "dict-nb-no",
        version: "3.0.1",
        file: "dict/nb-no.trie.gz",
        sha512: "ceaad4194f9ad7fd91a6d1ac0d377bd612d831e337d98c11cf5962536fad5865d9ab6c244ed5c130c4c8b0347ba3547db7f06898fd0504ecb0aee7c0372be3d4",
    },
    Language {
        id: "nl",
        name: "Dutch",
        aliases: &["nl-nl"],
        license: "MIT",
        package: "dict-nl-nl",
        version: "2.4.3",
        file: "Dutch.trie.gz",
        sha512: "7065c4972166a38d0fb3fa1d36c820f6522f8d1313a9bf3bab073cbceead83e9e82b35e26326f2595a4439e9cb98abf091f39ba6a5c5954be4fb768b1beb0d95",
    },
    Language {
        id: "nn",
        name: "Norwegian Nynorsk",
        aliases: &["nn-no"],
        license: "GPL-3.0-or-later",
        package: "dict-nn-no",
        version: "1.0.1",
        file: "dict/nn-no.trie.gz",
        sha512: "a34783ed41b083e955167cd5468a070aa9f818873ad88567c0d96ce7a3dfd22be350a1ad9b96e412d6ef7eaecd7697cd05aa26757aa61ae2fed7da9f9a72b5c2",
    },
    Language {
        id: "pl",
        name: "Polish",
        aliases: &["pl-pl"],
        license: "LGPL-3.0-or-later",
        package: "dict-pl_pl",
        version: "3.0.9",
        file: "pl_pl.trie.gz",
        sha512: "6219331eb820f2751333039281d206f2cf4a196af8206bf5e82a72f1c9d893f763ec77ee61fb280a518ceedd79290197f5e910f8ad758052ef747962f0f22063",
    },
    Language {
        id: "pt",
        name: "Portuguese (Portugal)",
        aliases: &["pt-pt"],
        license: "LGPL-3.0",
        package: "dict-pt-pt",
        version: "3.0.9",
        file: "dict/Portuguese-European.trie.gz",
        sha512: "cd6f1c50c0e0a950b7d1ffa0cd02212815f8b5697408e1a0b8fa4cc15a6bb3175c914769f4b8b298c97300b97dbd990ae1443fdec31835565a190c64c9844b55",
    },
    Language {
        id: "pt-br",
        name: "Portuguese (Brazil)",
        aliases: &[],
        license: "GPL-3.0-or-later",
        package: "dict-pt-br",
        version: "2.4.5",
        file: "pt_BR.trie.gz",
        sha512: "f3712c1ef537ba6b33b32c82db2d4e866198194800e3a9284da480e42819ee4a4c36ea723f1b000188802e100997eb4f3d906cf0d48ad1da642ef155f43e9410",
    },
    Language {
        id: "ro",
        name: "Romanian",
        aliases: &["ro-ro"],
        license: "GPL-3.0",
        package: "dict-ro-ro",
        version: "2.0.10",
        file: "dict/ro-ro.trie",
        sha512: "7ff652328bcf899457ff6606a968ed37948b223349d2679bcf2c9481dc488a0abe3b556eef6ea47904a78c71f5bd4044113eb45f48cf73956bb1d7ce5df5fc16",
    },
    Language {
        id: "sk",
        name: "Slovak",
        aliases: &["sk-sk"],
        license: "MPL-2.0",
        package: "dict-sk-sk",
        version: "1.1.9",
        file: "Slovak.trie.gz",
        sha512: "d63d0c86b3b45cd2e5d55457f83489b4af427db2f325e191f7f2cf2536ff73bfc9d4aa2580467a4f5dd08f2cf553a68d0cf3c7e627c75aea69e03113b5a8db3f",
    },
    Language {
        id: "sl",
        name: "Slovenian",
        aliases: &["sl-si"],
        license: "LGPL-3.0-or-later",
        package: "dict-sl-si",
        version: "1.0.14",
        file: "sl_si.trie.gz",
        sha512: "9d1a715df9c79ab3bf58393c3af80a87833142dcc2f09f1ad68757452cca05014b59d7eaf32a9459be84e095a0dab623de33ff9417e1c976f5795d4b8d6bc1f6",
    },
    Language {
        id: "sr-latn",
        name: "Serbian (Latin)",
        aliases: &["sr-latn-rs"],
        license: "GPL-3.0-only",
        package: "dict-sr-latn",
        version: "1.0.11",
        file: "dict/sr-latn.trie",
        sha512: "cddb114638d57091a9289adfde40a0a757c5c8b892848f5c9c9eadb66c32f58d2edeb8a784754977355eaf06c8c4234d9fff78875d079d8afa2e8b371fe611e0",
    },
    Language {
        id: "sv",
        name: "Swedish",
        aliases: &["sv-se"],
        license: "GPL-3.0-or-later",
        package: "dict-sv",
        version: "2.3.5",
        file: "Swedish.trie.gz",
        sha512: "1fde045846289bea308c757e62c55146d4c32dc73a339a8365997b975e1117f72453d8d5aaff9f1c901311bde5cad0b236513ebf7576be09be65f548ce52efa7",
    },
    Language {
        id: "tr",
        name: "Turkish",
        aliases: &["tr-tr"],
        license: "MIT",
        package: "dict-tr-tr",
        version: "3.0.9",
        file: "Turkish.trie.gz",
        sha512: "c0d887dd95c0e3fdfa5d2fbc5e85365681307bfe33f154d71a043d67215a54b081f4dc48bc9a8fe5ef0469b0af36d1f1c579f30025bcd274371410a1952c9344",
    },
    Language {
        id: "vi",
        name: "Vietnamese",
        aliases: &["vi-vn"],
        license: "MIT",
        package: "dict-vi-vn",
        version: "3.0.8",
        file: "vi.trie.gz",
        sha512: "65b96a050a6c220d66262fc6ba8a2b6b5e25ac37312a9775d7586a1d397a4c539e43e61cb3cfc7c38359a506d007298416445f374e7d38eeabc036428eb4f164",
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
    let id = if name == "en-us" { "en" } else { &name };
    if let Some((id, _)) = BUILT_IN.iter().find(|(known, _)| *known == id) {
        return Some(Known::BuiltIn(id));
    }
    LANGUAGES
        .iter()
        .find(|language| language.id == id || language.aliases.contains(&id))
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
            ("de_DE", "de"),
            ("de-CH", "de-ch"),
            ("no", "nb"),
            ("sr-Latn-RS", "sr-latn"),
        ] {
            assert_eq!(find(name).unwrap().id(), id);
        }
        assert!(find("tlh").is_none());
        let error = require("tlh").err().unwrap().to_string();
        assert!(error.contains("en, en-gb, ca, cs, da, de"));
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
