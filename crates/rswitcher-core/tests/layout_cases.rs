//! End-to-end cases for the RU/EN layout tables.
//!
//! These are the examples the product is built around; keep them green when
//! touching `keymap.rs`.

use rswitcher_core::keymap::{
    char_for, classify, is_word_char, translate_char, translate_word, vk, KeyClass, KeyEvent, Lang,
    ResetReason,
};

fn event(vk: u16, lang: Lang) -> KeyEvent {
    KeyEvent::plain(vk, lang)
}

fn shifted(vk: u16, lang: Lang) -> KeyEvent {
    KeyEvent {
        shift: true,
        ..event(vk, lang)
    }
}

#[test]
fn wrong_layout_words_are_translated() {
    assert_eq!(
        translate_word("ghbdtn", Lang::En, Lang::Ru).as_deref(),
        Some("привет")
    );
    assert_eq!(
        translate_word("привет", Lang::Ru, Lang::En).as_deref(),
        Some("ghbdtn")
    );
    assert_eq!(
        translate_word("руддщ", Lang::Ru, Lang::En).as_deref(),
        Some("hello")
    );
    assert_eq!(
        translate_word("ye", Lang::En, Lang::Ru).as_deref(),
        Some("ну")
    );
    assert_eq!(
        translate_word("of", Lang::En, Lang::Ru).as_deref(),
        Some("ща")
    );
}

#[test]
fn combined_layout_and_typo_case_is_reachable() {
    // `ghbdyn` becomes `привнт` after the layout swap; the typo correction
    // stage then turns it into `привет`.
    assert_eq!(
        translate_word("ghbdyn", Lang::En, Lang::Ru).as_deref(),
        Some("привнт")
    );
}

#[test]
fn punctuation_follows_the_physical_key() {
    assert_eq!(translate_char('.', Lang::En, Lang::Ru), Some('ю'));
    assert_eq!(translate_char('.', Lang::Ru, Lang::En), Some('/'));
    assert_eq!(translate_char(',', Lang::En, Lang::Ru), Some('б'));
    assert_eq!(translate_char('б', Lang::Ru, Lang::En), Some(','));
    assert_eq!(translate_char('[', Lang::En, Lang::Ru), Some('х'));
    assert_eq!(translate_char('`', Lang::En, Lang::Ru), Some('ё'));
    assert_eq!(translate_char('ё', Lang::Ru, Lang::En), Some('`'));
    assert_eq!(translate_char(';', Lang::En, Lang::Ru), Some('ж'));
}

#[test]
fn case_is_preserved() {
    assert_eq!(translate_char('G', Lang::En, Lang::Ru), Some('П'));
    assert_eq!(translate_char('П', Lang::Ru, Lang::En), Some('G'));
    assert_eq!(translate_char('Ж', Lang::Ru, Lang::En), Some(':'));
}

#[test]
fn shared_characters_map_to_themselves() {
    for c in ['1', '0', '-', '=', '\\'] {
        assert_eq!(translate_char(c, Lang::En, Lang::Ru), Some(c));
    }
}

#[test]
fn unknown_characters_are_rejected() {
    assert_eq!(translate_char('ß', Lang::En, Lang::Ru), None);
    assert_eq!(translate_word("ghßdtn", Lang::En, Lang::Ru), None);
}

#[test]
fn char_reconstruction_uses_language_shift_and_caps() {
    assert_eq!(char_for(&event(u16::from(b'G'), Lang::En)), Some('g'));
    assert_eq!(char_for(&event(u16::from(b'G'), Lang::Ru)), Some('п'));
    assert_eq!(char_for(&shifted(u16::from(b'G'), Lang::En)), Some('G'));
    assert_eq!(
        char_for(&KeyEvent {
            caps: true,
            ..event(u16::from(b'G'), Lang::En)
        }),
        Some('G')
    );
    assert_eq!(
        char_for(&KeyEvent {
            caps: true,
            shift: true,
            ..event(u16::from(b'G'), Lang::En)
        }),
        Some('g')
    );
    assert_eq!(char_for(&shifted(vk::OEM_3, Lang::Ru)), Some('Ё'));
}

#[test]
fn russian_shifted_digits() {
    assert_eq!(char_for(&shifted(u16::from(b'3'), Lang::Ru)), Some('№'));
    assert_eq!(char_for(&shifted(u16::from(b'4'), Lang::Ru)), Some(';'));
    assert_eq!(char_for(&shifted(u16::from(b'3'), Lang::En)), Some('#'));
}

#[test]
fn russian_slash_physical_keys() {
    assert_eq!(char_for(&shifted(vk::OEM_5, Lang::Ru)), Some('/'));
    assert_eq!(char_for(&shifted(vk::OEM_102, Lang::Ru)), Some('/'));
    assert_eq!(char_for(&event(vk::OEM_2, Lang::Ru)), Some('.'));
    assert_eq!(char_for(&shifted(vk::OEM_2, Lang::Ru)), Some(','));
    assert_eq!(char_for(&event(vk::DIVIDE, Lang::Ru)), Some('/'));
    assert_eq!(char_for(&shifted(vk::DIVIDE, Lang::Ru)), Some('/'));
}

#[test]
fn word_characters_are_letters_only() {
    assert!(is_word_char('a'));
    assert!(is_word_char('Ж'));
    assert!(is_word_char('ё'));
    assert!(!is_word_char('1'));
    assert!(!is_word_char('-'));
    assert!(!is_word_char(' '));
}

#[test]
fn classification_of_common_keys() {
    assert_eq!(classify(&event(vk::BACK, Lang::En)), KeyClass::Backspace);
    assert_eq!(
        classify(&KeyEvent {
            ctrl: true,
            ..event(vk::BACK, Lang::En)
        }),
        KeyClass::DeleteWord
    );
    assert_eq!(classify(&event(vk::SPACE, Lang::En)), KeyClass::Char(' '));
    assert_eq!(
        classify(&event(vk::LEFT, Lang::En)),
        KeyClass::Reset(ResetReason::Navigation)
    );
    assert_eq!(
        classify(&KeyEvent {
            ctrl: true,
            ..event(u16::from(b'V'), Lang::En)
        }),
        KeyClass::Reset(ResetReason::ModifierCombo)
    );
    assert_eq!(classify(&event(vk::PAUSE, Lang::En)), KeyClass::Modifier);
    assert_eq!(classify(&event(vk::RETURN, Lang::En)), KeyClass::Enter);
    assert_eq!(
        classify(&event(0xFF, Lang::En)),
        KeyClass::Reset(ResetReason::UnsupportedKey)
    );
}
