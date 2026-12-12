use input_pulse::{InputPulse, InputPulseConfig, TargetMode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let target = args.next().ok_or_else(|| {
        "usage: cargo run --example window -- <window-title-substring>".to_owned()
    })?;
    if args.next().is_some() {
        return Err("expected exactly one window-title substring".into());
    }

    let config = InputPulseConfig::new(
        TargetMode::Window,
        target,
        "!T!Input Pulse demo!ESC!",
        60,
        0.05,
        1,
    )?;
    let mut pulse = InputPulse::new(config)?;
    pulse.start(|_| {})?;
    Ok(pulse.wait()?)
}
