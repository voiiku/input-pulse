mod interrupt;
mod parse;
mod report;
pub(super) mod shutdown;

use input_pulse::{InputPulse, InputPulseConfig, InputPulseError};
use interrupt::Interrupt;
use parse::{CliCommand, parse_cli_arguments};
use report::USAGE;
use std::{fmt, process::ExitCode, thread, time::Duration};

const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(50);

pub(super) fn run() -> Result<(), CliError> {
    let arguments: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.into_string())
        .collect();
    let command = arguments
        .map_err(|_| CliError::NonUnicodeArgument)
        .and_then(|arguments| parse_cli_arguments(arguments).map_err(CliError::from));
    let (config, quiet) = match command {
        Ok(CliCommand::Run { config, quiet }) => (config, quiet),
        Ok(CliCommand::Help) => {
            println!("{USAGE}");
            return Ok(());
        }
        Ok(CliCommand::Version) => {
            println!("input-pulse {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Err(error) => {
            eprintln!("Error: {error}");
            eprintln!("\n{USAGE}");
            return Err(error);
        }
    };
    let result = run_input(config, quiet);
    if let Err(error) = &result {
        eprintln!("Error: {error}");
    }
    result
}

fn run_input(config: InputPulseConfig, quiet: bool) -> Result<(), CliError> {
    let mut pulse = InputPulse::new(config)?;
    let interrupt = Interrupt::install(quiet).map_err(CliError::SignalHandler)?;
    if interrupt.is_stop_requested() {
        return Ok(());
    }
    pulse.start(move |event| report::show_event(event, quiet))?;
    wait_for_worker(&mut pulse, &interrupt)?;
    Ok(())
}

fn wait_for_worker(pulse: &mut InputPulse, interrupt: &Interrupt) -> Result<(), InputPulseError> {
    loop {
        if interrupt.is_stop_requested() {
            return pulse.stop();
        }
        if !pulse.is_running() {
            return pulse.wait();
        }
        // A worker exiting on its own does not unpark this thread.
        thread::park_timeout(WORKER_POLL_INTERVAL);
    }
}

#[derive(Debug)]
pub(super) enum CliError {
    Input(InputPulseError),
    NonUnicodeArgument,
    SignalHandler(ctrlc::Error),
}

impl CliError {
    pub(super) fn exit_code(&self) -> ExitCode {
        ExitCode::from(match self {
            Self::Input(InputPulseError::Runtime(_)) | Self::SignalHandler(_) => 1,
            Self::Input(InputPulseError::InvalidArgument(_)) | Self::NonUnicodeArgument => 2,
            Self::Input(InputPulseError::UnsupportedPlatform(_)) => 3,
            Self::Input(InputPulseError::Environment(_)) => 4,
        })
    }
}

impl From<InputPulseError> for CliError {
    fn from(error: InputPulseError) -> Self {
        Self::Input(error)
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(error) => error.fmt(f),
            Self::NonUnicodeArgument => write!(f, "arguments must be valid Unicode"),
            Self::SignalHandler(error) => write!(f, "failed to install Ctrl+C handler: {error}"),
        }
    }
}
