use crate::model::{Decimal, Timestamp};

#[derive(Debug, Clone, PartialEq)]
pub struct Customer {
    pub customer_id: i64,
    pub name: String,
    pub country: String,
    pub created_at: Timestamp,
    pub credit_limit: Decimal,
    pub active: bool,
    pub rating: f64,
}
