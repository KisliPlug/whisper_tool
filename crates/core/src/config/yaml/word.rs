//! What an unquoted word means in YAML 1.1.

use std::sync::LazyLock;

use regex::Regex;

use super::Node;

/// Numbers in the notations of YAML 1.1, among them octal ones with a leading zero and `1:30` for 90.
///
/// Not a number, although it looks like one: `08`, `0o10`, `1e3` (without point and sign) and `-.5`.
const NUMBER: &str = r"(?x)
    ^[-+]?(?:
        0b(?<binary>[01_]+)
      | 0x(?<hexadecimal>[0-9a-fA-F_]+)
      | 0(?<octal>[0-7_]+)
      | (?<decimal>
            0
          | [1-9][0-9_]*(?::[0-5]?[0-9])*
          | [0-9][0-9_]*\.[0-9_]*(?:[eE][-+][0-9]+)?
          | [0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*
        )
      | \.(?<infinite>inf|Inf|INF)
    )$
    | ^(?<fraction>\.[0-9][0-9_]*(?:[eE][-+][0-9]+)?)$
    | ^(?<undefined>\.(?:nan|NaN|NAN))$";

/// Dates stay text, because no setting is one.
pub(super) fn meaning(word: &str) -> Node {
    let written = word.to_owned();
    match word {
        "" | "~" | "null" | "Null" | "NULL" => Node::Null,
        "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON" => {
            Node::Switch { on: true, written }
        }
        "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => {
            Node::Switch { on: false, written }
        }
        _ => match number(word) {
            Some(value) => Node::Number { value, written },
            None => Node::Text(written),
        },
    }
}

fn number(word: &str) -> Option<f64> {
    static NOTATIONS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(NUMBER).expect("the pattern is constant"));
    let notation = NOTATIONS.captures(word)?;
    let part = |name| notation.name(name).map(|part| part.as_str());
    let value = if let Some(digits) = part("binary") {
        whole(digits, 2)
    } else if let Some(digits) = part("octal") {
        whole(digits, 8)
    } else if let Some(digits) = part("hexadecimal") {
        whole(digits, 16)
    } else if let Some(digits) = part("decimal").or(part("fraction")) {
        decimal(digits)?
    } else if part("infinite").is_some() {
        f64::INFINITY
    } else {
        f64::NAN
    };
    Some(if word.starts_with('-') { -value } else { value })
}

/// Skips the underscores between the digits.
fn whole(digits: &str, radix: u32) -> f64 {
    let digits = digits.chars().filter_map(|digit| digit.to_digit(radix));
    digits.fold(0.0, |number, digit| number * f64::from(radix) + f64::from(digit))
}

/// Each colon multiplies by 60 what stands before it.
fn decimal(digits: &str) -> Option<f64> {
    let digits = digits.replace('_', "");
    digits.split(':').try_fold(0.0, |number, part| Some(number * 60.0 + part.parse::<f64>().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_notation_of_a_number_is_read() {
        let numbers = [
            ("0", 0.0),
            ("-8", -8.0),
            ("+8", 8.0),
            ("16_000", 16_000.0),
            ("010", 8.0),
            ("0x1F", 31.0),
            ("-0b101", -5.0),
            ("1:30", 90.0),
            ("190:20:30", 685_230.0),
            ("1:30.5", 90.5),
            ("5.", 5.0),
            (".5", 0.5),
            ("1_0.5", 10.5),
            ("1.5e+3", 1500.0),
            ("9223372036854775808", 9_223_372_036_854_775_808.0),
            ("-.INF", f64::NEG_INFINITY),
        ];
        for (word, value) in numbers {
            assert_eq!(meaning(word), Node::Number { value, written: word.to_owned() }, "{word}");
        }
        assert!(matches!(meaning(".nan"), Node::Number { value, .. } if value.is_nan()));
    }

    #[test]
    fn what_only_looks_like_a_number_is_text() {
        for word in ["08", "0o10", "0X10", "1e3", "-.5", "NaN", "inf", "12px", "1,000", "_1", "0b"] {
            assert_eq!(meaning(word), Node::Text(word.to_owned()), "{word}");
        }
        for date in ["2024-01-02", "2024-01-02 03:04:05"] {
            assert_eq!(meaning(date), Node::Text(date.to_owned()));
        }
    }

    #[test]
    fn switches_have_three_spellings_in_three_cases() {
        for word in ["yes", "Yes", "YES", "true", "True", "TRUE", "on", "On", "ON"] {
            assert_eq!(meaning(word), Node::Switch { on: true, written: word.to_owned() });
        }
        for word in ["no", "No", "NO", "false", "False", "FALSE", "off", "Off", "OFF"] {
            assert_eq!(meaning(word), Node::Switch { on: false, written: word.to_owned() });
        }
        for word in ["y", "n", "yEs", "tRUE"] {
            assert_eq!(meaning(word), Node::Text(word.to_owned()));
        }
    }
}
