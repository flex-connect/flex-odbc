use std::collections::BTreeMap;

use crate::model::{
    CancelFlag, Customer, DataCell, DataRow, Decimal, Order, QueryKind, QuerySelection, QuerySpec,
    SampleData,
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

    /// Apply `spec`, observing `cancel` before every scanned source row. `None`
    /// means the call was cancelled before the rows were complete.
    pub fn evaluate_checked(
        &self,
        spec: &QuerySpec,
        cancel: &CancelFlag,
    ) -> Option<QuerySelection> {
        let rows = match spec.kind {
            QueryKind::Empty
            | QueryKind::NonQuery
            | QueryKind::AffectedRows(_)
            | QueryKind::NoRowsAffected
            | QueryKind::NoRows => Vec::new(),
            QueryKind::CustomerIds => self.customer_id_rows(cancel)?,
            QueryKind::CustomerNames => self.name_rows(cancel)?,
            QueryKind::CustomerNameById(id) => self.customer_name_by_id(id, cancel)?,
            QueryKind::CustomerIdAndName => self.customer_id_name_rows(cancel)?,
            QueryKind::CustomerIdsFirstTwo => {
                self.customer_id_rows(cancel)?.into_iter().take(2).collect()
            }
            QueryKind::CustomerIdNameFirstTwo => self
                .customer_id_name_rows(cancel)?
                .into_iter()
                .take(2)
                .collect(),
            QueryKind::OrderIdsFirstThree => self
                .order_type_rows(cancel)?
                .into_iter()
                .take(3)
                .map(|row| typed_row(row.cells.into_iter().take(1).collect()))
                .collect(),
            QueryKind::OrderIdsCustomersRevenueFirstThree => self
                .order_type_rows(cancel)?
                .into_iter()
                .take(3)
                .map(|row| typed_row(row.cells.into_iter().take(3).collect()))
                .collect(),
            QueryKind::NullableValue => vec![DataRow::new(vec![DataCell::Null])],
            QueryKind::NullableValues => scan(
                cancel,
                self.sorted_customers()
                    .into_iter()
                    .map(|_| DataRow::new(vec![DataCell::Null])),
            )?,
            QueryKind::UnnamedExpression => vec![typed_row(vec![DataCell::integer(2)])],
            QueryKind::CustomerTypes => self.customer_type_rows(cancel)?,
            QueryKind::OrderTypes => self.order_type_rows(cancel)?,
            QueryKind::OrderRevenues => self.order_revenue_rows(cancel)?,
            QueryKind::CountryRevenue => self.country_revenue_rows(cancel)?,
            QueryKind::CreditLimits => self.single_customer_column(
                |customer| DataCell::decimal(customer.credit_limit),
                cancel,
            )?,
            QueryKind::Ratings => {
                self.single_customer_column(|customer| DataCell::double(customer.rating), cancel)?
            }
            QueryKind::ActiveFlags => {
                self.single_customer_column(|customer| DataCell::bit(customer.active), cancel)?
            }
            QueryKind::CreatedAtValues => self.single_customer_column(
                |customer| DataCell::timestamp(customer.created_at),
                cancel,
            )?,
            QueryKind::Countries => self.single_customer_column(
                |customer| DataCell::text(customer.country.clone()),
                cancel,
            )?,
            QueryKind::CustomerMetadata => self.customer_metadata_rows(cancel)?,
            QueryKind::BinaryValue => {
                vec![typed_row(vec![DataCell::binary([0x00, 0x01, 0xff])])]
            }
            QueryKind::GuidValue => vec![typed_row(vec![DataCell::binary(GUID_BYTES)])],
            QueryKind::NumericText => vec![typed_row(vec![DataCell::text("1234.56")])],
            QueryKind::InvalidNumericText => vec![typed_row(vec![DataCell::text("12x")])],
            QueryKind::DateText => vec![typed_row(vec![DataCell::text("2023-01-15")])],
            QueryKind::TimeText => vec![typed_row(vec![DataCell::text("10:30:00")])],
            QueryKind::TimestampText => {
                vec![typed_row(vec![DataCell::text("2023-01-15 10:30:00")])]
            }
            QueryKind::InvalidTemporalText => vec![typed_row(vec![DataCell::text("2023-13-45")])],
            QueryKind::IntervalOverflowText => {
                vec![typed_row(vec![DataCell::text("INTERVAL '163' YEAR")])]
            }
            QueryKind::IntervalInvalidText => {
                vec![typed_row(vec![DataCell::text("INTERVAL 'abc' YEAR")])]
            }
            QueryKind::IntervalLiterals => vec![typed_row(
                [
                    "INTERVAL '63' YEAR",
                    "INTERVAL '11' MONTH",
                    "INTERVAL '63' DAY",
                    "INTERVAL '12' HOUR",
                    "INTERVAL '39' MINUTE",
                    "INTERVAL '59.163' SECOND(3)",
                    "INTERVAL '63-11' YEAR TO MONTH",
                    "INTERVAL '63 12' DAY TO HOUR",
                    "INTERVAL '63 12:39' DAY TO MINUTE",
                    "INTERVAL '63 12:39:59.163' DAY TO SECOND(3)",
                    "INTERVAL '12:39' HOUR TO MINUTE",
                    "INTERVAL '12:39:59.163' HOUR TO SECOND(3)",
                    "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
                ]
                .into_iter()
                .map(DataCell::text)
                .collect(),
            )],
        };
        Some(QuerySelection {
            schema: spec.schema.clone(),
            rows,
        })
    }

    fn sorted_customers(&self) -> Vec<&Customer> {
        let mut customers: Vec<&Customer> = self.data.customers.iter().collect();
        customers.sort_by_key(|customer| customer.customer_id);
        customers
    }

    fn single_customer_column(
        &self,
        cell: impl Fn(&Customer) -> DataCell,
        cancel: &CancelFlag,
    ) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers()
                .into_iter()
                .map(|customer| typed_row(vec![cell(customer)])),
        )
    }

    fn customer_metadata_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers().into_iter().map(|customer| {
                typed_row(vec![
                    DataCell::timestamp(customer.created_at),
                    DataCell::bit(customer.active),
                    DataCell::double(customer.rating),
                ])
            }),
        )
    }

    fn customer_id_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers()
                .into_iter()
                .map(|customer| typed_row(vec![DataCell::integer(customer.customer_id)])),
        )
    }

    fn name_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers()
                .into_iter()
                .map(|customer| typed_row(vec![DataCell::text(customer.name.clone())])),
        )
    }

    fn customer_name_by_id(&self, id: Option<i64>, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        let Some(id) = id else {
            return Some(Vec::new());
        };
        scan(
            cancel,
            self.sorted_customers()
                .into_iter()
                .filter(|customer| customer.customer_id == id)
                .map(|customer| typed_row(vec![DataCell::text(customer.name.clone())])),
        )
    }

    fn customer_id_name_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers().into_iter().map(|customer| {
                typed_row(vec![
                    DataCell::integer(customer.customer_id),
                    DataCell::text(customer.name.clone()),
                ])
            }),
        )
    }

    fn customer_type_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        scan(
            cancel,
            self.sorted_customers().into_iter().map(|customer| {
                typed_row(vec![
                    DataCell::integer(customer.customer_id),
                    DataCell::text(customer.name.clone()),
                    DataCell::text(customer.country.clone()),
                    DataCell::timestamp(customer.created_at),
                    DataCell::decimal(customer.credit_limit),
                    DataCell::bit(customer.active),
                    DataCell::double(customer.rating),
                ])
            }),
        )
    }

    fn order_type_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        let mut orders: Vec<&Order> = self.data.orders.iter().collect();
        orders.sort_by_key(|order| order.order_id);
        scan(
            cancel,
            orders.into_iter().map(|order| {
                typed_row(vec![
                    DataCell::integer(order.order_id),
                    DataCell::integer(order.customer_id),
                    DataCell::decimal(order.revenue),
                    DataCell::timestamp(order.order_ts),
                    DataCell::double(order.discount_rate),
                    DataCell::integer(order.quantity),
                    DataCell::bit(order.paid),
                ])
            }),
        )
    }

    fn order_revenue_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        let mut orders: Vec<&Order> = self.data.orders.iter().collect();
        orders.sort_by_key(|order| order.order_id);
        scan(
            cancel,
            orders
                .into_iter()
                .map(|order| typed_row(vec![DataCell::decimal(order.revenue)])),
        )
    }

    fn country_revenue_rows(&self, cancel: &CancelFlag) -> Option<Vec<DataRow>> {
        let mut totals: BTreeMap<String, i64> = BTreeMap::new();
        for order in &self.data.orders {
            if cancel.is_cancelled() {
                return None;
            }
            if let Some(customer) = self
                .data
                .customers
                .iter()
                .find(|customer| customer.customer_id == order.customer_id)
            {
                *totals.entry(customer.country.clone()).or_insert(0) += order.revenue.unscaled;
            }
        }
        Some(
            totals
                .into_iter()
                .map(|(country, unscaled)| {
                    typed_row(vec![
                        DataCell::text(country),
                        DataCell::decimal(Decimal::new(unscaled, 2)),
                    ])
                })
                .collect(),
        )
    }
}

/// Collect `items`, observing `cancel` before each one. `None` means the call
/// was cancelled before the scan finished.
fn scan<T>(cancel: &CancelFlag, items: impl Iterator<Item = T>) -> Option<Vec<T>> {
    let mut collected = Vec::new();
    for item in items {
        if cancel.is_cancelled() {
            return None;
        }
        collected.push(item);
    }
    Some(collected)
}

fn typed_row(cells: Vec<DataCell>) -> DataRow {
    DataRow::new(cells)
}

/// The canonical 16 GUID bytes the fixture's `uniqueidentifier` literal names.
const GUID_BYTES: [u8; 16] = [
    0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
];
