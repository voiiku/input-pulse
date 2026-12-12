use std::process::Command;

#[test]
fn standalone_help_does_not_require_a_configuration() {
    for flag in ["-h", "--help"] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .arg(flag)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("<command> <interval-seconds> [key-delay-seconds]"));
        assert!(!stdout.contains("default: 60"));
    }
}

#[test]
fn valid_full_arguments_with_help_skip_environment_checks() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["--help", "window", "Minecraft", "hello", "60"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage:"));
}

#[test]
fn help_takes_precedence_over_invalid_arguments() {
    for args in [
        vec!["--help", "window", "Minecraft", "!UNKNOWN!", "60"],
        vec!["--help", "screen", "worker", "status", "later"],
        vec!["--help", "unknown", "target", "hello"],
        vec!["--help", "--parallel", "0"],
        vec!["--help", "--"],
        vec!["--parallel", "--help"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage:"));
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn argument_errors_include_usage_once() {
    for (args, message) in [
        (
            vec!["window", "Minecraft"],
            "missing required positional arguments",
        ),
        (
            vec!["window", "Minecraft", "hello"],
            "missing required positional arguments",
        ),
        (
            vec!["unknown", "target", "hello"],
            "unsupported target: unknown",
        ),
        (
            vec!["window", "Minecraft", "!UNKNOWN!", "60"],
            "invalid input token: !UNKNOWN!",
        ),
        (
            vec!["window", "Minecraft", "!CTRL++A!", "60"],
            "invalid input token: !CTRL++A!",
        ),
        (
            vec!["window", "Minecraft", "!CTRL+CTRL+A!", "60"],
            "invalid input token: !CTRL+CTRL+A!",
        ),
        (
            vec!["screen", "worker", "status", "later"],
            "interval must be an unsigned integer number of seconds",
        ),
        (
            vec!["window", "Minecraft", "hello", "60", "bad"],
            "input delay must be a non-negative number of seconds within the supported duration range",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.starts_with(&format!("Error: {message}\n\nUsage:")),
            "unexpected diagnostic: {stderr}"
        );
        assert_eq!(stderr.matches("Error: ").count(), 1, "{stderr}");
        assert_eq!(stderr.matches("Usage:").count(), 1, "{stderr}");
    }
}

#[test]
fn parallel_option_requires_a_positive_integer() {
    for (args, success) in [
        (
            &[
                "--help",
                "--parallel",
                "2",
                "screen",
                "worker",
                "hello",
                "60",
            ][..],
            true,
        ),
        (
            &["--parallel", "0", "screen", "worker", "hello", "60"][..],
            false,
        ),
        (
            &[
                "--parallel",
                "2",
                "--parallel",
                "3",
                "screen",
                "worker",
                "hello",
                "60",
            ][..],
            false,
        ),
        (&["--parallel"][..], false),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success);
        if !success {
            assert_eq!(output.status.code(), Some(2));
            assert!(String::from_utf8_lossy(&output.stderr).starts_with(
                "Error: --parallel must be specified at most once with a positive integer\n\nUsage:"
            ));
        }
    }
}

#[test]
fn background_options_are_rejected() {
    for option in ["-b", "--background"] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args([option, "screen", "worker", "status", "60"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains(&format!("unsupported option: {option}"))
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_rejects_parallel_window_mode() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["--parallel", "2", "window", "Editor", "hello", "60"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("concurrent window input is not supported on macOS")
    );
    assert!(output.stdout.is_empty());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn unsupported_window_modifier_is_a_platform_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["window", "Editor", "!COMMAND+V!", "60"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&output.stderr).contains("only supported by macOS"));
}

#[test]
fn end_of_options_marker_is_rejected() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["--", "window", "Editor", "hello"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unsupported option: --"), "{stderr}");
    assert_eq!(stderr.matches("Usage:").count(), 1, "{stderr}");
}

#[cfg(target_os = "linux")]
#[test]
fn invalid_configuration_is_reported_before_environment() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["window", "Minecraft", "!UNKNOWN!", "60"])
        .env("XDG_SESSION_TYPE", "wayland")
        .env("WAYLAND_DISPLAY", "input-pulse-test")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("invalid input token"));
    assert!(!error.contains("does not support Wayland sessions"));
}

#[cfg(target_os = "linux")]
#[test]
fn environment_error_does_not_include_usage() {
    for (session_type, wayland_display) in [
        (Some("wayland"), None),
        (None, Some("input-pulse-test")),
        (Some("wayland"), Some("input-pulse-test")),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_input-pulse"));
        command.args(["window", "Minecraft", "hello", "60"]);
        match session_type {
            Some(value) => {
                command.env("XDG_SESSION_TYPE", value);
            }
            None => {
                command.env_remove("XDG_SESSION_TYPE");
            }
        }
        match wayland_display {
            Some(value) => {
                command.env("WAYLAND_DISPLAY", value);
            }
            None => {
                command.env_remove("WAYLAND_DISPLAY");
            }
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(3));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.starts_with("Error: "), "{stderr}");
        assert_eq!(stderr.matches("Error: ").count(), 1, "{stderr}");
        assert!(stderr.contains("does not support Wayland sessions"));
        assert!(!stderr.contains("Usage:"), "{stderr}");
        assert!(output.stdout.is_empty());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn ssh_without_session_type_reports_missing_or_invalid_display() {
    for display in [
        None,
        Some(""),
        Some("invalid-display"),
        Some("127.0.0.1:65535"),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_input-pulse"));
        command
            .args(["window", "Minecraft", "hello", "60"])
            .env_remove("XDG_SESSION_TYPE")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("XAUTHORITY");
        match display {
            Some(value) => {
                command.env("DISPLAY", value);
            }
            None => {
                command.env_remove("DISPLAY");
            }
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(4));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("cannot connect to the X11 display server"),
            "{stderr}"
        );
        assert!(!stderr.contains("Wayland sessions"), "{stderr}");
        assert!(!stderr.contains("Usage:"), "{stderr}");
        if display.is_none_or(str::is_empty) {
            assert!(
                stderr.contains("DISPLAY is not set or is empty"),
                "{stderr}"
            );
        }

        if display == Some("127.0.0.1:65535") {
            assert!(stderr.contains("TCP port range"), "{stderr}");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn missing_screen_is_an_environment_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["screen", "worker", "status", "60"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&output.stderr).contains("GNU screen availability"));
}

#[cfg(target_os = "windows")]
#[test]
fn screen_is_an_unsupported_platform_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["screen", "worker", "status", "60"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
}
