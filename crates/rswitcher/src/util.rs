//! Small Win32 helpers shared by the windows.

/// Converts a Rust string into a NUL-terminated UTF-16 buffer.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Debug-only diagnostics. Never logs typed text.
pub fn debug_note(message: &str) {
    #[cfg(debug_assertions)]
    eprintln!("rswitcher: {message}");
    #[cfg(not(debug_assertions))]
    let _ = message;
}
