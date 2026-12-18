//! Embedded word dictionaries backed by finite-state transducers.
//!
//! The `fst` files are compiled from permissively licensed word lists (see
//! `data/dictionaries/SOURCES.md`) and embedded into the binary. A `Map` is a
//! zero-copy view over those bytes: no heap allocation is needed at startup,
//! and only the pages that are actually queried become resident.

use std::{collections::BinaryHeap, fmt};

use fst::{
    raw::{Fst, Node},
    IntoStreamer, Map, Streamer,
};

use crate::keymap::Lang;

static RU_FST: &[u8] = include_bytes!("../../../data/dictionaries/ru.fst");
static EN_FST: &[u8] = include_bytes!("../../../data/dictionaries/en.fst");

/// One spelling candidate found by the typo search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub word: String,
    /// Dictionary rank: 0 is the most frequent word.
    pub rank: u32,
}

/// A read-only word → rank map.
pub struct Dictionary {
    map: Map<&'static [u8]>,
}

impl Dictionary {
    pub fn new(bytes: &'static [u8]) -> Self {
        Self {
            map: Map::new(bytes).expect("embedded dictionary must be a valid fst"),
        }
    }

    /// Frequency rank of `word`, if it is known.
    pub fn rank(&self, word: &str) -> Option<u32> {
        self.map.get(word.as_bytes()).map(|rank| rank as u32)
    }

    pub fn contains(&self, word: &str) -> bool {
        self.map.contains_key(word.as_bytes())
    }

    /// Whether at least one dictionary word starts with `prefix`.
    pub fn has_prefix(&self, prefix: &str) -> bool {
        let mut stream = self.map.range().ge(prefix.as_bytes()).into_stream();
        match stream.next() {
            Some((key, _)) => key.starts_with(prefix.as_bytes()),
            None => false,
        }
    }

    /// Words at Damerau-Levenshtein distance 1 (substitutions, insertions,
    /// deletions and adjacent transpositions), best ranked first.
    ///
    /// Candidates are generated explicitly and verified with exact fst
    /// lookups. This is both fast and Unicode-correct: fst's built-in
    /// Levenshtein automaton counts UTF-8 bytes, where one Cyrillic edit
    /// would already cost two.
    ///
    /// The result is bounded: only the best `limit` candidates are kept.
    pub fn typo_candidates(&self, word: &str, limit: usize) -> Vec<Candidate> {
        if limit == 0 || word.chars().count() > MAX_TYPO_CHARS {
            return Vec::new();
        }
        let mut best: BinaryHeap<(u32, String)> = BinaryHeap::new();
        let chars: Vec<char> = word.chars().collect();

        // Substitutions.
        for idx in 0..chars.len() {
            for letter in ALPHABET.chars() {
                if letter == chars[idx] {
                    continue;
                }
                let mut candidate = chars.clone();
                candidate[idx] = letter;
                check_candidate(self, &mut best, &candidate, limit);
            }
        }
        // Deletions.
        for idx in 0..chars.len() {
            let mut candidate = chars.clone();
            candidate.remove(idx);
            check_candidate(self, &mut best, &candidate, limit);
        }
        // Insertions.
        for idx in 0..=chars.len() {
            for letter in ALPHABET.chars() {
                let mut candidate = chars.clone();
                candidate.insert(idx, letter);
                check_candidate(self, &mut best, &candidate, limit);
            }
        }
        // Adjacent transpositions.
        for idx in 0..chars.len().saturating_sub(1) {
            let mut candidate = chars.clone();
            candidate.swap(idx, idx + 1);
            check_candidate(self, &mut best, &candidate, limit);
        }

        let mut out: Vec<Candidate> = best
            .into_iter()
            .map(|(rank, word)| Candidate { word, rank })
            .collect();
        out.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.word.cmp(&b.word)));
        out
    }

    /// Words at Damerau-Levenshtein distance 2 from `word`, best ranked
    /// first.
    ///
    /// The fst is walked directly: every dictionary prefix is compared with
    /// the query using a Levenshtein DP row, and branches whose best row
    /// value already exceeds two are pruned. This is Unicode-correct
    /// (characters, not UTF-8 bytes) and never enumerates the alphabet.
    ///
    /// The search is bounded by [`TWO_EDIT_NODE_BUDGET`] visited nodes so a
    /// pathological query cannot stall the keyboard hook.
    pub fn two_edit_candidates(&self, word: &str, limit: usize) -> Vec<Candidate> {
        if limit == 0 || word.chars().count() > MAX_TYPO_CHARS {
            return Vec::new();
        }
        let query: Vec<char> = word.chars().collect();
        let initial_row: Vec<usize> = (0..=query.len()).collect();
        let mut walk = EditWalk {
            dictionary: self,
            query: &query,
            original: word,
            max_distance: 2,
            node_budget: TWO_EDIT_NODE_BUDGET,
            limit,
            nodes: 0,
            best: BinaryHeap::new(),
        };
        let fst = self.map.as_fst();
        let mut key = Vec::with_capacity(32);
        walk.walk(fst, fst.root(), &initial_row, &mut key, Pending::default());

        let mut out: Vec<Candidate> = walk
            .best
            .into_iter()
            .map(|(rank, word)| Candidate { word, rank })
            .collect();
        out.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.word.cmp(&b.word)));
        out
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

fn push_bounded(heap: &mut BinaryHeap<(u32, String)>, rank: u32, word: &str, limit: usize) {
    if heap.len() < limit {
        heap.push((rank, word.to_string()));
    } else if let Some(&(worst, _)) = heap.peek() {
        if rank < worst {
            heap.pop();
            heap.push((rank, word.to_string()));
        }
    }
}

/// Letters a typo may substitute, insert or delete. Both supported layouts.
const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyzабвгдеёжзийклмнопрстуфхцчшщъыьэюя";

/// Longer words are not searched for typos.
const MAX_TYPO_CHARS: usize = 24;

fn check_candidate(
    dict: &Dictionary,
    best: &mut BinaryHeap<(u32, String)>,
    candidate: &[char],
    limit: usize,
) {
    let word: String = candidate.iter().collect();
    if let Some(rank) = dict.rank(&word) {
        push_bounded(best, rank, &word, limit);
    }
}

/// Maximum number of fst nodes visited by the two-edit search.
pub const TWO_EDIT_NODE_BUDGET: usize = 50_000;

/// Partially decoded UTF-8 character (the fst is byte-keyed).
#[derive(Clone, Copy, Default)]
struct Pending {
    bytes: [u8; 4],
    len: u8,
}

/// Depth-first walk of the dictionary trie with a Levenshtein DP row.
struct EditWalk<'a> {
    dictionary: &'a Dictionary,
    query: &'a [char],
    original: &'a str,
    max_distance: usize,
    node_budget: usize,
    limit: usize,
    nodes: usize,
    best: BinaryHeap<(u32, String)>,
}

impl EditWalk<'_> {
    fn walk<'f>(
        &mut self,
        fst: &'f Fst<&'static [u8]>,
        node: Node<'f>,
        row: &[usize],
        key: &mut Vec<u8>,
        pending: Pending,
    ) {
        if self.nodes >= self.node_budget {
            return;
        }
        self.nodes += 1;

        if node.is_final()
            && pending.len == 0
            && row
                .last()
                .is_some_and(|&distance| distance <= self.max_distance)
        {
            if let Ok(text) = std::str::from_utf8(key) {
                if text != self.original {
                    if let Some(rank) = self.dictionary.rank(text) {
                        push_bounded(&mut self.best, rank, text, self.limit);
                    }
                }
            }
        }

        for transition in node.transitions() {
            let mut next_pending = pending;
            next_pending.bytes[next_pending.len as usize] = transition.inp;
            next_pending.len += 1;
            let bytes = &next_pending.bytes[..next_pending.len as usize];
            match std::str::from_utf8(bytes) {
                Ok(text) => {
                    let Some(ch) = text.chars().next() else {
                        continue;
                    };
                    let next_row = advance_row(self.query, row, ch);
                    if next_row.iter().min().copied().unwrap_or(0) <= self.max_distance {
                        key.push(transition.inp);
                        let child = fst.node(transition.addr);
                        self.walk(fst, child, &next_row, key, Pending::default());
                        key.pop();
                    }
                }
                Err(error) if error.error_len().is_none() => {
                    key.push(transition.inp);
                    let child = fst.node(transition.addr);
                    self.walk(fst, child, row, key, next_pending);
                    key.pop();
                }
                Err(_) => {}
            }
        }
    }
}

/// One Levenshtein DP row after appending `ch` to the candidate.
fn advance_row(query: &[char], row: &[usize], ch: char) -> Vec<usize> {
    let mut next = Vec::with_capacity(row.len());
    next.push(row[0] + 1);
    for (index, query_ch) in query.iter().enumerate() {
        let cost = usize::from(*query_ch != ch);
        let value = (next[index] + 1)
            .min(row[index + 1] + 1)
            .min(row[index] + cost);
        next.push(value);
    }
    next
}

impl fmt::Debug for Dictionary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dictionary")
            .field("words", &self.map.len())
            .finish()
    }
}

/// Best typo candidate for `word`, if any.
pub(crate) fn best_candidate(dict: &Dictionary, word: &str) -> Option<Candidate> {
    dict.typo_candidates(word, 8).into_iter().next()
}

/// The RU and EN dictionaries embedded in the binary.
#[derive(Debug)]
pub struct Dictionaries {
    pub ru: Dictionary,
    pub en: Dictionary,
}

impl Dictionaries {
    pub fn embedded() -> Self {
        Self {
            ru: Dictionary::new(RU_FST),
            en: Dictionary::new(EN_FST),
        }
    }

    pub fn get(&self, lang: Lang) -> &Dictionary {
        match lang {
            Lang::Ru => &self.ru,
            Lang::En => &self.en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_dictionaries_are_loaded() {
        let dictionaries = Dictionaries::embedded();
        assert!(dictionaries.ru.len() > 1_000_000);
        assert_eq!(dictionaries.en.len(), 50_000);
    }

    #[test]
    fn known_words_and_ranks() {
        let dictionaries = Dictionaries::embedded();
        assert!(dictionaries.ru.rank("привет").is_some());
        assert!(dictionaries.en.rank("hello").is_some());
        assert!(!dictionaries.en.contains("ghbdtn"));
        assert_eq!(dictionaries.en.rank("the"), Some(0));
    }

    #[test]
    fn prefix_check() {
        let dictionaries = Dictionaries::embedded();
        assert!(dictionaries.en.has_prefix("hel"));
        assert!(!dictionaries.en.has_prefix("zzzzq"));
    }

    #[test]
    fn typo_candidates_prefer_common_words() {
        let dictionaries = Dictionaries::embedded();
        let english = dictionaries.en.typo_candidates("helo", 5);
        assert!(english.iter().any(|candidate| candidate.word == "hello"));
        let russian = dictionaries.ru.typo_candidates("привнт", 5);
        assert!(russian.iter().any(|candidate| candidate.word == "привет"));
    }

    #[test]
    fn typo_candidates_are_bounded() {
        let dictionaries = Dictionaries::embedded();
        assert!(dictionaries.ru.typo_candidates("а", 3).len() <= 3);
    }

    #[test]
    fn two_edit_candidates_find_a_double_typo() {
        let dictionaries = Dictionaries::embedded();
        let start = std::time::Instant::now();
        let candidates = dictionaries.ru.two_edit_candidates("првиет", 8);
        eprintln!("two-edit: {:?} in {:?}", candidates, start.elapsed());
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.word == "привет"),
            "{candidates:?}"
        );
    }
}
