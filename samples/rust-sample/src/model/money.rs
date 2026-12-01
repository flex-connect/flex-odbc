pub struct Money;

impl Money {
    /// Parse a decimal money value into exact cents.
    pub fn parse_cents(value: &str) -> Result<i64, String> {
        let value = value.trim();
        let (sign, value) = match value.strip_prefix('-') {
            Some(value) => (-1i64, value),
            None => (1i64, value),
        };
        let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
        if fraction.len() > 2 {
            return Err(format!("invalid money value {value:?}"));
        }
        let whole: i64 = if whole.is_empty() {
            0
        } else {
            whole
                .parse()
                .map_err(|error| format!("invalid money value {value:?}: {error}"))?
        };
        let fraction = format!("{fraction:0<2}");
        let fraction: i64 = fraction
            .parse()
            .map_err(|error| format!("invalid money value {value:?}: {error}"))?;
        whole
            .checked_mul(100)
            .and_then(|cents| cents.checked_add(fraction))
            .map(|cents| sign * cents)
            .ok_or_else(|| format!("money value {value:?} is out of range"))
    }

    /// Format exact cents as a two-decimal money value.
    pub fn format_cents(cents: i64) -> String {
        let sign = if cents < 0 { "-" } else { "" };
        let cents = cents.unsigned_abs();
        format!("{sign}{}.{:02}", cents / 100, cents % 100)
    }
}
