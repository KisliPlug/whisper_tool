//! Popups that report the outcome of an action.

use std::time::Duration;

/// How long a popup of this program stays when it asks for no other time.
pub const USUAL_LIFETIME: Duration = Duration::from_millis(4200);

/// Text of one popup. An empty string counts as absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    pub title: String,
    pub message: String,
    pub succeeded: bool,
    /// What the subject is, for example `File`.
    pub subject_label: Option<String>,
    pub subject: Option<String>,
    pub detail: Option<String>,
    /// `None` means [`USUAL_LIFETIME`], or what is usual on the desktop.
    pub lifetime: Option<Duration>,
}

impl Notification {
    pub fn success(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self { title: title.into(), message: message.into(), succeeded: true, ..Self::default() }
    }

    pub fn failure(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self { succeeded: false, ..Self::success(title, message) }
    }

    #[must_use]
    pub fn with_subject(self, label: impl Into<String>, subject: impl Into<String>) -> Self {
        Self { subject_label: Some(label.into()), subject: Some(subject.into()), ..self }
    }

    #[must_use]
    pub fn with_detail(self, detail: impl Into<String>) -> Self {
        Self { detail: Some(detail.into()), ..self }
    }

    #[must_use]
    pub fn with_lifetime(self, lifetime: Duration) -> Self {
        Self { lifetime: Some(lifetime), ..self }
    }

    /// `File: C:\records\a.png`, or the bare subject without a label.
    pub fn subject_line(&self) -> Option<String> {
        let subject = present(&self.subject)?;
        Some(match present(&self.subject_label) {
            Some(label) => format!("{label}: {subject}"),
            None => subject.to_owned(),
        })
    }
}

fn present(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

/// Shows popups without making the caller wait.
pub trait Notifier: Send + Sync {
    fn show(&self, notification: Notification);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_line_needs_a_subject() {
        let saved = Notification::success("Saved", "");
        assert_eq!(saved.subject_line(), None);
        assert_eq!(saved.clone().with_subject("File", "").subject_line(), None);
        assert_eq!(saved.clone().with_subject("", "a.png").subject_line().as_deref(), Some("a.png"));
        assert_eq!(saved.with_subject("File", "a.png").subject_line().as_deref(), Some("File: a.png"));
    }
}
