use super::{InputPulseError, InvalidArgumentError, UnsupportedPlatformError};
use std::fmt;

/// A worker, target discovery, or input delivery failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    InvalidConfiguration(Box<InputPulseError>),
    InvalidInput(InvalidArgumentError),
    UnsupportedPlatform(UnsupportedPlatformError),
    PreviousWorker,
    WorkerStart(String),
    WorkerPanic(String),
    TargetFailures(Vec<(String, RuntimeError)>),
    ClipboardNul,
    ClipboardUnresolved,
    ClipboardOpen(String),
    ClipboardNoUnicode(String),
    ClipboardSize,
    ClipboardLock(String),
    ClipboardUtf16(String),
    ClipboardUnterminated,
    ClipboardUnlock(u32),
    ClipboardClose(String),
    ClipboardReadAndClose(Box<RuntimeError>, Box<RuntimeError>),
    ClipboardUnavailable,
    ClipboardCommand(String, String),
    ClipboardCommandFailed(String, String, String),
    ClipboardUtf8(String),
    X11Operation(String),
    X11KeyMissing,
    X11Modifier,
    MacosEnumerate(String),
    MacosPermissions(String),
    MacosWindowUtf8(String),
    MacosEventSource,
    MacosKeyEvent,
    MacosTextKeyDown,
    MacosTextKeyUp,
    MacosUnsupportedKey(String),
    WindowsVirtualKey(u8, String),
    WindowsText(String),
    WindowsReleaseKeys(Box<RuntimeError>, Vec<RuntimeError>),
    WindowsUnsupportedKey(char),
    ScreenList(String),
    ScreenListFailed(String),
    ScreenListUtf8(String),
    ScreenListUnrecognized(String),
    ScreenSend(usize, String, String),
    ScreenSendFailed(usize, String, String),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use RuntimeError::*;
        match self {
            InvalidConfiguration(error) => error.fmt(f),
            InvalidInput(error) => error.fmt(f),
            UnsupportedPlatform(error) => error.fmt(f),
            PreviousWorker => f.write_str("collect the previous worker with stop() or wait() before starting again"),
            WorkerStart(error) => write!(f, "failed to start input worker: {error}"),
            WorkerPanic(detail) => write!(f, "input worker panicked: {detail}"),
            TargetFailures(failures) => {
                for (index, (name, error)) in failures.iter().enumerate() {
                    if index != 0 { f.write_str("\n")?; }
                    write!(f, "{name}: {error}")?;
                }
                Ok(())
            }
            ClipboardNul => f.write_str("clipboard text contains a NUL character"),
            ClipboardUnresolved => f.write_str("clipboard input was not resolved"),
            ClipboardOpen(error) => write!(f, "failed to open clipboard: {error}"),
            ClipboardNoUnicode(error) => write!(f, "clipboard does not contain Unicode text: {error}"),
            ClipboardSize => f.write_str("invalid clipboard Unicode text size"),
            ClipboardLock(error) => write!(f, "failed to lock clipboard text: {error}"),
            ClipboardUtf16(error) => write!(f, "clipboard text is not valid UTF-16: {error}"),
            ClipboardUnterminated => f.write_str("clipboard Unicode text is not terminated"),
            ClipboardUnlock(code) => write!(f, "failed to unlock clipboard text: OS error {code}"),
            ClipboardClose(error) => write!(f, "failed to close clipboard: {error}"),
            ClipboardReadAndClose(read, close) => write!(f, "{read}; {close}"),
            ClipboardUnavailable => f.write_str("clipboard input requires a graphical clipboard (DISPLAY or WAYLAND_DISPLAY)"),
            ClipboardCommand(program, error) => write!(f, "failed to run {program} to read clipboard: {error}"),
            ClipboardCommandFailed(program, status, detail) => write!(f, "{program} could not read clipboard ({status}): {detail}"),
            ClipboardUtf8(error) => write!(f, "clipboard text is not valid UTF-8: {error}"),
            X11Operation(error) => write!(f, "X11 operation failed: {error}"),
            X11KeyMissing => f.write_str("X11 operation failed: the required key was not found in the current keyboard mapping"),
            X11Modifier => f.write_str("X11 operation failed: the current keyboard mapping requires an unsupported modifier combination"),
            MacosEnumerate(error) => write!(f, "macOS automation failed while enumerating windows: {error}"),
            MacosPermissions(detail) => write!(f, "macOS automation failed while enumerating windows; grant Accessibility, Automation, and Input Monitoring permissions to the host application ({detail})"),
            MacosWindowUtf8(error) => write!(f, "macOS window list was not valid UTF-8: {error}"),
            MacosEventSource => f.write_str("failed to create a macOS keyboard event source"),
            MacosKeyEvent => f.write_str("failed to create a macOS keyboard event"),
            MacosTextKeyDown => f.write_str("failed to create a macOS text key-down event"),
            MacosTextKeyUp => f.write_str("failed to create a macOS text key-up event"),
            MacosUnsupportedKey(key) => write!(f, "unsupported macOS simulated key: {key}"),
            WindowsVirtualKey(key, error) => write!(f, "failed to send virtual key {key:#x} to window ({error})"),
            WindowsText(error) => write!(f, "failed to send Unicode text to window ({error})"),
            WindowsReleaseKeys(error, cleanup) => {
                write!(f, "{error}; failed to release keys: ")?;
                for (index, error) in cleanup.iter().enumerate() {
                    if index != 0 { f.write_str("; ")?; }
                    error.fmt(f)?;
                }
                Ok(())
            }
            WindowsUnsupportedKey(key) => write!(f, "unsupported Windows simulated key: {key:?}"),
            ScreenList(error) => write!(f, "failed to list GNU screen sessions: {error}"),
            ScreenListFailed(detail) => write!(f, "failed to list GNU screen sessions ({detail})"),
            ScreenListUtf8(error) => write!(f, "GNU screen session list was not valid UTF-8: {error}"),
            ScreenListUnrecognized(output) => write!(f, "unrecognized GNU screen session list: {output}"),
            ScreenSend(index, session, error) => write!(f, "failed to send input step {index} to GNU screen session {session}: {error}; earlier steps may already have been delivered"),
            ScreenSendFailed(index, session, detail) => write!(f, "failed to send input step {index} to GNU screen session {session} ({detail}); earlier steps may already have been delivered"),
        }
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidConfiguration(error) => Some(error.as_ref()),
            Self::InvalidInput(error) => Some(error),
            Self::UnsupportedPlatform(error) => Some(error),
            Self::ClipboardReadAndClose(error, _) | Self::WindowsReleaseKeys(error, _) => {
                Some(error.as_ref())
            }
            _ => None,
        }
    }
}

impl From<InvalidArgumentError> for RuntimeError {
    fn from(error: InvalidArgumentError) -> Self {
        Self::InvalidInput(error)
    }
}

impl From<UnsupportedPlatformError> for RuntimeError {
    fn from(error: UnsupportedPlatformError) -> Self {
        Self::UnsupportedPlatform(error)
    }
}
