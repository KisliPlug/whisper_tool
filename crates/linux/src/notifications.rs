//! Popups through `notify-send`.

use std::sync::Arc;
use std::time::Duration;

use tool_core::activity_log::ActivityLog;
use tool_core::notification::{Notification, Notifier};
use tool_os::command::{CommandRunner, SystemCommands};
use tool_os::error_text;
use tool_os::worker::Worker;

use crate::tool_call::ToolCall;

const NOTIFY_SEND: &str = "notify-send";
const SEND_LIMIT: Duration = Duration::from_secs(2);
const USUAL_LIFETIME: Duration = Duration::from_secs(2);
/// How long the end of the program waits for popups that have not been sent yet.
const PATIENCE_AT_EXIT: Duration = Duration::from_millis(500);

pub fn notifier(log: Arc<dyn ActivityLog>) -> Box<dyn Notifier> {
    Box::new(DesktopNotifier::new(Arc::new(SystemCommands), log))
}

/// Sends popups to the notification service of the desktop, on a thread of its own.
pub struct DesktopNotifier {
    /// `None` when the tool is not installed. Then the log is the only place that tells what happens.
    worker: Option<Worker<Notification>>,
}

impl DesktopNotifier {
    pub fn new(commands: Arc<dyn CommandRunner>, log: Arc<dyn ActivityLog>) -> Self {
        if !commands.is_available(NOTIFY_SEND) {
            return Self { worker: None };
        }
        let start_log = Arc::clone(&log);
        let worker = Worker::start("notifications", PATIENCE_AT_EXIT, move |popup: Notification| {
            if let Err(reason) = send(&*commands, &popup) {
                log.warning(&format!("{NOTIFY_SEND} failed: {reason}"));
            }
        });
        if let Err(error) = &worker {
            start_log.warning(&format!("{NOTIFY_SEND} failed: {}", error_text(error)));
        }
        Self { worker: worker.ok() }
    }
}

impl Notifier for DesktopNotifier {
    fn show(&self, notification: Notification) {
        if let Some(worker) = &self.worker {
            worker.hand_over(notification);
        }
    }
}

fn send(commands: &dyn CommandRunner, popup: &Notification) -> Result<(), String> {
    let lifetime = popup.lifetime.filter(|lifetime| lifetime.as_millis() > 0);
    let lifetime = lifetime.unwrap_or(USUAL_LIFETIME).as_millis().to_string();
    let body = without_markup(&body_lines(popup));
    // Popups with the urgency `critical` stay until they are clicked away, so failures are `normal` too.
    // After `--` a text that starts with a dash is no option.
    let arguments =
        ["-a", "Whisper Screen Tools", "-u", "normal", "-t", &lifetime, "--", &popup.title, &body];
    ToolCall { program: NOTIFY_SEND, arguments: &arguments, timeout: SEND_LIMIT }.perform(commands)
}

fn body_lines(popup: &Notification) -> String {
    let lines = [popup.subject_line(), popup.detail.clone(), Some(popup.message.clone())];
    lines.into_iter().flatten().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

/// In the body the tool replaces sequences such as `\n`, and the service understands `<b>` and `&amp;`.
/// The title is shown as it is.
fn without_markup(body: &str) -> String {
    body.replace('\\', r"\\").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
