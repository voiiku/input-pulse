# Input Pulse

Input Pulse is a CLI and Rust library for sending text and key actions to matching windows or GNU Screen sessions at regular intervals.

Window input does not intentionally activate the target window. Applications may ignore synthetic input, so successful dispatch does not guarantee that input is received or processed.

## Platform support

| Target | Windows | macOS | Linux |
| --- | --- | --- | --- |
| `window` | Yes | Yes | X11 only |
| `screen` | No | Yes | Yes |

### Window input

| Platform | Behavior and requirements |
| --- | --- |
| Windows | Sends keyboard and UTF-16 text messages. Background shortcuts may not be recognized. |
| macOS | Sends input to the target process, not to a specific window. If multiple matching windows belong to the same process, input may be sent repeatedly to one window. The application launching Input Pulse needs Accessibility and Automation permissions. Key actions use an ANSI keyboard mapping. |
| Linux | Requires X11. See [X11 and SSH](#x11-and-ssh). |

### GNU Screen

The `screen` target requires GNU Screen and works without a graphical session on macOS and Linux. Input Pulse supports `screen -list` output with or without timestamps; unrecognized output is reported as an error.

Avoid session names ending with a tab followed by a timestamp-like field. `screen -list` output does not distinguish that pattern from a timestamp.

## Installation

Download a binary from [GitHub Releases](https://github.com/voiiku/input-pulse/releases), or install the CLI from [crates.io](https://crates.io/crates/input-pulse):

```sh
cargo install input-pulse --version '=0.2.0-preview.2'
```

Make sure Cargo's binary directory is on your `PATH`. On Linux and macOS, make a downloaded binary executable with `chmod +x` if needed.

## Usage

### CLI usage

```text
input-pulse [options] <target> <target-match> <command> <interval-seconds> [key-delay-seconds]
```

| Argument | Description |
| --- | --- |
| `<target>` | `window` or `screen`. |
| `<target-match>` | Case-sensitive substring of a window title or Screen session name. |
| `<command>` | Text and optional [input actions](#input-actions). |
| `<interval-seconds>` | Whole seconds between completed input cycles. |
| `[key-delay-seconds]` | Delay after each character or key action, in seconds. Defaults to `0.05`. |

Input is sent to **every** matching target. Use a unique match when testing.

Options must appear before `<target>`:

- `-h`, `--help`: Display help.
- `--parallel <count>`: Send input to at most `<count>` targets concurrently. Specify a positive integer no more than once. The default is `1`, which sends input sequentially. On macOS, concurrent input is supported for Screen sessions but not window targets.

The CLI runs in the foreground and prints its process ID when input starts. In concurrent mode, targets start on a best-effort basis, not at exactly the same time. Each target receives input in order; targets over the concurrency limit wait for an available slot. The next cycle starts after all targets in the current cycle finish.

Quote `<target-match>` and `<command>` as required by your shell. Windows CMD uses double quotes. Input Pulse does not append Enter or a newline; include `!ENTER!` when needed.

#### Examples

**Windows CMD** — send text to matching windows every 60 seconds:

```cmd
input-pulse window "Example Editor" "hello" 60
```

**Linux (X11) or macOS** — send text to matching windows every 60 seconds:

```sh
input-pulse window "Example Editor" 'hello' 60
```

**Linux or macOS** — send a command to matching Screen sessions every 60 seconds, with a 0.01-second key delay:

```sh
input-pulse screen "worker_" 'status!ENTER!' 60 0.01
```

**Linux or macOS** — send input to up to three Screen sessions concurrently:

```sh
input-pulse --parallel 3 screen "worker_" 'status!ENTER!' 60 0.01
```

#### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success, including when displaying help. |
| `1` | Runtime error or input-delivery failure. |
| `2` | Invalid arguments or configuration. |
| `3` | Unsupported platform or operation, such as Wayland window input or concurrent window input on macOS. |
| `4` | Required startup component unavailable, such as GNU Screen or the X11 display. |

Errors during input initialization or delivery use code `1`. This includes clipboard errors and target connections lost after the startup check.

### Rust library usage

Add Input Pulse to your `Cargo.toml`:

```toml
[dependencies]
input-pulse = "0.2.0-preview.2"
```

Create and start an instance:

```rust
use input_pulse::{InputPulse, InputPulseConfig, TargetMode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = InputPulseConfig::new(
        TargetMode::Window,
        "Example Editor",
        "hello",
        60,
        0.05,
        1,
    )?;
    let mut pulse = InputPulse::new(config)?;
    pulse.start(|_| {})?;

    // Stop the worker when the host is ready to exit.
    Ok(pulse.stop()?)
}
```

#### Configuration and errors

`InputPulseConfig::new` requires all input settings. Its final argument sets the maximum number of concurrent targets; use `1` for sequential input.

Library operations return `InputPulseError`. Its variants distinguish invalid arguments, unsupported platforms, startup-environment failures, and runtime failures. Each variant contains a specific error enum, so callers can match individual causes, for example:

```rust
InputPulseError::UnsupportedPlatform(
    UnsupportedPlatformError::MacosConcurrentWindows
)
```

#### Worker lifecycle

- `start(on_event)` checks platform support and starts a background worker. The callback must be `Send + 'static`. Use `|_| {}` to ignore events. The library does not write to stdout or stderr.
- `is_running()` reports whether the worker thread is alive, not whether input was delivered successfully.
- `stop()` requests a stop, wakes interval waits, finishes the current target's input, and joins the worker. In parallel mode, already-started targets finish; targets still waiting for a slot are skipped. A target may still start if it races with the stop request.
- `wait()` joins the worker without requesting a stop. Both `stop()` and `wait()` return worker errors or panics. Call one before restarting or dropping the instance.

Dropping the instance requests a stop but does not wait for the worker to finish. System calls and callbacks cannot be interrupted, so stopping may take time. In async applications, run blocking operations on a blocking task.

## Input actions

The `<command>` string can combine plain text with actions enclosed in `!` characters. For example, `!T!hello!ENTER!` presses T, types `hello`, and presses Enter. Use `!!` to send a literal `!`. Unknown or incomplete actions are rejected.

| Syntax | Action |
| --- | --- |
| `!T!`, `!/!`, `!1!` | Press an ASCII key. Letter case refers to the same base key; use `!SHIFT+A!` for Shift+A. |
| `!ENTER!`, `!TAB!`, `!ESC!`, `!BACKSPACE!`, `!DELETE!` | Press a named key. |
| `!UP!`, `!DOWN!`, `!LEFT!`, `!RIGHT!`, `!HOME!`, `!END!`, `!PAGEUP!`, `!PAGEDOWN!` | Press a navigation key. |
| `!CTRL+C!`, `!ALT+ENTER!`, `!COMMAND+V!` | Press a key combination. `COMMAND` / `CMD` is supported only for macOS window targets. |
| `!PASTE!` | Send clipboard text literally, without interpreting it as input actions. |
| `!PASTE_ONCE!` | Send a clipboard snapshot captured at startup. |

`!PASTE!` reads the clipboard once per input cycle when targets match. `!PASTE_ONCE!` reads it once at startup and reuses the text for later cycles.

Clipboard text may contain secrets, newlines, or control characters that submit or run commands. NUL characters are rejected. On Linux, clipboard access requires a graphical session and either `xclip` on X11 or `wl-paste` on Wayland.

### Input actions with GNU Screen

For the `screen` target, key actions are sent as terminal bytes, not GUI key events. `!ENTER!` sends a carriage return (`0x0d`); `!CTRL+A!` sends `0x01`. Their effects depend on the program running in the session.

Only supported ASCII `CTRL` combinations are accepted. `SHIFT`, `ALT`, `COMMAND`, and NUL are rejected. Set `key-delay-seconds` to `0` to send input in chunks without splitting UTF-8 characters.

An error may occur after some input has already been sent.

## X11 and SSH

On Linux, window mode connects to the X11 display specified by `DISPLAY`. Wayland window input is not supported. Text and key actions are sent as synthetic key events; characters must be available in the active keyboard mapping. Events are sent to the client that created the matched window. Some applications, including editors and terminals, may ignore them.

When connecting over SSH, `ssh -X` and `ssh -Y` usually select a forwarded display, not the remote machine's existing desktop. To target that desktop, check `DISPLAY` in a terminal running in the desktop session:

```sh
printf 'DISPLAY=%s\n' "$DISPLAY"
```

Then use that display from an authorized account in the SSH session. For example, if the desktop uses `:0` and the account has access:

```sh
DISPLAY=:0 xdpyinfo >/dev/null && echo "X11 connected"
DISPLAY=:0 input-pulse window "Firefox" '123' 3
```

`xdpyinfo` is optional. Each `DISPLAY` assignment applies only to the command on the same line.

## License

This project is licensed under the [MIT License](LICENSE).

Third-party licenses are listed in [THIRD-PARTY-NOTICES.html](https://github.com/voiiku/input-pulse/blob/main/THIRD-PARTY-NOTICES.html).
