//! Text injection through `SendInput`.
//!
//! Every event we send carries [`MAGIC`] in `dwExtraInfo`, and a global flag
//! is raised while `SendInput` runs. The keyboard hook checks both and never
//! processes its own output, which is what stops the feedback loop between
//! injection and the hook.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VK_BACK, VK_CAPITAL,
};

use crate::platform::modifiers;

/// Marker written into `dwExtraInfo` of every injected event.
pub const MAGIC: usize = 0x5253_5701; // "RSW" + version 1

static INJECTING: AtomicBool = AtomicBool::new(false);

/// Whether `SendInput` is currently running on this process.
pub fn is_injecting() -> bool {
    INJECTING.load(Ordering::SeqCst)
}

/// Erases `backspaces` characters and types `text` as Unicode.
///
/// Modifiers that are physically held (for example Ctrl right after
/// `Ctrl+Pause`) are released for the duration of the injection and pressed
/// again afterwards: otherwise the application sees Ctrl+Backspace and
/// Ctrl+<char> shortcuts, deletes text and swallows the replacement.
///
/// Backspaces, the text and the modifier events are sent in a single
/// `SendInput` call. Unicode injection is layout independent, so the same code
/// works for Latin and Cyrillic text. Returns false when Windows rejected the
/// input (for example because the target window runs at a higher integrity
/// level).
pub fn replace_text(backspaces: usize, text: &str, release_caps_lock: bool) -> bool {
    if backspaces == 0 && text.is_empty() && !release_caps_lock {
        return true;
    }
    let held = modifiers::held_keys();
    let steps = plan(backspaces, text, &held, release_caps_lock);
    let mut inputs: Vec<INPUT> = Vec::with_capacity(steps.len() * 2);
    for step in steps {
        match step {
            Step::KeyUp(key) => inputs.push(key_input(key, 0, KEYEVENTF_KEYUP)),
            Step::KeyDown(key) => inputs.push(key_input(key, 0, 0)),
            Step::CapsLock => {
                inputs.push(key_input(VK_CAPITAL, 0, 0));
                inputs.push(key_input(VK_CAPITAL, 0, KEYEVENTF_KEYUP));
            }
            Step::Backspace => {
                inputs.push(key_input(VK_BACK, 0, 0));
                inputs.push(key_input(VK_BACK, 0, KEYEVENTF_KEYUP));
            }
            Step::Char(unit) => {
                inputs.push(key_input(0, unit, KEYEVENTF_UNICODE));
                inputs.push(key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
    }
    if inputs.is_empty() {
        return true;
    }

    INJECTING.store(true, Ordering::SeqCst);
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    INJECTING.store(false, Ordering::SeqCst);
    sent == inputs.len() as u32
}

/// One logical step of a replacement, before it is expanded into Win32 input
/// events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    KeyUp(u16),
    KeyDown(u16),
    CapsLock,
    Backspace,
    Char(u16),
}

/// Orders a replacement: held modifiers go up first, CapsLock is turned off
/// when requested, the text is typed, and the modifiers are pressed again at
/// the end.
fn plan(backspaces: usize, text: &str, held: &[u16], release_caps_lock: bool) -> Vec<Step> {
    let mut steps = Vec::with_capacity(held.len() * 2 + backspaces + text.encode_utf16().count());
    for key in held {
        steps.push(Step::KeyUp(*key));
    }
    if release_caps_lock {
        steps.push(Step::CapsLock);
    }
    for _ in 0..backspaces {
        steps.push(Step::Backspace);
    }
    for unit in text.encode_utf16() {
        steps.push(Step::Char(unit));
    }
    for key in held {
        steps.push(Step::KeyDown(*key));
    }
    steps
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LCONTROL, VK_LSHIFT};

    #[test]
    fn modifiers_are_released_first_and_restored_last() {
        let steps = plan(2, "ab", &[VK_LCONTROL], false);
        assert_eq!(steps.first(), Some(&Step::KeyUp(VK_LCONTROL)));
        assert_eq!(steps.last(), Some(&Step::KeyDown(VK_LCONTROL)));
        assert_eq!(
            steps
                .iter()
                .filter(|step| matches!(step, Step::Char(_)))
                .count(),
            2
        );
        assert_eq!(
            steps
                .iter()
                .filter(|step| matches!(step, Step::Backspace))
                .count(),
            2
        );
    }

    #[test]
    fn plain_replacement_has_no_modifier_events() {
        let steps = plan(1, "x", &[], false);
        assert_eq!(steps, vec![Step::Backspace, Step::Char(u16::from(b'x'))]);
    }

    #[test]
    fn caps_lock_release_is_planned_before_the_text() {
        let steps = plan(1, "x", &[], true);
        assert_eq!(
            steps,
            vec![Step::CapsLock, Step::Backspace, Step::Char(u16::from(b'x'))]
        );
    }

    #[test]
    fn every_held_modifier_is_handled() {
        let held = [VK_LCONTROL, VK_LSHIFT];
        let steps = plan(0, "x", &held, false);
        assert_eq!(
            &steps[..2],
            &[Step::KeyUp(VK_LCONTROL), Step::KeyUp(VK_LSHIFT)]
        );
        assert_eq!(
            &steps[steps.len() - 2..],
            &[Step::KeyDown(VK_LCONTROL), Step::KeyDown(VK_LSHIFT)]
        );
    }
}
