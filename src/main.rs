mod cli;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::shutdown::install_panic_handler();
    match cli::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => error.exit_code(),
    }
}
