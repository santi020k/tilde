//! Splits text into the words that get checked.

/// A run of letters, with its byte offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word<'a> {
    pub offset: usize,
    pub text: &'a str,
}

/// A combining accent, like the one in `e\u{301}`.
pub fn is_mark(character: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&character)
}

fn is_letter(character: char) -> bool {
    character.is_ascii_alphabetic()
        || (!character.is_ascii()
            && (character.is_alphabetic() || is_mark(character))
            && !matches!(character, 'ª' | 'º' | 'µ'))
}

/// A writing system that a language may use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Script {
    Latin,
    Cyrillic,
    Greek,
}

impl Script {
    /// The script of a letter or of the punctuation inside a word, if tilde knows it.
    pub fn of(character: char) -> Option<Self> {
        match character {
            '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' | '’' => Some(Self::Latin),
            // Ukrainian writes its apostrophe as a letter, as in `пʼять`.
            '\u{400}'..='\u{52f}' | 'ʼ' => Some(Self::Cyrillic),
            // The second range holds ancient Greek, with its breathings and accents.
            '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}' => Some(Self::Greek),
            _ => None,
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The scripts whose words a file checks. Latin is always one of them; another script needs a
/// language written in it, so that a project in English does not fail on a quote in Russian.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scripts(u8);

impl Scripts {
    pub const LATIN: Self = Self(Script::Latin.bit());

    pub const fn with(self, script: Script) -> Self {
        Self(self.0 | script.bit())
    }

    /// Whether a character may stand in a checked word. An accent takes the script of its letter.
    fn admit(self, character: char) -> bool {
        is_mark(character) || Script::of(character).is_some_and(|script| self.0 & script.bit() != 0)
    }
}

/// Finds runs of letters, keeping apostrophes and Catalan middle dots inside a word. A run with a
/// letter outside `scripts` is skipped, because no dictionary of the file covers it.
pub fn words(text: &str, scripts: Scripts) -> impl Iterator<Item = Word<'_>> {
    let mut position = 0;
    std::iter::from_fn(move || {
        loop {
            let start = position + text[position..].find(is_letter)?;
            let mut end = start;
            let mut admitted = true;
            let mut previous = None;
            let mut characters = text[start..].char_indices().peekable();
            while let Some((index, character)) = characters.next() {
                let next = characters.peek().map(|(_, next)| *next);
                let joins = match character {
                    '\'' | '’' => next.is_some_and(is_letter),
                    '·' => [previous, next]
                        .iter()
                        .all(|side| matches!(side, Some('l' | 'L'))),
                    _ => false,
                };
                previous = Some(character);
                if !is_letter(character) && !joins {
                    break;
                }
                admitted &= scripts.admit(character);
                end = start + index + character.len_utf8();
            }
            position = end;
            if admitted {
                return Some(Word {
                    offset: start,
                    text: &text[start..end],
                });
            }
        }
    })
}

/// Splits `parseHTMLNode` into `parse`, `HTML`, and `Node`.
pub fn camel_parts(word: &str) -> impl Iterator<Item = (usize, &str)> {
    split_camel(word, false)
}

/// Splits like `camel_parts`, but keeps a run of capitals whole: `FFprobe` is `FF` and `probe`,
/// and `WIDTHxHEIGHT` is `WIDTH`, `x`, and `HEIGHT`. A word that fails one way may pass the other.
pub fn capital_runs(word: &str) -> impl Iterator<Item = (usize, &str)> {
    split_camel(word, true)
}

fn split_camel(word: &str, keep_capitals: bool) -> impl Iterator<Item = (usize, &str)> {
    let mut start = 0;
    let mut finished = word.is_empty();
    std::iter::from_fn(move || {
        if finished {
            return None;
        }
        let rest = &word[start..];
        let mut previous: Option<char> = None;
        let mut before_previous: Option<char> = None;
        let mut characters = rest.char_indices().peekable();
        while let Some((index, character)) = characters.next() {
            if let Some(previous) = previous {
                let next_is_lower = characters
                    .peek()
                    .is_some_and(|(_, next)| next.is_lowercase());
                let splits = if keep_capitals {
                    (character.is_uppercase() && previous.is_lowercase())
                        || (character.is_lowercase()
                            && previous.is_uppercase()
                            && before_previous.is_some_and(char::is_uppercase))
                } else {
                    character.is_uppercase()
                        && (previous.is_lowercase() || (previous.is_uppercase() && next_is_lower))
                };
                if splits {
                    let part = (start, &rest[..index]);
                    start += index;
                    return Some(part);
                }
            }
            if !is_mark(character) {
                before_previous = previous;
                previous = Some(character);
            }
        }
        finished = true;
        Some((start, rest))
    })
}

/// Six or more letters in alphabetical order, like the `abcdef` of a character set. No word
/// has them, so the run is a list of letters rather than a misspelling.
pub fn has_alphabet_run(word: &str) -> bool {
    let mut run = 1;
    let mut previous: Option<u8> = None;
    for byte in word.bytes().map(|byte| byte.to_ascii_lowercase()) {
        run = match previous {
            Some(previous) if byte.is_ascii_lowercase() && previous + 1 == byte => run + 1,
            _ => 1,
        };
        if run >= 6 {
            return true;
        }
        previous = Some(byte);
    }
    false
}

/// The acronym in an inflected one: `URL` for `URLs`, `PR` for `PRed`.
pub fn acronym_stem(word: &str) -> Option<&str> {
    let split = word.find(|character: char| !character.is_uppercase())?;
    let suffix = word[split..].trim_start_matches(['\'', '’']);
    (word[..split].chars().nth(1).is_some()
        && matches!(
            suffix,
            "s" | "es" | "ed" | "d" | "ing" | "ize" | "ized" | "th"
        ))
    .then_some(&word[..split])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(word: &str) -> Vec<&str> {
        camel_parts(word).map(|(_, part)| part).collect()
    }

    #[test]
    fn finds_words_with_offsets() {
        let found: Vec<_> = words("let año_2 = don't;", Scripts::LATIN)
            .map(|word| (word.offset, word.text))
            .collect();
        assert_eq!(found, [(0, "let"), (4, "año"), (13, "don't")]);
    }

    #[test]
    fn leaves_quotes_outside_words_and_skips_other_scripts() {
        let found: Vec<_> = words("'quoted' العربية 日本 end'", Scripts::LATIN)
            .map(|word| word.text)
            .collect();
        assert_eq!(found, ["quoted", "end"]);
    }

    #[test]
    fn keeps_the_catalan_middle_dot_between_two_ls() {
        let found: Vec<_> = words("col·lecció un·dos a·l", Scripts::LATIN)
            .map(|word| word.text)
            .collect();
        assert_eq!(found, ["col·lecció", "un", "dos", "a", "l"]);
    }

    #[test]
    fn checks_another_script_only_where_a_language_needs_it() {
        let text = "Мой пʼять за\u{301}мок, Καλημέρα ΟΔΟΣ, Москвa and 日本 code";
        let found = |scripts| {
            words(text, scripts)
                .map(|word| word.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(found(Scripts::LATIN), ["and", "code"]);
        // A Latin letter among Cyrillic ones is a typo, so the word stays whole.
        assert_eq!(
            found(Scripts::LATIN.with(Script::Cyrillic)),
            ["Мой", "пʼять", "за\u{301}мок", "Москвa", "and", "code"]
        );
        assert_eq!(
            found(Scripts::LATIN.with(Script::Greek)),
            ["Καλημέρα", "ΟΔΟΣ", "and", "code"]
        );
    }

    #[test]
    fn splits_camel_case_and_acronyms() {
        assert_eq!(parts("parseHTMLNode"), ["parse", "HTML", "Node"]);
        assert_eq!(parts("getUserName"), ["get", "User", "Name"]);
        assert_eq!(parts("plain"), ["plain"]);
        assert_eq!(parts("HTML"), ["HTML"]);
        assert_eq!(parts("añoÚltimo"), ["año", "Último"]);
        assert_eq!(parts("получитьИмяURL"), ["получить", "Имя", "URL"]);
        assert_eq!(parts("αρχείοΡυθμίσεων"), ["αρχείο", "Ρυθμίσεων"]);
        assert!(parts("").is_empty());
    }

    #[test]
    fn keeps_runs_of_capitals_whole_on_request() {
        let runs = |word| capital_runs(word).map(|(_, part)| part).collect::<Vec<_>>();
        assert_eq!(runs("FFprobe"), ["FF", "probe"]);
        assert_eq!(runs("WIDTHxHEIGHT"), ["WIDTH", "x", "HEIGHT"]);
        assert_eq!(runs("JLkotlin"), ["JL", "kotlin"]);
        assert_eq!(runs("getUserName"), ["get", "User", "Name"]);
        assert_eq!(runs("HTML"), ["HTML"]);
        assert_eq!(
            capital_runs("WIDTHxHEIGHT")
                .map(|(offset, _)| offset)
                .collect::<Vec<_>>(),
            [0, 5, 6]
        );
    }

    #[test]
    fn finds_runs_of_the_alphabet() {
        assert!(has_alphabet_run("Zabcdefghijklmnopqrstuvwxyz"));
        assert!(has_alphabet_run("UVWXYZ"));
        assert!(!has_alphabet_run("abcde"));
        assert!(!has_alphabet_run("definitely"));
    }

    #[test]
    fn finds_acronym_stems() {
        assert_eq!(acronym_stem("URLs"), Some("URL"));
        assert_eq!(acronym_stem("API's"), Some("API"));
        assert_eq!(acronym_stem("Names"), None);
        assert_eq!(acronym_stem("URL"), None);
    }
}
