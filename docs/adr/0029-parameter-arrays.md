# 0029 — Parameter arrays and the multi-row execute wire shape

- **Status:** Accepted
- **Implementation:** implemented — `sdk/src/odbc/ffi/statement/exec.rs`, `sdk/src/odbc/parameters.rs`
- **Date:** 2026-12-21
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0004 (parameter values on the wire;
  `Parameter`/`OutputParameter`, `supports_output_parameters = 8`), ADR 0007
  (gRPC transport, governed requests, additive evolution), ADR 0010 (cursors;
  the ARD row-attribute precedent), ADR 0012 (attribute pass-through; decision
  2 host-owned, decision 3 forwarded), ADR 0015 (sample implementations and
  conformance tiers), ADR 0017 (reserved-field and stage-2 removal precedent),
  ADR 0019 (capability-gated additive request precedent), ADR 0022 (the
  pending `HelloResponse.supports_raw_sql = 17` draft), ADR 0023 (the pending
  server SDK router and its `Capabilities`/hello mapping), ADR 0024 (the
  pending client seam and `SidecarCapabilities`), ADR 0026 (the pending
  type-info request and `HelloRequest.supports_type_info = 13` /
  `HelloResponse.supports_type_info = 18`), ADR 0027 (SQL_TXN_CAPABLE
  forwarding; `HelloResponse.supports_txn_capable = 19`), ADR 0028
  (`HelloRequest.supports_get_info_advertisement = 15`,
  `HelloResponse.supports_get_info_advertisement = 20`,
  `HelloResponse.get_info_values = 21`), `docs/deferred/open.md`
  `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a`,
  `docs/deferred/archive/2026-12.md` (the entry's detail),
  `docs/compliance/agreed-findings.md` C4-19,
  `docs/test-specs/phase-3/sql-bind-parameter.md`,
  `docs/test-specs/phase-10/type-binding-conformance.md` Part 4,
  `docs/test-specs/phase-5/sql-array-binding.md`,
  `docs/developer/sidecar-guide.md` §5–§6,
  `docs/developer/conformance-matrix.md`, `proto/statement.proto`,
  `proto/driver.proto`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-server/src/authorization.rs`,
  `crates/flex-odbc-server/src/tests.rs`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/ffi/statement/attributes.rs`,
  `sdk/src/odbc/ffi/statement/exec.rs`, `sdk/src/odbc/descriptor/mod.rs`,
  `sdk/src/odbc/descriptor/binding.rs`,
  `sdk/src/odbc/convert/parameter/mod.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/sidecar.rs`, `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/statement_attributes.rs`, the three samples;
  Microsoft ODBC 3.5 Programmer's Reference:
  [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17),
  [SQLSetDescField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17),
  [SQLBindParameter](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17),
  [SQLGetDiagField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17),
  [SQLMoreResults](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17),
  [Using Arrays of Parameters](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/using-arrays-of-parameters?view=sql-server-ver17)
- **Amends:** ADR 0012 decision 3: the six `SQL_ATTR_PARAM*` attributes
  (`SQL_ATTR_PARAMSET_SIZE`, `SQL_ATTR_PARAM_BIND_TYPE`,
  `SQL_ATTR_PARAM_BIND_OFFSET_PTR`, `SQL_ATTR_PARAM_OPERATION_PTR`,
  `SQL_ATTR_PARAM_STATUS_PTR`, `SQL_ATTR_PARAMS_PROCESSED_PTR`) move from
  forwarded to host-owned APD/IPD header state, because the host's execute path
  now needs them; the rest of decision 3 and the split principle are unchanged.
  The sidecar's forwarded `HYC00` group keeps the six ids so an old host still
  sees `HYC00` (the new host never forwards them). ADR 0004: `Parameter` gains
  `repeated Cell values = 5`; the single-row `value` field, the host C→SQL
  conversion matrix, and the output-parameter rules are unchanged per set. The
  phase-10 Part 4 4.7/4.8/4.9/4.10 gate disposition (reject an APD array size
  above one with `HYC00` before any request) is a slice-scoped record: the
  implementation task's Slice 0 fixture commit revises it to the
  capability-gated array path; this ADR task does not edit the spec (touches
  `docs/adr/` only). No accepted ADR decision is rewritten.
- **Wire impact:** additive. `HelloRequest.supports_parameter_arrays = 16`
  (field 13 is claimed by the pending ADR 0026 draft, field 15 by ADR 0028);
  `HelloResponse.supports_parameter_arrays = 22` (field 17 is claimed by the
  pending ADR 0022 draft, 18 by ADR 0026, 19 by ADR 0027, 20 and 21 by ADR
  0028). `Parameter.values = 5` (`repeated Cell`) in `proto/statement.proto`;
  `OperationResponse.parameter_rows = 13` (`repeated ParameterRowResult`) and
  the new `message ParameterRowResult` in `proto/driver.proto` (after
  `OperationStatus`; `driver.proto` already imports `statement.proto` and
  `diagnostic.proto`, so there is no circular import). No new
  `Request.body`/`Response.body` entry, no governed operation, no `build.rs`
  classification change, no `PROTOCOL_VERSION` bump. The host sends `values`
  only when the sidecar advertised the response bit; a sidecar without it
  never receives `values` and the host keeps the `HYC00` gate for an array size
  above one with a bound parameter. The default when the bit is absent or
  false is the current single-row behavior.
- **Grill:** required — [notes](grill-notes/0029-parameter-arrays-grill-notes.md)

## Context

ODBC parameter arrays let one `SQLExecDirect`/`SQLExecute` run the same
statement once per set of parameter values. The reference (Microsoft ODBC 3.5
Programmer's Reference) defines the attributes and the execution rules:

- `SQL_ATTR_PARAMSET_SIZE` (ODBC 3.0, `SQLULEN`, default 1) "specifies the
  number of values for each parameter. If SQL_ATTR_PARAMSET_SIZE is greater
  than 1, SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and
  SQL_DESC_OCTET_LENGTH_PTR of the APD point to arrays. The cardinality of each
  array is equal to the value of this field. This attribute is ignored when
  there is no bound parameter. ... Setting this statement attribute sets the
  SQL_DESC_ARRAY_SIZE field in the APD header." The support probe is on the
  same page: "A driver supports arrays of parameters if it is possible to set
  the SQL_ATTR_PARAMSET_SIZE statement attribute to a value greater than 1."
  ([SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17);
  [Using Arrays of Parameters](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/using-arrays-of-parameters?view=sql-server-ver17);
  the phase-10 spec's
  [Reference digest](https://github.com/flex-connect/flex-odbc/blob/main/docs/test-specs/phase-10/type-binding-conformance.md)
  is the repository's verbatim extract.)
- `SQL_ATTR_PARAMS_PROCESSED_PTR` (ODBC 3.0, `SQLULEN *`) points to a buffer
  that receives "the number of sets of parameters that have been processed,
  including error sets"; it sets the IPD `SQL_DESC_ROWS_PROCESSED_PTR`. The
  buffer contents are undefined unless the call returns `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`; `SQL_NO_DATA` sets it to 0.
- `SQL_ATTR_PARAM_STATUS_PTR` (ODBC 3.0, `SQLUSMALLINT *`) points to the
  parameter status array (IPD `SQL_DESC_ARRAY_STATUS_PTR`); it is required only
  when `SQL_ATTR_PARAMSET_SIZE` is greater than 1, and a null pointer means no
  status values are returned. The values are `SQL_PARAM_SUCCESS` (0),
  `SQL_PARAM_SUCCESS_WITH_INFO` (1), `SQL_PARAM_ERROR` (2),
  `SQL_PARAM_UNUSED` (3), and `SQL_PARAM_DIAG_UNAVAILABLE` (4).
  `SQL_PARAM_UNUSED` covers a set "unused, possibly due to the fact that some
  previous parameter set caused an error that aborted further processing, or
  because SQL_PARAM_IGNORE was set for that set of parameters in the array
  specified by the SQL_ATTR_PARAM_OPERATION_PTR."
- `SQL_ATTR_PARAM_OPERATION_PTR` (ODBC 3.0, `SQLUSMALLINT *`) points to the
  parameter operation array (APD `SQL_DESC_ARRAY_STATUS_PTR`); "Each value is
  set to either SQL_PARAM_PROCEED (for the parameter to be executed) or
  SQL_PARAM_IGNORE (for the parameter to be ignored)." It is ignored when
  there is no bound parameter; a null pointer means every set proceeds. The
  `SQLBindParameter` page's "Ignoring a Set of Parameters" section adds the
  row-status mapping: "In addition to SQL_PARAM_IGNORE, the following codes
  cause a parameter in a SQL statement to be ignored: SQL_ROW_DELETED,
  SQL_ROW_UPDATED, and SQL_ROW_ERROR. In addition to SQL_PARAM_PROCEED, the
  following codes cause a SQL statement to proceed: SQL_ROW_SUCCESS,
  SQL_ROW_SUCCESS_WITH_INFO, and SQL_ROW_ADDED." The SDK values are
  `SQL_PARAM_PROCEED` 0, `SQL_PARAM_IGNORE` 1, `SQL_ROW_SUCCESS` 0,
  `SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2, `SQL_ROW_ADDED` 4, `SQL_ROW_ERROR`
  5, `SQL_ROW_SUCCESS_WITH_INFO` 6; `SQL_ROW_DELETED` = 1 collides with
  `SQL_PARAM_IGNORE` and `SQL_ROW_SUCCESS` = 0 collides with
  `SQL_PARAM_PROCEED`, which is harmless because both values in each pair mean
  the same thing.
- `SQL_ATTR_PARAM_BIND_TYPE` (ODBC 3.0, `SQLULEN`) selects column-wise
  (`SQL_PARAM_BIND_BY_COLUMN`, 0, the default) or row-wise binding (the
  structure size); the address of a set's element is `Bound Address + ((Row
  Number - 1) * Structure Size) + Offset`. It sets the APD
  `SQL_DESC_BIND_TYPE`.
- `SQL_ATTR_PARAM_BIND_OFFSET_PTR` (ODBC 3.0, `SQLULEN *`) points to an offset
  added directly to `SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`, and
  `SQL_DESC_OCTET_LENGTH_PTR`; it sets the APD `SQL_DESC_BIND_OFFSET_PTR` and
  is null by default.
- Error processing
  ([SQLBindParameter](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)):
  "If an error occurs while executing the statement, the execution function
  returns an error and sets the row number variable to the number of the row
  containing the error. It is data source-specific whether all rows except the
  error set are executed or whether all rows before (but not after) the error
  set are executed." "If an error occurred, the driver sets the corresponding
  value in the parameter status array to SQL_PARAM_ERROR and returns
  SQL_SUCCESS_WITH_INFO." "Some errors in the processing of a single set of
  parameters cause processing of the subsequent sets of parameters in the
  array to stop. Other errors do not affect the processing of subsequent
  parameters. Which errors will stop processing is driver-defined. If
  processing is not stopped, all parameters in the array are processed,
  SQL_SUCCESS_WITH_INFO is returned as a result of the error, and the buffer
  defined by SQL_ATTR_PARAMS_PROCESSED_PTR is set to the total number of sets
  of parameters processed (as defined by the SQL_ATTR_PARAMSET_SIZE statement
  attribute), which includes error sets." "When SQLExecute or SQLExecDirect
  returns before completing the processing of all parameter sets in a
  parameter array, such as when SQL_ERROR or SQL_NEED_DATA is returned, the
  status array contains statuses for those parameters that have already been
  processed. The location pointed to by the SQL_DESC_ROWS_PROCESSED_PTR field
  in the IPD contains the row number in the parameter array that caused the
  SQL_ERROR or SQL_NEED_DATA error code." "SQL_PARAM_UNUSED is entered when a
  parameter has not been used because an error occurred in an earlier
  parameter that forced SQLExecute or SQLExecDirect to abort. For example, if
  there are 50 parameters and an error occurred while executing the fortieth
  set of parameters that caused SQLExecute or SQLExecDirect to abort, then
  SQL_PARAM_UNUSED is entered in the status array for parameters 41 through
  50."
- Per-row diagnostics
  ([SQLBindParameter](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17),
  [SQLGetDiagField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)):
  "The SQL_DIAG_ROW_NUMBER field of the structure indicates the row number of
  the parameter values that caused the error. If it is possible to determine
  the particular parameter in a row of parameters that caused the error, the
  parameter number will be entered in the SQL_DIAG_COLUMN_NUMBER field."
  `SQLGetDiagField` defines `SQL_DIAG_ROW_NUMBER` as "the row number in the
  rowset, or the parameter number in the set of parameters" and
  `SQL_DIAG_COLUMN_NUMBER` as "the column number in the result set or the
  parameter number in the set of parameters"; `SQL_NO_ROW_NUMBER`/
  `SQL_NO_COLUMN_NUMBER` mean not associated, and
  `SQL_ROW_NUMBER_UNKNOWN`/`SQL_COLUMN_NUMBER_UNKNOWN` mean undeterminable.
- `SQL_PARAM_ARRAY_ROW_COUNTS`: `SQL_PARC_BATCH` (1) returns the row count for
  each set; `SQL_PARC_NO_BATCH` (2) returns one cumulative row count and
  handles errors as one statement. `SQL_PARAM_ARRAY_SELECTS`: `SQL_PAS_BATCH`
  (1) returns one result set per set; `SQL_PAS_NO_BATCH` (2) returns one
  cumulative result set; `SQL_PAS_NO_SELECT` (3) disallows result-set-generating
  statements with arrays. The reference's fallback default is 0L.
- `SQLMoreResults` steps through the result sets or row counts a batched/array
  execute returned; `SQLRowCount` after `SQLMoreResults` reports the current
  set's count.
- Data-at-execution with arrays: `SQL_NEED_DATA` sets the processed pointer to
  the row needing data; `SQLParamData` returns the scalar `ParameterValuePtr`
  (the array address), not an element; the application uses the processed row
  number to find the element.

The current host is single-row. `SQLExecDirect` and `SQLExecute`
(`sdk/src/odbc/ffi/statement/exec.rs:36` and `:718`) reject an APD
`SQL_DESC_ARRAY_SIZE` above one with a bound parameter as `SQL_ERROR`/`HYC00`
("Optional feature not implemented: multi-row parameter arrays") before any
request; with no bound parameter the size is ignored (the reference's rule).
The wire carries one `repeated Parameter { number, sql_type, value,
input_output_type }` per bound number (`proto/statement.proto:55-60`), so only
one set can be sent. `OperationResponse` (`proto/driver.proto:202-215`) has
`output_parameters`, `diagnostics`, `affected_rows`, `result`, `page`, and
`status`, but no per-set outcome.

The APD/IPD header fields already exist host-locally in
`sdk/src/odbc/descriptor/mod.rs` (`HeaderFields { array_size, bind_type,
array_status_ptr, bind_offset_ptr, rows_processed_ptr }`, defaults array_size
1, bind_type 0, pointers 0, `rows_processed_ptr` `None` for IRD/IPD and
`Some(0)` for ARD/APD). `SQLSetDescField` handles `SQL_DESC_ARRAY_SIZE`
(rejects IPD with `HY091`, caps at `MAX_ROW_ARRAY_SIZE` 65,535, allows 0),
`SQL_DESC_BIND_TYPE` and `SQL_DESC_BIND_OFFSET_PTR` (application descriptors
only), `SQL_DESC_ARRAY_STATUS_PTR`, and `SQL_DESC_ROWS_PROCESSED_PTR`. The
`SQLSetDescField` page types `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` for
both IRD and IPD in its header table, while its prose says "In an IPD, this
SQLUINTEGER * header field points to a buffer containing the number of sets of
parameters that have been processed, including error sets" (a table/prose
contradiction; the code comment at `sdk/src/odbc/descriptor/mod.rs:2894-2896`
reads `SQLULEN *` on both). The statement attributes that map to those headers
are not host-owned: `StatementAttributes::owns`
(`sdk/src/odbc/attributes.rs:271-296`) omits the six `SQL_ATTR_PARAM*` ids, so
`SQLSetStmtAttr`/`SQLGetStmtAttr` forward them to the sidecar
(`sdk/src/odbc/ffi/statement/attributes.rs:681-698`), and the mock and samples
reject the group with `HYC00` ("parameter arrays and bookmark pointers are not
implemented",
`test-harness/src/bin/mock_sidecar/handlers/attributes.rs:76-86,111-121`;
`samples/java-sample/.../WireBackend.java:1886-1931`). That is the
forwarded-policy gap: `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` above one with
no bound parameter returns `HYC00` from the sidecar policy even though the
reference says the attribute is ignored when no parameter is bound; the
descriptor-set `SQL_DESC_ARRAY_SIZE` path honors the rule, the statement
attribute path does not.

`docs/deferred/open.md` `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a`
(detail at `docs/deferred/archive/2026-12.md:532-548`) records the gap and asks
for an ADR and wire support for a value list per parameter number, the
processed-count pointer, the parameter status array, per-row diagnostics, and
the `07002`/`HY000` rules for a partial array. `docs/compliance/agreed-findings.md`
C4-19 records that the APD descriptor gate accepts `SQL_DESC_ARRAY_SIZE`,
`SQL_DESC_BIND_TYPE`, and `SQL_DESC_BIND_OFFSET_PTR` but execution never
consults them, and that full multi-row parameter arrays reverse ADR 0012
decision 3 and need an ADR. `docs/test-specs/phase-10/type-binding-conformance.md`
Part 4 (4.7–4.10) pins the current gate disposition; `docs/test-specs/phase-5/sql-array-binding.md:1113-1114`
lists parameter arrays as deferred/out of scope.

This ADR decides the contract. It does not implement the wire change; the
`parameter-arrays` task (depends on this ADR) implements it in the slices in
§8.

## Decision

### 1. Host-owned parameter-array attributes (amends ADR 0012 decision 3)

The six `SQL_ATTR_PARAM*` attributes move from forwarded to host-owned APD/IPD
header state, sharing the descriptor header store the host already owns (the
same pattern as the ARD row attributes in ADR 0010):

| Statement attribute | Id | Descriptor header field | Descriptor |
| --- | --- | --- | --- |
| `SQL_ATTR_PARAM_BIND_OFFSET_PTR` | 17 | `SQL_DESC_BIND_OFFSET_PTR` | APD |
| `SQL_ATTR_PARAM_BIND_TYPE` | 18 | `SQL_DESC_BIND_TYPE` | APD |
| `SQL_ATTR_PARAM_OPERATION_PTR` | 19 | `SQL_DESC_ARRAY_STATUS_PTR` | APD |
| `SQL_ATTR_PARAM_STATUS_PTR` | 20 | `SQL_DESC_ARRAY_STATUS_PTR` | IPD |
| `SQL_ATTR_PARAMS_PROCESSED_PTR` | 21 | `SQL_DESC_ROWS_PROCESSED_PTR` | IPD |
| `SQL_ATTR_PARAMSET_SIZE` | 22 | `SQL_DESC_ARRAY_SIZE` | APD |

The host validates, stores, and reads back these attributes host-locally; the
sidecar never sees them. `SQL_ATTR_PARAMSET_SIZE` accepts
`1..=MAX_ROW_ARRAY_SIZE` (65,535); 0 or a larger value is `HY024` and leaves
the stored value unchanged (the repo's existing statement-attribute convention;
the reference substitutes `01S02` for an oversized `SQL_ATTR_ROW_ARRAY_SIZE`,
and the `HY024` rowset cap is recorded at
`docs/deferred/archive/2026-12.md:1049-1065`). The descriptor `SQL_DESC_ARRAY_SIZE` keeps its existing
0-allowed behavior (0 is treated as one row at execute, phase-10 4.9).
`SQL_ATTR_PARAM_BIND_TYPE` accepts `SQL_PARAM_BIND_BY_COLUMN` (0) or a
non-negative row size; a negative value is `HY024` (matching
`SQL_ATTR_ROW_BIND_TYPE`). The four pointer attributes store the application's
address; a null pointer is allowed: `SQL_ATTR_PARAM_BIND_OFFSET_PTR` null means
no offset, `SQL_ATTR_PARAM_OPERATION_PTR` null means every set proceeds,
`SQL_ATTR_PARAM_STATUS_PTR` null means no status values are written, and
`SQL_ATTR_PARAMS_PROCESSED_PTR` null means no processed count is written (the
reference's defaults).

Capability gate at set time: `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` with a
value above one against a sidecar that did not advertise
`HelloResponse.supports_parameter_arrays` returns `SQL_ERROR`/`HYC00` and
leaves the stored value unchanged (the reference's support probe: "A driver
supports arrays of parameters if it is possible to set the
SQL_ATTR_PARAMSET_SIZE statement attribute to a value greater than 1"). With
the capability the set succeeds and stores the value. At execute, a stored
size above one with no bound parameter is ignored (`SQL_SUCCESS`, the
reference's "ignored when there is no bound parameter"), fixing the
forwarded-policy gap. The descriptor-set `SQL_DESC_ARRAY_SIZE` path keeps its
existing behavior: `SQLSetDescField` accepts the value (0 allowed, capped at
`MAX_ROW_ARRAY_SIZE`); at execute with a bound parameter and no capability the
host returns `HYC00` before any request; with no bound parameter the size is
ignored. The APD/IPD header fields keep their existing
`SQLSetDescField`/`SQLGetDescField` behavior (`SQL_DESC_ARRAY_SIZE` on the IPD
is `HY091`; `SQL_DESC_BIND_TYPE` and `SQL_DESC_BIND_OFFSET_PTR` are
application-descriptor only).

`SQLGetStmtAttr` output widths: `SQLULEN` for `SQL_ATTR_PARAM_BIND_TYPE` and
`SQL_ATTR_PARAMSET_SIZE`; `SQLULEN *` for `SQL_ATTR_PARAM_BIND_OFFSET_PTR` and
`SQL_ATTR_PARAMS_PROCESSED_PTR`; `SQLUSMALLINT *` for
`SQL_ATTR_PARAM_OPERATION_PTR` and `SQL_ATTR_PARAM_STATUS_PTR`. A null output
pointer writes nothing and succeeds.

`SQL_DESC_ROWS_PROCESSED_PTR` has two widths in the reference: the statement
attribute `SQL_ATTR_PARAMS_PROCESSED_PTR` is `SQLULEN *` (8 bytes on 64-bit
Windows), while the `SQLSetDescField` prose says "In an IPD, this SQLUINTEGER *
header field points to a buffer containing the number of sets of parameters
that have been processed, including error sets" (4 bytes); the page's header
table types the field `SQLULEN *` for both IRD and IPD, a table/prose
contradiction. The host stores a width tag in the IPD header
(`rows_processed_width`): `SQLULEN` when set through
`SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQLUINTEGER` when set through
`SQLSetDescField(SQL_DESC_ROWS_PROCESSED_PTR)` on the IPD, and writes that
width at execute. The existing IRD `SQL_DESC_ROWS_PROCESSED_PTR`
(`SQL_ATTR_ROWS_FETCHED_PTR`, `SQLULEN *`) is unchanged.

The mock and the Java sample keep the six ids in the sidecar's forwarded
`HYC00` group: an old host that still forwards them sees `HYC00` as before, and
the new host never forwards them. The Rust and C# CSV starters return `HYC00`
for every statement attribute (unchanged). The attribute tests that asserted
`HYC00` for the group through the host are updated to the host-owned behavior;
the sidecar's direct-wire `HYC00` group is unchanged.

### 2. Wire request: a value list per parameter number

`Parameter` (`proto/statement.proto:55-60`) gains one additive field:

```proto
message Parameter {
    uint32 number = 1;
    int32 sql_type = 2;
    Cell value = 3;
    int32 input_output_type = 4;
    // Parameter-array value list (ADR 0029). Present only when the
    // statement's parameter-set size is above one, at least one parameter is
    // bound, and the sidecar advertised `supports_parameter_arrays`; `value`
    // is then absent. One cell per set to execute, in ascending set order;
    // sets the application marked SQL_PARAM_IGNORE are omitted and the host
    // maps the reply's dense per-row results back to the original set numbers.
    repeated Cell values = 5;
}
```

`value` (field 3) stays the single-row value. A request carries either `value`
or `values` for a parameter number, never both. `ExecuteRequest.parameters`
and `ExecDirectRequest.parameters` carry the extended `Parameter`; no new
request message or envelope entry is added.

The host applies the operation array host-side: a set whose operation-array
entry is `SQL_PARAM_IGNORE` (1) or one of the row-status ignore values
(`SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2, `SQL_ROW_ERROR` 5) is skipped and
gets `SQL_PARAM_UNUSED` in the status array; a set whose entry is
`SQL_PARAM_PROCEED` (0) or one of the row-status proceed values
(`SQL_ROW_SUCCESS` 0, `SQL_ROW_SUCCESS_WITH_INFO` 6, `SQL_ROW_ADDED` 4)
proceeds. Any other value (including `SQL_ROW_NOROW` 3 and an unrecognized
value) proceeds, matching the null-pointer default; the reference defines no
error for an out-of-set operation-array value. The mapping is the
`SQLBindParameter` "Ignoring a Set of Parameters" rule; the
`SQL_ROW_DELETED`/`SQL_PARAM_IGNORE` and
`SQL_ROW_SUCCESS`/`SQL_PARAM_PROCEED` numeric collisions are harmless because
both values in each pair mean the same thing. The host sends only the proceeded
sets, in ascending original set order, and keeps the mapping from wire index to
original set number. The host computes each set's buffer address (`Bound
Address + ((Row Number - 1) * Structure Size) + Offset`), reads the C value,
indicator, and octet-length per set, and converts C→SQL per set with the
existing conversion matrix (ADR 0004).

All-ignored case: when every set is ignored, the host sends no request, returns
`SQL_SUCCESS`, writes the processed count 0, and writes `SQL_PARAM_UNUSED` for
every set. An empty `values` list is forbidden (`HY000`).

Pre-validation: the host pre-validates all proceeded sets before the request. A
conversion error in set k is `SQL_ERROR` with the existing conversion SQLSTATE
and `SQL_DIAG_ROW_NUMBER` set to the original set number k; no request is sent,
and the processed count is k (the reference's "sets the row number variable to
the number of the row containing the error"). The per-set
`SQL_PARAM_ERROR`/`SQL_SUCCESS_WITH_INFO` model applies to execution errors the
sidecar reports.

Parameter budget: the host checks the running encoded size per set during
conversion and aborts with `HY090` (the existing `ConvertError::invalid_length`
budget path) before materializing the full list; the final
`Request::encoded_len() <= MAX_MESSAGE_SIZE` check is `HY000` (the existing
rule). The host reserves the envelope and query overhead in the parameter
budget and caps the total parameter bytes at `MAX_MESSAGE_SIZE - reserve`.

The host sends `values` only when the sidecar advertised
`HelloResponse.supports_parameter_arrays`; a sidecar without the bit never
receives `values`, and the host keeps the `HYC00` gate for an array size above
one with a bound parameter before any request (and the set-time `HYC00` for
`SQL_ATTR_PARAMSET_SIZE` above one without the bit, per §1). The host sets
`HelloRequest.supports_parameter_arrays = 16` unconditionally (an old sidecar
ignores it).

Capability bits: `HelloRequest.supports_parameter_arrays = 16` (the host can
send `values`) and `HelloResponse.supports_parameter_arrays = 22` (the sidecar
can execute a value list and return `parameter_rows`). Field 13 of
`HelloRequest` is claimed by the pending ADR 0026 draft and field 15 by ADR
0028; field 17 of `HelloResponse` is claimed by the pending ADR 0022 draft, 18
by ADR 0026, 19 by ADR 0027, and 20/21 by ADR 0028. No `PROTOCOL_VERSION`
bump.

### 3. Wire reply: per-set results and the batch queue

`OperationResponse` (`proto/driver.proto:202-215`) gains one additive field,
and `proto/driver.proto` gains one message after `OperationStatus`
(`proto/driver.proto:194-200`):

```proto
// One executed parameter set's outcome (ADR 0029). Present only on a
// parameter-array execute reply, one record per set the sidecar executed, in
// the order the sets were sent. `row_number` is the 1-based set number in the
// request's value list (the wire set number); the host maps it to the
// application's set number.
message ParameterRowResult {
    uint32 row_number = 1;
    bool success = 2;
    string sql_state = 3;
    string error_message = 4;
    OperationStatus status = 5;
    repeated OutputParameter output_parameters = 6;
    repeated Diagnostic diagnostics = 7;
}

message OperationResponse {
    // ... existing fields 1-12 ...
    repeated ParameterRowResult parameter_rows = 13;
}
```

`ParameterRowResult` lives in `proto/driver.proto` because it uses
`OperationStatus` (defined there) and `driver.proto` already imports
`statement.proto` and `diagnostic.proto`; placing it in `statement.proto` would
create a circular import. Per-set row counts are not on `ParameterRowResult`:
the batch queue (`more_results`/`SQLRowCount`) is authoritative for them.

The top-level `OperationResponse` carries the overall outcome (`success`,
`status`, `sql_state`, `error_message`, `diagnostics`) and the first set's
`result`/`page`/`affected_rows`. `parameter_rows` carries one record per
executed set, dense, in the order the sets were sent. The sidecar executes
sets in ascending order and stops at the first error set by default (the
reference leaves this data source-specific); a backend that can continue may
do so, and the reply's `parameter_rows` length and top-level status tell the
host which case applied.

- All sets succeed: `success = true`, `status = SUCCESS` (or
  `SUCCESS_WITH_INFO` if any set warned); each `ParameterRowResult` carries
  its own `success`/`status`/`sql_state`/`diagnostics`.
- Some sets fail and processing continues: `success = true`, `status =
  SUCCESS_WITH_INFO`; the failed sets' records carry `success = false`,
  `status = ERROR`, and their `sql_state`/`error_message`/`diagnostics`.
- Processing stops on an error: `success = false`, `status = ERROR`,
  `sql_state`/`error_message`/`diagnostics` carry the stopping error, and
  `parameter_rows` carries the sets processed so far, including the error set.

Bounds: the sidecar caps each `ParameterRowResult.diagnostics` at 16 records
(the host's `MAX_RECORDS`), and checks the encoded reply size before executing
each set; it stops before the set whose record would exceed
`MAX_MESSAGE_SIZE`, returning a partial array with the top-level `HY000` and
the sets processed so far. The unreported sets were not executed and get
`SQL_PARAM_UNUSED`; the host writes the statuses and processed count for the
reported sets. The sidecar's batch queue holds at most one queued item per set
after the first; the host caps the set count at `MAX_ROW_ARRAY_SIZE` (65,535);
the sidecar may cap the queue at the same bound and reject a larger request
with `HY000`.

Per-set result sets and row counts ride the existing batch queue
(`more_results`): for `SQL_PAS_BATCH`/`SQL_PARC_BATCH`, the sidecar enqueues
one batch item per set after the first (a result set, a row count, or an
error) in set order; the top-level `OperationResponse` carries the first item;
`more_results` steps through the rest; `fetch` pages within a result set. The host's
`SQLMoreResults`/`SQLRowCount` wire behavior is unchanged; the host tracks the
set index for `SQL_DIAG_ROW_NUMBER` and the status array. An error batch item
is an `OperationResponse` with `success = false`, `status = ERROR`, and the
set's `sql_state`/`error_message`/`diagnostics`; the host's `SQLMoreResults`
maps it through the reply (`SQL_ERROR` with the set's diagnostic and
`SQL_DIAG_ROW_NUMBER` set to the set's original set number), and a subsequent
`SQLMoreResults` continues to the next item if the sidecar enqueued one (the
sidecar decides whether processing stopped). The exact return code is pinned in
the Slice 0 spec.

`SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS` and `SQL_PARAM_ARRAY_SELECTS` are
host-local, connection-scoped values gated on the sidecar's
`supports_parameter_arrays`: `SQL_PARC_BATCH` (1) and `SQL_PAS_BATCH` (1) when
the bit is set; the current default 0 otherwise. The host reports the batch
mode because the sidecar returns per-set results and row counts.

### 4. Status array, processed count, and per-row diagnostics

The status array (`SQL_ATTR_PARAM_STATUS_PTR` / IPD `SQL_DESC_ARRAY_STATUS_PTR`)
is written host-side from `parameter_rows` and the operation array. Values:
`SQL_PARAM_SUCCESS` (0), `SQL_PARAM_SUCCESS_WITH_INFO` (1), `SQL_PARAM_ERROR`
(2), `SQL_PARAM_UNUSED` (3), `SQL_PARAM_DIAG_UNAVAILABLE` (4). A null pointer
writes nothing. Ignored sets get `SQL_PARAM_UNUSED`; a set with a warning gets
`SQL_PARAM_SUCCESS_WITH_INFO`; a failed set gets `SQL_PARAM_ERROR`; a set the
sidecar did not report because processing stopped before it gets
`SQL_PARAM_UNUSED` (the reference's "SQL_PARAM_UNUSED is entered when a
parameter has not been used because an error occurred in an earlier parameter
that forced SQLExecute or SQLExecDirect to abort").

The processed count (`SQL_ATTR_PARAMS_PROCESSED_PTR` / IPD
`SQL_DESC_ROWS_PROCESSED_PTR`) is written host-side: the number of sets
processed including error sets on `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`; 0 on
`SQL_NO_DATA`; the error set's original set number on a partial array
(`SQL_ERROR` after processing stopped); the set number needing data on
`SQL_NEED_DATA`; 0 on a pre-execution error with no row (`07002`, `HY000`); and
the failing set's original set number on a host-side conversion error in a
set. The reference says the buffer contents are undefined unless the call
returns `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO` (and `SQL_NO_DATA` sets 0);
the 0 on a pre-execution error is a host choice within that "undefined". A
null pointer writes nothing.

Per-row diagnostics: the host posts the reply's per-row diagnostics with
`SQL_DIAG_ROW_NUMBER` set to the original set number (the parameter set
number) and `SQL_DIAG_COLUMN_NUMBER` set to the parameter number in the set of
parameters when determinable, else `SQL_COLUMN_NUMBER_UNKNOWN`;
`SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` mean not associated (the
`SQLGetDiagField` definitions). The host caps retained records at
`MAX_RECORDS = 16` (the existing rule). The top-level diagnostic is posted for
a statement-level error. `Diagnostic` already carries `row_number = 4` and
`column_number = 5` (`proto/diagnostic.proto`).

Output parameters: the host writes each set's `output_parameters` back into
the bound buffers at that set's address (row-wise/column-wise plus offset),
with the existing SQL→C matrix; a null or absent value sets `SQL_NULL_DATA`.
The output-capability check (`supports_output_parameters`) is unchanged and
applies per set.

### 5. `07002` and `HY000` rules for a partial array

- **`07002` (COUNT field incorrect).** The sidecar checks the number of
  parameter numbers (records with `value` or `values`) against the `?` marker
  count before executing any set; a mismatch is `07002` with no
  `parameter_rows` (no set executed). The host writes no status entries and
  sets the processed count to 0. This is the existing single-row rule extended
  to the array: the count is per parameter number, not per set.
- **`HY000` (malformed request).** The sidecar rejects with `HY000` before
  executing any set when a `Parameter` carries both `value` and `values`;
  `values` is present on a sidecar that did not advertise
  `supports_parameter_arrays`; `values` lists have differing lengths across
  parameter numbers (a ragged array); `values` is present on an output-only
  parameter; a `values` list is empty; or the request's total parameter bytes
  exceed the message bound (the host rejects this before enqueue). The host
  writes no status entries and sets the processed count to 0.
- **`HY000` (malformed reply).** The host treats a reply as malformed
  (`HY000`, statement state unchanged) when `parameter_rows` is present on a
  non-array execute; a `row_number` is 0 or out of range; a `row_number` is
  duplicated; a `status` is outside the defined set; the list is longer than
  the number of sets sent; or the top-level reply claims success (`success =
  true`, `status = SUCCESS`/`SUCCESS_WITH_INFO`) while the list is shorter
  than the number of sets sent. A non-empty short `parameter_rows` list on a
  top-level error (`success = false`, `status = ERROR`) is a valid partial
  array: the host writes the statuses for the reported sets and sets the
  processed count to the error set's original set number (the last reported
  set's original set number). An empty `parameter_rows` with a top-level
  `07002`/`HY000` is a pre-execution error (no set executed, processed count 0,
  no status entries). A reply-size partial array (the sidecar stopped before
  the set whose record would exceed `MAX_MESSAGE_SIZE`, top-level `HY000`) is
  handled like the partial array: the host writes the statuses and processed
  count for the reported sets and `SQL_PARAM_UNUSED` for the unreported sets.
- **Partial array.** A partial array is the reference's "processing stopped at
  an error set" case: the reply carries the sets processed so far (including
  the error set), the top-level error, and the host writes the status array
  for those sets and the processed count to the error set's original set
  number. The host writes `SQL_PARAM_UNUSED` for the unprocessed sets (the
  reference's `SQL_PARAM_UNUSED` rule).
- **Pre-validation.** A host-side conversion error in set k is `SQL_ERROR`
  with the conversion SQLSTATE and `SQL_DIAG_ROW_NUMBER` = k, no request, and
  the processed count k; the status array is not written (no set executed).
- **All-ignored.** No request, `SQL_SUCCESS`, processed count 0, every set
  `SQL_PARAM_UNUSED`.

### 6. Host/sidecar split

The host owns: the six attributes and the APD/IPD header fields (including the
`rows_processed_width` tag); the operation array; the bind offset and
row-wise/column-wise addressing; per-set C→SQL conversion and validation; the
parameter budget; the status array; the processed count; per-row diagnostics;
output-parameter write-back; data-at-execution (Slice 3); `SQLGetInfo`
`SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS`; and the capability
gate.

The sidecar owns: executing the proceeded sets in order; the `07002` count
check; the `HY000` request validation; per-set outcomes (status, SQLSTATE,
message, diagnostics, output parameters, result set/page); the
stop-at-first-error default; the batch queue for per-set results (at most one
queued item per set after the first, capped at 65,535 sets); the reply-size
bound (16 diagnostics per row, stop before the set whose record would exceed
`MAX_MESSAGE_SIZE`); and the `HelloResponse.supports_parameter_arrays`
advertisement.

The host never sends `values` without the sidecar's bit; a sidecar that
receives `values` without the host's request bit rejects with `HY000`.

### 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar.** `handlers/attributes.rs` keeps the six ids in the
  forwarded `HYC00` group (an old host still sees `HYC00`; the new host never
  forwards them); `handlers/statement.rs` handles `Parameter.values` (per-set
  substitution and execution, `parameter_rows`, the `07002`/`HY000` rules);
  `HelloResponse` advertises `supports_parameter_arrays = 22`; `HelloRequest`
  accepts the bit; `OperationResponse` literals gain
  `parameter_rows: Vec::new()`; `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`
  withholds the response bit (the `MOCK_SIDECAR_WITHHOLD_CANCEL` pattern at
  `test-harness/src/bin/mock_sidecar/mod.rs:3668`);
  `test-harness/tests/statement_attributes.rs` updates the array-size tests
  (with the capability: an array executes; without: `HYC00` at set time for
  `SQL_ATTR_PARAMSET_SIZE` above one and at execute for a descriptor-set
  `SQL_DESC_ARRAY_SIZE` above one with a bound parameter;
  `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` with no bound parameter succeeds
  host-side); `test-harness/src/bin/mock_sidecar/mod.rs` constants.
- **Server crate.** `authorization.rs` is unchanged (the same `execute`/
  `exec_direct` entries); the `Capabilities`/hello mapping (ADR 0023) gains
  `supports_parameter_arrays` if the server crate maps hello bits; `tests.rs`
  exhaustive `HelloResponse`/`OperationResponse` literals gain the new fields;
  the router passes the extended `Parameter`/`OperationResponse` through
  unchanged; `crates/flex-odbc-proto/build.rs` needs no classification change
  (`hello` is exempt; `Parameter`/`OperationResponse` are additive and pass
  the schema-compat guard).
- **Samples.** Java (`WireBackend.java`, `AttributePolicyTest.java`) keeps the
  six ids in the forwarded `HYC00` group, handles `Parameter.values` in
  `ParameterSubstitution`, advertises `supports_parameter_arrays = 22`, and
  updates `AttributePolicyTest`. The Rust sample's `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`) gains
  `supports_parameter_arrays: false` and its `OperationResponse` literals
  (`response_factory.rs:55,72,88`) gain `parameter_rows: Vec::new()`; its
  `csv_backend.rs` returns `HYC00` for every statement attribute (unchanged).
  The C# sample uses object initializers for `HelloResponse`
  (`samples/csharp-sample/src/View/ResponseFactory.cs:178-206`) and
  `OperationResponse` (`ResponseFactory.cs:36`), so no exhaustive literal
  update is required (the new fields default to absent/false); its
  `CsvBackend.cs` returns `HYC00` for every statement attribute (unchanged).
  The reduced CSV starters keep the bit false; the host keeps the `HYC00` gate
  against them, and their attribute policy tests are unaffected because the
  host no longer forwards the six ids. The Java sample implements the value
  list and advertises the bit; the mock implements it and advertises the bit.
- **Host capability plumbing and exhaustive literals.** `sdk/src/sidecar.rs`
  (`SidecarCapabilities`, `From<&HelloResponse>`, the `HelloRequest` literal at
  `:781-795`) gains `supports_parameter_arrays`. The exhaustive Rust literals
  that need the new fields: `crates/flex-odbc-proto/tests/wire.rs:119,143,149,335,593,667,879`;
  `sdk/src/sidecar.rs:781-795,1234`; `sdk/src/ipc/grpc.rs:1361`;
  `sdk/src/odbc/connect.rs:845`; `sdk/src/odbc/auth/material.rs:968,1648`;
  `sdk/src/odbc/ffi/cancel.rs:453`; `sdk/src/odbc/ffi/env.rs:594,651,846`;
  `sdk/src/odbc/ffi/statement/mod.rs:1821`;
  `sdk/src/setup_engine/enumerate.rs:144`;
  `test-harness/src/grpc_conformance.rs:616,675`;
  `tools/perf/src/mock/server.rs:343`;
  `samples/rust-sample/src/view/response_factory.rs:55,72,88,218`;
  `sdk/src/odbc/convert/parameter/mod.rs:727`;
  `test-harness/src/bin/mock_sidecar/mod.rs:3331,3398,3419,3661,5866`;
  `crates/flex-odbc-server/src/tests.rs:169,272`.
- **New host constants (Slice 1).** `SQL_PARAM_SUCCESS` (0),
  `SQL_PARAM_SUCCESS_WITH_INFO` (1), `SQL_PARAM_ERROR` (2),
  `SQL_PARAM_UNUSED` (3), `SQL_PARAM_DIAG_UNAVAILABLE` (4),
  `SQL_PARAM_PROCEED` (0), `SQL_PARAM_IGNORE` (1),
  `SQL_PARAM_BIND_BY_COLUMN` (0), `SQL_PARC_BATCH` (1),
  `SQL_PARC_NO_BATCH` (2), `SQL_PAS_BATCH` (1), `SQL_PAS_NO_BATCH` (2),
  `SQL_PAS_NO_SELECT` (3) in `sdk/src/odbc/mod.rs` (the `SQL_ROW_*` constants
  already exist at `:351-357`).
- **Docs.** `docs/developer/sidecar-guide.md` §5–§6 (wire contract),
  `docs/developer/conformance-matrix.md` (parameter-array rows),
  `docs/compliance/agreed-findings.md` C4-19 (addressed),
  `docs/test-specs/phase-3/sql-bind-parameter.md` (Slice 0 contract),
  `docs/test-specs/phase-10/type-binding-conformance.md` Part 4 4.7–4.10
  (gate disposition revised by the implementation task's Slice 0 fixture
  commit), `docs/test-specs/phase-5/sql-array-binding.md` (deferred list
  updated). The deferred entry
  `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a` is closed by lane
  2's `close-deferred-entries-lane1` after this ADR lands; this task does not
  edit `docs/deferred/open.md` or `docs/deferred/archive/2026-12.md`.

### 8. Staged implementation slices

- **Slice 0 (spec fixture, the `parameter-arrays` task's fixture commit).**
  Revise `docs/test-specs/phase-3/sql-bind-parameter.md` (and the phase-10
  Part 4 4.7–4.10 gate disposition) to pin the contract: the host-owned
  attributes, the capability bit, the wire shape, the status/processed/
  operation arrays, the `07002`/`HY000` rules, the per-row diagnostics, the
  `SQLGetInfo` values, and the mock/sample behavior. This ADR task does not
  edit the spec (touches `docs/adr/` only).
- **Slice 1 (host-owned attributes + capability + wire + mock/samples/
  server-crate + tests).** Move the six `SQL_ATTR_PARAM*` attributes to
  host-owned APD/IPD header state (including the `rows_processed_width` tag
  and the `SQLGetStmtAttr` widths); add the new constants; add the two
  capability bits, `Parameter.values`, `OperationResponse.parameter_rows`, and
  `ParameterRowResult` in `proto/driver.proto`; update `sdk/src/sidecar.rs`
  capability plumbing and the exhaustive literals listed in §7; update the
  mock (including `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`), Java sample,
  C#/Rust sample literals, server-crate literals, and the attribute tests; the
  host sends `values` and handles the reply when the sidecar advertises the
  bit, and keeps the `HYC00` gate otherwise. The Slice 1 tests cover the
  operation-array ignore/proceed values and the `SQL_ROW_NOROW`/unrecognized
  fallback. Data-at-execution arrays and output-capable arrays are gated with
  `HYC00` before any request until Slice 3 (the host checks
  `data_at_execution`/`has_output` with an array size above one). This is the
  core implementation.
- **Slice 2 (per-set results and row counts).** `SQL_PAS_BATCH`/
  `SQL_PARC_BATCH` per-set results and row counts through the batch queue
  (`more_results`), `SQLRowCount` per set, `SQLMoreResults` stepping,
  `SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values.
- **Slice 3 (output parameters and data-at-execution).** Per-set
  output-parameter write-back; data-at-execution with arrays (`SQL_NEED_DATA`
  processed pointer, `SQLParamData` scalar token, per-set assembly).
- **Slice 4 (docs).** Update `docs/developer/sidecar-guide.md`,
  `docs/developer/conformance-matrix.md`, `docs/compliance/agreed-findings.md`
  C4-19, and the deferred closure (lane 2's `close-deferred-entries-lane1`).

### 9. Dual path and removal

The capability-gated array path is a dual path: the host keeps the single-row
`value` path and the `HYC00` gate for a sidecar without
`supports_parameter_arrays`, and the array path for a sidecar with it. When
every supported sidecar (the mock, the Java sample, the server crate, and the
documented starter contract) advertises `supports_parameter_arrays`, remove the
capability gate and the `HYC00` path, reserve `HelloRequest` field 16 and
`HelloResponse` field 22 (never reuse; ADR 0017 precedent), and keep
`Parameter.values`/`OperationResponse.parameter_rows` as the only array shape
(the single-row `value` stays for set size 1). The owner decides the removal
timing; the removal is a separate task after the sidecars advertise the bit.

Compatibility and rollback: the wire change is additive and the capability bit
gates the new path; the host and the sidecars are versioned together in this
repository. An old host against an updated sidecar still sees `HYC00` for the
six forwarded attributes because the sidecar keeps the group; an updated host
against an old sidecar sees `HYC00` at set time for `SQL_ATTR_PARAMSET_SIZE`
above one and at execute for a descriptor-set array size above one with a
bound parameter. The rollback order is host first, sidecars after: revert the
host to the single-row path, then the sidecars.

## Consequences

- **Positive.** Parameter arrays become supported with an additive wire change
  and no `PROTOCOL_VERSION` bump; the forwarded-policy gap is fixed because
  the six attributes join the host-owned APD/IPD header state; the host owns
  the APD/IPD headers consistently with the ARD row attributes; the mock and
  Java sample exercise the path; the server crate and the C#/Rust samples need
  only literal updates.
- **Negative.** The host's execute path grows (array addressing, per-set
  conversion, status/processed writes, per-row diagnostics); the mock and Java
  sample grow per-set execution; the phase-10 Part 4 gate tests change; the
  `SQL_ATTR_PARAM*` attributes move from forwarded to host-owned, so the
  mock/sample forwarded-policy tests change; the `SQL_DESC_ROWS_PROCESSED_PTR`
  width differs between the IPD (`SQLUINTEGER`) and the statement attribute
  (`SQLULEN`), which the host handles with a width tag.
- **Risks.** The 64 MiB message bound for large arrays (the host checks the
  running encoded size per set and aborts with `HY090` before materializing
  the full list; the final encoded-length check is `HY000`); the per-set
  result batch queue memory on the sidecar (bounded by one item per set, at
  most 65,535 sets, and the existing page/row limits); the sidecar's
  reply-size bound returns a partial array with top-level `HY000`; the
  `SQL_NEED_DATA` array path is deferred to Slice 3.

## Alternatives considered

- **A new `ParameterSet` message with `repeated Parameter` per row.** It
  duplicates `number`, `sql_type`, and `input_output_type` per row and makes
  the wire larger; the value-list-per-parameter shape matches the deferred
  entry and the APD's column-wise/row-wise layout.
- **A new `ExecuteArrayRequest` envelope entry.** Unnecessary:
  `ExecuteRequest`/`ExecDirectRequest` already carry `repeated Parameter`, and
  the extended `Parameter` is additive.
- **A `PROTOCOL_VERSION` bump.** Forbidden by the additive-evolution rule (ADR
  0007); the capability bit gates the new field.
- **Sidecar-owned parameter-array attributes.** The sidecar has no APD/IPD and
  cannot read the application's arrays; the host must own them. Keeping the
  six attributes forwarded would also leave the forwarded-policy gap
  (`SQL_ATTR_PARAMSET_SIZE` with no bound parameter) in place.
- **Accept only `SQL_PARAM_PROCEED`/`SQL_PARAM_IGNORE` in the operation
  array.** Rejected: the `SQLBindParameter` "Ignoring a Set of Parameters"
  section defines the row-status mapping; the `SQL_ROW_DELETED`/
  `SQL_PARAM_IGNORE` and `SQL_ROW_SUCCESS`/`SQL_PARAM_PROCEED` numeric
  collisions are harmless because both values in each pair mean the same
  thing.
- **Host-side execution of the sets (N single-row requests).** It would break
  the single-request atomicity, the per-set status/diagnostics, and the batch
  result semantics; the sidecar executes the sets in one request.
- **`SQL_PAS_NO_BATCH`/`SQL_PARC_NO_BATCH` as the default.** The reference's
  batch mode gives per-set results and row counts, which is what the status
  array and `SQLMoreResults` need; the ADR picks batch mode.
- **Reusing `OperationResponse` per row (`repeated OperationResponse
  parameter_results`).** Heavier and nests the full reply; `ParameterRowResult`
  carries only the per-set status/diagnostics/output parameters, and the
  per-set result sets/row counts ride the existing batch queue.
- **Sending all sets including ignored rows with a sentinel.** The operation
  array is host-owned; filtering host-side keeps the wire dense and the
  sidecar free of APD state.

## Follow-ups

- The `parameter-arrays` implementation task (depends on this ADR) implements
  the slices in §8.
- The phase-3 spec revision (Slice 0) and the phase-10 Part 4 gate disposition
  update.
- The deferred entry closure (`close-deferred-entries-lane1`).
- The `SQL_NEED_DATA` array path and per-set output parameters if not in the
  first implementation slice.
- The `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values and the
  `SQLGetInfo` tests.
- The dual-path removal (owner decides the timing; after every supported
  sidecar advertises `supports_parameter_arrays`).
- The `SQL_ATTR_PARAMSET_SIZE` set-time `HYC00` probe test and the
  `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` test.
