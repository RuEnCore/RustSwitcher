//! The text RustSwitcher has seen typed since the last reset.
//!
//! We cannot read other applications' edit controls reliably, so the engine
//! reconstructs the current line from the key events it observes. Everything
//! here is plain text manipulation and therefore platform independent.

use crate::keymap::{is_token_char, is_word_char};

/// Maximum number of characters kept for the current line.
pub const DEFAULT_CAPACITY: usize = 512;

/// A bounded view of the text typed since the last reset.
#[derive(Debug, Clone)]
pub struct LineBuffer {
    text: String,
    char_count: usize,
    capacity: usize,
}

impl Default for LineBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl LineBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            text: String::with_capacity(capacity),
            char_count: 0,
            capacity,
        }
    }

    /// Appends a character, dropping the oldest ones when the capacity is
    /// exceeded.
    pub fn push(&mut self, c: char) {
        self.text.push(c);
        self.char_count += 1;
        while self.char_count > self.capacity {
            let next = self
                .text
                .char_indices()
                .nth(1)
                .map(|(idx, _)| idx)
                .unwrap_or(self.text.len());
            self.text.drain(..next);
            self.char_count -= 1;
        }
    }

    /// Removes the last character and returns it.
    pub fn backspace(&mut self) -> Option<char> {
        let c = self.text.pop()?;
        self.char_count -= 1;
        Some(c)
    }

    /// Ctrl+Backspace: drops trailing whitespace and then the previous word.
    pub fn delete_word(&mut self) {
        while self.text.chars().last().is_some_and(|c| c.is_whitespace()) {
            self.backspace();
        }
        while self.text.chars().last().is_some_and(is_word_char) {
            self.backspace();
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.char_count = 0;
    }

    /// Removes `remove_chars` characters from the end and appends `with`.
    ///
    /// Used after the engine decided to replace a word (or a whole region)
    /// that was already typed.
    pub fn replace_tail(&mut self, remove_chars: usize, with: &str) {
        for _ in 0..remove_chars.min(self.char_count) {
            self.backspace();
        }
        for c in with.chars() {
            self.push(c);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Length in characters (not bytes).
    pub fn len_chars(&self) -> usize {
        self.char_count
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The word currently being typed: the trailing run of word characters.
    pub fn trailing_word(&self) -> &str {
        let start = self
            .text
            .char_indices()
            .rev()
            .find(|(_, c)| !is_word_char(*c))
            .map(|(idx, c)| idx + c.len_utf8())
            .unwrap_or(0);
        &self.text[start..]
    }

    /// The token currently being typed: the trailing run of letters and
    /// layout-dependent symbols (`[`, `]`, `,`, `.`, ...).
    pub fn trailing_token(&self) -> &str {
        let start = self
            .text
            .char_indices()
            .rev()
            .find(|(_, c)| !is_token_char(*c))
            .map(|(idx, c)| idx + c.len_utf8())
            .unwrap_or(0);
        &self.text[start..]
    }

    /// The trailing run of non-whitespace characters, including punctuation
    /// that is not itself a layout-dependent token character (for example
    /// `!` or `@`). Snippet triggers are matched against this whole run so a
    /// leading symbol such as `/` in `/почта` stays part of the trigger.
    pub fn trailing_chunk(&self) -> &str {
        let start = self
            .text
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map(|(idx, c)| idx + c.len_utf8())
            .unwrap_or(0);
        &self.text[start..]
    }

    /// Text after the last sentence punctuation mark, used by the Ctrl+Pause
    /// hotkey.
    ///
    /// A punctuation mark only ends the fragment when it is followed by
    /// whitespace (or is a newline). Otherwise it may be a letter produced by
    /// a layout conversion (`ю` → `.`, `б` → `,`) and must not split the
    /// fragment.
    pub fn trailing_fragment(&self) -> &str {
        let chars: Vec<(usize, char)> = self.text.char_indices().collect();
        let mut start = 0;
        for (position, (byte, c)) in chars.iter().enumerate() {
            let boundary = *c == '\n'
                || (matches!(*c, ',' | '.' | '!' | '?' | ';' | ':')
                    && chars
                        .get(position + 1)
                        .is_some_and(|(_, next)| next.is_whitespace()));
            if boundary {
                start = byte + c.len_utf8();
            }
        }
        &self.text[start..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_characters_when_full() {
        let mut buffer = LineBuffer::new(3);
        for c in "abcd".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.as_str(), "bcd");
        assert_eq!(buffer.len_chars(), 3);
    }

    #[test]
    fn trimming_is_unicode_safe() {
        let mut buffer = LineBuffer::new(2);
        for c in "привет".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.as_str(), "ет");
    }

    #[test]
    fn backspace_removes_one_character() {
        let mut buffer = LineBuffer::new(16);
        for c in "прив".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.backspace(), Some('в'));
        assert_eq!(buffer.as_str(), "при");
    }

    #[test]
    fn delete_word_skips_spaces_and_the_previous_word() {
        let mut buffer = LineBuffer::new(64);
        for c in "foo bar  ".chars() {
            buffer.push(c);
        }
        buffer.delete_word();
        assert_eq!(buffer.as_str(), "foo ");
    }

    #[test]
    fn trailing_word_finds_the_current_word() {
        let mut buffer = LineBuffer::new(64);
        for c in "hearts of iron".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.trailing_word(), "iron");
        buffer.push(' ');
        assert_eq!(buffer.trailing_word(), "");
    }

    #[test]
    fn trailing_chunk_keeps_leading_punctuation() {
        let mut buffer = LineBuffer::new(64);
        for c in "привет /почта".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.trailing_chunk(), "/почта");
        buffer.push(' ');
        assert_eq!(buffer.trailing_chunk(), "");

        let mut buffer = LineBuffer::new(64);
        for c in "!почта".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.trailing_chunk(), "!почта");
    }

    #[test]
    fn trailing_fragment_starts_after_punctuation() {
        let mut buffer = LineBuffer::new(64);
        for c in "hello, world foo".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.trailing_fragment(), " world foo");
    }

    #[test]
    fn trailing_fragment_ignores_punctuation_inside_a_token() {
        let mut buffer = LineBuffer::new(64);
        for c in "k.,k.".chars() {
            buffer.push(c);
        }
        assert_eq!(buffer.trailing_fragment(), "k.,k.");
    }

    #[test]
    fn clear_resets_everything() {
        let mut buffer = LineBuffer::new(16);
        for c in "abc".chars() {
            buffer.push(c);
        }
        buffer.clear();
        assert!(buffer.is_empty());
        assert_eq!(buffer.len_chars(), 0);
    }
}
