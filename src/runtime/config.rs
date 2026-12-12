use super::{InputPulseError, InvalidArgumentError, UnsupportedPlatformError};
use crate::runtime::{
    input::actions::{self as input_actions, InputAction, Modifier},
    screen,
};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMode {
    /// Find visible windows whose title contains `InputPulseConfig::target_match`.
    Window,
    /// Find GNU screen sessions whose name contains `InputPulseConfig::target_match`.
    ScreenSession,
}

/// Configures an input-pulse run.
///
/// The runner treats `!`-wrapped tokens as key actions.
/// Unwrapped characters are treated as Unicode text.
///
/// X11 Window targets deliver text through best-effort simulated keys.
/// `!PASTE!` inserts the current clipboard text once per matching input cycle.
/// `!PASTE_ONCE!` captures clipboard text at the start of each run and reuses it.
///
/// Input settings must be supplied explicitly; this type does not implement
/// [`Default`].
///
/// ```compile_fail
/// use input_pulse::InputPulseConfig;
/// let _ = InputPulseConfig::default();
/// ```
///
/// ```compile_fail
/// use input_pulse::{InputPulseConfig, TargetMode};
/// let _ = InputPulseConfig::new(TargetMode::Window, "Minecraft", "hello", 60, 0.05);
/// ```
#[derive(Debug, Clone)]
pub struct InputPulseConfig {
    /// Selects whether targets are windows or GNU screen sessions.
    pub target_mode: TargetMode,
    /// Case-sensitive substring used to select targets.
    pub target_match: String,
    /// Content sent to each matching target.
    pub command: String,
    /// Delay between completed input cycles.
    pub execution_interval_seconds: u64,
    /// Delay after each key action and text character, in seconds.
    pub input_delay_seconds: f64,
    /// Maximum number of targets receiving input concurrently. One is sequential.
    /// macOS window targets only support one.
    pub max_concurrent_targets: usize,
}

impl InputPulseConfig {
    /// Constructs and validates a configuration with explicitly supplied input settings.
    ///
    /// This does not check platform prerequisites. Since fields are public,
    /// call [`Self::validate`] again after changing them; [`crate::InputPulse::new`]
    /// also validates before storing the configuration.
    ///
    /// ```
    /// use input_pulse::{InputPulseConfig, InputPulseError, TargetMode};
    ///
    /// let config = InputPulseConfig::new(
    ///     TargetMode::ScreenSession,
    ///     "server",
    ///     "status!ENTER!",
    ///     60,
    ///     0.05,
    ///     1,
    /// )?;
    /// assert_eq!(config.input_delay_seconds, 0.05);
    /// # Ok::<(), InputPulseError>(())
    /// ```
    pub fn new(
        target_mode: TargetMode,
        target_match: impl Into<String>,
        command: impl Into<String>,
        execution_interval_seconds: u64,
        input_delay_seconds: f64,
        max_concurrent_targets: usize,
    ) -> Result<Self, InputPulseError> {
        let config = Self {
            target_mode,
            target_match: target_match.into(),
            command: command.into(),
            execution_interval_seconds,
            input_delay_seconds,
            max_concurrent_targets,
        };
        validate_config_and_parse_actions(&config)?;
        Ok(config)
    }

    /// Validates the target and command before starting a run.
    pub fn validate(&self) -> Result<(), InputPulseError> {
        validate_config_and_parse_actions(self).map(|_| ())
    }
}

pub(crate) fn validate_config_and_parse_actions(
    config: &InputPulseConfig,
) -> Result<Vec<InputAction>, InputPulseError> {
    if config.target_match.trim().is_empty() {
        return Err(InvalidArgumentError::EmptyTarget.into());
    }
    if config.command.trim().is_empty() {
        return Err(InvalidArgumentError::EmptyCommand.into());
    }
    if Duration::try_from_secs_f64(config.input_delay_seconds).is_err() {
        return Err(InvalidArgumentError::InvalidInputDelay.into());
    }
    if config.max_concurrent_targets == 0 {
        return Err(InvalidArgumentError::InvalidConcurrency.into());
    }
    if cfg!(target_os = "macos")
        && config.target_mode == TargetMode::Window
        && config.max_concurrent_targets > 1
    {
        return Err(UnsupportedPlatformError::MacosConcurrentWindows.into());
    }

    let actions = input_actions::parse(&config.command)?;
    if config.target_mode == TargetMode::ScreenSession {
        screen::validate_actions(&actions)?;
    } else if cfg!(not(target_os = "macos"))
        && actions.iter().any(|action| {
            matches!(action, InputAction::Chord { modifiers, .. } if modifiers.contains(&Modifier::Command))
        })
    {
        return Err(UnsupportedPlatformError::CommandModifier.into());
    }
    Ok(actions)
}

#[cfg(test)]
mod tests {
    use super::{InputPulseConfig, TargetMode, validate_config_and_parse_actions};

    fn config(target_mode: TargetMode, target_match: &str, command: &str) -> InputPulseConfig {
        InputPulseConfig {
            target_mode,
            target_match: target_match.to_owned(),
            command: command.to_owned(),
            execution_interval_seconds: 60,
            input_delay_seconds: 0.05,
            max_concurrent_targets: 1,
        }
    }

    #[test]
    fn new_rejects_invalid_configuration() {
        assert!(InputPulseConfig::new(TargetMode::Window, "", "hello", 60, 0.05, 1).is_err());
        assert!(
            InputPulseConfig::new(TargetMode::Window, "target", "!UNKNOWN!", 60, 0.05, 1).is_err()
        );
        assert!(
            InputPulseConfig::new(TargetMode::ScreenSession, "target", "!ALT+X!", 60, 0.05, 1)
                .is_err()
        );
        assert!(InputPulseConfig::new(TargetMode::Window, "target", "hello", 60, -1.0, 1).is_err());
    }

    #[test]
    fn public_field_changes_remain_subject_to_validation() {
        let mut config =
            InputPulseConfig::new(TargetMode::Window, "target", "hello", 60, 0.05, 1).unwrap();
        config.input_delay_seconds = f64::NAN;
        assert!(config.validate().is_err());
    }

    #[test]
    fn validates_concurrency_and_platform_restrictions() {
        assert!(
            InputPulseConfig::new(TargetMode::ScreenSession, "target", "x", 60, 0.0, 0).is_err()
        );
        assert!(
            InputPulseConfig::new(TargetMode::ScreenSession, "target", "x", 60, 0.0, 2).is_ok()
        );
        let window = InputPulseConfig::new(TargetMode::Window, "target", "x", 60, 0.0, 2);
        if cfg!(target_os = "macos") {
            assert!(matches!(
                window,
                Err(super::InputPulseError::UnsupportedPlatform(
                    super::UnsupportedPlatformError::MacosConcurrentWindows
                ))
            ));
        } else {
            assert!(window.is_ok());
        }
        let mut config =
            InputPulseConfig::new(TargetMode::Window, "target", "x", 60, 0.0, 1).unwrap();
        config.max_concurrent_targets = 0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn invalid_arguments_are_distinct_from_platform_restrictions() {
        assert!(matches!(
            InputPulseConfig::new(TargetMode::Window, "", "x", 60, 0.0, 1),
            Err(super::InputPulseError::InvalidArgument(
                super::InvalidArgumentError::EmptyTarget
            ))
        ));
        if cfg!(not(target_os = "macos")) {
            assert!(matches!(
                InputPulseConfig::new(TargetMode::Window, "target", "!COMMAND+V!", 60, 0.0, 1),
                Err(super::InputPulseError::UnsupportedPlatform(
                    super::UnsupportedPlatformError::CommandModifier
                ))
            ));
        }
    }

    #[test]
    fn paste_token_validates_for_both_targets_without_reading_clipboard() {
        for target_mode in [TargetMode::Window, TargetMode::ScreenSession] {
            let config = config(target_mode, "target", "!PASTE_ONCE!!PASTE!!ENTER!");
            assert!(validate_config_and_parse_actions(&config).is_ok());
        }
    }

    #[test]
    fn rejects_empty_commands() {
        for command in ["", "   "] {
            let config = config(TargetMode::Window, "target", command);
            assert!(validate_config_and_parse_actions(&config).is_err());
        }
    }

    #[test]
    fn rejects_empty_target_matches() {
        assert!(
            validate_config_and_parse_actions(&config(TargetMode::Window, "", "hello")).is_err()
        );
    }

    #[test]
    fn rejects_key_delays_that_cannot_be_represented() {
        for delay in [-1.0, f64::NAN, f64::INFINITY, 1e300] {
            let mut config = config(TargetMode::Window, "target", "!ENTER!");
            config.input_delay_seconds = delay;
            assert!(
                validate_config_and_parse_actions(&config).is_err(),
                "delay: {delay}"
            );
        }
    }

    #[test]
    fn screen_session_mode_rejects_non_terminal_chords() {
        let config = config(TargetMode::ScreenSession, "target", "!ALT+X!");
        assert!(validate_config_and_parse_actions(&config).is_err());
    }
}
