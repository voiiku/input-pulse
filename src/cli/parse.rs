use input_pulse::{InputPulseConfig, InputPulseError, InvalidArgumentError, TargetMode};

pub(super) enum CliCommand {
    Help,
    Version,
    Run {
        config: InputPulseConfig,
        quiet: bool,
    },
}

fn help_requested(arguments: &[String]) -> bool {
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return true,
            "--parallel" => {
                if matches!(arguments.next().map(String::as_str), Some("-h" | "--help")) {
                    return true;
                }
            }
            option if option.starts_with('-') => {}
            _ => break,
        }
    }
    false
}

pub(super) fn parse_cli_arguments(arguments: Vec<String>) -> Result<CliCommand, InputPulseError> {
    const DEFAULT_KEY_DELAY_SECONDS: f64 = 0.05;

    // Help takes precedence even when another option is invalid.
    if help_requested(&arguments) {
        return Ok(CliCommand::Help);
    }

    let mut arguments = arguments.into_iter().peekable();
    let mut max_concurrent_targets = None;
    let mut show_version = false;
    let mut quiet = false;
    while let Some(argument) = arguments.peek() {
        match argument.as_str() {
            "-V" | "--version" => {
                show_version = true;
                arguments.next();
            }
            "-q" | "--quiet" => {
                quiet = true;
                arguments.next();
            }
            "--parallel" => {
                if max_concurrent_targets.is_some() {
                    return Err(InvalidArgumentError::InvalidParallel.into());
                }
                arguments.next();
                let value = arguments
                    .next()
                    .ok_or(InvalidArgumentError::InvalidParallel)?;
                let count = value
                    .parse::<usize>()
                    .map_err(|_| InvalidArgumentError::InvalidParallel)?;
                if count == 0 {
                    return Err(InvalidArgumentError::InvalidParallel.into());
                }
                max_concurrent_targets = Some(count);
            }
            option if option.starts_with('-') => {
                return Err(InvalidArgumentError::UnsupportedOption(option.to_owned()).into());
            }
            _ => break,
        }
    }

    if show_version && arguments.peek().is_none() {
        return Ok(CliCommand::Version);
    }

    let target = arguments
        .next()
        .ok_or(InvalidArgumentError::MissingArguments)?;
    let target_mode = match target.as_str() {
        "window" => TargetMode::Window,
        "screen" => TargetMode::ScreenSession,
        _ => return Err(InvalidArgumentError::UnsupportedTarget(target).into()),
    };
    let target_match = arguments
        .next()
        .ok_or(InvalidArgumentError::MissingArguments)?;
    let command = arguments
        .next()
        .ok_or(InvalidArgumentError::MissingArguments)?;
    let interval = arguments
        .next()
        .ok_or(InvalidArgumentError::MissingArguments)?
        .parse()
        .map_err(|_| InvalidArgumentError::InvalidInterval)?;
    let input_delay = arguments
        .next()
        .map(|value| {
            value
                .parse()
                .map_err(|_| InvalidArgumentError::InvalidInputDelay)
        })
        .transpose()?
        .unwrap_or(DEFAULT_KEY_DELAY_SECONDS);
    if let Some(extra) = arguments.next() {
        return Err(InvalidArgumentError::UnexpectedArgument(extra).into());
    }

    let config = InputPulseConfig::new(
        target_mode,
        target_match,
        command,
        interval,
        input_delay,
        max_concurrent_targets.unwrap_or(1),
    )?;
    Ok(if show_version {
        CliCommand::Version
    } else {
        CliCommand::Run { config, quiet }
    })
}

#[cfg(test)]
mod tests {
    use super::{CliCommand, InputPulseError, help_requested, parse_cli_arguments};
    use input_pulse::TargetMode;

    fn parse(args: &[&str]) -> Result<input_pulse::InputPulseConfig, InputPulseError> {
        match parse_cli_arguments(args.iter().map(|arg| (*arg).to_owned()).collect())? {
            CliCommand::Run { config, .. } => Ok(config),
            CliCommand::Help | CliCommand::Version => panic!("expected a run configuration"),
        }
    }

    #[test]
    fn help_is_recognized_only_in_the_option_region() {
        for (args, expected) in [
            (&["--help"][..], true),
            (&["-h", "window"][..], true),
            (&["--parallel", "2", "--help"][..], true),
            (&["--parallel", "--help"][..], true),
            (&["window", "editor", "--help", "60"][..], false),
            (&["window", "editor", "-h", "60"][..], false),
        ] {
            let args: Vec<_> = args.iter().map(|arg| (*arg).to_owned()).collect();
            assert_eq!(help_requested(&args), expected);
        }
        assert!(
            parse(&[])
                .unwrap_err()
                .to_string()
                .contains("missing required")
        );
    }

    #[test]
    fn parses_required_interval_and_optional_key_delay() {
        let parsed = parse(&["window", "Minecraft", "!T!/123!ENTER!", "45"]).unwrap();
        assert_eq!(parsed.target_mode, TargetMode::Window);
        assert_eq!(parsed.execution_interval_seconds, 45);
        assert_eq!(parsed.input_delay_seconds, 0.05);
        let parsed = parse(&["screen", "worker", "status!ENTER!", "23", "0.12"]).unwrap();
        assert_eq!(parsed.target_mode, TargetMode::ScreenSession);
        assert_eq!(parsed.execution_interval_seconds, 23);
        assert_eq!(parsed.input_delay_seconds, 0.12);
        assert_eq!(
            parse(&["screen", "worker", "status", "0"])
                .unwrap()
                .execution_interval_seconds,
            0
        );
    }

    #[test]
    fn parses_and_validates_parallel_limit() {
        assert_eq!(
            parse(&["screen", "worker", "status", "60"])
                .unwrap()
                .max_concurrent_targets,
            1
        );
        assert_eq!(
            parse(&["--parallel", "3", "screen", "worker", "status", "60"])
                .unwrap()
                .max_concurrent_targets,
            3
        );
        for args in [
            &["--parallel"][..],
            &["--parallel", "0", "screen", "worker", "status", "60"][..],
            &["--parallel", "-1", "screen", "worker", "status", "60"][..],
            &["--parallel", "abc", "screen", "worker", "status", "60"][..],
            &[
                "--parallel",
                "2",
                "--parallel",
                "3",
                "screen",
                "worker",
                "status",
                "60",
            ][..],
        ] {
            assert!(parse(args).unwrap_err().to_string().contains("--parallel"));
        }
    }

    #[test]
    fn validates_intervals_delays_and_option_order() {
        for args in [
            &["screen", "worker", "status", "later"][..],
            &["screen", "worker", "status", "-1"][..],
            &["screen", "worker", "status", "60", "not-a-number"][..],
            &["window", "editor", "text", "60", "-1"][..],
            &["window", "editor", "text", "60", "1e300"][..],
            &["window", "editor", "text", "--background"][..],
            &["window", "editor", "text", "60", "0.1", "extra"][..],
            &["--unknown", "window", "editor", "text"][..],
        ] {
            assert!(matches!(
                parse(args),
                Err(InputPulseError::InvalidArgument(_))
            ));
        }
    }

    #[test]
    fn positional_commands_can_look_like_options() {
        let parsed = parse(&["window", "Editor", "--background", "60"]).unwrap();
        assert_eq!(parsed.command, "--background");
        let parsed = parse(&["window", "Editor", "--help", "60"]).unwrap();
        assert_eq!(parsed.command, "--help");
        for command in ["-V", "--version", "-q", "--quiet"] {
            let parsed = parse(&["window", "Editor", command, "60"]).unwrap();
            assert_eq!(parsed.command, command);
        }
        assert_eq!(
            parse(&["window", "Editor", "--", "60"]).unwrap().command,
            "--"
        );
        assert_eq!(
            parse(&["window", "Minecraft", "/home fishing", "60"])
                .unwrap()
                .command,
            "/home fishing"
        );
    }

    #[test]
    fn quiet_is_idempotent_and_combines_with_parallel() {
        let args = [
            "-q",
            "--parallel",
            "2",
            "--quiet",
            "screen",
            "worker",
            "x",
            "60",
        ];
        match parse_cli_arguments(args.into_iter().map(str::to_owned).collect()).unwrap() {
            CliCommand::Run { config, quiet } => {
                assert!(quiet);
                assert_eq!(config.max_concurrent_targets, 2);
            }
            _ => panic!("expected a run configuration"),
        }
    }
}
