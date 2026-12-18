//! Turning physical key events into characters.
//!
//! RustSwitcher targets the two standard Windows layouts: US QWERTY
//! (`00000409`) and Russian ЙЦУКЕН (`00000419`). The platform layer reports
//! the virtual-key code, the modifier state and the language of the layout
//! active in the foreground thread. This module reconstructs the character
//! that appears on screen and can translate it into the other layout.

/// Language of a keyboard layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    /// The other supported language.
    pub const fn other(self) -> Lang {
        match self {
            Lang::En => Lang::Ru,
            Lang::Ru => Lang::En,
        }
    }
}

/// Virtual-key codes used by RustSwitcher.
pub mod vk {
    pub const CANCEL: u16 = 0x03;
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const PAUSE: u16 = 0x13;
    pub const CAPITAL: u16 = 0x14;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const APPS: u16 = 0x5D;
    pub const DIVIDE: u16 = 0x6F;
    pub const F1: u16 = 0x70;
    pub const NUMLOCK: u16 = 0x90;
    pub const SCROLL: u16 = 0x91;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCONTROL: u16 = 0xA2;
    pub const RCONTROL: u16 = 0xA3;
    pub const LMENU: u16 = 0xA4;
    pub const RMENU: u16 = 0xA5;
    pub const OEM_1: u16 = 0xBA;
    pub const OEM_PLUS: u16 = 0xBB;
    pub const OEM_COMMA: u16 = 0xBC;
    pub const OEM_MINUS: u16 = 0xBD;
    pub const OEM_PERIOD: u16 = 0xBE;
    pub const OEM_2: u16 = 0xBF;
    pub const OEM_3: u16 = 0xC0;
    pub const OEM_4: u16 = 0xDB;
    pub const OEM_5: u16 = 0xDC;
    pub const OEM_6: u16 = 0xDD;
    pub const OEM_7: u16 = 0xDE;
    pub const OEM_102: u16 = 0xE2;
}

/// A single key-down event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub vk: u16,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub caps: bool,
    pub lang: Lang,
}

impl KeyEvent {
    /// A plain key press without any modifiers.
    pub const fn plain(vk: u16, lang: Lang) -> KeyEvent {
        KeyEvent {
            vk,
            shift: false,
            ctrl: false,
            alt: false,
            win: false,
            caps: false,
            lang,
        }
    }
}

/// What the engine should do with a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyClass {
    /// A printable character. The engine decides whether it is a word
    /// character or a word boundary.
    Char(char),
    /// Backspace.
    Backspace,
    /// Ctrl+Backspace: the whole previous word is deleted.
    DeleteWord,
    /// Enter: the current line ends here.
    Enter,
    /// The caret may have moved or the text may have changed behind our back.
    Reset(ResetReason),
    /// A modifier or a key that does not produce text.
    Modifier,
}

/// Why the tracked text buffer can no longer be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetReason {
    /// Arrows, Home/End, Delete, Tab, Escape, function keys…
    Navigation,
    /// Ctrl/Alt combination we do not track (paste, undo, cut, IME…).
    ModifierCombo,
    /// A key we have no character for (e.g. a non-RU/EN layout key).
    UnsupportedKey,
}

/// One physical key of the standard RU/EN layouts.
#[derive(Debug, Clone, Copy)]
pub struct KeyEntry {
    pub vk: u16,
    /// Character without and with Shift in the English layout.
    pub en: [char; 2],
    /// Character without and with Shift in the Russian layout.
    pub ru: [char; 2],
}

const fn key(vk: u16, en: [char; 2], ru: [char; 2]) -> KeyEntry {
    KeyEntry { vk, en, ru }
}

/// Standard Windows US QWERTY and Russian ЙЦУКЕН key positions.
///
/// The tables are the single source of truth for both directions:
/// `char_for` uses them to reconstruct typing and `translate_char` uses the
/// same key position to move a character into the other layout.
pub const KEYS: &[KeyEntry] = &[
    // Top row.
    key(vk::OEM_3, ['`', '~'], ['ё', 'Ё']),
    key(b'1' as u16, ['1', '!'], ['1', '!']),
    key(b'2' as u16, ['2', '@'], ['2', '"']),
    key(b'3' as u16, ['3', '#'], ['3', '№']),
    key(b'4' as u16, ['4', '$'], ['4', ';']),
    key(b'5' as u16, ['5', '%'], ['5', '%']),
    key(b'6' as u16, ['6', '^'], ['6', ':']),
    key(b'7' as u16, ['7', '&'], ['7', '?']),
    key(b'8' as u16, ['8', '*'], ['8', '*']),
    key(b'9' as u16, ['9', '('], ['9', '(']),
    key(b'0' as u16, ['0', ')'], ['0', ')']),
    key(vk::OEM_MINUS, ['-', '_'], ['-', '_']),
    key(vk::OEM_PLUS, ['=', '+'], ['=', '+']),
    // Upper letter row.
    key(b'Q' as u16, ['q', 'Q'], ['й', 'Й']),
    key(b'W' as u16, ['w', 'W'], ['ц', 'Ц']),
    key(b'E' as u16, ['e', 'E'], ['у', 'У']),
    key(b'R' as u16, ['r', 'R'], ['к', 'К']),
    key(b'T' as u16, ['t', 'T'], ['е', 'Е']),
    key(b'Y' as u16, ['y', 'Y'], ['н', 'Н']),
    key(b'U' as u16, ['u', 'U'], ['г', 'Г']),
    key(b'I' as u16, ['i', 'I'], ['ш', 'Ш']),
    key(b'O' as u16, ['o', 'O'], ['щ', 'Щ']),
    key(b'P' as u16, ['p', 'P'], ['з', 'З']),
    key(vk::OEM_4, ['[', '{'], ['х', 'Х']),
    key(vk::OEM_6, [']', '}'], ['ъ', 'Ъ']),
    // Home row.
    key(b'A' as u16, ['a', 'A'], ['ф', 'Ф']),
    key(b'S' as u16, ['s', 'S'], ['ы', 'Ы']),
    key(b'D' as u16, ['d', 'D'], ['в', 'В']),
    key(b'F' as u16, ['f', 'F'], ['а', 'А']),
    key(b'G' as u16, ['g', 'G'], ['п', 'П']),
    key(b'H' as u16, ['h', 'H'], ['р', 'Р']),
    key(b'J' as u16, ['j', 'J'], ['о', 'О']),
    key(b'K' as u16, ['k', 'K'], ['л', 'Л']),
    key(b'L' as u16, ['l', 'L'], ['д', 'Д']),
    key(vk::OEM_1, [';', ':'], ['ж', 'Ж']),
    key(vk::OEM_7, ['\'', '"'], ['э', 'Э']),
    // Bottom row.
    key(b'Z' as u16, ['z', 'Z'], ['я', 'Я']),
    key(b'X' as u16, ['x', 'X'], ['ч', 'Ч']),
    key(b'C' as u16, ['c', 'C'], ['с', 'С']),
    key(b'V' as u16, ['v', 'V'], ['м', 'М']),
    key(b'B' as u16, ['b', 'B'], ['и', 'И']),
    key(b'N' as u16, ['n', 'N'], ['т', 'Т']),
    key(b'M' as u16, ['m', 'M'], ['ь', 'Ь']),
    key(vk::OEM_COMMA, [',', '<'], ['б', 'Б']),
    key(vk::OEM_PERIOD, ['.', '>'], ['ю', 'Ю']),
    key(vk::OEM_2, ['/', '?'], ['.', ',']),
    key(vk::OEM_5, ['\\', '|'], ['\\', '/']),
    // ISO 102nd key (next to left Shift): also produces `/` with Shift in
    // the Russian layout.
    key(vk::OEM_102, ['\\', '|'], ['\\', '/']),
    // NumPad divide: `/` in both layouts, independent of Shift.
    key(vk::DIVIDE, ['/', '/'], ['/', '/']),
];

/// Reconstructs the character produced by a key event.
///
/// `lang` must be the language of the layout that is actually active in the
/// foreground thread; `caps` is the CapsLock state at the time of the event.
pub fn char_for(ev: &KeyEvent) -> Option<char> {
    let entry = KEYS.iter().find(|entry| entry.vk == ev.vk)?;
    let is_letter = (u16::from(b'A')..=u16::from(b'Z')).contains(&ev.vk);
    let shifted = if is_letter {
        ev.shift ^ ev.caps
    } else {
        ev.shift
    };
    let pair = match ev.lang {
        Lang::En => entry.en,
        Lang::Ru => entry.ru,
    };
    Some(pair[usize::from(shifted)])
}

/// Translates one character from the `from` layout to the `to` layout by
/// looking at the physical key it belongs to.
///
/// Returns `None` for characters that do not exist in the supported layouts.
pub fn translate_char(c: char, from: Lang, to: Lang) -> Option<char> {
    for entry in KEYS {
        let source = match from {
            Lang::En => entry.en,
            Lang::Ru => entry.ru,
        };
        if let Some(idx) = source.iter().position(|&source_c| source_c == c) {
            let target = match to {
                Lang::En => entry.en,
                Lang::Ru => entry.ru,
            };
            return Some(target[idx]);
        }
    }
    None
}

/// Translates a whole word into the other layout.
pub fn translate_word(word: &str, from: Lang, to: Lang) -> Option<String> {
    word.chars().map(|c| translate_char(c, from, to)).collect()
}

/// Whether a character belongs to a word for the purposes of RustSwitcher.
///
/// Only Latin and Cyrillic letters are word characters: digits, punctuation
/// and whitespace end the current word.
pub fn is_word_char(c: char) -> bool {
    c.is_ascii_alphabetic() || is_cyrillic(c)
}

/// Whether `c` is a Cyrillic letter supported by the Russian layout.
pub fn is_cyrillic(c: char) -> bool {
    ('а'..='я').contains(&c) || ('А'..='Я').contains(&c) || c == 'ё' || c == 'Ё'
}

/// Whether `c` can be part of a mistyped word.
///
/// Besides letters this includes layout-dependent symbols such as `[`, `]`,
/// `,`, `.`, `;`, `'`, `` ` ``, `/`: they are punctuation in one layout but
/// letters in the other, so `[jkjlyj` must be treated as one token and
/// become `холодно`.
pub fn is_token_char(c: char) -> bool {
    is_word_char(c)
        || (!c.is_alphanumeric()
            && !c.is_whitespace()
            && translate_char(c, Lang::En, Lang::Ru) != Some(c))
}

/// Finds the physical key and Shift state that produce `c` in `lang`.
///
/// Used by the hotkey capture UI and by tests.
pub fn vk_for_char(c: char, lang: Lang) -> Option<(u16, bool)> {
    for entry in KEYS {
        let pair = match lang {
            Lang::En => entry.en,
            Lang::Ru => entry.ru,
        };
        if let Some(idx) = pair.iter().position(|&table_c| table_c == c) {
            return Some((entry.vk, idx == 1));
        }
    }
    None
}

/// Classifies a key event for the engine.
pub fn classify(ev: &KeyEvent) -> KeyClass {
    use vk::*;

    match ev.vk {
        SHIFT | LSHIFT | RSHIFT | CONTROL | LCONTROL | RCONTROL | MENU | LMENU | RMENU | LWIN
        | RWIN | CAPITAL | NUMLOCK | SCROLL | PAUSE | CANCEL => return KeyClass::Modifier,
        BACK => {
            return if ev.ctrl {
                KeyClass::DeleteWord
            } else {
                KeyClass::Backspace
            };
        }
        RETURN => return KeyClass::Enter,
        TAB | ESCAPE | LEFT | RIGHT | UP | DOWN | HOME | END | PRIOR | NEXT | DELETE | INSERT => {
            return KeyClass::Reset(ResetReason::Navigation);
        }
        _ => {}
    }

    if (F1..=F1 + 23).contains(&ev.vk) {
        return KeyClass::Reset(ResetReason::Navigation);
    }

    // Win+Space is the Windows keyboard-layout switcher, not typed text.
    if ev.win && ev.vk == SPACE {
        return KeyClass::Modifier;
    }

    if ev.ctrl || ev.alt {
        return KeyClass::Reset(ResetReason::ModifierCombo);
    }

    if ev.vk == SPACE {
        return KeyClass::Char(' ');
    }

    match char_for(ev) {
        Some(c) => KeyClass::Char(c),
        None => KeyClass::Reset(ResetReason::UnsupportedKey),
    }
}
