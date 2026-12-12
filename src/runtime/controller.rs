pub(super) mod dispatch;
mod runner;
pub(super) mod stop;

use super::check_platform_support;
use crate::{InputPulseConfig, InputPulseError, RunEvent, RuntimeError};
use std::any::Any;
use stop::StopToken;

fn panic_detail(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or(super::error::NON_STRING_PANIC_PAYLOAD)
}

/// An input worker that owns its configuration, thread and stop state.
///
/// Events run on the worker thread; the library writes nothing to stdout or
/// stderr.
/// Dropping the object requests a stop without joining. Call [`Self::stop`] or
/// [`Self::wait`] explicitly to confirm termination and collect runtime errors.
///
/// ```no_run
/// use input_pulse::{InputPulse, InputPulseConfig, InputPulseError, TargetMode};
///
/// let config = InputPulseConfig::new(
///     TargetMode::ScreenSession, "server", "status!ENTER!", 60, 0.05, 1,
/// )?;
/// let mut pulse = InputPulse::new(config)?;
/// pulse.start(|_| {})?;
/// // When the host wants to stop:
/// pulse.stop()?;
/// # Ok::<(), InputPulseError>(())
/// ```
pub struct InputPulse {
    config: InputPulseConfig,
    stop: StopToken,
    worker: Option<std::thread::JoinHandle<Result<(), RuntimeError>>>,
}

impl InputPulse {
    /// Validates and stores a configuration without starting a thread or
    /// checking platform prerequisites.
    pub fn new(config: InputPulseConfig) -> Result<Self, InputPulseError> {
        config.validate()?;
        Ok(Self {
            config,
            stop: StopToken::new(),
            worker: None,
        })
    }

    /// Checks platform prerequisites and starts a dedicated worker thread.
    ///
    /// Returning `Ok` confirms thread creation, not successful input delivery.
    /// `Started` reports that worker initialization has completed. Callbacks
    /// must return promptly and must not wait for the host to stop the worker.
    /// Call [`Self::stop`] or [`Self::wait`] to collect a previous worker's
    /// result before starting again, even if [`Self::is_running`] is false.
    pub fn start(
        &mut self,
        on_event: impl FnMut(RunEvent) + Send + 'static,
    ) -> Result<(), InputPulseError> {
        if self.worker.is_some() {
            return Err(RuntimeError::PreviousWorker.into());
        }
        check_platform_support(self.config.target_mode)?;
        let config = self.config.clone();
        let stop = StopToken::new();
        let worker_stop = stop.clone();
        let worker = std::thread::Builder::new()
            .name("input-pulse".into())
            .spawn(move || runner::run(config, &worker_stop, on_event))
            .map_err(|error| RuntimeError::WorkerStart(error.to_string()))?;
        self.stop = stop;
        self.worker = Some(worker);
        Ok(())
    }

    /// Reports thread liveness, not whether matching targets exist or input
    /// delivery is succeeding. Use stop or wait to retrieve an exited worker's error.
    pub fn is_running(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
    }

    /// Requests a stop and joins the worker, returning any runtime error or panic.
    ///
    /// Inter-cycle waits wake immediately. The current target's complete input,
    /// including key delays, finishes before stopping; subsequent targets are
    /// skipped. In parallel mode all started targets finish. A request racing
    /// with dispatch may allow another target to start and finish.
    /// Blocking calls and callbacks cannot be interrupted, so shutdown has no
    /// fixed time bound. Do not call this on an async executor thread.
    ///
    /// With no worker this returns `Ok(())`. After collecting the result, the
    /// object can be started again with fresh stop state.
    pub fn stop(&mut self) -> Result<(), InputPulseError> {
        self.stop.request_stop();
        self.wait()
    }

    /// Joins the worker without requesting a stop and returns its result.
    ///
    /// Normally blocks until an error occurs; intended for foreground CLI use.
    /// Errors are returned once, when the worker is collected. A panic is
    /// converted to an error. With no worker this returns `Ok(())`.
    pub fn wait(&mut self) -> Result<(), InputPulseError> {
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        worker
            .join()
            .map_err(|payload| RuntimeError::WorkerPanic(panic_detail(&*payload).to_owned()))?
            .map_err(InputPulseError::Runtime)
    }
}

impl Drop for InputPulse {
    /// Requests a stop without blocking. Call stop or wait explicitly to join
    /// the thread and retrieve its result before dropping the object.
    fn drop(&mut self) {
        self.stop.request_stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TargetMode;
    use std::{sync::mpsc, thread, time::Duration};

    fn pulse() -> InputPulse {
        InputPulse::new(
            InputPulseConfig::new(TargetMode::Window, "unused", "x", 60, 0.0, 1).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn constructor_revalidates_mutated_configuration() {
        let mut config =
            InputPulseConfig::new(TargetMode::Window, "unused", "x", 60, 0.0, 1).unwrap();
        config.command.clear();
        assert!(InputPulse::new(config).is_err());
    }

    #[test]
    fn stop_joins_worker_and_preserves_its_error() {
        let mut pulse = pulse();
        let stop = pulse.stop.clone();
        pulse.worker = Some(thread::spawn(move || {
            assert!(stop.wait_for_stop(Duration::from_secs(60)));
            Err(RuntimeError::ClipboardNul)
        }));
        assert!(pulse.is_running());
        assert!(matches!(
            pulse.start(|_| {}),
            Err(InputPulseError::Runtime(_))
        ));
        assert_eq!(
            pulse.stop().unwrap_err(),
            InputPulseError::Runtime(RuntimeError::ClipboardNul)
        );
        assert!(!pulse.is_running());
        pulse.stop().unwrap();
        pulse.wait().unwrap();
    }

    #[test]
    fn exited_worker_must_be_collected_before_starting_again() {
        let mut pulse = pulse();
        let (send, receive) = mpsc::channel();
        pulse.worker = Some(thread::spawn(move || {
            send.send(()).unwrap();
            Err(RuntimeError::ClipboardUnavailable)
        }));
        receive.recv_timeout(Duration::from_secs(2)).unwrap();
        while pulse.is_running() {
            thread::yield_now();
        }
        assert!(pulse.start(|_| {}).is_err());
        assert_eq!(
            pulse.wait().unwrap_err(),
            InputPulseError::Runtime(RuntimeError::ClipboardUnavailable)
        );
        assert!(pulse.worker.is_none());
    }

    #[test]
    fn worker_panic_is_returned_as_an_error() {
        let mut pulse = pulse();
        pulse.worker = Some(thread::spawn(|| panic!("callback failed")));
        assert_eq!(
            pulse.wait().unwrap_err().to_string(),
            "input worker panicked: callback failed"
        );
        assert!(!pulse.is_running());
        pulse.stop().unwrap();
    }

    #[test]
    fn dropping_object_requests_stop() {
        let mut pulse = pulse();
        let stop = pulse.stop.clone();
        let (send, receive) = mpsc::channel();
        pulse.worker = Some(thread::spawn(move || {
            let stopped = stop.wait_for_stop(Duration::from_secs(60));
            send.send(stopped).unwrap();
            Ok(())
        }));
        drop(pulse);
        assert!(receive.recv_timeout(Duration::from_secs(2)).unwrap());
    }
}
