//! Reader for cspell's `TrieXv3` dictionary format.
//!
//! The file describes a word graph as a stream of cursor operations. Words are looked up in the
//! graph directly, so a large dictionary costs only the parse.
//!
//! Ported from `cspell-trie-lib` (MIT, Copyright (c) 2017-2025 Street Side Software).

use anyhow::{Context, Result, bail};

const ROOT: u32 = 0;
/// Every leaf shares this node.
const END: u32 = 1;

#[derive(Clone, Default)]
struct Node {
    children: Vec<(char, u32)>,
    end: bool,
}

impl Node {
    fn child(&self, character: char) -> Option<u32> {
        self.children
            .iter()
            .find(|(candidate, _)| *candidate == character)
            .map(|(_, node)| *node)
    }
}

pub struct Trie {
    nodes: Vec<Node>,
}

impl Trie {
    pub fn is_trie(text: &str) -> bool {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
            .is_some_and(|line| line.starts_with("TrieX"))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let (header, data) = text
            .split_once("__DATA__")
            .context("the trie has no __DATA__ marker")?;
        let mut header = header
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        let version = header.next().unwrap_or_default();
        if version != "TrieXv3" {
            bail!("unsupported trie version `{version}`; only TrieXv3 is supported");
        }
        let radix = header
            .next()
            .and_then(|line| line.strip_prefix("base="))
            .and_then(|base| base.parse::<u32>().ok())
            .filter(|radix| (2..=36).contains(radix))
            .context("the trie header has no valid base")?;
        Builder::new().run(data, radix)
    }

    pub fn contains(&self, word: &str) -> bool {
        let mut node = ROOT;
        for character in word.chars() {
            match self.nodes[node as usize].child(character) {
                Some(next) => node = next,
                None => return false,
            }
        }
        self.nodes[node as usize].end
    }

    /// Whether the dictionary also files its words after `~`, without case or accents.
    pub fn has_unaccented(&self) -> bool {
        self.nodes[ROOT as usize].child('~').is_some()
    }

    /// Looks up a word whose letters may each differ from the dictionary's as `fold` allows.
    pub fn contains_folded(&self, word: &str, fold: impl Fn(char) -> char) -> bool {
        let mut nodes = vec![ROOT];
        for character in word.chars() {
            let mut next: Vec<u32> = nodes
                .iter()
                .flat_map(|node| &self.nodes[*node as usize].children)
                .filter(|(edge, _)| *edge == character || fold(*edge) == character)
                .map(|(_, child)| *child)
                .collect();
            // Several edges may lead to one node, which needs only one visit.
            next.sort_unstable();
            next.dedup();
            nodes = next;
        }
        nodes.iter().any(|node| self.nodes[*node as usize].end)
    }

    pub fn for_each_word(&self, visit: &mut impl FnMut(&str)) {
        self.walk(ROOT, &mut String::new(), visit);
    }

    /// Visits the parts of every word, as `is_separator` splits them, and marks the parts that only
    /// occur in compounds: `x+` starts one, `+x+` continues it, and `+x` ends it.
    ///
    /// A list may file every noun after every article. What follows a separator is visited once for
    /// all the words that share it, because visiting each word could take minutes.
    ///
    /// `visit` learns whether a part is a whole word. Whole words arrive sorted.
    pub fn for_each_part(
        &self,
        is_separator: &impl Fn(char) -> bool,
        visit: &mut impl FnMut(&str, bool),
    ) {
        let mut parts = Parts {
            trie: self,
            is_separator,
            visit,
            completes: vec![None; self.nodes.len()],
            seen: vec![false; self.nodes.len()],
            starts: vec![ROOT],
        };
        while let Some(start) = parts.starts.pop() {
            parts.walk(start, start == ROOT, &mut String::new());
        }
        if let Some(start) = self.nodes[ROOT as usize].child('+') {
            parts.walk_joined(start, &mut "+".to_owned());
        }
    }

    fn walk(&self, node: u32, word: &mut String, visit: &mut impl FnMut(&str)) {
        let node = &self.nodes[node as usize];
        if node.end {
            visit(word);
        }
        for (character, next) in &node.children {
            word.push(*character);
            self.walk(*next, word, visit);
            word.pop();
        }
    }
}

struct Parts<'a, S, V> {
    trie: &'a Trie,
    is_separator: &'a S,
    visit: &'a mut V,
    /// Whether a word without `+` ends at or below each node, once that is known.
    completes: Vec<Option<bool>>,
    seen: Vec<bool>,
    /// The nodes after separators that are still to visit.
    starts: Vec<u32>,
}

impl<S: Fn(char) -> bool, V: FnMut(&str, bool)> Parts<'_, S, V> {
    fn walk(&mut self, node: u32, is_start_of_word: bool, part: &mut String) {
        let trie = self.trie;
        let node = &trie.nodes[node as usize];
        if node.end && !part.is_empty() {
            (self.visit)(part, is_start_of_word);
        }
        for &(character, next) in &node.children {
            match character {
                // `~` marks a form without case or accents, and `!` a forbidden word.
                '~' | '!' if is_start_of_word && part.is_empty() => {}
                '+' | '*' => {
                    if is_start_of_word && !part.is_empty() && trie.nodes[next as usize].end {
                        part.push('+');
                        (self.visit)(part, false);
                        part.pop();
                    }
                }
                _ if (self.is_separator)(character) => {
                    if !self.completes(next) {
                        continue;
                    }
                    if !part.is_empty() {
                        (self.visit)(part, false);
                    }
                    if !std::mem::replace(&mut self.seen[next as usize], true) {
                        self.starts.push(next);
                    }
                }
                _ => {
                    part.push(character);
                    self.walk(next, is_start_of_word, part);
                    part.pop();
                }
            }
        }
    }

    /// Visits what may follow `+`, leaving out parts with separators.
    fn walk_joined(&mut self, node: u32, part: &mut String) {
        let trie = self.trie;
        let node = &trie.nodes[node as usize];
        if node.end && part.len() > 1 {
            (self.visit)(part, false);
        }
        for &(character, next) in &node.children {
            if character == '+' {
                if part.len() > 1 && trie.nodes[next as usize].end {
                    part.push('+');
                    (self.visit)(part, false);
                    part.pop();
                }
            } else if character != '*' && !(self.is_separator)(character) {
                part.push(character);
                self.walk_joined(next, part);
                part.pop();
            }
        }
    }

    fn completes(&mut self, node: u32) -> bool {
        if let Some(known) = self.completes[node as usize] {
            return known;
        }
        // A malformed trie may loop back here.
        self.completes[node as usize] = Some(false);
        let trie = self.trie;
        let current = &trie.nodes[node as usize];
        let completes = current.end
            || current
                .children
                .iter()
                .any(|&(character, next)| !matches!(character, '+' | '*') && self.completes(next));
        self.completes[node as usize] = Some(completes);
        completes
    }
}

struct Builder {
    nodes: Vec<Node>,
    /// Nodes in the order the format numbers them for back references.
    order: Vec<u32>,
    /// The parent and edge that lead to each depth.
    path: Vec<(u32, char)>,
    current: u32,
}

impl Builder {
    fn new() -> Self {
        let end = Node {
            end: true,
            ..Node::default()
        };
        Self {
            nodes: vec![Node::default(), end],
            order: vec![ROOT, END],
            path: Vec::new(),
            current: ROOT,
        }
    }

    fn run(mut self, data: &str, radix: u32) -> Result<Trie> {
        let mut characters = data.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                '\n' | '\r' => {}
                '$' => {
                    self.mark_end();
                    self.back(1)?;
                    self.back_steps(&mut characters)?;
                }
                '<' => {
                    self.back(1)?;
                    self.back_steps(&mut characters)?;
                }
                '#' => {
                    let mut reference = 0usize;
                    loop {
                        let digit = characters.next().context("unterminated trie reference")?;
                        if digit == ';' {
                            break;
                        }
                        let value = digit.to_digit(radix).context("invalid trie reference")?;
                        reference = reference * radix as usize + value as usize;
                    }
                    self.reference(reference + 1)?;
                }
                '\\' => match characters.next().context("unterminated trie escape")? {
                    // Control characters are written as an escaped backslash and a letter.
                    '\\' => {
                        let escaped = characters.next().context("unterminated trie escape")?;
                        self.insert(match escaped {
                            'n' => '\n',
                            'r' => '\r',
                            other => other,
                        });
                    }
                    other => self.insert(other),
                },
                other => self.insert(other),
            }
        }
        // In order, a walk visits words sorted, so most need no sorting afterwards.
        for node in &mut self.nodes {
            node.children
                .sort_unstable_by_key(|(character, _)| *character);
        }
        Ok(Trie { nodes: self.nodes })
    }

    /// After a step back, digits repeat it: `5` means four more steps.
    fn back_steps(
        &mut self,
        characters: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> Result<()> {
        while let Some(character) = characters.peek().copied() {
            match character {
                '<' => self.back(1)?,
                '2'..='9' => self.back(character as usize - '1' as usize)?,
                _ => break,
            }
            characters.next();
        }
        Ok(())
    }

    fn add(&mut self, node: Node) -> u32 {
        let id = u32::try_from(self.nodes.len()).expect("a trie has fewer than 2^32 nodes");
        self.nodes.push(node);
        id
    }

    fn set_child(&mut self, parent: u32, character: char, node: u32) {
        let children = &mut self.nodes[parent as usize].children;
        match children.iter_mut().find(|(edge, _)| *edge == character) {
            Some(edge) => edge.1 = node,
            None => children.push((character, node)),
        }
    }

    fn insert(&mut self, character: char) {
        if self.current == END {
            // The shared leaf gains a child here, so this path needs its own copy.
            let copy = self.add(self.nodes[END as usize].clone());
            if let Some((parent, edge)) = self.path.last().copied() {
                self.set_child(parent, edge, copy);
            }
            self.current = copy;
            self.order.push(copy);
        }
        let parent = self.current;
        let next = match self.nodes[parent as usize].child(character) {
            Some(node) => node,
            None => {
                let node = self.add(Node::default());
                self.set_child(parent, character, node);
                node
            }
        };
        self.order.push(next);
        self.path.push((parent, character));
        self.current = next;
    }

    fn mark_end(&mut self) {
        if !self.nodes[self.current as usize].children.is_empty() || self.current == END {
            self.nodes[self.current as usize].end = true;
            return;
        }
        if let Some((parent, edge)) = self.path.last().copied() {
            self.set_child(parent, edge, END);
        }
        if self.order.last() == Some(&self.current) {
            self.order.pop();
        }
        self.current = END;
    }

    fn reference(&mut self, index: usize) -> Result<()> {
        let target = *self
            .order
            .get(index)
            .context("a trie reference points past the known nodes")?;
        let (parent, edge) = *self.path.last().context("a trie reference has no parent")?;
        self.set_child(parent, edge, target);
        self.order.pop();
        Ok(())
    }

    fn back(&mut self, steps: usize) -> Result<()> {
        for _ in 0..steps {
            let (parent, _) = self
                .path
                .pop()
                .context("the trie steps back past its root")?;
            self.current = parent;
        }
        Ok(())
    }
}

/// Writes words as a trie, stepping back to the root after each one.
#[cfg(test)]
pub fn encode(words: &[&str]) -> String {
    let mut text = "TrieXv3\nbase=10\n__DATA__\n".to_owned();
    for word in words {
        text.push_str(word);
        text.push('$');
        text.push_str(&"<".repeat(word.chars().count() - 1));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(data: &str) -> Vec<String> {
        let trie = Trie::parse(&format!("TrieXv3\nbase=10\n__DATA__\n{data}")).unwrap();
        let mut words = Vec::new();
        trie.for_each_word(&mut |word| words.push(word.to_owned()));
        words.sort();
        words
    }

    #[test]
    fn reads_words_and_steps_back() {
        assert_eq!(words("cat$r$3dog$"), ["car", "cat", "dog"]);
    }

    #[test]
    fn a_folded_lookup_visits_a_shared_suffix_once() {
        // Both letters lead to the same node at every level, so there are 2^64 paths.
        let levels = 64;
        let mut nodes: Vec<Node> = (1..=levels)
            .map(|next| Node {
                children: vec![('a', next), ('á', next)],
                end: false,
            })
            .collect();
        nodes.push(Node {
            end: true,
            ..Node::default()
        });
        let trie = Trie { nodes };
        let fold = |character| if character == 'á' { 'a' } else { character };
        let word = "a".repeat(levels as usize);
        assert!(trie.contains_folded(&word, fold));
        assert!(!trie.contains_folded(&format!("{word}b"), fold));
    }

    #[test]
    fn visits_parts_and_marks_the_ones_in_compounds() {
        let text = encode(&[
            "l'eau", "l'arc", "un'eau", "~eau", "!no", "gas+", "+stof", "+stof+", "+en", "a-b+",
        ]);
        let trie = Trie::parse(&text).unwrap();
        let mut parts = Vec::new();
        trie.for_each_part(&|character| !character.is_alphabetic(), &mut |part, _| {
            parts.push(part.to_owned());
        });
        parts.sort();
        parts.dedup();
        assert_eq!(
            parts,
            ["+en", "+stof", "+stof+", "arc", "eau", "gas+", "l", "un"]
        );
    }

    #[test]
    fn keeps_a_word_that_is_a_prefix_of_another() {
        assert_eq!(words("walks$$"), ["walk", "walks"]);
    }

    #[test]
    fn rejects_unknown_versions_and_broken_references() {
        assert!(Trie::parse("TrieXv9\nbase=10\n__DATA__\n").is_err());
        assert!(Trie::parse("TrieXv3\nbase=10\n__DATA__\na#99;").is_err());
        assert!(Trie::parse("TrieXv3\nbase=10\n__DATA__\na$9").is_err());
    }
}
