//! Stateful decision engine: turns key events into text replacements.
//!
//! The engine is platform independent. The Windows layer feeds it key-down
//! events and executes the returned [`Action`]s with `SendInput`. Keeping the
//! decisions here makes the whole behaviour testable without a keyboard hook.

use std::collections::VecDeque;

use crate::{
    buffer::LineBuffer,
    config::{Config, HotkeyConfig, HotkeyId, Hotkeys},
    dictionary::{best_candidate, Dictionaries},
    ignore::IgnoreList,
    keymap::{
        classify, is_cyrillic, is_token_char, is_word_char, translate_char, translate_word,
        KeyClass, KeyEvent, Lang,
    },
};

/// A change the platform layer must apply to the focused application.
///
/// The platform layer must suppress the key event that produced the action
/// (the hook returns a non-zero value) and then perform the replacement.
/// `backspaces` counts only characters that are already on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Delete `backspaces` characters before the caret and type `text`.
    Replace {
        backspaces: usize,
        text: String,
        /// Layout to activate after the replacement, when requested.
        switch_layout_to: Option<Lang>,
        /// Tap CapsLock off after the replacement (CapsLock was on when the
        /// accidental-caps correction fired).
        release_caps_lock: bool,
    },
}

/// Words ranked better than this are considered common.
pub const STRONG_RANK: u32 = 20_000;

/// A typo candidate must be this common to be applied automatically.
/// Fuzzy matches are riskier than a clean layout swap.
pub const TYPO_STRONG_RANK: u32 = 5_000;

/// Minimum rank a typo candidate needs, by length. Short words are too
/// ambiguous for fuzzy matching: one edit can turn them into many valid words.
fn typo_rank_threshold(candidate: &str) -> u32 {
    match candidate.chars().count() {
        0..=3 => 0,     // never auto-fix very short words
        4..=5 => 2_000, // only very common words
        _ => TYPO_STRONG_RANK,
    }
}

/// Rank advantage needed to overrule a word that is valid in its own layout.
pub const RANK_MARGIN: u32 = 5_000;

/// A distance-2 candidate must be at least this common…
pub const TWO_EDIT_RANK: u32 = 1_000;

/// …and beat the runner-up by this margin.
pub const TWO_EDIT_MARGIN: u32 = 1_500;

/// How many resolved words are kept for language context.
const CONTEXT_WORDS: usize = 4;

/// Longer tokens are never auto-corrected.
const MAX_WORD_CHARS: usize = 32;

/// How long after a correction a backspace counts as "user undid it".
const UNDO_WINDOW_MS: u64 = 30_000;

#[derive(Debug, Clone)]
struct Correction {
    original: String,
    corrected_len: usize,
    at_ms: u64,
    /// Buffer length just before the corrected word.
    start_len: usize,
}

#[derive(Debug)]
struct Replacement {
    text: String,
    /// `Some` when the replacement also changes the keyboard layout.
    switch_to: Option<Lang>,
    release_caps_lock: bool,
}

/// The heart of RustSwitcher.
#[derive(Debug)]
pub struct Engine {
    buffer: LineBuffer,
    dictionaries: Dictionaries,
    ignore: IgnoreList,
    config: Config,
    hotkeys: Hotkeys,
    context: VecDeque<Lang>,
    active_app_excluded: bool,
    last_correction: Option<Correction>,
    caps_lock_on: bool,
    last_lang: Option<Lang>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        let hotkeys = parse_hotkeys_or_default(&config);
        Self {
            buffer: LineBuffer::default(),
            dictionaries: Dictionaries::embedded(),
            ignore: IgnoreList::default(),
            config,
            hotkeys,
            context: VecDeque::new(),
            active_app_excluded: false,
            last_correction: None,
            caps_lock_on: false,
            last_lang: None,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Applies new settings without restarting. The TTL ignore list is kept.
    pub fn update_config(&mut self, config: Config) {
        let reenabled = !self.config.general.enabled && config.general.enabled;
        self.hotkeys = parse_hotkeys_or_default(&config);
        self.config = config;
        if !self.config.general.enabled || reenabled {
            self.reset_all();
        }
    }

    /// Must be called whenever the foreground application changes.
    pub fn on_focus_changed(&mut self, exe: Option<&str>) {
        self.on_soft_reset();
        self.active_app_excluded = exe
            .map(|exe| self.config.exceptions.app_excluded(exe))
            .unwrap_or(false);
    }

    /// Called when the active keyboard layout changes.
    ///
    /// Normally the tracked text becomes unreliable and is dropped. If the
    /// tail is still a prefix of a snippet trigger (for example `/` before
    /// typing `/почта` with the rest in the Russian layout), keep it so the
    /// snippet can still fire.
    pub fn on_layout_changed(&mut self) {
        self.on_soft_reset();
    }

    /// Resets tracking unless the buffer is still building a snippet trigger.
    ///
    /// Used for transient events around layout switches (focus flicker,
    /// injected helper events, mouse clicks on the language bar).
    pub fn on_soft_reset(&mut self) {
        let chunk = self.buffer.trailing_chunk();
        let preserve =
            self.is_snippet_prefix(chunk) || self.is_snippet_prefix(self.buffer.as_str().trim());
        if preserve {
            self.context.clear();
            self.last_correction = None;
        } else {
            self.reset_all();
        }
    }

    fn is_snippet_prefix(&self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let lower = text.to_lowercase();
        self.config.snippets.items.iter().any(|item| {
            let trigger = item.trigger.trim();
            !trigger.is_empty() && trigger.to_lowercase().starts_with(&lower)
        })
    }

    /// Handles a key-down event. Returns a replacement to perform, if any.
    ///
    /// When an action is returned, the triggering key must not reach the
    /// application: the hook swallows it and the replacement text includes
    /// its character when it was printable.
    pub fn on_key(&mut self, ev: &KeyEvent, now_ms: u64) -> Option<Action> {
        self.caps_lock_on = ev.caps;
        if !self.config.general.enabled || self.active_app_excluded {
            return None;
        }
        if let Some(id) = self.hotkeys.matches(ev) {
            return self.run_hotkey(id, now_ms);
        }
        let class = classify(ev);
        // Layout-switch modifiers and Win+Space must never clear the buffer.
        // For real characters, detect a layout change from the event language
        // (the same way the platform layer observes a new HKL).
        if class != KeyClass::Modifier {
            if self.last_lang.is_some_and(|previous| previous != ev.lang) {
                self.on_layout_changed();
            }
            self.last_lang = Some(ev.lang);
        }
        match class {
            KeyClass::Char(c) => self.on_char(c, now_ms),
            KeyClass::Backspace => {
                self.on_backspace(now_ms);
                None
            }
            KeyClass::DeleteWord => {
                self.buffer.delete_word();
                self.last_correction = None;
                None
            }
            KeyClass::Enter => {
                // Ctrl+Z very often undoes our last replacement.
                if ev.ctrl && !ev.alt && ev.vk == u16::from(b'Z') {
                    self.reject_last_correction(now_ms);
                }
                let action = if !ev.ctrl && !ev.alt {
                    let token = self.buffer.trailing_chunk().to_string();
                    let snippet = self.snippet_for(&token).map(str::to_string);
                    snippet.and_then(|text| {
                        self.apply_replacement(
                            &token,
                            "",
                            '\n',
                            Replacement {
                                text,
                                switch_to: None,
                                release_caps_lock: false,
                            },
                            now_ms,
                        )
                    })
                } else {
                    None
                };
                self.reset_all();
                action
            }
            KeyClass::Reset(_) => {
                // Ctrl+Z very often undoes our last replacement.
                if ev.ctrl && !ev.alt && ev.vk == u16::from(b'Z') {
                    self.reject_last_correction(now_ms);
                }
                self.reset_all();
                None
            }
            KeyClass::Modifier => None,
        }
    }

    /// Forgets the tracked text (focus change, unsupported layout, failed
    /// input injection).
    pub fn on_reset(&mut self) {
        self.reset_all();
    }

    fn on_char(&mut self, c: char, now_ms: u64) -> Option<Action> {
        if is_token_char(c) {
            self.buffer.push(c);
            return None;
        }
        // The separator ends the token.
        let raw = self.buffer.trailing_token().to_string();
        let chunk = self.buffer.trailing_chunk().to_string();
        self.buffer.push(c);
        // First try the whole run: a trailing '.' or ',' may be a converted
        // letter (ю, б) and must be translated with the rest. The snippet
        // match uses the unstripped trailing chunk so leading symbols stay
        // part of the trigger.
        if let Some(action) = self.finish_token(&raw, &chunk, "", c, now_ms) {
            return Some(action);
        }
        if raw.is_empty() {
            return None;
        }
        // Otherwise keep trailing punctuation out of the token, so `ghbdtn,`
        // converts the word and keeps the comma.
        let core_len = raw.trim_end_matches(|ch: char| !is_word_char(ch)).len();
        if core_len == raw.len() {
            return None;
        }
        let (token, trailing) = raw.split_at(core_len);
        if token.is_empty() {
            return None;
        }
        self.finish_token(token, &chunk, trailing, c, now_ms)
    }

    fn on_backspace(&mut self, now_ms: u64) {
        self.buffer.backspace();
        let Some(correction) = self.last_correction.clone() else {
            return;
        };
        let len = self.buffer.len_chars();
        let edited_corrected_word = len < correction.start_len + correction.corrected_len;
        if edited_corrected_word && now_ms <= correction.at_ms.saturating_add(UNDO_WINDOW_MS) {
            // The user rejected the correction: leave the original word alone
            // for the TTL of the ignore list.
            self.reject_last_correction(now_ms);
        } else if now_ms > correction.at_ms.saturating_add(UNDO_WINDOW_MS) {
            self.last_correction = None;
        }
    }

    /// Adds the word behind the last correction to the temporary ignore list.
    fn reject_last_correction(&mut self, now_ms: u64) {
        if let Some(correction) = self.last_correction.take() {
            if now_ms <= correction.at_ms.saturating_add(UNDO_WINDOW_MS) {
                self.ignore.insert(&correction.original, now_ms);
            }
        }
    }

    fn finish_token(
        &mut self,
        token: &str,
        chunk: &str,
        trailing: &str,
        boundary: char,
        now_ms: u64,
    ) -> Option<Action> {
        // Snippet triggers are matched against the full typed chunk before
        // any trailing-punctuation split. On space they expand; on other
        // boundaries they are simply never auto-translated.
        if !chunk.is_empty() && self.snippet_for(chunk).is_some() {
            if boundary == ' ' {
                let snippet = self.snippet_for(chunk).map(str::to_string);
                if let Some(text) = snippet {
                    return self.apply_replacement(
                        chunk,
                        "",
                        boundary,
                        Replacement {
                            text,
                            switch_to: None,
                            release_caps_lock: false,
                        },
                        now_ms,
                    );
                }
            }
            self.last_correction = None;
            return None;
        }
        let Some(replacement) = self.decide(token, false, now_ms) else {
            self.last_correction = None;
            return None;
        };
        self.apply_replacement(token, trailing, boundary, replacement, now_ms)
    }

    fn apply_replacement(
        &mut self,
        token: &str,
        trailing: &str,
        boundary: char,
        Replacement {
            text,
            switch_to,
            release_caps_lock,
        }: Replacement,
        now_ms: u64,
    ) -> Option<Action> {
        let removed_on_screen = token.chars().count() + trailing.chars().count();
        // The boundary key has not reached the application yet: the hook
        // swallows it and `full_text` re-types it. Therefore only the token
        // and the trailing symbols are erased on screen, while the tracked
        // buffer also loses the boundary character it optimistically
        // recorded.
        let corrected_len = text.chars().count();
        let mut full_text = text;
        full_text.push_str(trailing);
        full_text.push(boundary);
        let on_screen = format!("{token}{trailing}");
        // Erase and re-type only from the first differing character: the
        // shared prefix stays untouched and the replacement flickers less.
        let (backspaces, inject_text) = minimal_replacement(&on_screen, &full_text);
        if backspaces == 0 && inject_text.is_empty() {
            self.last_correction = None;
            return None;
        }
        self.buffer.replace_tail(removed_on_screen + 1, &full_text);
        self.last_correction = Some(Correction {
            original: token.to_string(),
            corrected_len,
            at_ms: now_ms,
            start_len: self
                .buffer
                .len_chars()
                .saturating_sub(full_text.chars().count()),
        });
        Some(Action::Replace {
            backspaces,
            text: inject_text,
            switch_layout_to: if self.config.general.switch_layout {
                switch_to
            } else {
                None
            },
            release_caps_lock,
        })
    }

    /// Looks up a snippet replacement for the exact typed token
    /// (case-insensitively).
    fn snippet_for(&self, token: &str) -> Option<&str> {
        let token = token.trim();
        if token.is_empty() {
            return None;
        }
        self.config.snippets.items.iter().find_map(|item| {
            let trigger = item.trigger.trim();
            if !trigger.is_empty()
                && trigger
                    .chars()
                    .flat_map(char::to_lowercase)
                    .eq(token.chars().flat_map(char::to_lowercase))
            {
                Some(item.replacement.as_str())
            } else {
                None
            }
        })
    }

    fn decide(&mut self, word: &str, partial: bool, now_ms: u64) -> Option<Replacement> {
        let len = word.chars().count();
        if len == 0 || len > MAX_WORD_CHARS {
            return None;
        }
        // A snippet trigger is never auto-translated or typo-corrected, even
        // when no snippet fires (for example on a punctuation boundary).
        if self.snippet_for(word).is_some() {
            return None;
        }
        let lower = word.to_lowercase();
        if self.config.exceptions.word_excluded(&lower) {
            return None;
        }
        if self.ignore.contains(&lower, now_ms) {
            return None;
        }
        if let Some(text) = caps_fix_candidate(
            word,
            self.config.general.fix_caps_lock,
            self.config.general.fix_all_caps,
        ) {
            return Some(Replacement {
                text,
                switch_to: None,
                release_caps_lock: self.caps_lock_on,
            });
        }
        let typed_lang = script_lang(word)?;
        if len == 1 {
            return None;
        }
        // Acronyms such as "USA" are almost never layout mistakes.
        if len > 2 && word.chars().all(|c| c.is_uppercase()) {
            return None;
        }

        let allow_switch = self.config.general.auto_switch;
        let allow_typo = self.config.general.auto_fix_typos;
        let other = typed_lang.other();
        let typed_dict = self.dictionaries.get(typed_lang);
        let other_dict = self.dictionaries.get(other);
        let typed_rank = typed_dict.rank(&lower);
        let Some(converted) = translate_word(word, typed_lang, other) else {
            return self.keep(typed_lang);
        };
        let converted_lower = converted.to_lowercase();
        let converted_rank = other_dict.rank(&converted_lower);
        let context = self.context_lang();

        match (typed_rank, converted_rank) {
            (Some(typed), Some(conv)) => {
                let converted_is_better = conv.saturating_add(RANK_MARGIN) < typed;
                if allow_switch
                    && converted_is_better
                    && (context == Some(other) || conv < STRONG_RANK)
                {
                    self.push_context(other);
                    Some(Replacement {
                        text: converted,
                        switch_to: Some(other),
                        release_caps_lock: false,
                    })
                } else {
                    self.keep(typed_lang)
                }
            }
            (Some(_), None) => self.keep(typed_lang),
            (None, Some(conv)) => {
                if !allow_switch {
                    return self.keep(typed_lang);
                }
                // Do not convert a word that may still be incomplete.
                if partial && typed_dict.has_prefix(&lower) && conv >= STRONG_RANK {
                    return self.keep(typed_lang);
                }
                self.push_context(other);
                Some(Replacement {
                    text: converted,
                    switch_to: Some(other),
                    release_caps_lock: false,
                })
            }
            (None, None) => {
                if !allow_typo {
                    return self.keep(typed_lang);
                }
                if let Some(replacement) =
                    self.one_edit_fix(word, &lower, &converted_lower, typed_lang, allow_switch)
                {
                    return Some(replacement);
                }
                self.try_two_edit(word, &lower, typed_lang)
            }
        }
    }

    /// Distance-1 dictionary correction (substitutions, insertions,
    /// deletions and adjacent transpositions).
    fn one_edit_fix(
        &mut self,
        word: &str,
        lower: &str,
        converted_lower: &str,
        typed_lang: Lang,
        allow_switch: bool,
    ) -> Option<Replacement> {
        // Tokens that contain layout symbols such as `[` are handled by the
        // literal layout translation above, not by fuzzy matching.
        if !word.chars().all(is_word_char) {
            return None;
        }
        let other = typed_lang.other();
        let typed_candidate = best_candidate(self.dictionaries.get(typed_lang), lower);
        let converted_candidate = if allow_switch {
            best_candidate(self.dictionaries.get(other), converted_lower)
        } else {
            None
        };
        let (text, switch_to, resolved) = match (typed_candidate, converted_candidate) {
            (Some(typed), Some(converted)) => {
                if typed.rank.saturating_add(RANK_MARGIN) < converted.rank
                    && typed.rank < typo_rank_threshold(&typed.word)
                {
                    (apply_case(word, &typed.word), None, typed_lang)
                } else if converted.rank.saturating_add(RANK_MARGIN) < typed.rank
                    && converted.rank < typo_rank_threshold(&converted.word)
                {
                    (apply_case(word, &converted.word), Some(other), other)
                } else {
                    return None;
                }
            }
            (Some(candidate), None) if candidate.rank < typo_rank_threshold(&candidate.word) => {
                (apply_case(word, &candidate.word), None, typed_lang)
            }
            (None, Some(candidate)) if candidate.rank < typo_rank_threshold(&candidate.word) => {
                (apply_case(word, &candidate.word), Some(other), other)
            }
            _ => return None,
        };
        self.push_context(resolved);
        Some(Replacement {
            text,
            switch_to,
            release_caps_lock: false,
        })
    }

    /// Distance-2 correction, only for sufficiently long words with a clearly
    /// dominant, common candidate.
    fn try_two_edit(&mut self, word: &str, lower: &str, typed_lang: Lang) -> Option<Replacement> {
        let enabled = self.config.general.two_edit_correction;
        let min_len = self.config.general.two_edit_min_len as usize;
        if !enabled || lower.chars().count() < min_len || !word.chars().all(is_word_char) {
            return self.keep(typed_lang);
        }
        let candidates = self
            .dictionaries
            .get(typed_lang)
            .two_edit_candidates(lower, 8);
        let Some(best) = candidates.first() else {
            return self.keep(typed_lang);
        };
        let runner_up = candidates
            .get(1)
            .map(|candidate| candidate.rank)
            .unwrap_or(u32::MAX);
        if best.rank < TWO_EDIT_RANK && best.rank.saturating_add(TWO_EDIT_MARGIN) < runner_up {
            self.push_context(typed_lang);
            Some(Replacement {
                text: apply_case(word, &best.word),
                switch_to: None,
                release_caps_lock: false,
            })
        } else {
            self.keep(typed_lang)
        }
    }

    fn run_hotkey(&mut self, id: HotkeyId, now_ms: u64) -> Option<Action> {
        match id {
            HotkeyId::FixLastWord => self.fix_last_word(now_ms),
            HotkeyId::FixFragment => self.fix_region(true),
            HotkeyId::SwitchBuffer => self.fix_region(false),
        }
    }

    /// Literal layout translation of the last token: `kfa` becomes `лаф`.
    ///
    /// This deliberately does not run the fuzzy dictionary correction: the
    /// hotkey means "I typed in the wrong layout, translate what I wrote".
    /// Pressing it again translates back.
    fn fix_last_word(&mut self, _now_ms: u64) -> Option<Action> {
        let token = self.buffer.trailing_token().to_string();
        if token.is_empty() {
            return None;
        }
        let from = region_lang(&token)?;
        let to = from.other();
        let translated = translate_text(&token, from, to);
        if translated == token {
            return None;
        }
        let (backspaces, text) = minimal_replacement(&token, &translated);
        self.buffer.replace_tail(token.chars().count(), &translated);
        self.push_context(to);
        self.last_correction = None;
        Some(Action::Replace {
            backspaces,
            text,
            switch_layout_to: if self.config.general.switch_layout {
                Some(to)
            } else {
                None
            },
            release_caps_lock: false,
        })
    }

    fn fix_region(&mut self, fragment: bool) -> Option<Action> {
        let region = if fragment {
            self.buffer.trailing_fragment()
        } else {
            self.buffer.as_str()
        }
        .to_string();
        if region.is_empty() {
            return None;
        }
        let from = region_lang(&region)?;
        let to = from.other();
        let translated = translate_text(&region, from, to);
        if translated == region {
            return None;
        }
        let (backspaces, text) = minimal_replacement(&region, &translated);
        self.buffer
            .replace_tail(region.chars().count(), &translated);
        self.push_context(to);
        self.last_correction = None;
        Some(Action::Replace {
            backspaces,
            text,
            switch_layout_to: if self.config.general.switch_layout {
                Some(to)
            } else {
                None
            },
            release_caps_lock: false,
        })
    }

    fn keep(&mut self, lang: Lang) -> Option<Replacement> {
        self.push_context(lang);
        None
    }

    fn push_context(&mut self, lang: Lang) {
        if self.context.len() == CONTEXT_WORDS {
            self.context.pop_front();
        }
        self.context.push_back(lang);
    }

    fn context_lang(&self) -> Option<Lang> {
        let mut words = self.context.iter().rev();
        let last = *words.next()?;
        match words.next() {
            Some(previous) if *previous != last => None,
            _ => Some(last),
        }
    }

    fn reset_all(&mut self) {
        self.buffer.clear();
        self.context.clear();
        self.last_correction = None;
        self.last_lang = None;
    }
}

fn parse_hotkeys_or_default(config: &Config) -> Hotkeys {
    config.hotkeys.parse().unwrap_or_else(|_| {
        HotkeyConfig::default()
            .parse()
            .expect("default hotkeys must be valid")
    })
}

/// Language of a word, inferred from its script. Mixed-script words are
/// rejected.
fn script_lang(word: &str) -> Option<Lang> {
    let mut found = None;
    for c in word.chars().filter(|c| c.is_alphabetic()) {
        let lang = if c.is_ascii_alphabetic() {
            Lang::En
        } else if is_cyrillic(c) {
            Lang::Ru
        } else {
            return None;
        };
        match found {
            None => found = Some(lang),
            Some(previous) if previous != lang => return None,
            _ => {}
        }
    }
    found
}

/// Dominant language of a text region (fragment or whole buffer).
fn region_lang(text: &str) -> Option<Lang> {
    let latin = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let cyrillic = text.chars().filter(|c| is_cyrillic(*c)).count();
    if latin > cyrillic {
        Some(Lang::En)
    } else if cyrillic > latin {
        Some(Lang::Ru)
    } else {
        None
    }
}

fn translate_text(text: &str, from: Lang, to: Lang) -> String {
    text.chars()
        .map(|c| translate_char(c, from, to).unwrap_or(c))
        .collect()
}

/// Shortest erase-and-type sequence that turns `current` into `target`.
///
/// Backspaces can only delete at the caret, so the unchanged prefix is kept
/// and everything after it is replaced. This is what keeps a hotkey
/// replacement from visibly erasing characters that do not change.
fn minimal_replacement(current: &str, target: &str) -> (usize, String) {
    let prefix = current
        .chars()
        .zip(target.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let backspaces = current.chars().count().saturating_sub(prefix);
    let text = target.chars().skip(prefix).collect();
    (backspaces, text)
}

/// Recognises the two accidental-CapsLock patterns and returns the intended
/// title-case word:
/// - `пРИВЕТ` / `hELLO` (first lowercase, rest uppercase) when
///   `fix_accidental` is enabled;
/// - `ПРИВЕТ` / `HELLO` (all uppercase) when `fix_all_caps` is enabled.
fn caps_fix_candidate(word: &str, fix_accidental: bool, fix_all_caps: bool) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 2 || !chars.iter().all(|c| is_word_char(*c)) {
        return None;
    }
    let first = chars[0];
    let rest = &chars[1..];
    let accidental =
        fix_accidental && first.is_lowercase() && rest.iter().all(|c| c.is_uppercase());
    let all_upper = fix_all_caps && chars.iter().all(|c| c.is_uppercase());
    if !accidental && !all_upper {
        return None;
    }
    let mut fixed = String::with_capacity(word.len());
    fixed.extend(first.to_uppercase());
    for c in rest {
        fixed.extend(c.to_lowercase());
    }
    Some(fixed)
}

/// Re-applies the capitalisation pattern of `original` to `candidate`.
fn apply_case(original: &str, candidate: &str) -> String {
    let letters: Vec<char> = original.chars().filter(|c| c.is_alphabetic()).collect();
    let all_upper = letters.len() > 1 && letters.iter().all(|c| c.is_uppercase());
    let first_upper = original
        .chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| c.is_uppercase());
    if all_upper {
        candidate.to_uppercase()
    } else if first_upper {
        let mut chars = candidate.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        }
    } else {
        candidate.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{self, vk, KeyEvent};

    fn engine() -> Engine {
        Engine::new(Config::default())
    }

    fn press(engine: &mut Engine, c: char, lang: Lang, now: &mut u64) -> Option<Action> {
        let (key, shift) = if c == ' ' {
            (vk::SPACE, false)
        } else {
            keymap::vk_for_char(c, lang).expect("character must exist in the layout")
        };
        let event = KeyEvent {
            shift,
            ..KeyEvent::plain(key, lang)
        };
        *now += 10;
        engine.on_key(&event, *now)
    }

    fn type_text(engine: &mut Engine, text: &str, lang: Lang, now: &mut u64) -> Vec<Action> {
        text.chars()
            .filter_map(|c| press(engine, c, lang, now))
            .collect()
    }

    fn replace(backspaces: usize, text: &str, switch: Option<Lang>) -> Action {
        Action::Replace {
            backspaces,
            text: text.to_string(),
            switch_layout_to: switch,
            release_caps_lock: false,
        }
    }

    fn alt_shift_events(lang: Lang) -> [KeyEvent; 4] {
        [
            KeyEvent {
                alt: true,
                ..KeyEvent::plain(vk::LMENU, lang)
            },
            KeyEvent {
                alt: true,
                shift: true,
                ..KeyEvent::plain(vk::LSHIFT, lang)
            },
            KeyEvent {
                alt: true,
                ..KeyEvent::plain(vk::LSHIFT, lang)
            },
            KeyEvent::plain(vk::LMENU, lang),
        ]
    }

    #[test]
    fn wrong_layout_word_is_replaced() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdtn ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(6, "привет ", Some(Lang::Ru))]);
    }

    #[test]
    fn russian_layout_typed_as_english() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "руддщ ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(5, "hello ", Some(Lang::En))]);
    }

    #[test]
    fn valid_english_phrase_is_kept() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "hearts of iron ", Lang::En, &mut now);
        assert!(actions.is_empty(), "unexpected actions: {actions:?}");
    }

    #[test]
    fn mixed_language_start_is_handled_with_context() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "ye ghbdtn ", Lang::En, &mut now);
        assert_eq!(
            actions,
            vec![
                replace(2, "ну ", Some(Lang::Ru)),
                replace(6, "привет ", Some(Lang::Ru)),
            ]
        );
    }

    #[test]
    fn combined_layout_and_typo_is_fixed() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdyn ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(6, "привет ", Some(Lang::Ru))]);
    }

    #[test]
    fn exception_words_are_never_touched() {
        let mut config = Config::default();
        config.exceptions.words = vec!["ghbdtn".to_string()];
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdtn ", Lang::En, &mut now);
        assert!(actions.is_empty());
    }

    #[test]
    fn excluded_apps_are_ignored_until_focus_changes() {
        let mut config = Config::default();
        config.exceptions.apps = vec!["game.exe".to_string()];
        let mut engine = Engine::new(config);
        let mut now = 0;
        engine.on_focus_changed(Some("game.exe"));
        assert!(type_text(&mut engine, "ghbdtn ", Lang::En, &mut now).is_empty());
        engine.on_focus_changed(Some("notepad.exe"));
        assert_eq!(
            type_text(&mut engine, "ghbdtn ", Lang::En, &mut now),
            vec![replace(6, "привет ", Some(Lang::Ru))]
        );
    }

    #[test]
    fn undo_ignores_the_word_for_the_ttl() {
        let mut engine = engine();
        let mut now = 0;
        assert_eq!(
            type_text(&mut engine, "ghbdtn ", Lang::En, &mut now),
            vec![replace(6, "привет ", Some(Lang::Ru))]
        );
        for _ in 0..7 {
            now += 10;
            engine.on_key(&KeyEvent::plain(vk::BACK, Lang::En), now);
        }
        assert!(type_text(&mut engine, "ghbdtn ", Lang::En, &mut now).is_empty());
        now += 10 * 60 * 1000 + 1;
        assert_eq!(
            type_text(&mut engine, "ghbdtn ", Lang::En, &mut now),
            vec![replace(6, "привет ", Some(Lang::Ru))]
        );
    }

    #[test]
    fn ctrl_z_rejects_the_correction_for_the_ttl() {
        let mut engine = engine();
        let mut now = 0;
        assert_eq!(
            type_text(&mut engine, "ghbdtn ", Lang::En, &mut now),
            vec![replace(6, "привет ", Some(Lang::Ru))]
        );
        let undo = KeyEvent {
            ctrl: true,
            ..KeyEvent::plain(u16::from(b'Z'), Lang::En)
        };
        now += 10;
        assert_eq!(engine.on_key(&undo, now), None);
        assert!(type_text(&mut engine, "ghbdtn ", Lang::En, &mut now).is_empty());
    }

    #[test]
    fn pause_toggles_the_last_hotkey_fix() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "ghbdtn", Lang::En, &mut now).is_empty());
        let pause = KeyEvent::plain(vk::PAUSE, Lang::En);
        now += 10;
        assert_eq!(
            engine.on_key(&pause, now),
            Some(replace(6, "привет", Some(Lang::Ru)))
        );
        now += 10;
        assert_eq!(
            engine.on_key(&pause, now),
            Some(replace(6, "ghbdtn", Some(Lang::En)))
        );
    }

    #[test]
    fn fragment_hotkey_translates_after_punctuation() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "hi, ghbdtn", Lang::En, &mut now).is_empty());
        let ctrl_pause = KeyEvent {
            ctrl: true,
            ..KeyEvent::plain(vk::PAUSE, Lang::En)
        };
        now += 10;
        assert_eq!(
            engine.on_key(&ctrl_pause, now),
            Some(replace(6, "привет", Some(Lang::Ru)))
        );
    }

    #[test]
    fn buffer_hotkey_translates_everything() {
        let mut config = Config::default();
        config.general.auto_switch = false;
        config.general.auto_fix_typos = false;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "ghbdtn rfr", Lang::En, &mut now).is_empty());
        let shift_pause = KeyEvent {
            shift: true,
            ..KeyEvent::plain(vk::PAUSE, Lang::En)
        };
        now += 10;
        assert_eq!(
            engine.on_key(&shift_pause, now),
            Some(replace(10, "привет как", Some(Lang::Ru)))
        );
    }

    #[test]
    fn replacement_does_not_eat_the_previous_word() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "abc ghbdtn ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(6, "привет ", Some(Lang::Ru))]);
        assert_eq!(engine.buffer.as_str(), "abc привет ");
    }

    #[test]
    fn short_valid_words_are_kept() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "of he da ", Lang::En, &mut now).is_empty());
        assert!(type_text(&mut engine, "ну ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn default_slang_exceptions_are_kept() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "хз ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn profanity_is_not_mangled() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "бля ", Lang::Ru, &mut now).is_empty());
        assert!(type_text(&mut engine, "ебать ", Lang::Ru, &mut now).is_empty());
        assert!(type_text(&mut engine, "хуйня ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn typo_threshold_depends_on_length() {
        assert_eq!(typo_rank_threshold("кот"), 0);
        assert_eq!(typo_rank_threshold("слово"), 2_000);
        assert_eq!(typo_rank_threshold("привет"), TYPO_STRONG_RANK);
    }

    #[test]
    fn ambiguous_short_words_are_left_alone() {
        let mut engine = engine();
        let mut now = 0;
        // "дмо" is one edit away from "дом", but three-letter fuzzy matches
        // are disabled entirely.
        let actions = type_text(&mut engine, "дмо ", Lang::Ru, &mut now);
        assert!(actions.is_empty(), "unexpected actions: {actions:?}");
    }

    #[test]
    fn pause_translates_literally() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "kfa", Lang::En, &mut now).is_empty());
        let pause = KeyEvent::plain(vk::PAUSE, Lang::En);
        now += 10;
        assert_eq!(
            engine.on_key(&pause, now),
            Some(replace(3, "лаф", Some(Lang::Ru)))
        );
    }

    #[test]
    fn layout_symbols_stay_inside_the_token() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "[jkjlyj ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(7, "холодно ", Some(Lang::Ru))]);
    }

    #[test]
    fn trailing_punctuation_is_not_converted() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdtn, ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(7, "привет, ", Some(Lang::Ru))]);
    }

    #[test]
    fn two_edit_correction_fixes_long_words() {
        let mut engine = engine();
        let mut now = 0;
        let actions = type_text(&mut engine, "спасибаа ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(2, "о ", None)]);
    }

    #[test]
    fn two_edit_correction_can_be_disabled() {
        let mut config = Config::default();
        config.general.two_edit_correction = false;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "спасибаа ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn two_edit_correction_respects_min_length() {
        let mut config = Config::default();
        config.general.two_edit_min_len = 9;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "спасибаа ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn slang_is_left_alone() {
        let mut engine = engine();
        let mut now = 0;
        for word in ["крутяк", "кайф", "фигня"] {
            let actions = type_text(&mut engine, &format!("{word} "), Lang::Ru, &mut now);
            assert!(actions.is_empty(), "{word}: unexpected actions {actions:?}");
        }
    }

    #[test]
    fn fragment_hotkey_roundtrips() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "hi, ghbdtn", Lang::En, &mut now).is_empty());
        let ctrl_pause = KeyEvent {
            ctrl: true,
            ..KeyEvent::plain(vk::PAUSE, Lang::En)
        };
        now += 10;
        assert_eq!(
            engine.on_key(&ctrl_pause, now),
            Some(replace(6, "привет", Some(Lang::Ru)))
        );
        now += 10;
        assert_eq!(
            engine.on_key(&ctrl_pause, now),
            Some(replace(6, "ghbdtn", Some(Lang::En)))
        );
    }

    #[test]
    fn minimal_replacement_keeps_the_common_prefix() {
        assert_eq!(
            minimal_replacement("спасибаа", "спасибо"),
            (2, "о".to_string())
        );
        assert_eq!(
            minimal_replacement("ghbdtn", "привет"),
            (6, "привет".to_string())
        );
        assert_eq!(minimal_replacement("abc", "abc"), (0, String::new()));
    }

    #[test]
    fn snippet_expands_on_space_before_layout_switch() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "ghbdtn".to_string(),
            replacement: "сниппет".to_string(),
        });
        assert!(!config.exceptions.word_excluded("ghbdtn"));
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdtn ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(6, "сниппет ", None)]);
        assert_eq!(engine.buffer.as_str(), "сниппет ");
    }

    #[test]
    fn snippet_expands_on_enter() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "sig".to_string(),
            replacement: "Best regards".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "sig", Lang::En, &mut now).is_empty());
        now += 10;
        let enter = KeyEvent::plain(vk::RETURN, Lang::En);
        assert_eq!(
            engine.on_key(&enter, now),
            Some(replace(3, "Best regards\n", None))
        );
        assert!(engine.buffer.is_empty());
    }

    #[test]
    fn snippet_trigger_matches_literal_typed_characters() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/очат".to_string(),
            replacement: "вав".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        // Typing `.очат` in the Russian layout must not match `/очат` just
        // because the physical keys are close or translate across layouts.
        let actions = type_text(&mut engine, ".очат ", Lang::Ru, &mut now);
        assert!(actions.is_empty(), "unexpected actions: {actions:?}");
    }

    #[test]
    fn snippet_with_leading_slash_expands_in_russian_layout() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/почта".to_string(),
            replacement: "user@example.com".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "/почта ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(6, "user@example.com ", None)]);
    }

    #[test]
    fn snippet_with_leading_slash_works_from_raw_russian_key_events() {
        // No `vk_for_char` helper here: feed the physical virtual-key codes
        // that Windows reports when typing `/почта` in the Russian layout.
        for (slash_vk, slash_shift) in [
            (vk::OEM_5, true),   // Shift + backslash key above Enter
            (vk::OEM_102, true), // Shift + ISO 102nd key
            (vk::DIVIDE, false), // NumPad divide
            (vk::DIVIDE, true),  // NumPad divide with Shift held
        ] {
            let mut config = Config::default();
            config.snippets.items.push(crate::config::Snippet {
                trigger: "/почта".to_string(),
                replacement: "user@example.com".to_string(),
            });
            let mut engine = Engine::new(config);
            let mut now = 0;
            let mut actions = Vec::new();
            let keys = [
                (slash_vk, slash_shift),
                (u16::from(b'G'), false), // п
                (u16::from(b'J'), false), // о
                (u16::from(b'X'), false), // ч
                (u16::from(b'N'), false), // т
                (u16::from(b'F'), false), // а
                (vk::SPACE, false),
            ];
            for (code, shift) in keys {
                now += 10;
                let event = KeyEvent {
                    shift,
                    ..KeyEvent::plain(code, Lang::Ru)
                };
                if let Some(action) = engine.on_key(&event, now) {
                    actions.push(action);
                }
            }
            assert_eq!(
                actions,
                vec![replace(6, "user@example.com ", None)],
                "slash vk=0x{slash_vk:02X} shift={slash_shift}"
            );
        }
    }

    #[test]
    fn accidental_caps_lock_is_fixed() {
        let mut engine = engine();
        let mut now = 0;
        assert_eq!(
            type_text(&mut engine, "пРИВЕТ ", Lang::Ru, &mut now),
            vec![replace(6, "Привет ", None)]
        );
        let actions = type_text(&mut engine, "hELLO ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(5, "Hello ", None)]);
    }

    #[test]
    fn accidental_caps_lock_can_be_disabled() {
        let mut config = Config::default();
        config.general.fix_caps_lock = false;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "пРИВЕТ ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn all_caps_word_is_kept_by_default() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "ПРИВЕТ ", Lang::Ru, &mut now).is_empty());
    }

    #[test]
    fn all_caps_word_is_fixed_when_enabled() {
        let mut config = Config::default();
        config.general.fix_all_caps = true;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert_eq!(
            type_text(&mut engine, "ПРИВЕТ ", Lang::Ru, &mut now),
            vec![replace(5, "ривет ", None)]
        );
    }

    #[test]
    fn caps_fix_releases_caps_lock_when_it_is_on() {
        let mut engine = engine();
        let mut now = 0;
        let mut actions = Vec::new();
        // Simulate real CapsLock typing: CapsLock is on, so the first
        // lowercase letter needs Shift held while all following uppercase
        // letters do not. Space is still delivered with CapsLock on.
        for (code, shift) in [
            (u16::from(b'G'), true),  // п
            (u16::from(b'H'), false), // Р
            (u16::from(b'B'), false), // И
            (u16::from(b'D'), false), // В
            (u16::from(b'T'), false), // Е
            (u16::from(b'N'), false), // Т
            (vk::SPACE, false),
        ] {
            now += 10;
            let event = KeyEvent {
                shift,
                caps: true,
                ..KeyEvent::plain(code, Lang::Ru)
            };
            if let Some(action) = engine.on_key(&event, now) {
                actions.push(action);
            }
        }
        assert_eq!(
            actions,
            vec![Action::Replace {
                backspaces: 6,
                text: "Привет ".to_string(),
                switch_layout_to: None,
                release_caps_lock: true,
            }]
        );
    }

    #[test]
    fn caps_fix_skips_exceptions_and_snippet_triggers() {
        let mut config = Config::default();
        config.exceptions.words.push("hello".to_string());
        config.snippets.items.push(crate::config::Snippet {
            trigger: "привет".to_string(),
            replacement: "snippet".to_string(),
        });
        config.general.fix_all_caps = true;
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "hELLO ", Lang::En, &mut now).is_empty());
        assert_eq!(
            type_text(&mut engine, "ПРИВЕТ ", Lang::Ru, &mut now),
            vec![replace(6, "snippet ", None)]
        );
    }

    #[test]
    fn snippet_prefix_survives_layout_switch() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/почта".to_string(),
            replacement: "user@example.com".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "/", Lang::En, &mut now).is_empty());
        assert_eq!(engine.buffer.as_str(), "/");
        engine.on_layout_changed();
        assert_eq!(engine.buffer.as_str(), "/");
        let actions = type_text(&mut engine, "почта ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(6, "user@example.com ", None)]);
    }

    #[test]
    fn layout_switch_modifier_keys_keep_snippet_prefix() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/почта".to_string(),
            replacement: "user@example.com".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "/", Lang::En, &mut now).is_empty());

        // Alt+Shift layout switch: modifier presses/releases are seen by the
        // engine before the new HKL arrives.
        let events = [
            KeyEvent {
                alt: true,
                ..KeyEvent::plain(vk::LMENU, Lang::En)
            },
            KeyEvent {
                alt: true,
                shift: true,
                ..KeyEvent::plain(vk::LSHIFT, Lang::En)
            },
            KeyEvent {
                alt: true,
                ..KeyEvent::plain(vk::LSHIFT, Lang::En)
            },
            KeyEvent::plain(vk::LMENU, Lang::En),
        ];
        for event in events {
            now += 10;
            assert_eq!(engine.on_key(&event, now), None);
        }
        assert_eq!(engine.buffer.as_str(), "/");

        engine.on_layout_changed();
        let actions = type_text(&mut engine, "почта ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(6, "user@example.com ", None)]);
    }

    #[test]
    fn win_space_layout_switch_is_not_typed_text() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/почта".to_string(),
            replacement: "user@example.com".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "/", Lang::En, &mut now).is_empty());

        let win_down = KeyEvent {
            win: true,
            ..KeyEvent::plain(vk::LWIN, Lang::En)
        };
        let space = KeyEvent {
            win: true,
            ..KeyEvent::plain(vk::SPACE, Lang::En)
        };
        let win_up = KeyEvent::plain(vk::LWIN, Lang::En);
        for event in [win_down, space, win_up] {
            now += 10;
            assert_eq!(engine.on_key(&event, now), None);
        }
        assert_eq!(engine.buffer.as_str(), "/");

        engine.on_layout_changed();
        let actions = type_text(&mut engine, "почта ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(6, "user@example.com ", None)]);
    }

    #[test]
    fn multilingual_slash_snippet_survives_layout_switch() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "/очат".to_string(),
            replacement: "вав".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "/", Lang::En, &mut now).is_empty());

        // Alt+Shift key-down/key-up sequence in the old layout.
        for event in alt_shift_events(Lang::En) {
            now += 10;
            assert_eq!(engine.on_key(&event, now), None);
        }
        // The next character arrives with the new layout; the engine must
        // detect the HKL switch itself and keep the `/` prefix.
        let actions = type_text(&mut engine, "очат ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(5, "вав ", None)]);
    }

    #[test]
    fn multilingual_word_snippet_survives_layout_switch() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "выds".to_string(),
            replacement: "пп".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        assert!(type_text(&mut engine, "вы", Lang::Ru, &mut now).is_empty());
        assert_eq!(engine.buffer.as_str(), "вы");

        for event in alt_shift_events(Lang::Ru) {
            now += 10;
            assert_eq!(engine.on_key(&event, now), None);
        }
        let actions = type_text(&mut engine, "ds ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(4, "пп ", None)]);
    }

    #[test]
    fn layout_change_resets_non_snippet_buffer() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "abc", Lang::En, &mut now).is_empty());
        engine.on_layout_changed();
        assert!(engine.buffer.is_empty());
    }

    #[test]
    fn snippet_with_leading_symbol_keeps_the_whole_trigger() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "!почта".to_string(),
            replacement: "user@example.com".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "!почта ", Lang::Ru, &mut now);
        assert_eq!(actions, vec![replace(6, "user@example.com ", None)]);
    }

    #[test]
    fn snippet_trigger_is_never_auto_translated() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "ghbdtn".to_string(),
            replacement: "сниппет".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "ghbdtn,", Lang::En, &mut now);
        assert!(actions.is_empty(), "unexpected actions: {actions:?}");
        assert_eq!(engine.buffer.as_str(), "ghbdtn,");
    }

    #[test]
    fn snippet_matching_is_case_insensitive() {
        let mut config = Config::default();
        config.snippets.items.push(crate::config::Snippet {
            trigger: "Addr".to_string(),
            replacement: "123 Main St".to_string(),
        });
        let mut engine = Engine::new(config);
        let mut now = 0;
        let actions = type_text(&mut engine, "addr ", Lang::En, &mut now);
        assert_eq!(actions, vec![replace(4, "123 Main St ", None)]);
    }

    #[test]
    fn converted_punctuation_can_be_translated_back() {
        let mut engine = engine();
        let mut now = 0;
        assert!(type_text(&mut engine, "k.,k.", Lang::En, &mut now).is_empty());
        let pause = KeyEvent::plain(vk::PAUSE, Lang::En);
        now += 10;
        assert_eq!(
            engine.on_key(&pause, now),
            Some(replace(5, "люблю", Some(Lang::Ru)))
        );
        now += 10;
        assert_eq!(
            engine.on_key(&pause, now),
            Some(replace(5, "k.,k.", Some(Lang::En)))
        );
    }
}
