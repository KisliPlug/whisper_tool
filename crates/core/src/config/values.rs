//! What the keys may contain.

use std::path::PathBuf;
use std::time::Duration;

use super::settings::InsertMode;
use super::yaml::Node;
use crate::device_reference::DeviceReference;
use crate::paths::expand_user;
use crate::speech::LanguageRequest;

/// One kind of value.
pub(super) struct Kind<T> {
    /// Completes the sentence "expected ...".
    pub(super) expected: &'static str,
    /// `Err` contains the part that does not fit.
    pub(super) read: fn(&Node) -> Result<T, &Node>,
}

pub(super) const TEXT: Kind<String> = Kind { expected: "text in quotes", read: text };
pub(super) const PATH: Kind<PathBuf> = Kind { expected: "a path in quotes", read: path };
pub(super) const SWITCH: Kind<bool> = Kind { expected: "true or false", read: switch };
pub(super) const COUNT: Kind<u32> = Kind { expected: "a whole number above 0", read: count };
pub(super) const SECONDS: Kind<f64> = Kind { expected: "a number of seconds", read: number };
pub(super) const MILLISECONDS: Kind<Duration> =
    Kind { expected: "a number of milliseconds", read: milliseconds };
pub(super) const FRAME_RATE: Kind<f64> =
    Kind { expected: "a number of pictures per second above 0", read: positive_number };
pub(super) const SAMPLE_RATE_OF_DEVICE: Kind<Option<u32>> =
    Kind { expected: "auto or a number of samples per second", read: sample_rate_of_device };
pub(super) const DEVICE: Kind<DeviceReference> =
    Kind { expected: "a device name in quotes, a device number or null", read: device };
pub(super) const LANGUAGE: Kind<Option<String>> =
    Kind { expected: "a language code in quotes or auto", read: language };
pub(super) const COMMAND_LANGUAGE: Kind<LanguageRequest> =
    Kind { expected: "a language code in quotes, auto or null", read: command_language };
pub(super) const LANGUAGES: Kind<Vec<String>> =
    Kind { expected: "a list of language codes in quotes", read: languages };
pub(super) const INSERT_MODE: Kind<InsertMode> = Kind { expected: "typing or clipboard", read: insert_mode };

fn text(node: &Node) -> Result<String, &Node> {
    match node {
        Node::Text(text) => Ok(text.clone()),
        _ => Err(node),
    }
}

fn path(node: &Node) -> Result<PathBuf, &Node> {
    text(node).map(|path| expand_user(&path))
}

fn switch(node: &Node) -> Result<bool, &Node> {
    match node {
        Node::Switch { on, .. } => Ok(*on),
        _ => Err(node),
    }
}

/// Neither endless nor undefined.
fn number(node: &Node) -> Result<f64, &Node> {
    match node {
        Node::Number { value, .. } if value.is_finite() => Ok(*value),
        _ => Err(node),
    }
}

fn positive_number(node: &Node) -> Result<f64, &Node> {
    let value = number(node)?;
    if value > 0.0 { Ok(value) } else { Err(node) }
}

fn count(node: &Node) -> Result<u32, &Node> {
    let value = number(node)?;
    if value.fract() == 0.0 { positive_whole_part(value).ok_or(node) } else { Err(node) }
}

fn positive_whole_part(value: f64) -> Option<u32> {
    // Inside this range the conversion only drops the fraction. An undefined number is outside.
    (1.0..=f64::from(u32::MAX)).contains(&value).then_some(value as u32)
}

fn milliseconds(node: &Node) -> Result<Duration, &Node> {
    // The conversion turns negative numbers into 0 and huge ones into the longest time.
    number(node).map(|value| Duration::from_millis(value as u64))
}

/// Numbers may stand in quotes. A fraction is dropped.
fn sample_rate_of_device(node: &Node) -> Result<Option<u32>, &Node> {
    let rate = match node {
        Node::Null => return Ok(None),
        Node::Text(text) => match text.trim().to_lowercase().as_str() {
            "" | "auto" | "default" => return Ok(None),
            rate => rate.replace('_', "").parse::<f64>().map_err(|_| node)?,
        },
        _ => number(node)?,
    };
    positive_whole_part(rate).map(Some).ok_or(node)
}

fn device(node: &Node) -> Result<DeviceReference, &Node> {
    match node {
        Node::Null => Ok(DeviceReference::SystemDefault),
        Node::Text(text) => Ok(DeviceReference::parse(text)),
        Node::Number { value, .. } if value.fract() == 0.0 => Ok(DeviceReference::Index(*value as i64)),
        _ => Err(node),
    }
}

fn command_language(node: &Node) -> Result<LanguageRequest, &Node> {
    match node {
        Node::Null => Ok(LanguageRequest::Configured),
        Node::Text(setting) => Ok(LanguageRequest::parse(setting)),
        _ => Err(node),
    }
}

fn language(node: &Node) -> Result<Option<String>, &Node> {
    command_language(node).map(LanguageRequest::into_code)
}

/// A single language may stand without a list.
fn languages(node: &Node) -> Result<Vec<String>, &Node> {
    let codes = match node {
        Node::List(items) => items.iter().map(language).collect::<Result<Vec<_>, _>>()?,
        single => vec![language(single)?],
    };
    Ok(codes.into_iter().flatten().collect())
}

fn insert_mode(node: &Node) -> Result<InsertMode, &Node> {
    match node {
        Node::Text(mode) if mode == "typing" => Ok(InsertMode::Typing),
        Node::Text(mode) if mode == "clipboard" => Ok(InsertMode::Clipboard),
        _ => Err(node),
    }
}
