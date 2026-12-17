//! Splits text into the words that get checked.

/// A run of letters, with its byte offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word<'a> {
    pub offset: usize,
    pub text: &'a str,
}

fn is_mark(character: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&character)
}

fn is_letter(character: char) -> bool {
    character.is_ascii_alphabetic()
        || (!character.is_ascii()
            && (character.is_alphabetic() || is_mark(character))
            && !matches!(character, 'ª' | 'º' | 'µ'))
}

fn is_latin(character: char) -> bool {
    matches!(character, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' | '’') || is_mark(character)
}

/// Finds runs of letters, keeping apostrophes and Catalan middle dots inside a word. A run in another script is skipped,
/// because no dictionary here covers it.
pub fn words(text: &str) -> impl Iterator<Item = Word<'_>> {
    let mut position = 0;
    std::iter::from_fn(move || {
        loop {
            let start = position + text[position..].find(is_letter)?;
            let mut end = start;
            let mut latin = true;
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
                latin &= is_latin(character);
                end = start + index + character.len_utf8();
            }
            position = end;
            if latin {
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
    let mut start = 0;
    let mut finished = word.is_empty();
    std::iter::from_fn(move || {
        if finished {
            return None;
        }
        let rest = &word[start..];
        let mut previous: Option<char> = None;
        let mut characters = rest.char_indices().peekable();
        while let Some((index, character)) = characters.next() {
            if let Some(previous) = previous {
                let next_is_lower = characters
                    .peek()
                    .is_some_and(|(_, next)| next.is_lowercase());
                if character.is_uppercase()
                    && (previous.is_lowercase() || (previous.is_uppercase() && next_is_lower))
                {
                    let part = (start, &rest[..index]);
                    start += index;
                    return Some(part);
                }
            }
            if !is_mark(character) {
                previous = Some(character);
            }
        }
        finished = true;
        Some((start, rest))
    })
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
        let found: Vec<_> = words("let año_2 = don't;")
            .map(|word| (word.offset, word.text))
            .collect();
        assert_eq!(found, [(0, "let"), (4, "año"), (13, "don't")]);
    }

    #[test]
    fn leaves_quotes_outside_words_and_skips_other_scripts() {
        let found: Vec<_> = words("'quoted' العربية 日本 end'")
            .map(|word| word.text)
            .collect();
        assert_eq!(found, ["quoted", "end"]);
    }

    #[test]
    fn keeps_the_catalan_middle_dot_between_two_ls() {
        let found: Vec<_> = words("col·lecció un·dos a·l")
            .map(|word| word.text)
            .collect();
        assert_eq!(found, ["col·lecció", "un", "dos", "a", "l"]);
    }

    #[test]
    fn splits_camel_case_and_acronyms() {
        assert_eq!(parts("parseHTMLNode"), ["parse", "HTML", "Node"]);
        assert_eq!(parts("getUserName"), ["get", "User", "Name"]);
        assert_eq!(parts("plain"), ["plain"]);
        assert_eq!(parts("HTML"), ["HTML"]);
        assert_eq!(parts("añoÚltimo"), ["año", "Último"]);
        assert!(parts("").is_empty());
    }

    #[test]
    fn finds_acronym_stems() {
        assert_eq!(acronym_stem("URLs"), Some("URL"));
        assert_eq!(acronym_stem("API's"), Some("API"));
        assert_eq!(acronym_stem("Names"), None);
        assert_eq!(acronym_stem("URL"), None);
    }
}
