//! Persistent user configuration.
//!
//! The model lives in the core so that it can be unit-tested without any
//! Windows code; reading and writing `config.toml` is the binary's job.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::keymap::{vk, KeyEvent};

/// Current config schema version.
pub const CONFIG_VERSION: u32 = 1;

/// Root of `%APPDATA%\RustSwitcher\config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub general: General,
    pub hotkeys: HotkeyConfig,
    pub exceptions: Exceptions,
    pub snippets: Snippets,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            general: General::default(),
            hotkeys: HotkeyConfig::default(),
            exceptions: Exceptions::default(),
            snippets: Snippets::default(),
        }
    }
}

/// Switches that control what RustSwitcher does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Master switch (tray "Pause" toggles the same state).
    pub enabled: bool,
    /// Automatic layout switching.
    pub auto_switch: bool,
    /// Automatic typo correction.
    pub auto_fix_typos: bool,
    /// Also switch the system layout after a correction.
    pub switch_layout: bool,
    /// Enable correction of words with two typos.
    pub two_edit_correction: bool,
    /// Minimum word length for the two-typo correction.
    pub two_edit_min_len: u32,
    /// Fix accidental CapsLock (`пРИВЕТ` → `Привет`) and release CapsLock.
    pub fix_caps_lock: bool,
    /// Also fix fully uppercase words (`ПРИВЕТ` → `Привет`) and release CapsLock.
    pub fix_all_caps: bool,
    /// UI language tag, reserved for localisation.
    pub ui_language: String,
}

impl Default for General {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_switch: true,
            auto_fix_typos: true,
            switch_layout: true,
            two_edit_correction: true,
            two_edit_min_len: 7,
            fix_caps_lock: true,
            fix_all_caps: false,
            ui_language: "ru".to_string(),
        }
    }
}

/// Hotkey specifications as written by the user, e.g. `"Ctrl+Pause"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Translate or fix the last word.
    pub fix_last_word: String,
    /// Process the fragment up to the last punctuation mark.
    pub fix_fragment: String,
    /// Translate everything in the tracked buffer.
    pub switch_buffer: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            fix_last_word: "Pause".to_string(),
            fix_fragment: "Ctrl+Pause".to_string(),
            switch_buffer: "Shift+Pause".to_string(),
        }
    }
}

impl HotkeyConfig {
    /// Parses all three specifications. An empty specification disables the
    /// hotkey.
    ///
    /// On error the tuple contains the config field name and the reason, so
    /// the settings UI can point at the right input.
    pub fn parse(&self) -> Result<Hotkeys, (&'static str, HotkeyParseError)> {
        Ok(Hotkeys {
            fix_last_word: parse_optional_hotkey(&self.fix_last_word)
                .map_err(|err| ("fix_last_word", err))?,
            fix_fragment: parse_optional_hotkey(&self.fix_fragment)
                .map_err(|err| ("fix_fragment", err))?,
            switch_buffer: parse_optional_hotkey(&self.switch_buffer)
                .map_err(|err| ("switch_buffer", err))?,
        })
    }
}

/// Words and applications RustSwitcher must leave alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exceptions {
    /// Words, slang and abbreviations that are never auto-corrected.
    pub words: Vec<String>,
    /// Executable names (`.exe`) in which RustSwitcher does not intervene.
    pub apps: Vec<String>,
}

impl Default for Exceptions {
    fn default() -> Self {
        Self {
            words: crate::defaults::BASE_EXCLUDED_WORDS
                .iter()
                .map(|word| (*word).to_string())
                .collect(),
            apps: Vec::new(),
        }
    }
}

impl Exceptions {
    /// Case-insensitive word check.
    ///
    /// Uses lazy lowercase iterators instead of allocating a lowered copy of
    /// every candidate, which keeps the per-word check cheap even with a long
    /// exception list.
    pub fn word_excluded(&self, word: &str) -> bool {
        let word = word.trim();
        self.words.iter().any(|candidate| {
            candidate
                .trim()
                .chars()
                .flat_map(char::to_lowercase)
                .eq(word.chars().flat_map(char::to_lowercase))
        })
    }

    /// Case-insensitive executable-name check. Paths are accepted on both
    /// sides and reduced to the file name.
    pub fn app_excluded(&self, exe: &str) -> bool {
        let exe = exe_name(exe).to_lowercase();
        self.apps
            .iter()
            .any(|candidate| exe_name(candidate.trim()).to_lowercase() == exe)
    }
}

fn exe_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Text expansion rules: typing `trigger` plus a space or Enter inserts
/// `replacement`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Snippets {
    #[serde(default)]
    pub items: Vec<Snippet>,
}

/// One trigger/replacement pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Snippet {
    pub trigger: String,
    pub replacement: String,
}

/// A parsed hotkey: modifiers plus one virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub vk: u16,
}

impl Hotkey {
    pub fn matches(&self, ev: &KeyEvent) -> bool {
        // Ctrl+Pause is reported as VK_CANCEL by some keyboards.
        let same_key = self.vk == ev.vk || (self.vk == vk::PAUSE && ev.vk == vk::CANCEL);
        same_key && self.ctrl == ev.ctrl && self.shift == ev.shift && self.alt == ev.alt
    }
}

/// Hotkey identifiers used by the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyId {
    FixLastWord,
    FixFragment,
    SwitchBuffer,
}

/// Parsed hotkeys, ready for matching against key events.
///
/// `None` means the hotkey is disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkeys {
    pub fix_last_word: Option<Hotkey>,
    pub fix_fragment: Option<Hotkey>,
    pub switch_buffer: Option<Hotkey>,
}

impl Hotkeys {
    /// Returns the hotkey action for this event, if any.
    pub fn matches(&self, ev: &KeyEvent) -> Option<HotkeyId> {
        let entries = [
            (HotkeyId::FixLastWord, self.fix_last_word),
            (HotkeyId::FixFragment, self.fix_fragment),
            (HotkeyId::SwitchBuffer, self.switch_buffer),
        ];
        entries.iter().find_map(|(id, hotkey)| match hotkey {
            Some(hotkey) if hotkey.matches(ev) => Some(*id),
            _ => None,
        })
    }
}

/// Error of [`parse_hotkey`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyParseError {
    /// No non-modifier key was given.
    Empty,
    /// Unknown key name.
    UnknownKey(String),
    /// More than one non-modifier key was given.
    MultipleKeys,
}

impl fmt::Display for HotkeyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeyParseError::Empty => write!(f, "no key specified"),
            HotkeyParseError::UnknownKey(name) => write!(f, "unknown key: {name}"),
            HotkeyParseError::MultipleKeys => write!(f, "more than one key specified"),
        }
    }
}

impl std::error::Error for HotkeyParseError {}

/// Parses specifications such as `"Pause"`, `"Ctrl+Pause"` or `"Shift+F9"`.
pub fn parse_hotkey(spec: &str) -> Result<Hotkey, HotkeyParseError> {
    parse(spec).unwrap_or(Err(HotkeyParseError::Empty))
}

fn parse_optional_hotkey(spec: &str) -> Result<Option<Hotkey>, HotkeyParseError> {
    if spec.trim().is_empty() {
        return Ok(None);
    }
    parse_hotkey(spec).map(Some)
}

fn parse(spec: &str) -> Option<Result<Hotkey, HotkeyParseError>> {
    if spec.trim().is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key = None;

    for part in spec
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" => alt = true,
            name => {
                let Some(vk) = key_name_to_vk(name) else {
                    return Some(Err(HotkeyParseError::UnknownKey(name.to_string())));
                };
                if key.replace(vk).is_some() {
                    return Some(Err(HotkeyParseError::MultipleKeys));
                }
            }
        }
    }

    Some(match key {
        Some(vk) => Ok(Hotkey {
            ctrl,
            shift,
            alt,
            vk,
        }),
        None => Err(HotkeyParseError::Empty),
    })
}

/// Human-readable name of a virtual key, in the format accepted by
/// [`parse_hotkey`]. Returns `None` for keys the hotkey system cannot use.
pub fn key_name(key: u16) -> Option<String> {
    Some(match key {
        vk::CANCEL | vk::PAUSE => "Pause".to_string(),
        vk::SPACE => "Space".to_string(),
        vk::RETURN => "Enter".to_string(),
        vk::TAB => "Tab".to_string(),
        vk::ESCAPE => "Esc".to_string(),
        vk::BACK => "Backspace".to_string(),
        vk::INSERT => "Insert".to_string(),
        vk::DELETE => "Delete".to_string(),
        vk::HOME => "Home".to_string(),
        vk::END => "End".to_string(),
        vk::PRIOR => "PageUp".to_string(),
        vk::NEXT => "PageDown".to_string(),
        vk::OEM_1 => ";".to_string(),
        vk::OEM_2 => "/".to_string(),
        vk::OEM_3 => "`".to_string(),
        vk::OEM_4 => "[".to_string(),
        vk::OEM_5 => "\\".to_string(),
        vk::OEM_6 => "]".to_string(),
        vk::OEM_7 => "'".to_string(),
        vk::OEM_COMMA => ",".to_string(),
        vk::OEM_PERIOD => ".".to_string(),
        vk::OEM_MINUS => "-".to_string(),
        vk::OEM_PLUS => "Plus".to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        0x41..=0x5A => char::from(key as u8).to_string(),
        0x30..=0x39 => char::from(key as u8).to_string(),
        _ => return None,
    })
}

/// Renders the modifier part of a hotkey, e.g. `"Ctrl+Shift"`.
pub fn format_modifiers(ctrl: bool, shift: bool, alt: bool) -> String {
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if shift {
        parts.push("Shift");
    }
    if alt {
        parts.push("Alt");
    }
    parts.join("+")
}

/// Renders a full hotkey, e.g. `"Ctrl+Pause"`. Returns `None` when the key has
/// no supported name.
pub fn format_hotkey(ctrl: bool, shift: bool, alt: bool, key: u16) -> Option<String> {
    let name = key_name(key)?;
    let modifiers = format_modifiers(ctrl, shift, alt);
    Some(if modifiers.is_empty() {
        name
    } else {
        format!("{modifiers}+{name}")
    })
}

fn key_name_to_vk(name: &str) -> Option<u16> {
    match name {
        "pause" | "break" => Some(vk::PAUSE),
        "space" => Some(vk::SPACE),
        "enter" | "return" => Some(vk::RETURN),
        "tab" => Some(vk::TAB),
        "esc" | "escape" => Some(vk::ESCAPE),
        "backspace" => Some(vk::BACK),
        "insert" | "ins" => Some(vk::INSERT),
        "delete" | "del" => Some(vk::DELETE),
        "home" => Some(vk::HOME),
        "end" => Some(vk::END),
        "pageup" | "pgup" => Some(vk::PRIOR),
        "pagedown" | "pgdn" => Some(vk::NEXT),
        "\\" | "backslash" => Some(vk::OEM_5),
        "/" | "slash" => Some(vk::OEM_2),
        ";" => Some(vk::OEM_1),
        "`" => Some(vk::OEM_3),
        "[" => Some(vk::OEM_4),
        "]" => Some(vk::OEM_6),
        "'" => Some(vk::OEM_7),
        "," => Some(vk::OEM_COMMA),
        "." => Some(vk::OEM_PERIOD),
        "-" => Some(vk::OEM_MINUS),
        "=" | "plus" => Some(vk::OEM_PLUS),
        _ => {
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase() as u16),
                (Some(c), None) if c.is_ascii_digit() => Some(c as u16),
                _ => name
                    .strip_prefix('f')
                    .and_then(|num| num.parse::<u16>().ok())
                    .filter(|num| (1..=12).contains(num))
                    .map(|num| vk::F1 + num - 1),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Lang;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert!(config.general.enabled);
        assert!(config.general.auto_switch);
        assert!(config.general.auto_fix_typos);
        assert!(config.general.switch_layout);
        assert!(config.general.fix_caps_lock);
        assert!(!config.general.fix_all_caps);
        assert_eq!(config.version, CONFIG_VERSION);
    }

    #[test]
    fn default_hotkeys_parse() {
        let hotkeys = Config::default().hotkeys.parse().unwrap();
        assert_eq!(
            hotkeys.fix_last_word,
            Some(Hotkey {
                ctrl: false,
                shift: false,
                alt: false,
                vk: vk::PAUSE
            })
        );
        assert!(hotkeys.fix_fragment.unwrap().ctrl);
        assert!(hotkeys.switch_buffer.unwrap().shift);
    }

    #[test]
    fn empty_hotkey_disables_the_action() {
        let mut config = Config::default();
        config.hotkeys.fix_last_word = String::new();
        let hotkeys = config.hotkeys.parse().unwrap();
        assert_eq!(hotkeys.fix_last_word, None);
        assert_eq!(hotkeys.matches(&KeyEvent::plain(vk::PAUSE, Lang::En)), None);
    }

    #[test]
    fn default_exceptions_include_slang() {
        let config = Config::default();
        assert!(config.exceptions.word_excluded("хз"));
        assert!(config.exceptions.word_excluded("ЛОЛ"));
    }

    #[test]
    fn default_exceptions_protect_terms_and_profanity() {
        let config = Config::default();
        for word in ["exe", "ctrl", "бля", "ебать", "lol"] {
            assert!(
                config.exceptions.word_excluded(word),
                "{word} must be excluded"
            );
        }
    }

    #[test]
    fn hotkey_names_roundtrip() {
        let cases = [
            (false, false, false, vk::PAUSE),
            (true, false, false, vk::PAUSE),
            (true, true, true, u16::from(b'X')),
            (false, true, false, vk::F1),
            (false, false, false, u16::from(b'7')),
        ];
        for (ctrl, shift, alt, key) in cases {
            let text = format_hotkey(ctrl, shift, alt, key).unwrap();
            assert_eq!(
                parse_hotkey(&text).unwrap(),
                Hotkey {
                    ctrl,
                    shift,
                    alt,
                    vk: key
                }
            );
        }
    }

    #[test]
    fn unknown_keys_have_no_name() {
        assert_eq!(key_name(0xFF), None);
        assert_eq!(format_hotkey(false, false, false, 0xFF), None);
        assert_eq!(format_modifiers(true, true, false), "Ctrl+Shift");
    }

    #[test]
    fn hotkey_matching_is_exact() {
        let hotkey = parse_hotkey("Ctrl+Pause").unwrap();
        let ev = KeyEvent {
            ctrl: true,
            ..KeyEvent::plain(vk::PAUSE, Lang::En)
        };
        assert!(hotkey.matches(&ev));
        assert!(!hotkey.matches(&KeyEvent::plain(vk::PAUSE, Lang::En)));
        let hotkeys = Config::default().hotkeys.parse().unwrap();
        assert_eq!(hotkeys.matches(&ev), Some(HotkeyId::FixFragment));
        assert_eq!(
            hotkeys.matches(&KeyEvent::plain(vk::PAUSE, Lang::Ru)),
            Some(HotkeyId::FixLastWord)
        );
    }

    #[test]
    fn parses_modifiers_case_insensitively() {
        let hotkey = parse_hotkey(" shift + PAUSE ").unwrap();
        assert!(hotkey.shift);
        assert_eq!(hotkey.vk, vk::PAUSE);
        assert_eq!(parse_hotkey("Ctrl+Shift+a").unwrap().vk, u16::from(b'A'));
        assert_eq!(parse_hotkey("F12").unwrap().vk, vk::F1 + 11);
    }

    #[test]
    fn rejects_bad_hotkeys() {
        assert_eq!(parse_hotkey(""), Err(HotkeyParseError::Empty));
        assert_eq!(parse_hotkey("Ctrl"), Err(HotkeyParseError::Empty));
        assert!(matches!(
            parse_hotkey("Ctrl+Nope"),
            Err(HotkeyParseError::UnknownKey(_))
        ));
        assert_eq!(parse_hotkey("A+B"), Err(HotkeyParseError::MultipleKeys));
    }

    #[test]
    fn exceptions_are_case_insensitive() {
        let mut config = Config::default();
        config.exceptions.words = vec!["TT".to_string(), "хз".to_string()];
        assert!(config.exceptions.word_excluded("tt"));
        assert!(config.exceptions.word_excluded(" ХЗ "));
        assert!(!config.exceptions.word_excluded("ttt"));

        config.exceptions.apps = vec!["Game.EXE".to_string()];
        assert!(config.exceptions.app_excluded("game.exe"));
        assert!(config.exceptions.app_excluded(r"C:\Games\GAME.EXE"));
        assert!(!config.exceptions.app_excluded("game2.exe"));
    }

    #[test]
    fn toml_roundtrip_preserves_the_config() {
        let config = Config::default();
        let serialized = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&serialized).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn partial_toml_falls_back_to_defaults() {
        let config: Config = toml::from_str("[general]\nenabled = false\n").unwrap();
        assert!(!config.general.enabled);
        assert!(config.general.auto_switch);
        assert_eq!(config.hotkeys.fix_last_word, "Pause");
        assert_eq!(config.version, CONFIG_VERSION);
        assert!(config.snippets.items.is_empty());
    }

    #[test]
    fn snippets_are_optional_and_roundtrip() {
        let inline: Config = toml::from_str(
            "[snippets]\nitems = [{ trigger = \"sig\", replacement = \"Best regards\" }]\n",
        )
        .unwrap();
        assert_eq!(inline.snippets.items.len(), 1);
        assert_eq!(inline.snippets.items[0].trigger, "sig");
        assert_eq!(inline.snippets.items[0].replacement, "Best regards");

        let mut config = Config::default();
        config.snippets.items.push(Snippet {
            trigger: "addr".to_string(),
            replacement: "123 Main St".to_string(),
        });
        let serialized = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&serialized).unwrap();
        assert_eq!(config, parsed);
    }
}
