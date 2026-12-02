use crate::model::{Decimal, Timestamp};

#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub order_id: i64,
    pub customer_id: i64,
    /// Revenue as an exact decimal at scale 2, so sums are exact.
    pub revenue: Decimal,
    pub order_ts: Timestamp,
    pub discount_rate: f64,
    pub quantity: i64,
    pub paid: bool,
}
