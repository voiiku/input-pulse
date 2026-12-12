use std::fmt;

/// An unavailable dependency or connection during startup checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvironmentError {
    X11DisplayMissing,
    X11DisplayPort,
    X11Connect(String),
    ScreenCheck(String),
    ScreenUnavailable(String),
}

impl fmt::Display for EnvironmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use EnvironmentError::*;
        match self {
            X11DisplayMissing => f.write_str("cannot connect to the X11 display server: DISPLAY is not set or is empty; for SSH, select an accessible X11 display and authorization"),
            X11DisplayPort => f.write_str("cannot connect to the X11 display server: DISPLAY number exceeds the TCP port range"),
            X11Connect(error) => write!(f, "cannot connect to the X11 display server: {error}"),
            ScreenCheck(error) => write!(f, "failed to check GNU screen availability: {error}"),
            ScreenUnavailable(detail) => write!(f, "GNU screen is unavailable ({detail})"),
        }
    }
}

impl std::error::Error for EnvironmentError {}
