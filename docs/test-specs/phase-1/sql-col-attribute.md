# SQLColAttribute (Phase 1)

This spec covers `SQLColAttribute`, the third Phase 1 metadata function
(ADR 0003 section 6, Sequencing step 2). It reads a field of one record (or the
`SQL_DESC_COUNT` header field) from the statement's implementation row
descriptor (IRD) and reports it as a numeric `SQLLEN` or a character buffer; it
is host-local and does not cross the transport. The behavior is captured from
`odbc32.dll` (the Windows Driver Manager) against the SQL Server driver
(`SQLSRV32.DLL` 10.00.26100, DBMS 16.00.4245). Twenty-four scenarios are
appended to the `Metadata` domain list after the `describe_col_*` scenarios; the
fixture adds 5,774 JSON lines and leaves every pre-existing scenario object
byte-identical. No flex-odbc implementation exists yet; every outcome below is
the captured SQL Server / Driver Manager behavior.

Only the ANSI `SQLColAttribute` is captured and required now.
`SQLColAttributeW` belongs to the wide-entrypoint phase (Phase 5). This function
is not a C target type, so `SQL_C_CHAR`/`SQL_C_WCHAR` are not involved; the
entrypoint width decides the character encoding.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- [Descriptor Fields](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/descriptor-fields?view=sql-server-ver17)
- [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size?view=sql-server-ver17)
- [Column Size](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size?view=sql-server-ver17),
  [Decimal Digits](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/decimal-digits?view=sql-server-ver17),
  [Transfer Octet Length](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/transfer-octet-length?view=sql-server-ver17),
  [Display Size](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/display-size?view=sql-server-ver17)
- [Data Type Identifiers and Descriptors](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/data-type-identifiers-and-descriptors?view=sql-server-ver17)
- Related: [SQLDescribeCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17),
  [SQLNumResultCols](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17),
  [SQLSetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLColAttribute(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   ColumnNumber,
     SQLUSMALLINT   FieldIdentifier,
     SQLPOINTER     CharacterAttributePtr,
     SQLSMALLINT    BufferLength,
     SQLSMALLINT *  StringLengthPtr,
     SQLLEN *       NumericAttributePtr);
```

## Semantics from the reference

- `ColumnNumber` is 1-based and may describe columns in any order. Column 0 is
  the bookmark column: with `SQL_ATTR_USE_BOOKMARKS` off (the default) it is
  `07009`, and only `SQL_DESC_TYPE`/`SQL_DESC_OCTET_LENGTH` are defined for it.
  A value greater than the result column count is `07009`. `SQL_DESC_COUNT`
  ignores `ColumnNumber` entirely.
- `FieldIdentifier` selects an IRD record field or the `SQL_DESC_COUNT` header
  field. Numeric fields are returned through `NumericAttributePtr`; character
  fields through `CharacterAttributePtr`. The driver ignores the unused output
  pointers and arguments.
- An ODBC 3.x driver must return a value for every defined field. If a field
  does not apply, the driver returns 0 or an empty string. A field identifier
  that is not defined and not implementation-defined is `HY091`; a field the
  driver does not support is `HYC00`.
- `CharacterAttributePtr` may be null: no text is written, but
  `StringLengthPtr` still receives the total length. For character data,
  `StringLengthPtr` is the number of bytes available (excluding the NUL); if it
  is greater than or equal to `BufferLength`, the text is truncated to
  `BufferLength` - 1 bytes plus a NUL terminator and the call is
  `SQL_SUCCESS_WITH_INFO`/`01004`.
- `NumericAttributePtr` points to a `SQLLEN`. A driver may write fewer than all
  bits, so an application must zero the value first; the capture helper does.
- The function is valid only after `SQLPrepare`, `SQLExecute`, `SQLExecDirect`,
  or a catalog function. Before that, or after the cursor is closed
  (`SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`), it is `SQL_ERROR`/`HY010`.
- A prepared statement that is not a cursor-specification is `07005` for every
  field except `SQL_DESC_COUNT`, which reports 0 and succeeds.
- `HY090` applies to a negative `BufferLength` other than `SQL_NTS`. The other
  listed states (`01000`, `HY001`, `HY008`, `HY013`, `HY117`, `HYT01`, `IM001`,
  `IM017`, `IM018`) have no reachable path in this host slice (no async, cancel,
  timeout, suspended transaction, or unsupported-function support).
- ODBC 3.x keeps the ODBC 2.x `SQL_COLUMN_LENGTH`, `SQL_COLUMN_PRECISION`, and
  `SQL_COLUMN_SCALE` identifiers distinct from `SQL_DESC_LENGTH`,
  `SQL_DESC_PRECISION`, and `SQL_DESC_SCALE`; an ODBC 3.x driver must accept
  both. `SQL_COLUMN_COUNT`, `SQL_COLUMN_NAME`, and `SQL_COLUMN_NULLABLE` are
  mapped to their `SQL_DESC_*` counterparts by the Driver Manager before the
  driver sees them.
- The descriptor field values are column metadata, not data; the function reads
  the statement's IRD and sends nothing to the sidecar.

## Field identifiers captured

Numeric: `SQL_DESC_CONCISE_TYPE` (2), `SQL_DESC_TYPE` (1002),
`SQL_DESC_NULLABLE` (1008), `SQL_DESC_PRECISION` (1005),
`SQL_COLUMN_PRECISION` (4), `SQL_DESC_SCALE` (1006), `SQL_COLUMN_SCALE` (5),
`SQL_DESC_LENGTH` (1003), `SQL_COLUMN_LENGTH` (3),
`SQL_DESC_OCTET_LENGTH` (1013), `SQL_DESC_DISPLAY_SIZE` (6),
`SQL_DESC_UNSIGNED` (8), `SQL_DESC_UPDATABLE` (10), `SQL_DESC_SEARCHABLE` (13),
`SQL_DESC_CASE_SENSITIVE` (12), `SQL_DESC_AUTO_UNIQUE_VALUE` (11),
`SQL_DESC_NUM_PREC_RADIX` (32), `SQL_DESC_FIXED_PREC_SCALE` (9),
`SQL_DESC_UNNAMED` (1012), `SQL_DESC_COUNT` (1001).

Character: `SQL_DESC_NAME` (1011), `SQL_DESC_LABEL` (18),
`SQL_DESC_TYPE_NAME` (14), `SQL_DESC_TABLE_NAME` (15),
`SQL_DESC_BASE_COLUMN_NAME` (22), `SQL_DESC_BASE_TABLE_NAME` (23),
`SQL_DESC_SCHEMA_NAME` (16), `SQL_DESC_CATALOG_NAME` (17),
`SQL_DESC_LITERAL_PREFIX` (27), `SQL_DESC_LITERAL_SUFFIX` (28),
`SQL_DESC_LOCAL_TYPE_NAME` (29).

The helper records the field-identifier symbol in the step `args` (the invalid
field is recorded as `FieldIdentifier(9999)`).

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`)
are skipped by the matcher; the SQL Server `connect` warning records are not
asserted. The scenario helper records each attribute call as step
`col_attribute`, `col_attribute_2`, ... in call order.

Column families and result sets:

- `select customer_id, name from customers order by customer_id` - INTEGER
  (column 1) and WVARCHAR(64) (column 2); two-column count.
- `select country from customers order by customer_id` - VARCHAR(2).
- `select credit_limit from customers order by customer_id` - DECIMAL(10,2).
- `select created_at from customers order by customer_id` - TIMESTAMP.
- `select active from customers order by customer_id` - BIT.
- `select rating from customers order by customer_id` - FLOAT.
- `select cast(null as int) as nullable_value` - nullable INTEGER with an alias.
- `set nocount on` - successful non-query.

Added by this fixture commit (all after `describe_col_after_free_stmt_drop`):

- `col_attribute_core_integer` (flex / portable) - INTEGER: the numeric core
  attributes and the ODBC 2.x LENGTH/PRECISION/SCALE aliases.
- `col_attribute_info_integer` (flex / portable) - INTEGER: the informational
  attributes plus `SQL_DESC_COUNT` (2 for the two-column select).
- `col_attribute_character_integer` (flex / portable) - INTEGER: every character
  attribute.
- `col_attribute_core_varchar` (flex / portable) - VARCHAR(2): core attributes,
  the character-side information fields, and the type name/literals.
- `col_attribute_core_wvarchar` (flex / portable) - WVARCHAR(64): core
  attributes and the wide type name/literals.
- `col_attribute_core_decimal` (flex / portable) - DECIMAL(10,2): core
  attributes, fixed-precision/radix/unsigned, and type name/literals.
- `col_attribute_core_timestamp` (flex / portable) - TIMESTAMP: verbose versus
  concise type, fractional-seconds precision, and type name/literals.
- `col_attribute_core_bit` (flex / portable) - BIT: core attributes, radix,
  unsigned, and type name/literals.
- `col_attribute_core_double` (flex / portable) - FLOAT: approximate-numeric
  precision in bits, radix 2, and type name/literals.
- `col_attribute_nullable` (flex / portable) - the aliased `cast(null as int)`:
  nullability, concise type, `SQL_DESC_UNNAMED`, and the alias from
  `NAME`/`LABEL`.
- `col_attribute_count_after_non_query` (flex / portable) - `SQL_DESC_COUNT` is
  the exception to the no-columns rule: a successful non-query reports 0.
- `col_attribute_after_non_query` (flex / portable) - another field on a
  successful non-query is `07005`.
- `col_attribute_before_execute` (flex / portable) - a never-executed statement
  is `HY010`.
- `col_attribute_after_close_cursor` (flex / portable) - execute, close the
  cursor, then read a field: `HY010`.
- `col_attribute_after_free_stmt_close` (flex / portable) - the same sequence
  with `SQLFreeStmt(SQL_CLOSE)`: `HY010`.
- `col_attribute_column_zero` (flex / portable) - `ColumnNumber` 0 with
  bookmarks off: `07009`.
- `col_attribute_column_out_of_range` (flex / portable) - `ColumnNumber` 3 on a
  two-column select: `07009`.
- `col_attribute_invalid_field` (flex / portable) - `FieldIdentifier` 9999:
  `HY091`.
- `col_attribute_after_disconnect` (flex / portable) - execute, disconnect, then
  read a field: D1 invalidation makes it `SQL_INVALID_HANDLE`.
- `col_attribute_null_handle` (flex / dm) - a null statement handle is screened
  by the Driver Manager.
- `col_attribute_after_free_stmt_drop` (flex / dm) - a field read on the stale
  handle after `SQL_DROP` is screened by the Driver Manager.
- `col_attribute_name_truncated` (flex / portable) - `SQL_DESC_NAME` on
  `customer_id` (eleven characters) into a four-byte buffer: `01004` with
  `"cus"`; the captured `StringLengthPtr` is recorded but not asserted (see
  "Conflicts / pending").
- `col_attribute_null_character_buffer` (flex / portable) - a null
  `CharacterAttributePtr` still returns the length; the captured length is
  recorded but not asserted (see "Conflicts / pending").
- `col_attribute_count_ignores_column` (flex / portable) - `SQL_DESC_COUNT` with
  `ColumnNumber` 99 still reports 2.

## Expected outcomes

From `test-data/expected/function-baselines.json`. `—` means not captured or
not applicable. In the success table the field order is the step order:
`col_attribute`, `col_attribute_2`, ... Values are the captured numeric
`result.value`; character values are `text` (with the captured `stringLength`).

Success scenarios:

| Scenario | Return | Captured values (field = value) | Match |
|---|---|---|---|
| `col_attribute_core_integer` | `SQL_SUCCESS` | CONCISE_TYPE=4, TYPE=4, NULLABLE=0, PRECISION=10, COLUMN_PRECISION=10, SCALE=0, COLUMN_SCALE=0, LENGTH=10, COLUMN_LENGTH=4, OCTET_LENGTH=4, DISPLAY_SIZE=11 | return, result |
| `col_attribute_info_integer` | `SQL_SUCCESS` | UNSIGNED=0, UPDATABLE=2, SEARCHABLE=2, CASE_SENSITIVE=0, AUTO_UNIQUE_VALUE=0, NUM_PREC_RADIX=10, FIXED_PREC_SCALE=0, UNNAMED=0, COUNT=2 | return, result |
| `col_attribute_character_integer` | `SQL_SUCCESS` | NAME="customer_id"(11), LABEL="customer_id"(11), TYPE_NAME="int"(3), TABLE_NAME=""(0), BASE_COLUMN_NAME=""(0), BASE_TABLE_NAME=""(0), SCHEMA_NAME=""(0), CATALOG_NAME=""(0), LITERAL_PREFIX=""(0), LITERAL_SUFFIX=""(0), LOCAL_TYPE_NAME="int"(3) | return, result |
| `col_attribute_core_varchar` | `SQL_SUCCESS` | CONCISE_TYPE=12, TYPE=12, NULLABLE=0, PRECISION=2, COLUMN_PRECISION=2, SCALE=0, COLUMN_SCALE=0, LENGTH=2, COLUMN_LENGTH=2, OCTET_LENGTH=2, DISPLAY_SIZE=2, UNSIGNED=1, SEARCHABLE=3, CASE_SENSITIVE=0, NUM_PREC_RADIX=0, TYPE_NAME="varchar"(7), LITERAL_PREFIX="'"(1), LITERAL_SUFFIX="'"(1) | return, result |
| `col_attribute_core_wvarchar` | `SQL_SUCCESS` | CONCISE_TYPE=-9, TYPE=-9, NULLABLE=0, PRECISION=64, COLUMN_PRECISION=64, SCALE=0, COLUMN_SCALE=0, LENGTH=64, COLUMN_LENGTH=128, OCTET_LENGTH=128, DISPLAY_SIZE=64, TYPE_NAME="nvarchar"(8), LITERAL_PREFIX="N'"(2), LITERAL_SUFFIX="'"(1) | return, result |
| `col_attribute_core_decimal` | `SQL_SUCCESS` | CONCISE_TYPE=3, TYPE=3, NULLABLE=0, PRECISION=10, COLUMN_PRECISION=10, SCALE=2, COLUMN_SCALE=2, LENGTH=10, COLUMN_LENGTH=12, OCTET_LENGTH=12, DISPLAY_SIZE=12, FIXED_PREC_SCALE=0, NUM_PREC_RADIX=10, UNSIGNED=0, TYPE_NAME="decimal"(7), LITERAL_PREFIX=""(0), LITERAL_SUFFIX=""(0) | return, result |
| `col_attribute_core_timestamp` | `SQL_SUCCESS` | CONCISE_TYPE=93, TYPE=9, NULLABLE=0, PRECISION=3, COLUMN_PRECISION=23, SCALE=3, COLUMN_SCALE=3, LENGTH=23, COLUMN_LENGTH=16, OCTET_LENGTH=16, DISPLAY_SIZE=23, TYPE_NAME="datetime"(8), LITERAL_PREFIX="'"(1), LITERAL_SUFFIX="'"(1) | return, result |
| `col_attribute_core_bit` | `SQL_SUCCESS` | CONCISE_TYPE=-7, TYPE=-7, NULLABLE=0, PRECISION=1, COLUMN_PRECISION=1, SCALE=0, COLUMN_SCALE=0, LENGTH=1, COLUMN_LENGTH=1, OCTET_LENGTH=1, DISPLAY_SIZE=1, NUM_PREC_RADIX=10, UNSIGNED=1, TYPE_NAME="bit"(3), LITERAL_PREFIX=""(0), LITERAL_SUFFIX=""(0) | return, result |
| `col_attribute_core_double` | `SQL_SUCCESS` | CONCISE_TYPE=6, TYPE=6, NULLABLE=0, PRECISION=53, COLUMN_PRECISION=15, SCALE=0, COLUMN_SCALE=0, LENGTH=53, COLUMN_LENGTH=8, OCTET_LENGTH=8, DISPLAY_SIZE=24, NUM_PREC_RADIX=2, UNSIGNED=0, TYPE_NAME="float"(5), LITERAL_PREFIX=""(0), LITERAL_SUFFIX=""(0) | return, result |
| `col_attribute_nullable` | `SQL_SUCCESS` | NULLABLE=1, CONCISE_TYPE=4, UNNAMED=0, NAME="nullable_value"(14), LABEL="nullable_value"(14), TYPE_NAME="int"(3) | return, result |
| `col_attribute_count_after_non_query` | `SQL_SUCCESS` | COUNT=0 | return, result |
| `col_attribute_count_ignores_column` | `SQL_SUCCESS` | COUNT=2 (ColumnNumber 99) | return, result |

Error and edge scenarios:

| Scenario | Step id | Call | Return | SQLSTATE | Captured result | Match |
|---|---|---|---|---|---|---|
| `col_attribute_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_non_query` | `col_attribute` | CONCISE_TYPE | `SQL_ERROR` | `07005` | — | return, sql_state |
| `col_attribute_before_execute` | `col_attribute` | CONCISE_TYPE on a never-executed statement | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `col_attribute_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id ...")` | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_close_cursor` | `col_attribute` | CONCISE_TYPE after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `col_attribute_after_free_stmt_close` | `exec_direct` | the same select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_free_stmt_close` | `col_attribute` | CONCISE_TYPE after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `col_attribute_column_zero` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_column_zero` | `col_attribute` | CONCISE_TYPE, column 0 | `SQL_ERROR` | `07009` | — | return, sql_state |
| `col_attribute_column_out_of_range` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_column_out_of_range` | `col_attribute` | CONCISE_TYPE, column 3 | `SQL_ERROR` | `07009` | — | return, sql_state |
| `col_attribute_invalid_field` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_invalid_field` | `col_attribute` | `FieldIdentifier(9999)` | `SQL_ERROR` | `HY091` | — | return, sql_state |
| `col_attribute_after_disconnect` | `exec_direct` | one-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — (null) | — | return, sql_state |
| `col_attribute_after_disconnect` | `col_attribute` | CONCISE_TYPE after disconnect | `SQL_INVALID_HANDLE` | — (null) | — | return, sql_state |
| `col_attribute_null_handle` | `col_attribute` | `SQLColAttribute(NULL, 1, ...)` | `SQL_INVALID_HANDLE` | — | — | return |
| `col_attribute_after_free_stmt_drop` | `exec_direct` | one-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_free_stmt_drop` | `free_stmt_SQL_DROP` | `SQLFreeStmt(stmt, SQL_DROP)` | `SQL_SUCCESS` | — | — | return |
| `col_attribute_after_free_stmt_drop` | `col_attribute` | CONCISE_TYPE on the stale handle | `SQL_INVALID_HANDLE` | — | — | return |
| `col_attribute_name_truncated` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_name_truncated` | `col_attribute` | NAME, BufferLength 4 | `SQL_SUCCESS_WITH_INFO` | `01004` | text `"cus"`, stringLength 22 (recorded, not matched) | return, sql_state |
| `col_attribute_null_character_buffer` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_null_character_buffer` | `col_attribute` | NAME, null buffer | `SQL_SUCCESS` | — | text `null`, stringLength 22 (recorded, not matched) | return |

Captured (unmatched) detail:

- `07009` for column 0 carries the Driver Manager's
  `Invalid descriptor index`; the out-of-range `07009` is the SQL Server
  driver's. The `HY010` steps carry
  `[Microsoft][ODBC Driver Manager] Function sequence error`. The non-query
  `07005` carries
  `[Microsoft][ODBC SQL Server Driver]Prepared statement is not a
  cursor-specification`. Message text is advisory; the matched field is the
  SQLSTATE.
- `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE. The
  disconnect step matches `sql_state` and the capture records none, so the host
  must also leave no diagnostic state for the invalid handle.
- The truncation and null-buffer steps record `stringLength` 22. That is the
  Driver Manager's wide (UTF-16) byte count left behind by its ANSI-to-Unicode
  thunk; the ANSI reference value for `"customer_id"` is 11. The captured text
  is `"cus"` (three bytes) on the truncation step. See "Conflicts / pending".
- Every pre-existing scenario object is byte-identical; the fixture diff is
  add-only.

## Host behavior implied

`SQLColAttribute` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **Source of truth:** the statement's IRD is materialized from `Result.columns`
  when `SQLExecDirect` installs a result set (ADR 0003 section 3). A record owns
  the wire `Column { name, type_code, column_size, decimal_digits, nullable }`.
  The host must add the derived fields the wire does not carry (ADR 0003
  section 3); the capture pins the derivation below. `name` is always the label
  the driver reported (the alias when one was used).
- **Numeric derivation** (all captured values; `column_size` is the wire value,
  e.g. 53 for FLOAT, not the ODBC 2.x display precision 15):

| Field | Rule |
|---|---|
| `SQL_DESC_CONCISE_TYPE` | `type_code`. |
| `SQL_DESC_TYPE` | `type_code`, except datetime types (91/92/93) report `SQL_DATETIME` (9). |
| `SQL_DESC_NULLABLE` | 1 when `Column.nullable`, else 0. The wire bool cannot express `SQL_NULLABLE_UNKNOWN` (2). |
| `SQL_DESC_PRECISION` | `column_size` for character, exact/approximate numeric, and BIT; `decimal_digits` (fractional seconds) for datetime. |
| `SQL_COLUMN_PRECISION` | The ODBC 2.x column size: character `column_size`; INTEGER `column_size` (10); DECIMAL `column_size` (10); BIT `column_size` (1); TIMESTAMP `20 + decimal_digits` (23); FLOAT is the special case **15**, not `column_size` (53). |
| `SQL_DESC_SCALE` | `decimal_digits` for DECIMAL/NUMERIC and datetime; 0 otherwise. |
| `SQL_COLUMN_SCALE` | Same capture values as `SQL_DESC_SCALE`. |
| `SQL_DESC_LENGTH` | Character/numeric/BIT `column_size`; TIMESTAMP `20 + decimal_digits` (23). |
| `SQL_COLUMN_LENGTH` | The ODBC 2.x byte length: INTEGER 4, VARCHAR 2, WVARCHAR 128, DECIMAL `column_size + 2` (12), TIMESTAMP 16, BIT 1, FLOAT 8. |
| `SQL_DESC_OCTET_LENGTH` | Character `column_size` times the character width (1 for CHAR/VARCHAR, 2 for WCHAR/WVARCHAR); DECIMAL/NUMERIC `column_size + 2`; INTEGER 4; FLOAT 8; BIT 1; TIMESTAMP 16. |
| `SQL_DESC_DISPLAY_SIZE` | Character `column_size`; DECIMAL `column_size + 2`; INTEGER 11; FLOAT 24; BIT 1; TIMESTAMP `20 + decimal_digits`. |
| `SQL_DESC_UNSIGNED` | 1 for character and BIT; 0 for signed numerics. |
| `SQL_DESC_UPDATABLE` | 2 (`SQL_ATTR_READWRITE_UNKNOWN`) for the captured INTEGER base-column select; the same rule applies to the other simple base-column selects (not captured per type). |
| `SQL_DESC_SEARCHABLE` | 2 (`SQL_PRED_BASIC`) for INTEGER and 3 (`SQL_PRED_SEARCHABLE`) for VARCHAR; other types by the same numeric/character family rule (not captured per type). |
| `SQL_DESC_CASE_SENSITIVE` | 0 for noncharacter and for the fixture's case-insensitive collation. |
| `SQL_DESC_AUTO_UNIQUE_VALUE` | 0 (no identity columns). |
| `SQL_DESC_NUM_PREC_RADIX` | 2 for approximate numerics; 10 for exact numerics and BIT; 0 for character (see "Conflicts / pending" for BIT). |
| `SQL_DESC_FIXED_PREC_SCALE` | 0. |
| `SQL_DESC_UNNAMED` | 0 (`SQL_NAMED`) when the wire name is non-empty. |
| `SQL_DESC_COUNT` | The IRD record count; 0 for a successful non-query. `ColumnNumber` is ignored. |

- **Character derivation:**

| Field | Rule |
|---|---|
| `SQL_DESC_NAME`, `SQL_DESC_LABEL` | `Column.name` (the alias when present). |
| `SQL_DESC_TYPE_NAME` | 4 `"int"`, 12 `"varchar"`, -9 `"nvarchar"`, 3 `"decimal"`, 93 `"datetime"`, -7 `"bit"`, 6 `"float"`. |
| `SQL_DESC_TABLE_NAME`, `SQL_DESC_BASE_COLUMN_NAME`, `SQL_DESC_BASE_TABLE_NAME`, `SQL_DESC_SCHEMA_NAME`, `SQL_DESC_CATALOG_NAME` | Empty string for the captured simple column selects (the reference's "cannot be determined" fallback; the wire carries no source names). |
| `SQL_DESC_LITERAL_PREFIX` | VARCHAR `"'"`; WVARCHAR `"N'"`; TIMESTAMP `"'"`; INTEGER/DECIMAL/BIT/FLOAT `""`. |
| `SQL_DESC_LITERAL_SUFFIX` | VARCHAR/TIMESTAMP/WVARCHAR `"'"`; INTEGER/DECIMAL/BIT/FLOAT `""`. |
| `SQL_DESC_LOCAL_TYPE_NAME` | Same as `SQL_DESC_TYPE_NAME` for the captured types (`"int"`). |

- **State gates and error precedence:**
  1. A stale token or disconnected connection is `SQL_INVALID_HANDLE` (D1),
     checked first, before any descriptor read.
  2. A statement with no successful execute (`SQL_CLOSE`/`SQLCloseCursor`
     cleared it) is `SQL_ERROR`/`HY010`.
  3. A successful non-query: `SQL_DESC_COUNT` succeeds with 0; every other field
     is `SQL_ERROR`/`07005`. Check this before the column index so
     `set nocount on` + column 1 is `07005`.
  4. `SQL_DESC_COUNT` ignores `ColumnNumber`; for other fields `ColumnNumber` 0
     (bookmarks off) or greater than the IRD record count is `07009`.
  5. A `FieldIdentifier` that is not defined/implementation-defined is `HY091`.
     The capture used a valid column, so the relative precedence of `HY091` and
     `07009` is not pinned; a field-first or column-first check is acceptable as
     long as each captured scenario matches.
  6. A negative `BufferLength` is `HY090` (reference/DM; not captured below the
     Driver Manager).
- **Character conversion and truncation:** the ANSI entrypoint writes the field
  in the active code page (`platform::encode_ansi`), at most `BufferLength` bytes
  including the NUL. `StringLengthPtr` is the untruncated ANSI byte count. When
  the text does not fit, copy `BufferLength` - 1 bytes plus NUL, set
  `StringLengthPtr` to the full length, and return
  `SQL_SUCCESS_WITH_INFO`/`01004`; otherwise copy the text plus NUL and return
  `SQL_SUCCESS`. A null `CharacterAttributePtr` writes nothing and still sets
  `StringLengthPtr`. The capture's 22 is a Driver Manager thunk artifact; the
  host should implement the reference's 11 (see "Conflicts / pending").
- **ANSI and wide:** only the ANSI `SQLColAttribute` is captured and required
  now. `SQLColAttributeW` belongs to Phase 5; its `BufferLength` and
  `StringLengthPtr` count `SQLWCHAR` units and the text is UTF-16LE.

## Replay plan

- `DriverApi` methods needed: two methods named after the entrypoint with the
  output shape (the single entrypoint has two output modes):
  - `col_attribute_numeric(stmt: SQLHSTMT, column: SQLUSMALLINT, field:
    SQLUSMALLINT) -> (SQLRETURN, SQLLEN)`;
  - `col_attribute_character(stmt: SQLHSTMT, column: SQLUSMALLINT, field:
    SQLUSMALLINT, buffer_length: SQLSMALLINT, null_buffer: bool) ->
    (SQLRETURN, Option<String>, SQLSMALLINT)`, where `Option::None` is a null
    buffer and the `SQLSMALLINT` is `StringLengthPtr`.
  A single `col_attribute` method with a request/value enum is equally
  acceptable; the observable contract is the captured `result` object.
- Replay runner (`test-harness/src/function_baseline_replay.rs`): add a
  `SQLColAttribute` arm to `execute_step` and add `SQLColAttribute` to
  `SUPPORTED_CALLS`. The arm reads `args.column`, maps `args.field` (all symbols
  above; `FieldIdentifier(n)` parses the numeric fallback) to the numeric
  constant, and for character fields reads `args.bufferLength` and
  `args.characterAttribute` (`"null"` -> null buffer). On success it produces
  the exact captured `result`: numeric `{"value": n}`; character
  `{"text": s, "stringLength": n}` with `text` null for a null buffer. The
  truncation step matches `sql_state`, so the arm must surface the first
  diagnostic's SQLSTATE for a `SQL_SUCCESS_WITH_INFO` return, like the
  `SQLDescribeCol` arm.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **none**. All 22 new flex/portable
  scenarios auto-pend because `SQLColAttribute` is in `KNOWN_CALLS` but not in
  `SUPPORTED_CALLS`; `classify_scenario` reports the "no replay mapping" reason.
  The two `dm` scenarios are excluded by policy and never replay.
- Assertions: `step_matches` over the steps above; setup steps are skipped.
  `col_attribute_name_truncated` and `col_attribute_null_character_buffer`
  assert the return (and the truncation SQLSTATE) but not `result`, because the
  captured `StringLengthPtr` is a Driver Manager thunk artifact (see below).
- Fixture-commit totals against the mock over the 140 catalog scenarios:
  **79 passed, 4 explicit pending, 33 auto-pending, 24 excluded by policy**
  (capture-only or `dm`). The golden pin in
  `replayable_scenarios_are_the_expected_set` is unchanged.
- Mock readiness: every SQL shape used here is already a mock `REPLAY_CASES`
  entry or the `nullable_value`/`set nocount on` demo, so the implementation
  commit needs no mock change. When the coder adds the mapping and the derived
  IRD matches the capture, the 22 flex/portable scenarios should replay green
  and join the golden pin (79 -> 101). If any scenario deviates, do not delete a
  matched field: add it to `PENDING_REPLAY` with the deviation reason and record
  it in `docs/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `col_attribute_core_integer` | flex / portable | auto-pending on `SQLColAttribute`; green once mapped if the INTEGER core values match. |
| `col_attribute_info_integer` | flex / portable | auto-pending; green if the information values and COUNT 2 match. |
| `col_attribute_character_integer` | flex / portable | auto-pending; green if NAME/LABEL/TYPE_NAME/local name and the empty source names match. |
| `col_attribute_core_varchar` | flex / portable | auto-pending; green if the VARCHAR core, character info, and literal values match. |
| `col_attribute_core_wvarchar` | flex / portable | auto-pending; green if the WVARCHAR octet 128 and `N'` prefix match. |
| `col_attribute_core_decimal` | flex / portable | auto-pending; green if the DECIMAL precision/scale/octet/display and empty literals match. |
| `col_attribute_core_timestamp` | flex / portable | auto-pending; green if TYPE 9, CONCISE 93, precision/scale 3, octet 16, and `"'"` literals match. |
| `col_attribute_core_bit` | flex / portable | auto-pending; green if the BIT values and NUM_PREC_RADIX 10 match (see the BIT note). |
| `col_attribute_core_double` | flex / portable | auto-pending; green if the FLOAT precision 53, COLUMN_PRECISION 15, radix 2, and display 24 match. |
| `col_attribute_nullable` | flex / portable | auto-pending; green if NULLABLE 1 and the alias name/label match. |
| `col_attribute_count_after_non_query` | flex / portable | auto-pending; green if the non-query count is 0. |
| `col_attribute_after_non_query` | flex / portable | auto-pending; green if a non-COUNT field on a non-query is `07005`. |
| `col_attribute_before_execute` | flex / portable | auto-pending; green if a never-executed statement is `HY010`. |
| `col_attribute_after_close_cursor` | flex / portable | auto-pending; green if the post-close call is `HY010`. |
| `col_attribute_after_free_stmt_close` | flex / portable | auto-pending; green if the post-close call is `HY010`. |
| `col_attribute_column_zero` | flex / portable | auto-pending; green if column 0 is `07009`. |
| `col_attribute_column_out_of_range` | flex / portable | auto-pending; green if column 3 is `07009`. |
| `col_attribute_invalid_field` | flex / portable | auto-pending; green if field 9999 is `HY091`. |
| `col_attribute_after_disconnect` | flex / portable | auto-pending; green if D1 invalidation is `SQL_INVALID_HANDLE` with no diagnostic. |
| `col_attribute_null_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |
| `col_attribute_after_free_stmt_drop` | flex / dm | never replayed: the Driver Manager screens the stale handle; reference-only. |
| `col_attribute_name_truncated` | flex / portable | auto-pending; green if the return is `SQL_SUCCESS_WITH_INFO`/`01004` (result not asserted). |
| `col_attribute_null_character_buffer` | flex / portable | auto-pending; green if the null buffer returns `SQL_SUCCESS` (result not asserted). |
| `col_attribute_count_ignores_column` | flex / portable | auto-pending; green if COUNT with column 99 reports 2. |

## Conflicts / pending

- **`StringLengthPtr` on the truncation and null-buffer paths is a Driver
  Manager thunk artifact.** The ANSI reference says `StringLengthPtr` is the
  untruncated ANSI byte count (11 for `"customer_id"`), but the capture records
  22 on the truncation path and with a null `CharacterAttributePtr`; the
  non-truncated read records 11. The 22 is the UTF-16 byte count returned by the
  driver's wide entrypoint before the Driver Manager converts the text back to
  ANSI. The fixture records the captured values but matches only the return and
  (for truncation) the SQLSTATE; the host should implement the reference's ANSI
  byte count (11), and the truncated text is `"cus"`. Recorded in
  `docs/deferred.md`. **Decision (architect): implement the reference's 11 and
  `"cus"`; the captured 22 is not pinned, and the conformance test asserts 11.**
- **BIT `SQL_DESC_NUM_PREC_RADIX` is 10.** The field's definition says 10 for
  exact numeric and 0 for non-numeric; SQL_BIT is described as "single bit
  binary data" but the column-size table groups it with the numeric types and
  gives it precision 1. SQL Server returns 10 (and `UNSIGNED` 1, precision 1),
  i.e. it treats BIT as an exact numeric type. The fixture matches 10.
  **Decision (architect): follow the capture — BIT is treated as exact numeric
  (`NUM_PREC_RADIX` 10, precision 1, unsigned 1).**
- **Character `SQL_DESC_PRECISION` is the column size.** SQL Server returns 2
  for VARCHAR(2) and 64 for WVARCHAR(64), while the reference defines precision
  for numeric/datetime and asks for 0 when a field does not apply. The fixture
  pins the captured value; the host derives precision from `column_size` for
  character types.
- **Not captured (undefined or Driver-Manager-screened).** A null
  `NumericAttributePtr` (the reference defines only a null
  `CharacterAttributePtr`), a negative `BufferLength` (`HY090`), and `HYC00`
  for an unsupported field were not captured. The host guards the numeric output
  pointer, rejects a negative `BufferLength` with `HY090`, and supports every
  reference field. A null `StringLengthPtr` is also undefined; the host guards
  it.
- **Prepared-but-not-executed is deferred to `SQLPrepare`.** The reference
  allows `SQLColAttribute` in the prepared state, but flex has no
  `SQLPrepare`/`SQLExecute` yet. The scenario belongs to the query-lifecycle PR
  (ADR 0003 Sequencing step 4).
- **An unnamed expression is not captured.** All captured columns are named or
  aliased (`UNNAMED` 0). The reference's `SQL_UNNAMED` (1) path for an empty
  name/alias is not pinned; the host can derive it from an empty wire name.
- **Source names are empty.** The wire carries no table/schema/catalog/base
  names, and SQL Server returns empty strings for these fields on the captured
  simple column selects. The host returns empty strings, which matches both the
  capture and the reference's fallback. If a later wire or SQL-parsing change
  supplies source names, capture it first.
- **Wide entrypoint.** `SQLColAttributeW` and its `SQLWCHAR` `BufferLength`/
  `StringLengthPtr` are Phase 5; only the ANSI entrypoint is in scope.
- **No timeout/cancel test.** `SQLColAttribute` reads host-local metadata and
  sends nothing to the sidecar, so issue #1 and ADR 0002 do not apply.
