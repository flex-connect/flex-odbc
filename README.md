# 🚀 Flex-ODBC: High-Performance Polyglot Driver Framework

**Flex-ODBC** is a modern, high-performance framework for building native ODBC drivers. By decoupling the platform ODBC API from your database logic, it lets you implement a fully functional driver in **C#, Java, or any language** without touching a single line of raw Win32/ODBC boilerplate.

The host layer is written in Rust: safe handle management, bounded frame parsing, and panic containment at the C ABI boundary.

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)
[![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](https://www.rust-lang.org/)
[![Status](https://img.shields.io/badge/Status-Development-orange.svg)]()

---

## ✨ Key Features

* **Contract-First Design:** Defined by the flat `proto/*.proto` set (`driver.proto` envelope plus domain files). All communication is typed and validated.
* **Polyglot Sidecar Support:** Write your data-fetching logic in the language of your choice (Rust, C#, Java, ...).
* **Result + Page Contract:** `Result`/`Column` messages carry column metadata and `Page`/`Row`/`Cell` messages carry bounded batches with explicit NULLs and typed values (integer, decimal, double, bit, text, timestamp, binary); `SQLExecDirect` returns the first page, `SQLFetch` advances a cursor over it, `SQLGetData` converts column values to character (`SQL_C_CHAR`/`SQL_C_WCHAR`), integer, float/double, bit, and date/time/timestamp C targets, `SQLNumResultCols` reports the host-local implementation-row-descriptor column count (0 for a successful non-query and before execute for a prepared statement, `HY010` before prepare/execute or after closing a directly executed cursor, and the prepared IRD is restored when an executed prepared statement's cursor closes), `SQLDescribeCol` reports one column's name, concise type, size, decimal digits, and nullability from the same descriptor (with `01004` truncation and `07009`/`07005`/`HY010` state errors), `SQLColAttribute` reports numeric and character descriptor fields (including the `SQL_COLUMN_*` aliases, `SQL_DESC_COUNT`, the derived `TYPE_NAME`/`DISPLAY_SIZE`/`OCTET_LENGTH` values, and `01004`/`07009`/`07005`/`HY091`/`HY090`/`HY010` errors), `SQLRowCount` reports the row count cached by the last successful execute (`0` for an empty initial result page and for a prepared non-query, `-1` for a non-empty result set or a directly executed non-query, and `HY010` before execute or after closing the cursor), `SQLBindCol` binds result columns to application buffers that `SQLFetch` writes with the same conversion matrix (including `SQL_NULL_DATA`, `22002` for NULL data without an indicator, and `01004` truncation; column-wise only), `SQLBindParameter` binds input parameters on the APD (host-local; `07009` for a parameter number below 1, `HY105`/`HY003`/`HY004`/`HY090`/`HY009`/`HY104` for invalid arguments, and `HYC00` for output/streamed parameters; a null value pointer with `SQL_NULL_DATA` binds a NULL parameter, and `SQL_RESET_PARAMS` clears the bindings; `SQLExecDirect`/`SQLExecute` snapshot the APD and send the typed values as `repeated Parameter`, so bound input executes end to end against the mock), `SQLNumParams` counts the `?` markers in the prepared text after a successful prepare (`HY010` otherwise; bindings do not change the count, and markers inside literals, delimited identifiers, and comments are not counted), and `SQLDescribeParam` sends its sidecar a `describe_param` request and reports the returned parameter's SQL type, size, decimal digits, and nullability (`07009` for a parameter below 1 or past the markers; the mock and the three CSV samples parse markers), `SQLFreeStmt` closes the cursor or drops the statement handle, and `SQLCloseCursor` closes an open cursor (`24000` when no cursor is open). `SQLPrepare` prepares a statement for later execution: it validates the text pointer and length, rejects a prepare over an open cursor with `24000`, sends the `prepare` request, and installs the IRD so the metadata functions report the prepared columns (a prepared non-query reports 0 columns while `SQLRowCount` and `SQLGetData` stay `HY010` and `SQLCloseCursor` stays `24000`); server-side validation is deferred to `SQLExecute`. `SQLExecute` re-runs the prepared query: it requires a successful prepare (`HY010` otherwise) and rejects an open cursor with `24000`, installs the same `Result`/first `Page` as a direct execute while keeping the prepared state, restores the prepared IRD when either close path returns the statement to the prepared state so it is re-executable, sends the current APD bindings with the request, and fixes the execute-time row count (`0` for a prepared non-query, `-1` for a non-empty result set, `0` for an empty initial page). `SQLGetInfo` reports the host driver identity (`SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DRIVER_ODBC_VER`), the single-activity limit (`SQL_MAX_CONCURRENT_ACTIVITIES`/`SQL_ACTIVE_STATEMENTS`), the `SQL_GETDATA_EXTENSIONS` bitmask, and the sidecar's `SQL_DBMS_NAME`/`SQL_DBMS_VER` (other information types are `HYC00`, and a disconnected connection is `08003`). `SQLGetFunctions` reports the driver's own supported surface from a host-local table: the DLL's exported entrypoints plus the Driver Manager's always-supported `SQLGetFunctions`, `SQLDataSources`, and `SQLDrivers`, as individual `SQL_TRUE`/`SQL_FALSE` answers, the 250-word `SQL_API_ODBC3_ALL_FUNCTIONS` bitmap, or the 100-element `SQL_API_ALL_FUNCTIONS` array (defined-but-unimplemented functions are `SQL_FALSE`; an undefined id is `HY095`, and a disconnected connection is `HY010`). `SQLGetTypeInfo` builds the host's basic-type catalog locally: the reference's 19 columns and the seven supported types (`SQL_WVARCHAR`, `SQL_BIT`, `SQL_DECIMAL`, `SQL_INTEGER`, `SQL_DOUBLE`, `SQL_VARCHAR`, `SQL_TYPE_TIMESTAMP`) in `DATA_TYPE` order, `SQL_ALL_TYPES` or one type code selecting the rows, a valid but unsupported type returning an empty result set, and an invalid type returning `HY004` (an open cursor is `24000`, and a successful call clears prepared state). `SQLTables` is sidecar-backed: the host forwards the four catalog/schema/table/table-type filters verbatim (a null pointer is unconstrained, a zero-length filter matches only the empty string, `%`/`_` are wildcards, and the table-type list may single-quote its comma-separated values) and installs the sidecar's five-column `TABLE_CAT`/`TABLE_SCHEM`/`TABLE_NAME`/`TABLE_TYPE`/`REMARKS` result as the statement's cursor, which `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read and `SQLFetch` pages with `fetch`; an open cursor is `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. `SQLColumns` is sidecar-backed: the host forwards the catalog/schema/table/column filters verbatim (the catalog and schema are literal values with a null pointer unconstrained, and the table and column names are patterns where `%`/`_` are wildcards and a zero-length pattern matches only the empty name) and installs the sidecar's eighteen reference columns (`TABLE_CAT` through `IS_NULLABLE`) as the statement's cursor with the same fetch/metadata/row-count paths; an open cursor is `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. `SQLStatistics` is sidecar-backed like `SQLPrimaryKeys`: the host forwards the catalog/schema/table filters and the `Unique`/`Reserved` options verbatim (all three names are literal values, `TableName` is required so a null pointer is `HY009`, and an empty string is the valid empty name) and installs the sidecar's thirteen reference columns (`TABLE_CAT` through `FILTER_CONDITION`) as the statement's cursor with the same fetch/metadata/row-count paths; an open cursor is `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a successful call clears prepared state, a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. `SQLProcedures` is sidecar-backed like `SQLStatistics`: the host forwards the catalog/schema/procedure filters verbatim (`CatalogName` is a literal value while `SchemaName`/`ProcName` are search patterns; all three may be null, `""` denotes procedures without a catalog or schema and matches only the empty procedure name, and the backend owns the literal/pattern semantics) and installs the sidecar's eight reference columns (`PROCEDURE_CAT` through `PROCEDURE_TYPE`) as the statement's cursor with the same fetch/metadata/row-count paths; an open cursor is `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a successful call clears prepared state, a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. `SQLProcedureColumns` is sidecar-backed like `SQLProcedures`: the host forwards the catalog/schema/procedure/column filters verbatim (`CatalogName` is a literal value while `SchemaName`/`ProcName`/`ColumnName` are search patterns; all four may be null, `""` denotes procedures without a catalog or schema and matches only the empty name, and the backend owns the literal/pattern semantics) and installs the sidecar's nineteen reference columns (`PROCEDURE_CAT` through `IS_NULLABLE`) as the statement's cursor with the same fetch/metadata/row-count paths; an open cursor is `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a successful call clears prepared state, a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. `SQLColumnPrivileges` is sidecar-backed like `SQLTablePrivileges`: `TableName` is required (a null pointer is `HY009`), the catalog/schema/table names are literal values while the column name is a search pattern (a null filter is unconstrained and `""` matches only the empty name), a negative filter length other than `SQL_NTS` is `HY090`, an open cursor is `24000`, a successful call clears prepared state, and the host installs the sidecar's eight reference columns (`TABLE_CAT` through `IS_GRANTABLE`, ordered by `TABLE_CAT`/`TABLE_SCHEM`/`TABLE_NAME`/`COLUMN_NAME`/`PRIVILEGE`) as the statement's cursor with the same fetch/metadata/row-count paths; a sidecar rejection is mapped from its reply, and a transport failure is `08S01`. Explicit connection-scoped descriptors can be allocated and freed with `SQLAllocHandle`/`SQLFreeHandle` (`SQL_HANDLE_DESC`); the descriptor field API (`SQLGetDescField`/`SQLGetDescFieldW`, `SQLSetDescField`/`SQLSetDescFieldW`, `SQLCopyDesc`, and the record forms `SQLGetDescRec`/`SQLSetDescRec`) is host-local. Row-wise binding, bind offsets, and array binding are implemented (`SQL_ATTR_ROW_BIND_TYPE`/`SQL_ATTR_ROW_BIND_OFFSET_PTR` store the ARD headers and `SQLFetch` applies the row-wise offset; `SQL_ATTR_ROW_ARRAY_SIZE` stores the ARD array size, `SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR` store the IRD output pointers, and `SQLFetch` writes a block rowset with per-row statuses, returning `SQL_SUCCESS` for a partial rowset and `SQL_NO_DATA` only when the next rowset starts past the end; `SQLGetData` is `HY109` while a block rowset is positioned because `SQL_GD_BLOCK` is not advertised).
* **Real CSV Backend and Query Tier:** the Rust, C#, and Java samples load `customers.csv`/`orders.csv` from `FLEX_ODBC_SAMPLE_DATA`; the harness `--queries` tier drives execute → fetch → get-data and compares the rows with the SQL Server-captured `query-baselines.json`.
* **Memory-Safe Host:** Opaque handle registry, bounded framing, and no unwinding across the ODBC C ABI.
* **Cross-Platform Ready:** Windows (MSVC) today; the transport and platform layers are isolated for a Linux/unixODBC port.

---

## 🏗️ Architecture at a Glance

Flex-ODBC acts as a **High-Speed Bridge**. It handles the complex state management required by the ODBC Driver Manager and forwards requests to your "Backend" via Protobuf-encoded messages.

1.  **SDK (Rust):** The "Bridge" DLL that the OS loads (`flex_odbc.dll`).
2.  **Schema (Protobuf):** The shared "Contract" for requests and data.
3.  **Sidecar (Java/C#/anything):** Your custom database implementation.

Each frame on the wire is a 4-byte little-endian length followed by a
`Request`/`Response` protobuf envelope (protocol version 1), written to the
sidecar's stdin and read from its stdout. The host keeps one sidecar per
environment and serializes data requests over the pipe. Per-request deadlines and
out-of-band `SQLCancel` are tracked in
[#1](https://github.com/flex-connect/flex-odbc/issues/1) and ADR 0002;
`transport.type` selects the transport: `pipe` (the default when absent) or
`grpc`; a default build compiles the pipe only, and a build with the `grpc`
feature connects a TLS-only remote sidecar with mTLS or bearer-token
authentication (ADR 0007, ADR 0008; see
[docs/grpc-deployment.md](docs/grpc-deployment.md)). `ipc.mode=pipe` is the
pipe transport's own setting, not a transport switch.

---

## 🛠️ Getting Started as an External SDK

We recommend referencing this repository as a submodule or external dependency rather than forking it. This allows you to receive updates to the driver host without merge conflicts.

### 1. Prerequisite: Environment Setup

Install Rust (the version pinned in `rust-toolchain.toml`) and the MSVC build tools (Visual Studio 2022 Build Tools). The setup script installs the rest of the driver and sample toolchain. Pass `--with-sqlserver` to also install Docker Desktop and start a SQL Server 2022 container; baseline capture additionally needs a SQL Server ODBC driver (for example ODBC Driver 18).

```powershell
py .\scripts\setup-env.py                    # driver and sample toolchain
py .\scripts\setup-env.py --with-sqlserver   # also Docker Desktop + SQL Server 2022
```

### 2. Build the driver

```powershell
.\scripts\build-sdk.ps1
# -> target\release\flex_odbc.dll
```

## 🧪 Testing a sidecar

`test-harness` is a reusable conformance harness for your implementation. Build
the driver and point the CLI at your sidecar command:

```powershell
cargo build --release -p flex-odbc
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "path\to\your-sidecar.exe --your-flag"
```

Use `--library` to drive the SDK library linked into the harness instead of the
DLL. `--sidecar` is repeatable; without it, the harness reads newline-separated
commands from `FLEX_ODBC_CONFORMANCE_SIDECARS`. It currently covers the
implemented lifecycle (environment/connection allocation, connect/disconnect,
diagnostics, reconnect, truncation, non-ASCII, and free/reap); `--replay` also
drives the captured `SQLPrepare`, `SQLExecDirect`, `SQLExecute`, `SQLFetch`,
`SQLBindCol`, `SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
`SQLRowCount`, `SQLFreeStmt`, `SQLCloseCursor`, and descriptor alloc/free
scenarios, and `--queries` compares the samples'
execute/fetch/get-data results with `query-baselines.json`. It does not yet
cover hung sidecars, cancellation, or idle reuse (see #1 and #22).

Expected query results and function-level ODBC responses are captured from SQL
Server, never hand-written; see [BUILD.md](./BUILD.md) for the baseline tool.

## 📚 Documentation

- [BUILD.md](./BUILD.md) — prerequisites, building, testing, and protobuf generation.
- [DEVELOPMENT.md](./DEVELOPMENT.md) — repository layout, layers, and test strategy.
- [CONTRIBUTING.md](./CONTRIBUTING.md) — branch/PR process and code style.
