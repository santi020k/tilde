//! Word lists: the ones built into the binary, and files that a repository provides.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

use crate::tokenize::Script;
use crate::trie::Trie;

pub enum Dictionary {
    Compiled(fst::Set<Cow<'static, [u8]>>),
    /// An installed language whose words may also be written without their accents.
    Lenient(fst::Set<Cow<'static, [u8]>>),
    Trie {
        trie: Trie,
        require_accents: bool,
    },
    Words(HashSet<String>),
}

impl Dictionary {
    /// Looks up a word. `lower` is the lowercase form of `word`.
    pub fn contains(&self, word: &str, lower: &str) -> bool {
        self.lookup(word, lower, true)
    }

    /// Looks up a word spelled in full, also where accents may be left out, as a suggestion is.
    pub fn contains_in_full(&self, word: &str, lower: &str) -> bool {
        self.lookup(word, lower, false)
    }

    fn lookup(&self, word: &str, lower: &str, may_drop_accents: bool) -> bool {
        match self {
            Self::Compiled(set) | Self::Lenient(set) => {
                let lenient = may_drop_accents && matches!(self, Self::Lenient(_));
                let contains = |lower: &str| {
                    set.contains(lower)
                        || is_joined(set, lower)
                        || (lenient && contains_folded(set, lower))
                };
                contains(lower)
                    // tilde: disable-next-line
                    // Turkish writes `IŞIK` for `ışık`, and no other language here has `ı`.
                    || (word.contains('I') && contains(&normalize(&word.replace('I', "ı"))))
                    || greek_capitals_forms(word, lower)
                        .iter()
                        .any(|form| contains(form))
            }
            Self::Words(words) => {
                words.contains(lower)
                    || greek_capitals_forms(word, lower)
                        .iter()
                        .any(|form| words.contains(form))
            }
            Self::Trie {
                trie,
                require_accents,
            } => {
                trie.contains(lower)
                    || (word != lower && trie.contains(word))
                    || trie.contains(&capitalized(lower))
                    || greek_capitals_forms(word, lower)
                        .iter()
                        .any(|form| trie.contains(form))
                    // cspell usually files each word again after `~`, without case or accents.
                    || (!require_accents
                        && may_drop_accents
                        && if trie.has_unaccented() {
                            trie.contains(&format!("~{lower}"))
                        } else {
                            trie.contains_folded(lower, unaccented)
                        })
            }
        }
    }

    /// Reads a dictionary that `compile` or `compile_language` wrote.
    pub fn compiled(bytes: Vec<u8>, require_accents: bool) -> Result<Self> {
        let set = fst::Set::new(Cow::Owned(bytes))?;
        Ok(if require_accents {
            Self::Compiled(set)
        } else {
            Self::Lenient(set)
        })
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
    "go",
    "cpp",
    "dotnet",
    "php",
    "ruby",
    "sql",
    "lua",
    "dart",
    "powershell",
    "latex",
    "terraform",
    "haskell",
    "scala",
    "elixir",
    "r",
    "julia",
    "zig",
    "makefile",
);

/// The dictionaries that apply to every file, whatever its language. cspell turns on the same.
pub const ALWAYS: &[&str] = &["software", "aws", "cryptocurrencies"];

/// The built-in dictionary that has the words of a cspell dictionary, by its cspell name.
pub fn from_cspell(name: &str) -> Option<&'static str> {
    let built_in = match name {
        "softwareTerms"
        | "software-terms"
        | "software-tools"
        | "coding-compound-terms"
        | "computing-acronyms"
        | "networking-terms"
        | "web-services"
        | "companies"
        | "filetypes"
        | "public-licenses"
        | "fullstack"
        | "git"
        | "docker"
        | "k8s"
        | "markdown" => "software",
        "typescript"
        | "node"
        | "html"
        | "css"
        | "fonts"
        | "html-symbol-entities"
        | "svelte"
        | "vue" => "web",
        "golang" => "go",
        "c" | "cpp-refined" | "cpp-legacy" | "cpp-compound-words" | "cuda" => "cpp",
        "csharp" | "fsharp" => "dotnet",
        "java" => "kotlin",
        "bash" | "shellscript" => "shell",
        "data-science" | "data-science-models" | "data-science-tools" => "python",
        "rust-crates" => "rust",
        "flutter" => "dart",
        _ => return BUILT_IN.iter().copied().find(|known| *known == name),
    };
    Some(built_in)
}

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

/// The built-in dictionaries a file needs beyond its languages and the ones in `ALWAYS`, by its
/// name, like `Makefile`, or else by its extension, in any case.
pub fn for_file(name: &str) -> &'static [&'static str] {
    let name = name.to_ascii_lowercase();
    if let Some(found) = for_name(&name) {
        return found;
    }
    // A name that only starts with a dot, like `.bashrc`, has no extension.
    let extension = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension,
        _ => "",
    };
    for_extension(extension)
}

/// Files whose names, not their extensions, say what they hold.
fn for_name(name: &str) -> Option<&'static [&'static str]> {
    let found: &'static [&'static str] = match name {
        "makefile" | "gnumakefile" => &["makefile"],
        "gemfile" | "rakefile" | "podfile" | "fastfile" | "appfile" | "matchfile" | "brewfile"
        | "vagrantfile" | "guardfile" | "dangerfile" => &["ruby"],
        "go.mod" | "go.work" => &["go"],
        "cmakelists.txt" => &["cpp"],
        ".bashrc" | ".bash_profile" | ".bash_aliases" | ".zshrc" | ".zprofile" | ".zshenv"
        | ".profile" | ".envrc" | "pkgbuild" => &["shell"],
        _ => return None,
    };
    Some(found)
}

fn for_extension(extension: &str) -> &'static [&'static str] {
    match extension {
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "ets" | "json" | "jsonc"
        | "json5" | "md" | "mdx" | "markdown" | "astro" | "vue" | "svelte" | "html" | "htm"
        | "xhtml" | "yml" | "yaml" | "graphql" | "gql" | "hbs" | "handlebars" | "pug" | "jade"
        | "ejs" | "njk" | "liquid" => &["web", "npm"],
        "css" | "scss" | "sass" | "less" | "styl" | "svg" | "xml" => &["web"],
        "php" | "phtml" => &["php", "web", "npm"],
        "rs" | "toml" => &["rust"],
        "swift" => &["swift"],
        // Objective-C, and the headers that C, C++, and Objective-C share.
        "m" | "mm" | "h" => &["swift", "cpp"],
        "c" | "cc" | "cpp" | "cxx" | "c++" | "hh" | "hpp" | "hxx" | "h++" | "ipp" | "inl"
        | "tpp" | "cu" | "cuh" | "ino" => &["cpp"],
        "kt" | "kts" | "java" | "gradle" | "groovy" => &["kotlin"],
        "py" | "pyi" | "pyw" | "ipynb" => &["python"],
        "sh" | "bash" | "zsh" | "fish" | "ksh" => &["shell"],
        "go" => &["go"],
        "cs" | "csx" | "fs" | "fsi" | "fsx" | "vb" | "razor" | "cshtml" | "csproj" | "fsproj"
        | "vbproj" | "sln" => &["dotnet"],
        "rb" | "rake" | "gemspec" | "ru" => &["ruby"],
        "erb" => &["ruby", "web"],
        "sql" | "psql" | "pgsql" | "plsql" => &["sql"],
        "lua" | "luau" => &["lua"],
        "dart" => &["dart"],
        "ps1" | "psm1" | "psd1" => &["powershell"],
        "tex" | "latex" | "ltx" | "sty" | "cls" | "bib" | "dtx" | "ins" => &["latex"],
        "tf" | "tfvars" | "hcl" => &["terraform"],
        "hs" | "lhs" | "cabal" => &["haskell"],
        "scala" | "sc" | "sbt" => &["scala"],
        "ex" | "exs" | "heex" | "eex" | "leex" => &["elixir"],
        "r" | "rmd" => &["r"],
        "jl" => &["julia"],
        "zig" | "zon" => &["zig"],
        "mk" | "mak" | "make" => &["makefile"],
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

/// Whether a lowercase word joins parts that a language marks for it, like `water+` and `+stof`.
fn is_joined(set: &fst::Set<impl AsRef<[u8]>>, lower: &str) -> bool {
    /// Short parts join into almost anything, misspellings included.
    const SHORTEST: usize = 3;
    const MOST_JOINS: usize = 3;

    fn ends<D: AsRef<[u8]>>(
        fst: &fst::raw::Fst<D>,
        joined: fst::raw::CompiledAddr,
        start: fst::raw::CompiledAddr,
        rest: &[u8],
        joins: usize,
    ) -> bool {
        let mut node = fst.node(start);
        let mut letters = 0;
        for (index, byte) in rest.iter().enumerate() {
            let Some(next) = node.find_input(*byte) else {
                return false;
            };
            node = fst.node(node.transition_addr(next));
            // Only the first byte of a character counts.
            letters += usize::from(byte & 0xc0 != 0x80);
            if letters >= SHORTEST
                && joins < MOST_JOINS
                && node.find_input(b'+').is_some()
                && ends(fst, joined, joined, &rest[index + 1..], joins + 1)
            {
                return true;
            }
        }
        joins > 0 && letters >= SHORTEST && node.is_final()
    }

    let fst = set.as_fst();
    let root = fst.root();
    root.find_input(b'+').is_some_and(|plus| {
        ends(
            fst,
            root.transition_addr(plus),
            root.addr(),
            lower.as_bytes(),
            0,
        )
    })
}

/// Whether a lowercase word is in the set once accents are ignored, alone or joined from parts as
/// in `is_joined`. The set keeps one form of each word, so this follows every accented letter that
/// matches, which is cheap because a word has few.
fn contains_folded(set: &fst::Set<impl AsRef<[u8]>>, lower: &str) -> bool {
    use fst::raw::CompiledAddr;
    const SHORTEST: u8 = 3;
    const MOST_JOINS: u8 = 3;

    let fst = set.as_fst();
    let root = fst.root();
    let joined = root.find_input(b'+').map(|plus| root.transition_addr(plus));
    // Where the word may stand in the set: a node, the joins so far, and the letters since then.
    let mut states: Vec<(CompiledAddr, u8, u8)> = vec![(root.addr(), 0, 0)];
    for character in lower.chars() {
        let mut next = Vec::new();
        for &(address, joins, letters) in &states {
            let node = fst.node(address);
            each_letter(fst, address, character, &mut |found| {
                next.push((found, joins, letters.saturating_add(1)));
            });
            let ends_a_part = node
                .find_input(b'+')
                .is_some_and(|plus| fst.node(node.transition_addr(plus)).is_final());
            let joined =
                joined.filter(|_| letters >= SHORTEST && joins < MOST_JOINS && ends_a_part);
            if let Some(joined) = joined {
                each_letter(fst, joined, character, &mut |found| {
                    next.push((found, joins + 1, 1));
                });
            }
        }
        next.sort_unstable();
        next.dedup();
        if next.is_empty() {
            return false;
        }
        states = next;
    }
    states.iter().any(|&(address, joins, letters)| {
        fst.node(address).is_final() && (joins == 0 || letters >= SHORTEST)
    })
}

/// Follows each letter out of a node that is `character` or `character` with an accent.
fn each_letter<D: AsRef<[u8]>>(
    fst: &fst::raw::Fst<D>,
    address: fst::raw::CompiledAddr,
    character: char,
    found: &mut impl FnMut(fst::raw::CompiledAddr),
) {
    fn follow<D: AsRef<[u8]>>(
        fst: &fst::raw::Fst<D>,
        address: fst::raw::CompiledAddr,
        bytes: &mut [u8; 4],
        length: usize,
        character: char,
        found: &mut impl FnMut(fst::raw::CompiledAddr),
    ) {
        let width = match bytes[0] {
            0..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            _ => 4,
        };
        if length == width {
            let letter = std::str::from_utf8(&bytes[..width])
                .ok()
                .and_then(|letter| letter.chars().next());
            if letter.is_some_and(|letter| letter == character || unaccented(letter) == character) {
                found(address);
            }
            return;
        }
        for transition in fst.node(address).transitions() {
            bytes[length] = transition.inp;
            follow(fst, transition.addr, bytes, length + 1, character, found);
        }
    }

    for transition in fst.node(address).transitions() {
        // Letters with accents are all wider than a byte, and `+` joins parts.
        if transition.inp == b'+' || (transition.inp < 0x80 && transition.inp != character as u8) {
            continue;
        }
        let mut bytes = [transition.inp, 0, 0, 0];
        follow(fst, transition.addr, &mut bytes, 1, character, found);
    }
}

/// Compiles the word list of an installed language. Words may still be looked up without their
/// accents, so one set serves both ways.
pub fn compile_language(list: &[u8]) -> Result<Vec<u8>> {
    let trie = Trie::parse(&decode(list.to_vec())?)?;
    // Whole words that need no change arrive sorted, and go straight into the set.
    let mut sorted = fst::SetBuilder::memory();
    let mut last = Vec::new();
    let mut others = Batches::default();
    let mut capitals = Vec::new();
    // The checker accepts `arc-en-ciel` and `dell'acqua` by their parts. Listing the parts covers
    // `lorsqu`, and spares the list every noun after every article.
    let is_separator = |c: char| c == '\'' || !is_word_character(c);
    let mut failure = None;
    trie.for_each_part(&is_separator, &mut |part, is_word| {
        if is_word && is_greek_capitals(part) {
            capitals.push(normalize(part));
            return;
        }
        let is_normal = part.chars().all(|character| {
            let mut lower = character.to_lowercase();
            lower.next() == Some(character) && lower.next().is_none()
        });
        if is_word && is_normal && part.as_bytes() > last.as_slice() {
            if let Err(error) = sorted.insert(part) {
                failure.get_or_insert(error);
            }
            last.clear();
            last.extend_from_slice(part.as_bytes());
        } else {
            others.push(normalize(part));
        }
    });
    if let Some(error) = failure {
        return Err(error.into());
    }
    others.sets.push(fst::Set::new(sorted.into_inner()?)?);
    let words = fst::Set::new(others.finish()?)?;
    // Lowercased, `ΚΑΛΗΜΕΡΑ` would let `καλημερα` pass for `καλημέρα`. Lookups in capitals try the
    // accent on each vowel instead, so only capitals that stand for no word, like acronyms, stay.
    capitals.retain(|word| !accented_forms(word).iter().any(|form| words.contains(form)));
    if capitals.is_empty() {
        return Ok(words.into_fst().into_inner());
    }
    Batches {
        words: capitals,
        sets: vec![words],
    }
    .finish()
}

/// Whether a word is Greek in capitals, which leave out the accents of lowercase.
fn is_greek_capitals(word: &str) -> bool {
    word.chars()
        .any(|character| Script::of(character) == Some(Script::Greek))
        && !word.chars().any(char::is_lowercase)
}

/// The lowercase words that a word in Greek capitals may be, beyond `lower` itself. Capitals leave
/// out the acute accent but keep the diaeresis, so `ΜΑΪΟΥ` is `μαΐου`, and `ΜΑΙΟΥ` is not.
pub fn greek_capitals_forms(word: &str, lower: &str) -> Vec<String> {
    if is_greek_capitals(word) {
        accented_forms(lower)
    } else {
        Vec::new()
    }
}

/// `lower` with an acute accent on one of its vowels, in each place. A Greek word has one at most.
fn accented_forms(lower: &str) -> Vec<String> {
    let letters: Vec<char> = lower.chars().collect();
    letters
        .iter()
        .enumerate()
        .filter_map(|(index, letter)| {
            let accented = match letter {
                'α' => 'ά',
                'ε' => 'έ',
                'η' => 'ή',
                'ι' => 'ί',
                'ο' => 'ό',
                'υ' => 'ύ',
                'ω' => 'ώ',
                'ϊ' => 'ΐ',
                'ϋ' => 'ΰ',
                _ => return None,
            };
            let mut form = letters.clone();
            form[index] = accented;
            Some(form.into_iter().collect())
        })
        .collect()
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
    if word.is_ascii() {
        return word.to_ascii_lowercase();
    }
    // The lowercase of `İ` would otherwise keep its dot as a separate mark.
    let word = word
        .replace(['’', 'ʼ'], "'")
        .replace('İ', "i")
        .to_lowercase();
    if is_nfc_quick(word.chars()) == IsNormalized::Yes {
        word
    } else {
        without_stress(word.nfc())
    }
}

/// Drops the marks of stress over Cyrillic vowels, as in `за\u{301}мок`, which help a reader but
/// are no part of the spelling. A mark that makes a letter of its own, like the one in `й`, is
/// composed with its letter already.
fn without_stress(characters: impl Iterator<Item = char>) -> String {
    let mut previous = None;
    characters
        .filter(|&character| {
            let is_stress = matches!(character, '\u{300}' | '\u{301}')
                && previous.and_then(Script::of) == Some(Script::Cyrillic);
            if !is_stress {
                previous = Some(character);
            }
            !is_stress
        })
        .collect()
}

/// Lowercases a letter and drops its accent.
pub fn unaccented(character: char) -> char {
    let lower = character.to_lowercase().next().unwrap_or(character);
    match lower {
        // Unicode does not treat these as a letter with an accent.
        'đ' => 'd',
        'ı' => 'i',
        'ł' => 'l',
        'ø' => 'o',
        // Cyrillic counts these as letters of their own, never written without their marks.
        'й' | 'ї' | 'ў' | 'ѓ' | 'ќ' => lower,
        other => other.nfd().next().unwrap_or(other),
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
    fn a_file_gets_the_dictionaries_of_its_name_or_extension() {
        assert_eq!(for_file("main.go"), ["go"]);
        assert_eq!(for_file("analysis.R"), ["r"]);
        assert_eq!(for_file("query.SQL"), ["sql"]);
        assert_eq!(for_file("Makefile"), ["makefile"]);
        assert_eq!(for_file("Gemfile"), ["ruby"]);
        assert_eq!(for_file("go.mod"), ["go"]);
        assert_eq!(for_file(".zshrc"), ["shell"]);
        assert_eq!(for_file("view.h"), ["swift", "cpp"]);
        assert_eq!(for_file("index.php"), ["php", "web", "npm"]);
        assert_eq!(for_file("page.ets"), ["web", "npm"]);
        assert!(for_file(".gitignore").is_empty());
        assert!(for_file("notes.txt").is_empty());
        // Every name it gives is built in.
        for name in [
            "a.ts", "a.cs", "a.dart", "a.tex", "a.tf", "a.ex", "a.jl", "a.zig", "a.mk",
        ] {
            assert!(for_file(name).iter().all(|found| BUILT_IN.contains(found)));
        }
    }

    #[test]
    fn cspell_dictionaries_become_the_built_in_ones_with_their_words() {
        assert_eq!(from_cspell("golang"), Some("go"));
        assert_eq!(from_cspell("typescript"), Some("web"));
        assert_eq!(from_cspell("csharp"), Some("dotnet"));
        assert_eq!(from_cspell("java"), Some("kotlin"));
        assert_eq!(from_cspell("softwareTerms"), Some("software"));
        assert_eq!(from_cspell("python"), Some("python"));
        assert_eq!(from_cspell("en-common-misspellings"), None);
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

    // tilde: disable
    fn language(words: &[&str]) -> [Dictionary; 2] {
        let bytes = compile_language(crate::trie::encode(words).as_bytes()).unwrap();
        [true, false]
            .map(|require_accents| Dictionary::compiled(bytes.clone(), require_accents).unwrap())
    }

    #[test]
    fn joins_the_parts_that_a_language_marks() {
        let [strict, unaccented] = language(&["fluß+", "+stof", "+stof+", "+fen", "ab+", "+cd"]);
        let contains = |word: &str| strict.contains(word, word);
        for joined in ["flußstof", "flußfen", "flußstoffen"] {
            assert!(contains(joined), "{joined}");
        }
        // Parts are not words of their own, keep their places, and have three letters or more.
        for other in ["fluß", "stof", "fenfluß", "flußsto", "abstof", "flußcd"] {
            assert!(!contains(other), "{other}");
        }
        assert!(unaccented.contains("flußstof", "flußstof"));
        assert!(!unaccented.contains("flussstof", "flussstof"));
        assert!(!unaccented.contains("flußst", "flußst"));
    }

    #[test]
    fn accents_may_be_left_out_of_lenient_languages() {
        let [strict, lenient] = language(&["código", "Árbol", "über+", "+größe", "naïve", "ab'çd"]);
        for word in ["codigo", "arbol", "ubergroße", "naive", "cd", "çd"] {
            assert!(lenient.contains(word, word), "{word}");
        }
        for word in ["codigo", "arbol", "ubergroße", "naive"] {
            assert!(!strict.contains(word, word), "{word}");
        }
        for word in ["cadigo", "codig", "codigos", "über", "groß", "abcd"] {
            assert!(!lenient.contains(word, word), "{word}");
        }
        // A letter with an accent never stands for a different one.
        assert!(!lenient.contains("cödigo", "cödigo"));
    }

    #[test]
    fn matches_turkish_capitals() {
        let [strict, unaccented] = language(&["ışık", "İzmir"]);
        for word in ["IŞIK", "Işık", "ışık", "İzmir", "İZMİR"] {
            assert!(strict.contains(word, &normalize(word)), "{word}");
        }
        assert!(!strict.contains("isik", "isik"));
        assert!(unaccented.contains("isik", "isik"));
    }

    #[test]
    fn drops_the_accents_of_every_language() {
        let plain: String = "čšžćđřěůťďňąęłńśźżåøőűășțėįųūēģķļņğış"
            .chars()
            .map(unaccented)
            .collect();
        assert_eq!(plain, "cszcdreutdnaelnszzaoouasteiuuegklngis");
    }

    #[test]
    fn greek_capitals_leave_out_accents() {
        let [strict, _] = language(&["καλημέρα", "ΚΑΛΗΜΕΡΑ", "ΗΠΑ", "πρωτεΐνη", "ΠΡΩΤΕΪΝΗ"]);
        let contains = |word: &str| strict.contains(word, &normalize(word));
        for word in ["ΚΑΛΗΜΕΡΑ", "Καλημέρα", "καλημέρα", "ΗΠΑ", "ΠΡΩΤΕΪΝΗ"]
        {
            assert!(contains(word), "{word}");
        }
        // The list files `ΚΑΛΗΜΕΡΑ` and `ΠΡΩΤΕΪΝΗ`, which would otherwise let lowercase leave the
        // accent out.
        for word in ["καλημερα", "Καλημερα", "ΚΑΛΗΜΕΠΑ", "πρωτεινη", "πρωτεϊνη"]
        {
            assert!(!contains(word), "{word}");
        }

        // Capitals keep the diaeresis under an accent, in every kind of dictionary.
        let [strict, _] = language(&["μαΐου", "ευρωπαϊκός"]);
        let list = load("μαΐου\nευρωπαϊκός\n", true);
        for dictionary in [&strict, &list] {
            let contains = |word: &str| dictionary.contains(word, &normalize(word));
            for word in ["ΜΑΪΟΥ", "ΕΥΡΩΠΑΪΚΟΣ", "Μαΐου"] {
                assert!(contains(word), "{word}");
            }
            for word in ["ΜΑΙΟΥ", "ΕΥΡΩΠΑΙΚΟΣ", "μαϊου", "μαιου"] {
                assert!(!contains(word), "{word}");
            }
        }
    }

    #[test]
    fn cyrillic_keeps_its_own_letters_and_drops_stress() {
        let [strict, lenient] = language(&["ещё", "край", "замок"]);
        assert_eq!(normalize("За\u{301}мок"), "замок");
        assert_eq!(normalize("ПʼЯТЬ"), "п'ять");
        // A grave accent over `е` makes the Bulgarian letter `ѐ`.
        assert_eq!(normalize("е\u{300}"), "ѐ");
        assert!(strict.contains("За\u{301}мок", &normalize("За\u{301}мок")));
        assert!(!strict.contains("еще", "еще"));
        assert!(lenient.contains("еще", "еще"));
        // `й` is a letter of its own rather than `и` with an accent.
        assert!(!lenient.contains("краи", "краи"));
        let plain: String = "ёйїўѓќѐѝάέήίόύώϊΐΰ".chars().map(unaccented).collect();
        assert_eq!(plain, "ейїўѓќеиαεηιουωιιυ");
    }

    // tilde: enable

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
