# Power BI DirectQuery trace — simulator specification

The second captured real-application trace: Power BI Desktop's **DirectQuery**
session against the SQL Server ODBC driver. The raw 7.2 MB
`SQL.LOG` (`target\power-bi-only-20261211-224348.log`) is not checked in;
`tools/client-simulator` extracts a compact fixture from it.

Unlike the Import capture, DirectQuery sends parameterized analytics SQL:
`count(?)`, `count(distinct(...))`, `CASE`, `{ fn convert(...) }`, a
`left outer join` with `GROUP BY`, plain `GROUP BY`, and two filtered variants
of the join. It binds SLONG, DOUBLE, and TIMESTAMP parameters and calls
`SQLMoreResults` after every statement.

## Artifacts

- Fixture: `test-data/power-bi/direct-query/power-bi-directquery.json`
  (schema version 1).
- Mock model: `test-data/power-bi/direct-query/direct-query-cases.json`
  (schema version 1), compiled into the mock sidecar with `include_str!`.
- Scenario registry: `test-data/power-bi/scenarios.json` entry
  `power-bi-direct-query`.
- Extractor/replay: `tools/client-simulator` (`extract` and `replay`).
- Spec: this document.

Regenerate the fixture with:

```powershell
cargo run -p client-simulator -- extract `
    --trace target\power-bi-only-20261211-224348.log `
    --sessions last-table-selects --mode direct-query `
    --out test-data\power-bi\direct-query\power-bi-directquery.json
```

The capture used the SQL Server ODBC driver (`msodbcsql18.dll`, 18.07.0001,
SQL Server 16.00.4245). Extract the DirectQuery flow the same way as Import:
enable 64-bit ODBC tracing, clear `%TEMP%\SQL.LOG`, run the dashboard's
DirectQuery visual load, disable tracing, and keep the raw trace local.

## Selected sessions

`--sessions last-table-selects` selects the last two sessions that execute a
table SELECT. For this capture they are the two analytics threads:

| Session | Process / thread | Steps | Query statements |
|---|---|---|---|
| `7980-398c` | `Microsoft.Mashu` / `7980-398c` | 47 | 1 |
| `25e0-7db0` | `Microsoft.Mashu` / `25e0-7db0` | 351 | 8 |

The session name is the thread id because no statement matches the simple
import mapping (see below). Both sessions allocate their own environment. The
second thread connects, runs the first statement, disconnects, frees the DBC,
then allocates a second DBC and connection for the remaining seven statements.
Each statement is a fresh `SQLAllocHandle(SQL_HANDLE_STMT)` /
`SQLFreeHandle(SQL_HANDLE_STMT)` pair.

The preview/catalog threads (`68dc-3d10`, `1d78-701c`, `be4-1f34`) are out of
scope for this pass, as in the Import fixture.

## Captured sequence

Both sessions: `SQLAllocHandle(ENV)`, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)`,
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)`, `SQLAllocHandle(DBC)`, one or two
`SQLDriverConnectW`, `SQLGetInfoW` probes, `SQLGetFunctions`, and
`SQLSetConnectAttrW`. Per statement: `SQLAllocHandle(STMT)`, zero or more
`SQLBindParameter`, `SQLExecDirectW`, `SQLNumResultCols`, 14-15
`SQLColAttributeW` probes (including `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_NAME`,
`SQL_DESC_NULLABLE`, `SQL_DESC_TYPE_NAME`, `SQL_DESC_LENGTH`,
`SQL_DESC_SCALE`, `SQL_DESC_NUM_PREC_RADIX`, and `SQL_DESC_OCTET_LENGTH`),
`SQLSetStmtAttrW(SQL_ATTR_ROWS_FETCHED_PTR)`, `SQLFetch` + unbound
`SQLGetData` per row, `SQLFetch` → `SQL_NO_DATA`, `SQLMoreResults` →
`SQL_NO_DATA`, and `SQLFreeHandle(STMT)`.

Call counts: 9 `SQLExecDirectW`, 10 `SQLBindParameter`, 41 `SQLFetch`, 64
`SQLGetData`, 141 `SQLColAttributeW`, 61 `SQLGetInfoW`, 10 `SQLGetFunctions`,
9 `SQLSetStmtAttrW`, 3 `SQLSetConnectAttrW`, 4 `SQLSetEnvAttr`.

## Query model

Ten binds, in order: three `SQL_C_SLONG`/`SQL_INTEGER` for the two `count(?)`
statements; one `SQL_C_SLONG` for `count(?)` in the `created_at` group; one
`SQL_C_TYPE_TIMESTAMP`/`SQL_TYPE_TIMESTAMP` for `created_at >= ?`; and one
timestamp plus one `SQL_C_DOUBLE`/`SQL_FLOAT` for the rating-filtered join.

The trace prints the value pointer, not the bound value, so the fixture carries
synthesized values (`0`, `0.0`, `2023-01-01T00:00:00`) and the mock model
reproduces the **captured row counts**, not a re-evaluation of the SQL under
those values. Rows and metadata:

| Model name | Statement | Columns (C targets) | Rows |
|---|---|---|---|
| `count-case-customers` | `count(?)` + `convert(count(distinct(...)))` + `CASE` from `customers` | C1 INTEGER (`SLONG`), C2 FLOAT (`DOUBLE`) | 1 |
| `count-case-orders` | same shape from `orders` | C1 INTEGER (`SLONG`), C2 FLOAT (`DOUBLE`) | 1 |
| `country-group` | `select top 501 "country" ... group by "country" order by "country"` | country VARCHAR (`WCHAR`) | 4 |
| `join-quantity` | `left outer join` + `sum(convert(quantity, SQL_FLOAT)) as C1` | country (`WCHAR`), C1 FLOAT (`DOUBLE`) | 4 |
| `join-revenue-quantity` | `left outer join` + `sum(revenue) as C1` + `sum(convert(quantity)) as C2` | country (`WCHAR`), C1 DECIMAL scale 2 (`WCHAR`), C2 FLOAT (`DOUBLE`) | 4 |
| `created-at-count` | `created_at, count(?) ... group by created_at` | created_at TIMESTAMP (`TIMESTAMP`), C1 INTEGER (`SLONG`) | 6 |
| `created-at-group` | `created_at ... group by created_at` | created_at TIMESTAMP (`TIMESTAMP`) | 6 |
| `join-revenue-quantity-created-at-filtered` | the join with `created_at >= ?` | as `join-revenue-quantity` | 4 |
| `join-revenue-quantity-rating-filtered` | the join with `created_at >= ? and rating >= ?` | as `join-revenue-quantity` | 2 |

The unfiltered join returns `CA 50.25`, `DE 300.00`, `FR 100.00`, `US 400.00`;
the `created_at`-filtered join returns the same countries with `US 200.00`; the
rating-filtered join returns `CA 50.25` and `FR 100.00`. Those text values are
what the trace's `SQLGetData` lines print and are mirrored exactly. Numeric
`SQLGetData` results are not printed by the DM trace, so the integer and double
cells carry the values the sample CSVs produce for the same aggregates
(quantity sums `CA 5`, `DE 10`, `FR 2`, `US 6`; counts `customers 6`,
`orders 7`, `distinct customer_id 5`).

`direct-query-cases.json` matches with lowercase `contains` fragments against
the mock's normalized SQL after parameter substitution; the entries are ordered
most-specific first (rating-filtered, `created_at`-filtered, then unfiltered),
and the first model whose fragments all match answers the query.

## No sample-SQL mapping

No DirectQuery statement is the exact simple import shape (`SELECT` of a
table's full column list from one three-part name), so the fixture carries no
`args.sampleSql` and direct replay sends the captured SQL unchanged. The mock
model — not the CSV sample catalog — answers it. `--check-data` is not used for
this scenario; the replay asserts return codes and the modeled column/row
shapes.

## Wide calls and PENDING

Every character-bearing call is the wide form. Direct replay normalizes
`SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, and `SQLGetInfoW` to
their ANSI exports and notes the thunk. `SQLSetConnectAttrW` and
`SQLSetStmtAttrW` are exported but not marked `direct`, and
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` is screened by the Driver Manager,
so those calls are PENDING:

- `SQLSetConnectAttrW` — 3 calls.
- `SQLSetStmtAttrW` — 9 calls.
- `SQLSetEnvAttr` — 2 calls (the pooling attribute only).

The fixture's `knownMissingFunctions` also records the catalog probes seen in
the raw trace (`SQLColumnsW`, `SQLForeignKeysW`, `SQLPrimaryKeysW`,
`SQLTablesW`, `SQLGetTypeInfo`, `SQLGetDiagRecW`); they are on the metadata
threads outside the selected sessions and are filtered through
`direct::supports_call`. Extracting the catalog threads remains the bounded
follow-up recorded in `docs/deferred.md`.

## Replay result

Direct replay of the checked-in fixture against the mock sidecar reports 384
PASS, 0 unasserted, 0 DIFF, 0 FAIL, and 14 PENDING (3 `SQLSetConnectAttrW`, 9
`SQLSetStmtAttrW`, 2 `SQLSetEnvAttr`). Every captured return was asserted;
unlike the Import trace, this capture lost no `ENTER`/`EXIT` records.
`tools/client-simulator/tests/replay_direct.rs` asserts these counts and the
PENDING function set.

## Deviations

- Bound parameter values are synthesized; the trace does not print the bytes
  behind the value pointer. The mock model reproduces the captured row counts
  and the captured text values rather than recomputing rows from the
  synthesized parameters.
- Numeric `SQLGetData` values are not captured (the DM trace prints only
  character buffers and fixed values as pointers), so integer and double cells
  use the values the sample CSVs produce for the same aggregates.
- The catalog/preview sessions are not extracted; their functions stay in
  `knownMissingFunctions`.
