use std::{ffi::OsString, process::Command};

fn assert_non_unicode_argument_is_rejected(command: &mut Command, arguments: &[OsString]) {
    let output = command.args(arguments).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("Error: arguments must be valid Unicode\n\nUsage:"),
        "{stderr}"
    );
    assert_eq!(stderr.matches("Error: ").count(), 1);
    assert_eq!(stderr.matches("Usage:").count(), 1);
    assert!(!stderr.contains("sensitive-marker"));
    assert!(!stderr.contains("panic"));
}

#[test]
fn non_unicode_arguments_are_rejected_before_help_or_runtime() {
    #[cfg(unix)]
    let (invalid, invalid_option, dir, marker) = {
        use std::fs;
        use std::os::unix::{ffi::OsStringExt, fs::PermissionsExt};
        use std::time::{SystemTime, UNIX_EPOCH};

        let dir = std::env::temp_dir().join(format!(
            "input-pulse-unicode-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let screen = dir.join("screen");
        fs::write(&screen, "#!/bin/sh\nprintf invoked > \"$TEST_MARKER\"\n").unwrap();
        fs::set_permissions(&screen, fs::Permissions::from_mode(0o700)).unwrap();
        let marker = dir.join("invoked");
        (
            OsString::from_vec(b"sensitive-marker\xff".to_vec()),
            OsString::from_vec(b"--sensitive-marker\xff".to_vec()),
            dir,
            marker,
        )
    };
    #[cfg(windows)]
    let (invalid, invalid_option) = {
        use std::os::windows::ffi::OsStringExt;

        let invalid = |value: &str| {
            OsString::from_wide(&value.encode_utf16().chain([0xD800]).collect::<Vec<_>>())
        };
        (invalid("sensitive-marker"), invalid("--sensitive-marker"))
    };
    for arguments in [
        vec![invalid_option, "screen".into(), "worker".into()],
        vec![
            "screen".into(),
            invalid.clone(),
            "status".into(),
            "60".into(),
        ],
        vec![
            "screen".into(),
            "worker".into(),
            invalid.clone(),
            "60".into(),
        ],
        vec!["--help".into(), invalid.clone()],
        vec!["--version".into(), invalid.clone()],
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_input-pulse"));
        #[cfg(unix)]
        command.env("PATH", &dir).env("TEST_MARKER", &marker);
        #[cfg(windows)]
        command.env("PATH", "");
        assert_non_unicode_argument_is_rejected(&mut command, &arguments);
        #[cfg(unix)]
        assert!(!marker.exists(), "screen was unexpectedly invoked");
    }
    #[cfg(unix)]
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn non_utf8_program_name_does_not_invalidate_arguments() {
    use std::os::unix::{ffi::OsStringExt, process::CommandExt};

    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .arg0(OsString::from_vec(b"program\xff".to_vec()))
        .arg("--help")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8(output.stdout).unwrap().contains("Usage:"));
    assert!(output.stderr.is_empty());
}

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
        vec!["--help", "--parallel=0"],
        vec!["--help", "--"],
        vec!["--help", "--version", "--unknown"],
        vec!["--parallel=bad", "--help"],
        vec!["--version", "--help"],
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
fn version_is_reported_without_starting_input() {
    let expected = format!("input-pulse {}\n", env!("CARGO_PKG_VERSION"));
    for args in [
        &["-V"][..],
        &["--version"][..],
        &["--version", "-V"][..],
        &["--quiet", "--version"][..],
        &["--parallel=3", "--version"][..],
        &["--version", "screen", "服务器", "你好", "60"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .env("PATH", "")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        assert!(output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn quiet_does_not_hide_help_or_errors() {
    let help = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["-q", "--help"])
        .output()
        .unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8(help.stdout).unwrap().contains("Usage:"));
    assert!(help.stderr.is_empty());

    let error = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["--quiet", "screen", "worker"])
        .output()
        .unwrap();
    assert_eq!(error.status.code(), Some(2));
    assert!(error.stdout.is_empty());
    assert!(
        String::from_utf8(error.stderr)
            .unwrap()
            .contains("missing required")
    );
}

#[test]
fn version_does_not_hide_invalid_arguments() {
    for args in [
        &["--parallel", "--version"][..],
        &["--unknown", "--version"][..],
        &["--version", "--unknown"][..],
        &["--version", "--parallel=0"][..],
        &["--version", "--parallel=2", "--parallel=3"][..],
        &["--version", "window", "editor"][..],
        &["--version", "screen", "worker", "status", "later"][..],
        &["--version", "screen", "worker", "!UNKNOWN!", "60"][..],
        &[
            "--version",
            "screen",
            "worker",
            "status",
            "60",
            "0",
            "extra",
        ][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .env("PATH", "")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with("Error: "), "{args:?}: {stderr}");
        assert_eq!(stderr.matches("Usage:").count(), 1, "{args:?}");
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn version_preserves_platform_validation_errors() {
    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["--version", "window", "Editor", "!COMMAND+V!", "60"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("only supported by macOS")
    );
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
    for (args, diagnostic) in [
        (
            &["--parallel=0", "screen", "worker", "hello", "60"][..],
            "--parallel=<count> must be specified at most once with a positive integer",
        ),
        (
            &[
                "--parallel=2",
                "--parallel=3",
                "screen",
                "worker",
                "hello",
                "60",
            ][..],
            "--parallel=<count> must be specified at most once with a positive integer",
        ),
        (
            &["--parallel", "2", "screen", "worker", "hello", "60"][..],
            "unsupported option: --parallel",
        ),
        (
            &["--parallelism=2", "screen", "worker", "hello", "60"][..],
            "unsupported option: --parallelism=2",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .starts_with(&format!("Error: {diagnostic}\n\nUsage:")),
            "{args:?}"
        );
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
        .args(["--parallel=2", "window", "Editor", "hello", "60"])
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
