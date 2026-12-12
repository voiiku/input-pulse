#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, target_os = "windows"))]
mod windows;

#[derive(Debug, Clone)]
pub(crate) struct WindowInfo {
    pub handle: usize,
    pub title: String,
}

#[cfg(target_os = "linux")]
pub(crate) use linux::{find_windows, send_input};
#[cfg(target_os = "macos")]
pub(crate) use macos::{find_windows, send_input};
#[cfg(target_os = "windows")]
pub(crate) use windows::{find_windows, send_input};

#[cfg(target_os = "linux")]
fn x11_error(error: impl std::fmt::Display) -> crate::RuntimeError {
    crate::RuntimeError::X11Operation(error.to_string())
}

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
fn dispatch_actions(
    actions: &[super::input::actions::InputAction],
    delay: std::time::Duration,
    mut send_character: impl FnMut(char) -> Result<(), crate::RuntimeError>,
    mut send_key: impl FnMut(
        super::input::actions::Key,
        &[super::input::actions::Modifier],
    ) -> Result<(), crate::RuntimeError>,
) -> Result<(), crate::RuntimeError> {
    use super::input::actions::InputAction;

    for action in actions {
        match action {
            InputAction::Text(text) => {
                for character in text.chars() {
                    send_character(character)?;
                    std::thread::sleep(delay);
                }
            }
            InputAction::Key(key) => {
                send_key(*key, &[])?;
                std::thread::sleep(delay);
            }
            InputAction::Chord { key, modifiers } => {
                send_key(*key, modifiers)?;
                std::thread::sleep(delay);
            }
            InputAction::Paste(_) => {
                return Err(crate::RuntimeError::ClipboardUnresolved);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        super::input::actions::{InputAction, Key, Modifier},
        dispatch_actions,
    };
    use std::{
        cell::RefCell,
        time::{Duration, Instant},
    };

    #[test]
    fn dispatches_text_and_keys_in_order_and_stops_on_error() {
        let actions = [
            InputAction::Text("A你".into()),
            InputAction::Chord {
                key: Key::Character('v'),
                modifiers: vec![Modifier::Control],
            },
            InputAction::Key(Key::Enter),
        ];
        let sent = RefCell::new(Vec::new());
        dispatch_actions(
            &actions,
            Duration::ZERO,
            |character| {
                sent.borrow_mut().push(format!("text:{character}"));
                Ok(())
            },
            |key, modifiers| {
                sent.borrow_mut().push(format!("{key:?}:{modifiers:?}"));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            sent.into_inner(),
            ["text:A", "text:你", "Character('v'):[Control]", "Enter:[]"]
        );

        let calls = RefCell::new(0);
        let error = dispatch_actions(
            &actions,
            Duration::ZERO,
            |_| {
                *calls.borrow_mut() += 1;
                Err(crate::RuntimeError::ClipboardNul)
            },
            |_, _| {
                *calls.borrow_mut() += 1;
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(error, crate::RuntimeError::ClipboardNul);
        assert_eq!(calls.into_inner(), 1);
        assert!(
            dispatch_actions(
                &[InputAction::Paste(
                    super::super::input::actions::PasteMode::EachCycle
                )],
                Duration::ZERO,
                |_| Ok(()),
                |_, _| Ok(())
            )
            .is_err()
        );
    }

    #[test]
    fn waits_after_each_character_and_key() {
        let actions = [InputAction::Text("ab".into()), InputAction::Key(Key::Enter)];
        let start = Instant::now();
        dispatch_actions(
            &actions,
            Duration::from_millis(10),
            |_| Ok(()),
            |_, _| Ok(()),
        )
        .unwrap();
        assert!(start.elapsed() >= Duration::from_millis(30));
    }
}
