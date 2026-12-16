//! Word lists: the ones built into the binary, and files that a repository provides.

use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};

use crate::trie::Trie;

pub enum Dictionary {
    BuiltIn(fst::Set<&'static [u8]>),
    Trie(Trie),
    Words(HashSet<String>),
}

impl Dictionary {
    /// Looks up a word. `lower` is the lowercase form of `word`.
    pub fn contains(&self, word: &str, lower: &str) -> bool {
        match self {
            Self::BuiltIn(set) => set.contains(lower),
            Self::Words(words) => words.contains(lower),
            Self::Trie(trie) => {
                trie.contains(lower)
                    || (word != lower && trie.contains(word))
                    || trie.contains(&capitalized(lower))
            }
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = read_text(path)?;
        if Trie::is_trie(&text) {
            let trie =
                Trie::parse(&text).with_context(|| format!("could not read {}", path.display()))?;
            return Ok(Self::Trie(trie));
        }
        Ok(Self::Words(word_list(&text).collect()))
    }
}

macro_rules! built_in {
    ($($name:literal),+ $(,)?) => {
        pub const BUILT_IN: &[&str] = &[$($name),+];

        fn built_in_bytes(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../dictionaries/", $name, ".fst"))),)+
                _ => None,
            }
        }
    };
}

built_in!(
    "en", "en-gb", "software", "web", "npm", "rust", "swift", "kotlin", "python", "shell",
);

/// Words that may be written together, like `page` and `error` in `pageerror`.
static COMPOUNDS: LazyLock<fst::Set<&'static [u8]>> = LazyLock::new(|| {
    fst::Set::new(include_bytes!("../dictionaries/compounds.fst").as_slice())
        .expect("valid embedded dictionary")
});

/// Whether a lowercase word is made entirely of joinable words.
pub fn is_compound(lower: &str) -> bool {
    if COMPOUNDS.contains(lower) {
        return true;
    }
    lower
        .char_indices()
        .skip(2)
        .any(|(index, _)| COMPOUNDS.contains(&lower[..index]) && is_compound(&lower[index..]))
}

pub fn built_in(name: &str) -> Result<Dictionary> {
    let Some(bytes) = built_in_bytes(name) else {
        bail!(
            "unknown dictionary `{name}`; the built-in dictionaries are {}",
            BUILT_IN.join(", ")
        );
    };
    Ok(Dictionary::BuiltIn(fst::Set::new(bytes)?))
}

/// The built-in dictionaries a file needs beyond its languages and `software`.
pub fn for_extension(extension: &str) -> &'static [&'static str] {
    match extension {
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "json" | "jsonc"
        | "json5" | "md" | "mdx" | "astro" | "vue" | "svelte" | "html" | "yml" | "yaml" => {
            &["web", "npm"]
        }
        "css" | "scss" | "less" | "svg" | "xml" => &["web"],
        "rs" | "toml" => &["rust"],
        "swift" | "m" | "mm" | "h" => &["swift"],
        "kt" | "kts" | "java" | "gradle" => &["kotlin"],
        "py" | "pyi" => &["python"],
        "sh" | "bash" | "zsh" | "fish" => &["shell"],
        _ => &[],
    }
}

/// Compiles word lists and tries into the format the binary embeds.
pub fn compile(
    inputs: &[impl AsRef<Path>],
    keep_unaccented: bool,
    only_compounds: bool,
) -> Result<Vec<u8>> {
    let mut words = BTreeSet::new();
    for input in inputs {
        let text = read_text(input.as_ref())?;
        if only_compounds {
            // cspell marks a word that may join others with `*` or `+`.
            let joins = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with('#') && line.contains(['*', '+']));
            words.extend(joins.flat_map(word_list));
        } else if Trie::is_trie(&text) {
            let trie = Trie::parse(&text)
                .with_context(|| format!("could not read {}", input.as_ref().display()))?;
            trie.for_each_word(&mut |word| {
                // `~` marks a form without case or accents, `!` a forbidden word.
                let word = match word.strip_prefix('~') {
                    Some(word) if keep_unaccented => word,
                    Some(_) => return,
                    None => word,
                };
                if word.chars().all(is_word_character) {
                    words.insert(normalize(word));
                }
            });
        } else {
            words.extend(word_list(&text));
        }
    }
    words.remove("");
    Ok(fst::Set::from_iter(words)?.into_fst().into_inner())
}

pub fn normalize(word: &str) -> String {
    word.replace('’', "'").to_lowercase()
}

fn is_word_character(character: char) -> bool {
    character.is_alphabetic() || character == '\''
}

/// Reads one entry per line. `#` starts a comment and `!` a word to leave out.
fn word_list(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty() && !line.starts_with('!'))
        .flat_map(|line| line.split(|character: char| !is_word_character(character)))
        .flat_map(|word| {
            // A camel-case entry also teaches its parts, which is how code is checked.
            std::iter::once(word).chain(crate::tokenize::camel_parts(word).map(|(_, part)| part))
        })
        .map(|word| normalize(word.trim_matches('\'')))
        .filter(|word| !word.is_empty())
}

fn read_text(path: &Path) -> Result<String> {
    let bytes =
        std::fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return String::from_utf8(bytes)
            .with_context(|| format!("{} is not UTF-8", path.display()));
    }
    let mut text = String::new();
    flate2::read::MultiGzDecoder::new(bytes.as_slice())
        .read_to_string(&mut text)
        .with_context(|| format!("could not decompress {}", path.display()))?;
    Ok(text)
}

fn capitalized(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}
