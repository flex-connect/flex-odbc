use crate::model::{Customer, Order};

/// The fixture data loaded at startup.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SampleData {
    pub customers: Vec<Customer>,
    pub orders: Vec<Order>,
}
