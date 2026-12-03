//! The sample data source's column catalog (`SQLColumns`).
//!
//! The catalog has no catalog or schema, so `TABLE_CAT`, `TABLE_SCHEM`,
//! `REMARKS`, and `COLUMN_DEF` are NULL; the `customers` and `orders` columns
//! carry the metadata their SQL type implies. The filter semantics follow the
//! ODBC literal and pattern-value rules: a null filter is unconstrained, a
//! zero-length pattern matches only the empty string, and `%`/`_` are
//! wildcards. Rows are ordered by table and then ordinal position.

use crate::model::table_catalog::like;
use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;
const SQL_TYPE_TIMESTAMP: i32 = 93;
const SQL_DECIMAL: i32 = 3;
const SQL_BIT: i32 = -7;
const SQL_DOUBLE: i32 = 8;
const SQL_FLOAT: i32 = 6;

/// The four `SQLColumns` filters. `None` is the application's null pointer;
/// `Some` carries the text, including a valid zero-length filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub column: Option<String>,
}

struct SampleColumn {
    table: &'static str,
    name: &'static str,
    type_code: i32,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
}

const SAMPLE_COLUMNS: &[SampleColumn] = &[
    SampleColumn {
        table: "customers",
        name: "customer_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "name",
        type_code: SQL_WVARCHAR,
        column_size: 64,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "country",
        type_code: SQL_VARCHAR,
        column_size: 2,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "created_at",
        type_code: SQL_TYPE_TIMESTAMP,
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "credit_limit",
        type_code: SQL_DECIMAL,
        column_size: 10,
        decimal_digits: 2,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "active",
        type_code: SQL_BIT,
        column_size: 1,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "customers",
        name: "rating",
        type_code: SQL_DOUBLE,
        column_size: 53,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "order_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "customer_id",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "revenue",
        type_code: SQL_DECIMAL,
        column_size: 10,
        decimal_digits: 2,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "order_ts",
        type_code: SQL_TYPE_TIMESTAMP,
        column_size: 23,
        decimal_digits: 3,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "discount_rate",
        type_code: SQL_DOUBLE,
        column_size: 53,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "quantity",
        type_code: SQL_INTEGER,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
    },
    SampleColumn {
        table: "orders",
        name: "paid",
        type_code: SQL_BIT,
        column_size: 1,
        decimal_digits: 0,
        nullable: false,
    },
];

/// The reference's eighteen-column result set for the sample catalog.
pub struct ColumnCatalog;

impl ColumnCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_VARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_VARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_VARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_NAME", SQL_VARCHAR, 128, 0, false),
            ColumnSpec::new("DATA_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("TYPE_NAME", SQL_VARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_SIZE", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("BUFFER_LENGTH", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("DECIMAL_DIGITS", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("NUM_PREC_RADIX", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("NULLABLE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("REMARKS", SQL_VARCHAR, 254, 0, true),
            ColumnSpec::new("COLUMN_DEF", SQL_VARCHAR, 4000, 0, true),
            ColumnSpec::new("SQL_DATA_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("SQL_DATETIME_SUB", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("ORDINAL_POSITION", SQL_INTEGER, 10, 0, false),
            ColumnSpec::new("IS_NULLABLE", SQL_VARCHAR, 254, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &ColumnFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &ColumnFilters) -> Vec<DataRow> {
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.catalog.is_some() || filters.schema.is_some() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        let mut current_table = "";
        let mut ordinal = 0_i64;
        for column in SAMPLE_COLUMNS {
            if column.table != current_table {
                current_table = column.table;
                ordinal = 0;
            }
            ordinal += 1;
            if !name_matches(filters.table.as_deref(), column.table)
                || !name_matches(filters.column.as_deref(), column.name)
            {
                continue;
            }
            rows.push(column_row(column, ordinal));
        }
        rows
    }
}

fn name_matches(pattern: Option<&str>, name: &str) -> bool {
    match pattern {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

fn optional_integer(value: Option<i64>) -> DataCell {
    value.map_or(DataCell::Null, DataCell::integer)
}

fn column_row(column: &SampleColumn, ordinal: i64) -> DataRow {
    DataRow::new(vec![
        DataCell::Null,
        DataCell::Null,
        DataCell::text(column.table),
        DataCell::text(column.name),
        DataCell::integer(i64::from(column.type_code)),
        DataCell::text(type_name(column.type_code)),
        DataCell::integer(i64::try_from(column.column_size).expect("column size fits in an i64")),
        DataCell::integer(
            i64::try_from(buffer_length(column.type_code, column.column_size))
                .expect("buffer length fits in an i64"),
        ),
        if is_character(column.type_code) {
            DataCell::Null
        } else {
            DataCell::integer(i64::from(column.decimal_digits))
        },
        optional_integer(num_prec_radix(column.type_code)),
        DataCell::integer(if column.nullable { 1 } else { 0 }),
        DataCell::Null,
        DataCell::Null,
        DataCell::integer(i64::from(sql_data_type(column.type_code))),
        optional_integer(sql_datetime_sub(column.type_code)),
        optional_integer(
            char_octet_length(column.type_code, column.column_size)
                .and_then(|value| i64::try_from(value).ok()),
        ),
        DataCell::integer(ordinal),
        DataCell::text(if column.nullable { "YES" } else { "NO" }),
    ])
}

fn is_character(type_code: i32) -> bool {
    matches!(type_code, SQL_VARCHAR | SQL_WVARCHAR)
}

fn type_name(type_code: i32) -> &'static str {
    match type_code {
        SQL_INTEGER => "int",
        SQL_SMALLINT => "smallint",
        SQL_WVARCHAR => "wvarchar",
        SQL_VARCHAR => "varchar",
        SQL_TYPE_TIMESTAMP => "timestamp",
        SQL_DECIMAL => "decimal",
        SQL_BIT => "bit",
        SQL_DOUBLE => "double",
        SQL_FLOAT => "float",
        _ => "unknown",
    }
}

fn num_prec_radix(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_INTEGER | SQL_SMALLINT | SQL_DECIMAL | SQL_BIT => Some(10),
        SQL_DOUBLE | SQL_FLOAT => Some(2),
        _ => None,
    }
}

fn buffer_length(type_code: i32, column_size: u64) -> u64 {
    match type_code {
        SQL_INTEGER => 4,
        SQL_SMALLINT => 2,
        SQL_BIT => 1,
        SQL_DOUBLE => 8,
        SQL_FLOAT => 4,
        SQL_TYPE_TIMESTAMP => 16,
        SQL_DECIMAL => column_size + 2,
        SQL_WVARCHAR => column_size * 2,
        _ => column_size,
    }
}

fn sql_data_type(type_code: i32) -> i32 {
    match type_code {
        SQL_TYPE_TIMESTAMP => 9,
        other => other,
    }
}

fn sql_datetime_sub(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_TYPE_TIMESTAMP => Some(3),
        _ => None,
    }
}

fn char_octet_length(type_code: i32, column_size: u64) -> Option<u64> {
    match type_code {
        SQL_WVARCHAR => Some(column_size * 2),
        SQL_VARCHAR => Some(column_size),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{ColumnCatalog, ColumnFilters};

    fn column_names(filters: &ColumnFilters) -> Vec<String> {
        ColumnCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[3] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected column name cell: {other:?}"),
            })
            .collect()
    }

    fn columns(table: Option<&str>, column: Option<&str>) -> ColumnFilters {
        ColumnFilters {
            table: table.map(str::to_owned),
            column: column.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn the_catalog_has_eighteen_reference_columns() {
        let schema = ColumnCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "NUM_PREC_RADIX",
                "NULLABLE",
                "REMARKS",
                "COLUMN_DEF",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "CHAR_OCTET_LENGTH",
                "ORDINAL_POSITION",
                "IS_NULLABLE",
            ]
        );
    }

    #[test]
    fn a_null_filter_returns_every_column_in_table_order() {
        assert_eq!(
            column_names(&ColumnFilters::default()),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
                "order_id",
                "customer_id",
                "revenue",
                "order_ts",
                "discount_rate",
                "quantity",
                "paid",
            ]
        );
    }

    #[test]
    fn table_and_column_filters_select_rows() {
        assert_eq!(
            column_names(&columns(Some("customers"), None)),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            ]
        );
        assert_eq!(
            column_names(&columns(Some("c%"), None)),
            [
                "customer_id",
                "name",
                "country",
                "created_at",
                "credit_limit",
                "active",
                "rating",
            ]
        );
        assert_eq!(
            column_names(&columns(Some("customers"), Some("name"))),
            ["name"]
        );
        assert_eq!(
            column_names(&columns(Some("customers"), Some("%e%"))),
            [
                "customer_id",
                "name",
                "created_at",
                "credit_limit",
                "active"
            ]
        );
        assert!(column_names(&columns(Some("no_such_table_xyz"), None)).is_empty());
        assert!(column_names(&columns(Some(""), None)).is_empty());
        assert!(column_names(&columns(Some("customers"), Some(""))).is_empty());
    }

    #[test]
    fn the_sample_has_no_catalog_or_schema() {
        let catalog = ColumnFilters {
            catalog: Some(String::new()),
            ..Default::default()
        };
        assert!(column_names(&catalog).is_empty());
        let schema = ColumnFilters {
            schema: Some("%".to_owned()),
            ..Default::default()
        };
        assert!(column_names(&schema).is_empty());
    }

    #[test]
    fn rows_carry_the_reference_metadata() {
        let rows = ColumnCatalog::rows(&columns(Some("customers"), Some("created_at")));
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("created_at"));
        assert_eq!(cells[4], crate::model::DataCell::integer(93));
        assert_eq!(cells[5], crate::model::DataCell::text("timestamp"));
        assert_eq!(cells[6], crate::model::DataCell::integer(23));
        assert_eq!(cells[7], crate::model::DataCell::integer(16));
        assert_eq!(cells[8], crate::model::DataCell::integer(3));
        assert_eq!(cells[9], crate::model::DataCell::Null);
        assert_eq!(cells[10], crate::model::DataCell::integer(0));
        assert_eq!(cells[13], crate::model::DataCell::integer(9));
        assert_eq!(cells[14], crate::model::DataCell::integer(3));
        assert_eq!(cells[15], crate::model::DataCell::Null);
        assert_eq!(cells[16], crate::model::DataCell::integer(4));
        assert_eq!(cells[17], crate::model::DataCell::text("NO"));
    }
}
