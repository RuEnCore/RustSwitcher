//! Main hidden window and the thread message loop.
//!
//! The window exists to receive tray callbacks and menu commands. It is never
//! shown. The same thread owns the keyboard hook, which requires a message
//! loop too.

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::{
            GetRawInputData, RegisterRawInputDevices, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
            RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEMOUSE,
        },
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, LoadCursorW,
            PostQuitMessage, RegisterClassW, TranslateMessage, HICON, IDC_ARROW, MSG,
            RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN,
            WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_INPUT, WM_INPUTLANGCHANGE, WM_LBUTTONDBLCLK,
            WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
        },
    },
};

use crate::{app, ids, platform::tray, util::wide};

pub const MAIN_CLASS: &str = "RustSwitcherMain";

/// Registers the window class and creates the hidden main window.
pub fn create_main_window(icon: isize) -> Result<HWND, std::io::Error> {
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide(MAIN_CLASS);
        let window_name = wide("RustSwitcher");
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(main_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon as HICON,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        register_raw_mouse(hwnd);
        Ok(hwnd)
    }
}

/// Registers raw mouse input for this window. Unlike a `WH_MOUSE_LL` hook it
/// does not sit in the input path of every mouse event, so it cannot make the
/// cursor lag.
fn register_raw_mouse(hwnd: HWND) {
    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01, // HID usage page: generic desktop
        usUsage: 0x02,     // HID usage: mouse
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    unsafe {
        RegisterRawInputDevices(&device, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32);
    }
}

/// Resets the tracked text when a mouse button goes down: the caret may have
/// moved anywhere.
fn handle_raw_input(lparam: LPARAM) {
    let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let copied = unsafe {
        GetRawInputData(
            lparam as _,
            RID_INPUT,
            &mut raw as *mut RAWINPUT as *mut _,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if copied == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    let flags = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags };
    let buttons = (RI_MOUSE_LEFT_BUTTON_DOWN
        | RI_MOUSE_RIGHT_BUTTON_DOWN
        | RI_MOUSE_MIDDLE_BUTTON_DOWN) as u16;
    if flags & buttons != 0 {
        app::soft_reset_engine();
    }
}

/// Runs the classic blocking message loop until `WM_QUIT`.
pub fn message_loop() {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        ids::WM_TRAY_CALLBACK => {
            match lparam as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => tray::show_menu(
                    hwnd,
                    app::is_paused(),
                    app::is_autostart_enabled(),
                    app::ui_language(),
                ),
                WM_LBUTTONDBLCLK => app::open_settings(),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                ids::APP_CMD_SETTINGS => app::open_settings(),
                ids::APP_CMD_PAUSE => app::toggle_pause(),
                ids::APP_CMD_AUTOSTART => app::toggle_autostart(),
                ids::APP_CMD_EXIT => PostQuitMessage(0),
                _ => {}
            }
            0
        }
        WM_INPUT => {
            handle_raw_input(lparam);
            0
        }
        WM_INPUTLANGCHANGE => {
            app::on_layout_changed();
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
