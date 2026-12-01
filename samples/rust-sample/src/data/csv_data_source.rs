use std::path::{Path, PathBuf};

use crate::model::{Customer, Money, Order, SampleData};

use super::{CsvReader, parse_bool_field, parse_f64, parse_i64, parse_timestamp, parse_u64};

/// The fixture data directory read by the CSV backend.
pub(crate) const SAMPLE_DATA_ENV: &str = "FLEX_ODBC_SAMPLE_DATA";

/// Loads the fixture CSVs named by `FLEX_ODBC_SAMPLE_DATA`.
pub struct CsvDataSource;

impl CsvDataSource {
    /// Load the fixture data from `FLEX_ODBC_SAMPLE_DATA`.
    pub fn load() -> Result<SampleData, String> {
        let dir = std::env::var_os(SAMPLE_DATA_ENV)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{SAMPLE_DATA_ENV} is not set"))?;
        Self::load_from(&dir)
    }

    /// Load the fixture data from an explicit directory.
    pub fn load_from(dir: &Path) -> Result<SampleData, String> {
        Ok(SampleData {
            customers: load_customers(dir)?,
            orders: load_orders(dir)?,
        })
    }
}

fn load_customers(dir: &Path) -> Result<Vec<Customer>, String> {
    let file = "customers.csv";
    let path = dir.join(file);
    CsvReader::read(
        dir,
        file,
        &[
            "customer_id",
            "name",
            "country",
            "created_at",
            "credit_limit",
            "active",
            "rating",
        ],
    )?
    .into_iter()
    .map(|row| {
        let fields = &row.fields;
        let customer: Result<Customer, String> = (|| {
            Ok(Customer {
                customer_id: parse_u64(&fields[0], "customer_id")?,
                name: fields[1].clone(),
                country: fields[2].clone(),
                created_at: parse_timestamp(&fields[3], "created_at")?,
                credit_limit: parse_f64(&fields[4], "credit_limit")?,
                active: parse_bool_field(&fields[5], "active")?,
                rating: parse_f64(&fields[6], "rating")?,
            })
        })();
        customer.map_err(|error| format!("{}:{}: {error}", path.display(), row.line))
    })
    .collect()
}

fn load_orders(dir: &Path) -> Result<Vec<Order>, String> {
    let file = "orders.csv";
    let path = dir.join(file);
    CsvReader::read(
        dir,
        file,
        &[
            "order_id",
            "customer_id",
            "revenue",
            "order_ts",
            "discount_rate",
            "quantity",
            "paid",
        ],
    )?
    .into_iter()
    .map(|row| {
        let fields = &row.fields;
        let order: Result<Order, String> = (|| {
            Ok(Order {
                order_id: parse_u64(&fields[0], "order_id")?,
                customer_id: parse_u64(&fields[1], "customer_id")?,
                revenue_cents: Money::parse_cents(&fields[2])?,
                order_ts: parse_timestamp(&fields[3], "order_ts")?,
                discount_rate: parse_f64(&fields[4], "discount_rate")?,
                quantity: parse_i64(&fields[5], "quantity")?,
                paid: parse_bool_field(&fields[6], "paid")?,
            })
        })();
        order.map_err(|error| format!("{}:{}: {error}", path.display(), row.line))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::CsvDataSource;

    #[test]
    fn loading_a_missing_directory_fails() {
        let error = CsvDataSource::load_from(Path::new("does-not-exist"))
            .expect_err("a missing data directory is an error");
        assert!(error.contains("customers.csv"), "unexpected error: {error}");
    }
}
