//! Per-user autostart via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use std::{io, path::Path};

use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
    },
};

use crate::util::wide;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "RustSwitcher";

/// Wrapper that always closes a registry key handle.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

/// Whether the current executable is registered for autostart.
pub fn is_enabled() -> bool {
    let Some(current) = current_exe() else {
        return false;
    };
    let Some(value) = read_value() else {
        return false;
    };
    same_path(&unquote(&value), &current)
}

/// Adds or removes the current executable from the per-user `Run` key.
pub fn set_enabled(enabled: bool) -> io::Result<()> {
    if enabled {
        let current = std::env::current_exe()?;
        write_value(&command_line(&current))
    } else {
        delete_value()
    }
}

fn current_exe() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    let text = path.to_string_lossy().into_owned();
    Some(text)
}

/// Quotes the executable path so spaces and special characters survive.
fn command_line(path: &Path) -> Vec<u16> {
    let mut text = String::from("\"");
    text.push_str(&path.to_string_lossy());
    text.push('"');
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed)
        .to_string()
}

fn same_path(a: &str, b: &str) -> bool {
    a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
}

fn read_value() -> Option<String> {
    let subkey = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size < 2 {
        return None;
    }
    let mut data = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let used = (size as usize / 2).min(data.len());
    let end = data[..used]
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(used);
    Some(String::from_utf16_lossy(&data[..end]))
}

fn write_value(value: &[u16]) -> io::Result<()> {
    let subkey = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let mut raw: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut raw,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let key = Key(raw);
    let bytes = std::mem::size_of_val(value);
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr() as *const u8,
            bytes as u32,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn delete_value() -> io::Result<()> {
    let subkey = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let mut raw: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut raw,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let key = Key(raw);
    let status = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_is_quoted() {
        let wide = command_line(Path::new(r"C:\Program Files\RustSwitcher\rswitcher.exe"));
        let text = String::from_utf16(&wide[..wide.len() - 1]).unwrap();
        assert_eq!(text, "\"C:\\Program Files\\RustSwitcher\\rswitcher.exe\"");
        assert_eq!(wide[wide.len() - 1], 0);
    }

    #[test]
    fn unquote_and_compare_paths() {
        assert_eq!(unquote("\"C:\\Tools\\a.exe\""), "C:\\Tools\\a.exe");
        assert_eq!(unquote(" C:\\Tools\\a.exe "), "C:\\Tools\\a.exe");
        assert!(same_path(r"C:\Tools\A.exe", r"c:/tools\a.exe"));
        assert!(!same_path(r"C:\Tools\a.exe", r"C:\Tools\b.exe"));
    }
}
