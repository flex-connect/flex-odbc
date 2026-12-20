use std::sync::Arc;

use crate::model::{CancelFlag, Customer, DataCell, DataPage, DataRow, PageProvider, SampleData};

/// Builds one bounded page of the `customer_types` query from the fixture
/// customers, scanning every source row to observe cancellation without
/// retaining the whole result.
#[derive(Debug)]
pub struct CustomerTypesPageProvider {
    data: Arc<SampleData>,
}

impl CustomerTypesPageProvider {
    pub fn new(data: Arc<SampleData>) -> Self {
        Self { data }
    }

    fn sorted_customers(&self) -> Vec<&Customer> {
        let mut customers: Vec<&Customer> = self.data.customers.iter().collect();
        customers.sort_by_key(|customer| customer.customer_id);
        customers
    }
}

impl PageProvider for CustomerTypesPageProvider {
    fn row_count(&self) -> Option<usize> {
        Some(self.data.customers.len())
    }

    fn fetch_page(&mut self, start: usize, size: usize, cancel: &CancelFlag) -> Option<DataPage> {
        let customers = self.sorted_customers();
        let total = customers.len();
        let end = start.saturating_add(size).min(total);
        let mut rows = Vec::new();
        for (index, customer) in customers.into_iter().enumerate() {
            if cancel.is_cancelled() {
                return None;
            }
            if index >= start && index < end {
                rows.push(DataRow::new(vec![
                    DataCell::integer(customer.customer_id),
                    DataCell::text(customer.name.clone()),
                    DataCell::text(customer.country.clone()),
                    DataCell::timestamp(customer.created_at),
                    DataCell::decimal(customer.credit_limit),
                    DataCell::bit(customer.active),
                    DataCell::double(customer.rating),
                ]));
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        let has_more = start.saturating_add(rows.len()) < total;
        Some(DataPage {
            rows,
            has_more,
            ..Default::default()
        })
    }

    fn release(&mut self) {}
}
