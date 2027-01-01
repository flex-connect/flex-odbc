# ADR 0006: Descriptor field API, tranche 1 — SQLGetDescField and implicit descriptor handles

- **Status:** Accepted; `SQLGetDescField` (ANSI and wide), `SQLSetDescField`
  (ANSI and wide), `SQLGetDescRec` (ANSI and wide), `SQLSetDescRec`, and
  `SQLCopyDesc` are implemented.
- **Implementation:** implemented — `sdk/src/odbc/descriptor/`, `sdk/src/odbc/ffi/statement/descriptor.rs`
- **Date:** 2026-12-05
- **Deciders:** project owner (delegated to the task architect for queue task
  `5-sql-get-desc-field`)
- **Related:** ADR 0003 (ODBC object model), `docs/deferred.md`,
  `docs/test-specs/phase-5/sql-attributes.md`, `docs/roadmap.md` Phase 5
- **Wire impact:** none. Descriptors are host-local application/driver state;
  no protobuf message changes.

## Superseding note (2026-12-06): specification precedence

The 2026-12-06 project decision changes how a reference/capture conflict is
resolved. It supersedes the "capture wins as the oracle" and "a conflict stops
the task" wording in decision 3 below without rewriting that history.

- The Microsoft ODBC reference decides behavior and SQLSTATEs.
- A capture is the oracle only where the reference is silent or explicitly
  leaves the behavior driver-defined.
- A capture that contradicts the reference stays in the baseline as a
  documented deviation (`docs/deferred.md`) and may be an explicit
  `PENDING_REPLAY` entry, never the host expectation.
- The tester records the deviation and proceeds; it escalates only when the
  reference is genuinely ambiguous. The architect does not block on a clean
  conflict.

Apply this wherever the text below calls a capture the oracle or lets a
conflict stop the task.

## Superseding note (2026-12-06): IRD/IPD `SQL_DESC_ROWS_PROCESSED_PTR`

Decision 3 recorded the captured SQLSRV32 IPD `HY091` as the oracle for
`SQL_DESC_ROWS_PROCESSED_PTR`. Under the precedence note above, the reference
decides: the field is `SQLULEN *` with a null-pointer default and IRD/IPD R/W,
so an unset IRD or IPD header reads as a null pointer with `SQL_SUCCESS`. The
captured IPD `HY091` stays in the baseline as a documented deviation
(`get_desc_field_header_defaults` and `get_desc_field_w_header_defaults`, both
`PENDING_REPLAY`). The ARD/APD "Unused" behavior (success with a null pointer)
is unchanged. Landed in `7-spec-fix-desc-rows-processed-ipd`.

## Superseding note (2026-12-06): header-field `RecNumber`

Decision 4 recorded the captured SQLSRV32 `SQL_NO_DATA` for an
application-descriptor header read whose `RecNumber` exceeds the record count.
Under the precedence note above, the reference decides: "If the
*FieldIdentifier* argument indicates a header field, *RecNumber* is ignored."
The Returns out-of-range rule applies to record fields only; a negative
*RecNumber* stays `07009` per the SQLSTATE table. The captures
(`get_desc_field_header_with_rec_number` and
`get_desc_field_w_header_with_rec_number`) stay in the baseline as documented
deviations, both `PENDING_REPLAY`. Landed in
`7-spec-fix-desc-header-recnum`.

## Superseding note (2026-12-08): explicit application-descriptor association

Decision 1 kept binding an explicitly allocated descriptor to a statement
(`SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC`) as `HYC00`, and "Out of
scope this slice" lists it. Under the reference (SQLSetStmtAttr and
SQLFreeHandle), the host now associates an explicitly allocated descriptor on
the statement's connection, reports it from `SQLGetStmtAttr`, and routes the
ARD/APD binds and header attributes through it. `SQL_NULL_DESC` or the
statement's original implicit handle dissociates and reverts; another implicit
handle is `HY017`, an explicit descriptor off the connection is `HY024`, and
freeing the descriptor dissociates it from every statement. The implicit
descriptor objects and their tokens stay statement-owned for the revert.
Landed in `5-sql-set-stmt-attr-app-desc`; the captured
`set_stmt_attr_app_descriptor_assignment` now replays green. The
`SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` `HY017` rule is unchanged.

## Superseding note (2026-12-11): an executable parameter from a copied record

The original `SQLCopyDesc` slice copied the target's field state only; it did
not make a copied ARD binding usable by `SQLExecute` (`docs/deferred.md`,
2026-12-06). The reference's *Copying Rows Between Tables* section defines the
row-to-parameter use case but not how the copied record becomes parameter
state, so the mapping is driver-defined. An APD target — the implicit APD or an
explicitly allocated descriptor that may be associated as
`SQL_ATTR_APP_PARAM_DESC` — now materializes a `ParameterBinding` for every
copied record that presents both `SQL_DESC_DATA_PTR` and
`SQL_DESC_INDICATOR_PTR`. The C-side fields are the copied record's
`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_DATA_PTR`, `SQL_DESC_OCTET_LENGTH`, and
`SQL_DESC_INDICATOR_PTR`; the SQL-side fields are the IPD state a copy to the
APD does not replace — a record already bound with `SQLBindParameter` keeps its
parameter SQL type, kind, `ColumnSize`, and `DecimalDigits`, and an unbound
record defaults them to the copied effective `SQL_DESC_TYPE`,
`SQL_PARAM_INPUT`, 0, and 0. ARD, IRD, and IPD targets materialize nothing, a
record without both pointers materializes nothing, and the field copy plus the
`HY016`/`HY007`/`HY021` gates are unchanged. No wire change: execution already
sends `repeated Parameter`. Landed in `2-sql-copy-desc-usable-binding`; the
captured `copy_desc_ard_to_apd_executes_parameter` is now golden.

## Context

ADR 0003 introduced `Descriptor` objects, explicit connection-scoped
descriptor handles, and four implicit statement descriptors (ARD, APD, IRD,
IPD), but deliberately deferred the field API. Column-wise `SQLBindCol` and
`SQLBindParameter` have since filled the ARD/APD records, the IRD is
materialized from result columns, and `SQLColAttribute`/`SQLDescribeCol`
already read IRD values. `SQLSetStmtAttr`/`SQLGetStmtAttr` are host-local and
return `HYC00` for the four descriptor attributes.

The Phase 5 queue opens the field API with ANSI `SQLGetDescField`. The function
takes an `SQLHDESC`, and the useful record data today lives on the implicit
descriptors (the IRD after prepare/execute, the ARD after `SQLBindCol`, the APD
after `SQLBindParameter`). Implicit descriptors currently have no handles, so
neither an application nor the SQL Server capture can reach them. The write
form (`SQLSetDescField`), the record forms (`SQLGetDescRec`/`SQLSetDescRec`),
`SQLCopyDesc`, and the wide form are separate queued functions under D18.

## Decisions

### 1. Implicit descriptors get statement-owned handle tokens

Each statement's four implicit descriptors receive stable opaque registry
tokens when the statement is allocated. The tokens share the statement's
`Descriptor` objects and stay owned by the statement:

- `SQLGetStmtAttr`/`SQLGetStmtAttrW` return the token for
  `SQL_ATTR_APP_ROW_DESC`, `SQL_ATTR_APP_PARAM_DESC`,
  `SQL_ATTR_IMP_ROW_DESC`, and `SQL_ATTR_IMP_PARAM_DESC` as a handle written at
  `SQLULEN` width. The four attributes are retrievable on a connected
  statement whether or not it has been prepared or executed.
- `SQL_ATTR_IMP_ROW_DESC` and `SQL_ATTR_IMP_PARAM_DESC` are read-only: setting
  either is `SQL_ERROR`/`HY017`, following the capture (SQLSRV32 returns
  "invalid use of an automatically allocated descriptor handle"; the reference
  lists both attributes as read-only). Setting `SQL_ATTR_APP_ROW_DESC` or
  `SQL_ATTR_APP_PARAM_DESC` (binding an explicit descriptor to the statement)
  stays `HYC00` in this slice, although SQLSRV32 accepts it; that captured
  scenario is pending and recorded in `docs/deferred.md`.
- `SQLFreeHandle(SQL_HANDLE_DESC)` on an implicit token is
  `SQL_ERROR`/`HY017` ("invalid use of an automatically allocated descriptor
  handle") and leaves it live.
- `SQLFreeHandle(SQL_HANDLE_STMT)`, `SQLDisconnect`, and the connection-free
  path invalidate the statement's implicit tokens with the statement. They are
  not inserted into `Connection.descriptors`, so they do not gate a DBC free
  and do not make statement free `HY010`.

ADR 0003's "implicit descriptors are not registry tokens" is superseded for
handle visibility only; ownership, lifetime, and the parent/child rules stay
with the statement.

### 2. SQLGetDescField is host-local and ANSI

`SQLGetDescField` reads the `Descriptor` resolved from the token and sends no
wire request. Character fields use the active ANSI code page: `BufferLength` is
a byte count, `StringLengthPtr` receives the untruncated byte count, and
truncation is `SQL_SUCCESS_WITH_INFO`/`01004`. Integer fields ignore
`BufferLength` and write the C width the field's documented type names
(`SQLSMALLINT` for counts, types, and yes/no fields; `SQLULEN` for pointer and
array-size fields). `SQL_DESC_DISPLAY_SIZE` is written at `SQLINTEGER` width:
the reference's field table types it `SQLLEN` while its field description says
`SQLINTEGER`, and the `SQLGetDescField` `ValuePtr` rule permits a driver to
write only the lower 32 bits, matching `SQLColAttribute`. Null output pointers
are guarded, never dereferenced.

Header fields ignore `RecNumber`. Record fields are addressed by `RecNumber`,
whose 0 value is the bookmark record.

### 3. Field coverage is bounded by the descriptor model

- **Header fields.** `SQL_DESC_ALLOC_TYPE` (`SQL_DESC_ALLOC_AUTO` for an
  implicit descriptor, `SQL_DESC_ALLOC_USER` for an explicit one),
  `SQL_DESC_COUNT`, `SQL_DESC_ARRAY_SIZE` (1), `SQL_DESC_BIND_TYPE`
  (`SQL_BIND_BY_COLUMN`), and the null `SQL_DESC_ARRAY_STATUS_PTR`,
  `SQL_DESC_BIND_OFFSET_PTR`, and `SQL_DESC_ROWS_PROCESSED_PTR`. The reference
  classifies `SQL_DESC_ROWS_PROCESSED_PTR` as IRD/IPD R/W with a null default
  and ARD/APD Unused. SQLSRV32 rejects it on the IPD with `HY091`
  (`get_desc_field_header_defaults`); the superseding note above makes that
  capture a documented deviation, and the host reads a null pointer with
  `SQL_SUCCESS` on every descriptor, including an unset IRD and IPD.
- **Record fields.** The fields the IRD already exposes through
  `SQLColAttribute` (`CONCISE_TYPE`, `TYPE`, `LENGTH`, `OCTET_LENGTH`,
  `PRECISION`, `SCALE`, `DISPLAY_SIZE`, `NULLABLE`, `UNSIGNED`, `UPDATABLE`,
  `AUTO_UNIQUE_VALUE`, `NUM_PREC_RADIX`, `SEARCHABLE`, `FIXED_PREC_SCALE`,
  `NAME`, `UNNAMED`, `LABEL`, `TYPE_NAME`, `LOCAL_TYPE_NAME`,
  `SCHEMA_NAME`, `CATALOG_NAME`, `TABLE_NAME`, `BASE_COLUMN_NAME`,
  `BASE_TABLE_NAME`, `LITERAL_PREFIX`, `LITERAL_SUFFIX`), plus the ARD/APD
  binding fields (`CONCISE_TYPE`/`TYPE`, `OCTET_LENGTH`, `DATA_PTR`,
  `INDICATOR_PTR`, `OCTET_LENGTH_PTR`, and `PARAMETER_TYPE` on the APD/IPD).
  The `SQLBindCol`/`SQLBindParameter` descriptor assignments the records
  already store are the source (for example `StrLen_or_IndPtr` backs both
  `SQL_DESC_INDICATOR_PTR` and `SQL_DESC_OCTET_LENGTH_PTR`).
- **Datetime and interval records.** A record written with the verbose
  `SQL_DATETIME` or `SQL_INTERVAL` type stores its interval code in
  `SQL_DESC_DATETIME_INTERVAL_CODE` and the derived concise type
  (`SQL_TYPE_DATE`/`TIME`/`TIMESTAMP` or one of the `SQL_INTERVAL_*` types)
  in `SQL_DESC_CONCISE_TYPE`; `SQL_DESC_TYPE` reads back as `SQL_DATETIME` (9)
  or `SQL_INTERVAL` (10).
- A field defined for a descriptor type but not represented returns the
  reference's default value (0 or empty) with `SQL_SUCCESS`. An undefined
  `FieldIdentifier` is `HY091`; a field identifier undefined for the handle is
  also `HY091`.

Exact values and paths are pinned by the captured SQL Server scenarios and the
spec, which is the oracle. The reference and the capture are consulted together;
a conflict stops the task for an architect decision rather than a guessed rule.

### 4. Error and return behavior follows the reference table

The reference digest in the spec is authoritative for the SQLSTATEs, with the
capture pinning what SQL Server actually does:

- `SQL_INVALID_HANDLE` for a null, unknown, or wrong-type handle.
- `HY090` for a negative `BufferLength` on a character field.
- `HY091` for an undefined field identifier.
- `07009` for a negative `RecNumber`, for `RecNumber` 0 on an IRD record field
  with bookmarks off, and for `RecNumber` 0 on an IPD record field.
- `SQL_NO_DATA` when `RecNumber` exceeds the current record count for a record
  field, and for an IRD read while the statement is executed without an open
  cursor (a directly executed statement after `SQLCloseCursor`). Header fields
  ignore `RecNumber` (see the superseding note); the captured `SQL_NO_DATA` for
  a header read at `RecNumber` 7 is a documented deviation.
- `HY007` for an IRD whose associated statement was never prepared or
  executed, which includes the post-close direct-execute state. The captured
  answer is `SQL_NO_DATA` with `HY007`.
- `01004` for truncated character fields. `StringLengthPtr` follows the
  reference byte count in the active ANSI code page (for example 8 for
  `"nvarchar"`), matching `SQLColAttribute`; SQLSRV32 reports 16 (the UTF-16
  byte count) in `SQLGetDescField`, which is captured as a known deviation and
  pending, not mirrored.
- Diagnostics are cleared and posted on the parent statement's sink
  (`SQL_HANDLE_STMT`) for the four implicit descriptors, where the reference
  says `SQLGetDiagRec` reads them. A standalone explicit descriptor that is not
  bound to a statement has no statement handle, so it keeps posting on
  `SQL_HANDLE_DESC`; the reference wording presumes an association, and this is
  the documented driver choice. Superseding note (2026-12-07,
  `7-spec-fix-desc-diagnostics-handle`): this replaces the original
  "post on the descriptor handle, following the capture" rule; the captured
  `SQL_HANDLE_DESC` origin is a documented deviation.

## Out of scope this slice

`SQLSetDescField`, `SQLGetDescRec`, `SQLSetDescRec`, `SQLCopyDesc`,
`SQLGetDescFieldW` (and the other wide field forms), explicit-descriptor
content (explicit descriptors stay empty until `SQLSetDescField`), binding an
explicit descriptor to a statement, row-wise/array binding, and bind offsets.
Each remains its own queued function (D18).

## Consequences

- Implicit descriptors are reachable through the C ABI before the write API
  lands; reads report the current state (empty for explicit descriptors).
- The registry gains four handle tokens per statement. Statement free,
  connection free, `SQLDisconnect`, and `SQLFreeHandle(DESC)` must keep them
  consistent with the statement-ownership rule.
- `SQLGetFunctions` reports `SQL_API_SQLGETDESCFIELD` supported; the export,
  supported-id, and wide counts move together (65 exports, 44 supported ids,
  21 wide exports).
- `SQLGetStmtAttr` output for the descriptor attributes changes from `HYC00` to
  a handle; the existing statement-attribute tests and docs are updated in the
  same implementation commit.

## Alternatives considered

- **Return the statement token as a pseudo-descriptor** — rejected: handle
  types are not interchangeable, and `SQLFreeHandle`/handle validation would
  be ambiguous.
- **Register implicit descriptors lazily on first `SQLGetStmtAttr`** — rejected:
  statement free must invalidate them anyway, and eager registration makes the
  token stable and simple.
- **Restrict `SQLGetDescField` to explicit descriptors** — rejected: explicit
  descriptors are empty until `SQLSetDescField`, so the function would be
  untestable and would not meet its goal.
- **Bundle set/record/copy and both widths** — rejected: D18 and the write
  path needs its own captures.

## References

- `sdk/src/odbc/descriptor.rs`, `sdk/src/odbc/handles/registry.rs`,
  `sdk/src/odbc/attributes.rs`, `sdk/src/odbc/ffi/`
- ODBC reference: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- ODBC reference: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
  (the `FieldIdentifier` table classifies which fields belong to which
  descriptor type)
- ODBC reference: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17
- ADR 0003; `docs/roadmap.md` Phase 5; `docs/deferred.md`
