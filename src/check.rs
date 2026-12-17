//! Finds unknown words in one file.

use std::ops::Range;
use std::sync::LazyLock;

use regex::{Regex, RegexSet};

use crate::config::{Rules, Scope, WordSet};
use crate::dictionary;
use crate::tokenize::{self, Word};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Finding {
    pub line: usize,
    /// One-based, in characters.
    pub column: usize,
    pub word: String,
}

/// Text that is written by machines: links, hashes, colors, keys, and escapes.
static MACHINE_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(?:https?|ftp|wss?|file)://[^\s"'`<>]+"#,
        r"|[a-z0-9_.+-]+@[a-z0-9_-]+(?:\.[a-z0-9_-]+)+",
        r"|\b[0-9a-fx]{8}-[0-9a-fx]{4}-[0-9a-fx]{4}-[0-9a-fx]{4}-[0-9a-fx]{12}\b",
        r"|#[0-9a-f]{3,8}\b",
        r"|\b0x[0-9a-f_]+",
        r"|\\u\{?[0-9a-f]{4,6}\}?|\\x[0-9a-f]{2}|\bU\+[0-9a-f]{4,6}",
        r"|\bsha[0-9]+[-:][a-z0-9+/]+={0,3}",
        r"|data:[a-z0-9/+.-]+;base64,[a-z0-9+/=]+",
        r"|-----BEGIN [A-Z ]+-----[^-]+-----END [A-Z ]+-----",
        r"|%[0-9a-f]{2}",
        r"|&[a-z]+;",
        r"|\]\([^)\s]+",
    ))
    .expect("valid machine text pattern")
});

/// `tilde: ignore`, and the cspell spelling of the same directives.
static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:tilde|c?spell(?:-?checker)?)::?[ \t]*(words?|ignore|disable-next-line|disable-next|disable-line|disable|enable)\b([^\r\n]*)",
    )
    .expect("valid directive pattern")
});

static MENTIONS_DIRECTIVE: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([r"(?i)tilde:", r"(?i)spell(?:-?checker)?:"]).expect("valid directive hint")
});

pub fn check(text: &str, rules: &Rules, scope: &Scope<'_>) -> Vec<Finding> {
    let directives = Directives::read(text);
    let mut unknown: Vec<Word<'_>> = Vec::new();
    for word in tokenize::words(text) {
        if word.text.len() >= rules.min_word_length {
            collect_unknown(word, text, rules, scope, &directives.words, &mut unknown);
        }
    }
    if unknown.is_empty() {
        return Vec::new();
    }

    // Most files are clean, so the patterns run only when a word needs an excuse.
    let mut ignored = directives.ignored;
    ignored.extend(MACHINE_TEXT.find_iter(text).map(|found| found.range()));
    for pattern in &scope.ignore_patterns {
        ignored.extend(pattern.find_iter(text).map(|found| found.range()));
    }
    let ignored = merge(ignored);
    let mut lines = Lines::new(text);
    unknown
        .into_iter()
        .filter(|word| !covers(&ignored, word.offset))
        .filter(|word| !is_random(token_around(text, word)))
        .map(|word| {
            let (line, column) = lines.position(word.offset);
            Finding {
                line,
                column,
                word: word.text.to_owned(),
            }
        })
        .collect()
}

fn collect_unknown<'a>(
    word: Word<'a>,
    text: &'a str,
    rules: &Rules,
    scope: &Scope<'_>,
    extra: &WordSet,
    unknown: &mut Vec<Word<'a>>,
) {
    let known = |word: &str| is_known(word, scope, extra);
    if known(word.text) {
        return;
    }
    // `doesn\\'t` in a quoted string is `doesn't`.
    if text[word.offset + word.text.len()..].starts_with("\\'t")
        && known(&format!("{}'t", word.text))
    {
        return;
    }
    // In `\nfoo` and `\sfoo` the first letter belongs to the escape.
    let word = match word.text.chars().next() {
        Some(first) if text[..word.offset].ends_with('\\') && "nrtabfvswdSWDB".contains(first) => {
            Word {
                offset: word.offset + 1,
                text: &word.text[1..],
            }
        }
        _ => word,
    };
    let is_accepted = |part: &str| {
        part.chars().count() < rules.min_word_length
            || known(part)
            || tokenize::acronym_stem(part)
                .is_some_and(|stem| stem.chars().count() < rules.min_word_length || known(stem))
            || is_repeated(part)
            || dictionary::is_compound(&dictionary::normalize(part))
    };
    if is_accepted(word.text) {
        return;
    }
    let before = unknown.len();
    let mut start = 0;
    for piece in word.text.split(['\'', '’']) {
        for (offset, part) in tokenize::camel_parts(piece) {
            if !is_accepted(part) {
                unknown.push(Word {
                    offset: word.offset + start + offset,
                    text: part,
                });
            }
        }
        start += piece.len();
        start += word.text[start..].chars().next().map_or(0, char::len_utf8);
    }
    if unknown.len() > before && matches_token(text, &word, scope, extra) {
        unknown.truncate(before);
    }
}

fn is_known(word: &str, scope: &Scope<'_>, extra: &WordSet) -> bool {
    let lower = dictionary::normalize(word);
    let contains = |word: &str, lower: &str| {
        scope
            .dictionaries
            .iter()
            .any(|dictionary| dictionary.contains(word, lower))
            || scope.words.iter().any(|words| words.contains(lower))
            || extra.contains(lower)
    };
    contains(word, &lower)
        || lower
            .strip_suffix("'s")
            .is_some_and(|stem| contains(stem, stem))
}

/// Whether an accepted word with digits or punctuation covers this word where it stands.
fn matches_token(text: &str, word: &Word<'_>, scope: &Scope<'_>, extra: &WordSet) -> bool {
    let mut tokens = scope
        .words
        .iter()
        .copied()
        .chain(std::iter::once(extra))
        .flat_map(WordSet::tokens)
        .peekable();
    if tokens.peek().is_none() {
        return false;
    }
    let token = dictionary::normalize(token_around(text, word));
    let lower = dictionary::normalize(word.text);
    tokens.any(|entry| entry.contains(&lower) && token.contains(entry.as_str()))
}

/// The unbroken run of letters, digits, and joining punctuation around a word.
fn token_around<'a>(text: &'a str, word: &Word<'_>) -> &'a str {
    let joins = |character: char| character.is_alphanumeric() || "_-.+/='’·".contains(character);
    // A generated line can be megabytes long without a break, so the search is bounded.
    const REACH: usize = 128;
    let mut start = word.offset;
    for character in text[..word.offset].chars().rev().take(REACH) {
        if !joins(character) {
            break;
        }
        start -= character.len_utf8();
    }
    let end = word.offset + word.text.len();
    let length: usize = text[end..]
        .chars()
        .take(REACH)
        .take_while(|character| joins(*character))
        .map(char::len_utf8)
        .sum();
    &text[start..end + length]
}

/// Keys and hashes: hex with a digit, or a long run that keeps switching between digits and cases.
fn is_random(token: &str) -> bool {
    let kind = |character: char| {
        if character.is_numeric() {
            0
        } else if character.is_uppercase() {
            1
        } else {
            2
        }
    };
    token
        .split(|character: char| !character.is_alphanumeric())
        .filter(|run| run.contains(|character: char| character.is_numeric()))
        .any(|run| {
            let is_hex = run.len() >= 7 && run.bytes().all(|byte| byte.is_ascii_hexdigit());
            let length = run.chars().count();
            let switches = run
                .chars()
                .zip(run.chars().skip(1))
                .filter(|(left, right)| kind(*left) != kind(*right))
                .count();
            is_hex || (length >= 16 && switches * 3 >= length)
        })
}

fn is_repeated(word: &str) -> bool {
    let mut characters = word.chars().flat_map(char::to_lowercase);
    let first = characters.next();
    characters.all(|character| Some(character) == first)
}

#[derive(Default)]
struct Directives {
    words: WordSet,
    ignored: Vec<Range<usize>>,
}

impl Directives {
    fn read(text: &str) -> Self {
        let mut directives = Self::default();
        if !MENTIONS_DIRECTIVE.is_match(text) {
            return directives;
        }
        let line_start = |offset: usize| text[..offset].rfind('\n').map_or(0, |index| index + 1);
        let line_end = |offset: usize| {
            text[offset..]
                .find('\n')
                .map_or(text.len(), |index| offset + index)
        };
        let mut disabled_from = None;
        for found in DIRECTIVE.captures_iter(text) {
            let directive = found.get(0).expect("a match has a range");
            let name = found[1].to_lowercase();
            let mut ignored = directive.range();
            match name.as_str() {
                "word" | "words" | "ignore" => {
                    let arguments = found[2].trim_start_matches(':');
                    for word in arguments.split(|c: char| c.is_whitespace() || c == ',') {
                        directives
                            .words
                            .insert(word.trim_end_matches("*/").trim_end_matches("-->"));
                    }
                }
                "disable-line" => {
                    ignored = line_start(directive.start())..line_end(directive.end())
                }
                "disable-next" | "disable-next-line" => {
                    let next = (line_end(directive.end()) + 1).min(text.len());
                    ignored.end = line_end(next);
                }
                "disable" => {
                    disabled_from.get_or_insert(directive.start());
                }
                _ => {
                    if let Some(start) = disabled_from.take() {
                        ignored.start = start;
                    }
                }
            }
            directives.ignored.push(ignored);
        }
        if let Some(start) = disabled_from {
            directives.ignored.push(start..text.len());
        }
        directives
    }
}

fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

fn covers(ranges: &[Range<usize>], offset: usize) -> bool {
    let after = ranges.partition_point(|range| range.start <= offset);
    after > 0 && offset < ranges[after - 1].end
}

/// Turns increasing offsets into lines and columns in one pass.
struct Lines<'a> {
    text: &'a str,
    line: usize,
    start: usize,
}

impl<'a> Lines<'a> {
    const fn new(text: &'a str) -> Self {
        Self {
            text,
            line: 1,
            start: 0,
        }
    }

    fn position(&mut self, offset: usize) -> (usize, usize) {
        while let Some(index) = self.text[self.start..offset].find('\n') {
            self.line += 1;
            self.start += index + 1;
        }
        (self.line, self.text[self.start..offset].chars().count() + 1)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::config::{Config, Override};

    fn unknown_with(config: Config, path: &str, text: &str) -> Vec<String> {
        let rules = Rules::compile(config, PathBuf::from("/project")).unwrap();
        check(text, &rules, &rules.scope(Path::new(path)))
            .into_iter()
            .map(|finding| finding.word)
            .collect()
    }

    fn unknown(text: &str) -> Vec<String> {
        unknown_with(Config::default(), "notes.md", text)
    }

    #[test]
    fn reports_position_and_word() {
        let rules = Rules::compile(Config::default(), PathBuf::from("/project")).unwrap();
        let found = check(
            "Fine.\nÁ, then recieve\n",
            &rules,
            &rules.scope(Path::new("a.md")),
        );
        assert_eq!(
            found,
            [Finding {
                line: 2,
                column: 9,
                word: "recieve".to_owned()
            }]
        );
    }

    #[test]
    fn checks_the_parts_of_identifiers() {
        assert_eq!(unknown("getUserPrefrences buttonVariant"), ["Prefrences"]);
        assert_eq!(
            unknown("URLs and the user's JavaScript don't"),
            Vec::<String>::new()
        );
        assert_eq!(unknown(r#""first\nsecond\ttabbed""#), Vec::<String>::new());
    }

    #[test]
    fn joins_compounds_and_escaped_apostrophes() {
        assert_eq!(
            unknown(r"page.on('pageerror') 'doesn\'t' pageqwxzy"),
            ["pageqwxzy"]
        );
    }

    #[test]
    fn skips_machine_text() {
        let text = "https://example.com/qwxzy #abcdef 9f8e7dcabe12 me@qwxzy.com [a](./qwxzy.md)";
        assert_eq!(unknown(text), Vec::<String>::new());
        assert_eq!(
            unknown("key: 'aK3jZq9LmX2pRt7vBn4c' ?v=0e7411bdfc00 %3Cpath"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn directives_apply_to_their_range() {
        assert_eq!(
            unknown("<!-- tilde: ignore qwxzy -->\nqwxzy zzqx"),
            ["zzqx"]
        );
        assert_eq!(
            unknown("// cspell:words qwxzy\nqwxzy"),
            Vec::<String>::new()
        );
        assert_eq!(unknown("zzqx // tilde: disable-line\nqwxzy"), ["qwxzy"]);
        assert_eq!(
            unknown("// tilde: disable-next-line\nqwxzy\nzzqx"),
            ["zzqx"]
        );
        assert_eq!(
            unknown("tilde: disable\nqwxzy\ntilde: enable\nzzqx"),
            ["zzqx"]
        );
    }

    #[test]
    fn configured_words_match_any_case_and_whole_tokens() {
        let config = || Config {
            words: vec!["Qwxzy".to_owned(), "zz2qxtool".to_owned()],
            ..Config::default()
        };
        assert_eq!(
            unknown_with(config(), "a.md", "QWXZY qwxzy zz2qxtool"),
            Vec::<String>::new()
        );
        assert_eq!(unknown_with(config(), "a.md", "qxtool"), ["qxtool"]);
    }

    #[test]
    fn an_override_replaces_the_languages_in_its_files() {
        let config = || Config {
            overrides: vec![Override {
                files: vec!["docs/uk/".to_owned()],
                languages: Some(vec!["en-GB".to_owned()]),
                words: Vec::new(),
                ignore_patterns: Vec::new(),
                use_dictionaries: Vec::new(),
            }],
            ..Config::default()
        };
        assert_eq!(
            unknown_with(config(), "docs/a.txt", "aeroplane"),
            ["aeroplane"]
        );
        assert_eq!(
            unknown_with(config(), "docs/uk/a.txt", "aeroplane"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn overrides_apply_to_their_files() {
        let config = || Config {
            overrides: vec![Override {
                files: vec!["docs/**".to_owned()],
                languages: None,
                words: vec!["qwxzy".to_owned()],
                ignore_patterns: Vec::new(),
                use_dictionaries: Vec::new(),
            }],
            ..Config::default()
        };
        assert_eq!(
            unknown_with(config(), "docs/a.md", "qwxzy"),
            Vec::<String>::new()
        );
        assert_eq!(unknown_with(config(), "src/a.md", "qwxzy"), ["qwxzy"]);
    }
}
