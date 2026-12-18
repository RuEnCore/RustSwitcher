//! The low-level keyboard hook.
//!
//! The callback runs on the thread that installed the hook and must return
//! quickly: Windows silently removes hooks that exceed its timeout. All the
//! real work therefore happens in [`crate::app`] with small, bounded data
//! structures, and the callback itself only filters events.
//!
//! Mouse clicks are tracked with raw input in [`crate::platform::window`]
//! instead of a `WH_MOUSE_LL` hook: a global mouse hook runs on this thread
//! too and adds latency to every mouse event, which is very noticeable while
//! scrolling long lists.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rswitcher_core::keymap::vk;
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64},
    UI::WindowsAndMessaging::{
        CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
        LLKHF_INJECTED, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    },
};

use crate::{
    app,
    platform::{inject, modifiers},
};

/// Installs the global keyboard hook on the calling thread.
pub fn install() -> Result<HHOOK, std::io::Error> {
    let hook = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        Err(std::io::Error::last_os_error())
    } else {
        modifiers::initialize();
        Ok(hook)
    }
}

pub fn uninstall(hook: HHOOK) {
    unsafe {
        UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kbd = &*(lparam as *const KBDLLHOOKSTRUCT);
        let ours = kbd.dwExtraInfo == inject::MAGIC || inject::is_injecting();
        if !ours && kbd.flags & LLKHF_INJECTED != 0 {
            // Text appeared without real keystrokes: the buffer is stale,
            // unless it is still an unfinished snippet trigger.
            app::soft_reset_engine();
        } else if !ours {
            let key = kbd.vkCode as u16;
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP);
            if down || up {
                modifiers::update(key, down);
            }
            match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let is_pause = matches!(key, vk::PAUSE | vk::CANCEL);
                    let now = GetTickCount64();
                    // Ctrl+Pause may arrive as VK_CANCEL right after VK_PAUSE
                    // (or the other way round): run the hotkey only once per
                    // physical press. The time window is a fallback for
                    // keyboards whose Pause key-up never reaches the hook.
                    if is_pause && now < HOTKEY_LATCH_UNTIL.load(Ordering::SeqCst) {
                        SWALLOWED_VK.store(kbd.vkCode, Ordering::SeqCst);
                        return 1;
                    }
                    if app::handle_key(kbd) {
                        // The replacement already re-typed the trigger
                        // character. Remember the key so its key-up is
                        // swallowed as well.
                        if is_pause {
                            HOTKEY_LATCH_UNTIL.store(now.saturating_add(150), Ordering::SeqCst);
                        }
                        SWALLOWED_VK.store(kbd.vkCode, Ordering::SeqCst);
                        return 1;
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    if matches!(key, vk::PAUSE | vk::CANCEL) {
                        HOTKEY_LATCH_UNTIL.store(0, Ordering::SeqCst);
                    }
                    if SWALLOWED_VK.load(Ordering::SeqCst) == kbd.vkCode {
                        SWALLOWED_VK.store(0, Ordering::SeqCst);
                        return 1;
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Virtual-key code whose key-down was swallowed and whose key-up must be too.
static SWALLOWED_VK: AtomicU32 = AtomicU32::new(0);

/// Set while a Pause/Cancel hotkey press must not run again.
static HOTKEY_LATCH_UNTIL: AtomicU64 = AtomicU64::new(0);
