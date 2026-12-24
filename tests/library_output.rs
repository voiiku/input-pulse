#![cfg(any(target_os = "linux", target_os = "macos"))]

use input_pulse::{
    EnvironmentError, InputPulse, InputPulseConfig, InputPulseError, RunEvent, RuntimeError,
    TargetMode,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const MODE: &str = "INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE";
const VERSION_STDOUT: &str = "input-pulse-test-version-stdout";
const VERSION_STDERR: &str = "input-pulse-test-version-stderr";
const LIST_ERROR: &str = "input-pulse-test-list-error";
const DELIVERY_STDOUT: &str = "input-pulse-test-delivery-stdout";
const DELIVERY_STDERR: &str = "input-pulse-test-delivery-stderr";

struct FakeScreen(PathBuf);

impl Drop for FakeScreen {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("screen"));
        let _ = fs::remove_file(self.0.join("version-count"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn library_does_not_inherit_screen_output() {
    if let Some(mode) = std::env::var_os(MODE) {
        run_probe(mode.to_str().expect("probe mode is valid UTF-8"));
        return;
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture = FakeScreen(
        std::env::temp_dir().join(format!("input-pulse-output-{}-{nonce}", std::process::id())),
    );
    fs::create_dir(&fixture.0).unwrap();
    let executable = fixture.0.join("screen");
    fs::write(
        &executable,
        format!(
            r#"#!/bin/sh
case "$1" in
    -version)
        if [ -n "$INPUT_PULSE_VERSION_LOG" ]; then printf 'check\n' >> "$INPUT_PULSE_VERSION_LOG"; fi
        printf '%s\n' '{VERSION_STDOUT}'
        printf '%s\n' '{VERSION_STDERR}' >&2
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "version_failure" ] || [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "environment_only_failure" ]; then exit 7; fi
        ;;
    -list)
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "list_failure" ]; then
            printf '%s\n' '{LIST_ERROR}'
            exit 1
        fi
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "unrecognized_list" ]; then
            printf 'unrecognized screen output\n'
            exit 0
        fi
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "partially_unrecognized_list" ]; then
            printf 'There are screens on:\n\t123.input-pulse-output-test\t(Detached)\n\t456.input-pulse-output-test\nextra\t(Detached)\n2 Sockets in /tmp/screen.\n'
            exit 0
        fi
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "invalid_utf8_list" ]; then
            printf '\377\n'
            exit 0
        fi
        printf 'There are screens on:\n\t123.input-pulse-output-test\t(10/29/2026 09:11:12 PM)\t(Detached)\n'
        ;;
    -S)
        if [ "$2" != "123.input-pulse-output-test" ]; then
            printf 'unexpected session ID: %s\n' "$2" >&2
            exit 13
        fi
        printf '%s\n' '{DELIVERY_STDOUT}'
        printf '%s\n' '{DELIVERY_STDERR}' >&2
        if [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "delivery_success" ] || [ "$INPUT_PULSE_LIBRARY_OUTPUT_TEST_MODE" = "waiting_stop" ]; then exit 0; fi
        exit 8
        ;;
    *) exit 9 ;;
esac
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let mut paths = vec![fixture.0.clone()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").expect("PATH is available"),
    ));
    let path = std::env::join_paths(paths).unwrap();

    for mode in [
        "environment_only_success",
        "environment_only_failure",
        "version_failure",
        "delivery_failure",
        "delivery_success",
        "waiting_stop",
        "list_failure",
        "unrecognized_list",
        "partially_unrecognized_list",
        "invalid_utf8_list",
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "library_does_not_inherit_screen_output",
                "--nocapture",
            ])
            .env(MODE, mode)
            .env("PATH", &path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "probe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for marker in [
            VERSION_STDOUT,
            VERSION_STDERR,
            DELIVERY_STDOUT,
            DELIVERY_STDERR,
        ] {
            assert!(!String::from_utf8_lossy(&output.stdout).contains(marker));
            assert!(!String::from_utf8_lossy(&output.stderr).contains(marker));
        }
    }

    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["screen", "input-pulse-output-test", "status!ENTER!", "60"])
        .env(MODE, "version_failure")
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(VERSION_STDOUT));
    assert!(stderr.contains(VERSION_STDERR));
    assert_eq!(stderr.matches("Error: ").count(), 1, "{stderr}");
    assert!(!stderr.contains("Usage:"));
    assert!(output.stdout.is_empty());

    let child = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["screen", "input-pulse-output-test", "status!ENTER!", "60"])
        .env(MODE, "delivery_failure")
        .env("PATH", &path)
        .env("INPUT_PULSE_VERSION_LOG", fixture.0.join("version-count"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout
            .lines()
            .any(|line| line == format!("Process ID: {pid}"))
    );
    assert!(stdout.contains("Sending input"));
    assert!(!stdout.contains(VERSION_STDOUT));
    assert!(!stderr.contains(VERSION_STDERR));
    assert!(stderr.contains(DELIVERY_STDOUT));
    assert!(stderr.contains(DELIVERY_STDERR));
    assert_eq!(stderr.matches("Error: ").count(), 1, "{stderr}");
    assert!(!stderr.contains("Usage:"), "{stderr}");
    assert_eq!(
        fs::read_to_string(fixture.0.join("version-count")).unwrap(),
        "check\n"
    );

    let output = Command::new(env!("CARGO_BIN_EXE_input-pulse"))
        .args(["screen", "input-pulse-output-test", "status!ENTER!", "60"])
        .env(MODE, "list_failure")
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains(LIST_ERROR));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("No matching target found"));
}

fn run_probe(mode: &str) {
    if mode.starts_with("environment_only_") {
        let result = input_pulse::check_platform_support(TargetMode::ScreenSession);
        match mode {
            "environment_only_success" => assert!(result.is_ok()),
            "environment_only_failure" => {
                let error = result.unwrap_err();
                assert!(matches!(
                    error,
                    InputPulseError::Environment(EnvironmentError::ScreenUnavailable(_))
                ));
                let error = error.to_string();
                assert!(error.contains(VERSION_STDOUT));
                assert!(error.contains(VERSION_STDERR));
            }
            _ => panic!("unknown probe mode: {mode}"),
        }
        return;
    }

    let config = InputPulseConfig::new(
        TargetMode::ScreenSession,
        "input-pulse-output-test",
        "status!ENTER!",
        60,
        0.05,
        1,
    )
    .unwrap();
    let mut pulse = InputPulse::new(config).unwrap();
    assert!(!pulse.is_running());
    pulse.stop().unwrap();
    if matches!(mode, "delivery_success" | "waiting_stop") {
        for _ in 0..2 {
            let (send, receive) = std::sync::mpsc::channel();
            pulse.start(move |event| send.send(event).unwrap()).unwrap();
            assert!(pulse.is_running());
            assert!(pulse.start(|_| {}).is_err());
            let mut events = Vec::new();
            loop {
                let event = receive
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                let should_stop = matches!(
                    (mode, &event),
                    ("delivery_success", RunEvent::CommandComplete)
                        | ("waiting_stop", RunEvent::Waiting { .. })
                );
                events.push(event);
                if should_stop {
                    break;
                }
            }
            let stopping = std::time::Instant::now();
            pulse.stop().unwrap();
            assert!(stopping.elapsed() < std::time::Duration::from_secs(2));
            assert!(!pulse.is_running());
            pulse.stop().unwrap();
            pulse.wait().unwrap();
            events.extend(receive.try_iter());
            assert!(events.contains(&RunEvent::Started));
            assert_eq!(
                events
                    .iter()
                    .filter(|event| matches!(event, RunEvent::CommandComplete))
                    .count(),
                1
            );
            if mode == "waiting_stop" {
                assert!(
                    events
                        .iter()
                        .any(|event| matches!(event, RunEvent::Waiting { .. }))
                );
            }
        }
        return;
    }

    let (send, receive) = std::sync::mpsc::channel();
    let start = pulse.start(move |event| send.send(event).unwrap());
    let error = if mode == "version_failure" {
        start.unwrap_err()
    } else {
        start.unwrap();
        pulse.wait().unwrap_err()
    };
    if mode == "delivery_failure" {
        assert!(matches!(
            &error,
            InputPulseError::Runtime(RuntimeError::TargetFailures(failures))
                if matches!(
                    failures.as_slice(),
                    [(name, RuntimeError::ScreenSendFailed(1, session, _))]
                        if name == "input-pulse-output-test" && session == "123.input-pulse-output-test"
                )
        ));
    }
    let error = error.to_string();
    assert!(!pulse.is_running());
    let events: Vec<_> = receive.try_iter().collect();
    match mode {
        "version_failure" => {
            assert!(error.contains(VERSION_STDOUT));
            assert!(error.contains(VERSION_STDERR));
            assert!(events.is_empty());
        }
        "delivery_failure" => {
            assert!(error.contains(DELIVERY_STDOUT));
            assert!(error.contains(DELIVERY_STDERR));
            assert!(events.contains(&RunEvent::Started));
            assert!(events.contains(&RunEvent::CommandStarted));
            assert!(!events.contains(&RunEvent::CommandComplete));
        }
        "list_failure" => {
            assert!(error.contains(LIST_ERROR));
            assert!(events.contains(&RunEvent::Started));
            assert!(!events.contains(&RunEvent::NoTargetFound));
        }
        "unrecognized_list" => {
            assert!(error.contains("unrecognized GNU screen session list"));
            assert!(error.contains("unrecognized screen output"));
            assert!(events.contains(&RunEvent::Started));
            assert!(!events.contains(&RunEvent::NoTargetFound));
        }
        "partially_unrecognized_list" => {
            assert!(error.contains("unrecognized GNU screen session list"));
            assert!(events.contains(&RunEvent::Started));
            assert!(!events.contains(&RunEvent::NoTargetFound));
            assert!(!events.contains(&RunEvent::CommandStarted));
        }
        "invalid_utf8_list" => {
            assert!(error.contains("GNU screen session list was not valid UTF-8"));
            assert!(events.contains(&RunEvent::Started));
            assert!(!events.contains(&RunEvent::NoTargetFound));
        }
        _ => panic!("unknown probe mode: {mode}"),
    }
}
