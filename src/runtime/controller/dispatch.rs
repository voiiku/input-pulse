use super::{panic_detail, stop::StopToken};
use crate::runtime::{
    input::{
        actions::{self, InputAction, PasteMode},
        clipboard,
    },
    screen::{self, ScreenSessionInfo},
    window::{self, WindowInfo},
};
use crate::{InvalidArgumentError, RunEvent, RuntimeError};
use std::time::Duration;
use std::{panic::AssertUnwindSafe, sync::mpsc, thread};

pub fn send_to_windows(
    windows: &[WindowInfo],
    actions: &[InputAction],
    input_delay: Duration,
    max_concurrent_targets: usize,
    stop: &StopToken,
    on_event: &mut impl FnMut(RunEvent),
) -> Result<(), RuntimeError> {
    with_cycle_actions(actions, stop, |actions| {
        let targets = windows.iter().map(|window| (window.title.as_str(), window));
        dispatch_targets(targets, max_concurrent_targets, stop, on_event, |window| {
            window::send_input(window, actions, input_delay)
        })
    })
}

pub fn send_to_screen_sessions(
    sessions: &[ScreenSessionInfo],
    actions: &[InputAction],
    input_delay: Duration,
    max_concurrent_targets: usize,
    stop: &StopToken,
    on_event: &mut impl FnMut(RunEvent),
) -> Result<(), RuntimeError> {
    with_cycle_actions(actions, stop, |actions| {
        let input = screen::render_terminal_input(actions, input_delay)?;
        let targets = sessions
            .iter()
            .map(|session| (session.name.as_str(), session));
        dispatch_targets(targets, max_concurrent_targets, stop, on_event, |session| {
            screen::send_input(session, &input, input_delay)
        })
    })
}

fn dispatch_targets<'a, T: Sync + 'a>(
    targets: impl IntoIterator<Item = (&'a str, &'a T)>,
    max_concurrent_targets: usize,
    stop: &StopToken,
    on_event: &mut impl FnMut(RunEvent),
    send: impl Fn(&T) -> Result<(), RuntimeError> + Sync,
) -> Result<(), RuntimeError> {
    if max_concurrent_targets == 1 {
        send_to_targets(targets, stop, on_event, send)
    } else {
        send_to_targets_parallel(targets, max_concurrent_targets, stop, on_event, send)
    }
}

fn send_to_targets_parallel<'a, T: Sync + 'a>(
    targets: impl IntoIterator<Item = (&'a str, &'a T)>,
    max_concurrent_targets: usize,
    stop: &StopToken,
    on_event: &mut impl FnMut(RunEvent),
    send: impl Fn(&T) -> Result<(), RuntimeError> + Sync,
) -> Result<(), RuntimeError> {
    if max_concurrent_targets == 0 {
        return Err(InvalidArgumentError::InvalidConcurrency.into());
    }
    let mut targets = targets.into_iter().enumerate();
    let mut failures = Vec::new();
    let mut active = 0;
    let mut spawn_failed = false;
    let (completed_tx, completed_rx) = mpsc::channel();

    thread::scope(|scope| {
        loop {
            while active < max_concurrent_targets && !spawn_failed && !stop.is_stop_requested() {
                let Some((index, (name, target))) = targets.next() else {
                    break;
                };
                let completed_tx = completed_tx.clone();
                let send = &send;
                match thread::Builder::new().spawn_scoped(scope, move || {
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| send(target)))
                        .unwrap_or_else(|payload| {
                            Err(RuntimeError::WorkerPanic(
                                panic_detail(&*payload).to_owned(),
                            ))
                        });
                    // The receiver can be gone only if the event callback panicked.
                    let _ = completed_tx.send((index, name, result));
                }) {
                    Ok(_) => {
                        active += 1;
                        on_event(RunEvent::ParallelTargetStarted {
                            index,
                            name: name.to_owned(),
                        });
                    }
                    Err(error) => {
                        let error = RuntimeError::WorkerStart(error.to_string());
                        on_event(RunEvent::ParallelTargetFailed {
                            index,
                            name: name.to_owned(),
                            error: error.to_string(),
                        });
                        failures.push((index, name.to_owned(), error));
                        spawn_failed = true;
                    }
                }
            }
            if active == 0 {
                break;
            }
            let (index, name, result) = completed_rx
                .recv()
                .expect("active input workers always report completion");
            active -= 1;
            match result {
                Ok(()) => on_event(RunEvent::ParallelTargetComplete {
                    index,
                    name: name.to_owned(),
                }),
                Err(error) => {
                    on_event(RunEvent::ParallelTargetFailed {
                        index,
                        name: name.to_owned(),
                        error: error.to_string(),
                    });
                    failures.push((index, name.to_owned(), error));
                }
            }
        }
    });

    failures.sort_by_key(|(index, _, _)| *index);
    if failures.is_empty() {
        Ok(())
    } else {
        Err(RuntimeError::TargetFailures(
            failures
                .into_iter()
                .map(|(_, name, error)| (name, error))
                .collect(),
        ))
    }
}

fn with_cycle_actions(
    actions: &[InputAction],
    stop: &StopToken,
    dispatch: impl FnOnce(&[InputAction]) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    if stop.is_stop_requested() {
        return Ok(());
    }
    let actions = actions::resolve_paste(actions, PasteMode::EachCycle, clipboard::read_text)?;
    dispatch(&actions)
}

fn send_to_targets<'a, T: 'a>(
    targets: impl IntoIterator<Item = (&'a str, &'a T)>,
    stop: &StopToken,
    on_event: &mut impl FnMut(RunEvent),
    mut send: impl FnMut(&T) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    let mut failures = Vec::new();
    for (name, target) in targets {
        if stop.is_stop_requested() {
            break;
        }
        on_event(RunEvent::Target {
            name: name.to_owned(),
        });
        if stop.is_stop_requested() {
            break;
        }
        on_event(RunEvent::CommandStarted);
        if stop.is_stop_requested() {
            break;
        }
        if let Err(error) = send(target) {
            failures.push((name.to_owned(), error));
        } else {
            on_event(RunEvent::CommandComplete);
        }
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(RuntimeError::TargetFailures(failures))
    }
}

#[cfg(test)]
mod tests {
    use super::StopToken;
    use super::{
        RunEvent, RuntimeError, dispatch_targets, send_to_targets, send_to_targets_parallel,
    };
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    #[test]
    fn dispatch_selects_the_event_stream_for_each_concurrency_mode() {
        for limit in [1, 2] {
            let mut events = Vec::new();
            dispatch_targets(
                [("target", &())],
                limit,
                &StopToken::new(),
                &mut |event| events.push(event),
                |_| Ok(()),
            )
            .unwrap();
            if limit == 1 {
                assert!(events.contains(&RunEvent::CommandComplete));
            } else {
                assert!(events.iter().any(|event| matches!(
                    event,
                    RunEvent::ParallelTargetComplete { index: 0, .. }
                )));
            }
        }
    }

    #[test]
    fn stop_during_delivery_skips_remaining_targets() {
        let stop = StopToken::new();
        let mut events = Vec::new();
        let mut sent = Vec::new();
        send_to_targets(
            [("one", &1), ("two", &2)],
            &stop,
            &mut |event| events.push(event),
            |target| {
                sent.push(*target);
                stop.request_stop();
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(sent, [1]);
        assert_eq!(
            events,
            [
                RunEvent::Target { name: "one".into() },
                RunEvent::CommandStarted,
                RunEvent::CommandComplete,
            ]
        );
    }

    #[test]
    fn stop_does_not_hide_delivery_errors() {
        let stop = StopToken::new();
        let error = send_to_targets([("one", &()), ("two", &())], &stop, &mut |_| {}, |_| {
            stop.request_stop();
            Err(RuntimeError::ClipboardNul)
        })
        .unwrap_err();
        assert_eq!(
            error,
            RuntimeError::TargetFailures(vec![("one".into(), RuntimeError::ClipboardNul)])
        );
    }

    #[test]
    fn stop_before_dispatch_or_from_callback_sends_nothing() {
        for boundary in 0..=2 {
            let stop = StopToken::new();
            if boundary == 0 {
                stop.request_stop();
            }
            let mut events = Vec::new();
            send_to_targets(
                [("one", &())],
                &stop,
                &mut |event| {
                    events.push(event);
                    if events.len() == boundary {
                        stop.request_stop();
                    }
                },
                |_| panic!("input must not be sent after a stop"),
            )
            .unwrap();
            assert_eq!(events.len(), boundary);
        }
    }

    #[test]
    fn reports_each_target_and_keeps_failures_visible() {
        let targets = [("one", false), ("two", true), ("three", false)];
        let mut events = Vec::new();
        let error = send_to_targets(
            targets.iter().map(|(name, fail)| (*name, fail)),
            &StopToken::new(),
            &mut |event| events.push(event),
            |fail| {
                if *fail {
                    Err(RuntimeError::ClipboardNul)
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            RuntimeError::TargetFailures(vec![("two".into(), RuntimeError::ClipboardNul)])
        );
        assert_eq!(
            events,
            vec![
                RunEvent::Target { name: "one".into() },
                RunEvent::CommandStarted,
                RunEvent::CommandComplete,
                RunEvent::Target { name: "two".into() },
                RunEvent::CommandStarted,
                RunEvent::Target {
                    name: "three".into()
                },
                RunEvent::CommandStarted,
                RunEvent::CommandComplete,
            ]
        );
    }

    #[test]
    fn parallel_dispatch_overlaps_targets_and_respects_the_limit() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_txs, release_rxs): (Vec<_>, Vec<_>) = (0..3)
            .map(|_| {
                let (tx, rx) = mpsc::channel();
                (tx, Mutex::new(rx))
            })
            .unzip();
        let worker = std::thread::spawn(move || {
            let targets = [0, 1, 2];
            let mut events = Vec::new();
            send_to_targets_parallel(
                targets.iter().map(|target| ("same title", target)),
                2,
                &StopToken::new(),
                &mut |event| events.push(event),
                |target| {
                    started_tx.send(*target).unwrap();
                    release_rxs[*target]
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .expect("target release");
                    Ok(())
                },
            )
            .unwrap();
            events
        });
        let first = started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let second = started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(first, second);
        assert!(matches!(
            started_rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        release_txs[first].send(()).unwrap();
        let third = started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(third, first);
        assert_ne!(third, second);
        release_txs[second].send(()).unwrap();
        release_txs[third].send(()).unwrap();
        let events = worker.join().unwrap();
        for index in 0..3 {
            let start = events
                .iter()
                .position(|event| {
                    matches!(
                        event, RunEvent::ParallelTargetStarted { index: event_index, name }
                        if *event_index == index && name == "same title"
                    )
                })
                .unwrap();
            let complete = events
                .iter()
                .position(|event| {
                    matches!(
                        event, RunEvent::ParallelTargetComplete { index: event_index, name }
                        if *event_index == index && name == "same title"
                    )
                })
                .unwrap();
            assert!(start < complete);
        }
    }

    #[test]
    fn parallel_stop_finishes_started_targets_and_skips_queued_targets() {
        let stop = StopToken::new();
        let (release_txs, release_rxs): (Vec<_>, Vec<_>) = (0..2)
            .map(|_| {
                let (tx, rx) = mpsc::channel();
                (tx, Mutex::new(rx))
            })
            .unzip();
        let mut events = Vec::new();
        send_to_targets_parallel(
            [("one", &1), ("two", &2), ("three", &3)],
            2,
            &stop,
            &mut |event| {
                if matches!(event, RunEvent::ParallelTargetStarted { index: 1, .. }) {
                    stop.request_stop();
                    for release in &release_txs {
                        release.send(()).unwrap();
                    }
                }
                events.push(event);
            },
            |target| {
                release_rxs[*target as usize - 1]
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(2))
                    .expect("target release");
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, RunEvent::ParallelTargetComplete { .. }))
                .count(),
            2
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, RunEvent::ParallelTargetStarted { index: 2, .. }))
        );
    }

    #[test]
    fn parallel_stop_preserves_failure_from_started_target() {
        let stop = StopToken::new();
        let mut events = Vec::new();
        let error = send_to_targets_parallel(
            [("one", &()), ("two", &())],
            2,
            &stop,
            &mut |event| {
                if matches!(event, RunEvent::ParallelTargetStarted { .. }) {
                    stop.request_stop();
                }
                events.push(event);
            },
            |_| Err(RuntimeError::ClipboardNul),
        )
        .unwrap_err();
        assert_eq!(
            error,
            RuntimeError::TargetFailures(vec![("one".into(), RuntimeError::ClipboardNul)])
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, RunEvent::ParallelTargetFailed { index: 0, .. }))
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, RunEvent::ParallelTargetStarted { index: 1, .. }))
        );
    }

    #[test]
    fn parallel_failures_are_reported_and_do_not_skip_queued_targets() {
        let targets = [("one", true), ("two", false), ("three", true)];
        let mut events = Vec::new();
        let error = send_to_targets_parallel(
            targets.iter().map(|(name, fail)| (*name, fail)),
            2,
            &StopToken::new(),
            &mut |event| events.push(event),
            |fail| {
                if *fail {
                    Err(RuntimeError::ClipboardNul)
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            RuntimeError::TargetFailures(vec![
                ("one".into(), RuntimeError::ClipboardNul),
                ("three".into(), RuntimeError::ClipboardNul),
            ])
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, RunEvent::ParallelTargetFailed { .. }))
                .count(),
            2
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, RunEvent::ParallelTargetComplete { index: 1, .. }))
        );
    }

    #[test]
    fn parallel_worker_panic_is_reported_without_losing_other_results() {
        let mut events = Vec::new();
        let error = send_to_targets_parallel(
            [("panic", &true), ("ok", &false)],
            2,
            &StopToken::new(),
            &mut |event| events.push(event),
            |should_panic| {
                assert!(!*should_panic, "delivery panic");
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "panic: input worker panicked: delivery panic"
        );
        assert!(events.iter().any(|event| matches!(
            event,
            RunEvent::ParallelTargetFailed { index: 0, error, .. }
                if error.contains("delivery panic")
        )));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, RunEvent::ParallelTargetComplete { index: 1, .. }))
        );
    }
}
