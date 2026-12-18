//! Tray icon and its popup menu.

use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW,
            SetForegroundWindow, TrackPopupMenu, HICON, MF_CHECKED, MF_SEPARATOR, MF_STRING,
            TPM_RIGHTBUTTON, WM_NULL,
        },
    },
};

use crate::{i18n::Language, ids, util::wide};

/// Identifier of our single tray icon.
pub const TRAY_ICON_ID: u32 = 1;

/// Adds the tray icon. Returns false when the shell rejects it.
pub fn add(hwnd: HWND, icon: isize, tooltip: &str) -> bool {
    let mut data = base(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = ids::WM_TRAY_CALLBACK;
    data.hIcon = icon as HICON;
    copy_wide(&mut data.szTip, tooltip);
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 }
}

/// Removes the tray icon.
pub fn remove(hwnd: HWND) {
    let data = base(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

/// Shows the context menu at the mouse cursor.
pub fn show_menu(hwnd: HWND, paused: bool, autostart: bool, lang: Language) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    let strings = lang.strings();
    let settings = wide(strings.tray_settings);
    let pause = wide(strings.tray_pause);
    let autostart_label = wide(strings.tray_autostart);
    let exit = wide(strings.tray_exit);
    let pause_flags = MF_STRING | if paused { MF_CHECKED } else { 0 };
    let autostart_flags = MF_STRING | if autostart { MF_CHECKED } else { 0 };

    unsafe {
        AppendMenuW(menu, MF_STRING, ids::APP_CMD_SETTINGS, settings.as_ptr());
        AppendMenuW(menu, pause_flags, ids::APP_CMD_PAUSE, pause.as_ptr());
        AppendMenuW(
            menu,
            autostart_flags,
            ids::APP_CMD_AUTOSTART,
            autostart_label.as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ids::APP_CMD_EXIT, exit.as_ptr());

        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Required for the menu to close when clicking elsewhere.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn base(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ICON_ID;
    data
}

fn copy_wide(destination: &mut [u16], text: &str) {
    let encoded: Vec<u16> = text
        .encode_utf16()
        .take(destination.len().saturating_sub(1))
        .collect();
    destination[..encoded.len()].copy_from_slice(&encoded);
    destination[encoded.len()] = 0;
}
