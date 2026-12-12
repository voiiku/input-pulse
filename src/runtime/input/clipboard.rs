use crate::RuntimeError;

#[cfg(target_os = "windows")]
pub(crate) fn read_text() -> Result<String, RuntimeError> {
    use std::{ptr, slice};
    use winapi::shared::minwindef::HGLOBAL;
    use winapi::um::errhandlingapi::{GetLastError, SetLastError};
    use winapi::um::winbase::{GlobalLock, GlobalSize, GlobalUnlock};
    use winapi::um::winuser::{CF_UNICODETEXT, CloseClipboard, GetClipboardData, OpenClipboard};

    if unsafe { OpenClipboard(ptr::null_mut()) } == 0 {
        return Err(RuntimeError::ClipboardOpen(
            std::io::Error::last_os_error().to_string(),
        ));
    }

    let result = (|| {
        let handle = unsafe { GetClipboardData(CF_UNICODETEXT) } as HGLOBAL;
        if handle.is_null() {
            return Err(RuntimeError::ClipboardNoUnicode(
                std::io::Error::last_os_error().to_string(),
            ));
        }
        let size = unsafe { GlobalSize(handle) };
        if size < 2 || size % 2 != 0 || size > isize::MAX as usize {
            return Err(RuntimeError::ClipboardSize);
        }
        let data = unsafe { GlobalLock(handle) } as *const u16;
        if data.is_null() {
            return Err(RuntimeError::ClipboardLock(
                std::io::Error::last_os_error().to_string(),
            ));
        }
        let units = unsafe { slice::from_raw_parts(data, size / 2) };
        let text = match units.iter().position(|unit| *unit == 0) {
            Some(end) => String::from_utf16(&units[..end])
                .map_err(|error| RuntimeError::ClipboardUtf16(error.to_string())),
            None => Err(RuntimeError::ClipboardUnterminated),
        };
        unsafe { SetLastError(0) };
        if unsafe { GlobalUnlock(handle) } == 0 {
            let code = unsafe { GetLastError() };
            if code != 0 {
                return Err(RuntimeError::ClipboardUnlock(code));
            }
        }
        text
    })();

    let close_result = if unsafe { CloseClipboard() } == 0 {
        Err(RuntimeError::ClipboardClose(
            std::io::Error::last_os_error().to_string(),
        ))
    } else {
        Ok(())
    };
    match (result, close_result) {
        (Ok(text), Ok(())) => Ok(text),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(read_error), Err(close_error)) => Err(RuntimeError::ClipboardReadAndClose(
            Box::new(read_error),
            Box::new(close_error),
        )),
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn read_text() -> Result<String, RuntimeError> {
    read_command("/usr/bin/pbpaste", &["-Prefer", "txt"])
}

#[cfg(target_os = "linux")]
pub(crate) fn read_text() -> Result<String, RuntimeError> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        read_command("wl-paste", &["--no-newline", "--type", "text"])
    } else if std::env::var_os("DISPLAY").is_some() {
        read_command(
            "xclip",
            &["-selection", "clipboard", "-target", "UTF8_STRING", "-out"],
        )
    } else {
        Err(RuntimeError::ClipboardUnavailable)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read_command(program: &str, args: &[&str]) -> Result<String, RuntimeError> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|error| RuntimeError::ClipboardCommand(program.to_owned(), error.to_string()))?;
    if !output.status.success() {
        return Err(RuntimeError::ClipboardCommandFailed(
            program.to_owned(),
            output.status.to_string(),
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| RuntimeError::ClipboardUtf8(error.to_string()))
}
