# Input Pulse

Input Pulse is a CLI and Rust library that periodically sends text and key actions to matching windows or GNU Screen sessions.

## Platform support

| Target | Windows | macOS | Linux |
| --- | --- | --- | --- |
| `window` | Yes | Yes | X11 only |
| `screen` | No | Yes | Yes |

### Window input

Window input does not intentionally activate the target window. Applications may ignore synthetic input, so successful dispatch does not guarantee that the input is received or processed.

- **Windows:** Sends keyboard and UTF-16 text messages. Some background shortcuts may not be recognized.
- **macOS:** Sends input to the target process rather than to a specific window. If multiple matching windows belong to the same process, input may be sent repeatedly to one window. The application launching Input Pulse must have Accessibility and Automation permissions. Key actions use an ANSI keyboard mapping.
- **Linux:** Requires X11. See [X11 and SSH](#x11-and-ssh).

### GNU Screen

The `screen` target requires GNU Screen. If `screen -list` contains an unrecognized line, session discovery fails.

Use session names without newlines. Avoid names ending with a tab followed by a timestamp-like value: GNU Screen's list format cannot reliably distinguish such names from timestamps, and not all ambiguous names can be detected.

## Installation

Download a prebuilt binary from [GitHub Releases](https://github.com/voiiku/input-pulse/releases), or install the CLI with Cargo:

```sh
cargo install input-pulse
```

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
| `[key-delay-seconds]` | Delay between characters or key actions, in seconds. Defaults to `0.05`. |

Input is sent to **all matching targets**. Arguments must be valid Unicode, and options must precede `<target>`.

Available options:

- `-h`, `--help`: Display help.
- `-V`, `--version`: Display the version.
- `-q`, `--quiet`: Suppress progress and success messages. Warnings and errors are still written to stderr.
- `--parallel=<count>`: Send input to up to `<count>` targets concurrently. The value must be a positive integer, and the option can be specified only once. The default is `1`, which sends input sequentially. On macOS, concurrent input is supported for Screen sessions but not window targets.

After Unicode validation, help takes precedence over other options. Version output requires valid options and, if positional arguments are provided, a complete valid configuration. Neither option checks runtime requirements or starts input.

The CLI runs in the foreground and prints its process ID when input starts, unless quiet mode is enabled. In parallel mode, targets start on a best-effort basis rather than simultaneously. Each target receives input in order; targets beyond the concurrency limit wait for an available slot. The next cycle starts only after all targets in the current cycle finish.

Quote `<target-match>` and `<command>` as required by your shell; Windows CMD uses double quotes. Input Pulse does not append Enter or a newline automatically. Include `!ENTER!` when needed.

#### Examples

**Windows CMD** — send text to matching windows every 60 seconds:

```cmd
input-pulse window "Example Editor" "hello" 60
```

**Linux (X11) or macOS** — send text to matching windows every 60 seconds:

```sh
input-pulse window "Example Editor" 'hello' 60
```

**Linux or macOS** — send text containing a newline, a literal `\n`, and `^C` to matching Screen sessions every 60 seconds:

```sh
input-pulse screen "worker_" 'first line
literal \n and ^C' 60 0.01
```

The actual newline sends a line feed (`0x0a`), which may submit a command depending on the program running in the session. The characters `\n` and `^C` are sent literally.

**Linux or macOS** — send input to up to three Screen sessions concurrently:

```sh
input-pulse --parallel=3 screen "worker_" 'status!ENTER!' 60 0.01
```

#### Output and interruption

Warnings and errors are written to stderr. If the CLI cannot write a safety warning, it exits immediately with code `1`. Other reporting failures may also stop execution before all input is sent. Blocked stdout or stderr can delay input delivery and graceful shutdown. After the Ctrl+C handler is installed, a second Ctrl+C forces an immediate exit with code `130` and may interrupt input.

#### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success, including help and version output. |
| `1` | Runtime, input-delivery, or output error, including clipboard errors and target connections lost after the startup check. |
| `2` | Invalid arguments or configuration. |
| `3` | Unsupported platform or operation, such as Wayland window input or concurrent window input on macOS. |
| `4` | Required startup component unavailable, such as GNU Screen or the X11 display. |
| `130` | Forced exit after a second Ctrl+C. |

### Rust library usage

Add Input Pulse to your project:

```sh
cargo add input-pulse
```

`InputPulseConfig::new` takes the target mode, match string, command, interval in seconds, key delay in seconds, and maximum number of concurrent targets. Set the last argument to `1` for sequential input.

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

    // Keep the host running while input is needed.
    std::thread::sleep(std::time::Duration::from_secs(65));
    pulse.stop()?;
    Ok(())
}
```

Pass an empty callback (`|_| {}`) to ignore events. For available event types and a complete event-handling example, see [Event handling](docs/event.md).

#### Worker lifecycle

- `is_running()` reports whether the worker thread is alive, not whether input was delivered.
- `stop()` requests a stop, wakes interval waits, finishes input for targets that have started, skips targets still waiting for a slot, and joins the worker. A target racing with the stop request may still start.
- `wait()` joins the worker without requesting a stop.

Both `stop()` and `wait()` return worker errors or panics. Call one before restarting or dropping the instance if you need to confirm that the worker has terminated. Dropping the instance only requests a stop; it does not wait for the worker to finish. System calls and callbacks cannot be interrupted, so stopping may take time. In async applications, run blocking operations on a blocking task.

## Input actions

`<command>` can combine plain text with actions enclosed in `!`. For example, `!T!hello!ENTER!` presses T, types `hello`, and presses Enter. Use `!!` for a literal `!`. Unknown or incomplete actions are rejected.

| Syntax | Action |
| --- | --- |
| `!T!`, `!/!`, `!1!` | Press an ASCII key. Letter case refers to the same base key; use `!SHIFT+A!` for Shift+A. |
| `!ENTER!`, `!TAB!`, `!ESC!`, `!BACKSPACE!`, `!DELETE!` | Press a named key. |
| `!UP!`, `!DOWN!`, `!LEFT!`, `!RIGHT!`, `!HOME!`, `!END!`, `!PAGEUP!`, `!PAGEDOWN!` | Press a navigation key. |
| `!CTRL+C!`, `!ALT+ENTER!`, `!COMMAND+V!` | Press a key combination. `COMMAND` / `CMD` is supported only for macOS window targets. |
| `!PASTE!` | Send clipboard text literally, without interpreting it as input actions. |
| `!PASTE_ONCE!` | Send a clipboard snapshot captured at startup. |

`!PASTE!` reads the clipboard once per cycle when targets match. `!PASTE_ONCE!` captures it at startup and reuses the same text for later cycles.

Clipboard text may contain secrets, newlines, or control characters that submit or run commands. NUL characters are rejected. On Linux, clipboard access requires a graphical session and either `xclip` on X11 or `wl-paste` on Wayland.

### Input actions with GNU Screen

For `screen`, key actions are sent as terminal bytes rather than GUI events. `!ENTER!` sends a carriage return (`0x0d`), and `!CTRL+A!` sends `0x01`; their effects depend on the program running in the session.

Text and clipboard contents are escaped automatically for Screen; do not add Screen-specific escaping.

Only supported ASCII `CTRL` combinations are accepted. `SHIFT`, `ALT`, `COMMAND`, and NUL are rejected. Set `key-delay-seconds` to `0` to send input in chunks without splitting UTF-8 characters. An error may occur after some input has already been sent.

## X11 and SSH

On Linux, window mode connects to the X11 display specified by `DISPLAY`; Wayland window input is unsupported. Input is sent as synthetic key events to the client that created the matched window. Characters must be available in the active keyboard mapping, and some applications may ignore the events.

Over SSH, `ssh -X` and `ssh -Y` usually select a forwarded display rather than the remote machine's existing desktop. To target that desktop, check `DISPLAY` in a terminal running in the desktop session:

```sh
printf 'DISPLAY=%s\n' "$DISPLAY"
```

Use that display from an authorized account in the SSH session. For example, if the desktop uses `:0` and the account has access:

```sh
DISPLAY=:0 xdpyinfo >/dev/null && echo "X11 connected"
DISPLAY=:0 input-pulse window "Firefox" '123' 3
```

`xdpyinfo` is optional. Each `DISPLAY` assignment applies only to the command on the same line.

## License

This project is licensed under the [MIT License](LICENSE). Third-party licenses are listed in [THIRD-PARTY-NOTICES.html](https://github.com/voiiku/input-pulse/blob/main/THIRD-PARTY-NOTICES.html).
