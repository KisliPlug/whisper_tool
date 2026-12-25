use jiff::ZonedDateTime;
use tool_core::clock::{LocalTime, WallClock};

/// The clock of the computer in the time zone of the user.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl WallClock for SystemClock {
    fn now(&self) -> LocalTime {
        let now = ZonedDateTime::now();
        LocalTime {
            year: now.year(),
            month: now.month().unsigned_abs(),
            day: now.day().unsigned_abs(),
            hour: now.hour().unsigned_abs(),
            minute: now.minute().unsigned_abs(),
            second: now.second().unsigned_abs(),
            microsecond: now.subsec_nanosecond().unsigned_abs() / 1000,
        }
    }
}
