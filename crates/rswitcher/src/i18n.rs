//! User-interface strings for Russian and English.
//!
//! The language is stored in `general.ui_language` ("ru" or "en"); anything
//! else falls back to Russian.

/// Interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Ru,
    En,
}

impl Language {
    pub fn from_tag(tag: &str) -> Self {
        if tag.eq_ignore_ascii_case("en") {
            Language::En
        } else {
            Language::Ru
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Language::Ru => "ru",
            Language::En => "en",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Language::Ru => &RU,
            Language::En => &EN,
        }
    }
}

/// Every visible string of the application.
pub struct Strings {
    pub app_name: &'static str,
    pub settings_title: &'static str,

    pub tab_main: &'static str,
    pub tab_hotkeys: &'static str,
    pub tab_exceptions: &'static str,
    pub tab_about: &'static str,
    pub tab_snippets: &'static str,

    pub enabled: &'static str,
    pub auto_switch: &'static str,
    pub fix_typos: &'static str,
    pub switch_layout: &'static str,
    pub two_edit: &'static str,
    pub fix_caps_lock: &'static str,
    pub fix_all_caps: &'static str,
    pub min_len: &'static str,
    pub ui_language: &'static str,
    pub language_ru: &'static str,
    pub language_en: &'static str,
    pub main_note: &'static str,

    pub hotkey_last: &'static str,
    pub hotkey_fragment: &'static str,
    pub hotkey_buffer: &'static str,
    pub clear: &'static str,
    pub hotkey_note: &'static str,

    pub words: &'static str,
    pub applications: &'static str,
    pub add: &'static str,
    pub remove_selected: &'static str,
    pub restore_defaults: &'static str,
    pub browse: &'static str,

    pub save: &'static str,
    pub close: &'static str,
    pub about: &'static str,
    pub report_issue: &'static str,

    pub snippet_trigger: &'static str,
    pub snippet_replacement: &'static str,
    pub snippets_list: &'static str,
    pub snippet_note: &'static str,

    pub tray_settings: &'static str,
    pub tray_pause: &'static str,
    pub tray_autostart: &'static str,
    pub tray_exit: &'static str,

    pub error_hotkey: &'static str,
    pub error_duplicate: &'static str,
    pub error_min_len: &'static str,
    pub error_save: &'static str,

    pub file_filter: &'static str,
    pub file_title: &'static str,
}

pub const RU: Strings = Strings {
    app_name: "RustSwitcher",
    settings_title: "RustSwitcher — настройки",

    tab_main: "Основные",
    tab_hotkeys: "Горячие клавиши",
    tab_exceptions: "Исключения",
    tab_about: "О программе",
    tab_snippets: "Сниппеты",

    enabled: "Включить RustSwitcher",
    auto_switch: "Автоматически переключать раскладку",
    fix_typos: "Исправлять опечатки",
    switch_layout: "Переключать раскладку ОС после исправления",
    two_edit: "Исправлять слова с двумя опечатками",
    fix_caps_lock: "Исправлять случайный CapsLock (пРИВЕТ → Привет)",
    fix_all_caps: "Сбрасывать сплошной CapsLock (ПРИВЕТ → Привет)",
    min_len: "Минимальная длина слова:",
    ui_language: "Язык интерфейса:",
    language_ru: "Русский",
    language_en: "English",
    main_note: "Все исправления выполняются локально и офлайн.\n\
                Исключения настраиваются на вкладке «Исключения».",

    hotkey_last: "Последнее слово",
    hotkey_fragment: "Фрагмент до пунктуации",
    hotkey_buffer: "Весь буфер",
    clear: "Очистить",
    hotkey_note: "Пустое поле отключает комбинацию.\nФормат: Ctrl+Shift+Pause.",

    words: "Слова",
    applications: "Приложения",
    add: "Добавить",
    remove_selected: "Удалить выбранное",
    restore_defaults: "Вернуть базовые",
    browse: "Обзор...",

    save: "Сохранить",
    close: "Закрыть",
    about: "Лёгкий и быстрый офлайн-помощник для набора на двух языках:\r\n\
            сам замечает слова, набранные не в той раскладке, поправляет\r\n\
            опечатки и меняет местами уже написанное по горячей клавише.\r\n\r\n\
            Ничего не уходит в сеть, тяжёлые модели не используются,\r\n\
            а набранный текст никогда не сохраняется на диск.\r\n\r\n\
            Что стоит знать:\r\n\
            • поддерживаются только US QWERTY и русская ЙЦУКЕН;\r\n\
            • в окнах, запущенных от администратора, замена текста не сработает;\r\n\
            • античиты в играх могут блокировать хуки и эмуляцию ввода;\r\n\
            • смену раскладки ОС уважают не все программы.",
    report_issue: "Сообщить о проблеме (GitHub)",

    snippet_trigger: "Триггер:",
    snippet_replacement: "Текст:",
    snippets_list: "Сниппеты (триггер → текст)",
    snippet_note: "Срабатывает при вводе пробела или Enter после триггера.",

    tray_settings: "Настройки",
    tray_pause: "Пауза",
    tray_autostart: "Автозапуск с Windows",
    tray_exit: "Выход",

    error_hotkey: "Некорректная комбинация в поле «{field}»: {error}",
    error_duplicate: "Комбинация «{name}» совпадает с «{other}».",
    error_min_len: "Минимальная длина слова должна быть числом от 3 до 24.",
    error_save: "Не удалось сохранить настройки:\n{error}",

    file_filter: "Исполняемые файлы (*.exe)\0*.exe\0Все файлы (*.*)\0*.*\0\0",
    file_title: "Выберите приложение",
};

pub const EN: Strings = Strings {
    app_name: "RustSwitcher",
    settings_title: "RustSwitcher Settings",

    tab_main: "General",
    tab_hotkeys: "Hotkeys",
    tab_exceptions: "Exceptions",
    tab_about: "About",
    tab_snippets: "Snippets",

    enabled: "Enable RustSwitcher",
    auto_switch: "Auto-switch layout",
    fix_typos: "Fix typos",
    switch_layout: "Switch OS layout after a correction",
    two_edit: "Fix words with two typos",
    fix_caps_lock: "Fix accidental CapsLock (hELLO → Hello)",
    fix_all_caps: "Reset all-caps words (HELLO → Hello)",
    min_len: "Minimum word length:",
    ui_language: "Interface language:",
    language_ru: "Русский",
    language_en: "English",
    main_note: "All corrections run locally and offline.\n\
                Exceptions are configured on the \"Exceptions\" tab.",

    hotkey_last: "Last word",
    hotkey_fragment: "Fragment to punctuation",
    hotkey_buffer: "Whole buffer",
    clear: "Clear",
    hotkey_note: "An empty field disables the hotkey.\nFormat: Ctrl+Shift+Pause.",

    words: "Words",
    applications: "Applications",
    add: "Add",
    remove_selected: "Remove selected",
    restore_defaults: "Restore defaults",
    browse: "Browse...",

    save: "Save",
    close: "Close",
    about: "A light and fast offline helper for typing in two languages:\r\n\
            it notices words typed in the wrong layout, fixes typos and swaps\r\n\
            already written text with a hotkey.\r\n\r\n\
            Nothing goes online, no heavy models are used,\r\n\
            and typed text is never written to disk.\r\n\r\n\
            Worth knowing:\r\n\
            • only US QWERTY and Russian ЙЦУКЕН are supported;\r\n\
            • text replacement does not work in elevated windows;\r\n\
            • anti-cheat software in games may block hooks and input emulation;\r\n\
            • not every application honours OS layout switching.",
    report_issue: "Report an issue (GitHub)",

    snippet_trigger: "Trigger:",
    snippet_replacement: "Text:",
    snippets_list: "Snippets (trigger → text)",
    snippet_note: "Fires when you type a space or Enter after the trigger.",

    tray_settings: "Settings",
    tray_pause: "Pause",
    tray_autostart: "Launch with Windows",
    tray_exit: "Exit",

    error_hotkey: "Invalid hotkey in \"{field}\": {error}",
    error_duplicate: "Hotkey \"{name}\" duplicates \"{other}\".",
    error_min_len: "Minimum word length must be a number between 3 and 24.",
    error_save: "Cannot save settings:\n{error}",

    file_filter: "Executables (*.exe)\0*.exe\0All files (*.*)\0*.*\0\0",
    file_title: "Choose an application",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_roundtrip() {
        assert_eq!(Language::from_tag("ru"), Language::Ru);
        assert_eq!(Language::from_tag("EN"), Language::En);
        assert_eq!(Language::from_tag("de"), Language::Ru);
        assert_eq!(Language::En.tag(), "en");
    }

    #[test]
    fn both_languages_have_content() {
        for language in [Language::Ru, Language::En] {
            let strings = language.strings();
            assert!(!strings.tab_main.is_empty());
            assert!(!strings.about.is_empty());
            assert!(strings.file_filter.ends_with('\0'));
        }
    }
}
