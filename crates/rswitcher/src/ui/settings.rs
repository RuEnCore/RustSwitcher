//! Native Win32 settings window.
//!
//! Five tabs (`Основные`, `Горячие клавиши`, `Исключения`, `Сниппеты`,
//! `О программе`) built from plain user32/comctl32 children. Controls are grouped into
//! contiguous id ranges (see [`crate::ids`]) so switching tabs is just a
//! matter of showing or hiding a range. The window reads the current config
//! when it is created; "Сохранить" writes it back to disk and applies it to
//! the running engine.

use std::sync::OnceLock;

use rswitcher_core::config::{format_hotkey, format_modifiers, Snippet};
use windows_sys::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CreateFontW, GetDC, GetDeviceCaps, GetSysColorBrush, InvalidateRect, ReleaseDC, SetBkMode,
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, DEFAULT_CHARSET, DEFAULT_PITCH,
        FF_DONTCARE, FW_NORMAL, HDC, LOGPIXELSX, OUT_DEFAULT_PRECIS, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::Dialogs::{
            GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
            OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Controls::{
            InitCommonControlsEx, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX,
            NMHDR, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCN_SELCHANGE,
        },
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL,
            VK_RMENU, VK_RSHIFT, VK_SHIFT,
        },
        Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW},
        WindowsAndMessaging::{
            AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
            GetDlgItem, LoadCursorW, MessageBoxW, RegisterClassW, SendMessageW,
            SetForegroundWindow, SetWindowPos, ShowWindow, BM_GETCHECK, BM_SETCHECK, BN_CLICKED,
            BS_AUTOCHECKBOX, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
            CW_USEDEFAULT, DLGC_WANTALLKEYS, ES_AUTOHSCROLL, ES_MULTILINE, ES_READONLY, HICON,
            HMENU, HWND_BOTTOM, ICON_BIG, ICON_SMALL, IDC_ARROW, LBS_EXTENDEDSEL, LBS_NOTIFY,
            LB_ADDSTRING, LB_DELETESTRING, LB_GETCOUNT, LB_GETSELCOUNT, LB_GETSELITEMS, LB_GETTEXT,
            LB_GETTEXTLEN, MB_ICONERROR, MB_ICONWARNING, MB_OK, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE,
            WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_DESTROY, WM_GETDLGCODE, WM_GETTEXT,
            WM_GETTEXTLENGTH, WM_KEYDOWN, WM_KEYUP, WM_NOTIFY, WM_SETFONT, WM_SETICON, WM_SETTEXT,
            WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
            WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use crate::{
    app, config_io,
    i18n::{Language, Strings},
    ids,
    util::wide,
};

pub const SETTINGS_CLASS: &str = "RustSwitcherSettings";

/// Logical client size at 96 DPI.
const CLIENT_WIDTH: i32 = 520;
const CLIENT_HEIGHT: i32 = 400;

/// Logical id ranges per tab, matching [`crate::ids`].
const PAGE_RANGES: [(usize, usize); 5] = [
    (1000, 1100),
    (1100, 1200),
    (1200, 1400),
    (1500, 1600),
    (1400, 1500),
];

const SNIPPET_SEPARATOR: &str = " \u{2192} ";

static UI_FONT: OnceLock<isize> = OnceLock::new();

/// Registers the settings window class and initialises common controls.
pub fn register_class(hinstance: HINSTANCE, icon: isize) {
    unsafe {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_TAB_CLASSES | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&controls);
    }

    let class_name = wide(SETTINGS_CLASS);
    let class = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(settings_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon as HICON,
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: unsafe { GetSysColorBrush(COLOR_BTNFACE) },
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&class);
    }
}

/// Creates and shows the settings window.
pub fn open(icon: isize) -> HWND {
    let metrics = Metrics::new();
    let class_name = wide(SETTINGS_CLASS);
    let title = wide(app::ui_language().strings().settings_title);
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: metrics.px(CLIENT_WIDTH),
        bottom: metrics.px(CLIENT_HEIGHT),
    };
    unsafe {
        AdjustWindowRectEx(&mut bounds, style, 0, 0);
    }
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return hwnd;
    }
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
    hwnd
}

/// Mirrors a tray "Pause" toggle into the open settings window.
pub fn set_enabled_checkbox(enabled: bool) {
    let hwnd = app::settings_window();
    if hwnd != 0 {
        set_check(hwnd as HWND, ids::ID_ENABLED, enabled);
    }
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            create_controls(hwnd);
            0
        }
        WM_COMMAND => {
            handle_command(hwnd, wparam);
            0
        }
        WM_NOTIFY => {
            let header = &*(lparam as *const NMHDR);
            if header.idFrom == ids::ID_TABS && header.code == TCN_SELCHANGE {
                show_page(hwnd, current_tab(hwnd));
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetBkMode(hdc, TRANSPARENT as i32);
            GetSysColorBrush(COLOR_BTNFACE) as LRESULT
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            app::settings_window_destroyed();
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn create_controls(hwnd: HWND) {
    let ui = Ui::new(hwnd);
    let config = app::current_config();
    let lang = Language::from_tag(&config.general.ui_language);
    let s = lang.strings();
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClientRect(hwnd, &mut client);
    }
    let client_width = client.right;
    let client_height = client.bottom;

    // Tab strip and the page area inside it.
    let margin = 10;
    let bottom_bar = 44;
    let tabs_height = client_height - ui.px(margin * 2) - ui.px(bottom_bar);
    let tabs = ui.control(
        "SysTabControl32",
        "",
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_TABSTOP,
        ids::ID_TABS,
        ui.px(margin),
        ui.px(margin),
        client_width - ui.px(margin * 2),
        tabs_height,
    );
    fill_tabs(tabs, s);

    let page_x = ui.px(margin + 12);
    let page_y = ui.px(margin + 30);
    let page_width = client_width - ui.px((margin + 12) * 2);

    // Common page geometry.
    let row = 26;
    let checkbox_width = page_width - ui.px(8);

    // "Основные".
    ui.checkbox(
        s.enabled,
        ids::ID_ENABLED,
        page_x,
        page_y + ui.px(4),
        checkbox_width,
    );
    ui.checkbox(
        s.auto_switch,
        ids::ID_AUTO_SWITCH,
        page_x,
        page_y + ui.px(4 + row),
        checkbox_width,
    );
    ui.checkbox(
        s.fix_typos,
        ids::ID_AUTO_TYPO,
        page_x,
        page_y + ui.px(4 + row * 2),
        checkbox_width,
    );
    ui.checkbox(
        s.switch_layout,
        ids::ID_SWITCH_LAYOUT,
        page_x,
        page_y + ui.px(4 + row * 3),
        checkbox_width,
    );
    ui.checkbox(
        s.two_edit,
        ids::ID_TWO_EDIT,
        page_x,
        page_y + ui.px(4 + row * 4),
        checkbox_width,
    );
    ui.checkbox(
        s.fix_caps_lock,
        ids::ID_FIX_CAPS_LOCK,
        page_x,
        page_y + ui.px(4 + row * 5),
        checkbox_width,
    );
    ui.checkbox(
        s.fix_all_caps,
        ids::ID_FIX_ALL_CAPS,
        page_x,
        page_y + ui.px(4 + row * 6),
        checkbox_width,
    );
    let two_edit_y = page_y + ui.px(4 + row * 7 + 6);
    ui.label(
        ids::ID_TWO_EDIT_LABEL,
        s.min_len,
        page_x,
        two_edit_y + ui.px(4),
        190,
    );
    ui.edit(
        ids::ID_TWO_EDIT_MIN_LEN,
        page_x + ui.px(200),
        two_edit_y,
        50,
        &config.general.two_edit_min_len.to_string(),
    );
    let language_y = two_edit_y + ui.px(38);
    ui.label(
        ids::ID_UI_LANG_LABEL,
        s.ui_language,
        page_x,
        language_y + ui.px(4),
        190,
    );
    ui.combo(
        ids::ID_UI_LANG,
        page_x + ui.px(200),
        language_y,
        180,
        &[s.language_ru, s.language_en],
        usize::from(lang == Language::En),
    );
    ui.note(
        ids::ID_MAIN_NOTE,
        s.main_note,
        page_x,
        language_y + ui.px(40),
        page_width,
        40,
    );

    // "Горячие клавиши".
    let hotkey_label_width = 190;
    let clear_width = 76;
    let hotkey_edit_x = page_x + ui.px(hotkey_label_width + 12);
    let hotkey_edit_width = page_width - ui.px(hotkey_label_width + 12 + clear_width + 8);
    let hotkey_row =
        |index: i32, label: &str, label_id: usize, edit_id: usize, clear_id: usize, text: &str| {
            let y = page_y + ui.px(8 + index * 34);
            ui.label(label_id, label, page_x, y + ui.px(4), hotkey_label_width);
            ui.hotkey_edit(edit_id, hotkey_edit_x, y, hotkey_edit_width, text);
            ui.button(
                s.clear,
                clear_id,
                hotkey_edit_x + hotkey_edit_width + ui.px(8),
                y,
                clear_width,
            );
        };
    hotkey_row(
        0,
        s.hotkey_last,
        ids::ID_HOTKEY_LAST_LABEL,
        ids::ID_HOTKEY_LAST,
        ids::ID_HOTKEY_LAST_CLEAR,
        &config.hotkeys.fix_last_word,
    );
    hotkey_row(
        1,
        s.hotkey_fragment,
        ids::ID_HOTKEY_FRAGMENT_LABEL,
        ids::ID_HOTKEY_FRAGMENT,
        ids::ID_HOTKEY_FRAGMENT_CLEAR,
        &config.hotkeys.fix_fragment,
    );
    hotkey_row(
        2,
        s.hotkey_buffer,
        ids::ID_HOTKEY_BUFFER_LABEL,
        ids::ID_HOTKEY_BUFFER,
        ids::ID_HOTKEY_BUFFER_CLEAR,
        &config.hotkeys.switch_buffer,
    );
    ui.note(
        ids::ID_HOTKEY_NOTE,
        s.hotkey_note,
        page_x,
        page_y + ui.px(8 + 34 * 3 + 10),
        page_width,
        40,
    );

    // "Исключения": two columns.
    let gap = 16;
    let column_width = (page_width - ui.px(gap)) / 2;
    let left_x = page_x;
    let right_x = page_x + column_width + ui.px(gap);
    let list_height = 120;
    let edit_width = column_width - ui.px(72);
    let list_y = page_y + ui.px(22);
    let edit_y = list_y + ui.px(list_height + 8);
    let remove_y = edit_y + ui.px(28);

    ui.label(ids::ID_WORDS_LABEL, s.words, left_x, page_y, column_width);
    let words_list = ui.listbox(
        ids::ID_WORDS_LIST,
        left_x,
        list_y,
        column_width,
        list_height,
    );
    ui.edit(ids::ID_WORDS_EDIT, left_x, edit_y, edit_width, "");
    ui.button(
        s.add,
        ids::ID_WORDS_ADD,
        left_x + edit_width + ui.px(4),
        edit_y,
        68,
    );
    ui.button(
        s.remove_selected,
        ids::ID_WORDS_REMOVE,
        left_x,
        remove_y,
        column_width,
    );
    ui.button(
        s.restore_defaults,
        ids::ID_WORDS_DEFAULT,
        left_x,
        remove_y + ui.px(30),
        column_width,
    );

    ui.label(
        ids::ID_APPS_LABEL,
        s.applications,
        right_x,
        page_y,
        column_width,
    );
    let apps_list = ui.listbox(
        ids::ID_APPS_LIST,
        right_x,
        list_y,
        column_width,
        list_height,
    );
    ui.edit(ids::ID_APPS_EDIT, right_x, edit_y, edit_width, "");
    ui.button(
        s.add,
        ids::ID_APPS_ADD,
        right_x + edit_width + ui.px(4),
        edit_y,
        68,
    );
    ui.button(
        s.remove_selected,
        ids::ID_APPS_REMOVE,
        right_x,
        remove_y,
        column_width - ui.px(76),
    );
    ui.button(
        s.browse,
        ids::ID_APPS_BROWSE,
        right_x + column_width - ui.px(72),
        remove_y,
        72,
    );

    // "О программе".
    let about = format!(
        "RustSwitcher {} Beta\r\n\r\n{}",
        env!("CARGO_PKG_VERSION"),
        s.about
    );
    ui.multiline_readonly(ids::ID_ABOUT_TEXT, page_x, page_y, page_width, 270, &about);
    ui.button(
        s.report_issue,
        ids::ID_ABOUT_REPORT_ISSUE,
        page_x,
        page_y + ui.px(276),
        230,
    );

    // "Сниппеты".
    let snippet_field_x = page_x + ui.px(100);
    let snippet_field_width = page_width - ui.px(100);
    let trigger_y = page_y + ui.px(4);
    ui.label(
        ids::ID_SNIPPET_TRIGGER_LABEL,
        s.snippet_trigger,
        page_x,
        trigger_y + ui.px(4),
        92,
    );
    ui.edit(
        ids::ID_SNIPPET_TRIGGER,
        snippet_field_x,
        trigger_y,
        snippet_field_width,
        "",
    );
    let replacement_y = trigger_y + ui.px(34);
    ui.label(
        ids::ID_SNIPPET_REPLACEMENT_LABEL,
        s.snippet_replacement,
        page_x,
        replacement_y + ui.px(4),
        92,
    );
    ui.edit(
        ids::ID_SNIPPET_REPLACEMENT,
        snippet_field_x,
        replacement_y,
        snippet_field_width,
        "",
    );
    let snippet_list_label_y = replacement_y + ui.px(34);
    ui.label(
        ids::ID_SNIPPET_LIST_LABEL,
        s.snippets_list,
        page_x,
        snippet_list_label_y,
        page_width,
    );
    let snippet_list_y = snippet_list_label_y + ui.px(22);
    let snippet_list_height = 100;
    let snippet_list = ui.listbox(
        ids::ID_SNIPPET_LIST,
        page_x,
        snippet_list_y,
        page_width,
        snippet_list_height,
    );
    let snippet_buttons_y = snippet_list_y + ui.px(snippet_list_height + 8);
    ui.button(s.add, ids::ID_SNIPPET_ADD, page_x, snippet_buttons_y, 130);
    ui.button(
        s.remove_selected,
        ids::ID_SNIPPET_REMOVE,
        page_x + ui.px(138),
        snippet_buttons_y,
        160,
    );
    ui.note(
        ids::ID_SNIPPET_NOTE,
        s.snippet_note,
        page_x,
        snippet_buttons_y + ui.px(32),
        page_width,
        40,
    );

    // Bottom action bar.
    let button_width = 96;
    let button_height = 28;
    let button_y = client_height - ui.px(margin) - ui.px(button_height);
    let close_x = client_width - ui.px(margin) - ui.px(button_width);
    let save_x = close_x - ui.px(8) - ui.px(button_width);
    ui.button(s.save, ids::ID_SAVE, save_x, button_y, button_width);
    ui.button(s.close, ids::ID_CLOSE, close_x, button_y, button_width);

    // Initial state.
    set_check(hwnd, ids::ID_ENABLED, config.general.enabled);
    set_check(hwnd, ids::ID_AUTO_SWITCH, config.general.auto_switch);
    set_check(hwnd, ids::ID_AUTO_TYPO, config.general.auto_fix_typos);
    set_check(hwnd, ids::ID_SWITCH_LAYOUT, config.general.switch_layout);
    set_check(hwnd, ids::ID_TWO_EDIT, config.general.two_edit_correction);
    set_check(hwnd, ids::ID_FIX_CAPS_LOCK, config.general.fix_caps_lock);
    set_check(hwnd, ids::ID_FIX_ALL_CAPS, config.general.fix_all_caps);
    for word in &config.exceptions.words {
        list_add(hwnd, ids::ID_WORDS_LIST, word);
    }
    for application in &config.exceptions.apps {
        list_add(hwnd, ids::ID_APPS_LIST, application);
    }
    for snippet in &config.snippets.items {
        list_add(
            hwnd,
            ids::ID_SNIPPET_LIST,
            &format_snippet_item(&snippet.trigger, &snippet.replacement),
        );
    }

    subclass_hotkey_edits(hwnd);

    let _ = words_list;
    let _ = apps_list;
    let _ = snippet_list;
    // The tab control is the first child created, and Win32 puts earlier
    // siblings on top of the z-order. Send it to the bottom so it cannot
    // paint over the page controls.
    unsafe {
        SetWindowPos(
            tabs,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    show_page(hwnd, 0);
}

fn fill_tabs(tabs: HWND, s: &Strings) {
    let labels = [
        s.tab_main,
        s.tab_hotkeys,
        s.tab_exceptions,
        s.tab_snippets,
        s.tab_about,
    ];
    for (index, label_text) in labels.iter().enumerate() {
        let mut label = wide(label_text);
        let mut item = TCITEMW {
            mask: TCIF_TEXT,
            dwState: 0,
            dwStateMask: 0,
            pszText: label.as_mut_ptr(),
            cchTextMax: 0,
            iImage: 0,
            lParam: 0,
        };
        unsafe {
            SendMessageW(
                tabs,
                TCM_INSERTITEMW,
                index,
                &mut item as *mut TCITEMW as LPARAM,
            );
        }
    }
}

fn current_tab(hwnd: HWND) -> i32 {
    let tabs = control(hwnd, ids::ID_TABS);
    if tabs.is_null() {
        return 0;
    }
    unsafe { SendMessageW(tabs, TCM_GETCURSEL, 0, 0) as i32 }
}

fn show_page(hwnd: HWND, selected: i32) {
    for (index, (start, end)) in PAGE_RANGES.iter().enumerate() {
        let command = if index as i32 == selected {
            SW_SHOW
        } else {
            SW_HIDE
        };
        for id in *start..*end {
            let child = unsafe { GetDlgItem(hwnd, id as i32) };
            if !child.is_null() {
                unsafe {
                    ShowWindow(child, command);
                }
            }
        }
    }
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }
}

#[allow(clippy::too_many_lines)] // one flat command table is easier to follow
fn handle_command(hwnd: HWND, wparam: WPARAM) {
    let id = wparam & 0xFFFF;
    let notification = ((wparam >> 16) & 0xFFFF) as u32;
    if notification != BN_CLICKED {
        return;
    }
    match id {
        ids::ID_WORDS_ADD => {
            let text = get_text(hwnd, ids::ID_WORDS_EDIT);
            add_unique(hwnd, ids::ID_WORDS_LIST, &text);
            set_text(hwnd, ids::ID_WORDS_EDIT, "");
        }
        ids::ID_WORDS_REMOVE => list_remove_selected(hwnd, ids::ID_WORDS_LIST),
        ids::ID_WORDS_DEFAULT => restore_default_words(hwnd),
        ids::ID_APPS_ADD => {
            let text = get_text(hwnd, ids::ID_APPS_EDIT);
            add_unique(hwnd, ids::ID_APPS_LIST, &text);
            set_text(hwnd, ids::ID_APPS_EDIT, "");
        }
        ids::ID_APPS_REMOVE => list_remove_selected(hwnd, ids::ID_APPS_LIST),
        ids::ID_APPS_BROWSE => browse_for_app(hwnd),
        ids::ID_SNIPPET_ADD => {
            let trigger = get_text(hwnd, ids::ID_SNIPPET_TRIGGER);
            let replacement = get_text(hwnd, ids::ID_SNIPPET_REPLACEMENT);
            if add_snippet(hwnd, &trigger, &replacement) {
                set_text(hwnd, ids::ID_SNIPPET_TRIGGER, "");
                set_text(hwnd, ids::ID_SNIPPET_REPLACEMENT, "");
            }
        }
        ids::ID_SNIPPET_REMOVE => list_remove_selected(hwnd, ids::ID_SNIPPET_LIST),
        ids::ID_HOTKEY_LAST_CLEAR => set_text(hwnd, ids::ID_HOTKEY_LAST, ""),
        ids::ID_HOTKEY_FRAGMENT_CLEAR => set_text(hwnd, ids::ID_HOTKEY_FRAGMENT, ""),
        ids::ID_HOTKEY_BUFFER_CLEAR => set_text(hwnd, ids::ID_HOTKEY_BUFFER, ""),
        ids::ID_ABOUT_REPORT_ISSUE => open_issue_page(hwnd),
        ids::ID_SAVE => save(hwnd),
        ids::ID_CLOSE => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

fn save(parent: HWND) {
    let mut config = app::current_config();
    let previous_lang = Language::from_tag(&config.general.ui_language);
    let s = previous_lang.strings();

    config.general.enabled = get_check(parent, ids::ID_ENABLED);
    config.general.auto_switch = get_check(parent, ids::ID_AUTO_SWITCH);
    config.general.auto_fix_typos = get_check(parent, ids::ID_AUTO_TYPO);
    config.general.switch_layout = get_check(parent, ids::ID_SWITCH_LAYOUT);
    config.general.two_edit_correction = get_check(parent, ids::ID_TWO_EDIT);
    config.general.fix_caps_lock = get_check(parent, ids::ID_FIX_CAPS_LOCK);
    config.general.fix_all_caps = get_check(parent, ids::ID_FIX_ALL_CAPS);
    config.general.ui_language = match get_combo(parent, ids::ID_UI_LANG) {
        1 => Language::En.tag().to_string(),
        _ => Language::Ru.tag().to_string(),
    };
    match get_text(parent, ids::ID_TWO_EDIT_MIN_LEN)
        .trim()
        .parse::<u32>()
    {
        Ok(value) if (3..=24).contains(&value) => config.general.two_edit_min_len = value,
        _ => {
            show_error(parent, s.error_min_len);
            return;
        }
    }
    config.hotkeys.fix_last_word = get_text(parent, ids::ID_HOTKEY_LAST);
    config.hotkeys.fix_fragment = get_text(parent, ids::ID_HOTKEY_FRAGMENT);
    config.hotkeys.switch_buffer = get_text(parent, ids::ID_HOTKEY_BUFFER);
    config.exceptions.words = list_items(parent, ids::ID_WORDS_LIST);
    config.exceptions.apps = list_items(parent, ids::ID_APPS_LIST);
    config.snippets.items = list_items(parent, ids::ID_SNIPPET_LIST)
        .iter()
        .filter_map(|item| parse_snippet_item(item))
        .collect();

    let parsed = match config.hotkeys.parse() {
        Ok(parsed) => parsed,
        Err((field, error)) => {
            show_error(
                parent,
                &s.error_hotkey
                    .replace("{field}", field)
                    .replace("{error}", &error.to_string()),
            );
            return;
        }
    };
    let named = [
        (s.hotkey_last, parsed.fix_last_word),
        (s.hotkey_fragment, parsed.fix_fragment),
        (s.hotkey_buffer, parsed.switch_buffer),
    ];
    for (index, (name, hotkey)) in named.iter().enumerate() {
        for (other_name, other) in named.iter().skip(index + 1) {
            if hotkey.is_some() && hotkey == other {
                show_warning(
                    parent,
                    &s.error_duplicate
                        .replace("{name}", name)
                        .replace("{other}", other_name),
                );
                return;
            }
        }
    }

    let new_lang = Language::from_tag(&config.general.ui_language);
    match config_io::save(&config) {
        Ok(()) => {
            app::apply_config(config);
            if new_lang != previous_lang {
                // Rebuild the window so the new language appears at once.
                unsafe {
                    DestroyWindow(parent);
                }
                app::open_settings();
            }
        }
        Err(error) => show_error(parent, &s.error_save.replace("{error}", &error.to_string())),
    }
}

fn show_error(parent: HWND, text: &str) {
    let text = wide(text);
    let caption = wide(app::ui_language().strings().app_name);
    unsafe {
        MessageBoxW(
            parent,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn show_warning(parent: HWND, text: &str) {
    let text = wide(text);
    let caption = wide(app::ui_language().strings().app_name);
    unsafe {
        MessageBoxW(
            parent,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// DPI-aware logical layout helper.
struct Metrics {
    dpi: i32,
}

impl Metrics {
    fn new() -> Self {
        let dpi = unsafe {
            let dc = GetDC(std::ptr::null_mut());
            let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
            ReleaseDC(std::ptr::null_mut(), dc);
            dpi
        };
        Self {
            dpi: if dpi > 0 { dpi } else { 96 },
        }
    }

    /// Logical pixels (96 DPI) to physical pixels.
    fn px(&self, value: i32) -> i32 {
        (value * self.dpi + 48) / 96
    }
}

/// Control factory bound to one window and the shared UI font.
struct Ui {
    parent: HWND,
    metrics: Metrics,
    font: isize,
}

impl Ui {
    fn new(parent: HWND) -> Self {
        let metrics = Metrics::new();
        let font = ui_font(&metrics);
        Self {
            parent,
            metrics,
            font,
        }
    }

    fn px(&self, value: i32) -> i32 {
        self.metrics.px(value)
    }

    #[allow(clippy::too_many_arguments)] // thin wrapper over CreateWindowExW
    fn control(
        &self,
        class: &str,
        text: &str,
        style: u32,
        id: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> HWND {
        let class_name = wide(class);
        let window_text = wide(text);
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let control = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_text.as_ptr(),
                style | WS_CLIPSIBLINGS,
                x,
                y,
                width,
                height,
                self.parent,
                id as HMENU,
                hinstance,
                std::ptr::null(),
            )
        };
        if !control.is_null() {
            unsafe {
                SendMessageW(control, WM_SETFONT, self.font as WPARAM, 1);
            }
        }
        control
    }

    fn checkbox(&self, text: &str, id: usize, x: i32, y: i32, width: i32) -> HWND {
        self.control(
            "BUTTON",
            text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            id,
            x,
            y,
            width,
            self.px(24),
        )
    }

    fn label(&self, id: usize, text: &str, x: i32, y: i32, width: i32) -> HWND {
        self.control(
            "STATIC",
            text,
            WS_CHILD | WS_VISIBLE,
            id,
            x,
            y,
            width,
            self.px(20),
        )
    }

    /// Multi-line hint with an explicit height.
    fn note(&self, id: usize, text: &str, x: i32, y: i32, width: i32, height: i32) -> HWND {
        self.control(
            "STATIC",
            text,
            WS_CHILD | WS_VISIBLE,
            id,
            x,
            y,
            width,
            self.px(height),
        )
    }

    fn edit(&self, id: usize, x: i32, y: i32, width: i32, text: &str) -> HWND {
        self.control(
            "EDIT",
            text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            id,
            x,
            y,
            width,
            self.px(26),
        )
    }

    /// Read-only edit that captures a key combination.
    fn hotkey_edit(&self, id: usize, x: i32, y: i32, width: i32, text: &str) -> HWND {
        self.control(
            "EDIT",
            text,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | ES_AUTOHSCROLL as u32
                | ES_READONLY as u32,
            id,
            x,
            y,
            width,
            self.px(26),
        )
    }

    fn button(&self, text: &str, id: usize, x: i32, y: i32, width: i32) -> HWND {
        self.control(
            "BUTTON",
            text,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            id,
            x,
            y,
            width,
            self.px(26),
        )
    }

    fn listbox(&self, id: usize, x: i32, y: i32, width: i32, height: i32) -> HWND {
        self.control(
            "LISTBOX",
            "",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | LBS_NOTIFY as u32
                | LBS_EXTENDEDSEL as u32,
            id,
            x,
            y,
            width,
            self.px(height),
        )
    }

    /// Drop-down list with the given items and the selected index.
    fn combo(
        &self,
        id: usize,
        x: i32,
        y: i32,
        width: i32,
        items: &[&str],
        selected: usize,
    ) -> HWND {
        let combo = self.control(
            "COMBOBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            id,
            x,
            y,
            width,
            self.px(120),
        );
        for item in items {
            let item = wide(item);
            unsafe {
                SendMessageW(combo, CB_ADDSTRING, 0, item.as_ptr() as LPARAM);
            }
        }
        unsafe {
            SendMessageW(combo, CB_SETCURSEL, selected, 0);
        }
        combo
    }

    fn multiline_readonly(
        &self,
        id: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        text: &str,
    ) -> HWND {
        self.control(
            "EDIT",
            text,
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_READONLY as u32,
            id,
            x,
            y,
            width,
            self.px(height),
        )
    }
}

fn ui_font(metrics: &Metrics) -> isize {
    *UI_FONT.get_or_init(|| unsafe {
        let face = wide("Segoe UI");
        CreateFontW(
            -metrics.px(13),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        ) as isize
    })
}

fn control(parent: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(parent, id as i32) }
}

fn set_check(parent: HWND, id: usize, value: bool) {
    let control = control(parent, id);
    if !control.is_null() {
        unsafe {
            SendMessageW(control, BM_SETCHECK, usize::from(value), 0);
        }
    }
}

fn get_check(parent: HWND, id: usize) -> bool {
    let control = control(parent, id);
    !control.is_null() && unsafe { SendMessageW(control, BM_GETCHECK, 0, 0) == 1 }
}

fn set_text(parent: HWND, id: usize, text: &str) {
    let control = control(parent, id);
    if control.is_null() {
        return;
    }
    let text = wide(text);
    unsafe {
        SendMessageW(control, WM_SETTEXT, 0, text.as_ptr() as LPARAM);
    }
}

fn get_text(parent: HWND, id: usize) -> String {
    let control = control(parent, id);
    if control.is_null() {
        return String::new();
    }
    unsafe {
        let len = SendMessageW(control, WM_GETTEXTLENGTH, 0, 0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = SendMessageW(
            control,
            WM_GETTEXT,
            buffer.len(),
            buffer.as_mut_ptr() as LPARAM,
        );
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }
}

fn list_add(parent: HWND, id: usize, text: &str) {
    let list = control(parent, id);
    if list.is_null() {
        return;
    }
    let text = wide(text);
    unsafe {
        SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as LPARAM);
    }
}

fn list_items(parent: HWND, id: usize) -> Vec<String> {
    let list = control(parent, id);
    if list.is_null() {
        return Vec::new();
    }
    let count = unsafe { SendMessageW(list, LB_GETCOUNT, 0, 0) } as usize;
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let len = unsafe { SendMessageW(list, LB_GETTEXTLEN, index, 0) };
        if len < 0 {
            continue;
        }
        let mut buffer = vec![0u16; len as usize + 1];
        let copied =
            unsafe { SendMessageW(list, LB_GETTEXT, index, buffer.as_mut_ptr() as LPARAM) };
        if copied >= 0 {
            items.push(String::from_utf16_lossy(&buffer[..copied as usize]));
        }
    }
    items
}

fn list_remove_selected(parent: HWND, id: usize) {
    let list = control(parent, id);
    if list.is_null() {
        return;
    }
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if count <= 0 {
        return;
    }
    let mut indices = vec![0i32; count as usize];
    let selected = unsafe {
        SendMessageW(
            list,
            LB_GETSELITEMS,
            count as WPARAM,
            indices.as_mut_ptr() as LPARAM,
        )
    };
    if selected <= 0 {
        return;
    }
    indices.truncate(selected as usize);
    // Delete from the end so earlier indices stay valid.
    indices.sort_unstable_by(|a, b| b.cmp(a));
    for index in indices {
        unsafe {
            SendMessageW(list, LB_DELETESTRING, index as WPARAM, 0);
        }
    }
}

fn get_combo(parent: HWND, id: usize) -> usize {
    let combo = control(parent, id);
    if combo.is_null() {
        return 0;
    }
    let index = unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) };
    if index < 0 {
        0
    } else {
        index as usize
    }
}

/// Adds the built-in word exceptions to the list, without duplicates.
fn restore_default_words(parent: HWND) {
    for word in rswitcher_core::defaults::BASE_EXCLUDED_WORDS {
        add_unique(parent, ids::ID_WORDS_LIST, word);
    }
}

fn add_unique(parent: HWND, list_id: usize, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let needle = text.to_lowercase();
    if list_items(parent, list_id)
        .iter()
        .any(|item| item.to_lowercase() == needle)
    {
        return;
    }
    list_add(parent, list_id, text);
}

fn format_snippet_item(trigger: &str, replacement: &str) -> String {
    format!("{trigger}{SNIPPET_SEPARATOR}{replacement}")
}

fn parse_snippet_item(text: &str) -> Option<Snippet> {
    let (trigger, replacement) = text.split_once(SNIPPET_SEPARATOR)?;
    let trigger = trigger.trim();
    let replacement = replacement.trim();
    if trigger.is_empty() || replacement.is_empty() {
        return None;
    }
    Some(Snippet {
        trigger: trigger.to_string(),
        replacement: replacement.to_string(),
    })
}

fn add_snippet(parent: HWND, trigger: &str, replacement: &str) -> bool {
    let trigger = trigger.trim();
    let replacement = replacement.trim();
    if trigger.is_empty() || replacement.is_empty() {
        return false;
    }
    let duplicate = list_items(parent, ids::ID_SNIPPET_LIST)
        .iter()
        .filter_map(|item| parse_snippet_item(item))
        .any(|item| item.trigger.to_lowercase() == trigger.to_lowercase());
    if duplicate {
        return false;
    }
    list_add(
        parent,
        ids::ID_SNIPPET_LIST,
        &format_snippet_item(trigger, replacement),
    );
    true
}

/// Installs the key-capture subclass on the three hotkey fields.
fn subclass_hotkey_edits(parent: HWND) {
    for id in [
        ids::ID_HOTKEY_LAST,
        ids::ID_HOTKEY_FRAGMENT,
        ids::ID_HOTKEY_BUFFER,
    ] {
        let edit = control(parent, id);
        if !edit.is_null() {
            unsafe {
                SetWindowSubclass(edit, Some(hotkey_edit_proc), id, 0);
            }
        }
    }
}

/// Captures key presses inside a hotkey field and renders the combination.
///
/// The keyboard hook ignores input into RustSwitcher itself, so neither the
/// auto-replacement nor the global hotkeys fire while the settings window has
/// focus. That makes this field a safe place to grab arbitrary combinations.
unsafe extern "system" fn hotkey_edit_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let key = wparam as u16;
            let (ctrl, shift, alt) = modifier_state();
            let text = if is_modifier_key(key) {
                format_modifiers(ctrl, shift, alt)
            } else {
                format_hotkey(ctrl, shift, alt, key)
                    .unwrap_or_else(|| format_modifiers(ctrl, shift, alt))
            };
            set_window_text(hwnd, &text);
            0
        }
        WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => 0,
        WM_GETDLGCODE => DLGC_WANTALLKEYS as LRESULT,
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

fn key_down(key: u16) -> bool {
    unsafe { (GetAsyncKeyState(key as i32) as u16 & 0x8000) != 0 }
}

fn modifier_state() -> (bool, bool, bool) {
    (
        key_down(VK_CONTROL) || key_down(VK_LCONTROL) || key_down(VK_RCONTROL),
        key_down(VK_SHIFT) || key_down(VK_LSHIFT) || key_down(VK_RSHIFT),
        key_down(VK_MENU) || key_down(VK_LMENU) || key_down(VK_RMENU),
    )
}

fn is_modifier_key(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0x5B..=0x5C | 0xA0..=0xA5)
}

fn set_window_text(hwnd: HWND, text: &str) {
    let text = wide(text);
    unsafe {
        SendMessageW(hwnd, WM_SETTEXT, 0, text.as_ptr() as LPARAM);
    }
}

/// Opens the GitHub Issues page in the default browser.
fn open_issue_page(parent: HWND) {
    let operation = wide("open");
    let url = wide("https://github.com/RuEnCore/RustSwitcher/issues");
    unsafe {
        ShellExecuteW(
            parent,
            operation.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Opens the standard Windows file dialog and adds the chosen executable.
fn browse_for_app(parent: HWND) {
    let mut file_buffer = [0u16; 1024];
    let strings = app::ui_language().strings();
    let filter: Vec<u16> = strings.file_filter.encode_utf16().collect();
    let title = wide(strings.file_title);
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = parent;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = file_buffer.as_mut_ptr();
    dialog.nMaxFile = file_buffer.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags =
        OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;

    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return;
    }
    let len = file_buffer
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buffer.len());
    let path = String::from_utf16_lossy(&file_buffer[..len]);
    let exe = exe_name_from_path(&path);
    if !exe.is_empty() {
        add_unique(parent, ids::ID_APPS_LIST, &exe);
    }
}

/// Lowercased file name of a chosen executable path.
fn exe_name_from_path(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_name_is_the_lowercased_basename() {
        assert_eq!(exe_name_from_path(r"C:\Games\MyGame.EXE"), "mygame.exe");
        assert_eq!(exe_name_from_path("game.exe"), "game.exe");
        assert_eq!(exe_name_from_path("C:/Tools/App.exe"), "app.exe");
    }

    #[test]
    fn modifier_keys_are_recognised() {
        assert!(is_modifier_key(VK_CONTROL));
        assert!(is_modifier_key(VK_LSHIFT));
        assert!(is_modifier_key(0x5B));
        assert!(!is_modifier_key(u16::from(b'X')));
    }

    #[test]
    fn snippet_items_roundtrip() {
        let text = format_snippet_item("sig", "Best regards");
        let parsed = parse_snippet_item(&text).unwrap();
        assert_eq!(parsed.trigger, "sig");
        assert_eq!(parsed.replacement, "Best regards");
        assert!(parse_snippet_item("no separator").is_none());
        assert!(parse_snippet_item(" -> ").is_none());
    }
}
