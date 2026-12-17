//! Corrections one edit away from an unknown word.

use crate::config::Scope;
use crate::dictionary::Dictionary;

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzáéíóúüñàèìòùâêîôûãõäëïöç";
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
                .any(|dictionary| Dictionary::contains(dictionary, &candidate, &candidate))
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
            consider(replaced(&letters, index, *accented));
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

const fn accents(letter: char) -> &'static [char] {
    match letter {
        'a' => &['á', 'à', 'â', 'ã', 'ä'],
        'e' => &['é', 'è', 'ê', 'ë'],
        'i' => &['í', 'ì', 'î', 'ï'],
        'o' => &['ó', 'ò', 'ô', 'õ', 'ö'],
        'u' => &['ú', 'ü', 'ù', 'û'],
        'c' => &['ç'],
        'n' => &['ñ'],
        _ => &[],
    }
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
