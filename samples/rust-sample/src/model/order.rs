#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub order_id: u64,
    pub customer_id: u64,
    /// Revenue in cents, so sums are exact.
    pub revenue_cents: i64,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    pub order_ts: String,
    pub discount_rate: f64,
    pub quantity: i64,
    pub paid: bool,
}
