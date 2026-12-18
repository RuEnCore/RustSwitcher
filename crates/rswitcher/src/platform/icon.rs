//! Runtime loading of the embedded `.ico` file.
//!
//! The icon is kept as a plain byte array in the repository and parsed here,
//! which avoids a resource compiler in the build. `CreateIconFromResourceEx`
//! consumes a single icon image (the payload of an `ICONDIRENTRY`), so the
//! container is parsed and the entry closest to the requested size is picked.

use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON};

const ICO: &[u8] = include_bytes!("../../../../data/icons/rswitcher.ico");

/// `dwVer` expected by `CreateIconFromResourceEx` for icons.
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

/// Creates an `HICON` from the embedded icon file.
pub fn load(size: i32) -> Option<HICON> {
    let (image, width, height) = best_entry(ICO, size)?;
    let icon = unsafe {
        CreateIconFromResourceEx(
            image.as_ptr(),
            image.len() as u32,
            1,
            ICON_RESOURCE_VERSION,
            width,
            height,
            0,
        )
    };
    if icon.is_null() {
        None
    } else {
        Some(icon)
    }
}

/// Picks the icon image closest to `wanted` pixels.
fn best_entry(ico: &[u8], wanted: i32) -> Option<(&[u8], i32, i32)> {
    if ico.len() < 6 || ico[0..2] != [0, 0] || ico[2..4] != [1, 0] {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(usize, usize, usize, i32, i32)> = None;
    for index in 0..count {
        let base = 6 + index * 16;
        if base + 16 > ico.len() {
            return None;
        }
        let width = if ico[base] == 0 {
            256
        } else {
            i32::from(ico[base])
        };
        let height = if ico[base + 1] == 0 {
            256
        } else {
            i32::from(ico[base + 1])
        };
        let len = u32::from_le_bytes([ico[base + 8], ico[base + 9], ico[base + 10], ico[base + 11]])
            as usize;
        let offset = u32::from_le_bytes([
            ico[base + 12],
            ico[base + 13],
            ico[base + 14],
            ico[base + 15],
        ]) as usize;
        if offset + len > ico.len() {
            continue;
        }
        let diff = (width - wanted).unsigned_abs() as usize;
        if best.is_none_or(|(best_diff, ..)| diff < best_diff) {
            best = Some((diff, offset, len, width, height));
        }
    }
    best.map(|(_, offset, len, width, height)| (&ico[offset..offset + len], width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ico_has_the_generated_sizes() {
        for size in [16, 24, 32, 48] {
            let (image, width, height) = best_entry(ICO, size).expect("size must be present");
            assert!(!image.is_empty());
            assert_eq!(width, size);
            assert_eq!(height, size);
        }
    }

    #[test]
    fn invalid_ico_is_rejected() {
        assert!(best_entry(&[], 16).is_none());
        assert!(best_entry(b"not an icon", 16).is_none());
    }
}
