mod interrupt;
mod parse;
mod report;
pub(super) mod shutdown;

use input_pulse::{InputPulse, InputPulseConfig, InputPulseError};
use interrupt::Interrupt;
use parse::{help_requested, parse_cli_arguments};
use report::USAGE;
use std::{fmt, process::ExitCode, thread, time::Duration};

const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(50);

pub(super) fn run() -> Result<(), CliError> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if help_requested(&arguments) {
        println!("{USAGE}");
        return Ok(());
    }
    let config = match parse_cli_arguments(arguments) {
        Ok(config) => config,
        Err(error) => {
            let error = CliError::from(error);
            eprintln!("Error: {error}");
            eprintln!("\n{USAGE}");
            return Err(error);
        }
    };
    let result = run_input(config);
    if let Err(error) = &result {
        eprintln!("Error: {error}");
    }
    result
}

fn run_input(config: InputPulseConfig) -> Result<(), CliError> {
    let mut pulse = InputPulse::new(config)?;
    let interrupt = Interrupt::install().map_err(CliError::SignalHandler)?;
    if interrupt.is_stop_requested() {
        return Ok(());
    }
    pulse.start(report::show_event)?;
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
    SignalHandler(ctrlc::Error),
}

impl CliError {
    pub(super) fn exit_code(&self) -> ExitCode {
        ExitCode::from(match self {
            Self::Input(InputPulseError::Runtime(_)) | Self::SignalHandler(_) => 1,
            Self::Input(InputPulseError::InvalidArgument(_)) => 2,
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
            Self::SignalHandler(error) => write!(f, "failed to install Ctrl+C handler: {error}"),
        }
    }
}
