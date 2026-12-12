# Power BI Import trace — simulator specification

The first captured real-application trace: Power BI Desktop's Import-mode load
of `customers` and `orders` through the Windows ODBC Driver Manager
(`odbc32.dll`). The raw 11.5 MB `%TEMP%\SQL.LOG` is not checked in;
`tools/client-simulator` extracts a compact fixture from it.

## Artifacts

- Fixture: `test-data/power-bi/import/power-bi-import.json` (schema version 1).
- Extractor/replay: `tools/client-simulator` (`extract` and `replay`).
- Capture tool: the Windows ODBC Data Source Administrator trace, driven by
  Power BI Desktop and the SQL Server ODBC driver (`SQLSRV32.DLL`, 10.00.26100,
  SQL Server 16.00.4245).

Regenerate the fixture with:

```powershell
cargo run -p client-simulator -- extract `
    --trace "$env:TEMP\SQL.LOG" `
    --out test-data\power-bi\import\power-bi-import.json
```

The extractor auto-selects the last two sessions that execute a table SELECT.
For this capture they are:

| Session | Process / thread | Query |
|---|---|---|
| `orders` | `Microsoft.Mashu` / `7250-48a4` | `orders` (7 columns) |
| `customers` | `Microsoft.Mashu` / `18f4-66cc` | `customers` (7 columns) |

## Captured sequence

The two data sessions run concurrently in separate threads but share the
process, so the trace interleaves their lines. Each session is one environment,
one connection, and one statement:

1. `SQLAllocHandle(SQL_HANDLE_ENV)`.
2. `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3)`.
3. `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING = SQL_CP_ONE_PER_HENV)`.
4. `SQLAllocHandle(SQL_HANDLE_DBC)` (the customers thread's line is lost in the
   trace; the extractor synthesizes it from the later handle use).
5. `SQLSetConnectAttrW(SQL_ATTR_LOGIN_TIMEOUT = 15)`.
6. `SQLDriverConnectW` with a masked connection string.
7. `SQLGetInfoW` for `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DBMS_NAME`,
   `SQL_DBMS_VER`, and `SQL_DRIVER_ODBC_VER` (repeated after the statement
   allocation and after `SQLGetFunctions`).
8. `SQLAllocHandle(SQL_HANDLE_STMT)`.
9. `SQLExecDirectW` with Power BI's quoted, three-part SQL.
10. `SQLNumResultCols` (7).
11. 45 `SQLColAttributeW` probes per connection
    (`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_UNSIGNED`, `SQL_DESC_NAME`,
    `SQL_DESC_TYPE_NAME`, `SQL_DESC_LENGTH`, `SQL_DESC_NULLABLE`,
    `SQL_DESC_SCALE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_NUM_PREC_RADIX`).
12. `SQLGetFunctions(1021)`.
13. `SQLSetStmtAttrW(SQL_ATTR_ROWS_FETCHED_PTR, NULL)`.
14. `SQLFetch` + seven unbound `SQLGetData` calls per row; the C targets are
    `SQL_C_SLONG`, `SQL_C_WCHAR`, `SQL_C_TYPE_TIMESTAMP`, `SQL_C_DOUBLE`, and
    `SQL_C_BIT`, with 2048-byte buffers and an `SQLLEN` indicator
    (`-1` for NULL). End of result set is `SQL_NO_DATA`.
15. `SQLMoreResults` → `SQL_NO_DATA`.
16. `SQLFreeHandle(SQL_HANDLE_STMT)`, `SQLDisconnect`,
    `SQLFreeHandle(SQL_HANDLE_DBC)`; the environment is freed at teardown.

The trace is lossy: `ENTER`/`EXIT` lines and whole calls can be missing (the
customers DBC allocation is completely absent). The extractor pairs calls per
thread in file order (the process prefix can be truncated), synthesizes
unpaired calls, and rejects nothing
that can still be replayed. A synthesized step is marked `"synthesized": true`;
a call with a missing `EXIT` has no captured return.

## Power BI is Unicode-first

Every character-bearing call in the capture is the wide form:
`SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, `SQLGetInfoW`,
`SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and the catalog probes
(`SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`). The
application never calls the ANSI exports; a DM that thunks would still hand the
driver wide calls.

flex-odbc had no wide entrypoints when this trace was captured (Phase 5). The
simulator therefore:

- normalizes a wide call to its ANSI export when the call is marked `direct`
  in the checked-in export list (`SQLDriverConnectW`, `SQLExecDirectW`,
  `SQLColAttributeW`, and `SQLGetInfoW`), decodes the captured UTF-16 text, and
  notes the thunk;
- reports a call in the checked-in export list that is not marked `direct` as
  PENDING because direct replay does not dispatch it (`SQLSetConnectAttrW`,
  `SQLSetStmtAttrW`, `SQLGetDiagRecW`, and the catalog functions);
- reports a wide call whose W form is absent from the checked-in export list
  but whose ANSI base is exported as a missing W entrypoint.

`SQLGetData` is not a wide entrypoint, but the fixture uses `SQL_C_WCHAR` as a
C target. The ANSI `SQLGetData` supports it; the simulator decodes the UTF-16
result buffer and records the byte indicator.

## Missing surface observed in the trace

Direct replay does not implement these functions, so they are PENDING, not
failures:

- `SQLGetFunctions` — now dispatched; its two calls PASS.
- `SQLSetConnectAttrW` / `SQLSetStmtAttrW` (exported, but direct replay does not
  dispatch the wide forms).
- `SQLMoreResults` — now dispatched; its two captured calls PASS (the fixture
  predates the dispatch marker and keeps the recorded missing entry).
- Catalog probes: `SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`,
  `SQLForeignKeysW`, `SQLGetTypeInfo` (the catalog calls are on Power BI's
  metadata threads, not the two data sessions, so they appear in the fixture's
  `knownMissingFunctions`, not as steps).
- `SQLGetDiagRecW` is exported but direct replay does not dispatch it.
  `SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, and `SQLGetInfoW`
  are normalized to ANSI and replayed.

The catalog calls are in the raw trace — `SQLTablesW` 6, `SQLColumnsW` 5,
`SQLPrimaryKeysW` 4, `SQLForeignKeysW` 7, `SQLGetTypeInfo` 3 occurrences — but
`extract` selects only the last two threads that execute a table SELECT
(`Trace::select_sessions`, the `--sessions last-table-selects` heuristic),
which are the data threads, so the metadata
threads never become sessions. `SQLGetTypeInfo` and `SQLGetDiagRecW` appear
without a surrounding session (3 and 6 calls), so they could not be replayed
even if their threads were selected. Extracting the catalog threads is a
bounded follow-up, not part of this fixture.

`SQLGetInfoW`, `SQLGetFunctions`, and `SQLMoreResults` were in this set when the
trace was captured; all three are now dispatched, so their calls PASS. The
checked-in fixture is frozen and still records the extraction-time set.

The fixture's `knownMissingFunctions` records the functions direct replay did
not dispatch when it was extracted: `SQLColumnsW`, `SQLForeignKeysW`,
`SQLGetDiagRecW`, `SQLGetTypeInfo`, `SQLMoreResults`, `SQLPrimaryKeysW`,
`SQLSetConnectAttrW`, `SQLSetStmtAttrW`, `SQLTablesW`.

## SQL mapping

The sample catalogs do not accept Power BI's quoted, three-part SQL. The
fixture keeps both forms:

- `args.sql`: the captured statement, for the report and DM mode.
- `args.sampleSql`: the sample-catalog query direct replay executes.

| Table | `sampleSql` |
|---|---|
| `orders` | `select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id` |
| `customers` | `select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id` |

The samples and the mock sidecar already answer both queries; no sample catalog
change is part of this work.

## Replay result

Direct replay of the checked-in fixture against the Rust sample or the mock
sidecar reports:

- 222 PASS, of which 53 are **unasserted**: the captured
  alloc/env/connect/exec/num-cols/col-attribute/get-info/fetch/get-data/free/
  disconnect sequence, including the `SQL_C_WCHAR` reads. The unasserted calls
  lost their `ENTER`/`EXIT` record in the interleaved trace (for example 12 of
  45 `SQLColAttributeW` per connection, 11/8 `SQLGetData`, 2/1 `SQLFetch`, and
  2 `SQLGetInfoW`; the rest are the orders connect, two `SQLSetEnvAttr` calls,
  the synthesized customers DBC allocation, and the customers
  `SQLNumResultCols`). They execute but are not compared. The summary prints
  `PASS 222 (53 unasserted: captured EXIT lost)`.
- 0 DIFF and 0 FAIL.
- 6 PENDING, as of 2026-12-12: 2 `SQLSetConnectAttrW`, 2 `SQLSetStmtAttrW`,
  and 2 `SQLSetEnvAttr` (only the `SQL_ATTR_CONNECTION_POOLING` step, which the
  DM screens). The 14 `SQLGetInfoW` calls moved from PENDING to PASS when
  Phase 4 added `SQLGetInfo`; `SQLGetFunctions` (2),
  `SQLMoreResults` (2), and the `SQL_ATTR_LOGIN_TIMEOUT`
  `SQLSetConnectAttrW` calls also now PASS.

`--check-data` also passes: the captured row values are the sample fixture
values. The comparison remains opt-in.

## DM decision

Implementing any wide entrypoint, `SQLGetFunctions`, the attribute calls,
`SQLMoreResults`, or the catalog functions is Phase 4/5 work; Phase 4 has since
added the ANSI `SQLGetInfo`. This fixture is evidence, not a driver change. The DM tier can consume the same
fixture later with `--dm --dsn <name>`; until Phase 4/5 land, that run is
diagnostic and skips when the DSN is not registered.
