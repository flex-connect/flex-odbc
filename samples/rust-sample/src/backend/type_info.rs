use crate::model::{
    CancelFlag, ColumnSpec, DataCell, DataPage, DataRow, PageProvider, ResultSchema,
};

const SQL_WVARCHAR: i32 = -9;
const SQL_WCHAR: i32 = -8;
const SQL_BIT: i32 = -7;
const SQL_BIGINT: i32 = -5;
const SQL_VARBINARY: i32 = -3;
const SQL_CHAR: i32 = 1;
const SQL_DECIMAL: i32 = 3;
const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_REAL: i32 = 7;
const SQL_DOUBLE: i32 = 8;
const SQL_DATE: i32 = 9;
const SQL_TIME: i32 = 10;
const SQL_TIMESTAMP: i32 = 11;
const SQL_VARCHAR: i32 = 12;
const SQL_TYPE_DATE: i32 = 91;
const SQL_TYPE_TIME: i32 = 92;
const SQL_TYPE_TIMESTAMP: i32 = 93;
const SQL_DATETIME: i32 = 9;
const SQL_CODE_DATE: i64 = 1;
const SQL_CODE_TIME: i64 = 2;
const SQL_CODE_TIMESTAMP: i64 = 3;

/// The 19 reference columns of a `SQLGetTypeInfo` result set (ADR 0026
/// decision 3).
pub fn type_info_schema() -> ResultSchema {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| {
        ColumnSpec::new(name, type_code, column_size, 0, nullable)
    };
    ResultSchema::new(vec![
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
    ])
}

/// One type-info row in reference column order.
#[allow(clippy::too_many_arguments)]
fn row(
    type_name: &str,
    data_type: i32,
    column_size: i64,
    literal_prefix: Option<&str>,
    literal_suffix: Option<&str>,
    create_params: Option<&str>,
    searchable: i64,
    unsigned_attribute: Option<i64>,
    auto_unique_value: Option<i64>,
    minimum_scale: Option<i64>,
    maximum_scale: Option<i64>,
    sql_data_type: i32,
    sql_datetime_sub: Option<i64>,
    num_prec_radix: Option<i64>,
) -> DataRow {
    let text = |value: Option<&str>| value.map_or_else(DataCell::null, DataCell::text);
    let integer = |value: Option<i64>| value.map_or_else(DataCell::null, DataCell::integer);
    DataRow::new(vec![
        DataCell::text(type_name),
        DataCell::integer(i64::from(data_type)),
        DataCell::integer(column_size),
        text(literal_prefix),
        text(literal_suffix),
        text(create_params),
        DataCell::integer(1),
        DataCell::integer(0),
        DataCell::integer(searchable),
        integer(unsigned_attribute),
        DataCell::integer(0),
        integer(auto_unique_value),
        DataCell::text(type_name),
        integer(minimum_scale),
        integer(maximum_scale),
        DataCell::integer(i64::from(sql_data_type)),
        integer(sql_datetime_sub),
        integer(num_prec_radix),
        DataCell::null(),
    ])
}

/// The backend's published types in `DATA_TYPE`, then `TYPE_NAME` order. The
/// datetime family follows the effective ODBC version (ADR 0026 decision 4).
#[allow(clippy::too_many_lines)]
fn type_info_rows(odbc_version: i32) -> Vec<DataRow> {
    let mut rows = vec![
        row(
            "wvarchar",
            SQL_WVARCHAR,
            4000,
            Some("'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_WVARCHAR,
            None,
            None,
        ),
        row(
            "wchar",
            SQL_WCHAR,
            4000,
            Some("'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_WCHAR,
            None,
            None,
        ),
        row(
            "bit",
            SQL_BIT,
            1,
            None,
            None,
            None,
            2,
            None,
            None,
            Some(0),
            Some(0),
            SQL_BIT,
            None,
            None,
        ),
        row(
            "bigint",
            SQL_BIGINT,
            19,
            None,
            None,
            None,
            2,
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            SQL_BIGINT,
            None,
            Some(10),
        ),
        row(
            "varbinary",
            SQL_VARBINARY,
            8000,
            Some("X'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_VARBINARY,
            None,
            None,
        ),
        row(
            "char",
            SQL_CHAR,
            8000,
            Some("'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_CHAR,
            None,
            None,
        ),
        row(
            "decimal",
            SQL_DECIMAL,
            38,
            None,
            None,
            Some("precision,scale"),
            2,
            Some(0),
            Some(0),
            Some(0),
            Some(38),
            SQL_DECIMAL,
            None,
            Some(10),
        ),
        row(
            "integer",
            SQL_INTEGER,
            10,
            None,
            None,
            None,
            2,
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            SQL_INTEGER,
            None,
            Some(10),
        ),
        row(
            "smallint",
            SQL_SMALLINT,
            5,
            None,
            None,
            None,
            2,
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            SQL_SMALLINT,
            None,
            Some(10),
        ),
        row(
            "real",
            SQL_REAL,
            24,
            None,
            None,
            None,
            2,
            None,
            None,
            None,
            None,
            SQL_REAL,
            None,
            Some(2),
        ),
        row(
            "double precision",
            SQL_DOUBLE,
            53,
            None,
            None,
            None,
            2,
            None,
            None,
            None,
            None,
            SQL_DOUBLE,
            None,
            Some(2),
        ),
    ];
    let (date_code, time_code, timestamp_code) = if odbc_version == 2 {
        (SQL_DATE, SQL_TIME, SQL_TIMESTAMP)
    } else {
        (SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP)
    };
    let datetime = [
        row(
            "date",
            date_code,
            10,
            Some("'"),
            Some("'"),
            None,
            3,
            None,
            None,
            None,
            None,
            SQL_DATETIME,
            Some(SQL_CODE_DATE),
            None,
        ),
        row(
            "time",
            time_code,
            8,
            Some("'"),
            Some("'"),
            None,
            3,
            None,
            None,
            Some(0),
            Some(3),
            SQL_DATETIME,
            Some(SQL_CODE_TIME),
            None,
        ),
        row(
            "timestamp",
            timestamp_code,
            23,
            Some("'"),
            Some("'"),
            None,
            3,
            None,
            None,
            Some(3),
            Some(3),
            SQL_DATETIME,
            Some(SQL_CODE_TIMESTAMP),
            None,
        ),
    ];
    if odbc_version == 2 {
        rows.extend(datetime);
        rows.push(row(
            "varchar",
            SQL_VARCHAR,
            8000,
            Some("'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_VARCHAR,
            None,
            None,
        ));
    } else {
        rows.push(row(
            "varchar",
            SQL_VARCHAR,
            8000,
            Some("'"),
            Some("'"),
            Some("length"),
            3,
            None,
            None,
            None,
            None,
            SQL_VARCHAR,
            None,
            None,
        ));
        rows.extend(datetime);
    }
    rows
}

fn valid_type(data_type: i32) -> bool {
    matches!(
        data_type,
        1..=12 | -11..=-1 | -92..=-80 | 91..=93 | 101..=113 | 144 | 145
    )
}

fn row_data_type(row: &DataRow) -> Option<i32> {
    match row.cells.get(1) {
        Some(DataCell::Integer(value)) => Some(i32::try_from(*value).ok()?),
        _ => None,
    }
}

/// Apply `DataType` filtering: `SQL_ALL_TYPES` returns every published row, a
/// published type returns its row(s), a valid ODBC type the backend does not
/// publish returns an empty result, and any other value is `HY004`.
pub fn filtered_type_info(data_type: i32, odbc_version: i32) -> Result<Vec<DataRow>, ()> {
    let rows = type_info_rows(odbc_version);
    if data_type == 0 {
        return Ok(rows);
    }
    let matched: Vec<DataRow> = rows
        .into_iter()
        .filter(|row| row_data_type(row) == Some(data_type))
        .collect();
    if !matched.is_empty() {
        return Ok(matched);
    }
    if valid_type(data_type) {
        Ok(Vec::new())
    } else {
        Err(())
    }
}

/// Serves a retained type-info table by absolute row for both forward-only and
/// static-snapshot fetches.
#[derive(Debug)]
pub struct TypeInfoPageProvider {
    rows: Vec<DataRow>,
}

impl TypeInfoPageProvider {
    pub fn new(rows: Vec<DataRow>) -> Self {
        Self { rows }
    }
}

impl PageProvider for TypeInfoPageProvider {
    fn row_count(&self) -> Option<usize> {
        Some(self.rows.len())
    }

    fn fetch_page(&mut self, start: usize, size: usize, cancel: &CancelFlag) -> Option<DataPage> {
        let total = self.rows.len();
        let end = start.saturating_add(size).min(total);
        let mut rows = Vec::new();
        if start < total {
            for row in &self.rows[start..end] {
                if cancel.is_cancelled() {
                    return None;
                }
                rows.push(row.clone());
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        Some(DataPage {
            has_more: end < total,
            rows,
            ..Default::default()
        })
    }

    fn release(&mut self) {}
}
