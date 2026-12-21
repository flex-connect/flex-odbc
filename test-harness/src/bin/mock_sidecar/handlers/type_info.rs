use crate::*;

const SQL_WCHAR: i32 = -8;
const SQL_BIGINT: i32 = -5;
const SQL_VARBINARY: i32 = -3;
const SQL_REAL: i32 = 7;
const SQL_DATE: i32 = 9;
const SQL_TIME: i32 = 10;
const SQL_TIMESTAMP: i32 = 11;
const SQL_DATETIME: i32 = 9;
const SQL_CODE_DATE: i64 = 1;
const SQL_CODE_TIME: i64 = 2;
const SQL_CODE_TIMESTAMP: i64 = 3;

/// A driver-specific type code the distinct-table mode publishes alongside
/// the ODBC rows (ADR 0026 Slice 1 test plan).
pub(crate) const DRIVER_SPECIFIC_TYPE: i32 = 5000;
/// Extra driver-specific rows the distinct-table mode adds above one page.
const DISTINCT_ROWS: usize = 520;

/// The 19 reference columns of a `SQLGetTypeInfo` result set (ADR 0026
/// decision 3), in reference order.
pub(crate) fn type_info_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64, nullable: bool| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable,
        nullability: known_nullability(nullable),
        detail: None,
    };
    ResultMeta {
        columns: vec![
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
        ],
    }
}

/// One mock type-info row, matching the host fallback table's attributes for
/// the shared types (ADR 0026 decision 4).
struct TypeInfoEntry {
    type_name: String,
    data_type: i32,
    column_size: i64,
    literal_prefix: Option<&'static str>,
    literal_suffix: Option<&'static str>,
    create_params: Option<&'static str>,
    nullable: i64,
    case_sensitive: i64,
    searchable: i64,
    unsigned_attribute: Option<i64>,
    fixed_prec_scale: i64,
    auto_unique_value: Option<i64>,
    local_type_name: String,
    minimum_scale: Option<i64>,
    maximum_scale: Option<i64>,
    sql_data_type: i32,
    sql_datetime_sub: Option<i64>,
    num_prec_radix: Option<i64>,
    interval_precision: Option<i64>,
}

/// The fields every entry shares: nullable, case-insensitive, fixed-precision-
/// scale 0, a single-quote literal suffix, and no interval precision.
fn entry(type_name: &str, data_type: i32) -> TypeInfoEntry {
    TypeInfoEntry {
        type_name: type_name.to_owned(),
        data_type,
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
        local_type_name: type_name.to_owned(),
        minimum_scale: None,
        maximum_scale: None,
        sql_data_type: data_type,
        sql_datetime_sub: None,
        num_prec_radix: None,
        interval_precision: None,
    }
}

fn type_info_entries(odbc_version: i32) -> Vec<TypeInfoEntry> {
    let mut entries = vec![
        TypeInfoEntry {
            column_size: 4000,
            literal_prefix: Some("'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry("wvarchar", SQL_WVARCHAR)
        },
        TypeInfoEntry {
            column_size: 4000,
            literal_prefix: Some("'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry("wchar", SQL_WCHAR)
        },
        TypeInfoEntry {
            column_size: 1,
            literal_suffix: None,
            searchable: 2,
            minimum_scale: Some(0),
            maximum_scale: Some(0),
            ..entry("bit", SQL_BIT)
        },
        TypeInfoEntry {
            column_size: 19,
            literal_suffix: None,
            searchable: 2,
            unsigned_attribute: Some(0),
            auto_unique_value: Some(0),
            minimum_scale: Some(0),
            maximum_scale: Some(0),
            num_prec_radix: Some(10),
            ..entry("bigint", SQL_BIGINT)
        },
        TypeInfoEntry {
            column_size: 8000,
            literal_prefix: Some("X'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry("varbinary", SQL_VARBINARY)
        },
        TypeInfoEntry {
            column_size: 8000,
            literal_prefix: Some("'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry("char", SQL_CHAR)
        },
        TypeInfoEntry {
            column_size: 38,
            literal_suffix: None,
            create_params: Some("precision,scale"),
            searchable: 2,
            unsigned_attribute: Some(0),
            auto_unique_value: Some(0),
            minimum_scale: Some(0),
            maximum_scale: Some(38),
            num_prec_radix: Some(10),
            ..entry("decimal", SQL_DECIMAL)
        },
        TypeInfoEntry {
            column_size: 10,
            literal_suffix: None,
            searchable: 2,
            unsigned_attribute: Some(0),
            auto_unique_value: Some(0),
            minimum_scale: Some(0),
            maximum_scale: Some(0),
            num_prec_radix: Some(10),
            ..entry("integer", SQL_INTEGER)
        },
        TypeInfoEntry {
            column_size: 5,
            literal_suffix: None,
            searchable: 2,
            unsigned_attribute: Some(0),
            auto_unique_value: Some(0),
            minimum_scale: Some(0),
            maximum_scale: Some(0),
            num_prec_radix: Some(10),
            ..entry("smallint", SQL_SMALLINT)
        },
        TypeInfoEntry {
            column_size: 24,
            literal_suffix: None,
            searchable: 2,
            num_prec_radix: Some(2),
            ..entry("real", SQL_REAL)
        },
        TypeInfoEntry {
            column_size: 53,
            literal_suffix: None,
            searchable: 2,
            num_prec_radix: Some(2),
            ..entry("double precision", SQL_DOUBLE)
        },
        TypeInfoEntry {
            column_size: 8000,
            literal_prefix: Some("'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry("varchar", SQL_VARCHAR)
        },
    ];
    // Appendix D assigns the datetime codes by ODBC version; the backend owns
    // the family (ADR 0026 decision 4).
    let (date_code, time_code, timestamp_code) = if odbc_version == 2 {
        (SQL_DATE, SQL_TIME, SQL_TIMESTAMP)
    } else {
        (SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP)
    };
    entries.extend([
        TypeInfoEntry {
            column_size: 10,
            literal_prefix: Some("'"),
            searchable: 3,
            sql_data_type: SQL_DATETIME,
            sql_datetime_sub: Some(SQL_CODE_DATE),
            ..entry("date", date_code)
        },
        TypeInfoEntry {
            column_size: 8,
            literal_prefix: Some("'"),
            searchable: 3,
            minimum_scale: Some(0),
            maximum_scale: Some(3),
            sql_data_type: SQL_DATETIME,
            sql_datetime_sub: Some(SQL_CODE_TIME),
            ..entry("time", time_code)
        },
        TypeInfoEntry {
            column_size: 23,
            literal_prefix: Some("'"),
            searchable: 3,
            minimum_scale: Some(3),
            maximum_scale: Some(3),
            sql_data_type: SQL_DATETIME,
            sql_datetime_sub: Some(SQL_CODE_TIMESTAMP),
            ..entry("timestamp", timestamp_code)
        },
    ]);
    entries
}

/// Add the distinct-table mode's driver-specific rows and sort the full list
/// by `DATA_TYPE`, then `TYPE_NAME`, both ascending.
fn distinct_entries(odbc_version: i32) -> Vec<TypeInfoEntry> {
    let mut entries = type_info_entries(odbc_version);
    for index in 0..DISTINCT_ROWS {
        entries.push(TypeInfoEntry {
            column_size: 255,
            literal_prefix: Some("'"),
            create_params: Some("length"),
            searchable: 3,
            ..entry(&format!("mock_type_{index:03}"), DRIVER_SPECIFIC_TYPE)
        });
    }
    entries.sort_by(|left, right| {
        left.data_type
            .cmp(&right.data_type)
            .then_with(|| left.type_name.cmp(&right.type_name))
    });
    entries
}

fn type_info_row(entry: &TypeInfoEntry) -> Row {
    let optional_text = |value: Option<&str>| value.map_or_else(null_cell, text_cell);
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(&entry.type_name),
            integer_cell(i64::from(entry.data_type)),
            integer_cell(entry.column_size),
            optional_text(entry.literal_prefix),
            optional_text(entry.literal_suffix),
            optional_text(entry.create_params),
            integer_cell(entry.nullable),
            integer_cell(entry.case_sensitive),
            integer_cell(entry.searchable),
            optional_integer(entry.unsigned_attribute),
            integer_cell(entry.fixed_prec_scale),
            optional_integer(entry.auto_unique_value),
            text_cell(&entry.local_type_name),
            optional_integer(entry.minimum_scale),
            optional_integer(entry.maximum_scale),
            integer_cell(i64::from(entry.sql_data_type)),
            optional_integer(entry.sql_datetime_sub),
            optional_integer(entry.num_prec_radix),
            optional_integer(entry.interval_precision),
        ],
    }
}

/// The valid ODBC SQL type set the driver accepts (the host's
/// `is_valid_sql_type` set; ADR 0026 decision 3).
pub(crate) fn valid_type(data_type: i32) -> bool {
    matches!(
        data_type,
        1..=12 | -11..=-1 | -92..=-80 | 91..=93 | 101..=113 | 144 | 145
    )
}

/// The mock's default type-info table for the effective ODBC version, before
/// filtering. Exposed for unit tests that pin the table and ordering.
pub(crate) fn type_info_table(odbc_version: i32, distinct: bool) -> Vec<Row> {
    let entries = if distinct {
        distinct_entries(odbc_version)
    } else {
        let mut entries = type_info_entries(odbc_version);
        entries.sort_by(|left, right| {
            left.data_type
                .cmp(&right.data_type)
                .then_with(|| left.type_name.cmp(&right.type_name))
        });
        entries
    };
    entries.iter().map(type_info_row).collect()
}

/// Apply `DataType` filtering: `SQL_ALL_TYPES` returns every published row, a
/// published type returns its row(s), a valid ODBC type the backend does not
/// publish returns an empty result, and any other value is `HY004`.
pub(crate) fn filtered_type_info(
    data_type: i32,
    odbc_version: i32,
    distinct: bool,
) -> Result<Vec<Row>, ()> {
    let rows = type_info_table(odbc_version, distinct);
    if data_type == 0 {
        return Ok(rows);
    }
    let matched: Vec<Row> = rows
        .into_iter()
        .filter(|row| match row.cells.get(1) {
            Some(cell) => {
                cell.value
                    .as_ref()
                    .and_then(|value| match value.kind.as_ref() {
                        Some(value::Kind::Integer(value)) => Some(*value as i32),
                        _ => None,
                    })
                    == Some(data_type)
            }
            None => false,
        })
        .collect();
    if !matched.is_empty() {
        return Ok(matched);
    }
    if valid_type(data_type) || (distinct && data_type == DRIVER_SPECIFIC_TYPE) {
        Ok(Vec::new())
    } else {
        Err(())
    }
}

/// A non-empty page whose `first_row` is not the requested start (row 1 for an
/// execute reply), so a static cursor must reject it.
fn malformed_static_page() -> Page {
    Page {
        rows: vec![type_info_row(&type_info_entries(3)[0])],
        has_more: false,
        first_row: 5,
        row_count: 1,
    }
}

/// A successful reply whose column metadata carries an invalid nullability
/// and whose page is malformed for a static cursor, so the host must reject it
/// as `HY000` and clear its local state.
pub(crate) fn type_info_malformed_reply(request_id: u64, connection_id: u64) -> Response {
    let mut result = type_info_result();
    if let Some(column) = result.columns.first_mut() {
        column.nullability = Some(99);
    }
    operation_with_status(
        request_id,
        OperationStatus::Success,
        "",
        "",
        connection_id,
        Some(result),
        Some(malformed_static_page()),
    )
}

/// A successful reply with valid column metadata and a page that is malformed
/// for a static cursor, so the host's static-page guard rejects it as `HY000`
/// and clears its local state.
pub(crate) fn type_info_malformed_static_reply(request_id: u64, connection_id: u64) -> Response {
    operation_with_status(
        request_id,
        OperationStatus::Success,
        "",
        "",
        connection_id,
        Some(type_info_result()),
        Some(malformed_static_page()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integer_cell_value(cell: &Cell) -> Option<i64> {
        match cell.value.as_ref()?.kind.as_ref()? {
            value::Kind::Integer(value) => Some(*value),
            _ => None,
        }
    }

    fn text_cell_value(cell: &Cell) -> Option<&str> {
        match cell.value.as_ref()?.kind.as_ref()? {
            value::Kind::Text(value) => Some(value),
            _ => None,
        }
    }

    fn data_types(rows: &[Row]) -> Vec<i64> {
        rows.iter()
            .map(|row| integer_cell_value(&row.cells[1]).expect("DATA_TYPE integer"))
            .collect()
    }

    fn type_names(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .map(|row| text_cell_value(&row.cells[0]).expect("TYPE_NAME text"))
            .collect()
    }

    #[test]
    fn type_info_table_odbc3_has_fifteen_rows_in_order() {
        let rows = type_info_table(3, false);
        assert_eq!(
            data_types(&rows),
            vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 12, 91, 92, 93]
        );
        assert_eq!(
            type_names(&rows),
            vec![
                "wvarchar",
                "wchar",
                "bit",
                "bigint",
                "varbinary",
                "char",
                "decimal",
                "integer",
                "smallint",
                "real",
                "double precision",
                "varchar",
                "date",
                "time",
                "timestamp",
            ]
        );
    }

    #[test]
    fn type_info_table_odbc2_has_fifteen_rows_and_binary_precision() {
        let rows = type_info_table(2, false);
        assert_eq!(
            data_types(&rows),
            vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12]
        );
        let column_size = |data_type: i64| {
            let row = rows
                .iter()
                .find(|row| integer_cell_value(&row.cells[1]) == Some(data_type))
                .expect("row");
            integer_cell_value(&row.cells[2]).expect("COLUMN_SIZE integer")
        };
        assert_eq!(column_size(7), 24);
        assert_eq!(column_size(8), 53);
    }

    #[test]
    fn filtered_type_info_filters_and_validates() {
        assert_eq!(filtered_type_info(0, 3, false).expect("all").len(), 15);
        let integer = filtered_type_info(4, 3, false).expect("integer");
        assert_eq!(data_types(&integer), vec![4]);
        assert_eq!(type_names(&integer), vec!["integer"]);
        for valid_unsupported in [101, -80, 144, 6, -6] {
            assert!(
                filtered_type_info(valid_unsupported, 3, false)
                    .expect("valid unsupported")
                    .is_empty(),
                "type {valid_unsupported} is valid but unpublished"
            );
        }
        assert!(filtered_type_info(9999, 3, false).is_err());
    }

    #[test]
    fn distinct_type_info_table_is_ordered_and_paginates() {
        let rows = type_info_table(3, true);
        assert_eq!(rows.len(), 15 + DISTINCT_ROWS);
        let types = data_types(&rows);
        assert!(types.windows(2).all(|pair| pair[0] <= pair[1]));
        let driver_rows = filtered_type_info(DRIVER_SPECIFIC_TYPE, 3, true).expect("driver type");
        assert_eq!(driver_rows.len(), DISTINCT_ROWS);
        assert_eq!(type_names(&driver_rows)[0], "mock_type_000");
        assert_eq!(
            type_names(&driver_rows)[DISTINCT_ROWS - 1],
            format!("mock_type_{:03}", DISTINCT_ROWS - 1)
        );
        let mut cursor = CatalogCursor { rows, next: 0 };
        let first = cursor.take_page(500, 0);
        assert_eq!(first.rows.len(), 500);
        assert!(first.has_more);
        assert_eq!(first.first_row, 1);
        assert_eq!(first.row_count, (15 + DISTINCT_ROWS) as u64);
        let second = cursor.take_page(500, 0);
        assert_eq!(second.rows.len(), DISTINCT_ROWS - 485);
        assert!(!second.has_more);
        assert_eq!(second.first_row, 501);
    }

    #[test]
    fn malformed_type_info_reply_is_invalid() {
        let response = type_info_malformed_reply(1, 1);
        let Some(response::Body::Operation(operation)) = response.body else {
            panic!("operation response");
        };
        let result = operation.result.expect("result");
        assert_eq!(result.columns[0].nullability, Some(99));
        let page = operation.page.expect("page");
        assert_eq!((page.first_row, page.row_count), (5, 1));
    }

    #[test]
    fn malformed_static_type_info_reply_keeps_valid_columns() {
        let response = type_info_malformed_static_reply(1, 1);
        let Some(response::Body::Operation(operation)) = response.body else {
            panic!("operation response");
        };
        let result = operation.result.expect("result");
        assert!(
            result
                .columns
                .iter()
                .all(|column| column.nullability != Some(99))
        );
        let page = operation.page.expect("page");
        assert_eq!((page.first_row, page.row_count), (5, 1));
    }
}
