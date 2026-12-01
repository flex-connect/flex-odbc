use std::collections::BTreeMap;

use crate::model::{
    Customer, DataCell, DataRow, Money, Order, QueryKind, QuerySelection, QuerySpec, SampleData,
};

/// Applies a query spec to the loaded fixture data.
#[derive(Debug)]
pub struct QueryEvaluator {
    data: SampleData,
}

impl QueryEvaluator {
    pub fn new(data: SampleData) -> Self {
        Self { data }
    }

    pub fn evaluate(&self, spec: &QuerySpec) -> QuerySelection {
        let rows = match spec.kind {
            QueryKind::Empty | QueryKind::NoRows => Vec::new(),
            QueryKind::CustomerIds => self.customer_id_rows(),
            QueryKind::CustomerNames => self.name_rows(),
            QueryKind::CustomerIdAndName => self.customer_id_name_rows(),
            QueryKind::NullableValue => vec![DataRow::new(vec![DataCell::Null])],
            QueryKind::CustomerTypes => self.customer_type_rows(),
            QueryKind::OrderTypes => self.order_type_rows(),
            QueryKind::CountryRevenue => self.country_revenue_rows(),
        };
        QuerySelection {
            schema: spec.schema.clone(),
            rows,
        }
    }

    fn sorted_customers(&self) -> Vec<&Customer> {
        let mut customers: Vec<&Customer> = self.data.customers.iter().collect();
        customers.sort_by_key(|customer| customer.customer_id);
        customers
    }

    fn customer_id_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(&[customer.customer_id.to_string()]))
            .collect()
    }

    fn name_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(std::slice::from_ref(&customer.name)))
            .collect()
    }

    fn customer_id_name_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| text_row(&[customer.customer_id.to_string(), customer.name.clone()]))
            .collect()
    }

    fn customer_type_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| {
                text_row(&[
                    customer.customer_id.to_string(),
                    customer.name.clone(),
                    customer.country.clone(),
                    customer.created_at.clone(),
                    format!("{:.2}", customer.credit_limit),
                    bool_text(customer.active).to_owned(),
                    format!("{}", customer.rating),
                ])
            })
            .collect()
    }

    fn order_type_rows(&self) -> Vec<DataRow> {
        let mut orders: Vec<&Order> = self.data.orders.iter().collect();
        orders.sort_by_key(|order| order.order_id);
        orders
            .into_iter()
            .map(|order| {
                text_row(&[
                    order.order_id.to_string(),
                    order.customer_id.to_string(),
                    Money::format_cents(order.revenue_cents),
                    order.order_ts.clone(),
                    format!("{}", order.discount_rate),
                    order.quantity.to_string(),
                    bool_text(order.paid).to_owned(),
                ])
            })
            .collect()
    }

    fn country_revenue_rows(&self) -> Vec<DataRow> {
        let mut totals: BTreeMap<String, i64> = BTreeMap::new();
        for order in &self.data.orders {
            if let Some(customer) = self
                .data
                .customers
                .iter()
                .find(|customer| customer.customer_id == order.customer_id)
            {
                *totals.entry(customer.country.clone()).or_insert(0) += order.revenue_cents;
            }
        }
        totals
            .into_iter()
            .map(|(country, cents)| text_row(&[country, Money::format_cents(cents)]))
            .collect()
    }
}

fn text_row(values: &[String]) -> DataRow {
    DataRow::new(
        values
            .iter()
            .map(|value| DataCell::text(value.as_str()))
            .collect(),
    )
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}
