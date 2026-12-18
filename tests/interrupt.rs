#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy)]
enum TestStreams {
    Files,
    ClosedStderr,
    PipedStdoutBlockedStderr,
}

struct TestProcess {
    dir: PathBuf,
    child: Child,
    _stderr_reader: Option<UnixStream>,
}

impl TestProcess {
    fn start(mode: &str, parallel: bool) -> Self {
        Self::start_with_streams(mode, parallel, TestStreams::Files)
    }

    fn start_with_streams(mode: &str, parallel: bool, streams: TestStreams) -> Self {
        Self::start_with_options(mode, parallel, streams, false)
    }

    fn start_with_options(mode: &str, parallel: bool, streams: TestStreams, quiet: bool) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "input-pulse-interrupt-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let screen = dir.join("screen");
        fs::write(
            &screen,
            r#"#!/bin/sh
case "$1" in
    -version)
        if [ "$TEST_MODE" = startup ]; then
            printf 'started\n' > "$TEST_DIR/startup"
            while [ ! -f "$TEST_DIR/release" ]; do sleep 0.02; done
        fi
        exit 0
        ;;
    -list)
        if [ "$TEST_MODE" = empty ] || [ "$TEST_MODE" = startup ]; then
            printf 'No Sockets found in test directory.\n'
            exit 1
        fi
        printf 'There are screens on:\n\t101.test-one\t(Detached)\n\t102.test-two\t(Detached)\n\t103.test-three\t(Detached)\n'
        ;;
    -S)
        printf '%s\n' "$2" >> "$TEST_DIR/sent"
        while [ ! -f "$TEST_DIR/release" ] && [ ! -f "$TEST_DIR/release-$2" ]; do sleep 0.02; done
        printf '%s\n' "$2" >> "$TEST_DIR/completed"
        if [ "$TEST_MODE" = failure ]; then
            printf 'simulated delivery failure\n' >&2
            exit 1
        fi
        ;;
    *) exit 9 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&screen, fs::Permissions::from_mode(0o700)).unwrap();
        let mut paths = vec![dir.clone()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut command = Command::new(env!("CARGO_BIN_EXE_input-pulse"));
        if parallel {
            command.args(["--parallel", "2"]);
        }
        if quiet {
            command.arg("--quiet");
        }
        let stdout = match streams {
            TestStreams::PipedStdoutBlockedStderr => Stdio::piped(),
            _ => Stdio::from(File::create(dir.join("stdout")).unwrap()),
        };
        let (stderr, stderr_reader) = match streams {
            TestStreams::Files => (Stdio::from(File::create(dir.join("stderr")).unwrap()), None),
            TestStreams::ClosedStderr => (Stdio::piped(), None),
            TestStreams::PipedStdoutBlockedStderr => {
                let (reader, mut writer) = UnixStream::pair().unwrap();
                writer.set_nonblocking(true).unwrap();
                loop {
                    match writer.write(&[0; 4096]) {
                        Ok(0) => panic!("failed to fill stderr"),
                        Ok(_) => {}
                        Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                        Err(error) => panic!("failed to fill stderr: {error}"),
                    }
                }
                writer.set_nonblocking(false).unwrap();
                (Stdio::from(OwnedFd::from(writer)), Some(reader))
            }
        };
        let mut child = command
            .args(["screen", "test-", "x", "60", "0"])
            .env("TEST_DIR", &dir)
            .env("TEST_MODE", mode)
            .env("PATH", std::env::join_paths(paths).unwrap())
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .unwrap();
        if matches!(streams, TestStreams::ClosedStderr) {
            drop(child.stderr.take());
        }
        Self {
            dir,
            child,
            _stderr_reader: stderr_reader,
        }
    }

    fn wait_for(&mut self, file: &str, predicate: impl Fn(&str) -> bool) {
        let start = Instant::now();
        loop {
            let content = fs::read_to_string(self.dir.join(file)).unwrap_or_default();
            if predicate(&content) {
                return;
            }
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "process exited before {file}: {}",
                self.stderr()
            );
            assert!(start.elapsed() < TIMEOUT, "timed out waiting for {file}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn interrupt(&self) {
        assert!(
            Command::new("kill")
                .args(["-s", "INT", &self.child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
    }

    fn release(&self) {
        fs::write(self.dir.join("release"), "").unwrap();
    }

    fn stderr(&self) -> String {
        fs::read_to_string(self.dir.join("stderr")).unwrap_or_default()
    }

    fn wait(&mut self) -> ExitStatus {
        self.wait_with_timeout(TIMEOUT)
    }

    fn wait_with_timeout(&mut self, timeout: Duration) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(start.elapsed() < timeout, "process did not exit");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for TestProcess {
    fn drop(&mut self) {
        let _ = fs::write(self.dir.join("release"), "");
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let start = Instant::now();
        loop {
            let sent = fs::read_to_string(self.dir.join("sent")).unwrap_or_default();
            let completed = fs::read_to_string(self.dir.join("completed")).unwrap_or_default();
            if completed.lines().count() >= sent.lines().count() {
                let _ = fs::remove_dir_all(&self.dir);
                break;
            }
            if start.elapsed() >= TIMEOUT {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn interrupt_wakes_cycle_wait() {
    let mut process = TestProcess::start("empty", false);
    process.wait_for("stdout", |text| text.contains("Waiting..."));
    process.interrupt();
    assert_eq!(process.wait().code(), Some(0));
}

#[test]
fn interrupt_during_startup_is_not_lost() {
    let mut process = TestProcess::start("startup", false);
    process.wait_for("startup", |text| text.contains("started"));
    process.interrupt();
    process.wait_for("stderr", |text| text.contains("Stopping after"));
    process.release();
    assert_eq!(process.wait().code(), Some(0));
}

#[test]
fn interrupt_finishes_started_targets_and_preserves_delivery_failures() {
    for (mode, expected) in [("blocked", 0), ("failure", 1)] {
        let mut process = TestProcess::start(mode, true);
        process.wait_for("sent", |text| text.lines().count() == 2);
        process.interrupt();
        process.wait_for("stderr", |text| text.contains("Stopping after"));
        thread::sleep(Duration::from_millis(250));
        process.release();
        assert_eq!(process.wait().code(), Some(expected));
        if mode == "failure" {
            assert!(process.stderr().contains("simulated delivery failure"));
        }
        assert_eq!(
            fs::read_to_string(process.dir.join("sent"))
                .unwrap()
                .lines()
                .count(),
            2
        );
    }
}

#[test]
fn second_interrupt_forces_exit_without_waiting_for_delivery() {
    let mut process = TestProcess::start("blocked", false);
    process.wait_for("sent", |text| !text.is_empty());
    process.interrupt();
    process.wait_for("stderr", |text| text.contains("Stopping after"));
    process.interrupt();
    assert_eq!(process.wait().code(), Some(130));
    assert!(process.stderr().contains("input may be incomplete"));
}

#[test]
fn worker_failure_is_reported_without_interrupt() {
    let mut process = TestProcess::start("failure", false);
    process.release();
    assert_eq!(process.wait().code(), Some(1));
    assert!(process.stderr().contains("simulated delivery failure"));
}

#[test]
fn interrupt_with_closed_stderr_still_stops_gracefully() {
    let mut process = TestProcess::start_with_streams("blocked", false, TestStreams::ClosedStderr);
    process.wait_for("sent", |text| !text.is_empty());
    process.interrupt();
    thread::sleep(Duration::from_millis(250));
    process.release();
    assert_eq!(process.wait().code(), Some(0));
}

#[test]
fn second_interrupt_forces_exit_when_stderr_is_blocked() {
    let mut process =
        TestProcess::start_with_streams("blocked", false, TestStreams::PipedStdoutBlockedStderr);
    process.wait_for("sent", |text| !text.is_empty());
    process.interrupt();
    thread::sleep(Duration::from_millis(250));
    process.interrupt();
    assert_eq!(
        process.wait_with_timeout(Duration::from_secs(2)).code(),
        Some(130)
    );
    assert!(!process.dir.join("completed").exists());
}

#[test]
fn interrupt_with_blocked_stderr_still_stops_gracefully() {
    let mut process =
        TestProcess::start_with_streams("blocked", false, TestStreams::PipedStdoutBlockedStderr);
    process.wait_for("sent", |text| !text.is_empty());
    process.interrupt();
    thread::sleep(Duration::from_millis(250));
    process.release();
    assert_eq!(
        process.wait_with_timeout(Duration::from_secs(2)).code(),
        Some(0)
    );
}

#[test]
fn quiet_interrupt_preserves_delivery_failures_and_safety_notice() {
    for (mode, parallel, expected) in [("blocked", false, 0), ("failure", true, 1)] {
        let mut process = TestProcess::start_with_options(mode, parallel, TestStreams::Files, true);
        process.wait_for("sent", |text| {
            text.lines().count() == if parallel { 2 } else { 1 }
        });
        process.interrupt();
        process.wait_for("stderr", |text| text.contains("Press Ctrl+C again"));
        process.release();
        assert_eq!(process.wait().code(), Some(expected));
        assert_eq!(fs::read_to_string(process.dir.join("stdout")).unwrap(), "");
        assert_eq!(
            fs::read_to_string(process.dir.join("sent"))
                .unwrap()
                .lines()
                .count(),
            if parallel { 2 } else { 1 }
        );
        let stderr = process.stderr();
        assert!(stderr.contains("input may be incomplete"));
        assert!(!stderr.contains("Stopping after"));
        if parallel {
            assert!(stderr.contains("input failed:"));
            assert!(stderr.contains("simulated delivery failure"));
        }
    }
}

#[test]
fn quiet_second_interrupt_exits_when_stderr_is_blocked() {
    let mut process = TestProcess::start_with_options(
        "blocked",
        false,
        TestStreams::PipedStdoutBlockedStderr,
        true,
    );
    process.wait_for("sent", |text| !text.is_empty());
    process.interrupt();
    thread::sleep(Duration::from_millis(250));
    process.interrupt();
    assert_eq!(
        process.wait_with_timeout(Duration::from_secs(2)).code(),
        Some(130)
    );
}

#[test]
fn worker_panic_exits_with_another_target_and_stderr_blocked() {
    let mut process =
        TestProcess::start_with_streams("blocked", true, TestStreams::PipedStdoutBlockedStderr);
    process.wait_for("sent", |text| text.lines().count() == 2);
    drop(process.child.stdout.take());
    fs::write(process.dir.join("release-101.test-one"), "").unwrap();
    assert_eq!(process.wait().code(), Some(1));
    let completed = fs::read_to_string(process.dir.join("completed")).unwrap_or_default();
    assert!(!completed.lines().any(|target| target == "102.test-two"));
}
