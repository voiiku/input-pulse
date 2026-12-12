mod parse;
mod report;

use input_pulse::{InputPulse, InputPulseError};
use parse::{help_requested, parse_cli_arguments};

const USAGE: &str = "Usage:
  input-pulse [options] <target> <target-match-string> <command> <interval-seconds> [key-delay-seconds]

Targets:
  window  Send input to every visible window whose title contains <target-match-string>.
  screen  Send terminal input and supported tokens to matching GNU screen sessions.

Interval:
  interval-seconds  Wait between input cycles.

Input delay:
  key-delay-seconds  Wait after each key or text character (default: 0.05).

General options:
  -h, --help        Show this help text and exit.
  --parallel <count>  Send to at most <count> targets concurrently (default: 1).

Options must precede <target>.
Check https://github.com/voiiku/input-pulse for more information.";

pub fn run() -> Result<(), InputPulseError> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if help_requested(&arguments) {
        println!("{USAGE}");
        return Ok(());
    }
    let config = parse_cli_arguments(arguments);
    let show_usage = config.is_err();
    let result = config.and_then(|config| {
        let mut pulse = InputPulse::new(config)?;
        pulse.start(report::show_event)?;
        pulse.wait()
    });
    if let Err(error) = &result {
        eprintln!("Error: {error}");
        if show_usage {
            eprintln!("\n{USAGE}");
        }
    }
    result
}
