mod cli;

use input_pulse::InputPulseError;
use std::process::ExitCode;

fn main() -> ExitCode {
    match cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => ExitCode::from(match error {
            InputPulseError::Runtime(_) => 1,
            InputPulseError::InvalidArgument(_) => 2,
            InputPulseError::UnsupportedPlatform(_) => 3,
            InputPulseError::Environment(_) => 4,
        }),
    }
}
