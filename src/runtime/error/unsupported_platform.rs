use std::fmt;

/// An operation unavailable on the current platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsupportedPlatformError {
    MacosConcurrentWindows,
    CommandModifier,
    ScreenOnWindows,
    WaylandWindows,
}

impl fmt::Display for UnsupportedPlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use UnsupportedPlatformError::*;
        match self {
            MacosConcurrentWindows => {
                f.write_str("concurrent window input is not supported on macOS")
            }
            CommandModifier => {
                f.write_str("the COMMAND modifier is only supported by macOS window targets")
            }
            ScreenOnWindows => f.write_str("screen session mode is not supported on Windows"),
            WaylandWindows => f.write_str("Linux window mode does not support Wayland sessions"),
        }
    }
}

impl std::error::Error for UnsupportedPlatformError {}
