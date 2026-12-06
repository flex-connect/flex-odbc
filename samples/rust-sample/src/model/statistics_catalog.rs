//! The sample data source's statistics catalog (`SQLStatistics`).
//!
//! The catalog has no catalog or schema, so `TABLE_CAT` and `TABLE_SCHEM` are
//! NULL. All three filters are literal value arguments, not search patterns:
//! `catalog`/`schema` null is unconstrained and any non-null value matches no
//! table (the sample has neither), while `table` is required and compared for
//! equality. Each table returns its table statistic and its unique
//! primary-key index; `Unique` is forwarded but both `SQL_INDEX_ALL` and
//! `SQL_INDEX_UNIQUE` include the sample's unique index, and the table
//! statistic is returned for either value. `Reserved` does not change these
//! readily available values.

use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_CHAR: i32 = 1;
const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_VARCHAR: i32 = 12;
const SQL_WVARCHAR: i32 = -9;

/// `SQLStatistics.TYPE`: the table statistic and the sample's clustered
/// primary-key index.
const SQL_TABLE_STAT: i64 = 0;
const SQL_INDEX_CLUSTERED: i64 = 1;

/// `Unique` selects only the unique indexes; the table statistic is unchanged.
const SQL_INDEX_UNIQUE: u16 = 0;
const SQL_INDEX_ALL: u16 = 1;

/// The three `SQLStatistics` filters plus its `Unique`/`Reserved` options.
/// `table` is required, so it always carries the application's text;
/// `catalog`/`schema` null is unconstrained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatisticsFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub unique: u16,
    pub reserved: u16,
}

struct SampleStatistics {
    table: &'static str,
    column: &'static str,
    index_name: &'static str,
    table_rows: i64,
}

const SAMPLE_STATISTICS: &[SampleStatistics] = &[
    SampleStatistics {
        table: "customers",
        column: "customer_id",
        index_name: "PK_customers",
        table_rows: 6,
    },
    SampleStatistics {
        table: "orders",
        column: "order_id",
        index_name: "PK_orders",
        table_rows: 7,
    },
];

/// The reference's thirteen-column result set for the sample catalog.
pub struct StatisticsCatalog;

impl StatisticsCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("NON_UNIQUE", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("INDEX_QUALIFIER", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("INDEX_NAME", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("ORDINAL_POSITION", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("COLUMN_NAME", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("ASC_OR_DESC", SQL_CHAR, 1, 0, true),
            ColumnSpec::new("CARDINALITY", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("PAGES", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("FILTER_CONDITION", SQL_VARCHAR, 128, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &StatisticsFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &StatisticsFilters) -> Vec<DataRow> {
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.catalog.is_some() || filters.schema.is_some() {
            return Vec::new();
        }
        SAMPLE_STATISTICS
            .iter()
            .filter(|statistics| statistics.table == filters.table)
            .flat_map(|statistics| {
                let mut rows = vec![table_row(statistics)];
                // Every sample index is unique, so both `Unique` values
                // include it.
                if filters.unique == SQL_INDEX_ALL || filters.unique == SQL_INDEX_UNIQUE {
                    rows.push(index_row(statistics));
                }
                rows
            })
            .collect()
    }
}

fn table_row(statistics: &SampleStatistics) -> DataRow {
    DataRow::new(vec![
        DataCell::Null,
        DataCell::Null,
        DataCell::text(statistics.table),
        DataCell::Null,
        DataCell::Null,
        DataCell::Null,
        DataCell::integer(SQL_TABLE_STAT),
        DataCell::Null,
        DataCell::Null,
        DataCell::Null,
        DataCell::integer(statistics.table_rows),
        DataCell::integer(1),
        DataCell::Null,
    ])
}

fn index_row(statistics: &SampleStatistics) -> DataRow {
    DataRow::new(vec![
        DataCell::Null,
        DataCell::Null,
        DataCell::text(statistics.table),
        DataCell::integer(0),
        DataCell::Null,
        DataCell::text(statistics.index_name),
        DataCell::integer(SQL_INDEX_CLUSTERED),
        DataCell::integer(1),
        DataCell::text(statistics.column),
        DataCell::text("A"),
        DataCell::integer(statistics.table_rows),
        DataCell::integer(1),
        DataCell::Null,
    ])
}

#[cfg(test)]
mod tests {
    use super::{SQL_INDEX_ALL, SQL_INDEX_CLUSTERED, SQL_INDEX_UNIQUE, SQL_TABLE_STAT};
    use super::{StatisticsCatalog, StatisticsFilters};

    fn filters(table: &str) -> StatisticsFilters {
        StatisticsFilters {
            table: table.to_owned(),
            ..Default::default()
        }
    }

    fn type_codes(filters: &StatisticsFilters) -> Vec<i64> {
        StatisticsCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[6] {
                crate::model::DataCell::Integer(code) => *code,
                other => panic!("unexpected TYPE cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_thirteen_reference_columns() {
        let schema = StatisticsCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "NON_UNIQUE",
                "INDEX_QUALIFIER",
                "INDEX_NAME",
                "TYPE",
                "ORDINAL_POSITION",
                "COLUMN_NAME",
                "ASC_OR_DESC",
                "CARDINALITY",
                "PAGES",
                "FILTER_CONDITION",
            ]
        );
    }

    #[test]
    fn table_is_a_literal_value_not_a_pattern() {
        assert_eq!(
            type_codes(&filters("customers")),
            [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]
        );
        assert_eq!(
            type_codes(&filters("orders")),
            [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]
        );
        assert!(type_codes(&filters("c%")).is_empty());
        assert!(type_codes(&filters("order_")).is_empty());
        assert!(type_codes(&filters("")).is_empty());
        assert!(type_codes(&filters("no_such_table_xyz")).is_empty());
    }

    #[test]
    fn the_sample_has_no_catalog_or_schema() {
        let catalog = StatisticsFilters {
            catalog: Some(String::new()),
            ..filters("customers")
        };
        assert!(type_codes(&catalog).is_empty());
        let schema = StatisticsFilters {
            schema: Some("dbo".to_owned()),
            ..filters("customers")
        };
        assert!(type_codes(&schema).is_empty());
    }

    #[test]
    fn both_unique_values_keep_the_table_statistic() {
        let unique = StatisticsFilters {
            unique: SQL_INDEX_UNIQUE,
            ..filters("customers")
        };
        assert_eq!(type_codes(&unique), [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]);
        let all = StatisticsFilters {
            unique: SQL_INDEX_ALL,
            ..filters("customers")
        };
        assert_eq!(type_codes(&all), [SQL_TABLE_STAT, SQL_INDEX_CLUSTERED]);
    }

    #[test]
    fn rows_carry_the_table_statistic_and_index() {
        let rows = StatisticsCatalog::rows(&filters("customers"));
        assert_eq!(rows.len(), 2);

        let table_stat = &rows[0].cells;
        assert_eq!(table_stat[0], crate::model::DataCell::Null);
        assert_eq!(table_stat[1], crate::model::DataCell::Null);
        assert_eq!(table_stat[2], crate::model::DataCell::text("customers"));
        assert_eq!(table_stat[3], crate::model::DataCell::Null);
        assert_eq!(
            table_stat[6],
            crate::model::DataCell::integer(SQL_TABLE_STAT)
        );
        assert_eq!(table_stat[10], crate::model::DataCell::integer(6));
        assert_eq!(table_stat[11], crate::model::DataCell::integer(1));

        let index = &rows[1].cells;
        assert_eq!(index[3], crate::model::DataCell::integer(0));
        assert_eq!(index[5], crate::model::DataCell::text("PK_customers"));
        assert_eq!(
            index[6],
            crate::model::DataCell::integer(SQL_INDEX_CLUSTERED)
        );
        assert_eq!(index[7], crate::model::DataCell::integer(1));
        assert_eq!(index[8], crate::model::DataCell::text("customer_id"));
        assert_eq!(index[9], crate::model::DataCell::text("A"));
    }
}
