use std::fmt;

/// Invalid configuration or command-line input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidArgumentError {
    InvalidParallel,
    UnsupportedOption(String),
    MissingArguments,
    UnsupportedTarget(String),
    InvalidInterval,
    UnexpectedArgument(String),
    EmptyTarget,
    EmptyCommand,
    InvalidInputDelay,
    InvalidConcurrency,
    UnterminatedToken,
    InvalidToken(String),
    ScreenNul,
    ScreenModifiers,
    ScreenControlNul,
}

impl fmt::Display for InvalidArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use InvalidArgumentError::*;
        match self {
            InvalidParallel => f.write_str("--parallel=<count> must be specified at most once with a positive integer"),
            UnsupportedOption(option) => write!(f, "unsupported option: {option}"),
            MissingArguments => f.write_str("missing required positional arguments"),
            UnsupportedTarget(target) => write!(f, "unsupported target: {target}"),
            InvalidInterval => f.write_str("interval must be an unsigned integer number of seconds"),
            UnexpectedArgument(argument) => write!(f, "unexpected argument: {argument}"),
            EmptyTarget => f.write_str("target match must not be empty"),
            EmptyCommand => f.write_str("command must not be empty or whitespace-only"),
            InvalidInputDelay => f.write_str("input delay must be a non-negative number of seconds within the supported duration range"),
            InvalidConcurrency => f.write_str("maximum concurrent targets must be at least 1"),
            UnterminatedToken => f.write_str("unterminated input token"),
            InvalidToken(token) => write!(f, "invalid input token: !{token}!"),
            ScreenNul => f.write_str("GNU screen input cannot contain NUL"),
            ScreenModifiers => f.write_str("GNU screen tokens support only CTRL combined with an ASCII control key"),
            ScreenControlNul => f.write_str("GNU screen cannot pass a NUL byte through a process argument"),
        }
    }
}

impl std::error::Error for InvalidArgumentError {}
