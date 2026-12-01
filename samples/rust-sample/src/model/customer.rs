#[derive(Debug, Clone, PartialEq)]
pub struct Customer {
    pub customer_id: u64,
    pub name: String,
    pub country: String,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    pub created_at: String,
    pub credit_limit: f64,
    pub active: bool,
    pub rating: f64,
}
