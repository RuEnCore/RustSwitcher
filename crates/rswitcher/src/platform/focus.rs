//! Foreground-window and process-name tracking.

use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::{
            GetWindowThreadProcessId, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT,
        },
    },
};

/// What we know about the window that currently has focus.
#[derive(Debug, Clone)]
pub struct ForegroundInfo {
    /// Executable file name, e.g. `notepad.exe`.
    pub exe: Option<String>,
    /// True when the foreground window belongs to RustSwitcher itself.
    pub own_process: bool,
}

/// Resolves the executable behind `hwnd`.
pub fn describe(hwnd: HWND) -> ForegroundInfo {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let own_process = pid != 0 && pid == unsafe { GetCurrentProcessId() };
    if own_process || pid == 0 {
        return ForegroundInfo {
            exe: None,
            own_process,
        };
    }
    ForegroundInfo {
        exe: process_exe(pid),
        own_process,
    }
}

fn process_exe(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        Some(
            path.rsplit(['\\', '/'])
                .next()
                .unwrap_or(&path)
                .to_ascii_lowercase(),
        )
    }
}

/// Installs a hook that reacts immediately to foreground window changes.
///
/// Returns an opaque handle for [`uninstall_foreground_hook`].
pub fn install_foreground_hook() -> isize {
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    hook as isize
}

pub fn uninstall_foreground_hook(hook: isize) {
    if hook != 0 {
        unsafe {
            UnhookWinEvent(hook as HWINEVENTHOOK);
        }
    }
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    crate::app::on_foreground_changed();
}
