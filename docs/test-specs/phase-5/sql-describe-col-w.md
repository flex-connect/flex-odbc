# SQLDescribeColW (Phase 5)

## Reference

- [SQLDescribeCol function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` and the `SQLULEN`/`SQLSMALLINT` output widths.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added
and `test-data/expected/function-baselines.json` is unchanged. The precedents
are `docs/test-specs/phase-5/sql-get-diag-rec-w.md` (output buffer and
truncation) and `docs/test-specs/phase-5/sql-exec-direct-w.md`. The test of
record is the direct-FFI ABI test `describe_col_w_through_the_dll`; the
capture-based replay set is unchanged.

The target is `SQLDescribeColW` only. The ANSI `SQLDescribeCol` is landed
(`sdk/src/odbc/ffi/statement.rs::SQLDescribeCol`) and is the behavioral
template. The function is host-local: it reads the statement's implementation
row descriptor (`stmt.ird`) and sends nothing to the sidecar. The wide form
changes only the boundary: `ColumnName` is `SQLWCHAR *` (UTF-16LE), and
`BufferLength`/`NameLengthPtr` count `SQLWCHAR` (16-bit) units. No protocol
frame is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLDescribeCol(
      SQLHSTMT       StatementHandle,
      SQLUSMALLINT   ColumnNumber,
      SQLCHAR *      ColumnName,
      SQLSMALLINT    BufferLength,
      SQLSMALLINT *  NameLengthPtr,
      SQLSMALLINT *  DataTypePtr,
      SQLULEN *      ColumnSizePtr,
      SQLSMALLINT *  DecimalDigitsPtr,
      SQLSMALLINT *  NullablePtr);
```

The wide form `SQLDescribeColW` substitutes `SQLWCHAR *` for `ColumnName`;
`BufferLength` and `NameLengthPtr` stay `SQLSMALLINT` and count `SQLWCHAR` units
(see "Unicode argument units"). Every other argument is unchanged.

### Arguments

*StatementHandle* [Input] Statement handle.

*ColumnNumber* [Input] Column number of result data, ordered sequentially in
increasing column order, starting at 1. The *ColumnNumber* argument can also be
set to 0 to describe the bookmark column.

*ColumnName* [Output] Pointer to a null-terminated buffer in which to return the
column name. This value is read from the SQL\_DESC\_NAME field of the IRD. If the
column is unnamed or the column name cannot be determined, the driver returns an
empty string.

If *ColumnName* is NULL, *NameLengthPtr* will still return the total number of
characters (excluding the null-termination character for character data)
available to return in the buffer pointed to by *ColumnName*.

*BufferLength* [Input] Length of the \**ColumnName* buffer, in characters.

*NameLengthPtr* [Output] Pointer to a buffer in which to return the total number
of characters (excluding the null termination) available to return in
\**ColumnName*. If the number of characters available to return is greater than
or equal to *BufferLength*, the column name in \**ColumnName* is truncated to
*BufferLength* minus the length of a null-termination character.

*DataTypePtr* [Output] Pointer to a buffer in which to return the SQL data type
of the column. This value is read from the SQL\_DESC\_CONCISE\_TYPE field of the
IRD. This will be one of the values in [SQL Data
Types](../appendixes/sql-data-types), or a driver-specific SQL data type. If the
data type cannot be determined, the driver returns SQL\_UNKNOWN\_TYPE.

In ODBC 3.*x*, SQL\_TYPE\_DATE, SQL\_TYPE\_TIME, or SQL\_TYPE\_TIMESTAMP is
returned in *\*DataTypePtr* for date, time, or timestamp data, respectively; in
ODBC 2.*x*, SQL\_DATE, SQL\_TIME, or SQL\_TIMESTAMP is returned. The Driver
Manager performs the required mappings when an ODBC 2.*x* application is working
with an ODBC 3.*x* driver or when an ODBC 3.*x* application is working with an
ODBC 2.*x* driver.

When *ColumnNumber* is equal to 0 (for a bookmark column), SQL\_BINARY is
returned in *\*DataTypePtr* for variable-length bookmarks. (SQL\_INTEGER is
returned if bookmarks are used by an ODBC 3.*x* application working with an ODBC
2.*x* driver or by an ODBC 2.*x* application working with an ODBC 3.*x* driver.)

For more information on these data types, see [SQL Data
Types](../appendixes/sql-data-types) in Appendix D: Data Types. For information
about driver-specific SQL data types, see the driver's documentation.

*ColumnSizePtr* [Output] Pointer to a buffer in which to return the size (in
characters) of the column on the data source. If the column size cannot be
determined, the driver returns 0. For more information on column size, see
[Column Size, Decimal Digits, Transfer Octet Length, and Display
Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size)
in Appendix D: Data Types.

*DecimalDigitsPtr* [Output] Pointer to a buffer in which to return the number of
decimal digits of the column on the data source. If the number of decimal digits
cannot be determined or is not applicable, the driver returns 0. For more
information on decimal digits, see [Column Size, Decimal Digits, Transfer Octet
Length, and Display
Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size)
in Appendix D: Data Types.

*NullablePtr* [Output] Pointer to a buffer in which to return a value that
indicates whether the column allows NULL values. This value is read from the
SQL\_DESC\_NULLABLE field of the IRD. The value is one of the following:

SQL\_NO\_NULLS: The column does not allow NULL values.

SQL\_NULLABLE: The column allows NULL values.

SQL\_NULLABLE\_UNKNOWN: The driver cannot determine if the column allows NULL
values.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

Verbatim from the page. The notation "(DM)" precedes the descriptions of
SQLSTATEs returned by the Driver Manager; the return code associated with each
SQLSTATE value is SQL\_ERROR unless noted otherwise.

When **SQLDescribeCol** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLDescribeCol** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**ColumnName* was not large enough to return the entire column name, so the column name was truncated. The length of the untruncated column name is returned in \**NameLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ColumnNumber* was equal to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement option was SQL\_UB\_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation failure | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLDescribeCol** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) The function was called prior to calling **SQLPrepare**, **SQLExecute**, or a catalog function on the statement handle. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**SQLDescribeCol** can return any SQLSTATE that can be returned by
**SQLPrepare** or **SQLExecute** when called after **SQLPrepare** and before
**SQLExecute**, depending on when the data source evaluates the SQL statement
associated with the statement handle.

For performance reasons, an application should not call **SQLDescribeCol**
before executing a statement.

### Comments

An application typically calls **SQLDescribeCol** after a call to
**SQLPrepare** and before or after the associated call to **SQLExecute**. An
application can also call **SQLDescribeCol** after a call to **SQLExecDirect**.
For more information, see [Result Set
Metadata](../develop-app/result-set-metadata).

**SQLDescribeCol** retrieves the column name, type, and length generated by a
**SELECT** statement. If the column is an expression, \**ColumnName* is either
an empty string or a driver-defined name.

Note

ODBC supports SQL\_NULLABLE\_UNKNOWN as an extension, even though the Open Group
and SQL Access Group Call Level Interface specification does not specify the
option for **SQLDescribeCol**.

### Argument rules

- *BufferLength* [Input] Length of the \**ColumnName* buffer, in characters.
- *NameLengthPtr* [Output] total number of characters (excluding the null
  termination) available to return in \**ColumnName*; truncation to
  *BufferLength* minus the length of a null-termination character when the
  available characters are greater than or equal to *BufferLength*.
- If *ColumnName* is NULL, *NameLengthPtr* still returns the total number of
  characters.
- *ColumnSizePtr* is the size **in characters** of the column on the data source,
  not a buffer length.

### Unicode argument units

Verbatim from [Unicode Function
Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

**SQLDescribeCol is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions.** Therefore, for `SQLDescribeColW`:

- `ColumnName` is a UTF-16LE character string.
- `BufferLength` is a **count of `SQLWCHAR` (16-bit words)**, because the page
  defines it as the buffer length "in characters" and count-of-characters is
  WCHAR words for UNICODE functions. A non-BMP character is a surrogate pair and
  counts as two units.
- `NameLengthPtr` is the returned count of `SQLWCHAR` units, excluding the
  terminating NUL. A name of 11 ASCII characters reports 11, not 22.
- `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` are
  numeric and carry no length.

**`ColumnSizePtr` is not a buffer length and stays a character count.** The page
defines it as "the size (in characters) of the column on the data source", and
the Unicode page's rule for "functions that return length information for
server data" says "the display size and precision are described in number of
characters." It is neither a `SQLWCHAR` count nor an octet count, and the wide
entrypoint returns the same value the ANSI entrypoint returns (for the mock's
`name` column, 64). Only `ColumnName` and its `BufferLength` are buffer
arguments at this boundary.

## Host behavior contract

`SQLDescribeColW` mirrors ANSI `SQLDescribeCol` exactly; only the boundary
encoding and unit width change. The ANSI behavior below is what the landed code
does (`sdk/src/odbc/ffi/statement/fetch.rs::SQLDescribeCol` and
`sdk/src/odbc/ffi/strings.rs::write_bytes`); the wide form reuses the same IRD
lookup and `write_wide_output_string`. Like `SQLDescribeCol`, it reads only the
five core outputs and is unaffected by the additive `ColumnDetail detail`
fields (ADR 0033 / Phase 10 Slice 1); a result with `detail` present or absent
describes identically.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; a null handle, a
   wrong-type handle, a bogus token, or a stale/freed token is
   `SQL_INVALID_HANDLE` with no diagnostic. This precedes every other check.
2. **Connection state.** Resolve the statement's DBC; a disconnected connection
   is `SQL_INVALID_HANDLE` (the condition `SQLDisconnect` leaves behind after
   invalidating the live statement, D1). Not `08003`, not `HY010`.
3. **Clear diagnostics** on the statement (`stmt.diags.clear()`), so a prior
   `01004` or other record is gone on entry.
4. **Executed or prepared state.** `stmt.num_result_cols()` returning `None` (a
   statement that was never prepared or executed, or whose directly executed
   cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`) is
   `SQL_ERROR`/`HY010`. Closing an executed prepared statement's cursor restores
   the prepared IRD, so the described columns are available again.
5. **Non-query.** A successful prepared or executed non-query (`count == 0`) is
   `SQL_ERROR`/`07005`, **before** the column-index check. Any `ColumnNumber`
   (including one past the end) is `07005` on a non-query.
6. **Column index.** `ColumnNumber == 0` (bookmarks off) or
   `ColumnNumber > count` is `SQL_ERROR`/`07009`. Checked **before**
   `BufferLength`, so column 0 or an out-of-range column with a negative buffer
   is `07009`, not `HY090`.
7. **Buffer length.** `BufferLength < 0` is `SQL_ERROR`/`HY090`. The reference
   marks the row "(DM)"; the landed ANSI host enforces it and the ABI tests
   bypass the Driver Manager, so the wide form must match. The check runs before
   any output is written.
8. **Record lookup.** `stmt.ird.record(ColumnNumber)` returning `None` is
   `SQL_ERROR`/`07009` (a defensive second index check; unreachable after step
   6 for a consistent IRD).
9. **Name.** Call `write_wide_output_string(ColumnName, BufferLength,
   &column.name, NameLengthPtr)`:
   - `NameLengthPtr`, if non-null, receives the **full untruncated unit count**
     excluding the NUL, capped at `SQLSMALLINT::MAX`. It is written even when
     `ColumnName` is null or `BufferLength` is 0.
   - A null `ColumnName` or `BufferLength == 0` writes no text and returns
     `SQL_SUCCESS` (no truncation warning).
   - Otherwise copy at most `BufferLength - 1` units and write a terminating NUL
     unit.
   - Truncation (available units greater than or equal to `BufferLength`) returns
     `SQL_SUCCESS_WITH_INFO`; the caller posts `01004`. This is unlike
     `SQLGetDiagRec`, which posts nothing for itself: `SQLDescribeCol`'s
     `01004` row is in the reference table and the ANSI capture
     `describe_col_name_truncated` records it. The wide form must post it too.
   - Truncation is **pair-safe**: a cut between a high and a low surrogate backs
     off one unit rather than splitting the pair, and still returns
     `SQL_SUCCESS_WITH_INFO`.
10. **Metadata.** Write each non-null pointer from the IRD record, all
    `SQL_SUCCESS` cases:
    - `DataTypePtr` = `narrow(column.type_code)`.
    - `ColumnSizePtr` = `column.column_size` as `SQLULEN` (falling back to
      `SQLULEN::MAX` only if the stored value is not representable; the IRD
      materialization already rejects malformed sizes). This is a character
      count, unchanged by the width.
    - `DecimalDigitsPtr` = `narrow(column.decimal_digits)`.
    - `NullablePtr` = the IRD record's `SQL_DESC_NULLABLE` tri-state
      (`SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2) verbatim.
      Every captured column is 0/1.
11. **Return.** On `SQL_SUCCESS_WITH_INFO` from step 9, post `01004` ("String
    data, right truncated") and return it; otherwise return the name write's
    `SQL_SUCCESS`, or an earlier `SQL_ERROR`/`SQL_INVALID_HANDLE`.

Null arguments: a null `ColumnName` writes no name but still sets
`NameLengthPtr` (the reference defines this). `NameLengthPtr`, `DataTypePtr`,
`ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` are each independently
optional and guarded, never dereferenced when null (the reference leaves them
undefined; the host guards every one and still succeeds).

ANSI parity: the ANSI entrypoint encodes the name in the active code page and
counts bytes; the W form encodes UTF-16LE and counts `SQLWCHAR` units. For ASCII
names the produced text is equal and `NameLengthPtr` is equal (ASCII is one byte
and one WCHAR per character); a non-ASCII name differs only in encoding.

### SQLSTATEs this slice can produce

- **Produced by `SQLDescribeColW`:** `HY010` (no executed/prepared state; a
  closed directly executed cursor), `07005` (non-query), `07009` (column 0 or
  past the result columns), `HY090` (negative `BufferLength`), and `01004`
  (`SQL_SUCCESS_WITH_INFO` name truncation).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Inherited-only, not reachable in normal execution:** `HY000` from the
  generic `guard_with_handle` panic wrapper only. No panic is expected or
  tested.
- **Not produced:** `01000`, `08S01`, `HY001`, `HY008`, `HY013`, `HY117`,
  `HYT01`, `IM001`, `IM017`, `IM018`, and `SQL_STILL_EXECUTING` — the function
  is host-local (no IPC, so no `08S01`/`HYT01`), has no async or cancel path
  (`HY008`, `SQL_STILL_EXECUTING`), and has no suspended-transaction or
  DM-only state. `HY001`/`HY013` have no injection point in this tier.
- The reference's note that `SQLDescribeCol` "can return any SQLSTATE that can
  be returned by SQLPrepare or SQLExecute when called after SQLPrepare and
  before SQLExecute" does not apply: this host installs the prepared IRD
  host-locally from the prepare reply and never re-evaluates the statement at
  describe time, so no server-side state arises.

## Scenarios

No `ScenarioDefinition` is added: the function is host-local, the sidecar sees
no request, and no SQL Server capture exists for the wide entrypoint. Each row
is a host/ABI test scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/statement.rs::describe_col_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `describe_col_w_before_execute` | A statement neither prepared nor executed is `HY010`. | none / portable | ABI 1 |
| `describe_col_w_metadata_units` | Column 1 of the two-column select returns `customer_id` as 11 `SQLWCHAR` units (not 22 bytes), type 4, size 10, digits 0, nullable 0. | none / portable | ABI 2 |
| `describe_col_w_text_column` | Column 2 returns `name`, `SQL_WVARCHAR` -9, size 64, digits 0, nullable 0; `ColumnSizePtr` is a character count, not rescaled. | none / portable | ABI 3 |
| `describe_col_w_prepared_ird` | A prepared credit-limit select describes from the prepared IRD: `credit_limit`, `SQL_DECIMAL` 3, size 10, digits 2, nullable 0. | none / portable | ABI 4 |
| `describe_col_w_name_truncation` | `BufferLength` 3 copies `na` + NUL, returns `SQL_SUCCESS_WITH_INFO`/`01004`, and reports the full 4 units; metadata is still written. | none / portable | ABI 5 |
| `describe_col_w_unit_counted_copy` | `BufferLength` 8 copies 7 units (`custome` + NUL) and reports 11, so the copy is WCHAR-counted. | none / portable | ABI 6 |
| `describe_col_w_one_unit_buffer` | `BufferLength` 1 writes only the NUL, reports the full count, and warns with `01004`. | none / portable | ABI 7 |
| `describe_col_w_zero_buffer_length` | `BufferLength` 0 leaves the buffer untouched, reports the full count, and returns `SQL_SUCCESS` (ANSI helper parity; see residual note). | none / portable | ABI 8 |
| `describe_col_w_clears_prior_diagnostics` | A successful describe after a truncation clears the prior `01004`, so `SQLGetDiagRec` record 1 is `SQL_NO_DATA`. | none / portable | ABI 9 |
| `describe_col_w_negative_buffer_length` | `BufferLength` -1 is `SQL_ERROR`/`HY090`; no output (name, length, or metadata) is written because the check precedes the writes. | none / portable | ABI 10 |
| `describe_col_w_index_precedes_length` | Column 3 with `BufferLength` -1 is `07009`, not `HY090`, proving the index check runs first. | none / portable | ABI 11 |
| `describe_col_w_bookmark_and_out_of_range` | Column 0 (bookmarks off) and column 3 of a two-column result are `SQL_ERROR`/`07009`. | none / portable | ABI 12 |
| `describe_col_w_null_name_buffer` | A null `ColumnName` writes no name but still sets `NameLengthPtr` to the full count and writes every metadata pointer; `SQL_SUCCESS`. | none / portable | ABI 13 |
| `describe_col_w_null_output_pointers` | Null `NameLengthPtr` and each null metadata pointer are independently tolerated; the remaining outputs are written normally. | none / portable | ABI 14 |
| `describe_col_w_after_close_cursor` | `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` on a directly executed statement discard the IRD, so the next describe is `HY010`. | none / portable | ABI 15 |
| `describe_col_w_after_non_query` | A successful `set nocount on` reports `07005` for column 1 and for an out-of-range column (the count check precedes the index check). | none / portable | ABI 16 |
| `describe_col_w_invalid_handle` | A null STMT, a DBC passed as the statement handle, a freed STMT, and a live statement after `SQLDisconnect` are `SQL_INVALID_HANDLE` (no diagnostic). | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 17 |
| `describe_col_w_pair_safe_truncation` | Wide truncation backs off a split surrogate pair. The mock's golden column names are ASCII, so this is inherited helper coverage, not an ABI scenario. | none / portable | unit `strings.rs::wide_truncation_does_not_split_a_surrogate_pair` |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

"Output" is the wide buffer state after the call. The two-column query is
`select customer_id, name from customers order by customer_id`; the prepared
query is `select credit_limit from customers order by customer_id`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLDescribeColW` | statement neither prepared nor executed | `SQL_ERROR` | `HY010` | nothing written |
| `SQLDescribeColW` | two-column select, column 1 | `SQL_SUCCESS` | — | `customer_id` + NUL; length 11; type 4; size 10; digits 0; nullable 0 |
| `SQLDescribeColW` | two-column select, column 2 | `SQL_SUCCESS` | — | `name` + NUL; length 4; type -9; size 64; digits 0; nullable 0 |
| `SQLDescribeColW` | prepared credit-limit select, column 1 | `SQL_SUCCESS` | — | `credit_limit` + NUL; length 12; type 3; size 10; digits 2; nullable 0 |
| `SQLDescribeColW` | `BufferLength` 3 on `name` | `SQL_SUCCESS_WITH_INFO` | `01004` | `na` + NUL; length 4; metadata written |
| `SQLDescribeColW` | `BufferLength` 8 on `customer_id` | `SQL_SUCCESS_WITH_INFO` | `01004` | `custome` + NUL; length 11 |
| `SQLDescribeColW` | `BufferLength` 1 on `name` | `SQL_SUCCESS_WITH_INFO` | `01004` | unit 0 NUL; length 4 |
| `SQLDescribeColW` | `BufferLength` 0, non-null buffer | `SQL_SUCCESS` | — | buffer untouched; length 4; metadata written |
| `SQLDescribeColW` | `BufferLength` -1 | `SQL_ERROR` | `HY090` | nothing written (name, length, metadata untouched) |
| `SQLDescribeColW` | column 3 with `BufferLength` -1 | `SQL_ERROR` | `07009` | nothing written; index precedes length |
| `SQLDescribeColW` | column 0 | `SQL_ERROR` | `07009` | nothing written |
| `SQLDescribeColW` | column 3 of a two-column result | `SQL_ERROR` | `07009` | nothing written |
| `SQLDescribeColW` | null `ColumnName`, `BufferLength` 64 | `SQL_SUCCESS` | — | no name; length 4; metadata written |
| `SQLDescribeColW` | null `NameLengthPtr` | `SQL_SUCCESS` | — | name + metadata written |
| `SQLDescribeColW` | null `DataTypePtr`/`ColumnSizePtr`/`DecimalDigitsPtr`/`NullablePtr` | `SQL_SUCCESS` | — | name and length written; no dereference |
| `SQLDescribeColW` | after `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)` | `SQL_ERROR` | `HY010` | nothing written |
| `SQLDescribeColW` | non-query, column 1 or column 3 | `SQL_ERROR` | `07005` | nothing written |
| `SQLDescribeColW` | successful describe after a `01004` | `SQL_SUCCESS` | — | prior record cleared; record 1 `SQL_NO_DATA` |
| `SQLDescribeColW` | null / wrong-type / freed / post-disconnect handle | `SQL_INVALID_HANDLE` | — | nothing written |
| `write_wide_output_string` | helper (already covered) | `SQL_SUCCESS_WITH_INFO` / `SQL_SUCCESS` / `SQL_ERROR` | — | `strings.rs::wide_*` |

## Test plan

### `sdk/abi-tests/tests/statement.rs::describe_col_w_through_the_dll`

Mirror `describe_col_through_the_dll` (line 677) and
`exec_direct_w_through_the_dll`: the same `CONFIG_ENV_LOCK`, temporary
`driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup. Add:

- `type DescribeColWFn = unsafe extern "system" fn(SqlHandle, u16, *mut u16,
  i16, *mut i16, *mut i16, *mut usize, *mut i16, *mut i16) -> SqlReturn;` and
  resolve `b"SQLDescribeColW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line 986)
  with the existing ANSI `GetDiagRecFn` for `01004`/`HY090`/`07009`/`07005`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `ExecDirectFn`, `PrepareFn`, `CloseCursorFn`, and
  `FreeStmtFn` setup symbols; no `MOCK_SIDECAR_*` mode or report file is needed
  because this path sends no request.

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock`, and allocate one STMT. Use a
`[0u16; 64]` name buffer, a sentinel-filled metadata set, and
`sentinel: i16 = -12345` so "not written" is observable.

Assertions, in this order:

1. Before any execute -> `SQL_ERROR`, `diagnostic_state` `HY010`.
2. Execute the two-column query with ANSI `SQLExecDirect` and `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLDescribeColW(stmt, 1, ...)` -> `SQL_SUCCESS`, name units
   equal `"customer_id".encode_utf16().chain(once(0))`, `name_length == 11`
   (not 22), `data_type == 4`, `column_size == 10`, `decimal_digits == 0`,
   `nullable == 0`.
3. Column 2 -> `SQL_SUCCESS`, `name` + NUL, length 4, `-9`, size 64 (character
   count), digits 0, nullable 0.
4. Close the cursor (`SQLCloseCursor` -> `SQL_SUCCESS`), `SQLPrepare` the
   credit-limit query with ANSI `SQL_NTS` -> `SQL_SUCCESS`, then describe column
   1 -> `SQL_SUCCESS`, `credit_limit` + NUL, length 12, type 3, size 10, digits
   2, nullable 0.
5. Re-execute the two-column query. `BufferLength` 3 on column 2 ->
   `SQL_SUCCESS_WITH_INFO`, units `n`,`a`,NUL in the first three cells, length
   4, metadata still written, `diagnostic_state` `01004`.
6. `BufferLength` 8 on column 1 -> `SQL_SUCCESS_WITH_INFO`, `custome` + NUL,
   length 11, `01004`.
7. `BufferLength` 1 on column 2 -> `SQL_SUCCESS_WITH_INFO`, unit 0 is NUL,
   length 4, `01004`.
8. `BufferLength` 0 with the buffer pre-filled with a sentinel -> `SQL_SUCCESS`,
   buffer unchanged, length 4.
9. The successful call in step 8 cleared the prior diagnostic: ANSI
   `SQLGetDiagRec(SQL_HANDLE_STMT, stmt, 1, ...)` is `SQL_NO_DATA`.
10. `BufferLength` -1 with sentinel outputs -> `SQL_ERROR`, `HY090`, and every
    output cell still the sentinel.
11. Column 3 with `BufferLength` -1 -> `SQL_ERROR`, `07009` (index first).
12. Column 0 -> `SQL_ERROR`, `07009`; column 3 with a valid buffer ->
    `SQL_ERROR`, `07009`.
13. Null `ColumnName` with `BufferLength` 64 -> `SQL_SUCCESS`, length 4,
    metadata written.
14. Null `NameLengthPtr` -> `SQL_SUCCESS`, name and metadata written. Null each
    metadata pointer in turn (or all four at once) with a valid name buffer ->
    `SQL_SUCCESS`, name and length written, no dereference.
15. `SQLCloseCursor` on the executed statement -> describe -> `SQL_ERROR`,
    `HY010`. Re-execute, `SQLFreeStmt(SQL_CLOSE)` -> describe -> `SQL_ERROR`,
    `HY010`.
16. Execute `set nocount on` -> `SQL_SUCCESS`; describe column 1 -> `SQL_ERROR`,
    `07005`; describe column 3 (out of range) -> `SQL_ERROR`, `07005`.
17. Null STMT -> `SQL_INVALID_HANDLE`; `SQLDescribeColW(dbc, ...)` (DBC as a
    statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT, free it,
    describe -> `SQL_INVALID_HANDLE`; then `SQLDisconnect` and describe the live
    first STMT -> `SQL_INVALID_HANDLE`.

Cleanup frees the still-live statement only before disconnect (after disconnect
the handle is already invalid), then frees the DBC and ENV under the lock, and
removes `FLEX_ODBC_CONFIG`.

### Unit tests

None. `write_wide_output_string` is covered by `strings.rs::wide_*`
(`wide_output_buffer_is_truncated_with_info`,
`wide_output_buffer_reports_full_length`, `wide_null_output_buffer_is_tolerated`,
`wide_negative_output_buffer_length_is_an_error`,
`wide_truncation_does_not_split_a_surrogate_pair`,
`wide_length_is_counted_in_wchar_units_not_bytes`, `wide_non_ascii_round_trips`).
No new helper is expected. If implementation needs one, the fixture is frozen:
stop and route the change through the architect.

### ANSI tests this spec mirrors

- `test-harness/tests/statement_describe_col.rs::statement_describe_col` (the
  full validation order, `HY010`/`07005`/`07009`/`HY090`/`01004`, null name and
  null outputs, stale and disconnected handles).
- `sdk/abi-tests/tests/statement.rs::describe_col_through_the_dll` (the same
  assertions through the DLL, and the two-column/credit-limit metadata).
- Captured replay scenarios (unchanged): `describe_col_identity`,
  `describe_col_name`, `describe_col_type`, `describe_col_size`,
  `describe_col_nullable`, `describe_col_timestamp`, `describe_col_bit`,
  `describe_col_double`, `describe_col_bookmark_zero`,
  `describe_col_column_out_of_range`, `describe_col_before_execute`,
  `describe_col_after_close_cursor`, `describe_col_after_free_stmt_close`,
  `describe_col_after_non_query`, `describe_col_after_disconnect`,
  `describe_col_name_truncated` (`SQL_SUCCESS_WITH_INFO`/`01004`),
  `describe_col_null_name_buffer`, `describe_col_null_handle` (`dm`),
  `describe_col_after_free_stmt_drop` (`dm`), `describe_col_after_prepare`, and
  `describe_col_after_execute_close`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLDescribeCol` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `describe_col_*` scenario keeps its outcome: the flex/portable
  ones replay green, `describe_col_null_handle` and
  `describe_col_after_free_stmt_drop` stay `dm`/never replayed, and
  `describe_col_name_truncated` keeps `SQL_SUCCESS_WITH_INFO`/`01004`.
  `SQLDescribeColW` does not touch the capture or the host result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  widened name units and `NameLengthPtr`, the `SQLSMALLINT`/`SQLULEN` metadata,
  and untouched sentinels; `diagnostic_state` for the posted SQLSTATE. No
  `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLDescribeColW"` beside
  `"SQLDescribeCol"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `DescribeColWFn` and
  `describe_col_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 41 exports" -> "the 42 exports"
  (line 1); add a `SQLDescribeColW` row beside `SQLDescribeCol` (line 48) with
  UTF-16LE `ColumnName`, `SQLWCHAR`-counted `BufferLength`/`NameLengthPtr`, the
  full unit count in `NameLengthPtr`, `ColumnSizePtr` staying a character count,
  pair-safe truncation with `SQL_SUCCESS_WITH_INFO`/`01004`, `HY010`/`07005`/
  `07009`/`HY090`, null name and null output pointers guarded; reference-derived,
  ABI `describe_col_w_through_the_dll`, unit `strings.rs::wide_*`. Extend the
  no-capture note (lines 91-94) from five to six wide entrypoints and name
  `SQLDescribeColW`.
- `docs/handoff.md`: "41 exports" -> 42 (line 29); add `SQLDescribeColW` to the
  entrypoint list (lines 31-32); change "five Phase 5 wide entrypoints" to six
  and add `SQLDescribeColW` to both wide lists (lines 36-39). The replay counts
  (213 passed, 3 pending, 0 failed) are unchanged.
- `DEVELOPMENT.md`: "the 41 exports" -> 42 (line 175); the ABI test row
  `24` -> `25` (line 144).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLDescribeColW` to
  the landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLDescribeColW` to the `statement` re-export
  list (lines 32-37).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-144) to "42 exported
  symbols over 36 supported ids (the six W symbols share ids 7, 8, 11, 19, 41,
  and 1011)". `SQL_API_SQLDESCRIBECOL` is id 8 and is already supported
  (`functions.rs:86`), so the bitmap and the individual answers do not change.
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLDESCRIBECOL` (8)
  covers both the ANSI and wide symbols; the W export is a new symbol, not a new
  id.
- `sdk/src/odbc/ffi/statement.rs`: add `SQLDescribeColW` beside the ANSI
  entrypoint under `guard_with_handle` + the same IRD lookup; import
  `write_wide_output_string` at line 22; reuse the existing `narrow` and
  nullability mapping; post `01004` on `SQL_SUCCESS_WITH_INFO`. No protocol
  change.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): lines
  339-340 still state 41 exported symbols / five wide symbols, and the
  `SQLDescribeCol` paragraph says "The wide entrypoint is Phase 5." The same
  count/wide-list/paragraph update belongs with this change; route it through
  the architect if the coder does not own that file.

## Conflicts / pending

- None between the reference and a capture: there is no SQL Server capture for
  `SQLDescribeColW`. The ANSI `describe_col_*` captures agree with the host and
  are unchanged.
- `HY090` and the bookmark clause of `07009` are marked "(DM)" on the reference
  table, but the landed ANSI host enforces both and the ABI tests bypass the
  Driver Manager, so the wide form matches ANSI. This is the same resolution as
  `SQLExecDirectW`'s `HY009`/`HY090`.
- `01004` **is** posted here, unlike `SQLGetDiagRec`: the page's `01004` row is
  explicit and the ANSI capture `describe_col_name_truncated` records it.
- `SQL_STILL_EXECUTING`, `HY008`, `08S01`, `HYT01`, `HY117`, `IM001`, `IM017`,
  and `IM018` are unreachable in this host-local, non-async slice and are not
  tested.
- The reference's "any SQLSTATE that can be returned by SQLPrepare or
  SQLExecute" note does not apply: the host never re-evaluates the statement at
  describe time.

## Resolved decisions / residual open questions

1. **Units: WCHAR counts.** `BufferLength` and `NameLengthPtr` are
   `SQLWCHAR` (16-bit word) counts; `ColumnSizePtr` remains a character count.
   Decided from the reference and the Unicode Function Arguments page.
2. **Truncation posts `01004`.** The wide form returns
   `SQL_SUCCESS_WITH_INFO`/`01004` with the full unit count, matching the ANSI
   host and the `describe_col_name_truncated` capture.
3. **Null name and null outputs.** A null `ColumnName` still writes
   `NameLengthPtr`; every other null output pointer is guarded and the call
   still succeeds, matching the ANSI host.
4. **`BufferLength` 0 returns `SQL_SUCCESS` with no warning.** The ANSI
   `write_bytes` helper short-circuits a zero buffer length, and the wide helper
   mirrors it. The reference's truncation rule ("greater than or equal to
   `BufferLength`") read literally could imply a warning for a 0-length buffer,
   but it does not state the return code and no capture covers `BufferLength` 0.
   The spec therefore requires ANSI parity (`SQL_SUCCESS`, nothing written, full
   length reported). **Residual:** if the architect prefers the literal
   reference reading (`SQL_SUCCESS_WITH_INFO`/`01004`), that is an ANSI and wide
   behavior change and needs its own fixture before this spec changes.
5. **`SQL_NULLABLE_UNKNOWN` reports verbatim.** The IRD carries the wire
   tri-state, so both widths report `SQL_NO_NULLS`/`SQL_NULLABLE`/
   `SQL_NULLABLE_UNKNOWN` unchanged. No captured scenario asserts 2.
6. **Non-ASCII column names cannot be staged through the mock.** `known_result`
   returns the golden columns' fixed ASCII names, so pair-safe truncation and
   exact non-ASCII code points remain `strings.rs::wide_*` unit coverage; the
   ABI test asserts unit counts and ASCII text.
