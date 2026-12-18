//! Temporary word ignore list.
//!
//! When RustSwitcher corrects a word and the user immediately undoes the
//! correction and types something else, that word must not be corrected
//! again for a while. Entries expire after ten minutes by default and are
//! kept in memory only: typed text is never written to disk.

/// Default lifetime of an ignore entry: ten minutes.
pub const DEFAULT_TTL_MS: u64 = 10 * 60 * 1000;

/// Default upper bound on the number of entries.
pub const DEFAULT_MAX_ENTRIES: usize = 256;

#[derive(Debug, Clone)]
struct Entry {
    word: String,
    expires_at_ms: u64,
}

/// A TTL-based set of words that must not be auto-corrected.
#[derive(Debug, Clone)]
pub struct IgnoreList {
    ttl_ms: u64,
    max_entries: usize,
    entries: Vec<Entry>,
}

impl Default for IgnoreList {
    fn default() -> Self {
        Self::new(DEFAULT_TTL_MS, DEFAULT_MAX_ENTRIES)
    }
}

impl IgnoreList {
    pub fn new(ttl_ms: u64, max_entries: usize) -> Self {
        Self {
            ttl_ms,
            max_entries,
            entries: Vec::new(),
        }
    }

    /// Whether `word` is ignored at `now_ms`.
    pub fn contains(&self, word: &str, now_ms: u64) -> bool {
        let normalized = normalize(word);
        self.entries
            .iter()
            .any(|entry| entry.word == normalized && entry.expires_at_ms > now_ms)
    }

    /// Adds `word` with a fresh TTL. Re-inserting refreshes the entry.
    pub fn insert(&mut self, word: &str, now_ms: u64) {
        let normalized = normalize(word);
        if normalized.is_empty() {
            return;
        }
        self.prune(now_ms);
        self.entries.retain(|entry| entry.word != normalized);
        if self.entries.len() >= self.max_entries {
            if let Some(idx) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.expires_at_ms)
                .map(|(idx, _)| idx)
            {
                self.entries.swap_remove(idx);
            }
        }
        self.entries.push(Entry {
            word: normalized,
            expires_at_ms: now_ms.saturating_add(self.ttl_ms),
        });
    }

    /// Drops expired entries.
    pub fn prune(&mut self, now_ms: u64) {
        self.entries.retain(|entry| entry.expires_at_ms > now_ms);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn normalize(word: &str) -> String {
    word.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_expires_after_the_ttl() {
        let mut list = IgnoreList::new(1000, 8);
        list.insert("Привет", 10);
        assert!(list.contains("привет", 10));
        assert!(list.contains("привет", 1009));
        assert!(!list.contains("привет", 1010));
        list.prune(1010);
        assert!(list.is_empty());
    }

    #[test]
    fn normalization_is_case_and_space_insensitive() {
        let mut list = IgnoreList::default();
        list.insert("  TT ", 0);
        assert!(list.contains("tt", 0));
        assert!(!list.contains("ttt", 0));
    }

    #[test]
    fn oldest_entry_is_evicted_when_full() {
        let mut list = IgnoreList::new(1000, 2);
        list.insert("a", 0);
        list.insert("b", 1);
        list.insert("c", 2);
        assert!(!list.contains("a", 2));
        assert!(list.contains("b", 2));
        assert!(list.contains("c", 2));
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn empty_words_are_ignored() {
        let mut list = IgnoreList::default();
        list.insert("   ", 0);
        assert!(list.is_empty());
    }
}
