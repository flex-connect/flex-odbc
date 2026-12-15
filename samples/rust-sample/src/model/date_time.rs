/// Calendar date components. `SQL_TYPE_DATE` has no time or time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateValue {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// Clock time components. `SQL_TYPE_TIME` has no date or time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeValue {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub nanosecond: u32,
}

#[cfg(test)]
mod tests {
    use super::{DateValue, TimeValue};

    #[test]
    fn date_and_time_hold_their_components() {
        let date = DateValue {
            year: 2023,
            month: 1,
            day: 15,
        };
        assert_eq!((date.year, date.month, date.day), (2023, 1, 15));
        let time = TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 123_456_700,
        };
        assert_eq!(
            (time.hour, time.minute, time.second, time.nanosecond),
            (10, 30, 0, 123_456_700)
        );
    }
}
