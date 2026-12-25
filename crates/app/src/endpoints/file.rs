//! The file that lists the web addresses.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use serde_json::{Map, Value};
use tool_core::text::{is_space, quoted};
use tool_os::error_text;

/// In minutes. Other numbers are not accepted.
const INTERVALS: [u64; 3] = [3, 5, 10];
const DEFAULT_INTERVAL: Duration = Duration::from_mins(5);
/// In seconds.
const DEFAULT_TIMEOUT: f64 = 8.0;
const SHORTEST_TIMEOUT: f64 = 1.0;
/// A day. The clock of the HTTP library cannot count much further.
const LONGEST_TIMEOUT: f64 = 86_400.0;

/// A web address that has to answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Endpoint {
    pub(super) name: String,
    pub(super) url: String,
    /// Time from one check to the next.
    pub(super) interval: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct EndpointFile {
    pub(super) enabled: bool,
    /// Limit for each step of a request, not for all of it.
    pub(super) timeout: Duration,
    pub(super) endpoints: Vec<Endpoint>,
    /// Why entries are left out, one line for each.
    pub(super) warnings: Vec<String>,
}

/// Without the file nothing is checked.
pub(super) fn read(path: &Path) -> Result<EndpointFile, String> {
    match fs::read(path) {
        Ok(content) => parse(&content),
        Err(error) if error.kind() == ErrorKind::NotFound => parse(b"{}"),
        Err(error) => Err(error_text(&error)),
    }
}

fn parse(content: &[u8]) -> Result<EndpointFile, String> {
    match serde_json::from_slice(content).map_err(|error| error.to_string())? {
        Value::Object(fields) => from_fields(&fields),
        other if is_filled(&other) => Err("the file does not contain an object".to_owned()),
        _ => from_fields(&Map::new()),
    }
}

fn from_fields(fields: &Map<String, Value>) -> Result<EndpointFile, String> {
    let default_interval = interval(fields.get("default_interval_minutes"), DEFAULT_INTERVAL);
    let entries: &[Value] = match fields.get("endpoints") {
        None => &[],
        Some(Value::Array(entries)) => entries,
        Some(other) => return Err(format!("endpoints is not a list: {}", written(other))),
    };
    let mut file = EndpointFile {
        enabled: fields.get("enabled").is_some_and(is_filled),
        timeout: timeout(fields.get("request_timeout_seconds"))?,
        endpoints: Vec::new(),
        warnings: Vec::new(),
    };
    for entry in entries {
        match endpoint(entry, default_interval) {
            Ok(endpoint) => file.endpoints.extend(endpoint),
            Err(warning) => file.warnings.push(warning),
        }
    }
    Ok(file)
}

/// `None` for an entry that is switched off.
fn endpoint(entry: &Value, default_interval: Duration) -> Result<Option<Endpoint>, String> {
    let Value::Object(fields) = entry else {
        return Err(format!("ignored non-object endpoint entry: {}", written(entry)));
    };
    // Only `false` itself switches an entry off, not `0` or `null`.
    if fields.get("enabled") == Some(&Value::Bool(false)) {
        return Ok(None);
    }
    let url = fields.get("url").map(trimmed).unwrap_or_default();
    if url.is_empty() {
        return Err(format!("ignored endpoint without url: {}", written(entry)));
    }
    let scheme = url.to_ascii_lowercase();
    if !scheme.starts_with("http://") && !scheme.starts_with("https://") {
        return Err(format!("ignored endpoint with unsupported url: {url}"));
    }
    let name = fields.get("name").filter(|name| is_filled(name)).map_or_else(|| url.clone(), trimmed);
    let interval = interval(fields.get("interval_minutes"), default_interval);
    Ok(Some(Endpoint { name, url, interval }))
}

/// A value that does not mean one of the possible intervals is not an error.
fn interval(value: Option<&Value>, default: Duration) -> Duration {
    let minutes = match value {
        // Without the fraction.
        Some(Value::Number(number)) => number.as_f64().map(|minutes| minutes as u64),
        Some(Value::String(text)) => bare_number(text).parse().ok(),
        _ => None,
    };
    minutes.filter(|minutes| INTERVALS.contains(minutes)).map_or(default, Duration::from_mins)
}

fn timeout(value: Option<&Value>) -> Result<Duration, String> {
    let seconds = match value {
        None => Some(DEFAULT_TIMEOUT),
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => bare_number(text).parse().ok(),
        Some(_) => None,
    };
    let Some(seconds) = seconds else {
        let value = value.map(written).unwrap_or_default();
        return Err(format!("request_timeout_seconds is not a number: {value}"));
    };
    // `"nan"` is read as a number, and `clamp` would keep it.
    let seconds = if seconds.is_nan() { SHORTEST_TIMEOUT } else { seconds };
    Ok(Duration::from_secs_f64(seconds.clamp(SHORTEST_TIMEOUT, LONGEST_TIMEOUT)))
}

/// A number in quotes may have spaces around it and underscores between its digits.
fn bare_number(text: &str) -> String {
    text.trim_matches(is_space).replace('_', "")
}

/// Everything counts as `true` except `false`, `null`, zero and what is empty.
fn is_filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

/// The text without spaces around it. Other values are written out.
fn trimmed(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| written(value), str::to_owned);
    text.trim_matches(is_space).to_owned()
}

/// A value as it stands in the lines of `activity.log`, for example `{'name': 'A', 'url': None}`.
fn written(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => quoted(text),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(written).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(fields) => {
            let fields = fields.iter().map(|(name, value)| format!("{}: {}", quoted(name), written(value)));
            format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
        }
    }
}

#[cfg(test)]
impl Endpoint {
    /// An endpoint of a recorded case.
    pub(super) fn recorded(fields: &Value) -> Self {
        Self {
            name: fields["name"].as_str().unwrap().to_owned(),
            url: fields["url"].as_str().unwrap().to_owned(),
            interval: Duration::from_mins(fields["interval_minutes"].as_u64().unwrap()),
        }
    }
}

#[cfg(test)]
mod tests {
    use tool_fixtures::load;

    use super::*;

    const CRATE_FOLDER: &str = env!("CARGO_MANIFEST_DIR");

    /// Files that mean something else than before.
    const CHANGED_FILES: &[(usize, &str)] = &[
        (35, NOT_JSON),
        (50, "`true` is not a number of seconds"),
        (51, "the same for `false`"),
        (54, NOT_JSON),
        (55, NOT_JSON),
        (56, NOT_JSON),
        (58, "an endless timeout ends after a day"),
        (102, ONLY_ASCII_DIGITS),
        (103, ONLY_ASCII_DIGITS),
        (114, NOT_JSON),
        (115, NOT_JSON),
        (126, ONLY_A_LIST),
        (127, ONLY_A_LIST),
        (128, ONLY_A_LIST),
        (169, NOT_JSON),
    ];
    const NOT_JSON: &str = "`NaN` and `Infinity` do not exist in JSON";
    const ONLY_ASCII_DIGITS: &str = "digits of other scripts are not numbers";
    const ONLY_A_LIST: &str = "`endpoints` has to be a list. Letters and field names are not endpoints";

    #[test]
    fn recorded_files_mean_the_same() {
        for case in load(CRATE_FOLDER, "endpoint_load_config") {
            let file = match (case.input["text"].as_str(), case.input["hex"].as_str()) {
                (Some(text), _) => parse(text.as_bytes()),
                (None, Some(hexadecimal)) => parse(&bytes(hexadecimal)),
                (None, None) => read(Path::new("no such folder/endpoints.json")),
            };
            let change = CHANGED_FILES.iter().find(|(index, _)| *index == case.index);
            let as_before = is_as_recorded(&file, &case.output);
            assert_eq!(as_before, change.is_none(), "case {}: {file:?}, {change:?}", case.index);
        }
    }

    fn bytes(hexadecimal: &str) -> Vec<u8> {
        let digits = hexadecimal.as_bytes().chunks(2).map(|pair| str::from_utf8(pair).unwrap());
        digits.map(|pair| u8::from_str_radix(pair, 16).unwrap()).collect()
    }

    fn is_as_recorded(file: &Result<EndpointFile, String>, output: &Value) -> bool {
        let Ok(file) = file else { return output["ok"] == false };
        let warning = |line: &Value| {
            assert_eq!(line["level"], "WARNING");
            line["message"].as_str().unwrap().replace("ENDPOINTS    | ", "")
        };
        output["ok"] == true
            && output["enabled"] == file.enabled
            && output["timeout_seconds"] == file.timeout.as_secs_f64()
            && list(&output["endpoints"], Endpoint::recorded) == file.endpoints
            && list(&output["log"], warning) == file.warnings
    }

    fn list<T>(values: &Value, read: impl Fn(&Value) -> T) -> Vec<T> {
        values.as_array().unwrap().iter().map(read).collect()
    }

    #[test]
    fn recorded_intervals_are_the_same() {
        /// The fallback of these cases is not 3, so the digit decides.
        const ARABIC_THREE: [usize; 2] = [52, 83];
        /// `NaN`, `Infinity` and `1e400`. The whole file is refused because of them.
        const NOT_JSON: [usize; 9] = [27, 28, 29, 58, 59, 60, 89, 90, 91];
        for case in load(CRATE_FOLDER, "endpoint_valid_interval") {
            let default = Duration::from_mins(case.input["fallback"].as_u64().unwrap());
            let value = match case.input["json"].as_str().map(serde_json::from_str) {
                None => None,
                Some(Ok(value)) => Some(value),
                Some(Err(error)) => {
                    assert!(NOT_JSON.contains(&case.index), "case {}: {error}", case.index);
                    continue;
                }
            };
            let expected = case.output["interval"].as_u64().map(Duration::from_mins);
            let as_before = Some(interval(value.as_ref(), default)) == expected;
            assert_eq!(as_before, !ARABIC_THREE.contains(&case.index), "case {}", case.index);
        }
    }

    #[test]
    fn recorded_values_are_written_the_same_way() {
        /// Numbers that nobody writes into this file. They are still readable.
        const OTHER_NOTATION: [usize; 4] = [5, 17, 18, 19];
        for case in load(CRATE_FOLDER, "python_repr_values") {
            let Ok(value) = serde_json::from_str::<Value>(case.input["json"].as_str().unwrap()) else {
                assert!((23..=25).contains(&case.index), "case {} is JSON", case.index);
                continue;
            };
            let as_before = written(&value) == case.output["repr"];
            assert_eq!(as_before, !OTHER_NOTATION.contains(&case.index), "case {}: {value}", case.index);
        }
    }

    #[test]
    fn a_folder_instead_of_the_file_is_an_error() {
        assert!(read(Path::new(CRATE_FOLDER)).is_err());
    }
}
