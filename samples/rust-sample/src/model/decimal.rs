/// An exact decimal: `unscaled * 10^-scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub unscaled: i64,
    pub scale: i32,
}

impl Decimal {
    pub fn new(unscaled: i64, scale: i32) -> Self {
        Self { unscaled, scale }
    }
}
