# Event handling

`InputPulse::start()` accepts a callback that receives `RunEvent` values. The callback runs on the input worker thread and must satisfy `Send + 'static`. Keep it short and return promptly; blocking the callback delays event handling and input dispatch. Input Pulse itself does not write to stdout or stderr.

To ignore events, pass an empty callback:

```rust
pulse.start(|_| {})?;
```

## Complete example

The following example handles every `RunEvent` variant:

```rust
use input_pulse::{InputPulse, InputPulseConfig, RunEvent, TargetMode};

fn handle_event(event: RunEvent) {
    match event {
        RunEvent::CommandSafetyWarning { characters } => {
            eprintln!("Warning: command contains shell- or terminal-sensitive characters: {characters:?}");
        }
        RunEvent::ClipboardSafetyWarning => {
            eprintln!("Warning: clipboard text may contain newlines or control characters.");
        }
        RunEvent::Started => println!("Input worker started."),
        RunEvent::NoTargetFound => println!("No matching targets found."),
        RunEvent::MatchingTargets {
            count,
            interval_seconds,
        } => println!("Found {count} matching targets. Interval: {interval_seconds}s."),
        RunEvent::Target { name } => println!("Sending input to {name}."),
        RunEvent::CommandStarted => println!("Input dispatch started."),
        RunEvent::CommandComplete => println!("Input dispatch completed."),
        RunEvent::ParallelTargetStarted { index, name } => {
            println!("Target {index} started: {name}.");
        }
        RunEvent::ParallelTargetComplete { index, name } => {
            println!("Target {index} completed: {name}.");
        }
        RunEvent::ParallelTargetFailed {
            index,
            name,
            error,
        } => {
            eprintln!("Target {index} failed: {name}: {error}");
        }
        RunEvent::ExecutionCount {
            count,
            interval_seconds,
        } => println!("Completed {count} cycles. Interval: {interval_seconds}s."),
        RunEvent::Waiting {
            elapsed_seconds,
            interval_seconds,
        } => println!("Waiting: {elapsed_seconds}/{interval_seconds}s."),
    }
}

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
    pulse.start(handle_event)?;

    // Run the host application while input is being sent.
    // Stop the worker when input is no longer needed.
    pulse.stop()?;
    Ok(())
}
```

## Event groups

Events describe worker progress and input dispatch. They do not confirm that the target application received or processed the input.

| Mode | Events | Description |
| --- | --- | --- |
| All modes | `CommandSafetyWarning`, `ClipboardSafetyWarning` | Report command characters that may be interpreted by a shell or terminal, or clipboard content that will be sent with its newlines and control characters. |
| All modes | `Started` | The worker has completed initialization and is ready to run input cycles. |
| All modes | `NoTargetFound`, `MatchingTargets` | Report whether targets matched during the current cycle. `MatchingTargets` includes the match count and cycle interval. |
| All modes | `ExecutionCount`, `Waiting` | Report completed cycles and progress while waiting for the next cycle. `Waiting` is emitted about once per second. |
| Sequential | `Target`, `CommandStarted`, `CommandComplete` | Report the current target and the start and successful completion of its input dispatch. |
| Parallel | `ParallelTargetStarted`, `ParallelTargetComplete`, `ParallelTargetFailed` | Report each target's start, successful dispatch, or failure. |

### Sequential input

With a concurrency limit of `1`, Input Pulse emits `Target` before dispatching input to each target, followed by `CommandStarted`. `CommandComplete` is emitted when that target's input dispatch succeeds. A dispatch failure is returned by `stop()` or `wait()`; there is no separate sequential failure event.

### Parallel input

With a concurrency limit greater than `1`, Input Pulse emits the `ParallelTarget*` events instead of the sequential `Target` and `Command*` events. Each event includes a zero-based `index` that is unique within the cycle, even when target names are identical.

`ParallelTargetFailed` reports a target dispatch or worker-creation failure. Other targets may still be processed. The worker returns the aggregated runtime error when it is collected with `stop()` or `wait()`.

`ParallelTargetComplete` and `CommandComplete` indicate that input dispatch finished successfully; they do not guarantee that the target application processed the input.

## Callback behavior

Callbacks are invoked on the input worker thread, including events generated during parallel dispatch. Keep callbacks non-blocking and do not wait inside a callback for the worker to stop. A slow callback delays subsequent event handling and input dispatch.

Use `stop()` to request shutdown and join the worker, or `wait()` to join it without requesting a stop. Both methods return worker errors or panics. See the [README](../README.md#rust-library-usage) for the basic library setup and worker lifecycle.
