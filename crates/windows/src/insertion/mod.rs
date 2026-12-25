//! Putting recognized text into the window that was in use when the voice key went down.

mod delivery;
mod input_desktop;
mod inserter;
mod key_sequences;
#[cfg(test)]
mod recorded_windows;
mod system;
mod target_window;
mod thread;

use std::sync::Arc;

use tool_core::activity_log::ActivityLog;
use tool_core::config::InsertMode;
use tool_core::insertion::{InsertOptions, TextOutput};
use tool_core::stop_switch::StopSwitch;

use crate::clipboard::SystemClipboard;
use crate::paste_keys::PasteKeys;
use crate::system_calls::SystemCalls;
use inserter::Inserter;
use thread::InsertionThread;

/// What every insertion works with.
#[derive(Clone)]
struct Context {
    clipboard: Arc<SystemClipboard>,
    log: Arc<dyn ActivityLog>,
    mode: InsertMode,
    paste_keys: PasteKeys,
    /// Ends typing and waiting.
    stopping: StopSwitch,
}

/// Inserts texts one after another. The error is a text for the user. Wrong paste keys are one even when text is typed.
pub fn text_output(
    options: InsertOptions,
    clipboard: Arc<SystemClipboard>,
    log: Arc<dyn ActivityLog>,
) -> Result<Box<dyn TextOutput>, String> {
    let InsertOptions { mode, paste_hotkey } = options;
    let paste_keys = PasteKeys::from_name(&paste_hotkey).ok_or_else(|| {
        format!("paste_hotkey: expected shift_insert, ctrl_v or ctrl_shift_v, got {paste_hotkey:?}")
    })?;
    let context = Context { clipboard, log, mode, paste_keys, stopping: StopSwitch::new() };
    let output = InsertionThread::new(context, |context| {
        let mut inserter = Inserter::new(SystemCalls, context);
        Box::new(move |delivery| inserter.insert(delivery))
    });
    Ok(Box::new(output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorded_system::Trace;

    fn start(mode: InsertMode, paste_hotkey: &str) -> Result<Box<dyn TextOutput>, String> {
        let options = InsertOptions { mode, paste_hotkey: paste_hotkey.to_owned() };
        text_output(options, Arc::new(SystemClipboard::new()), Arc::new(Trace::default()))
    }

    #[test]
    fn wrong_paste_keys_are_an_error_in_both_modes() {
        for mode in [InsertMode::Typing, InsertMode::Clipboard] {
            assert!(start(mode, "ctrl_v").is_ok());
            let message = start(mode, "ctrl+v").err().unwrap();
            assert_eq!(
                message,
                r#"paste_hotkey: expected shift_insert, ctrl_v or ctrl_shift_v, got "ctrl+v""#
            );
        }
    }
}
