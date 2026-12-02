use crate::model::Decimal;

pub struct Money;

impl Money {
    /// Parse a decimal string exactly at `scale` (for example money at scale 2).
    pub fn parse_decimal(value: &str, scale: i32) -> Result<Decimal, String> {
        let value = value.trim();
        let (sign, value) = match value.strip_prefix('-') {
            Some(value) => (-1i64, value),
            None => (1i64, value),
        };
        let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
        let scale = usize::try_from(scale)
            .map_err(|_| format!("invalid decimal scale {scale} for {value:?}"))?;
        if fraction.len() > scale {
            return Err(format!("invalid decimal value {value:?}"));
        }
        let whole: i64 = if whole.is_empty() {
            0
        } else {
            whole
                .parse()
                .map_err(|error| format!("invalid decimal value {value:?}: {error}"))?
        };
        let fraction = format!("{fraction:0<scale$}");
        let fraction: i64 = if fraction.is_empty() {
            0
        } else {
            fraction
                .parse()
                .map_err(|error| format!("invalid decimal value {value:?}: {error}"))?
        };
        let factor = 10_i64
            .checked_pow(u32::try_from(scale).map_err(|error| error.to_string())?)
            .ok_or_else(|| format!("decimal value {value:?} is out of range"))?;
        whole
            .checked_mul(factor)
            .and_then(|unscaled| unscaled.checked_add(fraction))
            .map(|unscaled| Decimal::new(sign * unscaled, scale as i32))
            .ok_or_else(|| format!("decimal value {value:?} is out of range"))
    }
}
