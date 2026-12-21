use crate::*;

/// The five reference columns of a `SQLTables` result set.
pub(crate) fn tables_result() -> ResultMeta {
    let column = |name: &str, type_code: i32, column_size: u64| Column {
        name: name.to_owned(),
        type_code,
        column_size,
        decimal_digits: 0,
        nullable: true,
        nullability: known_nullability(true),
        detail: None,
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128),
            column("TABLE_NAME", SQL_WVARCHAR, 128),
            column("TABLE_TYPE", SQL_VARCHAR, 32),
            column("REMARKS", SQL_VARCHAR, 254),
        ],
    }
}

pub(crate) fn null_cell() -> Cell {
    Cell {
        null: true,
        ..Default::default()
    }
}

pub(crate) fn text_cell(text: &str) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Text(text.to_owned())),
        }),
    }
}

/// One table row: the sample catalog and schema, name, type, NULL remarks.
pub(crate) fn table_row(name: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            text_cell(SAMPLE_SCHEMA),
            text_cell(name),
            text_cell(TABLE_TYPE),
            null_cell(),
        ],
    }
}

/// SQL LIKE matching: `%` is zero or more characters and `_` is exactly one.
pub(crate) fn like(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut matches = vec![vec![false; text.len() + 1]; pattern.len() + 1];
    matches[0][0] = true;
    for index in 1..=pattern.len() {
        if pattern[index - 1] == '%' {
            matches[index][0] = matches[index - 1][0];
        }
    }
    for index in 1..=pattern.len() {
        for position in 1..=text.len() {
            matches[index][position] = match pattern[index - 1] {
                '%' => matches[index - 1][position] || matches[index][position - 1],
                '_' => matches[index - 1][position - 1],
                literal => matches[index - 1][position - 1] && literal == text[position - 1],
            };
        }
    }
    matches[pattern.len()][text.len()]
}

/// Whether a table name matches the table filter. A null filter is
/// unconstrained; a zero-length filter matches only the empty name.
pub(crate) fn table_name_matches(filter: &Option<String>, name: &str) -> bool {
    pattern_matches(filter, name)
}

/// Whether a name matches a string search pattern. A null filter is
/// unconstrained; a zero-length pattern matches only the empty name; `%` and
/// `_` are wildcards.
pub(crate) fn pattern_matches(filter: &Option<String>, name: &str) -> bool {
    match filter {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

/// Whether a name matches a literal value argument. A null filter is
/// unconstrained; `%` and `_` match themselves.
pub(crate) fn literal_matches(filter: &Option<String>, name: &str) -> bool {
    match filter {
        None => true,
        Some(value) => value == name,
    }
}

/// The mock's procedures have no catalog, so only a null catalog filter
/// matches.
pub(crate) fn catalog_or_schema_matches(filter: &Option<String>) -> bool {
    filter.is_none()
}

/// Whether a catalog filter selects the sample catalog. A null filter is
/// unconstrained; the captured catalog name matches the sample catalog; the
/// empty literal keeps its meaning (the sample has no empty-named catalog).
pub(crate) fn catalog_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value == SAMPLE_CATALOG,
    }
}

/// Whether a schema filter selects the sample schema. A null filter is
/// unconstrained; the captured schema name matches the sample schema; the
/// empty literal keeps its meaning (the sample has no empty-named schema).
pub(crate) fn schema_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value == SAMPLE_SCHEMA,
    }
}

/// The mock's procedures have no catalog, so a null catalog and the empty
/// literal (which denotes procedures without a catalog) match; any other
/// literal does not.
pub(crate) fn procedure_catalog_matches(filter: &Option<String>) -> bool {
    match filter {
        None => true,
        Some(value) => value.is_empty(),
    }
}

/// Whether a table type is selected by the value-list filter. A null filter is
/// unconstrained and an empty list applies no restriction; otherwise the list
/// is comma-separated and each item may be single-quoted.
pub(crate) fn table_type_matches(filter: &Option<String>, table_type: &str) -> bool {
    match filter {
        None => true,
        Some(list) => {
            list.is_empty()
                || list
                    .split(',')
                    .map(|item| item.trim().trim_matches('\''))
                    .any(|item| item.eq_ignore_ascii_case(table_type))
        }
    }
}

/// One catalog row for the `SQL_ALL_CATALOGS` enumeration: `TABLE_CAT` is the
/// sample catalog and every other column is NULL.
pub(crate) fn catalog_row() -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            null_cell(),
            null_cell(),
            null_cell(),
            null_cell(),
        ],
    }
}

/// One schema-enumeration row: the sample catalog, the schema, and NULLs in the
/// remaining columns.
pub(crate) fn schema_row(schema: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            text_cell(SAMPLE_CATALOG),
            text_cell(schema),
            null_cell(),
            null_cell(),
            null_cell(),
        ],
    }
}

/// Apply the four `SQLTables` filters to the sample catalog.
///
/// Precedence: the `SQL_ALL_CATALOGS` enumeration, then the Power BI
/// schema-level enumeration, then ordinary pattern/value-list filtering.
pub(crate) fn filtered_tables(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    table_type: &Option<String>,
) -> Vec<Row> {
    // `SQLTables("%", "", "")` is the SQL_ALL_CATALOGS enumeration.
    // `TableType` is not part of the reference's condition.
    if catalog.as_deref() == Some("%")
        && schema.as_deref() == Some("")
        && table.as_deref() == Some("")
    {
        return vec![catalog_row()];
    }
    // The Power BI schema level: an empty schema together with an empty table
    // name under a concrete (or unconstrained) catalog lists the matched
    // catalog's schemas. This is the sample backends' documented divergence.
    if schema.as_deref() == Some("")
        && table.as_deref() == Some("")
        && (catalog.is_none() || catalog.as_deref() == Some(SAMPLE_CATALOG))
    {
        return vec![schema_row(SAMPLE_SCHEMA)];
    }
    if !pattern_matches(catalog, SAMPLE_CATALOG) || !pattern_matches(schema, SAMPLE_SCHEMA) {
        return Vec::new();
    }
    SAMPLE_TABLES
        .iter()
        .filter(|name| table_name_matches(table, name))
        .filter(|_| table_type_matches(table_type, TABLE_TYPE))
        .map(|name| table_row(name))
        .collect()
}

/// The eighteen reference columns of a `SQLColumns` result set.
pub(crate) fn columns_result() -> ResultMeta {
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
            column("TABLE_CAT", SQL_VARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_VARCHAR, 128, true),
            column("TABLE_NAME", SQL_VARCHAR, 128, false),
            column("COLUMN_NAME", SQL_VARCHAR, 128, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_VARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("NUM_PREC_RADIX", SQL_SMALLINT, 5, true),
            column("NULLABLE", SQL_SMALLINT, 5, false),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("COLUMN_DEF", SQL_VARCHAR, 4000, true),
            column("SQL_DATA_TYPE", SQL_SMALLINT, 5, false),
            column("SQL_DATETIME_SUB", SQL_SMALLINT, 5, true),
            column("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, true),
            column("ORDINAL_POSITION", SQL_INTEGER, 10, false),
            column("IS_NULLABLE", SQL_VARCHAR, 254, true),
        ],
    }
}

pub(crate) fn integer_cell(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

/// The data-source type name for a concise ODBC type code.
pub(crate) fn type_name(type_code: i32) -> &'static str {
    match type_code {
        SQL_INTEGER => "integer",
        SQL_SMALLINT => "smallint",
        SQL_WVARCHAR => "wvarchar",
        SQL_VARCHAR => "varchar",
        SQL_TYPE_TIMESTAMP => "timestamp",
        SQL_TYPE_DATE => "date",
        SQL_TYPE_TIME => "time",
        SQL_DECIMAL => "decimal",
        SQL_BIT => "bit",
        SQL_DOUBLE => "double precision",
        SQL_FLOAT => "float",
        _ => "unknown",
    }
}

pub(crate) fn is_character(type_code: i32) -> bool {
    matches!(type_code, SQL_VARCHAR | SQL_WVARCHAR)
}

/// `NUM_PREC_RADIX`: exact numeric types are decimal (10), approximate types
/// are binary (2), and character/datetime types report NULL.
pub(crate) fn num_prec_radix(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_INTEGER | SQL_SMALLINT | SQL_DECIMAL | SQL_BIT => Some(10),
        SQL_DOUBLE | SQL_FLOAT => Some(2),
        _ => None,
    }
}

/// `BUFFER_LENGTH`: the bytes transferred for `SQL_C_DEFAULT`.
pub(crate) fn buffer_length(type_code: i32, column_size: u64) -> u64 {
    match type_code {
        SQL_INTEGER => 4,
        SQL_SMALLINT => 2,
        SQL_BIT => 1,
        SQL_DOUBLE => 8,
        SQL_FLOAT => 4,
        SQL_TYPE_TIMESTAMP => 16,
        SQL_TYPE_DATE => 6,
        SQL_TYPE_TIME => 6,
        SQL_DECIMAL => column_size + 2,
        SQL_WVARCHAR => column_size * 2,
        _ => column_size,
    }
}

/// `SQL_DATA_TYPE`: datetime and interval types report the nonconcise family
/// code, everything else reports its concise type.
pub(crate) fn sql_data_type(type_code: i32) -> i32 {
    match type_code {
        SQL_TYPE_TIMESTAMP | SQL_TYPE_DATE | SQL_TYPE_TIME => 9,
        other => other,
    }
}

/// `SQL_DATETIME_SUB`: the datetime subtype (`SQL_CODE_DATE` 1,
/// `SQL_CODE_TIME` 2, `SQL_CODE_TIMESTAMP` 3), otherwise NULL.
pub(crate) fn sql_datetime_sub(type_code: i32) -> Option<i64> {
    match type_code {
        SQL_TYPE_DATE => Some(1),
        SQL_TYPE_TIME => Some(2),
        SQL_TYPE_TIMESTAMP => Some(3),
        _ => None,
    }
}

/// `CHAR_OCTET_LENGTH`: the maximum byte length for character types.
pub(crate) fn char_octet_length(type_code: i32, column_size: u64) -> Option<u64> {
    match type_code {
        SQL_WVARCHAR => Some(column_size * 2),
        SQL_VARCHAR => Some(column_size),
        _ => None,
    }
}

pub(crate) fn optional_integer(value: Option<i64>) -> Cell {
    value.map_or_else(null_cell, integer_cell)
}

/// One `SQLColumns` row for a catalog column.
// Fixture column sizes and buffer lengths fit in an i64.
#[allow(clippy::expect_used)]
pub(crate) fn column_row(column: &SampleColumn, ordinal: i64) -> Row {
    let nullable = if column.nullable { 1 } else { 0 };
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(column.table),
            text_cell(column.name),
            integer_cell(i64::from(column.type_code)),
            text_cell(type_name(column.type_code)),
            integer_cell(i64::try_from(column.column_size).expect("column size fits in an i64")),
            integer_cell(
                i64::try_from(buffer_length(column.type_code, column.column_size))
                    .expect("buffer length fits in an i64"),
            ),
            if is_character(column.type_code) {
                null_cell()
            } else {
                integer_cell(i64::from(column.decimal_digits))
            },
            optional_integer(num_prec_radix(column.type_code)),
            integer_cell(nullable),
            null_cell(),
            null_cell(),
            integer_cell(i64::from(sql_data_type(column.type_code))),
            optional_integer(sql_datetime_sub(column.type_code)),
            optional_integer(
                char_octet_length(column.type_code, column.column_size)
                    .and_then(|value| i64::try_from(value).ok()),
            ),
            integer_cell(ordinal),
            text_cell(if column.nullable { "YES" } else { "NO" }),
        ],
    }
}

/// Apply the four `SQLColumns` filters to the sample catalog. Rows are ordered
/// by catalog, schema, table, and ordinal position; the first two are always
/// NULL, so table order then column order is the reference order.
pub(crate) fn filtered_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let mut current_table = "";
    let mut ordinal = 0_i64;
    for sample in SAMPLE_COLUMNS {
        if sample.table != current_table {
            current_table = sample.table;
            ordinal = 0;
        }
        ordinal += 1;
        if !table_name_matches(table, sample.table) || !table_name_matches(column, sample.name) {
            continue;
        }
        rows.push(column_row(sample, ordinal));
    }
    rows
}

/// The six reference columns of a `SQLPrimaryKeys` result set. The character
/// columns are `SQL_WVARCHAR` and `KEY_SEQ` is `SQL_SMALLINT`.
pub(crate) fn primary_keys_result() -> ResultMeta {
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
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("KEY_SEQ", SQL_SMALLINT, 5, false),
            column("PK_NAME", SQL_WVARCHAR, 128, true),
        ],
    }
}

/// One `SQLPrimaryKeys` row: NULL catalog and schema, table, key column,
/// sequence 1, and the primary-key constraint name.
pub(crate) fn primary_key_row(table: &str, column: &str, pk_name: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(table),
            text_cell(column),
            integer_cell(1),
            text_cell(pk_name),
        ],
    }
}

/// Apply the literal `SQLPrimaryKeys` filters to the sample catalog.
///
/// All three names are literal values, not search patterns. The sample has no
/// catalog or schema, so only a null filter matches there; a null table is
/// never forwarded (the host rejects it) and an empty name matches no table.
pub(crate) fn filtered_primary_keys(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_PRIMARY_KEYS
        .iter()
        .filter(|key| key.table == table)
        .map(|key| primary_key_row(key.table, key.column, key.pk_name))
        .collect()
}

/// The thirteen reference columns of a `SQLStatistics` result set. The name
/// columns are `SQL_WVARCHAR`, the small integer columns are `SQL_SMALLINT`,
/// `ASC_OR_DESC` is `SQL_CHAR(1)`, and the counts are `SQL_INTEGER`.
pub(crate) fn statistics_result() -> ResultMeta {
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
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("NON_UNIQUE", SQL_SMALLINT, 5, true),
            column("INDEX_QUALIFIER", SQL_WVARCHAR, 128, true),
            column("INDEX_NAME", SQL_WVARCHAR, 128, true),
            column("TYPE", SQL_SMALLINT, 5, false),
            column("ORDINAL_POSITION", SQL_SMALLINT, 5, true),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, true),
            column("ASC_OR_DESC", SQL_CHAR, 1, true),
            column("CARDINALITY", SQL_INTEGER, 10, true),
            column("PAGES", SQL_INTEGER, 10, true),
            column("FILTER_CONDITION", SQL_VARCHAR, 128, true),
        ],
    }
}

/// One table-statistic row: NULL catalog/schema and index columns,
/// `TYPE` `SQL_TABLE_STAT`, the table's cardinality, and one page.
pub(crate) fn statistics_table_row(statistics: &SampleStatistics) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(statistics.table),
            null_cell(),
            null_cell(),
            null_cell(),
            integer_cell(SQL_TABLE_STAT),
            null_cell(),
            null_cell(),
            null_cell(),
            integer_cell(statistics.table_rows),
            integer_cell(1),
            null_cell(),
        ],
    }
}

/// One unique primary-key index row: a clustered B-tree index, ordinal 1,
/// ascending, with the table's cardinality and one page.
pub(crate) fn statistics_index_row(statistics: &SampleStatistics) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell(statistics.table),
            integer_cell(0),
            null_cell(),
            text_cell(statistics.index_name),
            integer_cell(SQL_INDEX_CLUSTERED),
            integer_cell(1),
            text_cell(statistics.column),
            text_cell("A"),
            integer_cell(statistics.table_rows),
            integer_cell(1),
            null_cell(),
        ],
    }
}

/// Apply the literal `SQLStatistics` filters to the sample catalog.
///
/// All three names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing; a null table is
/// never forwarded (the host rejects it) and an empty name matches no table.
/// The table statistic is returned for either `Unique` value; `SQL_INDEX_UNIQUE`
/// restricts the index rows to unique indexes.
pub(crate) fn filtered_statistics(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
    unique: u32,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_STATISTICS
        .iter()
        .filter(|statistics| statistics.table == table)
        .flat_map(|statistics| {
            let mut rows = vec![statistics_table_row(statistics)];
            // Every sample index is unique, so both `SQL_INDEX_ALL` and
            // `SQL_INDEX_UNIQUE` include it.
            if unique == SQL_INDEX_ALL || unique == SQL_INDEX_UNIQUE {
                rows.push(statistics_index_row(statistics));
            }
            rows
        })
        .collect()
}

/// The eight reference columns of a `SQLSpecialColumns` result set. `SCOPE`,
/// `DATA_TYPE`, `DECIMAL_DIGITS`, and `PSEUDO_COLUMN` are `SQL_SMALLINT`,
/// `COLUMN_NAME` and `TYPE_NAME` are `SQL_WVARCHAR`, and the sizes are
/// `SQL_INTEGER`.
pub(crate) fn special_columns_result() -> ResultMeta {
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
            column("SCOPE", SQL_SMALLINT, 5, true),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("PSEUDO_COLUMN", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One `SQL_BEST_ROWID` row for a sample primary-key column: the current-row
/// scope, `SQL_INTEGER` type metadata, and a non-pseudo-column code.
pub(crate) fn special_column_row(column: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            integer_cell(i64::from(SQL_SCOPE_CURROW)),
            text_cell(column),
            integer_cell(i64::from(SQL_INTEGER)),
            text_cell("INTEGER"),
            integer_cell(10),
            integer_cell(4),
            integer_cell(0),
            integer_cell(SQL_PC_NOT_PSEUDO),
        ],
    }
}

/// Apply the `SQLSpecialColumns` arguments to the sample catalog.
///
/// All three names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing. Only
/// `SQL_BEST_ROWID` with `SQL_SCOPE_CURROW` returns rows; `SQL_ROWVER`, any
/// other scope, and a non-matching table are a successful, empty result set.
/// The sample's primary-key columns are non-null, so `SQL_NO_NULLS` does not
/// exclude them.
pub(crate) fn filtered_special_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &str,
    identifier_type: u32,
    scope: u32,
) -> Vec<Row> {
    if identifier_type != SQL_BEST_ROWID || scope != SQL_SCOPE_CURROW {
        return Vec::new();
    }
    if !catalog_matches(catalog) || !schema_matches(schema) {
        return Vec::new();
    }
    SAMPLE_PRIMARY_KEYS
        .iter()
        .filter(|key| key.table == table)
        .map(|key| special_column_row(key.column))
        .collect()
}

/// The eight reference columns of a `SQLProcedures` result set. The three name
/// columns are `SQL_WVARCHAR`, the reserved `NUM_*` columns are `SQL_INTEGER`,
/// `REMARKS` is `SQL_VARCHAR`, and `PROCEDURE_TYPE` is `SQL_SMALLINT`.
pub(crate) fn procedures_result() -> ResultMeta {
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
            column("PROCEDURE_CAT", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_NAME", SQL_WVARCHAR, 134, false),
            column("NUM_INPUT_PARAMS", SQL_INTEGER, 10, true),
            column("NUM_OUTPUT_PARAMS", SQL_INTEGER, 10, true),
            column("NUM_RESULT_SETS", SQL_INTEGER, 10, true),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("PROCEDURE_TYPE", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One procedure row: NULL catalog, the sample schema and name, the reserved
/// `-1` parameter counts, NULL remarks, and the procedure type.
pub(crate) fn procedure_row(procedure: &SampleProcedure) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell(procedure.schema),
            text_cell(procedure.name),
            integer_cell(-1),
            integer_cell(-1),
            integer_cell(-1),
            null_cell(),
            integer_cell(procedure.procedure_type),
        ],
    }
}

/// Apply the `SQLProcedures` filters to the sample catalog.
///
/// The catalog is a literal value; the sample has no catalog, so only a null
/// filter matches. The schema and procedure names are search patterns: a null
/// filter is unconstrained and an empty pattern matches only the empty name.
pub(crate) fn filtered_procedures(
    catalog: &Option<String>,
    schema: &Option<String>,
    proc: &Option<String>,
) -> Vec<Row> {
    if !catalog_or_schema_matches(catalog) {
        return Vec::new();
    }
    SAMPLE_PROCEDURES
        .iter()
        .filter(|procedure| table_name_matches(schema, procedure.schema))
        .filter(|procedure| table_name_matches(proc, procedure.name))
        .map(procedure_row)
        .collect()
}

/// The seven reference columns of a `SQLTablePrivileges` result set. The five
/// name columns are `SQL_WVARCHAR`, and `PRIVILEGE`/`IS_GRANTABLE` are
/// `SQL_VARCHAR`.
pub(crate) fn table_privileges_result() -> ResultMeta {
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
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("GRANTOR", SQL_WVARCHAR, 128, true),
            column("GRANTEE", SQL_WVARCHAR, 128, false),
            column("PRIVILEGE", SQL_VARCHAR, 32, false),
            column("IS_GRANTABLE", SQL_VARCHAR, 3, true),
        ],
    }
}

/// One table-privilege row: NULL catalog, the sample schema and table, `dbo`
/// as both grantor and grantee, the privilege, and `IS_GRANTABLE` "YES".
pub(crate) fn table_privilege_row(table: &str, privilege: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell("dbo"),
            text_cell(table),
            text_cell(SAMPLE_GRANTEE),
            text_cell(SAMPLE_GRANTEE),
            text_cell(privilege),
            text_cell(SAMPLE_IS_GRANTABLE),
        ],
    }
}

/// The eight reference columns of a `SQLColumnPrivileges` result set. The six
/// name columns are `SQL_WVARCHAR`, and `PRIVILEGE`/`IS_GRANTABLE` are
/// `SQL_VARCHAR`.
pub(crate) fn column_privileges_result() -> ResultMeta {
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
            column("TABLE_CAT", SQL_WVARCHAR, 128, true),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("TABLE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("GRANTOR", SQL_WVARCHAR, 128, true),
            column("GRANTEE", SQL_WVARCHAR, 128, false),
            column("PRIVILEGE", SQL_VARCHAR, 32, false),
            column("IS_GRANTABLE", SQL_VARCHAR, 3, true),
        ],
    }
}

/// One column-privilege row: NULL catalog, the sample schema, table, and
/// column, `dbo` as both grantor and grantee, the privilege, and
/// `IS_GRANTABLE` "YES".
pub(crate) fn column_privilege_row(table: &str, column: &str, privilege: &str) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell("dbo"),
            text_cell(table),
            text_cell(column),
            text_cell(SAMPLE_GRANTEE),
            text_cell(SAMPLE_GRANTEE),
            text_cell(privilege),
            text_cell(SAMPLE_IS_GRANTABLE),
        ],
    }
}

/// Apply the `SQLTablePrivileges` filters to the sample catalog.
///
/// The catalog is a literal value: a null filter is unconstrained, the captured
/// catalog name selects the sample catalog, and any other literal selects
/// nothing. The schema and table names are search patterns: a null filter is
/// unconstrained and an empty pattern matches only the empty name. Rows are
/// ordered by table, then privilege.
pub(crate) fn filtered_table_privileges(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !table_name_matches(schema, "dbo") {
        return Vec::new();
    }
    SAMPLE_TABLE_PRIVILEGES
        .iter()
        .filter(|name| table_name_matches(table, name))
        .flat_map(|name| {
            SAMPLE_PRIVILEGES
                .iter()
                .map(move |privilege| table_privilege_row(name, privilege))
        })
        .collect()
}

/// Apply the `SQLColumnPrivileges` filters to the sample catalog.
///
/// The catalog is a literal value: a null filter is unconstrained, the captured
/// catalog name selects the sample catalog, and any other literal selects
/// nothing. The schema and table names are literal values, while the column
/// name is a search pattern: a null filter is unconstrained and an empty
/// pattern matches only the empty name. Rows are ordered by table, column, then
/// privilege.
pub(crate) fn filtered_column_privileges(
    catalog: &Option<String>,
    schema: &Option<String>,
    table: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(catalog) || !literal_matches(schema, "dbo") {
        return Vec::new();
    }
    // The reference orders the rows by TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
    // COLUMN_NAME, PRIVILEGE. `TABLE_CAT` is NULL and `TABLE_SCHEM` is the
    // constant `dbo`; `SAMPLE_COLUMN_PRIVILEGES` is already in privilege order,
    // so sorting the selected columns by table and name gives the reference
    // order. Do not reorder `SAMPLE_COLUMNS`: `SQLColumns` needs its ordinal
    // order.
    let mut selected: Vec<&SampleColumn> = SAMPLE_COLUMNS
        .iter()
        .filter(|sample| literal_matches(table, sample.table))
        .filter(|sample| pattern_matches(column, sample.name))
        .collect();
    selected.sort_by(|left, right| {
        left.table
            .cmp(right.table)
            .then_with(|| left.name.cmp(right.name))
    });
    selected
        .into_iter()
        .flat_map(|sample| {
            SAMPLE_COLUMN_PRIVILEGES
                .iter()
                .map(move |privilege| column_privilege_row(sample.table, sample.name, privilege))
        })
        .collect()
}

/// The nineteen reference columns of a `SQLProcedureColumns` result set. The six
/// character columns are `SQL_WVARCHAR` except `REMARKS`/`IS_NULLABLE`
/// (`SQL_VARCHAR`), the size/position columns are `SQL_INTEGER`, and the
/// type/nullability columns are `SQL_SMALLINT`.
pub(crate) fn procedure_columns_result() -> ResultMeta {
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
            column("PROCEDURE_CAT", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PROCEDURE_NAME", SQL_WVARCHAR, 134, false),
            column("COLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_TYPE", SQL_SMALLINT, 5, false),
            column("DATA_TYPE", SQL_SMALLINT, 5, false),
            column("TYPE_NAME", SQL_WVARCHAR, 128, false),
            column("COLUMN_SIZE", SQL_INTEGER, 10, true),
            column("BUFFER_LENGTH", SQL_INTEGER, 10, true),
            column("DECIMAL_DIGITS", SQL_SMALLINT, 5, true),
            column("NUM_PREC_RADIX", SQL_SMALLINT, 5, true),
            column("NULLABLE", SQL_SMALLINT, 5, false),
            column("REMARKS", SQL_VARCHAR, 254, true),
            column("COLUMN_DEF", SQL_WVARCHAR, 4000, true),
            column("SQL_DATA_TYPE", SQL_SMALLINT, 5, false),
            column("SQL_DATETIME_SUB", SQL_SMALLINT, 5, true),
            column("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, true),
            column("ORDINAL_POSITION", SQL_INTEGER, 10, false),
            column("IS_NULLABLE", SQL_VARCHAR, 254, true),
        ],
    }
}

/// One procedure-column row: NULL catalog, the sample schema and name, the
/// `@RETURN_VALUE` return-value column (`COLUMN_TYPE` 5), the `int` type
/// metadata, and `IS_NULLABLE` "NO".
pub(crate) fn procedure_column_row(procedure: &SampleProcedure) -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            text_cell(procedure.schema),
            text_cell(procedure.name),
            text_cell("@RETURN_VALUE"),
            integer_cell(5),
            integer_cell(4),
            text_cell("int"),
            integer_cell(10),
            integer_cell(4),
            integer_cell(0),
            integer_cell(10),
            integer_cell(0),
            null_cell(),
            null_cell(),
            integer_cell(4),
            null_cell(),
            null_cell(),
            integer_cell(0),
            text_cell("NO"),
        ],
    }
}

/// Apply the `SQLProcedureColumns` filters to the sample catalog.
///
/// The catalog is a literal value; the sample has no catalog, so a null filter
/// is unconstrained and the empty literal (which denotes procedures without a
/// catalog) also matches, while any other literal does not. The schema,
/// procedure, and column names are search patterns: a null filter is
/// unconstrained and an empty pattern matches only the empty name. Each sample
/// procedure contributes one `@RETURN_VALUE` column.
pub(crate) fn filtered_procedure_columns(
    catalog: &Option<String>,
    schema: &Option<String>,
    proc: &Option<String>,
    column: &Option<String>,
) -> Vec<Row> {
    if !procedure_catalog_matches(catalog) {
        return Vec::new();
    }
    SAMPLE_PROCEDURES
        .iter()
        .filter(|procedure| table_name_matches(schema, procedure.schema))
        .filter(|procedure| table_name_matches(proc, procedure.name))
        .filter(|_| table_name_matches(column, "@RETURN_VALUE"))
        .map(procedure_column_row)
        .collect()
}

/// The fourteen reference columns of a `SQLForeignKeys` result set. The ten
/// character columns are `SQL_WVARCHAR` and `KEY_SEQ`, `UPDATE_RULE`,
/// `DELETE_RULE`, and `DEFERRABILITY` are `SQL_SMALLINT`.
pub(crate) fn foreign_keys_result() -> ResultMeta {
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
            column("PKTABLE_CAT", SQL_WVARCHAR, 128, true),
            column("PKTABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("PKTABLE_NAME", SQL_WVARCHAR, 128, false),
            column("PKCOLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("FKTABLE_CAT", SQL_WVARCHAR, 128, true),
            column("FKTABLE_SCHEM", SQL_WVARCHAR, 128, true),
            column("FKTABLE_NAME", SQL_WVARCHAR, 128, false),
            column("FKCOLUMN_NAME", SQL_WVARCHAR, 128, false),
            column("KEY_SEQ", SQL_SMALLINT, 5, false),
            column("UPDATE_RULE", SQL_SMALLINT, 5, true),
            column("DELETE_RULE", SQL_SMALLINT, 5, true),
            column("FK_NAME", SQL_WVARCHAR, 128, true),
            column("PK_NAME", SQL_WVARCHAR, 128, true),
            column("DEFERRABILITY", SQL_SMALLINT, 5, true),
        ],
    }
}

/// One `SQLForeignKeys` row for the sample catalog: NULL catalog and schema on
/// both sides, `orders.customer_id` referring to `customers.customer_id`, and
/// the `FK_orders_customers`/`PK_customers` constraint names.
pub(crate) fn foreign_key_row() -> Row {
    Row {
        bookmark: 0,
        cells: vec![
            null_cell(),
            null_cell(),
            text_cell("customers"),
            text_cell("customer_id"),
            null_cell(),
            null_cell(),
            text_cell("orders"),
            text_cell("customer_id"),
            integer_cell(1),
            integer_cell(1),
            integer_cell(1),
            text_cell("FK_orders_customers"),
            text_cell("PK_customers"),
            integer_cell(7),
        ],
    }
}

/// Apply the literal `SQLForeignKeys` filters to the sample catalog.
///
/// All six names are literal values, not search patterns. A null catalog or
/// schema filter is unconstrained, the captured catalog and schema names select
/// the sample catalog, and any other literal selects nothing. A null table
/// selects the mode; the host rejects both table names being null, so at least
/// one table name is present. The sample pair is the only relationship.
pub(crate) fn filtered_foreign_keys(
    pk_catalog: &Option<String>,
    pk_schema: &Option<String>,
    pk_table: &Option<String>,
    fk_catalog: &Option<String>,
    fk_schema: &Option<String>,
    fk_table: &Option<String>,
) -> Vec<Row> {
    if !catalog_matches(pk_catalog)
        || !schema_matches(pk_schema)
        || !catalog_matches(fk_catalog)
        || !schema_matches(fk_schema)
    {
        return Vec::new();
    }
    let matches = match (pk_table.as_deref(), fk_table.as_deref()) {
        (Some(pk), Some(fk)) => pk == "customers" && fk == "orders",
        (Some(pk), None) => pk == "customers",
        (None, Some(fk)) => fk == "orders",
        (None, None) => false,
    };
    if matches {
        vec![foreign_key_row()]
    } else {
        Vec::new()
    }
}
pub(crate) fn batched_columns(rows: Vec<Row>) -> Vec<Row> {
    let total = DEFAULT_PAGE_ROWS as usize + 2;
    let Some(template) = rows.first().cloned() else {
        return rows;
    };
    let mut rows = rows;
    while rows.len() < total {
        let index = rows.len();
        let mut row = template.clone();
        if let Some(cell) = row.cells.get_mut(3) {
            *cell = text_cell(&format!("column_{index}"));
        }
        rows.push(row);
    }
    rows
}
