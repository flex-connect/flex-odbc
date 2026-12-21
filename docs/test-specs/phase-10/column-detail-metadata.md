# Column detail metadata (`DescribeCol`, `ColAttribute`, `GetDescField`, `GetDescRec`)

**Slice 0 fixture contract — effective with Slice 1 (ADR 0029).**

This is a docs-only fixture contract for additive per-column detail metadata on
the wire, so a sidecar backend can report its own data type name, base object
names, and column attributes instead of the host deriving them from
`type_code`. It defines what Slice 1 (the `column-detail-metadata`
implementation task) must build and test. Slice 0 adds no scenario, capture,
`REQUIRED_SCENARIOS`, or `test-data/expected` change.

There are **no new SQL Server baseline scenarios** for this task. The feature
is sidecar-supplied metadata with a host fallback; `test-data/expected/*`,
`tools/sqlserver-baseline/`, and `REQUIRED_SCENARIOS` are unchanged, and no
capture is the oracle for any expectation in this spec. Every expectation comes
from the Microsoft ODBC reference and from the host's current derived values
pinned by the phase-1 and phase-5 specs.

Findings:

1. The wire result already carries one `Column` record per result column
   (`proto/result.proto`: `name`, `type_code`, `column_size`,
   `decimal_digits`, `nullable`, `optional int32 nullability`). Detail metadata
   is one additive field, `ColumnDetail detail = 7`, on that record — no new
   request, no new response, no `PROTOCOL_VERSION` bump.
2. All four entrypoints read the same IRD. `SQLDescribeCol` exposes only its
   five core outputs and never shows a detail field directly; `SQLGetDescRec`
   exposes only its seven fixed record fields and never shows a detail field
   directly; the detail fields are observable through `SQLColAttribute` and
   `SQLGetDescField` (and, for the seven core fields, through all four). The
   host materializes the detail values into the IRD **once per result** so the
   entrypoints always agree.
3. When a wire field is absent the host reproduces exactly the current
   host-derived value, so every existing sidecar, mock, sample, and test keeps
   its current behavior with no change.
4. A present malformed detail value follows the existing malformed-nullability
   rule: `SQL_ERROR`/`HY000`, no result and no IRD installed, no partial
   fallback to derived values.

## Reference

- SQLDescribeCol: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- SQLColAttribute: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- SQLGetDescField: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- SQLGetDescRec: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescrec-function?view=sql-server-ver17
- SQLSetDescField (record-field definitions and IRD initialization):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- Descriptor fields appendix
  (`https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/descriptor-fields?view=sql-server-ver17`)
  returned HTTP 404 when fetched; the record-field definitions and
  initialization table below are taken from the SQLSetDescField page, which
  carries the same ODBC-defined field table.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLDescribeCol

Summary:

> returns the result descriptor - column name,type, column size, decimal
> digits, and nullability - for one column in the result set. This
> information also is available in the fields of the IRD.

Argument rules:

> ColumnName is read from the SQL_DESC_NAME field of the IRD.
> DataTypePtr is read from the SQL_DESC_CONCISE_TYPE field of the IRD.
> NullablePtr is read from the SQL_DESC_NULLABLE field of the IRD; it is
> SQL_NO_NULLS, SQL_NULLABLE, or SQL_NULLABLE_UNKNOWN.

Comment:

> If the column is an expression, *ColumnName is either an empty string or a
> driver-defined name.

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
> SQL_INVALID_HANDLE.

SQLSTATE (relevant rows):

- `01000` — General warning.
- `01004` — String data, right truncated.
- `07005` — Prepared statement not a cursor-specification.
- `07009` — Invalid descriptor index.
- `HY000` — General error.
- `HY008` — Operation canceled.
- `HY010` — Function sequence error.
- `HY090` — Invalid string or buffer length.
- `HYT01` — Connection timeout expired.

### SQLColAttribute

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
> SQL_INVALID_HANDLE.

SQLSTATE (relevant rows):

- `01004` — String data, right truncated.
- `07005` — Prepared statement not a cursor-specification.
- `07009` — Invalid descriptor index.
- `HY000` — General error.
- `HY008` — Operation canceled.
- `HY010` — Function sequence error.
- `HY090` — Invalid string or buffer length.
- `HY091` — Invalid descriptor field identifier.

Comments:

> Integer information is returned in *NumericAttributePtr as a SQLLEN value;
> all other formats of information are returned in *CharacterAttributePtr.
> When information is returned in *NumericAttributePtr, the driver ignores
> CharacterAttributePtr, BufferLength, and StringLengthPtr. When information
> is returned in *CharacterAttributePtr, the driver ignores
> NumericAttributePtr.

> An ODBC 3.x driver must return a value for each of the descriptor fields. If
> a descriptor field does not apply to a driver or data source and unless
> otherwise stated, the driver returns 0 in *StringLengthPtr or an empty
> string in *CharacterAttributePtr.

> Column 0 can be specified in this argument, but all values except
> SQL_DESC_TYPE and SQL_DESC_OCTET_LENGTH will return undefined values.

### SQLGetDescField

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
> SQL_INVALID_HANDLE.

Returns notes:

> SQL_NO_DATA is returned if RecNumber is greater than the current number of
> descriptor records. SQL_NO_DATA is returned if DescriptorHandle is an IRD
> handle and the statement is in the prepared or executed state but there was
> no open cursor associated with it.

SQLSTATE (relevant rows):

- `01004` — String data, right truncated.
- `07009` — Invalid descriptor index.
- `HY000` — General error.
- `HY007` — Associated statement is not prepared.
- `HY010` — Function sequence error.
- `HY021` — Inconsistent descriptor information.
- `HY090` — Invalid string or buffer length.
- `HY091` — Invalid descriptor field identifier.

Comment:

> When an application calls SQLGetDescField to retrieve the value of a field
> that is undefined for a particular descriptor type, the function returns
> SQL_SUCCESS but the value returned for the field is undefined.

### SQLGetDescRec

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
> SQL_INVALID_HANDLE.

SQLSTATE (relevant rows): `01004`, `07009`, `HY000`, `HY007`, `HY010`,
`HY090`.

Comments:

> An application can call SQLGetDescRec to retrieve the values of the
> following descriptor fields for a single column or parameter:
> SQL_DESC_NAME, SQL_DESC_TYPE, SQL_DESC_DATETIME_INTERVAL_CODE (for records
> whose type is SQL_DATETIME or SQL_INTERVAL), SQL_DESC_OCTET_LENGTH,
> SQL_DESC_PRECISION, SQL_DESC_SCALE, SQL_DESC_NULLABLE. SQLGetDescRec does
> not retrieve the values for header fields.

> An application can prevent the return of a field's setting by setting the
> argument that corresponds to the field to a null pointer.

### SQLSetDescField — record fields

`SQL_DESC_AUTO_UNIQUE_VALUE` [IRDs]:

> This read-only SQLINTEGER record field contains SQL_TRUE if the column is
> an auto-incrementing column, or SQL_FALSE if the column is not an
> auto-incrementing column. This field is read-only, but the underlying
> auto-incrementing column is not necessarily read-only.

`SQL_DESC_BASE_COLUMN_NAME` [IRDs]:

> This read-only SQLCHAR * record field contains the base column name for the
> result set column. If a base column name does not exist (as in the case of
> columns that are expressions), this variable contains an empty string.

`SQL_DESC_BASE_TABLE_NAME` [IRDs]:

> This read-only SQLCHAR * record field contains the base table name for the
> result set column. If a base table name cannot be defined or is not
> applicable, this variable contains an empty string.

`SQL_DESC_CASE_SENSITIVE` [Implementation descriptors]:

> This read-only SQLINTEGER record field contains SQL_TRUE if the column or
> parameter is treated as case-sensitive for collations and comparisons, or
> SQL_FALSE if the column is not treated as case-sensitive for collations and
> comparisons or if it is a noncharacter column.

`SQL_DESC_CATALOG_NAME` [IRDs]:

> This read-only SQLCHAR * record field contains the catalog for the base
> table that contains the column. The return value is driver-dependent if the
> column is an expression or if the column is part of a view. If the data
> source does not support catalogs or the catalog cannot be determined, this
> variable contains an empty string.

`SQL_DESC_FIXED_PREC_SCALE` [Implementation descriptors]:

> This read-only SQLSMALLINT record field is set to SQL_TRUE if the column is
> an exact numeric column and has a fixed precision and nonzero scale, or to
> SQL_FALSE if the column is not an exact numeric column with a fixed
> precision and scale.

`SQL_DESC_LOCAL_TYPE_NAME` [Implementation descriptors]:

> This read-only SQLCHAR * record field contains any localized (native
> language) name for the data type that may be different from the regular
> name of the data type. If there is no localized name, an empty string is
> returned. This field is for display purposes only.

`SQL_DESC_NUM_PREC_RADIX` [All]:

> This SQLINTEGER field contains a value of 2 if the data type in the
> SQL_DESC_TYPE field is an approximate numeric data type, because the
> SQL_DESC_PRECISION field contains the number of bits. This field contains a
> value of 10 if the data type in the SQL_DESC_TYPE field is an exact numeric
> data type, because the SQL_DESC_PRECISION field contains the number of
> decimal digits. This field is set to 0 for all non-numeric data types.

`SQL_DESC_SCHEMA_NAME` [IRDs]:

> This read-only SQLCHAR * record field contains the schema name of the base
> table that contains the column. The return value is driver-dependent if the
> column is an expression or if the column is part of a view. If the data
> source does not support schemas or the schema name cannot be determined,
> this variable contains an empty string.

`SQL_DESC_SEARCHABLE` [IRDs]:

> This read-only SQLSMALLINT record field is set to one of the following
> values: SQL_PRED_NONE if the column cannot be used in a WHERE clause. (This
> is the same as the SQL_UNSEARCHABLE value in ODBC 2.x.) SQL_PRED_CHAR if the
> column can be used in a WHERE clause but only with the LIKE predicate. (This
> is the same as the SQL_LIKE_ONLY value in ODBC 2.x.) SQL_PRED_BASIC if the
> column can be used in a WHERE clause with all the comparison operators
> except LIKE. (This is the same as the SQL_EXCEPT_LIKE value in ODBC 2.x.)
> SQL_PRED_SEARCHABLE if the column can be used in a WHERE clause with any
> comparison operator.

`SQL_DESC_TABLE_NAME` [IRDs]:

> This read-only SQLCHAR * record field contains the name of the base table
> that contains this column. The return value is driver-dependent if the
> column is an expression or if the column is part of a view.

`SQL_DESC_TYPE_NAME` [Implementation descriptors]:

> This read-only SQLCHAR * record field contains the data source-dependent
> type name (for example, "CHAR", "VARCHAR", and so on). If the data type name
> is unknown, this variable contains an empty string.

`SQL_DESC_UNSIGNED` [Implementation descriptors]:

> This read-only SQLSMALLINT record field is set to SQL_TRUE if the column
> type is unsigned or non-numeric, or SQL_FALSE if the column type is signed.

`SQL_DESC_UPDATABLE` [IRDs]:

> This read-only SQLSMALLINT record field is set to one of the following
> values: SQL_ATTR_READ_ONLY if the result set column is read-only.
> SQL_ATTR_WRITE if the result set column is read-write.
> SQL_ATTR_READWRITE_UNKNOWN if it is not known whether the result set column
> is updatable or not. SQL_DESC_UPDATABLE describes the updatability of the
> column in the result set, not the column in the base table... If it is
> unclear whether a column is updatable, SQL_ATTR_READWRITE_UNKNOWN should be
> returned.

### SQLSetDescField — initialization and write rules

> The fields of an IRD have a default value only after the statement has been
> prepared or executed and the IRD has been populated, not when the statement
> handle or descriptor has been allocated. Until the IRD has been populated,
> any attempt to gain access to a field of an IRD will return an error.

All fourteen detail fields are read-only IRD fields with a driver default
(`R` / `D`). In the IPD they are unused except `TYPE_NAME`, `LOCAL_TYPE_NAME`,
`CASE_SENSITIVE`, `FIXED_PREC_SCALE`, and `UNSIGNED` (read-only when the IPD is
automatically populated), and `NUM_PREC_RADIX` (read/write, no default). A
write to a read-only ODBC-defined field is `HY091`; an IRD write other than
`SQL_DESC_ARRAY_STATUS_PTR` / `SQL_DESC_ROWS_PROCESSED_PTR` is `HY016`.

## Part 1 — Wire contract

ADR 0029 fixes the exact proto shape. This fixture pins it.

### Wire shape (ADR 0029)

`Column` gains one additive field:

```protobuf
message Column {
    // existing fields 1..6 unchanged
    ColumnDetail detail = 7;
}

message ColumnDetail {
    optional string type_name = 1;
    optional string local_type_name = 2;
    optional string base_catalog_name = 3;
    optional string base_schema_name = 4;
    optional string base_table_name = 5;
    optional string base_column_name = 6;
    optional int32 updatable = 7;
    optional int32 searchable = 8;
    optional bool case_sensitive = 9;
    optional bool auto_unique_value = 10;
    optional bool fixed_prec_scale = 11;
    optional bool unsigned = 12;
    optional int32 num_prec_radix = 13;
}
```

`detail` has message-field presence: an absent `detail` means every field
takes the Part 3 fallback; a present `detail` with a field absent means that
field alone takes the fallback.

### Detail fields and their descriptor fields

| `ColumnDetail` field | Kind | ODBC descriptor field(s) it supplies | Valid value set |
|---|---|---|---|
| `type_name` | optional string | `SQL_DESC_TYPE_NAME` | any UTF-8 text; empty string means unknown |
| `local_type_name` | optional string | `SQL_DESC_LOCAL_TYPE_NAME` | any UTF-8 text; empty string means no localized name |
| `base_catalog_name` | optional string | `SQL_DESC_CATALOG_NAME` | any UTF-8 text; empty string means unsupported/unknown |
| `base_schema_name` | optional string | `SQL_DESC_SCHEMA_NAME` | any UTF-8 text; empty string means unsupported/unknown |
| `base_table_name` | optional string | `SQL_DESC_TABLE_NAME` **and** `SQL_DESC_BASE_TABLE_NAME` | any UTF-8 text; empty string means not applicable |
| `base_column_name` | optional string | `SQL_DESC_BASE_COLUMN_NAME` | any UTF-8 text; empty string means expression/none |
| `updatable` | optional int32 | `SQL_DESC_UPDATABLE` | 0 (`SQL_ATTR_READ_ONLY`), 1 (`SQL_ATTR_WRITE`), 2 (`SQL_ATTR_READWRITE_UNKNOWN`) |
| `searchable` | optional int32 | `SQL_DESC_SEARCHABLE` | 0 (`SQL_PRED_NONE`), 1 (`SQL_PRED_CHAR`), 2 (`SQL_PRED_BASIC`), 3 (`SQL_PRED_SEARCHABLE`) |
| `case_sensitive` | optional bool | `SQL_DESC_CASE_SENSITIVE` | `SQL_FALSE` 0, `SQL_TRUE` 1 |
| `auto_unique_value` | optional bool | `SQL_DESC_AUTO_UNIQUE_VALUE` | `SQL_FALSE` 0, `SQL_TRUE` 1 |
| `fixed_prec_scale` | optional bool | `SQL_DESC_FIXED_PREC_SCALE` | `SQL_FALSE` 0, `SQL_TRUE` 1 |
| `unsigned` | optional bool | `SQL_DESC_UNSIGNED` | `SQL_FALSE` 0, `SQL_TRUE` 1 |
| `num_prec_radix` | optional int32 | `SQL_DESC_NUM_PREC_RADIX` | 0, 2, or 10 |

One wire `base_table_name` supplies both `SQL_DESC_TABLE_NAME` and
`SQL_DESC_BASE_TABLE_NAME`; there is no separate base-table field. The
reference spelling variance (`SQL_ATTR_READONLY`/`SQL_ATTR_WRITE` on the
SQLColAttribute page, `SQL_ATTR_READ_ONLY`/`SQL_ATTR_WRITE` on the
SQLSetDescField page) is a note only: the numeric values are 0/1/2.

The wire carries the attribute values, not host-derived column properties: the
host must not recompute or override a supplied value from `type_code` (a
sidecar that reports `SQL_DESC_UNSIGNED = 0` for a character column, or
`SQL_DESC_NUM_PREC_RADIX = 0` for an integer column, is reporting its backend's
truth and the host returns it verbatim). There is no cross-validation between
detail fields and `type_code`.

### Additive presence rules

- Every field of `ColumnDetail` is proto3 `optional` and presence is explicit:
  absent means the host derives the Part 3 fallback; present means the host
  uses the supplied value verbatim. `Column.detail` itself is optional
  (message presence): absent means all thirteen fields fall back.
- A present empty string is a value, not an absence: `type_name = ""` reports
  `""` for `SQL_DESC_TYPE_NAME` and does **not** fall back to the host
  mapping. The same holds for every string field. There is no string length
  cap: any UTF-8 string, including empty and arbitrary length, is valid.
- No new request or response message, no new `OperationRequest`/`OperationResponse`
  oneof arm, and **no `PROTOCOL_VERSION` bump**. Old sidecars that do not know
  `detail` omit it and every current scenario stays green on the fallback.
  Old hosts ignore the unknown field 7, so a new sidecar's detail metadata is
  harmlessly dropped. The host sends nothing new on the request side.
- The `Column` fields `name`, `type_code`, `column_size`, `decimal_digits`,
  `nullable`, and `nullability` keep their current meaning and their current
  readers. Detail metadata never changes `SQLDescribeCol`'s
  `DataTypePtr`/`ColumnSizePtr`/`DecimalDigitsPtr`/`NullablePtr` or
  `SQLGetDescRec`'s `Type`/`Length`/`Precision`/`Scale`/`Nullable`.
- The mock sidecar's default replies keep omitting `detail` (the `SQLGetInfo`
  ADR 0028 precedent: the mechanism is present, the default is empty), so no
  existing scenario changes its outcome.

## Part 2 — Per-entrypoint observable contract

The host materializes the IRD once per result from the wire `Column`s (the
existing `Descriptor::materialize` path on prepare, execute, `SQLMoreResults`,
and catalog install). Every entrypoint reads the same materialized IRD records;
there is no second derivation and no per-entrypoint divergence.

### `SQLDescribeCol` / `SQLDescribeColW`

- Outputs: `ColumnName`/`NameLengthPtr`, `DataTypePtr`, `ColumnSizePtr`,
  `DecimalDigitsPtr`, `NullablePtr` — five core outputs only.
- Detail metadata is **not** observable through `SQLDescribeCol`: a result
  whose `Column` supplies detail fields and one that omits them produce
  identical `SQLDescribeCol` outputs, and `SQLDescribeCol` stays consistent
  with the IRD's `SQL_DESC_NAME`, `SQL_DESC_CONCISE_TYPE`,
  `SQL_DESC_NULLABLE`, and the column size/decimal digits it already reports.
- State gates and error precedence are unchanged: `SQL_INVALID_HANDLE`,
  need-data `HY010`, unprepared/closed `HY010`, non-query `07005` before the
  column index, column 0 bookmark off `07009`, column past count `07009`,
  negative `BufferLength` `HY090`, truncation `01004`.
- ANSI name in the active code page, `NameLengthPtr` in bytes; wide name
  UTF-16LE, `BufferLength`/`NameLengthPtr` in `SQLWCHAR` units, pair-safe
  truncation. Unchanged by this feature.
- The only effect of this feature is the shared malformed-reply gate in Part 4:
  a malformed detail value fails the prepare/execute that would have installed
  the result (`SQL_ERROR`/`HY000`), so no IRD exists to describe.

### `SQLColAttribute` / `SQLColAttributeW`

- Exposes all fourteen detail descriptor fields from the IRD record:
  - Character fields (`CharacterAttributePtr`/`BufferLength`/`StringLengthPtr`):
    `SQL_DESC_TYPE_NAME`, `SQL_DESC_LOCAL_TYPE_NAME`,
    `SQL_DESC_CATALOG_NAME`, `SQL_DESC_SCHEMA_NAME`, `SQL_DESC_TABLE_NAME`,
    `SQL_DESC_BASE_TABLE_NAME`, `SQL_DESC_BASE_COLUMN_NAME`.
  - Numeric fields (`NumericAttributePtr`, `SQLLEN`):
    `SQL_DESC_UPDATABLE`, `SQL_DESC_SEARCHABLE`, `SQL_DESC_CASE_SENSITIVE`,
    `SQL_DESC_AUTO_UNIQUE_VALUE`, `SQL_DESC_FIXED_PREC_SCALE`,
    `SQL_DESC_UNSIGNED`, `SQL_DESC_NUM_PREC_RADIX`.
- Values: the supplied wire value when present, else the Part 3 fallback.
- Existing gates and ABI rules unchanged: `SQL_INVALID_HANDLE`; need-data
  `HY010`; unprepared `HY010`; non-query `07005` (except `SQL_DESC_COUNT`
  which reports 0 and `SQL_SUCCESS`); column 0 bookmark record (synthesized
  `Column`, so all fourteen fields take the Part 3 fallback, `07009` while
  bookmarks are off); column past count `07009`; unknown field `HY091`;
  numeric fields ignore `CharacterAttributePtr`/`BufferLength`/
  `StringLengthPtr`; character fields ignore `NumericAttributePtr`; ANSI
  `StringLengthPtr` is the untruncated ANSI byte count, negative
  `BufferLength` `HY090`; wide `BufferLength`/`StringLengthPtr` in **bytes**,
  negative or odd `BufferLength` on a character field `HY090`, pair-safe
  truncation `01004`; null output pointers guarded.
- `SQL_DESC_COUNT` and the non-detail fields (`SQL_DESC_TYPE`,
  `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_DISPLAY_SIZE`,
  `SQL_DESC_LITERAL_PREFIX`/`SUFFIX`, etc.) are unchanged.

### `SQLGetDescField` / `SQLGetDescFieldW`

- Exposes the same fourteen fields with the **same values** as
  `SQLColAttribute`/`W` for the same column (one IRD record, one value).
- Integer width at the ABI boundary is unchanged (`descriptor_field_width`):
  `SQL_DESC_UNSIGNED`, `SQL_DESC_SEARCHABLE`, `SQL_DESC_FIXED_PREC_SCALE` are
  `SQLUSMALLINT`; `SQL_DESC_UPDATABLE`, `SQL_DESC_CASE_SENSITIVE`,
  `SQL_DESC_AUTO_UNIQUE_VALUE`, `SQL_DESC_NUM_PREC_RADIX` are `SQLUINTEGER`.
  Character fields write through the existing ANSI/wide string paths with the
  existing `HY090`/`01004` behavior.
- Gates unchanged: `SQL_INVALID_HANDLE`; need-data `HY010`; IRD requires a
  prepared or executed statement (`SQL_NO_DATA`/`HY007` otherwise); record
  number past the record count `SQL_NO_DATA`; bookmark record 0 as today;
  unknown field `HY091`; IRD writes are not part of this feature.
- Non-IRD descriptors (ARD/APD/IPD/explicit) have no wire detail and keep
  their current values and gates. The bookmark record is synthesized from a
  default `Column`, so its detail fields are the Part 3 fallbacks.

### `SQLGetDescRec` / `SQLGetDescRecW`

- Returns exactly the seven fixed record fields: `Name`
  (`SQL_DESC_NAME`), `Type` (`SQL_DESC_TYPE`), `SubType`
  (`SQL_DESC_DATETIME_INTERVAL_CODE`), `Length` (`SQL_DESC_OCTET_LENGTH`),
  `Precision` (`SQL_DESC_PRECISION`), `Scale` (`SQL_DESC_SCALE`), `Nullable`
  (`SQL_DESC_NULLABLE`). It does **not** return any of the fourteen detail
  fields (the reference lists the seven explicitly).
- Detail metadata does not alter any of the seven values: a result with detail
  fields present and one without produce identical `SQLGetDescRec` output for
  every column. `Type` keeps the existing `desc_rec_type` mapping (verbose
  `SQL_DATETIME` for the datetime family, `SQL_C_DEFAULT` when unset).
- Gates, null-pointer skipping, negative `BufferLength` `HY090`, and truncation
  `01004` are unchanged.

### State and consistency rules

- A supplied detail value is visible through `SQLColAttribute`/`W` and
  `SQLGetDescField`/`W` immediately after the prepare or execute that installed
  the result, and through `SQLGetDescField`/`W` on the IRD handle obtained with
  `SQL_ATTR_IMP_ROW_DESC`.
- Closing an executed prepared statement's cursor restores the prepared
  columns with the same detail values (`close_cursor` re-materializes the
  prepared `Column`s). `SQLMoreResults` installs the next result's detail
  values with that result's IRD. Catalog results (`SQLTables`, `SQLColumns`,
  etc.) use the host-built columns, which carry no detail fields, so their
  detail fields take the Part 3 fallbacks.
- `SQLPrepare` and `SQLExecute`/`SQLExecDirect` validate the detail values
  before installing anything (Part 4).

## Part 3 — Host fallback table

When a wire field is absent, the host must produce exactly the value the
current code produces (`sdk/src/odbc/descriptor/record.rs`,
`sdk/src/odbc/descriptor/field.rs`). This table is the fixture for every
fallback case.

| Descriptor field | Current host-derived value when the wire field is absent |
|---|---|
| `SQL_DESC_TYPE_NAME` | `type_name(type_code)`: `SQL_CHAR`→`"char"`, `SQL_VARCHAR`/`SQL_LONGVARCHAR`→`"varchar"`, `SQL_WCHAR`→`"nchar"`, `SQL_WVARCHAR`/`SQL_WLONGVARCHAR`→`"nvarchar"`, `SQL_NUMERIC`→`"numeric"`, `SQL_DECIMAL`→`"decimal"`, `SQL_INTEGER`→`"int"`, `SQL_SMALLINT`→`"smallint"`, `SQL_TINYINT`→`"tinyint"`, `SQL_BIGINT`→`"bigint"`, `SQL_FLOAT`→`"float"`, `SQL_REAL`→`"real"`, `SQL_DOUBLE`→`"double"`, `SQL_BIT`→`"bit"`, `SQL_TYPE_DATE`/`SQL_DATE`→`"date"`, `SQL_TYPE_TIME`/`SQL_TIME`→`"time"`, **`SQL_TYPE_TIMESTAMP`/`SQL_TIMESTAMP`→`"datetime"`**, `SQL_BINARY`→`"binary"`, `SQL_VARBINARY`/`SQL_LONGVARBINARY`→`"varbinary"`, **any other code including `SQL_GUID` (-11)→`""`** |
| `SQL_DESC_LOCAL_TYPE_NAME` | `type_name(type_code)` — the same string as `SQL_DESC_TYPE_NAME` (including `""` for `SQL_GUID` and `"datetime"` for timestamps) |
| `SQL_DESC_CATALOG_NAME` | `""` |
| `SQL_DESC_SCHEMA_NAME` | `""` |
| `SQL_DESC_TABLE_NAME` | `""` |
| `SQL_DESC_BASE_TABLE_NAME` | `""` |
| `SQL_DESC_BASE_COLUMN_NAME` | `""` |
| `SQL_DESC_UPDATABLE` | `2` (`SQL_ATTR_READWRITE_UNKNOWN`) |
| `SQL_DESC_SEARCHABLE` | `3` (`SQL_PRED_SEARCHABLE`) if the column's type family is character, else `2` (`SQL_PRED_BASIC`) |
| `SQL_DESC_CASE_SENSITIVE` | `0` (`SQL_FALSE`) |
| `SQL_DESC_AUTO_UNIQUE_VALUE` | `0` (`SQL_FALSE`) |
| `SQL_DESC_FIXED_PREC_SCALE` | `0` (`SQL_FALSE`) |
| `SQL_DESC_UNSIGNED` | `0` (`SQL_FALSE`) if the type family is exact numeric or approximate numeric, else `1` (`SQL_TRUE`) — so `SQL_BIT` (Bit family) and every non-numeric type fall back to `1` |
| `SQL_DESC_NUM_PREC_RADIX` | `2` if the type family is approximate numeric, `10` if exact numeric or `SQL_BIT`, else `0` |

Notes:

- **Supplying `type_name` for GUID/TIMESTAMP.** A sidecar that supplies
  `type_name` for a `SQL_GUID` column reports that string verbatim (for
  example `"uniqueidentifier"`); the host does not override it with the empty
  fallback. Likewise a supplied `type_name` for a `SQL_TYPE_TIMESTAMP` column
  replaces `"datetime"` verbatim. When `type_name` is absent the host keeps
  `""` for GUID and `"datetime"` for timestamps.
- **`local_type_name` independence.** `local_type_name` is its own presence
  bit. When it is absent the host falls back to `type_name(type_code)`
  regardless of whether `type_name` was supplied (a backend that supplies a
  native `type_name` and omits `local_type_name` therefore reports the
  host-derived `type_name(type_code)` for the localized name; ADR 0029 pins
  this strict per-field fallback). Supplying `local_type_name = ""` explicitly
  reports the empty string (no localized name).
- **Base names.** `base_catalog_name` supplies `SQL_DESC_CATALOG_NAME`,
  `base_schema_name` supplies `SQL_DESC_SCHEMA_NAME`, `base_table_name`
  supplies both `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME`, and
  `base_column_name` supplies `SQL_DESC_BASE_COLUMN_NAME`. Each is its own
  presence bit; an absent one takes its `""` fallback independently.
- **Bookmark column.** The synthesized bookmark `Column` has no `detail`
  message (no detail fields),
  so column 0 reports the fallback for every detail field: type name derived
  from the bookmark `type_code` (`SQL_BINARY` variable / `SQL_INTEGER` fixed),
  empty names, updatable 2, searchable 2, case-sensitive 0, auto-unique 0,
  fixed-prec-scale 0, unsigned 0 for the fixed integer and 1 for the variable
  binary, radix 10 for the fixed integer and 0 for the variable binary.
- `SQLDescribeCol` and `SQLGetDescRec` do not read any of these fields; the
  table is observable only through `SQLColAttribute` and `SQLGetDescField`.

## Part 4 — Validation and fallback rule

Consistent with the existing `nullability` carriage (phase-1
`sql-describe-col.md`, "SQL_NULLABLE_UNKNOWN carriage"):

- **Absent field:** host derives the Part 3 fallback. No error.
- **Present field, valid value:** host uses it verbatim in the IRD; no
  cross-validation against `type_code`, `column_size`, or other fields.
- **Present field, malformed value:** the result is a malformed reply. The
  host fails the operation that would install it with `SQL_ERROR`/`HY000`
  (`"The sidecar returned an invalid column detail"` or the ADR 0029
  message), installs **no result, no cursor, and no IRD records** (an existing
  IRD is left untouched), and does not partially fall back for that result.
  - `SQLPrepare` failure leaves the statement unprepared (no
    `mark_prepared`); a later `SQLNumResultCols`/`SQLDescribeCol` is
    `HY010`.
  - `SQLExecute`/`SQLExecDirect` failure leaves no result set installed; a
    later `SQLNumResultCols`/`SQLDescribeCol`/`SQLGetDescField` is `HY010`
    (or the previous prepared IRD on a prepared statement, per the existing
    static-page rule).
  - `SQLMoreResults` failure leaves the current result discarded per the
    existing next-result rule.
- What counts as malformed:
  - String fields (`type_name`, `local_type_name`, `base_catalog_name`,
    `base_schema_name`, `base_table_name`, `base_column_name`): never
    malformed. Any valid UTF-8 string is valid, including empty and arbitrary
    length; there is no length cap (the reference's `TYPE_NAME`/
    `LOCAL_TYPE_NAME` are `VARCHAR(128)` record fields, but the host does not
    reject a longer string).
  - `updatable`: any value outside `{0, 1, 2}`.
  - `searchable`: any value outside `{0, 1, 2, 3}`.
  - `num_prec_radix`: any value outside `{0, 2, 10}`, including any negative
    value.
  - Boolean attributes (`case_sensitive`, `auto_unique_value`,
    `fixed_prec_scale`, `unsigned`): proto `bool`, so there is no malformed
    case.
- The check runs inside the existing `materialize` gate before any record is
  installed, so a malformed detail value in any column of a result rejects the
  whole result; it is never per-column or per-entrypoint.

## Part 5 — Test matrix

The implementation Slice 1 must add the following tests. Every new expectation
must fail on its intended assertion (red) before the implementation, not on a
compile error; the proto compile updates (wire shape) land with the code.

| Tier | Test location | Cases |
|---|---|---|
| Proto wire | `crates/flex-odbc-proto/tests/wire.rs` | Round-trip a `Column` with `detail` present (each of the 13 `ColumnDetail` fields present) and with `detail` absent; a present `detail` with individual fields absent keeps those fields absent on the wire; `detail` absent stays absent; unknown fields from a newer sidecar decode on an older schema. |
| Proto schema compat | `crates/flex-odbc-proto/tests/schema_compat.rs` (`PROTO_COMPAT_BASE=main`) | Additive change passes with no `PROTOCOL_VERSION` change; no field renumbered or removed. |
| Host unit — descriptor | `sdk/src/odbc/descriptor/mod.rs` tests (and `record.rs` tests) | `materialize` stores supplied detail values; absent fields reproduce every row of the Part 3 table (including `SQL_GUID`→`""`, `SQL_TYPE_TIMESTAMP`→`"datetime"`, `SQL_BIT` unsigned 1/radix 10, searchable by family); supplied `type_name` for GUID and TIMESTAMP overrides; supplied empty string does not fall back; malformed `updatable`/`searchable`/`num_prec_radix` (including negative radix and radix values other than 0/2/10) makes `materialize` return false and leaves existing records untouched; absent `detail` equals a present `detail` with every field absent; `base_table_name` feeds both `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME`. |
| Host unit — ffi | `sdk/src/odbc/ffi/statement/mod.rs` tests | Prepare/execute with a malformed detail value returns `SQL_ERROR`/`HY000` and installs nothing; `close_cursor` restores the prepared columns' detail values; `SQLDescribeCol` and `SQLGetDescRec` outputs are identical with detail present and absent. |
| SDK conformance (mock sidecar) | new `test-harness/tests/statement_column_detail.rs` (modeled on `statement_column_nullability.rs`); add the split-test names to `test-harness/tests/ffi_statement_split.rs` if new split tests are added | `mock_column_detail_reaches_col_attribute_and_get_desc_field` (all 14 descriptor fields via `col_attribute_character`/`col_attribute_numeric` and `get_desc_field_character`/`get_desc_field_numeric` on the IRD handle; ANSI and wide where the harness exposes them; both entrypoints agree; `base_table_name` appears as both `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME`); `describe_col_and_get_desc_rec_ignore_column_detail`; `absent_column_detail_derives_the_fallback` (GUID type_name `""`, TIMESTAMP `"datetime"`, bit unsigned/radix, character searchable 3); `supplied_type_name_overrides_guid_and_timestamp`; `empty_string_detail_is_not_absent`; `invalid_column_detail_is_a_malformed_reply` (prepare and execute: `SQL_ERROR`/`HY000`, then `num_result_cols`/`describe_col` `HY010`; cases for `updatable`, `searchable`, and `num_prec_radix` including negative radix); `column_zero_bookmark_uses_the_fallback`; `wide_column_detail_uses_byte_lengths_and_pair_safe_truncation` (SQLColAttributeW/GetDescFieldW). |
| SDK conformance — existing | existing `statement_describe_col.rs`, `statement_col_attribute.rs`, `statement_descriptor.rs`, `statement_column_nullability.rs` | Must stay green unchanged: the mock default omits detail fields, so every current expectation reads the Part 3 fallback. |
| ABI tests | `sdk/abi-tests/tests/statement_descriptor.rs` (and `statement_describe.rs`) | Wide/ANSI ABI of the new fields at their `descriptor_field_width` integer widths (`SQLUSMALLINT` for unsigned/searchable/fixed-prec-scale, `SQLUINTEGER` for updatable/case-sensitive/auto-unique/num-prec-radix) and the character fields' byte-count `BufferLength`. |
| Cross-implementation / samples | `samples/rust-sample/src/view/result_projection.rs` (exhaustive `Column` literal; use the new optional fields or `..Default::default()`), C# and Java regenerated bindings, `crates/flex-odbc-server` | Compile and existing tests pass; no sample behavior change required (samples may keep omitting detail fields). The mock sidecar and server crate `Column` literals compile with the new fields absent. |
| Sidecar guide | `docs/developer/sidecar-guide.md` §7 | Document the optional detail fields, the fallback table, and the malformed-reply rule in Slice 1. |

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLDescribeCol`/`W` on a result with detail present or absent | `SQL_SUCCESS` | none | identical five core outputs; detail not observable |
| `SQLColAttribute`/`W` detail field, wire value present and valid | `SQL_SUCCESS` (or `SQL_SUCCESS_WITH_INFO` on truncation) | `01004` on truncation | supplied value verbatim, at the field's ABI width |
| `SQLColAttribute`/`W` detail field, wire value absent | `SQL_SUCCESS` | none | Part 3 fallback |
| `SQLColAttribute`/`W` supplied `type_name` on `SQL_GUID` / `SQL_TYPE_TIMESTAMP` | `SQL_SUCCESS` | none | supplied string (not `""` / `"datetime"`) |
| `SQLColAttribute`/`W` supplied `type_name = ""` | `SQL_SUCCESS` | none | `""` (no fallback) |
| `SQLGetDescField`/`W` detail field | `SQL_SUCCESS` (or `01004`) | none / `01004` | same value as `SQLColAttribute`/`W` |
| `SQLGetDescRec`/`W` on a result with detail present or absent | `SQL_SUCCESS` | none | identical seven fields; detail not observable |
| Prepare/execute with a malformed detail value (out-of-range `updatable`/`searchable`/radix) | `SQL_ERROR` | `HY000` | no result, cursor, or IRD installed |
| `SQLDescribeCol`/`SQLNumResultCols` after the failed install | `SQL_ERROR` | `HY010` | nothing installed |
| Bookmark column 0 detail field (bookmarks on) | `SQL_SUCCESS` | none | Part 3 fallback on the synthesized record |

## Replay plan

- **No new scenarios and no capture change.** `test-data/expected/function-baselines.json`,
  `query-baselines.json`, `tools/sqlserver-baseline/Scenarios/`, and
  `REQUIRED_SCENARIOS` are unchanged; no golden pin changes.
- Every scenario in this spec is classified **flex** (host + mock-sidecar
  conformance, plus proto/host/ABI unit tiers). None is `capture-only`,
  `portable`, `dm`, or `server`; **no scenario is `PENDING_REPLAY`**.
- Existing replay scenarios stay green because the mock sidecar omits the
  detail fields by default and the host fallback reproduces the current
  derived values exactly.
- `DriverApi` methods used by the new conformance test already exist
  (`describe_col`, `col_attribute_numeric`, `col_attribute_character`,
  `get_desc_field_numeric`, `get_desc_field_character`,
  `get_desc_field_numeric_w`, `get_desc_field_character_w`, `get_desc_rec`,
  `get_desc_rec_w`, `get_stmt_attr_handle`, `num_result_cols`); the wide
  `col_attribute_character_w` form should be checked and added if the harness
  lacks it (Slice 1, `test-harness/src/lib.rs`).
- Verification commands (Slice 1):

  ```powershell
  cargo test -q -p flex-odbc-proto --test wire -- --test-threads=1
  $env:PROTO_COMPAT_BASE = 'main'; cargo test -q -p flex-odbc-proto --test schema_compat
  cargo test -q -p flex-odbc --lib -- --test-threads=1
  cargo build -q -p flex-odbc-test-harness
  cargo test -q -p flex-odbc-test-harness --test statement_column_detail -- --test-threads=1
  cargo test -q -p flex-odbc-abi-tests --test statement_descriptor -- --test-threads=1
  ```

- Existing suites that must stay green: `statement_describe_col`,
  `statement_col_attribute`, `statement_descriptor`,
  `statement_column_nullability`, `wire_evolution`, `grpc_conformance`.

## B1 note

Not applicable. No captured SQL and no SQL Server baseline scenario is added
or changed; this feature is wire metadata and host derivation only.

## Staged implementation slices

- **Slice 0 (this spec + ADR 0029, docs-only).** No code, proto, baseline,
  mock, or sample change. `docs/test-specs/phase-10/column-detail-metadata.md`
  is the fixture contract; ADR 0029 fixes the exact proto shape and the
  slice list.
- **Slice 1 (follow-up task `column-detail-metadata`).** Add the optional
  detail fields to `proto/result.proto` (no `PROTOCOL_VERSION` bump); decode
  and validate them in the host (`sdk/src/odbc/descriptor/`,
  `sdk/src/odbc/ffi/statement/`), materializing once into the IRD; keep the
  Part 3 fallback for absent fields; update every `Column` literal in the mock
  sidecar (`test-harness/src/bin/mock_sidecar/`), the server crate
  (`crates/flex-odbc-server/`), and the Rust sample
  (`samples/rust-sample/`), regenerating C#/Java bindings; add the Part 5
  tests; update `docs/developer/sidecar-guide.md` §7; reconcile the phase-1
  and phase-5 specs (`sql-describe-col.md`, `sql-col-attribute.md`,
  `sql-get-desc-field.md`, `sql-get-desc-rec.md`) where they list the
  derived/empty values, noting the new supplied-value path. Any operator-owned
  `.claude/rules/wire-protocol.md` or `odbc-behavior.md` wording change goes
  through the architect as a draft, not a lane edit.

## Resolved design decisions (ADR 0029)

The architect resolved every open question; the fixture pins these:

1. **Wire shape.** `Column` gains `ColumnDetail detail = 7` (message presence;
   an absent `detail` means all thirteen fields fall back). `ColumnDetail`
   has the thirteen proto3 `optional` fields in the Part 1 order (strings
   1-6, `updatable` 7, `searchable` 8, `case_sensitive` 9,
   `auto_unique_value` 10, `fixed_prec_scale` 11, `unsigned` 12,
   `num_prec_radix` 13).
2. **Base names.** `base_catalog_name`, `base_schema_name`,
   `base_table_name`, `base_column_name`; `base_table_name` feeds both
   `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME`; no separate
   base-table field.
3. **Booleans.** `case_sensitive`, `auto_unique_value`, `fixed_prec_scale`,
   and `unsigned` are proto `bool`; no out-of-range boolean malformed case.
4. **`num_prec_radix` range.** `optional int32`; valid set `{0, 2, 10}`; any
   other present value (including negative) is malformed → `HY000`.
   `updatable` valid `{0, 1, 2}`; `searchable` valid `{0, 1, 2, 3}`.
5. **`local_type_name` fallback.** Absent `local_type_name` derives
   `type_name(type_code)` (strict per-field fallback, not the supplied
   `type_name`).
6. **Cross-validation.** None against `type_code`; supplied values are
   reported verbatim.
7. **String length cap.** None; any UTF-8 string including empty and
   arbitrary length is valid.
8. **Reference spelling variance.** A note only: the SQLColAttribute page uses
   `SQL_ATTR_READONLY`/`SQL_ATTR_WRITE` and the SQLSetDescField page
   `SQL_ATTR_READ_ONLY`/`SQL_ATTR_WRITE`; both denote 0/1/2. Slice 1 uses the
   numeric values.

No capture contradicts the reference for this feature (no capture is
involved). No open questions remain.

## Acceptance criteria

- `docs/test-specs/phase-10/column-detail-metadata.md` exists on the fixture
  commit with the reference digest, wire contract, per-entrypoint contract,
  fallback table, validation rule, test matrix, replay plan, slices, and
  resolved ADR 0029 decisions above.
- Slice 0 changes no code, proto, baseline, `.claude/`, `docs/deferred/`, or
  `test-data/expected/*` file.
- Slice 1 (follow-up) makes every Part 5 test pass, keeps every existing suite
  green with the mock default omitting detail fields, and updates the sidecar
  guide.
