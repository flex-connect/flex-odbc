/// Date and time components. The fixture timestamps are UTC (the CSV literal
/// `Z` is dropped); `SQL_TYPE_TIMESTAMP` has no time zone on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timestamp {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub nanosecond: u32,
}
