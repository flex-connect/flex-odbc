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

An unnamed-expression follow-up fixture adds one scenario,
`col_attribute_unnamed_expression`, at the end of the `Metadata` domain list
(after `row_count_after_execute_update_nocount`). It captures `select 1 + 1`,
the case the earlier fixture could not reach because every captured column was
named or aliased. The re-capture also refreshed the nondeterministic
`SQL_DRIVER_HDBC` pointer value recorded by the pre-existing
`get_info_default_driver_hdbc` scenario (a `dm` capture, never replayed, whose
step matches only `return`); that single value replacement is the only
non-additive line in `function-baselines.json`.

An argument-screen follow-up fixture adds two DM-reference-only scenarios,
`col_attribute_negative_buffer_length` and `col_attribute_null_numeric_output`,
at the end of the `Metadata` domain list (after
`col_attribute_unnamed_expression`). Both are `replay: "flex"`,
`portability: "dm"` and never replay: they record that the Windows Driver
Manager screens a negative `BufferLength` as `HY090` and tolerates a null
`NumericAttributePtr` with `SQL_SUCCESS`. The fixture updates
`function-baselines.json` by insertion only; no existing record changes. A full
`functions --no-load` run remains blocked by the pre-existing
process-accumulation native fault documented for `copy_desc_stale_target`; the
new records were captured with the tool's documented `--capture` merge mode.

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

## Reference digest
Verbatim from the page above.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLColAttribute** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLColAttribute** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer **CharacterAttributePtr* was not large enough to return the entire string value, so the string value was truncated. The length of the untruncated string value is returned in **StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set and *FieldIdentifier* was not SQL_DESC_COUNT. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for *ColumnNumber* was equal to 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was SQL_UB_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagField** from the diagnostic data structure describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLColAttribute was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling **SQLPrepare**, **SQLExecDirect**, or a catalog function for the *StatementHandle*. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) **CharacterAttributePtr* is a character string, and *BufferLength* was less than 0 but not equal to SQL_NTS. |
| HY091 | Invalid descriptor field identifier | The value specified for the argument *FieldIdentifier* was not one of the defined values and was not an implementation-defined value. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Driver not capable | The value specified for the argument *FieldIdentifier* was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

When called after **SQLPrepare** and before **SQLExecute**, **SQLColAttribute** can return any SQLSTATE that can be returned by **SQLPrepare** or **SQLExecute**, depending on when the data source evaluates the SQL statement associated with the *StatementHandle*.

### Argument rules
- *StatementHandle* [Input] Statement handle.
- *ColumnNumber* [Input] The number of the record in the IRD from which the field value is to be retrieved. This argument corresponds to the column number of result data, ordered sequentially in increasing column order, starting at 1. Columns can be described in any order. Column 0 can be specified in this argument, but all values except SQL_DESC_TYPE and SQL_DESC_OCTET_LENGTH will return undefined values.
- *FieldIdentifier* [Input] The descriptor handle. This handle defines which field in the IRD should be queried (for example, SQL_COLUMN_TABLE_NAME).
- *CharacterAttributePtr* [Output] Pointer to a buffer in which to return the value in the *FieldIdentifier* field of the *ColumnNumber* row of the IRD, if the field is a character string. Otherwise, the field is unused. If *CharacterAttributePtr* is NULL, *StringLengthPtr* will still return the total number of bytes (excluding the null-termination character for character data) available to return in the buffer pointed to by *CharacterAttributePtr*.
- *BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and *CharacterAttributePtr* points to a character string or binary buffer, this argument should be the length of **CharacterAttributePtr*. If *FieldIdentifier* is an ODBC-defined field and **CharacterAttributePtr* is an integer, this field is ignored. If the **CharacterAttributePtr* is a Unicode string (when calling **SQLColAttributeW**), the *BufferLength* argument must be an even number.
- *StringLengthPtr* [Output] Pointer to a buffer in which to return the total number of bytes (excluding the null-termination byte for character data) available to return in **CharacterAttributePtr*. For character data, if the number of bytes available to return is greater than or equal to *BufferLength*, the descriptor information in **CharacterAttributePtr* is truncated to *BufferLength* minus the length of a null-termination character and is null-terminated by the driver. For all other types of data, the value of *BufferLength* is ignored and the driver assumes the size of **CharacterAttributePtr* is 32 bits.
- *NumericAttributePtr* [Output] Pointer to an integer buffer in which to return the value in the *FieldIdentifier* field of the *ColumnNumber* row of the IRD, if the field is a numeric descriptor type, such as SQL_DESC_COLUMN_LENGTH. Otherwise, the field is unused. Please note that some drivers may only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. Therefore, applications should initialize the value to 0 before calling this function.

### SQL_UNNAMED
The descriptor-field table defines the unnamed rule:

- SQL_DESC_LABEL (ODBC 2.0) [CharacterAttributePtr]: The column label or title. For example, a column named EmpName might be labeled Employee Name or might be labeled with an alias. If a column does not have a label, the column name is returned. If the column is unlabeled and unnamed, an empty string is returned.
- SQL_DESC_NAME (ODBC 3.0) [CharacterAttributePtr]: The column alias, if it applies. If the column alias does not apply, the column name is returned. In either case, SQL_DESC_UNNAMED is set to SQL_NAMED. If there is no column name or a column alias, an empty string is returned and SQL_DESC_UNNAMED is set to SQL_UNNAMED. This information is returned from the SQL_DESC_NAME record field of the IRD.
- SQL_DESC_UNNAMED (ODBC 3.0) [NumericAttributePtr]: SQL_NAMED or SQL_UNNAMED. If the SQL_DESC_NAME field of the IRD contains a column alias or a column name, SQL_NAMED is returned. If there is no column name or column alias, SQL_UNNAMED is returned. This information is returned from the SQL_DESC_UNNAMED record field of the IRD.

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
- `select 1 + 1` - an unnamed INTEGER expression (no name or alias).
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
- `col_attribute_unnamed_expression` (flex / portable) - an unnamed
  `select 1 + 1`: `SQL_DESC_UNNAMED` 1 (`SQL_UNNAMED`), empty `NAME`/`LABEL`,
  and the INTEGER type/display/octet fields for column 1.
- `col_attribute_negative_buffer_length` (flex / dm) - `SQL_DESC_NAME` on
  `customer_id` with `BufferLength` -1: the Driver Manager screens it as
  `SQL_ERROR`/`HY090` before the driver sees the call. Reference-only, never
  replayed.
- `col_attribute_null_numeric_output` (flex / dm) - `SQL_DESC_CONCISE_TYPE`
  with a null `NumericAttributePtr`: the Driver Manager returns
  `SQL_SUCCESS`; the reference defines no behavior for the null pointer.
  Reference-only, never replayed.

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
| `col_attribute_unnamed_expression` | `SQL_SUCCESS` | CONCISE_TYPE=4, TYPE=4, NULLABLE=1, PRECISION=10, COLUMN_PRECISION=10, SCALE=0, COLUMN_SCALE=0, LENGTH=10, COLUMN_LENGTH=4, OCTET_LENGTH=4, DISPLAY_SIZE=11, UNSIGNED=0, NUM_PREC_RADIX=10, UNNAMED=1, COUNT=1, NAME=""(0), LABEL=""(0), TYPE_NAME="int"(3) | return, result |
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
| `col_attribute_negative_buffer_length` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_negative_buffer_length` | `col_attribute` | NAME, BufferLength -1 | `SQL_ERROR` | `HY090` | — | return, sql_state |
| `col_attribute_null_numeric_output` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `col_attribute_null_numeric_output` | `col_attribute` | CONCISE_TYPE, NumericAttributePtr NULL | `SQL_SUCCESS` | — | — | return |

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
- `col_attribute_negative_buffer_length` records `SQL_ERROR`/`HY090` with
  `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` (native
  0). `col_attribute_null_numeric_output` records `SQL_SUCCESS` with no
  diagnostic and no result.
- Every pre-existing scenario object is byte-identical; the fixture diff is
  add-only.

## Host behavior implied

`SQLColAttribute` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **Source of truth:** the statement's IRD is materialized from `Result.columns`
  when `SQLExecDirect` installs a result set (ADR 0003 section 3). A record owns
  the wire `Column { name, type_code, column_size, decimal_digits, nullable,
  nullability }`, plus the additive optional `ColumnDetail detail` (ADR 0033,
  Phase 10 Slice 1).
  The host must add the derived fields the wire does not carry (ADR 0003
  section 3); the capture pins the derivation below. `name` is always the label
  the driver reported (the alias when one was used).
- **Supplied detail values (ADR 0033 / Phase 10 Slice 1).** When a `detail`
  field is present and valid, the IRD reports the supplied value verbatim in
  place of the derived/empty value below: `type_name`, `local_type_name`, the
  four source-name fields (`base_catalog_name` -> `SQL_DESC_CATALOG_NAME`,
  `base_schema_name` -> `SQL_DESC_SCHEMA_NAME`, `base_table_name` -> both
  `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME`, `base_column_name` ->
  `SQL_DESC_BASE_COLUMN_NAME`), and the numeric attributes `updatable`,
  `searchable`, `case_sensitive`, `auto_unique_value`, `fixed_prec_scale`,
  `unsigned`, and `num_prec_radix`. When a field is absent the derivation below
  is unchanged, so every capture and test stays green with the mock omitting
  `detail` by default. `local_type_name` falls back to the supplied `type_name`
  and then `type_name(type_code)`; a supplied empty string is not absent. A
  present malformed numeric value (`updatable` outside 0-2, `searchable`
  outside 0-3, `num_prec_radix` outside 0/2/10) is `SQL_ERROR`/`HY000` at
  result installation. See `docs/test-specs/phase-10/column-detail-metadata.md`.
- **Numeric derivation** (all captured values; `column_size` is the wire value,
  e.g. 53 for FLOAT, not the ODBC 2.x display precision 15):

| Field | Rule |
|---|---|
| `SQL_DESC_CONCISE_TYPE` | `type_code`. |
| `SQL_DESC_TYPE` | `type_code`, except datetime types (91/92/93) report `SQL_DATETIME` (9). |
| `SQL_DESC_NULLABLE` | The wire tri-state: `Column.nullability` (`SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2) when present, otherwise 1 when `Column.nullable`, else 0. |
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
| `SQL_DESC_UNNAMED` | 0 (`SQL_NAMED`) when the wire name is non-empty; 1 (`SQL_UNNAMED`) when it is empty. Pinned by `col_attribute_unnamed_expression` for `select 1 + 1`. |
| `SQL_DESC_COUNT` | The IRD record count; 0 for a successful non-query. `ColumnNumber` is ignored. |

- **Character derivation:**

| Field | Rule |
|---|---|
| `SQL_DESC_NAME`, `SQL_DESC_LABEL` | `Column.name` (the alias when present); empty for the unnamed `select 1 + 1` (an empty wire name). |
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
  6. A negative `BufferLength` on a character field is `SQL_ERROR`/`HY090`
     (reference (DM); captured as `col_attribute_negative_buffer_length`). The
     host also rejects `SQL_NTS`, which the reference's `HY090` row excludes
     without defining another outcome (see "Conflicts / pending"). Numeric
     fields ignore the character arguments, so a negative
     `BufferLength` there succeeds. A null `NumericAttributePtr` is guarded,
     never dereferenced: the host still succeeds (the reference leaves it
     undefined; the capture records `SQL_SUCCESS` as
     `col_attribute_null_numeric_output`). A null `CharacterAttributePtr`
     writes no text but still sets `StringLengthPtr`; a null `StringLengthPtr`
     is guarded. The direct-FFI contract is pinned by
     `test-harness/tests/statement_col_attribute.rs` (character-field negative
     buffer `HY090`; numeric-field negative buffer succeeds; null
     character/string-length and null numeric outputs succeed) and
     `sdk/abi-tests/tests/statement.rs` (ANSI and wide numeric-field negative
     buffers succeed; the wide null numeric output succeeds).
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
- `PENDING_REPLAY` entries this spec adds: **none** for the original 22
  flex/portable scenarios. All auto-pend because `SQLColAttribute` was in
  `KNOWN_CALLS` but not in `SUPPORTED_CALLS` at the time;
  `classify_scenario` reports the "no replay mapping" reason. The two `dm`
  scenarios are excluded by policy and never replay.
- Follow-up (`col_attribute_unnamed_expression`): the mock models `select 1 + 1`
  as an empty-name `SQL_INTEGER` column (`column_size` 10, `decimal_digits` 0,
  `nullable: true`), so the scenario replays green and is in the golden pin
  `replayable_scenarios_are_the_expected_set`. No `PENDING_REPLAY` entry
  remains, and the capture confirms the empty-name derivation without a host
  change.
- Argument-screen follow-up (`col_attribute_negative_buffer_length`,
  `col_attribute_null_numeric_output`): both are `flex` / `dm` and excluded by
  policy like `col_attribute_null_handle`; they never replay and add no
  `PENDING_REPLAY` entry, so the golden pin is unchanged. The direct-FFI
  contract is pinned by `test-harness/tests/statement_col_attribute.rs`
  (character-field negative buffer -> `HY090`; numeric-field negative buffer
  succeeds; null character/string-length and null numeric outputs succeed) and
  `sdk/abi-tests/tests/statement.rs` (ANSI and wide numeric-field negative
  buffers succeed; the wide null numeric output succeeds). `SQLGetData`'s
  null-target
  and negative-length paths stay reference-only in
  `docs/test-specs/phase-2/sql-get-data.md` (`get_data_null_target`,
  `get_data_null_target_zero_length`, and the negative-`BufferLength` path).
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
  it in `docs/archive/deferred.md`.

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
| `col_attribute_unnamed_expression` | flex / portable | golden: the mock models the empty-name INTEGER column; replay pins the captured values. |
| `col_attribute_negative_buffer_length` | flex / dm | never replayed: the Driver Manager screens the negative `BufferLength` as `HY090`; reference-only. |
| `col_attribute_null_numeric_output` | flex / dm | never replayed: the reference leaves a null `NumericAttributePtr` undefined and the capture records `SQL_SUCCESS`; reference-only. |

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
  `docs/archive/deferred.md`. **Decision (architect): implement the reference's 11 and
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
- **Argument screens are captured but reference-only.** A negative
  `BufferLength` on a character field is `SQL_ERROR`/`HY090`
  (`[Microsoft][ODBC Driver Manager] Invalid string or buffer length`); the
  reference's `HY090` is marked (DM). A null `NumericAttributePtr` is
  reference-undefined; the Windows Driver Manager tolerates it and returns
  `SQL_SUCCESS`. Both paths are captured (`col_attribute_negative_buffer_length`,
  `col_attribute_null_numeric_output`), classified `flex` / `dm`, and never
  replay. The host's direct-FFI contract: a negative `BufferLength` on a
  character field is `HY090`, a numeric field ignores it (the reference's rule;
  the ANSI and wide forms now match), and a null output pointer
  (`NumericAttributePtr`, `StringLengthPtr`) is guarded, never dereferenced.
  Pinned by `test-harness/tests/statement_col_attribute.rs` and
  `sdk/abi-tests/tests/statement.rs`. An unsupported field identifier that the
  driver would reject with `HYC00` is still not captured; the host supports
  every reference field.
- **`SQL_NTS` as a character-field `BufferLength` is not defined.** The
  reference's `HY090` row covers a negative `BufferLength` "less than 0 but not
  equal to `SQL_NTS`" and defines no other outcome for `SQL_NTS` on an output
  buffer. The host rejects it with `SQL_ERROR`/`HY090`; the path is neither
  captured nor changed by this task.
- **Prepared-but-not-executed is deferred to `SQLPrepare`.** The reference
  allows `SQLColAttribute` in the prepared state, but flex has no
  `SQLPrepare`/`SQLExecute` yet. The scenario belongs to the query-lifecycle PR
  (ADR 0003 Sequencing step 4).
- **An unnamed expression is captured and replayed.** The mock models an
  empty-name INTEGER column for `select 1 + 1`, so
  `col_attribute_unnamed_expression` replays the reference's `SQL_UNNAMED`
  path: `SQL_DESC_UNNAMED` 1, `SQL_DESC_NAME` and `SQL_DESC_LABEL` empty
  (`StringLengthPtr` 0), `SQL_DESC_TYPE_NAME` `"int"`, and `SQL_DESC_NULLABLE` 1
  (SQL Server treats the expression as nullable). This confirms the host's
  derivation of `SQL_UNNAMED` from an empty wire name; no host change is
  needed.
- **Source names are empty by default.** The legacy wire `Column` carries no
  table/schema/catalog/base names, and SQL Server returns empty strings for
  these fields on the captured simple column selects. The host returns empty
  strings, which matches both the capture and the reference's fallback. The
  additive `ColumnDetail` (ADR 0033 / Phase 10 Slice 1) can now supply these
  names; when supplied they replace the empty fallback, and when absent the
  captures and expectations here stay unchanged (no recapture needed).
- **Wide entrypoint.** `SQLColAttributeW` and its `SQLWCHAR` `BufferLength`/
  `StringLengthPtr` are Phase 5; only the ANSI entrypoint is in scope.
- **No timeout/cancel test.** `SQLColAttribute` reads host-local metadata and
  sends nothing to the sidecar, so issue #1 and ADR 0002 do not apply.
