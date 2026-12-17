//! Corrections one edit away from an unknown word.

use crate::config::Scope;
use crate::dictionary::unaccented;

/// The letters of every installable language.
const LETTERS: &str = concat!(
    "abcdefghijklmnopqrstuvwxyz",
    // tilde: disable-next-line
    "áàâãäåāăąćčçďđéèêëēėęěğíìîïīįıķĺļľłńņňñóòôõöőøŕřśšşșťţțúùûüūůűųýÿźżžæœß",
);
const LIMIT: usize = 3;

/// Closest first: swapped letters and accents, then missing, extra, and wrong letters.
pub fn suggest(word: &str, scope: &Scope<'_>) -> Vec<String> {
    let letters: Vec<char> = word.to_lowercase().chars().collect();
    let mut found: Vec<String> = Vec::new();
    let mut consider = |candidate: String| {
        if found.len() < LIMIT
            && !found.contains(&candidate)
            && scope
                .dictionaries
                .iter()
                .any(|dictionary| dictionary.contains_in_full(&candidate, &candidate))
        {
            found.push(candidate);
        }
    };

    for index in 1..letters.len() {
        let mut candidate = letters.clone();
        candidate.swap(index - 1, index);
        consider(candidate.into_iter().collect());
    }
    for index in 0..letters.len() {
        for accented in accents(letters[index]) {
            consider(replaced(&letters, index, accented));
        }
    }
    for index in 1..=letters.len() {
        for letter in LETTERS.chars() {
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
        for letter in LETTERS.chars() {
            consider(replaced(&letters, index, letter));
        }
    }
    if word.chars().next().is_some_and(char::is_uppercase) {
        let shout = word.chars().all(char::is_uppercase);
        for suggestion in &mut found {
            *suggestion = match_case(suggestion, shout);
        }
    }
    found
}

fn replaced(letters: &[char], index: usize, letter: char) -> String {
    let mut candidate = letters.to_vec();
    candidate[index] = letter;
    candidate.into_iter().collect()
}

/// The letters that are `letter` with an accent, like `č` and `ç` for `c`.
fn accents(letter: char) -> impl Iterator<Item = char> {
    LETTERS
        .chars()
        .filter(move |accented| !accented.is_ascii() && unaccented(*accented) == letter)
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
