use std::collections::BTreeMap;

use crate::model::{
    Customer, DataCell, DataRow, Decimal, Order, QueryKind, QuerySelection, QuerySpec, SampleData,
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
            QueryKind::Empty
            | QueryKind::NonQuery
            | QueryKind::AffectedRows(_)
            | QueryKind::NoRowsAffected
            | QueryKind::NoRows => Vec::new(),
            QueryKind::CustomerIds => self.customer_id_rows(),
            QueryKind::CustomerNames => self.name_rows(),
            QueryKind::CustomerNameById(id) => self.customer_name_by_id(id),
            QueryKind::CustomerIdAndName => self.customer_id_name_rows(),
            QueryKind::CustomerIdsFirstTwo => self.customer_id_rows().into_iter().take(2).collect(),
            QueryKind::CustomerIdNameFirstTwo => {
                self.customer_id_name_rows().into_iter().take(2).collect()
            }
            QueryKind::OrderIdsFirstThree => self
                .order_type_rows()
                .into_iter()
                .take(3)
                .map(|row| typed_row(row.cells.into_iter().take(1).collect()))
                .collect(),
            QueryKind::OrderIdsCustomersRevenueFirstThree => self
                .order_type_rows()
                .into_iter()
                .take(3)
                .map(|row| typed_row(row.cells.into_iter().take(3).collect()))
                .collect(),
            QueryKind::NullableValue => vec![DataRow::new(vec![DataCell::Null])],
            QueryKind::NullableValues => self
                .sorted_customers()
                .into_iter()
                .map(|_| DataRow::new(vec![DataCell::Null]))
                .collect(),
            QueryKind::CustomerTypes => self.customer_type_rows(),
            QueryKind::OrderTypes => self.order_type_rows(),
            QueryKind::OrderRevenues => self.order_revenue_rows(),
            QueryKind::CountryRevenue => self.country_revenue_rows(),
            QueryKind::CreditLimits => {
                self.single_customer_column(|customer| DataCell::decimal(customer.credit_limit))
            }
            QueryKind::Ratings => {
                self.single_customer_column(|customer| DataCell::double(customer.rating))
            }
            QueryKind::ActiveFlags => {
                self.single_customer_column(|customer| DataCell::bit(customer.active))
            }
            QueryKind::CreatedAtValues => {
                self.single_customer_column(|customer| DataCell::timestamp(customer.created_at))
            }
            QueryKind::Countries => {
                self.single_customer_column(|customer| DataCell::text(customer.country.clone()))
            }
            QueryKind::CustomerMetadata => self.customer_metadata_rows(),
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

    fn single_customer_column(&self, cell: impl Fn(&Customer) -> DataCell) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| typed_row(vec![cell(customer)]))
            .collect()
    }

    fn customer_metadata_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| {
                typed_row(vec![
                    DataCell::timestamp(customer.created_at),
                    DataCell::bit(customer.active),
                    DataCell::double(customer.rating),
                ])
            })
            .collect()
    }

    fn customer_id_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| typed_row(vec![DataCell::integer(customer.customer_id)]))
            .collect()
    }

    fn name_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| typed_row(vec![DataCell::text(customer.name.clone())]))
            .collect()
    }

    fn customer_name_by_id(&self, id: Option<i64>) -> Vec<DataRow> {
        let Some(id) = id else {
            return Vec::new();
        };
        self.sorted_customers()
            .into_iter()
            .filter(|customer| customer.customer_id == id)
            .map(|customer| typed_row(vec![DataCell::text(customer.name.clone())]))
            .collect()
    }

    fn customer_id_name_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| {
                typed_row(vec![
                    DataCell::integer(customer.customer_id),
                    DataCell::text(customer.name.clone()),
                ])
            })
            .collect()
    }

    fn customer_type_rows(&self) -> Vec<DataRow> {
        self.sorted_customers()
            .into_iter()
            .map(|customer| {
                typed_row(vec![
                    DataCell::integer(customer.customer_id),
                    DataCell::text(customer.name.clone()),
                    DataCell::text(customer.country.clone()),
                    DataCell::timestamp(customer.created_at),
                    DataCell::decimal(customer.credit_limit),
                    DataCell::bit(customer.active),
                    DataCell::double(customer.rating),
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
                typed_row(vec![
                    DataCell::integer(order.order_id),
                    DataCell::integer(order.customer_id),
                    DataCell::decimal(order.revenue),
                    DataCell::timestamp(order.order_ts),
                    DataCell::double(order.discount_rate),
                    DataCell::integer(order.quantity),
                    DataCell::bit(order.paid),
                ])
            })
            .collect()
    }

    fn order_revenue_rows(&self) -> Vec<DataRow> {
        let mut orders: Vec<&Order> = self.data.orders.iter().collect();
        orders.sort_by_key(|order| order.order_id);
        orders
            .into_iter()
            .map(|order| typed_row(vec![DataCell::decimal(order.revenue)]))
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
                *totals.entry(customer.country.clone()).or_insert(0) += order.revenue.unscaled;
            }
        }
        totals
            .into_iter()
            .map(|(country, unscaled)| {
                typed_row(vec![
                    DataCell::text(country),
                    DataCell::decimal(Decimal::new(unscaled, 2)),
                ])
            })
            .collect()
    }
}

fn typed_row(cells: Vec<DataCell>) -> DataRow {
    DataRow::new(cells)
}

/// The canonical 16 GUID bytes the fixture's `uniqueidentifier` literal names.
const GUID_BYTES: [u8; 16] = [
    0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
];
