use std::{
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

pub(super) struct Interrupt {
    stop_requested: Arc<AtomicBool>,
}

impl Interrupt {
    pub(super) fn install(quiet: bool) -> Result<Self, ctrlc::Error> {
        let stop_requested = Arc::new(AtomicBool::new(false));
        let handler_stop_requested = Arc::clone(&stop_requested);
        let main_thread = thread::current();
        ctrlc::set_handler(move || {
            if handler_stop_requested.swap(true, Ordering::AcqRel) {
                super::shutdown::force_exit(130);
            }
            main_thread.unpark();
            // The notice is best-effort: stderr must not block interrupt handling.
            let _ = thread::Builder::new()
                .name("interrupt-notice".into())
                .spawn(move || {
                    let status = if quiet {
                        ""
                    } else {
                        "Stopping after started targets finish. "
                    };
                    let _ = writeln!(
                        std::io::stderr(),
                        "\n{status}Press Ctrl+C again to force exit; input may be incomplete."
                    );
                });
        })?;
        Ok(Self { stop_requested })
    }

    pub(super) fn is_stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn registration_failure_is_returned() {
        ctrlc::set_handler(|| {}).unwrap();
        assert!(super::Interrupt::install(false).is_err());
    }
}
