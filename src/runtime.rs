mod config;
mod controller;
mod error;
mod event;
mod input;
mod screen;
mod window;

pub use config::{InputPulseConfig, TargetMode};
pub use controller::InputPulse;
pub use error::{
    EnvironmentError, InputPulseError, InvalidArgumentError, RuntimeError,
    UnsupportedPlatformError, error_message,
};
pub use event::RunEvent;

/// Checks whether a target mode is supported in the current environment.
///
/// This checks platform prerequisites without validating the input configuration
/// and does not write to stdout or stderr.
pub fn check_platform_support(target_mode: TargetMode) -> Result<(), InputPulseError> {
    #[cfg(target_os = "windows")]
    {
        match target_mode {
            TargetMode::Window => Ok(()),
            TargetMode::ScreenSession => Err(UnsupportedPlatformError::ScreenOnWindows.into()),
        }
    }

    #[cfg(target_os = "macos")]
    {
        if target_mode == TargetMode::ScreenSession {
            return check_screen_support();
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        if target_mode == TargetMode::ScreenSession {
            return check_screen_support();
        }

        use std::env;

        let session_type = env::var("XDG_SESSION_TYPE").ok();
        if is_wayland_session(
            session_type.as_deref(),
            env::var_os("WAYLAND_DISPLAY").is_some(),
        ) {
            return Err(UnsupportedPlatformError::WaylandWindows.into());
        }

        if env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
            return Err(EnvironmentError::X11DisplayMissing.into());
        }

        let display = x11rb::reexports::x11rb_protocol::parse_display::parse_display(None)
            .map_err(|error| EnvironmentError::X11Connect(error.to_string()))?;
        if x11_tcp_port_overflows(&display) {
            return Err(EnvironmentError::X11DisplayPort.into());
        }

        x11rb::connect(None).map_err(|error| EnvironmentError::X11Connect(error.to_string()))?;

        Ok(())
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn check_screen_support() -> Result<(), InputPulseError> {
    let output = std::process::Command::new("screen")
        .arg("-version")
        .output()
        .map_err(|error| EnvironmentError::ScreenCheck(error.to_string()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(EnvironmentError::ScreenUnavailable(screen::command_failure_detail(&output)).into())
    }
}

#[cfg(target_os = "linux")]
fn is_wayland_session(session_type: Option<&str>, wayland_display_present: bool) -> bool {
    wayland_display_present
        || session_type.is_some_and(|session_type| session_type.eq_ignore_ascii_case("wayland"))
}

#[cfg(target_os = "linux")]
fn x11_tcp_port_overflows(
    display: &x11rb::reexports::x11rb_protocol::parse_display::ParsedDisplay,
) -> bool {
    // x11rb adds 6000 in u16 arithmetic while constructing TCP addresses.
    let tcp_possible = (display.protocol.as_deref() != Some("unix")
        && !display.host.is_empty()
        && display.host != "unix")
        || (display.protocol.is_none() && display.host.is_empty());
    tcp_possible && display.display.checked_add(6000).is_none()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{is_wayland_session, x11_tcp_port_overflows};
    use x11rb::reexports::x11rb_protocol::parse_display::parse_display;

    #[test]
    fn rejects_explicit_wayland_but_allows_ssh_session_metadata() {
        assert!(is_wayland_session(Some("wayland"), false));
        assert!(is_wayland_session(Some("Wayland"), false));
        assert!(is_wayland_session(Some("x11"), true));
        assert!(is_wayland_session(None, true));
        assert!(!is_wayland_session(Some("x11"), false));
        assert!(!is_wayland_session(Some("X11"), false));
        assert!(!is_wayland_session(Some("tty"), false));
        assert!(!is_wayland_session(None, false));
        assert!(!is_wayland_session(Some(""), false));
    }

    #[test]
    fn validates_tcp_display_port_without_rejecting_unix_displays() {
        for value in [":59536", "127.0.0.1:65535"] {
            assert!(x11_tcp_port_overflows(&parse_display(Some(value)).unwrap()));
        }
        for value in [":59535", "127.0.0.1:10", "unix/:65535"] {
            assert!(!x11_tcp_port_overflows(
                &parse_display(Some(value)).unwrap()
            ));
        }
    }
}
