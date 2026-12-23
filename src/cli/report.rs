use chrono::Local;
use input_pulse::RunEvent;
use std::io::{self, Write};
use std::time::Duration;

pub(super) const USAGE: &str = "Usage:
  input-pulse [options] <target> <target-match-string> <command> <interval-seconds> [key-delay-seconds]

Targets:
  window  Send input to every visible window whose title contains <target-match-string>.
  screen  Send terminal input and supported tokens to matching GNU screen sessions.

Interval:
  interval-seconds  Wait between input cycles.

Input delay:
  key-delay-seconds  Wait after each key or text character (default: 0.05).

General options:
  -h, --help          Show this help text and exit.
  -V, --version       Show the version and exit.
  -q, --quiet         Suppress progress and success messages.
  --parallel=<count>  Send to at most <count> targets concurrently (default: 1).

Options must precede <target>.
Press Ctrl+C to stop; press it again to force exit.
Check https://github.com/voiiku/input-pulse for more information.";

pub(super) fn show_event(event: RunEvent, quiet: bool) {
    match event {
        RunEvent::CommandSafetyWarning { characters } => {
            eprintln!(
                "Warning: command contains potentially unsafe characters {characters:?}. You accept all responsibility for its effects."
            );
        }

        RunEvent::ClipboardSafetyWarning => {
            eprintln!(
                "Warning: clipboard text is sent to every matching target. Newlines and control characters may execute commands."
            );
        }
        RunEvent::ParallelTargetFailed { index, name, error } => {
            eprintln!("Target {}: {name} - input failed: {error}", index + 1);
        }
        _ if quiet => {}
        RunEvent::Started => {
            println!("==================================================");
            println!("               Input Pulse");
            println!("==================================================");
            println!("Process ID: {}", std::process::id());
            println!("\nSearching for matching targets...");
        }
        RunEvent::NoTargetFound => {
            println!("\nNo matching target found, continue...")
        }
        RunEvent::MatchingTargets {
            count,
            interval_seconds,
        } => {
            println!("Matching targets: {count}");
            println!("Interval: {interval_seconds}s");
            println!("\n==================================================");
        }
        RunEvent::Target { name } => println!("Controlling target: {name}"),
        RunEvent::CommandStarted => println!("[{}] Sending input", Local::now().format("%H:%M:%S")),
        RunEvent::CommandComplete => {
            println!("  Input dispatched (application acceptance is not verified)\n")
        }
        RunEvent::ParallelTargetStarted { index, name } => {
            println!(
                "[{}] Sending input to target {}: {name}",
                Local::now().format("%H:%M:%S"),
                index + 1
            );
        }
        RunEvent::ParallelTargetComplete { index, name } => {
            println!(
                "Target {}: {name} - input dispatched (application acceptance is not verified)",
                index + 1
            );
        }
        RunEvent::ExecutionCount {
            count,
            interval_seconds,
        } => {
            let next = chrono::Duration::from_std(Duration::from_secs(interval_seconds))
                .ok()
                .and_then(|duration| Local::now().checked_add_signed(duration));
            if let Some(next) = next {
                println!(
                    "Executed {count} times | Next: {}\n",
                    next.format("%H:%M:%S")
                );
            } else {
                println!("Executed {count} times | Next: outside supported date range\n");
            }
        }
        RunEvent::Waiting {
            elapsed_seconds,
            interval_seconds,
        } => {
            print!("\rWaiting... {elapsed_seconds}s / {interval_seconds}s elapsed");
            io::stdout()
                .flush()
                .expect("writing progress to stdout succeeds");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RunEvent, show_event};

    #[test]
    fn reports_large_intervals_without_panicking() {
        for interval_seconds in [0, 10_000_000_000_000, u64::MAX] {
            show_event(
                RunEvent::ExecutionCount {
                    count: 1,
                    interval_seconds,
                },
                false,
            );
        }
    }
}
