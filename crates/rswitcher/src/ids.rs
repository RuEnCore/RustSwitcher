//! Message, menu and control identifiers shared by the windows.
//!
//! Settings controls are grouped into contiguous id ranges, one range per
//! tab: this lets the tab switch simply show or hide every control in a
//! range without keeping a registry of handles.

use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;

/// Callback message the shell sends to the main window for tray events.
pub const WM_TRAY_CALLBACK: u32 = WM_APP + 1;

// Tray menu commands.
pub const APP_CMD_SETTINGS: usize = 100;
pub const APP_CMD_PAUSE: usize = 101;
pub const APP_CMD_EXIT: usize = 102;
pub const APP_CMD_AUTOSTART: usize = 103;

// Settings window.
pub const ID_TABS: usize = 900;
pub const ID_SAVE: usize = 950;
pub const ID_CLOSE: usize = 951;

// "Основные" page: 1000..1100.
pub const ID_ENABLED: usize = 1000;
pub const ID_AUTO_SWITCH: usize = 1001;
pub const ID_AUTO_TYPO: usize = 1002;
pub const ID_SWITCH_LAYOUT: usize = 1003;
pub const ID_MAIN_NOTE: usize = 1004;
pub const ID_TWO_EDIT: usize = 1005;
pub const ID_TWO_EDIT_LABEL: usize = 1006;
pub const ID_TWO_EDIT_MIN_LEN: usize = 1007;
pub const ID_UI_LANG: usize = 1008;
pub const ID_UI_LANG_LABEL: usize = 1009;
pub const ID_FIX_CAPS_LOCK: usize = 1010;
pub const ID_FIX_ALL_CAPS: usize = 1011;

// "Горячие клавиши" page: 1100..1200.
pub const ID_HOTKEY_LAST: usize = 1101;
pub const ID_HOTKEY_LAST_CLEAR: usize = 1102;
pub const ID_HOTKEY_FRAGMENT: usize = 1103;
pub const ID_HOTKEY_FRAGMENT_CLEAR: usize = 1104;
pub const ID_HOTKEY_BUFFER: usize = 1105;
pub const ID_HOTKEY_BUFFER_CLEAR: usize = 1106;
pub const ID_HOTKEY_NOTE: usize = 1107;
pub const ID_HOTKEY_LAST_LABEL: usize = 1108;
pub const ID_HOTKEY_FRAGMENT_LABEL: usize = 1109;
pub const ID_HOTKEY_BUFFER_LABEL: usize = 1110;

// "Исключения" page: 1200..1400.
pub const ID_WORDS_LABEL: usize = 1200;
pub const ID_WORDS_LIST: usize = 1201;
pub const ID_WORDS_EDIT: usize = 1202;
pub const ID_WORDS_ADD: usize = 1203;
pub const ID_WORDS_REMOVE: usize = 1204;
pub const ID_WORDS_DEFAULT: usize = 1205;
pub const ID_APPS_LABEL: usize = 1210;
pub const ID_APPS_LIST: usize = 1211;
pub const ID_APPS_EDIT: usize = 1212;
pub const ID_APPS_ADD: usize = 1213;
pub const ID_APPS_REMOVE: usize = 1214;
pub const ID_APPS_BROWSE: usize = 1215;

// "О программе" page: 1400..1500.
pub const ID_ABOUT_TEXT: usize = 1400;
pub const ID_ABOUT_REPORT_ISSUE: usize = 1401;

// "Сниппеты" page: 1500..1600.
pub const ID_SNIPPET_TRIGGER_LABEL: usize = 1500;
pub const ID_SNIPPET_TRIGGER: usize = 1501;
pub const ID_SNIPPET_REPLACEMENT_LABEL: usize = 1502;
pub const ID_SNIPPET_REPLACEMENT: usize = 1503;
pub const ID_SNIPPET_LIST_LABEL: usize = 1504;
pub const ID_SNIPPET_LIST: usize = 1505;
pub const ID_SNIPPET_ADD: usize = 1506;
pub const ID_SNIPPET_REMOVE: usize = 1507;
pub const ID_SNIPPET_NOTE: usize = 1508;
