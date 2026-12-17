//! Word lists: the ones built into the binary, and files that a repository provides.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::trie::Trie;

pub enum Dictionary {
    Compiled(fst::Set<Cow<'static, [u8]>>),
    Trie { trie: Trie, require_accents: bool },
    Words(HashSet<String>),
}

impl Dictionary {
    /// Looks up a word. `lower` is the lowercase form of `word`.
    pub fn contains(&self, word: &str, lower: &str) -> bool {
        match self {
            Self::Compiled(set) => set.contains(lower),
            Self::Words(words) => words.contains(lower),
            Self::Trie {
                trie,
                require_accents,
            } => {
                trie.contains(lower)
                    || (word != lower && trie.contains(word))
                    || trie.contains(&capitalized(lower))
                    // cspell usually files each word again after `~`, without case or accents.
                    || (!require_accents
                        && if trie.has_unaccented() {
                            trie.contains(&format!("~{lower}"))
                        } else {
                            trie.contains_folded(lower, unaccented)
                        })
            }
        }
    }

    /// Reads a dictionary that `compile` or `compile_language` wrote.
    pub fn compiled(bytes: Vec<u8>) -> Result<Self> {
        Ok(Self::Compiled(fst::Set::new(Cow::Owned(bytes))?))
    }

    /// Without `require_accents`, `codigo` is accepted where the dictionary has `código`.
    pub fn load(path: &Path, require_accents: bool) -> Result<Self> {
        let text = read_text(path)?;
        if Trie::is_trie(&text) {
            let trie =
                Trie::parse(&text).with_context(|| format!("could not read {}", path.display()))?;
            return Ok(Self::Trie {
                trie,
                require_accents,
            });
        }
        let mut words: HashSet<String> = word_list(&text).collect();
        if !require_accents {
            let without_accents: Vec<String> = words
                .iter()
                .map(|word| word.chars().map(unaccented).collect())
                .collect();
            words.extend(without_accents);
        }
        Ok(Self::Words(words))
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
    "en",
    "en-gb",
    "software",
    "aws",
    "cryptocurrencies",
    "web",
    "npm",
    "rust",
    "swift",
    "kotlin",
    "python",
    "shell",
);

/// The dictionaries that apply to every file, whatever its language. cspell turns on the same.
pub const ALWAYS: &[&str] = &["software", "aws", "cryptocurrencies"];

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
    Ok(Dictionary::Compiled(fst::Set::new(Cow::Borrowed(bytes))?))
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

/// Compiles the word list of an installed language, with its accents required and without.
pub fn compile_language(list: &[u8]) -> Result<[Vec<u8>; 2]> {
    let trie = Trie::parse(&decode(list.to_vec())?)?;
    let mut strict = Batches::default();
    let mut without_accents = Batches::default();
    trie.for_each_word(&mut |word| {
        // `~` marks a form without case or accents, `!` a forbidden word, and `+` a word part.
        if word.starts_with(['~', '!']) || word.contains(['+', '*']) {
            return;
        }
        // The checker accepts `arc-en-ciel` and `dell'acqua` by their parts. Listing the parts
        // covers `lorsqu`, and spares the list every noun after every article.
        for part in word.split(|c: char| c == '\'' || !is_word_character(c)) {
            if part.is_empty() {
                continue;
            }
            let part = normalize(part);
            if !part.is_ascii() {
                without_accents.push(part.chars().map(unaccented).collect());
            }
            strict.push(part);
        }
    });
    let strict = strict.finish()?;
    without_accents.sets.push(fst::Set::new(strict.clone())?);
    Ok([strict, without_accents.finish()?])
}

/// Sorts words into a set. Some lists expand to over a hundred million words, so full batches are
/// compressed, and merged at the end without holding every word at once.
#[derive(Default)]
struct Batches {
    words: Vec<String>,
    sets: Vec<fst::Set<Vec<u8>>>,
}

impl Batches {
    const SIZE: usize = 1 << 20;

    fn push(&mut self, word: String) {
        self.words.push(word);
        if self.words.len() == Self::SIZE {
            self.compress();
        }
    }

    fn compress(&mut self) {
        self.words.sort_unstable();
        self.words.dedup();
        let set = fst::Set::from_iter(self.words.drain(..)).expect("the words are sorted");
        self.sets.push(set);
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        self.compress();
        let mut merged = fst::SetBuilder::memory();
        merged.extend_stream(self.sets.iter().collect::<fst::set::OpBuilder>().union())?;
        Ok(merged.into_inner()?)
    }
}

/// The form that every lookup uses: lowercase, with a straight apostrophe, and with each accent
/// joined to its letter, so that `Ángela` typed as `A` and a combining accent matches `ángela`.
pub fn normalize(word: &str) -> String {
    let word = word.replace('’', "'").to_lowercase();
    if word.is_ascii() || is_nfc_quick(word.chars()) == IsNormalized::Yes {
        word
    } else {
        word.nfc().collect()
    }
}

/// Lowercases a letter and drops its accent, for Western European languages.
pub fn unaccented(character: char) -> char {
    let lower = character.to_lowercase().next().unwrap_or(character);
    match lower {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// The middle dot joins the letters of Catalan words like `col·lecció`.
pub fn is_word_character(character: char) -> bool {
    character.is_alphabetic() || matches!(character, '\'' | '·')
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

/// The cspell package a missing dictionary belongs to, like `@cspell/dict-es-es`.
pub fn cspell_package(path: &Path) -> Option<String> {
    let names: Vec<_> = path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .collect();
    let scope = names.iter().rposition(|name| *name == "@cspell")?;
    Some(format!("@cspell/{}", names.get(scope + 1)?))
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| match cspell_package(path) {
        Some(package) if !path.exists() => format!(
            "could not read {}; install `{package}` with your package manager",
            path.display()
        ),
        _ => format!("could not read {}", path.display()),
    })?;
    decode(bytes).with_context(|| format!("could not read {}", path.display()))
}

/// Text that may be gzipped.
fn decode(bytes: Vec<u8>) -> Result<String> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return String::from_utf8(bytes).context("it is not UTF-8");
    }
    let mut text = String::new();
    flate2::read::MultiGzDecoder::new(bytes.as_slice())
        .read_to_string(&mut text)
        .context("it could not be decompressed")?;
    Ok(text)
}

fn capitalized(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str, require_accents: bool) -> Dictionary {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("words");
        std::fs::write(&path, text).unwrap();
        Dictionary::load(&path, require_accents).unwrap()
    }

    #[test]
    fn accents_are_required_unless_the_dictionary_says_otherwise() {
        for text in [
            "código\n",
            "TrieXv3\nbase=10\n__DATA__\ncódigo$<<<<<~codigo$",
            // Built without the unaccented forms.
            "TrieXv3\nbase=10\n__DATA__\ncódigo$",
        ] {
            let strict = load(text, true);
            assert!(strict.contains("código", "código"));
            assert!(!strict.contains("codigo", "codigo"));
            let lenient = load(text, false);
            assert!(lenient.contains("Codigo", "codigo"));
            assert!(lenient.contains("código", "código"));
            assert!(!lenient.contains("cadigo", "cadigo"));
        }
    }

    #[test]
    fn optional_accents_keep_every_strict_match() {
        for word in ["aujourd’hui", "cafe\u{301}"] {
            let trie = format!("TrieXv3\nbase=10\n__DATA__\n{word}$");
            assert!(load(&trie, true).contains(word, word));
            assert!(load(&trie, false).contains(word, word));
        }
        // A malformed trie may loop, and a lookup in it still ends.
        let cyclic = load("TrieXv3\nbase=10\n__DATA__\nab#1;", false);
        assert!(!cyclic.contains("abab", "abab"));
    }

    #[test]
    fn a_missing_cspell_dictionary_names_its_package() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp
            .path()
            .join("node_modules/@cspell/dict-es-es/Spanish.trie.gz");
        assert_eq!(cspell_package(&path).unwrap(), "@cspell/dict-es-es");
        let error = Dictionary::load(&path, true).err().unwrap();
        assert!(format!("{error:#}").contains("install `@cspell/dict-es-es`"));
        assert_eq!(cspell_package(Path::new("words/es.txt")), None);
    }
}
