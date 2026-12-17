//! Corrections one edit away from an unknown word.

use unicode_normalization::UnicodeNormalization;

use crate::config::Scope;
use crate::dictionary::unaccented;
use crate::tokenize::Script;

/// The letters of every installable language, by script.
const LATIN: &str = concat!(
    "abcdefghijklmnopqrstuvwxyz",
    // tilde: disable-next-line
    "áàâãäåāăąćčçďđéèêëēėęěğíìîïīįıķĺļľłńņňñóòôõöőøŕřśšşșťţțúùûüūůűųýÿźżžæœß",
);
const CYRILLIC: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюяєіїґђјљњћџѓќѕѐѝ";
const GREEK: &str = "αβγδεζηθικλμνξοπρστυφχψωςάέήίόύώϊϋΐΰ";
const LIMIT: usize = 3;

/// Closest first: swapped letters and accents, then missing, extra, and wrong letters.
pub fn suggest(word: &str, scope: &Scope<'_>) -> Vec<String> {
    let alphabet = alphabet(word);
    let letters: Vec<char> = word.to_lowercase().chars().collect();
    let shout = word.chars().all(char::is_uppercase);
    // Greek capitals leave out accents, so a candidate is looked up in capitals too.
    let greek_capitals = shout && alphabet == GREEK;
    // Suggestions are told apart as they are shown: in Greek capitals, `καλημερα` and `καλημέρα`
    // are both `ΚΑΛΗΜΕΡΑ`. The word itself is never one.
    let shown_word = if greek_capitals {
        without_acute(word)
    } else {
        letters.iter().collect()
    };
    let mut shown = vec![shown_word];
    let mut found: Vec<String> = Vec::new();
    let mut consider = |candidate: String| {
        let written = if greek_capitals {
            candidate.to_uppercase()
        } else {
            candidate.clone()
        };
        let looks = if greek_capitals {
            without_acute(&written)
        } else {
            candidate.clone()
        };
        if found.len() < LIMIT
            && !shown.contains(&looks)
            && scope
                .dictionaries
                .iter()
                .any(|dictionary| dictionary.contains_in_full(&written, &candidate))
        {
            shown.push(looks);
            found.push(candidate);
        }
    };

    for index in 1..letters.len() {
        let mut candidate = letters.clone();
        candidate.swap(index - 1, index);
        consider(candidate.into_iter().collect());
    }
    for index in 0..letters.len() {
        for accented in accents(letters[index], alphabet) {
            consider(replaced(&letters, index, accented));
        }
    }
    for index in 1..=letters.len() {
        for letter in alphabet.chars() {
            let mut candidate = letters.clone();
            candidate.insert(index, letter);
            consider(candidate.into_iter().collect());
        }
    }
    for index in 0..letters.len() {
        let mut candidate = letters.clone();
        candidate.remove(index);
        consider(candidate.into_iter().collect());
    }
    for index in 0..letters.len() {
        for letter in alphabet.chars() {
            consider(replaced(&letters, index, letter));
        }
    }
    if word.chars().next().is_some_and(char::is_uppercase) {
        for suggestion in &mut found {
            *suggestion = match_case(suggestion, shout);
        }
    }
    if greek_capitals {
        for suggestion in &mut found {
            *suggestion = without_acute(suggestion);
        }
    }
    found
}

/// The letters that may fix a word: those of its script, so that a Latin letter typed among
/// Cyrillic ones, as in `Москвa`, can give way to its Cyrillic twin.
fn alphabet(word: &str) -> &'static str {
    let script = word
        .chars()
        .filter_map(Script::of)
        .find(|script| *script != Script::Latin);
    match script {
        Some(Script::Cyrillic) => CYRILLIC,
        Some(Script::Greek) => GREEK,
        _ => LATIN,
    }
}

fn replaced(letters: &[char], index: usize, letter: char) -> String {
    let mut candidate = letters.to_vec();
    candidate[index] = letter;
    candidate.into_iter().collect()
}

/// The letters that are `letter` with an accent, like `č` and `ç` for `c`.
fn accents(letter: char, alphabet: &str) -> impl Iterator<Item = char> {
    alphabet
        .chars()
        .filter(move |accented| *accented != letter && unaccented(*accented) == letter)
}

fn match_case(word: &str, shout: bool) -> String {
    if shout {
        return word.to_uppercase();
    }
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// Greek in capitals drops the acute accent, but keeps the diaeresis of `Ϊ`.
fn without_acute(word: &str) -> String {
    word.nfd().filter(|mark| *mark != '\u{301}').nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_the_letters_of_the_script_of_the_word() {
        assert_eq!(alphabet("recieve"), LATIN);
        assert_eq!(alphabet("Москвa"), CYRILLIC);
        assert_eq!(alphabet("ΚΑΛΗΜΕΡΑ"), GREEK);
        assert_eq!(accents('c', LATIN).collect::<String>(), "ćčç");
        // `й` is a letter of its own, while `ё` may be written as `е`.
        assert_eq!(accents('е', CYRILLIC).collect::<String>(), "ёѐ");
        assert_eq!(accents('и', CYRILLIC).collect::<String>(), "ѝ");
        assert_eq!(accents('ι', GREEK).collect::<String>(), "ίϊΐ");
        assert_eq!(without_acute("ΚΑΛΗΜΈΡΑ ΠΡΩΤΕΪΝΗ ΐ"), "ΚΑΛΗΜΕΡΑ ΠΡΩΤΕΪΝΗ ϊ");
    }

    #[test]
    fn suggests_each_word_once_as_it_is_written() {
        let greek = crate::dictionary::Dictionary::Words(
            ["καλημέρα".to_owned(), "μαΐου".to_owned()].into(),
        );
        let scope = Scope {
            dictionaries: vec![&greek],
            words: Vec::new(),
            flagged: Vec::new(),
            ignore_patterns: Vec::new(),
            scripts: crate::tokenize::Scripts::LATIN.with(Script::Greek),
        };
        // `καλημερα` and `καλημέρα` are both `ΚΑΛΗΜΕΡΑ` in capitals.
        assert_eq!(suggest("ΚΑΛΗΜΡΑ", &scope), ["ΚΑΛΗΜΕΡΑ"]);
        assert_eq!(suggest("ΜΑΙΟΥ", &scope), ["ΜΑΪΟΥ"]);
        assert_eq!(suggest("καλημρα", &scope), ["καλημέρα"]);
    }
}
