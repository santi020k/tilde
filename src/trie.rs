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
