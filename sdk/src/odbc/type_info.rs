//! The `SQLGetTypeInfo` catalog: the host's basic SQL types and their
//! attributes.
//!
//! The call is host-local. The basic types this driver supports are a static
//! table, projected into the reference's 19-column result set and installed on
//! the statement like any query result. No request crosses the process
//! boundary, so the sidecar never sees the call.
//!
//! `DataType` selects the rows: `SQL_ALL_TYPES` returns every basic type, one
//! of the type codes returns that type's row, and a valid ODBC SQL type the
//! driver does not support returns the same 19 columns with no rows. A value
//! that is neither is rejected by the FFI adapter as `HY004`.
//!
//! The result rows are ordered by `DATA_TYPE`: `-9, -8, -7, -5, -3, 1, 3, 4,
//! 5, 7, 8, 9, 10, 11, 12, 91, 92, 93`. The table is version-independent: an
//! ODBC 2.x application sees both the 2.x datetime codes (9/10/11) and the
//! 3.x codes (91/92/93).

use flex_odbc_proto::{Cell, Column, Page, Result as ResultMeta, Row, Value, value};

use crate::odbc::SQLSMALLINT;
use crate::odbc::convert::types::{
    SQL_BIGINT, SQL_BIT, SQL_CHAR, SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATE,
    SQL_DATETIME, SQL_DECIMAL, SQL_DOUBLE, SQL_INTEGER, SQL_REAL, SQL_SMALLINT, SQL_TIME,
    SQL_TIMESTAMP, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WCHAR, SQL_WVARCHAR,
};
use crate::odbc::domain;
use crate::odbc::result_set::{CursorType, PageError, ResultSet};

/// `DataType` selects every supported type (`SQL_ALL_TYPES`).
pub const SQL_ALL_TYPES: SQLSMALLINT = 0;

/// The `SQLGetTypeInfo` failure modes the FFI adapter maps to SQLSTATEs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeInfoError {
    /// `DataType` is neither `SQL_ALL_TYPES`, a valid ODBC SQL type, nor a
    /// driver-specific type this driver knows (`HY004`).
    InvalidType(SQLSMALLINT),
}

/// A prepared catalog result: the 19 reference columns and the selected rows.
pub struct TypeInfo {
    result: ResultMeta,
    page: Page,
}

impl TypeInfo {
    /// The host domain columns for the 19 catalog columns, in reference order.
    pub fn columns(&self) -> Vec<domain::Column> {
        self.result
            .columns
            .iter()
            .cloned()
            .map(Into::into)
            .collect()
    }

    /// Whether the catalog has no rows and no further pages.
    pub fn is_empty(&self) -> bool {
        self.page.rows.is_empty() && !self.page.has_more
    }

    /// Build the result set for this catalog, consuming the prepared result.
    pub fn into_result_set(
        self,
        limit: usize,
        cursor_type: CursorType,
    ) -> Result<ResultSet, PageError> {
        ResultSet::from_page(self.result, self.page, limit, cursor_type)
    }
}

/// One basic type's attributes, in result-column order.
struct TypeRow {
    type_name: &'static str,
    data_type: SQLSMALLINT,
    column_size: u64,
    literal_prefix: Option<&'static str>,
    literal_suffix: Option<&'static str>,
    create_params: Option<&'static str>,
    nullable: SQLSMALLINT,
    case_sensitive: SQLSMALLINT,
    searchable: SQLSMALLINT,
    unsigned_attribute: Option<SQLSMALLINT>,
    fixed_prec_scale: SQLSMALLINT,
    auto_unique_value: Option<SQLSMALLINT>,
    local_type_name: &'static str,
    minimum_scale: Option<SQLSMALLINT>,
    maximum_scale: Option<SQLSMALLINT>,
    sql_data_type: SQLSMALLINT,
    sql_datetime_sub: Option<SQLSMALLINT>,
    num_prec_radix: Option<SQLSMALLINT>,
    interval_precision: Option<SQLSMALLINT>,
}

impl TypeRow {
    /// The fields every basic type shares: nullable, case-insensitive,
    /// fixed-precision-scale 0, a single-quote literal suffix, and no interval
    /// precision. Each row overrides the rest.
    const CHARLIKE: TypeRow = TypeRow {
        type_name: "",
        data_type: 0,
        column_size: 0,
        literal_prefix: None,
        literal_suffix: Some("'"),
        create_params: None,
        nullable: 1,
        case_sensitive: 0,
        searchable: 0,
        unsigned_attribute: None,
        fixed_prec_scale: 0,
        auto_unique_value: None,
        local_type_name: "",
        minimum_scale: None,
        maximum_scale: None,
        sql_data_type: 0,
        sql_datetime_sub: None,
        num_prec_radix: None,
        interval_precision: None,
    };
}

/// The 18 basic types, in `DATA_TYPE` order.
///
/// `TYPE_NAME`, the sizes, the creation parameters, and the flags are the
/// driver's canonical ODBC values; the host-only conformance test pins them.
/// `SQL_TRUE`/`SQL_FALSE` are 1/0, `SQL_NULLABLE` is 1, and the searchability
/// values are the reference's `SQL_PRED_NONE` (0), `SQL_PRED_CHAR` (1),
/// `SQL_PRED_BASIC` (2), and `SQL_SEARCHABLE` (3). Approximate-numeric
/// `COLUMN_SIZE` is the binary precision (24/53) with `NUM_PREC_RADIX` 2.
const BASIC: [TypeRow; 18] = [
    TypeRow {
        type_name: "wvarchar",
        data_type: SQL_WVARCHAR,
        column_size: 4000,
        literal_prefix: Some("'"),
        create_params: Some("length"),
        searchable: 3,
        local_type_name: "wvarchar",
        sql_data_type: SQL_WVARCHAR,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "wchar",
        data_type: SQL_WCHAR,
        column_size: 4000,
        literal_prefix: Some("'"),
        create_params: Some("length"),
        searchable: 3,
        local_type_name: "wchar",
        sql_data_type: SQL_WCHAR,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "bit",
        data_type: SQL_BIT,
        column_size: 1,
        literal_suffix: None,
        searchable: 2,
        local_type_name: "bit",
        minimum_scale: Some(0),
        maximum_scale: Some(0),
        sql_data_type: SQL_BIT,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "bigint",
        data_type: SQL_BIGINT,
        column_size: 19,
        literal_suffix: None,
        searchable: 2,
        unsigned_attribute: Some(0),
        auto_unique_value: Some(0),
        local_type_name: "bigint",
        minimum_scale: Some(0),
        maximum_scale: Some(0),
        sql_data_type: SQL_BIGINT,
        num_prec_radix: Some(10),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "varbinary",
        data_type: SQL_VARBINARY,
        column_size: 8000,
        literal_prefix: Some("X'"),
        create_params: Some("length"),
        searchable: 3,
        local_type_name: "varbinary",
        sql_data_type: SQL_VARBINARY,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "char",
        data_type: SQL_CHAR,
        column_size: 8000,
        literal_prefix: Some("'"),
        create_params: Some("length"),
        searchable: 3,
        local_type_name: "char",
        sql_data_type: SQL_CHAR,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "decimal",
        data_type: SQL_DECIMAL,
        column_size: 38,
        literal_suffix: None,
        create_params: Some("precision,scale"),
        searchable: 2,
        unsigned_attribute: Some(0),
        auto_unique_value: Some(0),
        local_type_name: "decimal",
        minimum_scale: Some(0),
        maximum_scale: Some(38),
        sql_data_type: SQL_DECIMAL,
        num_prec_radix: Some(10),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "integer",
        data_type: SQL_INTEGER,
        column_size: 10,
        literal_suffix: None,
        searchable: 2,
        unsigned_attribute: Some(0),
        auto_unique_value: Some(0),
        local_type_name: "integer",
        minimum_scale: Some(0),
        maximum_scale: Some(0),
        sql_data_type: SQL_INTEGER,
        num_prec_radix: Some(10),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "smallint",
        data_type: SQL_SMALLINT,
        column_size: 5,
        literal_suffix: None,
        searchable: 2,
        unsigned_attribute: Some(0),
        auto_unique_value: Some(0),
        local_type_name: "smallint",
        minimum_scale: Some(0),
        maximum_scale: Some(0),
        sql_data_type: SQL_SMALLINT,
        num_prec_radix: Some(10),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "real",
        data_type: SQL_REAL,
        column_size: 24,
        literal_suffix: None,
        searchable: 2,
        local_type_name: "real",
        sql_data_type: SQL_REAL,
        num_prec_radix: Some(2),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "double precision",
        data_type: SQL_DOUBLE,
        column_size: 53,
        literal_suffix: None,
        searchable: 2,
        local_type_name: "double precision",
        sql_data_type: SQL_DOUBLE,
        num_prec_radix: Some(2),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "date",
        data_type: SQL_DATE,
        column_size: 10,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "date",
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_DATE),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "time",
        data_type: SQL_TIME,
        column_size: 8,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "time",
        minimum_scale: Some(0),
        maximum_scale: Some(3),
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_TIME),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "timestamp",
        data_type: SQL_TIMESTAMP,
        column_size: 23,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "timestamp",
        minimum_scale: Some(3),
        maximum_scale: Some(3),
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_TIMESTAMP),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "varchar",
        data_type: SQL_VARCHAR,
        column_size: 8000,
        literal_prefix: Some("'"),
        create_params: Some("length"),
        searchable: 3,
        local_type_name: "varchar",
        sql_data_type: SQL_VARCHAR,
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "date",
        data_type: SQL_TYPE_DATE,
        column_size: 10,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "date",
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_DATE),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "time",
        data_type: SQL_TYPE_TIME,
        column_size: 8,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "time",
        minimum_scale: Some(0),
        maximum_scale: Some(3),
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_TIME),
        ..TypeRow::CHARLIKE
    },
    TypeRow {
        type_name: "timestamp",
        data_type: SQL_TYPE_TIMESTAMP,
        column_size: 23,
        literal_prefix: Some("'"),
        searchable: 3,
        local_type_name: "timestamp",
        minimum_scale: Some(3),
        maximum_scale: Some(3),
        sql_data_type: SQL_DATETIME,
        sql_datetime_sub: Some(SQL_CODE_TIMESTAMP),
        ..TypeRow::CHARLIKE
    },
];

/// The reference's 19 result columns in order. Columns beyond 19 are
/// driver-defined; this driver returns exactly the reference set.
fn columns() -> Vec<Column> {
    vec![
        column("TYPE_NAME", SQL_VARCHAR, 128, false),
        column("DATA_TYPE", SQL_SMALLINT, 5, false),
        column("COLUMN_SIZE", SQL_INTEGER, 10, true),
        column("LITERAL_PREFIX", SQL_VARCHAR, 32, true),
        column("LITERAL_SUFFIX", SQL_VARCHAR, 32, true),
        column("CREATE_PARAMS", SQL_VARCHAR, 32, true),
        column("NULLABLE", SQL_SMALLINT, 5, false),
        column("CASE_SENSITIVE", SQL_SMALLINT, 5, false),
        column("SEARCHABLE", SQL_SMALLINT, 5, false),
        column("UNSIGNED_ATTRIBUTE", SQL_SMALLINT, 5, true),
        column("FIXED_PREC_SCALE", SQL_SMALLINT, 5, false),
        column("AUTO_UNIQUE_VALUE", SQL_SMALLINT, 5, true),
        column("LOCAL_TYPE_NAME", SQL_VARCHAR, 128, true),
        column("MINIMUM_SCALE", SQL_SMALLINT, 5, true),
        column("MAXIMUM_SCALE", SQL_SMALLINT, 5, true),
        column("SQL_DATA_TYPE", SQL_SMALLINT, 5, false),
        column("SQL_DATETIME_SUB", SQL_SMALLINT, 5, true),
        column("NUM_PREC_RADIX", SQL_INTEGER, 10, true),
        column("INTERVAL_PRECISION", SQL_SMALLINT, 5, true),
    ]
}

fn column(name: &str, type_code: SQLSMALLINT, column_size: u64, nullable: bool) -> Column {
    Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: Some(i32::from(if nullable {
            crate::odbc::SQL_NULLABLE
        } else {
            crate::odbc::SQL_NO_NULLS
        })),
        detail: None,
    }
}

/// Project one basic type into a result row in column order.
fn row(row: &TypeRow) -> Row {
    Row {
        cells: vec![
            text(row.type_name),
            smallint(row.data_type),
            integer(i64::try_from(row.column_size).unwrap_or(i64::MAX)),
            optional_text(row.literal_prefix),
            optional_text(row.literal_suffix),
            optional_text(row.create_params),
            smallint(row.nullable),
            smallint(row.case_sensitive),
            smallint(row.searchable),
            optional_smallint(row.unsigned_attribute),
            smallint(row.fixed_prec_scale),
            optional_smallint(row.auto_unique_value),
            text(row.local_type_name),
            optional_smallint(row.minimum_scale),
            optional_smallint(row.maximum_scale),
            smallint(row.sql_data_type),
            optional_smallint(row.sql_datetime_sub),
            optional_smallint(row.num_prec_radix),
            optional_smallint(row.interval_precision),
        ],
        bookmark: 0,
    }
}

fn text(value: &str) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Text(value.to_owned())),
        }),
    }
}

fn integer(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

fn smallint(value: SQLSMALLINT) -> Cell {
    integer(i64::from(value))
}

fn optional_text(value: Option<&str>) -> Cell {
    value.map_or_else(null, text)
}

fn optional_smallint(value: Option<SQLSMALLINT>) -> Cell {
    value.map_or_else(null, smallint)
}

fn null() -> Cell {
    Cell {
        null: true,
        value: None,
    }
}

/// Whether `data_type` is a valid ODBC SQL type identifier (`SQL Data Types`
/// in Appendix D) that this driver does not necessarily support. The ODBC 2.x
/// date/time aliases (9, 10, 11) are included, as are the ODBC 2.x interval
/// aliases `-92..=-80` (`um/sqlext.h` under `ODBCVER < 0x0300`), because the
/// driver accepts `SQL_OV_ODBC2`. The ODBC 3.x interval concise types are
/// 101–113; the ODBC 3.5 UTC datetime/time types are 144/145.
fn is_valid_sql_type(data_type: SQLSMALLINT) -> bool {
    matches!(
        data_type,
        1..=12 | -11..=-1 | -92..=-80 | 91..=93 | 101..=113 | 144 | 145
    )
}

/// Build the catalog result for `DataType`.
///
/// A valid type the driver does not support yields the same 19 columns with no
/// rows; a value that is neither `SQL_ALL_TYPES`, a valid ODBC SQL type, nor a
/// driver-specific type is [`TypeInfoError::InvalidType`].
pub fn get_type_info(data_type: SQLSMALLINT) -> Result<TypeInfo, TypeInfoError> {
    let basic_types = &BASIC;
    let mut rows: Vec<Row> = if data_type == SQL_ALL_TYPES {
        basic_types.iter().map(row).collect()
    } else if let Some(basic) = basic_types
        .iter()
        .find(|basic| basic.data_type == data_type)
    {
        vec![row(basic)]
    } else if is_valid_sql_type(data_type) {
        Vec::new()
    } else {
        return Err(TypeInfoError::InvalidType(data_type));
    };
    // A static catalog snapshot reports the same 1-based position bookmarks a
    // sidecar snapshot does; the host serves the positioning from this page.
    for (index, catalog_row) in rows.iter_mut().enumerate() {
        catalog_row.bookmark = index as u64 + 1;
    }

    let row_count = rows.len() as u64;
    Ok(TypeInfo {
        result: ResultMeta { columns: columns() },
        // The catalog result is complete in one page; no fetch round-trip is
        // needed. A static cursor records the materialized snapshot's total
        // and first row.
        page: Page {
            rows,
            has_more: false,
            first_row: if row_count == 0 { 0 } else { 1 },
            row_count,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::result_set::CursorStep;

    fn cell_text(cell: &Cell) -> Option<&str> {
        match &cell.value {
            Some(Value {
                kind: Some(value::Kind::Text(text)),
            }) => Some(text),
            _ => None,
        }
    }

    fn cell_integer(cell: &Cell) -> Option<i64> {
        match &cell.value {
            Some(Value {
                kind: Some(value::Kind::Integer(integer)),
            }) => Some(*integer),
            _ => None,
        }
    }

    fn data_types(page: &Page) -> Vec<i64> {
        page.rows
            .iter()
            .map(|row| cell_integer(&row.cells[1]).expect("DATA_TYPE is an integer"))
            .collect()
    }

    #[test]
    fn all_types_returns_the_nineteen_columns_and_eighteen_ordered_rows() {
        let catalog = get_type_info(SQL_ALL_TYPES).expect("all types");

        let names: Vec<&str> = catalog
            .result
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "TYPE_NAME",
                "DATA_TYPE",
                "COLUMN_SIZE",
                "LITERAL_PREFIX",
                "LITERAL_SUFFIX",
                "CREATE_PARAMS",
                "NULLABLE",
                "CASE_SENSITIVE",
                "SEARCHABLE",
                "UNSIGNED_ATTRIBUTE",
                "FIXED_PREC_SCALE",
                "AUTO_UNIQUE_VALUE",
                "LOCAL_TYPE_NAME",
                "MINIMUM_SCALE",
                "MAXIMUM_SCALE",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "NUM_PREC_RADIX",
                "INTERVAL_PRECISION",
            ]
        );
        assert!(!catalog.page.has_more);
        assert_eq!(
            data_types(&catalog.page),
            [
                -9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93
            ]
        );
        let bookmarks: Vec<u64> = catalog.page.rows.iter().map(|row| row.bookmark).collect();
        assert_eq!(bookmarks, (1..=18).collect::<Vec<u64>>());
        let type_names: Vec<Option<&str>> = catalog
            .page
            .rows
            .iter()
            .map(|row| cell_text(&row.cells[0]))
            .collect();
        assert_eq!(
            type_names,
            [
                Some("wvarchar"),
                Some("wchar"),
                Some("bit"),
                Some("bigint"),
                Some("varbinary"),
                Some("char"),
                Some("decimal"),
                Some("integer"),
                Some("smallint"),
                Some("real"),
                Some("double precision"),
                Some("date"),
                Some("time"),
                Some("timestamp"),
                Some("varchar"),
                Some("date"),
                Some("time"),
                Some("timestamp"),
            ]
        );
    }

    #[test]
    fn the_column_types_follow_the_reference() {
        let catalog = get_type_info(SQL_ALL_TYPES).expect("all types");
        let types: Vec<i32> = catalog
            .result
            .columns
            .iter()
            .map(|column| column.type_code)
            .collect();
        assert_eq!(
            types,
            [12, 5, 4, 12, 12, 12, 5, 5, 5, 5, 5, 5, 12, 5, 5, 5, 5, 4, 5,]
        );
    }

    #[test]
    fn a_basic_type_returns_only_its_own_row() {
        for (data_type, type_name) in [
            (SQL_WVARCHAR, "wvarchar"),
            (SQL_WCHAR, "wchar"),
            (SQL_BIT, "bit"),
            (SQL_BIGINT, "bigint"),
            (SQL_VARBINARY, "varbinary"),
            (SQL_CHAR, "char"),
            (SQL_DECIMAL, "decimal"),
            (SQL_INTEGER, "integer"),
            (SQL_SMALLINT, "smallint"),
            (SQL_REAL, "real"),
            (SQL_DOUBLE, "double precision"),
            (SQL_DATE, "date"),
            (SQL_TIME, "time"),
            (SQL_TIMESTAMP, "timestamp"),
            (SQL_VARCHAR, "varchar"),
            (SQL_TYPE_DATE, "date"),
            (SQL_TYPE_TIME, "time"),
            (SQL_TYPE_TIMESTAMP, "timestamp"),
        ] {
            let catalog = get_type_info(data_type).expect("basic type");
            assert_eq!(catalog.page.rows.len(), 1, "type {data_type}");
            let row = &catalog.page.rows[0];
            assert_eq!(cell_text(&row.cells[0]), Some(type_name));
            assert_eq!(cell_integer(&row.cells[1]), Some(i64::from(data_type)));
            assert_eq!(row.bookmark, 1);
        }
    }

    #[test]
    fn the_approximate_numeric_rows_report_binary_precision() {
        for (data_type, column_size) in [(SQL_REAL, 24), (SQL_DOUBLE, 53)] {
            let catalog = get_type_info(data_type).expect("approximate type");
            let row = &catalog.page.rows[0];
            assert_eq!(cell_integer(&row.cells[2]), Some(column_size));
            assert_eq!(cell_integer(&row.cells[17]), Some(2));
            assert_eq!(cell_integer(&row.cells[9]), None);
            assert_eq!(cell_integer(&row.cells[11]), None);
        }
    }

    #[test]
    fn a_valid_unsupported_type_returns_an_empty_result_set() {
        for data_type in [2, 6, 101, 144, -80, -92] {
            let catalog = get_type_info(data_type).expect("valid type");
            assert_eq!(catalog.result.columns.len(), 19, "type {data_type}");
            assert!(catalog.page.rows.is_empty(), "type {data_type}");
            assert!(!catalog.page.has_more);
        }
    }

    #[test]
    fn columns_returns_the_nineteen_host_domain_columns_in_reference_order() {
        let catalog = get_type_info(SQL_ALL_TYPES).expect("all types");
        let columns = catalog.columns();
        assert_eq!(columns.len(), 19);
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TYPE_NAME",
                "DATA_TYPE",
                "COLUMN_SIZE",
                "LITERAL_PREFIX",
                "LITERAL_SUFFIX",
                "CREATE_PARAMS",
                "NULLABLE",
                "CASE_SENSITIVE",
                "SEARCHABLE",
                "UNSIGNED_ATTRIBUTE",
                "FIXED_PREC_SCALE",
                "AUTO_UNIQUE_VALUE",
                "LOCAL_TYPE_NAME",
                "MINIMUM_SCALE",
                "MAXIMUM_SCALE",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "NUM_PREC_RADIX",
                "INTERVAL_PRECISION",
            ]
        );
        let types: Vec<i32> = columns.iter().map(|column| column.type_code).collect();
        assert_eq!(
            types,
            [12, 5, 4, 12, 12, 12, 5, 5, 5, 5, 5, 5, 12, 5, 5, 5, 5, 4, 5]
        );
    }

    #[test]
    fn is_empty_reflects_whether_the_catalog_has_rows() {
        assert!(!get_type_info(SQL_ALL_TYPES).expect("all types").is_empty());
        assert!(
            !get_type_info(SQL_INTEGER)
                .expect("supported type")
                .is_empty()
        );
        for data_type in [2, 6, 101, 144, -80, -92] {
            assert!(
                get_type_info(data_type).expect("valid type").is_empty(),
                "type {data_type}"
            );
        }
    }

    #[test]
    fn into_result_set_builds_the_catalog_with_cursor_type_and_limit() {
        for cursor_type in [CursorType::ForwardOnly, CursorType::Static] {
            let catalog = get_type_info(SQL_ALL_TYPES).expect("all types");
            let expected_columns = catalog.columns();
            let mut result_set = catalog.into_result_set(1, cursor_type).expect("result set");
            assert_eq!(result_set.cursor_type, cursor_type);
            assert_eq!(result_set.columns(), expected_columns);
            assert_eq!(result_set.columns().len(), 19);
            assert_eq!(result_set.cursor.advance(), CursorStep::Row);
            assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        }
    }

    #[test]
    fn an_invalid_type_is_rejected() {
        for data_type in [9999, -12, 100, 143, 146, -100] {
            assert!(
                matches!(
                    get_type_info(data_type),
                    Err(TypeInfoError::InvalidType(value)) if value == data_type
                ),
                "type {data_type} should be invalid"
            );
        }
    }

    #[test]
    fn the_timestamp_rows_report_the_datetime_family_and_subcode() {
        for data_type in [SQL_TIMESTAMP, SQL_TYPE_TIMESTAMP] {
            let catalog = get_type_info(data_type).expect("timestamp");
            let row = &catalog.page.rows[0];
            assert_eq!(cell_integer(&row.cells[15]), Some(i64::from(SQL_DATETIME)));
            assert_eq!(
                cell_integer(&row.cells[16]),
                Some(i64::from(SQL_CODE_TIMESTAMP))
            );
            assert_eq!(cell_integer(&row.cells[2]), Some(23));
            assert_eq!(cell_integer(&row.cells[13]), Some(3));
            assert_eq!(cell_integer(&row.cells[14]), Some(3));
        }
    }
}
