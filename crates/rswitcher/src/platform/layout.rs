//! Keyboard layout detection and switching.

use rswitcher_core::keymap::Lang;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{
            GetKeyboardLayout, GetKeyboardLayoutList, LoadKeyboardLayoutW, HKL,
        },
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
        },
    },
};

/// Windows language id of the US QWERTY layout.
pub const EN_LANG_ID: u16 = 0x0409;
/// Windows language id of the Russian ЙЦУКЕН layout.
pub const RU_LANG_ID: u16 = 0x0419;

/// Layout of the foreground thread.
pub fn foreground_hkl() -> HKL {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return GetKeyboardLayout(0);
        }
        let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        GetKeyboardLayout(thread)
    }
}

/// Maps a layout handle to one of the supported languages.
///
/// Only the language id is checked: exotic variants (for example Dvorak)
/// share the language id of their base layout and are not supported, which is
/// documented in the README.
pub fn lang_of(hkl: HKL) -> Option<Lang> {
    match (hkl as usize & 0xFFFF) as u16 {
        EN_LANG_ID => Some(Lang::En),
        RU_LANG_ID => Some(Lang::Ru),
        _ => None,
    }
}

/// Asks the foreground window to activate the layout of `lang`.
pub fn switch_foreground(lang: Lang, hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let target = find_layout(lang);
    if target.is_null() {
        return false;
    }
    unsafe { PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0, target as isize) != 0 }
}

fn find_layout(lang: Lang) -> HKL {
    let lang_id = match lang {
        Lang::En => EN_LANG_ID,
        Lang::Ru => RU_LANG_ID,
    };
    unsafe {
        let count = GetKeyboardLayoutList(0, std::ptr::null_mut());
        if count > 0 {
            let mut list: Vec<HKL> = vec![std::ptr::null_mut(); count as usize];
            let filled = GetKeyboardLayoutList(count, list.as_mut_ptr()).max(0) as usize;
            for hkl in list.into_iter().take(filled) {
                if (hkl as usize & 0xFFFF) as u16 == lang_id {
                    return hkl;
                }
            }
        }
        let klid: Vec<u16> = match lang {
            Lang::En => "00000409",
            Lang::Ru => "00000419",
        }
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
        LoadKeyboardLayoutW(klid.as_ptr(), 0)
    }
}
