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
    pub rule: Rule,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Rule {
    /// No dictionary and no setting accepts the word.
    UnknownWord,
    /// `flag-words` names the word.
    ForbiddenWord,
}

impl Rule {
    pub const fn name(self) -> &'static str {
        match self {
            Self::UnknownWord => "unknown-word",
            Self::ForbiddenWord => "forbidden-word",
        }
    }
}

/// What joins the parts of a word, as in `don't` and the Ukrainian `пʼять`.
const APOSTROPHES: [char; 3] = ['\'', '’', 'ʼ'];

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
    let directives = Directives::read(text, rules.require_accents);
    let checks_flags = scope.flagged.iter().any(|flagged| !flagged.is_empty());
    let mut unknown: Vec<Word<'_>> = Vec::new();
    let mut forbidden: Vec<Word<'_>> = Vec::new();
    for word in tokenize::words(text, scope.scripts) {
        if checks_flags {
            collect_forbidden(word, scope, &directives.words, &mut forbidden);
        }
        if word.text.len() >= rules.min_word_length {
            collect_unknown(word, text, rules, scope, &directives.words, &mut unknown);
        }
    }
    if unknown.is_empty() && forbidden.is_empty() {
        return Vec::new();
    }

    // Most files are clean, so the patterns run only when a word needs an excuse.
    let mut ignored = directives.ignored;
    ignored.extend(MACHINE_TEXT.find_iter(text).map(|found| found.range()));
    for pattern in &scope.ignore_patterns {
        ignored.extend(pattern.find_iter(text).map(|found| found.range()));
    }
    let ignored = merge(ignored);
    // A forbidden word is reported as such, even where no dictionary has it either.
    unknown.retain(|word| {
        !forbidden
            .iter()
            .any(|flagged| flagged.offset == word.offset)
    });
    let unknown = unknown
        .into_iter()
        .filter(|word| !is_random(token_around(text, word)))
        .map(|word| (word, Rule::UnknownWord));
    let forbidden = forbidden
        .into_iter()
        .map(|word| (word, Rule::ForbiddenWord));
    let mut found: Vec<_> = unknown
        .chain(forbidden)
        .filter(|(word, _)| !covers(&ignored, word.offset))
        .collect();
    found.sort_by_key(|(word, _)| word.offset);
    let mut lines = Lines::new(text);
    found
        .into_iter()
        .map(|(word, rule)| {
            let (line, column) = lines.position(word.offset);
            Finding {
                line,
                column,
                word: word.text.to_owned(),
                rule,
            }
        })
        .collect()
}

/// Finds the words and identifier parts that `flag-words` names, unless the file accepts them.
fn collect_forbidden<'a>(
    word: Word<'a>,
    scope: &Scope<'_>,
    extra: &WordSet,
    forbidden: &mut Vec<Word<'a>>,
) {
    let is_forbidden = |part: &str| {
        let lower = dictionary::normalize(part);
        scope.flagged(&lower).is_some() && !extra.contains(&lower)
    };
    if is_forbidden(word.text) {
        forbidden.push(word);
        return;
    }
    let mut start = 0;
    for piece in word.text.split(APOSTROPHES) {
        let parts: Vec<_> = tokenize::camel_parts(piece).collect();
        if parts.len() > 1 || piece.len() < word.text.len() {
            for (offset, part) in parts {
                if is_forbidden(part) {
                    forbidden.push(Word {
                        offset: word.offset + start + offset,
                        text: part,
                    });
                }
            }
        }
        start += piece.len();
        start += word.text[start..].chars().next().map_or(0, char::len_utf8);
    }
}

fn collect_unknown<'a>(
    word: Word<'a>,
    text: &'a str,
    rules: &Rules,
    scope: &Scope<'_>,
    extra: &WordSet,
    unknown: &mut Vec<Word<'a>>,
) {
    // Without required accents, `Pérez` passes where a dictionary has `Perez`, as in cspell.
    let known = |word: &str| {
        is_known(word, scope, extra)
            || (!rules.require_accents && !word.is_ascii() && {
                let lower = dictionary::normalize(word);
                let plain: String = lower
                    .chars()
                    .map(dictionary::unaccented)
                    .filter(|character| !tokenize::is_mark(*character))
                    .collect();
                plain != lower && is_known(&plain, scope, extra)
            })
    };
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
            || tokenize::has_alphabet_run(part)
            || dictionary::is_compound(&dictionary::normalize(part))
    };
    if is_accepted(word.text) {
        return;
    }
    let before = unknown.len();
    let mut start = 0;
    for piece in word.text.split(APOSTROPHES) {
        let missing: Vec<_> = tokenize::camel_parts(piece)
            .filter(|(_, part)| !is_accepted(part))
            .collect();
        // `FFprobe` and `WIDTHxHEIGHT` read right when a run of capitals stays whole.
        let is_capital_run = || tokenize::capital_runs(piece).all(|(_, part)| is_accepted(part));
        if !missing.is_empty() && !is_capital_run() {
            unknown.extend(missing.into_iter().map(|(offset, part)| Word {
                offset: word.offset + start + offset,
                text: part,
            }));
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
    let in_words = |lower: &str| {
        scope.words.iter().any(|words| words.contains(lower)) || extra.contains(lower)
    };
    let contains = |word: &str, lower: &str| {
        scope
            .dictionaries
            .iter()
            .any(|dictionary| dictionary.contains(word, lower))
            || in_words(lower)
            || dictionary::greek_capitals_forms(word, lower)
                .iter()
                .any(|form| in_words(form))
    };
    contains(word, &lower)
        || lower
            .strip_suffix("'s")
            .is_some_and(|stem| contains(stem, stem))
}

/// Whether an accepted word with digits or punctuation covers this word where it stands.
fn matches_token(text: &str, word: &Word<'_>, scope: &Scope<'_>, extra: &WordSet) -> bool {
    let sets = || scope.words.iter().copied().chain(std::iter::once(extra));
    if !sets().any(WordSet::has_tokens) {
        return false;
    }
    let token = dictionary::normalize(token_around(text, word));
    let lower = dictionary::normalize(word.text);
    sets().any(|set| set.token_holds(&token, &lower))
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

/// Keys and hashes: hex with a digit, or a long run that keeps switching between digits and
/// cases. Base64 and its URL form may also break the run with `+`, `/`, `-`, and `_`.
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
    let keeps_switching = |run: &str, shortest: usize| {
        let characters: Vec<char> = run.chars().filter(|c| c.is_alphanumeric()).collect();
        let switches = characters
            .windows(2)
            .filter(|pair| kind(pair[0]) != kind(pair[1]))
            .count();
        characters.len() >= shortest && switches * 3 >= characters.len()
    };
    let has_digit = |run: &&str| run.contains(|character: char| character.is_numeric());
    let is_hex = |run: &str| run.len() >= 7 && run.bytes().all(|byte| byte.is_ascii_hexdigit());
    token
        .split(|character: char| !character.is_alphanumeric())
        .filter(has_digit)
        .any(|run| is_hex(run) || keeps_switching(run, 16))
        || token
            .split(|character: char| !character.is_alphanumeric() && !"+/-_".contains(character))
            .filter(has_digit)
            .any(|run| keeps_switching(run, 24))
}

fn is_repeated(word: &str) -> bool {
    let mut characters = word.chars().flat_map(char::to_lowercase);
    let first = characters.next();
    characters.all(|character| Some(character) == first)
}

struct Directives {
    words: WordSet,
    ignored: Vec<Range<usize>>,
}

impl Directives {
    fn read(text: &str, require_accents: bool) -> Self {
        let mut directives = Self {
            words: WordSet::empty(require_accents),
            ignored: Vec::new(),
        };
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
    use crate::config::{Accents, Config, Override};
    use crate::dictionary::Dictionary;
    use crate::tokenize::{Script, Scripts};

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
                word: "recieve".to_owned(),
                rule: Rule::UnknownWord,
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
    fn a_directive_on_a_long_generated_line_still_accepts_whole_tokens() {
        // Data files keep whole documents on one line, so a directive can bring in thousands of
        // entries with punctuation. Each still accepts the words of a token it appears in.
        let mut text = "{\"a\": \"cspell:words zz2qxtool".to_owned();
        for index in 0..5000 {
            text.push_str(&format!(" x{index}.qwxzy"));
        }
        text.push_str("\"}\nzz2qxtool recieve\n");
        assert_eq!(unknown(&text), ["recieve"]);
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
    fn keeps_a_run_of_capitals_whole_when_that_reads_better() {
        assert_eq!(
            unknown("FFprobe --viewport WIDTHxHEIGHT JLkotlin/jvm"),
            Vec::<String>::new()
        );
        assert_eq!(unknown("HTMLDocumnet"), ["Documnet"]);
    }

    #[test]
    fn skips_alphabets_and_encoded_keys() {
        assert_eq!(
            unknown(
                "const base64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'"
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            unknown("'$1000$XLmOZk2yU-hYocyyhUYBUXtWSxbui_LZolXf8MfJE34'"),
            Vec::<String>::new()
        );
        assert_eq!(unknown("the-recieve-step_2"), ["recieve"]);
    }

    #[test]
    fn package_json_names_npm_hooks() {
        let text = "{\n  \"scripts\": {\n    \"prelint\": \"astro sync\",\n    \"postqwxzy\": \"recieve\"\n  }\n}\n";
        assert_eq!(
            unknown_with(Config::default(), "apps/web/package.json", text),
            ["recieve"]
        );
        assert_eq!(
            unknown_with(Config::default(), "scripts.json", text),
            ["prelint", "postqwxzy", "recieve"]
        );
    }

    #[test]
    fn accents_may_be_left_out_of_words_and_dictionaries() {
        let config = |required| Config {
            require_accents: Accents::All(required),
            words: vec!["selección".to_owned()],
            ..Config::default()
        };
        let text = "seleccion Pérez Pe\u{301}rez cafe\u{301}";
        assert_eq!(
            unknown_with(config(true), "a.md", text),
            ["seleccion", "Pérez", "Pe\u{301}rez"]
        );
        assert_eq!(
            unknown_with(config(false), "a.md", text),
            Vec::<String>::new()
        );
    }

    #[test]
    fn checks_another_script_only_where_a_language_is_written_in_it() {
        let rules = Rules::compile(Config::default(), PathBuf::from("/project")).unwrap();
        let russian = Dictionary::Words(["привет".to_owned(), "п'ять".to_owned()].into());
        let text = "Привет, превет; пʼять recieve";
        let found = |scope: &Scope<'_>| {
            check(text, &rules, scope)
                .into_iter()
                .map(|finding| finding.word)
                .collect::<Vec<_>>()
        };
        let mut scope = rules.scope(Path::new("a.md"));
        assert_eq!(scope.scripts, Scripts::LATIN);
        assert_eq!(found(&scope), ["recieve"]);
        scope.dictionaries.push(&russian);
        scope.scripts = Scripts::LATIN.with(Script::Cyrillic);
        assert_eq!(found(&scope), ["превет", "recieve"]);
    }

    #[test]
    fn greek_capitals_match_the_words_of_the_project() {
        let config = Config {
            words: vec!["Θεσσαλονίκη".to_owned()],
            ..Config::default()
        };
        let rules = Rules::compile(config, PathBuf::from("/project")).unwrap();
        let mut scope = rules.scope(Path::new("a.md"));
        scope.scripts = Scripts::LATIN.with(Script::Greek);
        let found: Vec<_> = check("Θεσσαλονίκη ΘΕΣΣΑΛΟΝΙΚΗ Θεσσαλονικη", &rules, &scope)
            .into_iter()
            .map(|finding| finding.word)
            .collect();
        assert_eq!(found, ["Θεσσαλονικη"]);
    }

    #[test]
    fn flagged_words_are_reported_even_when_known() {
        let config = || Config {
            flag_words: vec!["whitelist->allowlist".to_owned(), "hte".to_owned()],
            ..Config::default()
        };
        let rules = Rules::compile(config(), PathBuf::from("/project")).unwrap();
        let found = |text| {
            check(text, &rules, &rules.scope(Path::new("a.md")))
                .into_iter()
                .map(|finding| (finding.word, finding.rule))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found("Add hte user to the whitelistItems, not the recieve list."),
            [
                ("hte".to_owned(), Rule::ForbiddenWord),
                ("whitelist".to_owned(), Rule::ForbiddenWord),
                ("recieve".to_owned(), Rule::UnknownWord),
            ]
        );
        assert_eq!(
            found("// tilde: ignore whitelist\nwhitelist\nWhitelist // tilde: disable-line"),
            []
        );
    }

    #[test]
    fn an_override_replaces_the_languages_in_its_files() {
        let config = || Config {
            overrides: vec![Override {
                files: vec!["docs/uk/".to_owned()],
                languages: Some(vec!["en-GB".to_owned()]),
                words: Vec::new(),
                flag_words: Vec::new(),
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
                flag_words: Vec::new(),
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
