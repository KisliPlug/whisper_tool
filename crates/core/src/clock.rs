//! Local time as it appears in log lines and file names.

use std::fmt;

/// Wall-clock time in the time zone of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub microsecond: u32,
}

impl LocalTime {
    /// `20261222_114503`, used in the names of saved files.
    pub fn file_stamp(&self) -> String {
        let Self { year, month, day, hour, minute, second, .. } = self;
        format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
    }

    /// `20261222_114503_004021`, used when the shorter name is taken.
    pub fn precise_file_stamp(&self) -> String {
        format!("{}_{:06}", self.file_stamp(), self.microsecond)
    }

    /// `11:45:03`, used on the console.
    pub fn time_of_day(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// `2026-12-22 11:45:03`, used at the beginning of log lines.
impl fmt::Display for LocalTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { year, month, day, .. } = self;
        write!(formatter, "{year:04}-{month:02}-{day:02} {}", self.time_of_day())
    }
}

pub trait WallClock: Send + Sync {
    fn now(&self) -> LocalTime;
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARLY_MORNING: LocalTime =
        LocalTime { year: 2026, month: 1, day: 2, hour: 3, minute: 4, second: 5, microsecond: 678 };

    #[test]
    fn every_part_is_padded_with_zeros() {
        assert_eq!(EARLY_MORNING.to_string(), "2026-01-02 03:04:05");
        assert_eq!(EARLY_MORNING.time_of_day(), "03:04:05");
        assert_eq!(EARLY_MORNING.file_stamp(), "20260102_030405");
        assert_eq!(EARLY_MORNING.precise_file_stamp(), "20260102_030405_000678");
    }
}
