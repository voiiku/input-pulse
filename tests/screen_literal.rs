#![cfg(target_os = "linux")]

use input_pulse::{InputPulse, InputPulseConfig, RunEvent, TargetMode};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = Command::new("screen")
            .env("SCREENDIR", self.0.join("s"))
            .args(["-S", "input-pulse-literal", "-X", "quit"])
            .output();
        for name in ["xclip", "clipboard", "received"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(self.0.join("s"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
#[ignore = "requires GNU Screen and creates an isolated session"]
fn screen_delivers_literal_text_and_clipboard() {
    if std::env::var_os("INPUT_PULSE_LITERAL_PROBE").is_some() {
        let directory = PathBuf::from(std::env::var_os("INPUT_PULSE_LITERAL_DIR").unwrap());
        let mut expected = Vec::new();
        let ascii: String = (1..=127).map(char::from).collect();
        for (delay, prefix, clipboard) in [
            (
                0.0,
                "^".repeat(255),
                format!("{}你好^{ascii}", "\\".repeat(300)),
            ),
            (
                0.001,
                "first line\nliteral \\n and ^C".to_owned(),
                "\\^你好".to_owned(),
            ),
        ] {
            fs::write(directory.join("clipboard"), &clipboard).unwrap();
            let command = format!(
                "{}!DELETE!A\\n^C!CTRL+C!!ENTER!!PASTE!",
                prefix.replace('!', "!!")
            );
            let mut pulse = InputPulse::new(
                InputPulseConfig::new(
                    TargetMode::ScreenSession,
                    "input-pulse-literal",
                    command,
                    60,
                    delay,
                    1,
                )
                .unwrap(),
            )
            .unwrap();
            let (sender, receiver) = mpsc::channel();
            pulse
                .start(move |event| sender.send(event).unwrap())
                .unwrap();
            loop {
                match receiver.recv_timeout(Duration::from_secs(10)) {
                    Ok(RunEvent::CommandComplete) => break,
                    Ok(_) => {}
                    Err(error) => {
                        panic!("worker ended before delivery: {error}; {:?}", pulse.stop())
                    }
                }
            }
            pulse.stop().unwrap();

            expected.extend_from_slice(prefix.as_bytes());
            expected.extend_from_slice(b"\x1b[3~A\\n^C\x03\r");
            expected.extend_from_slice(clipboard.as_bytes());
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let received = fs::read(directory.join("received")).unwrap();
                if received.len() >= expected.len() {
                    assert_eq!(received, expected);
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "Screen did not deliver all input"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        return;
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture = Fixture(PathBuf::from(format!(
        "/tmp/input-pulse-screen-{}-{nonce}",
        std::process::id()
    )));
    fs::create_dir(&fixture.0).unwrap();
    fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(fixture.0.join("s")).unwrap();
    fs::set_permissions(fixture.0.join("s"), fs::Permissions::from_mode(0o700)).unwrap();
    let xclip = fixture.0.join("xclip");
    fs::write(
        &xclip,
        "#!/bin/sh\ncat \"$INPUT_PULSE_LITERAL_DIR/clipboard\"\n",
    )
    .unwrap();
    fs::set_permissions(xclip, fs::Permissions::from_mode(0o700)).unwrap();
    let output = Command::new("screen")
        .env("SCREENDIR", fixture.0.join("s"))
        .args([
            "-c",
            "/dev/null",
            "-dmS",
            "input-pulse-literal",
            "/bin/sh",
            "-c",
            "stty raw -echo; cat > \"$1\"",
            "input-pulse",
        ])
        .arg(fixture.0.join("received"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !fixture.0.join("received").exists() {
        assert!(Instant::now() < deadline, "Screen session did not start");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut paths = vec![fixture.0.clone()];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "screen_delivers_literal_text_and_clipboard",
            "--ignored",
            "--nocapture",
        ])
        .env("INPUT_PULSE_LITERAL_PROBE", "1")
        .env("INPUT_PULSE_LITERAL_DIR", &fixture.0)
        .env("SCREENDIR", fixture.0.join("s"))
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("DISPLAY", ":input-pulse-test")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "probe failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
