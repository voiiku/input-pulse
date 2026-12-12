# Input Pulse

Input Pulse is a CLI and library that sends input to targets at regular intervals.

Window input does not intentionally activate the target.
Applications may ignore synthetic input, so successful dispatch does not guarantee receipt.

| Target   | Windows | macOS |    Linux |
| -------- | ------: | ----: | -------: |
| `window` |     Yes |   Yes | X11 only |
| `screen` |      No |   Yes |      Yes |

Other operating systems are rejected.
Window input varies by platform:

- **Windows:** Sends keyboard and UTF-16 text messages; background shortcuts may not be recognized.
- **macOS:** Sends input to the target process, not a specific window, and some applications ignore background input.
  Multiple matching windows in the same process may cause repeated input to one window.
  Grant Accessibility and Automation permissions to the launching application; key actions use an ANSI keyboard mapping.
- **Linux:** Window mode requires X11; see [X11 and SSH](#x11-and-ssh).

The `screen` target requires GNU screen and works without a graphical session on macOS and Linux.
Session discovery supports `screen -list` output with or without timestamps; unrecognized output is reported as an error.
Avoid session names ending in a tab followed by a timestamp-like field, which `screen -list` cannot distinguish from a timestamp.

## Installation

Download a binary from [GitHub Releases](https://github.com/voiiku/input-pulse/releases), or install the CLI from [crates.io](https://crates.io/crates/input-pulse):

```sh
cargo install input-pulse --version '=0.2.0-preview.1'
```

Ensure Cargo's binary directory is on `PATH`.
On Linux and macOS, use `chmod +x` on the downloaded binary if needed.

### Building Windows binaries

From the repository root, `cargo build-windows` builds the MSVC release target
and requires the Visual C++ build tools and Windows SDK.

To cross-compile the MSVC target from Linux, install LLVM tools (`clang-cl`,
`lld-link`, and `llvm-lib`) and `cargo-xwin`, then run:

```sh
rustup target add x86_64-pc-windows-msvc
cargo xwin build --xwin-arch x86_64 --locked --release --target x86_64-pc-windows-msvc
```

On first use, `cargo-xwin` downloads the Microsoft CRT and Windows SDK.
The executable is written to
`target/x86_64-pc-windows-msvc/release/input-pulse.exe`. Running it requires
the Microsoft Visual C++ Redistributable on the target Windows system.

## Usage

### CLI usage

```text
input-pulse [options] <target> <target-match> <command> <interval-seconds> [key-delay-seconds]
```

| Argument              | Description                                                        |
| --------------------- | ------------------------------------------------------------------ |
| `<target>`            | `window` or `screen`.                                              |
| `<target-match>`      | Case-sensitive substring of a window title or screen session name. |
| `<command>`           | Text and optional [special input actions](#special-input-actions). |
| `<interval-seconds>`  | Whole seconds between completed cycles.                            |
| `[key-delay-seconds]` | Seconds after each character or key action; default `0.05`.        |

Input is sent to **all** matches, so use a unique target when testing.
Options must come before the target:

- `-h` / `--help`: display help.
- `--parallel <count>`: send to at most this many targets concurrently; specify it at most once, with a positive integer. The default is `1`, which sends sequentially. On macOS, window mode only supports `1`; screen mode supports concurrent delivery.

The CLI runs in the foreground and prints its process ID when input starts.
Help options before the target take precedence over other arguments and exit without
validating them. A `--help` appearing as the command is sent as input instead.

Concurrent targets start on a best-effort basis, not at exactly the same instant.
Each target receives its input in order, and any remaining targets wait for a slot.
The next interval starts after all targets in the current cycle finish.

Quote `<target-match>` and `<command>` as required by your shell; Windows CMD uses double quotes.
No Enter or newline is added automatically; include `!ENTER!` when needed.

#### Exit codes

| Code | Meaning |
| ---- | ------- |
| `0`  | Success, including help. |
| `1`  | Runtime or input delivery failure. |
| `2`  | Invalid arguments or configuration. |
| `3`  | Unsupported platform or platform-specific operation, such as Wayland window input or macOS concurrent window input. |
| `4`  | A startup prerequisite is unavailable, such as GNU screen or the X11 display. |

Failures during input initialization or delivery, including clipboard errors and
target connections lost after the startup check, use code `1`.

### Library usage

Add the library:

```toml
[dependencies]
input-pulse = "0.2.0-preview.1"
```

```rust
use input_pulse::{InputPulse, InputPulseConfig, TargetMode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = InputPulseConfig::new(
        TargetMode::Window, "Example Editor", "hello", 60, 0.05, 1,
    )?;
    let mut pulse = InputPulse::new(config)?;
    pulse.start(|_| {})?;

    // When the host wants to stop:
    Ok(pulse.stop()?)
}
```

`InputPulseConfig::new` requires all input settings.
Its last argument is the maximum number of concurrent targets; `1` selects sequential input.
Library operations return `InputPulseError`, whose variants distinguish invalid arguments,
unsupported platforms, startup environment failures, and runtime failures. Each variant contains
a corresponding error enum, so callers can match specific causes such as
`InputPulseError::UnsupportedPlatform(UnsupportedPlatformError::MacosConcurrentWindows)`.
Use `input_pulse::error_message(&error)` or `error.to_string()` to get its text; both also work
with the individual error enums.
This replaces the previous string payloads in `InputPulseError` variants.
`start(on_event)` checks platform support before launching a background worker; callbacks must be `Send + 'static`.
Use `|_| {}` to ignore events. The library does not write to stdout or stderr.
`is_running()` reports thread liveness, not successful input delivery.

`stop()` wakes interval waits, finishes the current target's input, and joins the worker.
In parallel mode, it finishes all started targets and skips targets still waiting for a slot.
A target racing with a stop request may still start.
`wait()` joins without requesting a stop, for foreground use.
Both return worker errors or panics; call either before restarting or dropping the object.
Dropping only requests a stop without waiting. System calls and callbacks cannot be
interrupted, so stopping may take time; use a blocking task in async hosts.
Parallel dispatch reports target starts, completions, and failures with zero-based,
per-cycle indexes in `RunEvent`; callbacks remain serialized on the runner thread.
Errors are aggregated after all scheduled targets finish, and input sent before an
error cannot be undone. If a target worker cannot be started, no further targets are
started in that cycle, but already-started workers finish.

See the runnable [window](examples/window.rs) and [screen](examples/screen.rs) examples.

### Special input actions

Commands can mix plain text with actions written between `!` characters.
For example, `!T!hello!ENTER!` presses T, types `hello`, and presses Enter.
Use `!!` for a literal `!`; unknown or incomplete actions are rejected.

| Syntax                                                                             | Action                                                                                |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `!T!`, `!/!`, `!1!`                                                                | Press an ASCII key. Letter case names the same base key; use `!SHIFT+A!` for Shift+A. |
| `!ENTER!`, `!TAB!`, `!ESC!`, `!BACKSPACE!`, `!DELETE!`                             | Press a named key.                                                                    |
| `!UP!`, `!DOWN!`, `!LEFT!`, `!RIGHT!`, `!HOME!`, `!END!`, `!PAGEUP!`, `!PAGEDOWN!` | Press a navigation key.                                                               |
| `!CTRL+C!`, `!ALT+ENTER!`, `!COMMAND+V!`                                           | Press a key chord. `COMMAND` / `CMD` is macOS-only for window targets.                |
| `!PASTE!`                                                                          | Send clipboard text literally, without interpreting it as actions.                    |
| `!PASTE_ONCE!`                                                                     | Send a clipboard snapshot taken at startup.                                           |

`!PASTE!` reads the clipboard once per cycle when targets match; `!PASTE_ONCE!` reads it once at startup and reuses the same text.

Clipboard text may contain secrets, newlines or control characters that submit or run commands; NUL characters are rejected.
On Linux, clipboard access requires a graphical session and either `xclip` on X11 or `wl-paste` on Wayland.

For `screen`, key actions become terminal bytes rather than GUI key events.
`!ENTER!` sends a carriage return (`0x0d`), and `!CTRL+A!` sends `0x01`; their effects depend on the program in the session.
Only supported ASCII `CTRL` chords are accepted; `SHIFT`, `ALT`, `COMMAND` and NUL are rejected.
For faster delivery, set `key-delay-seconds` to `0` to send input in chunks without splitting UTF-8 characters.
An error may occur after some input has already been sent.

### Samples

```cmd
REM Windows CMD: start a new CMD with cmd /V:OFF if delayed expansion is enabled.
REM Send text to matching windows every 60 seconds.
input-pulse window "Example Editor" "hello" 60
```

```sh
# Linux X11 or macOS, POSIX shell: send text to matching windows every 60 seconds.
input-pulse window "Example Editor" 'hello' 60

# Linux or macOS, POSIX shell: send a screen command with a 0.01-second input delay.
input-pulse screen "worker_" 'status!ENTER!' 60 0.01

# Send to up to three screen sessions concurrently.
input-pulse --parallel 3 screen "worker_" 'status!ENTER!' 60 0.01

```

## X11 and SSH

Linux window mode connects to the X11 display set by `DISPLAY`; explicit Wayland sessions are rejected.
Text and key actions are sent as synthetic key events, so characters must be available in the current keyboard mapping.
Events are sent to the client that created the matched window.
Some applications, including editors and terminals, may ignore these events.

When connecting over SSH, `ssh -X` and `ssh -Y` usually select a forwarded display, not the remote machine's existing desktop.
To target that desktop, check its display in a desktop terminal:

```sh
printf 'DISPLAY=%s\n' "$DISPLAY"
```

Then use that display from an authorized account in the SSH session.
For example, if the desktop uses `:0` and the account has access:

```sh
DISPLAY=:0 xdpyinfo >/dev/null && echo "X11 connected"
DISPLAY=:0 input-pulse window "Firefox" '123' 3
```

`xdpyinfo` is optional, and each `DISPLAY` assignment applies only to its own command.

## License

This project is licensed under the [MIT License](LICENSE).

Third-party licenses are listed in [THIRD-PARTY-NOTICES.html](https://github.com/voiiku/input-pulse/blob/main/THIRD-PARTY-NOTICES.html).
