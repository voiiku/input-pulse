mod environment;
mod invalid_argument;
mod runtime;
mod unsupported_platform;

pub use environment::EnvironmentError;
pub use invalid_argument::InvalidArgumentError;
pub use runtime::RuntimeError;
pub use unsupported_platform::UnsupportedPlatformError;

use std::fmt;
use std::fmt::Display;

pub(super) const NON_STRING_PANIC_PAYLOAD: &str = "non-string panic payload";

/// A categorized input-pulse error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputPulseError {
    InvalidArgument(InvalidArgumentError),
    UnsupportedPlatform(UnsupportedPlatformError),
    Environment(EnvironmentError),
    Runtime(RuntimeError),
}

impl Display for InputPulseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArgument(error) => error.fmt(f),
            Self::UnsupportedPlatform(error) => error.fmt(f),
            Self::Environment(error) => error.fmt(f),
            Self::Runtime(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for InputPulseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidArgument(error) => Some(error),
            Self::UnsupportedPlatform(error) => Some(error),
            Self::Environment(error) => Some(error),
            Self::Runtime(error) => Some(error),
        }
    }
}

impl From<InvalidArgumentError> for InputPulseError {
    fn from(error: InvalidArgumentError) -> Self {
        Self::InvalidArgument(error)
    }
}

impl From<UnsupportedPlatformError> for InputPulseError {
    fn from(error: UnsupportedPlatformError) -> Self {
        Self::UnsupportedPlatform(error)
    }
}

impl From<EnvironmentError> for InputPulseError {
    fn from(error: EnvironmentError) -> Self {
        Self::Environment(error)
    }
}

impl From<RuntimeError> for InputPulseError {
    fn from(error: RuntimeError) -> Self {
        Self::Runtime(error)
    }
}

/// Returns the display message for an input-pulse error or one of its sub-errors.
///
/// This is equivalent to calling `to_string()` on the error.
///
/// ```
/// use input_pulse::{error_message, InputPulseError, UnsupportedPlatformError};
///
/// let cause = UnsupportedPlatformError::ScreenOnWindows;
/// let error = InputPulseError::UnsupportedPlatform(cause.clone());
/// assert_eq!(error_message(&error), "screen session mode is not supported on Windows");
/// assert_eq!(error_message(&cause), error_message(&error));
/// ```
pub fn error_message(error: &(impl std::error::Error + ?Sized)) -> String {
    error.to_string()
}
