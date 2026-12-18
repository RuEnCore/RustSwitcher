//! Physical modifier state.
//!
//! Tracked from real key events only: the events RustSwitcher injects itself
//! (for example the temporary Ctrl release around a replacement) must never
//! change what we believe the user is holding.

use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN,
};

/// Modifiers currently held by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

const LCTRL: u32 = 1 << 0;
const RCTRL: u32 = 1 << 1;
const LSHIFT: u32 = 1 << 2;
const RSHIFT: u32 = 1 << 3;
const LMENU: u32 = 1 << 4;
const RMENU: u32 = 1 << 5;
const LWIN: u32 = 1 << 6;
const RWIN: u32 = 1 << 7;

const KEYS: [(u16, u32); 8] = [
    (VK_LCONTROL, LCTRL),
    (VK_RCONTROL, RCTRL),
    (VK_LSHIFT, LSHIFT),
    (VK_RSHIFT, RSHIFT),
    (VK_LMENU, LMENU),
    (VK_RMENU, RMENU),
    (VK_LWIN, LWIN),
    (VK_RWIN, RWIN),
];

static DOWN: AtomicU32 = AtomicU32::new(0);

/// Seeds the state from the keyboard at hook installation, so a modifier that
/// was already held when RustSwitcher started is not lost.
pub fn initialize() {
    let mut mask = 0;
    for (key, bit) in KEYS {
        if unsafe { (GetAsyncKeyState(key as i32) as u16 & 0x8000) != 0 } {
            mask |= bit;
        }
    }
    DOWN.store(mask, Ordering::SeqCst);
}

/// Updates the state from a real (not injected) key event.
pub fn update(vk: u16, down: bool) {
    let Some((_, bit)) = KEYS.iter().find(|(key, _)| *key == vk) else {
        return;
    };
    if down {
        DOWN.fetch_or(*bit, Ordering::SeqCst);
    } else {
        DOWN.fetch_and(!*bit, Ordering::SeqCst);
    }
}

/// Currently held modifiers.
pub fn current() -> Modifiers {
    decode(DOWN.load(Ordering::SeqCst))
}

/// Specific virtual-key codes of the held modifier keys, for temporary
/// release during text injection.
pub fn held_keys() -> Vec<u16> {
    let mask = DOWN.load(Ordering::SeqCst);
    KEYS.iter()
        .filter(|(_, bit)| mask & bit != 0)
        .map(|(key, _)| *key)
        .collect()
}

fn decode(mask: u32) -> Modifiers {
    Modifiers {
        ctrl: mask & (LCTRL | RCTRL) != 0,
        shift: mask & (LSHIFT | RSHIFT) != 0,
        alt: mask & (LMENU | RMENU) != 0,
        win: mask & (LWIN | RWIN) != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_decoding() {
        assert_eq!(decode(0), Modifiers::default());
        assert_eq!(
            decode(LCTRL | RSHIFT | RMENU | RWIN),
            Modifiers {
                ctrl: true,
                shift: true,
                alt: true,
                win: true
            }
        );
    }
}
