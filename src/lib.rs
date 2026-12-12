#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
compile_error!("input-pulse supports Windows, macOS, and Linux only");

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod runtime;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub use runtime::{
    EnvironmentError, InputPulse, InputPulseConfig, InputPulseError, InvalidArgumentError,
    RunEvent, RuntimeError, TargetMode, UnsupportedPlatformError, check_platform_support,
    error_message,
};
