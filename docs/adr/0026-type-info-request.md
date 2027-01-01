# 0026 — Additive sidecar type-info request and capability bit

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/ffi/statement/catalog.rs`, `crates/flex-odbc-server/src/capability.rs`
- **Date:** 2026-12-20
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0007 (gRPC transport, governed
  requests, additive evolution), ADR 0010 (static cursor and bookmarks),
  ADR 0015 (sample implementations and conformance tiers), ADR 0017 (accepted
  stage-2 removal of a capability and field), ADR 0019 (capability-gated
  additive request precedent), ADR 0022 (the pending
  `HelloResponse.supports_raw_sql = 17` draft), ADR 0023 (the pending server
  SDK router and its `Capabilities`/hello mapping), ADR 0024 (the pending
  client seam and `SidecarCapabilities`), Appendix D: SQL Data Types (the
  2.x and 3.x code families), `docs/deferred/open.md`
  `DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s`,
  `docs/deferred/archive/2026-12.md` (the entry's detail),
  `docs/test-specs/phase-4/sql-get-type-info.md`,
  `docs/test-specs/phase-5/sql-get-type-info-w.md`,
  `docs/developer/sidecar-guide.md` §5–§6, `sdk/src/odbc/type_info.rs`,
  `sdk/src/odbc/ffi/statement/catalog.rs`, `sdk/src/odbc/ffi/catalog.rs`,
  `sdk/src/odbc/ffi/statement/mod.rs`, `sdk/src/odbc/result_set.rs`,
  `sdk/src/sidecar.rs`, `sdk/src/session.rs`,
  `crates/flex-odbc-proto/build.rs`, `crates/flex-odbc-proto/src/lib.rs`,
  `crates/flex-odbc-server/src/authorization.rs`, `proto/driver.proto`,
  `proto/statement.proto`, `test-harness/src/bin/mock_sidecar/`, the three
  samples
- **Amends:** the phase-4/phase-10 type-name parity decision in
  `docs/test-specs/phase-4/sql-get-type-info.md` (a capability-advertising
  backend owns its `TYPE_NAME`s and `DATA_TYPE` families; the parity invariant
  is one-directional), and the phase-10 F5 expectations in
  `docs/test-specs/phase-10/type-binding-conformance.md` 2.7/2.8/2.10, which
  describe the host-local fallback table only: on the sidecar-backed path the
  backend reports one datetime family per effective ODBC version and owns the
  ODBC 2.x approximate-numeric `COLUMN_SIZE` (24/53). No accepted ADR decision
  is rewritten. The phase-4 scope decision that `SQLGetTypeInfo` is host-local
  was a slice scope, not a wire decision; this ADR adds a capability-gated
  backend path and keeps the host-local path as the fallback.
- **Wire impact:** additive. `Request.get_type_info = 44` carries a new
  `GetTypeInfoRequest` in `proto/statement.proto`; the reply reuses the
  existing `OperationResponse` (`Response.operation = 11`) with `Result` and
  the first bounded `Page`, and later pages use the existing `fetch` request.
  Two additive capability bits: `HelloRequest.supports_type_info = 13` and
  `HelloResponse.supports_type_info = 18`. No `PROTOCOL_VERSION` bump. The
  default when the response bit is absent or false is the current host-local
  table, with no request. `HelloResponse` field 17 is not taken here; the
  pending ADR 0022 draft claims it for `supports_raw_sql = 17`.
- **Grill:** required — [notes](grill-notes/0026-type-info-request-grill-notes.md)

## Context

`SQLGetTypeInfo`/`SQLGetTypeInfoW` are host-local: they send nothing to the
sidecar and build the host's 18-row ANSI table in
`sdk/src/odbc/type_info.rs:104` (`BASIC`), projected into the reference's
19-column result set by `columns()` (`:333`) and selected by
`get_type_info(data_type)` (`:455`). The FFI entry point
`sdk/src/odbc/ffi/statement/catalog.rs:18` resolves the handle, clears the
statement diagnostics, runs the `SQL_NEED_DATA` gate (`HY010`) and the
open-cursor gate (`24000`), validates `DataType` through
`is_valid_sql_type` (`sdk/src/odbc/type_info.rs:443`), installs the catalog
result (`result_set.host_local = true` at `catalog.rs:80`) and clears any
prepared state. `SQL_ALL_TYPES` (0) returns all 18 rows, a listed type
returns its row, a valid ODBC type outside the table returns the same 19
columns with zero rows (`SQL_SUCCESS`), and any other value is
`SQL_ERROR`/`HY004`. The table is deliberately version-independent: it
carries both the ODBC 2.x datetime codes (9/10/11) and the 3.x codes
(91/92/93). That dual-family table is a documented host deviation from the
per-version code families; it stays until the fallback is removed (Slice 2).

`docs/deferred/open.md:46` (detail at
`docs/deferred/archive/2026-12.md:520`) records the gap: a backend whose SQL
types, sizes, literal prefixes/suffixes, create params, or searchability
differ from the host's table cannot report them, so an application sees the
driver's fallback catalog rather than the data source's. The entry asks for
an additive type-info request (per-type or all-types, with `max_rows` and
later pages through `fetch`) plus a capability bit, and an ADR for the reply
shape. This slice changes no protocol and adds no request.

The reference (Microsoft ODBC 3.5 Programmer's Reference, SQLGetTypeInfo)
fixes the authority and the result set:

- Summary: "returns information about data types supported by the data
  source." Comments Note: "The data types returned by SQLGetTypeInfo are
  those supported by the data source." The same Note adds that a driver
  "might not return all data types. For example, a driver might not return
  user-defined data types. Applications can use any valid data type,
  regardless of whether it is returned by SQLGetTypeInfo."
- `DataType`: "This must be one of the values in the SQL Data Types section
  of Appendix D: Data Types, or a driver-specific SQL data type.
  `SQL_ALL_TYPES` specifies that information about all data types should be
  returned."
- "If the `DataType` argument specifies a data type which is valid for the
  version of ODBC supported by the driver, but is not supported by the
  driver, then it will return an empty result set."
- `HY004`: "The value specified for the argument `DataType` was neither a
  valid ODBC SQL data type identifier nor a driver-specific data type
  identifier supported by the driver."
- Ordering (Comments): rows are "ordered by `DATA_TYPE` and then by how
  closely the data type maps to the corresponding ODBC SQL data type. Data
  types defined by the data source take precedence over user-defined data
  types. Consequently, the sort order is not necessarily consistent but can
  be generalized as `DATA_TYPE` first, followed by `TYPE_NAME`, both
  ascending."
- The result set has the 19 reference columns (`TYPE_NAME` through
  `INTERVAL_PRECISION`); a driver may add columns beyond column 19. SQL
  Server's `USERTYPE` is the example from the phase-4 capture, not from the
  reference page. More than one row may carry the same `DATA_TYPE`.
- Appendix D assigns the datetime codes by version family: `SQL_DATE` (9),
  `SQL_TIME` (10), and `SQL_TIMESTAMP` (11) are the ODBC 2.x codes;
  `SQL_TYPE_DATE` (91), `SQL_TYPE_TIME` (92), and `SQL_TYPE_TIMESTAMP` (93)
  are the ODBC 3.x codes. `SQLGetTypeInfo` has no sentence saying the codes
  may differ per application version (unlike `SQLColumns`' `DATA_TYPE`
  text); the application's ODBC version selects the family.
- `TYPE_NAME` is what an application (Power BI in particular) matches across
  `SQLColumns` and `SQLGetTypeInfo`; the phase-4 spec's type-name parity
  section and `test-harness/tests/statement_catalog_type_names.rs` pin that
  parity for the host table and the mock.

The existing machinery already supports this shape:

- **Catalog template.** `CatalogCall` and `run_catalog`
  (`sdk/src/odbc/ffi/catalog.rs:33`, `:380`) send a statement-scoped request
  with `connection_id`, `statement_id`, `max_rows = stmt.page_rows()` (at
  least `PAGE_SIZE` 500, clamped to `PROTOCOL_MAX_ROWS` 10,000) and
  `max_bytes = HOST_PAGE_BYTES` (4 MiB), under the statement's query timeout.
  The reply is `OperationResponse` with `Result` metadata and the first
  bounded `Page`; later pages use the existing `FetchRequest`
  (`proto/statement.proto:95`) keyed by `(connection_id, statement_id)`.
  `install_catalog_reply` (`sdk/src/odbc/ffi/statement/mod.rs:155`) rejects a
  success reply without `Result` as `HY000`, maps the reply through
  `handle_statement_operation`, runs `map_catalog_page` (`:98`), and installs
  the result through `install_catalog_result`
  (`sdk/src/odbc/handles/statement.rs:1189`), which materializes the IRD,
  applies the execute row-count rule (`-1` for a non-empty page, `0` for an
  empty one), and sets `result_set.catalog = true` (`:1222`). Fetched pages
  call `map_catalog_page` again only when `result_set.catalog` is set
  (`sdk/src/odbc/ffi/statement/fetch.rs:1116`, `:1807`). `run_catalog` calls
  `begin_catalog_call()` before sending (`:390`); a failed request therefore
  leaves the statement idle.
- **Cancellation target.** `InFlight::from_body` (`sdk/src/session.rs:65`)
  matches every request body to its `(connection_id, statement_id)` target
  so a `CancelRequest` can find an in-flight call; the match is exhaustive.
- **Capability negotiation.** Additive optional behavior is negotiated by
  `HelloRequest`/`HelloResponse` bits with no version bump (ADR 0019; the
  current wire rule lists `supports_cancel`, the auth bits, static cursor,
  bookmarks, output parameters, set-pos, enumeration, certificate auth, and
  wide decimal). `SidecarCapabilities` (`sdk/src/sidecar.rs:107`) copies the
  response bits once at handshake (`:146`); the host's own hello
  (`:779`) sets every host-side bit true; a proto3 `false`/absent bit is
  "not advertised"; a sidecar that does not advertise a bit never receives
  the gated request. The host sends `set_env_attr` for
  `SQL_ATTR_ODBC_VERSION` only when the application calls `SQLSetEnvAttr`
  (`sdk/src/odbc/ffi/env.rs:49`); the host's default version is `SQL_OV_ODBC3`
  (`sdk/src/odbc/handles/env.rs:97`).
- **Server SDK classification.** `crates/flex-odbc-proto/build.rs:4`
  (`GOVERNED`, 23 entries) and `:31` (`EXEMPT`, 11 entries) must classify
  every `Request.body` field or generation fails; the generated `Operation`
  enum drives authorization. `crates/flex-odbc-server/src/authorization.rs:148`
  (`request_context`) matches each governed body to extract
  `connection_id`/`statement_id` (for example `GetTables` at `:175`).
  `ServerConfig` overrides only `supports_cancel` in the hello reply
  (`crates/flex-odbc-server/src/service.rs:200`); every other capability is
  the handler's hello response. The pending ADR 0023 router adds a typed
  `Capabilities` surface and hello mapping; the pending ADR 0024 client seam
  restructures the host `SidecarCapabilities`. Whichever lands second extends
  those surfaces with `supports_type_info` and the `GetTypeInfo` dispatch.
- **Mock and samples.** The mock advertises capability bits in its hello
  (`test-harness/src/bin/mock_sidecar/mod.rs:3661`), keeps catalog rows in a
  `CatalogCursor` (`:2037`) with `take_page(max_rows, max_bytes)`, and
  dispatches `GetTables` at `:4096`. Its `SQLColumns` `TYPE_NAME` mapping is
  `handlers/catalog.rs:266`; `handlers/info.rs:50`
  (`wide_decimal_advertised`) is the default-on, env-withheld capability
  pattern. The Rust, C#, and Java samples build their hello in
  `samples/rust-sample/src/view/response_factory.rs:217`,
  `samples/csharp-sample/src/View/ResponseFactory.cs:178`, and
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java:140`,
  and each routes catalog requests in its own controller. The Java and C#
  samples also have their own governed-operation tables (exhaustive switches)
  that must learn the new body.

The problem is therefore narrow: a backend needs a way to publish its own
type catalog, the host needs a fallback for sidecars that do not, and the
change must stay additive.

## Decision

### 1. Capability bit pair, no protocol bump

Add two capability bits to the existing `hello` exchange:

- `HelloRequest.supports_type_info = 13` — the host can send a
  `get_type_info` request. Field 13 is free (`HelloRequest` uses 1–12 and
  14); the host sets it `true` in its hello (`sdk/src/sidecar.rs:779`).
- `HelloResponse.supports_type_info = 18` — the sidecar can answer one.
  Field 17 is left alone because the pending ADR 0022 draft claims
  `HelloResponse.supports_raw_sql = 17`; taking 18 avoids a collision if both
  ADRs are accepted. If ADR 0022 is rejected, field 17 simply stays unused.

The host sends `get_type_info` only when the connected sidecar advertised
`supports_type_info = true`. A proto3 `false` or absent bit is the absence
semantics: an old sidecar ignores field 13 in the host's hello and does not
set field 18; an old host ignores field 18 and never sends field 44. No
`PROTOCOL_VERSION` bump, no required behavior, and no change to any existing
request. The server SDK does not add a `ServerConfig` flag: the handler
returns the `HelloResponse`, so advertising the bit is the handler's choice,
exactly as for enumeration and wide decimal (`supports_cancel` is the
exception because the SDK itself intercepts cancels).

If the pending ADR 0023 server router or ADR 0024 client seam lands first,
this bit and request extend their capability surface: `Capabilities` gains
`supports_type_info` and its hello mapping, the capability-split backend
traits gain the type-info dispatch, and the client seam's
`SidecarCapabilities` gains the response bit. Whichever ADR lands second
carries the other's field.

### 2. Statement-scoped request

Add `Request.get_type_info = 44` to `proto/driver.proto` (the next free
`Request.body` field after `enumerate = 43`), carrying `GetTypeInfoRequest`
in `proto/statement.proto`:

```proto
message GetTypeInfoRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    int32 data_type = 3; // the application's SQLSMALLINT DataType; 0 = SQL_ALL_TYPES
    uint32 max_rows = 4; // page size; 0 asks the sidecar for its default
    uint32 max_bytes = 5; // page byte budget; 0 = no limit
}
```

- `data_type` is a plain scalar, not `optional`: `SQL_ALL_TYPES` (0) is a
  meaningful value and the host always sends the application's argument. The
  host forwards every `SQLSMALLINT` value unchanged; it does not apply
  `is_valid_sql_type` on this path. The host cannot decide validity for a
  driver-specific code: only the backend knows which driver-specific
  identifiers it supports, so the backend returns `HY004` for an unsupported
  one.
- The effective ODBC version for the connection is `SQL_OV_ODBC2` when the
  environment received `set_env_attr` with `SQL_ATTR_ODBC_VERSION = 2`;
  otherwise it is `SQL_OV_ODBC3` (the host's default, never sent). The
  backend uses it to choose the datetime code family (decision 4).
- `max_rows` and `max_bytes` are the catalog defaults:
  `max_rows = stmt.page_rows()` (the effective rowset size, at least
  `PAGE_SIZE` 500, clamped to `PROTOCOL_MAX_ROWS` 10,000) and
  `max_bytes = HOST_PAGE_BYTES` (4,194,304). The request is bounded by the
  64 MiB envelope cap like every other request.
- The request is statement-scoped because `SQLGetTypeInfo` opens a cursor on
  the statement and later pages ride the existing `FetchRequest` keyed by
  `(connection_id, statement_id)`. The request is a governed data request
  like the ten catalog requests: it carries `connection_id` and
  `statement_id`, runs on the serialized data path, uses the statement's
  `SQL_ATTR_QUERY_TIMEOUT` deadline, and is cancellable under ADR 0002.
  `InFlight::from_body` (`sdk/src/session.rs:65`) adds the `GetTypeInfo` arm
  with `(Some(connection_id), Some(statement_id))` so a `CancelRequest`
  targets an in-flight type-info call.

### 3. Reply shape

The reply is the existing `OperationResponse` (`Response.operation = 11`),
with `result` column metadata and the first bounded `page`; there is no new
`Response.body` entry. Later pages use the existing `fetch` request.

- `result.columns` is the reference's 19 columns in reference order, with
  the reference data types and nullability:

| # | Name | Data type | Nullable |
|---|---|---|---|
| 1 | `TYPE_NAME` | `VARCHAR` | not NULL |
| 2 | `DATA_TYPE` | `SMALLINT` | not NULL |
| 3 | `COLUMN_SIZE` | `INTEGER` | yes |
| 4 | `LITERAL_PREFIX` | `VARCHAR` | yes |
| 5 | `LITERAL_SUFFIX` | `VARCHAR` | yes |
| 6 | `CREATE_PARAMS` | `VARCHAR` | yes |
| 7 | `NULLABLE` | `SMALLINT` | not NULL |
| 8 | `CASE_SENSITIVE` | `SMALLINT` | not NULL |
| 9 | `SEARCHABLE` | `SMALLINT` | not NULL |
| 10 | `UNSIGNED_ATTRIBUTE` | `SMALLINT` | yes |
| 11 | `FIXED_PREC_SCALE` | `SMALLINT` | not NULL |
| 12 | `AUTO_UNIQUE_VALUE` | `SMALLINT` | yes |
| 13 | `LOCAL_TYPE_NAME` | `VARCHAR` | yes |
| 14 | `MINIMUM_SCALE` | `SMALLINT` | yes |
| 15 | `MAXIMUM_SCALE` | `SMALLINT` | yes |
| 16 | `SQL_DATA_TYPE` | `SMALLINT` | not NULL |
| 17 | `SQL_DATETIME_SUB` | `SMALLINT` | yes |
| 18 | `NUM_PREC_RADIX` | `INTEGER` | yes |
| 19 | `INTERVAL_PRECISION` | `SMALLINT` | yes |

  Additional columns beyond column 19 are allowed by the reference and are
  passed through verbatim after column 19 (SQL Server's `USERTYPE` is the
  capture's example). The host does not rename, reorder, or name/type-validate
  the columns, the same as every other catalog call; the backend contract and
  the mock/sample/test metadata pin the 19 reference names, types, sizes, and
  nullability. The existing IRD materialization rejects an invalid column
  nullability as `HY000`.
- A successful reply without `Result` is malformed (`SQL_ERROR`/`HY000`, as
  for every catalog call). A missing `Page` is a valid empty first page. A
  malformed page (for example an invalid static-cursor `row_count`/
  `first_row`, or an invalid column nullability) is `SQL_ERROR`/`HY000`.
- The backend owns the rows, the filtering, and the ordering:
  - `data_type = SQL_ALL_TYPES` (0) returns the types the backend publishes
    (the reference notes a driver might not return every type, for example
    user-defined ones). The backend is not required to list every valid type.
  - A `data_type` the backend publishes returns its row or rows (the
    reference allows more than one row with the same `DATA_TYPE`, for example
    a driver-specific name alongside the ODBC one).
  - A valid ODBC SQL type the backend does not publish returns the same 19
    columns with zero rows and `success = true` (the host reports
    `SQL_SUCCESS` with row count 0). The valid ODBC type set the driver
    accepts is the host's `is_valid_sql_type` set: 1–12, -11 to -1, -92 to
    -80, 91–93, 101–113, 144, and 145, plus `SQL_ALL_TYPES` 0, plus any
    driver-specific type the backend supports. The backend mirrors that set
    so a valid-but-unsupported code never becomes `HY004`.
  - A value that is neither in that valid set nor a driver-specific type the
    backend supports is a failed reply with SQLSTATE `HY004`. The host maps
    the reply's SQLSTATE through `handle_statement_operation`; it does not
    synthesize or second-guess `HY004` on this path.
  - Row order follows the reference: `DATA_TYPE` first, then closeness to the
    corresponding ODBC SQL type (data-source-defined types before
    user-defined types), generalizable as `DATA_TYPE` then `TYPE_NAME`, both
    ascending. The host does not sort or filter rows.
  - Each row's `TYPE_NAME` and `DATA_TYPE` are consistent with the backend's
    `SQLColumns` reply for the same connection: every `SQLColumns` `TYPE_NAME`
    resolves to a `SQLGetTypeInfo` row whose `SEARCHABLE` is 2
    (`SQL_PRED_BASIC`) or 3 (`SQL_SEARCHABLE`), and the `DATA_TYPE` families
    agree for the effective ODBC version. This is the phase-4 parity
    invariant, one-directional (the backend may publish extra types that no
    `SQLColumns` row names).
- A successful reply installs the catalog result like the other catalog
  calls: `begin_catalog_call` replaces the statement's result and clears any
  prepared state (`SQLExecute` afterwards is `HY010`), the IRD is
  materialized from `result.columns`, the first page opens a cursor, the row
  count follows the execute rule (`-1` for a non-empty page, `0` for an empty
  one), a static cursor is used when the sidecar advertised
  `supports_static_cursor`, and bookmark mode follows the statement
  attributes. `SQLFetch` sends `FetchRequest` only when the buffered page
  reports `has_more`; `SQLGetTypeInfo`/`SQLGetTypeInfoW` share this path.
- **Static cursor and bookmarks (backend contract).** When the sidecar
  advertises `supports_static_cursor` (and `supports_bookmarks` for
  bookmarks), a sidecar-backed type-info result must behave like a snapshot:
  the backend retains the filtered rows for the statement, reports the total
  in `Page.row_count` and the page's 1-based `Page.first_row`, sets
  `Row.bookmark` to the row's 1-based position in the retained list, and
  honors `FetchRequest.start_row`, `FetchRequest.bookmark`, and
  `FetchRequest.bookmark_offset` on later pages. The host's static catalog
  cursor sends `start_row` or a bookmark fetch and reads column 0 from
  `Row.bookmark`; the mock and the samples implement this for type-info, and
  a sidecar-backed bookmark test pins it. (The host-local fallback already
  assigns 1-based bookmarks to its buffered page.)
- `SUCCESS_WITH_INFO` installs the reply and returns the warning code with
  its diagnostic, as `install_catalog_reply` already does.

### 4. Version code families and no host-side remap

`install_catalog_reply` currently runs `map_catalog_page` on every
sidecar-backed catalog reply, and `result_set.catalog = true` makes fetched
pages run it too. That mapping rewrites `DATA_TYPE` 91/92/93 to 9/10/11
under `SQL_OV_ODBC2` and rewrites approximate-numeric `COLUMN_SIZE` to binary
precision (24 for `SQL_REAL`, 53 for `SQL_FLOAT`/`SQL_DOUBLE`).

Type-info rows are **not** remapped by the host: the sidecar-backed path
installs the backend's rows verbatim, on the first page and on every fetched
page. Instead, the backend owns the version family:

- Under the effective ODBC version `SQL_OV_ODBC2`, the backend reports the
  2.x datetime codes 9/10/11 (`SQL_DATE`, `SQL_TIME`, `SQL_TIMESTAMP`) and
  not 91/92/93.
- Under the effective ODBC version `SQL_OV_ODBC3`, the backend reports the
  3.x datetime codes 91/92/93 (`SQL_TYPE_DATE`, `SQL_TYPE_TIME`,
  `SQL_TYPE_TIMESTAMP`) and not 9/10/11.
- Under `SQL_OV_ODBC2`, the backend reports the ODBC 2.x binary precision as
  `COLUMN_SIZE` for approximate numerics (24 for `SQL_REAL`, 53 for
  `SQL_FLOAT`/`SQL_DOUBLE`), matching what the host maps `SQLColumns` to;
  under `SQL_OV_ODBC3` the backend's `COLUMN_SIZE` passes through unchanged.
  Because the host does not map type-info rows, the backend owns this
  presentation, and the phase-10 F5 scenarios 2.10 (REAL/DOUBLE 24/53 under
  ODBC 2.x) and 2.7/2.8 (the dual-family 18-row list) describe the fallback
  table only.
- The effective version is `SQL_OV_ODBC2` only when `set_env_attr` delivered
  `SQL_ATTR_ODBC_VERSION = 2`; otherwise it is `SQL_OV_ODBC3` (the host
  default is never sent on the wire).
- The backend's `SQLColumns` rows are mapped by the host (91/92/93 to 9/10/11
  under ODBC 2.x), so a version-appropriate type-info list matches the
  `SQLColumns` `DATA_TYPE` family for the same connection.

Reasons:

- Appendix D assigns the datetime codes by ODBC version; the application's
  declared version selects the family. The reference's SQLGetTypeInfo page
  does not provide a dual-family list.
- The host-local 18-row table's dual-family output (both 9/10/11 and
  91/92/93 in one result) is a documented host deviation; it stays as the
  fallback until Slice 2. It is not the model for the backend contract.
- Remapping a backend's declared rows would rewrite the backend's support
  list and could collapse or duplicate rows; the backend owns its type
  surface and its parity with `SQLColumns`.

Implementation-wise, the result set still needs sidecar-backed cursor
semantics (`host_local = false`, static snapshot and `fetch` requests to the
sidecar) while skipping the version map. The `ResultSet.catalog` boolean
currently means both "sidecar-backed catalog" and "apply the version map";
the implementation splits those meanings (for example a mapping policy on the
result set, or an install variant) so type-info sets only the sidecar-backed
part. `SQLColumns` and its peers keep mapping unchanged.

### 5. Host behavior, state rules, and fallback

The two capability states share the same handle and sequence gates and differ
only in who produces the catalog.

**Fallback (response bit absent or false).** Unchanged: the host builds the
18-row table in `sdk/src/odbc/type_info.rs`, sends nothing, and keeps the
existing behavior — `SQL_ALL_TYPES`/per-type/valid-unsupported empty/invalid
`HY004`, open cursor `24000`, `SQL_NEED_DATA` `HY010`, stale or disconnected
handle `SQL_INVALID_HANDLE`, a successful call clears prepared state, and an
invalid `DataType` leaves the statement unchanged. Every existing sidecar,
the withheld mock, and every existing scenario keep working with no wire
change.

**Sidecar-backed (response bit true).** `get_type_info` gets a distinct path
(or a catalog-template variant) that does not call `begin_catalog_call`
before the request. Order:

1. Resolve the statement handle (`SQL_INVALID_HANDLE` for a null, freed,
   stale, or disconnected handle) and clear the statement diagnostics.
2. Run the `SQL_NEED_DATA` gate (`HY010`) and the open-cursor gate
   (`SQL_ERROR`/`24000`) before any state change or request.
3. Resolve the environment. If the environment is unavailable, return the
   `resolve_env` failure (`08001`/`SQL_ERROR`) with the statement unchanged
   and no request sent.
4. Send `get_type_info` with the application's `data_type`,
   `stmt.page_rows()`, `HOST_PAGE_BYTES`, and the statement's query timeout.
5. **Valid success reply** (`SUCCESS`/`SUCCESS_WITH_INFO` with `Result`,
   valid column nullability, and a valid page for the static cursor):
   validate the reply shape first, then call `begin_catalog_call`, install
   the reply without the ODBC-version map, and return the reply's code (a
   warning keeps its diagnostic).
6. **Malformed success reply** (`Result` missing, invalid column
   nullability, or invalid static-cursor page): return `SQL_ERROR`/`HY000`
   and clear the statement's local prepared/result state, because the
   backend reported success and may have replaced its own state.
7. **Backend rejection reply** (`success = false`): map the reply's
   SQLSTATE/diagnostics through `handle_statement_operation`. For `HY004` (or
   any other rejection), leave the statement's local prepared/result state
   unchanged; the backend contract matches, so a rejected `get_type_info`
   leaves the backend's statement state unchanged. **Exception:** a reply
   carrying SQLSTATE `HY008` is a cancellation (the server answers an
   in-flight cancelled call with an `OperationResponse` rejection with
   `sql_state = "HY008"`, `crates/flex-odbc-server/src/service.rs:191-196`,
   `:340-346`), and it clears the statement's local prepared/result state
   like step 8, because the backend may have committed or may still commit
   after the cancel (ADR 0002 §5).
8. **No reply** (transport failure, missed deadline, or a cancel that trips
   the call locally or in transport): `08S01` (sidecar shut down), `HYT00`,
   or `HY008` (`IpcError::Cancelled`, `sdk/src/odbc/response.rs:48-51`)
   respectively, and clear the statement's local prepared/result state,
   because the backend may have committed the catalog before the reply was
   lost or the call was interrupted. An unexpected response body is `HY000`
   with the same clear.

The send-before-clear order is deliberate: the backend owns the invalid-type
decision (only it knows driver-specific codes), so the host cannot validate
`DataType` before the round trip. With the state rules above, an invalid
`DataType` (`HY004`) leaves the statement unchanged exactly as the host-local
fallback does, while every other failure clears the local state so the host
and the backend never disagree about whether the statement is still prepared.

Tests pin the rules: `SQLPrepare` then a backend `HY004` then `SQLExecute`
still executes; `SQLPrepare` then a malformed success reply, a timeout, a
locally tripped cancel, or an in-flight cancel answered with `HY008` then
`SQLExecute` is `HY010`.

### 6. Backend and server-side contract

- **Backend.** The backend owns:
  - the 19 reference columns (names, order, reference data types,
    nullability) and any extra columns after column 19;
  - the row values and semantics: `TYPE_NAME`, `DATA_TYPE`, `COLUMN_SIZE`,
    `LITERAL_PREFIX`, `LITERAL_SUFFIX`, `CREATE_PARAMS`, `NULLABLE`,
    `CASE_SENSITIVE`, `SEARCHABLE`, `UNSIGNED_ATTRIBUTE`,
    `FIXED_PREC_SCALE`, `AUTO_UNIQUE_VALUE`, `LOCAL_TYPE_NAME`,
    `MINIMUM_SCALE`, `MAXIMUM_SCALE`, `SQL_DATA_TYPE`, `SQL_DATETIME_SUB`,
    `NUM_PREC_RADIX`, `INTERVAL_PRECISION`;
  - the `SQL_ALL_TYPES`/per-type/empty/`HY004` filtering with the valid ODBC
    type set in decision 3;
  - the version code family (decision 4);
  - the reference ordering;
  - `TYPE_NAME`/`DATA_TYPE` parity with its `SQLColumns` (one-directional:
    every `SQLColumns` `TYPE_NAME` resolves to a `SQLGetTypeInfo` row with
    `SEARCHABLE` 2 or 3, and the `DATA_TYPE` families agree);
  - the page bound (`max_rows`/`max_bytes`, at least one row when rows
    remain, `has_more` when more remain);
  - static-snapshot and bookmark behavior when the sidecar advertises
    `supports_static_cursor`/`supports_bookmarks` (decision 3);
  - committing its statement state only after validating the request and
    constructing the reply; a rejected (`success = false`) or malformed
    request leaves the backend's statement state unchanged; a call cancelled
    in flight is answered `HY008` and may still commit its state afterwards,
    which is why the host clears its local state on `HY008`;
  - releasing cursor state through the existing
    `free_cursor`/`free_stmt`/`disconnect` lifecycle.
  A backend that does not implement the request must not advertise
  `supports_type_info`.
- **Server SDK.** `crates/flex-odbc-proto/build.rs` adds `"get_type_info"`
  to `GOVERNED` (24 entries), so the generated `Operation` enum gains a
  governed `GetTypeInfo` variant; `crates/flex-odbc-server/src/authorization.rs`
  adds the `request_context` arm with `(connection_id, statement_id)`;
  `crates/flex-odbc-proto/src/lib.rs` updates the generated-operation table
  (`:219-220`: 35 operations) and the governed partition
  (`:435-478`: 24 governed, 11 exempt). `ServerConfig` is unchanged.

### 7. Effect on the mock, the samples, tests, and docs

- **Mock sidecar.** Advertise `supports_type_info` by default, with a
  withhold switch mirroring `MOCK_SIDECAR_WIDE_DECIMAL=0` (for example
  `MOCK_SIDECAR_TYPE_INFO=0`) so the fallback path stays testable. Its
  default type-info table follows the version-family contract: 15 rows under
  the effective ODBC 3.x (the 12 non-datetime host rows plus 91/92/93) and
  15 rows under ODBC 2.x (the 12 non-datetime rows plus 9/10/11), with the
  host table's names and attributes and the same filtering (all, per-type,
  valid-unsupported empty, invalid `HY004`). The 16 baseline entries / 15
  replay scenarios (`get_type_info_null_handle` never replays) stay green
  because they match `return`/`sql_state` only. Add:
  - a distinct-table mode with a driver-specific type code and more than 500
    rows (or a byte-bounded page) so a test forces a real `FetchRequest` and
    proves the host installed the backend's rows rather than its static
    table; tests assert the mock's `request get_type_info` report line;
  - failure, no-result, no-page, malformed-page, and multi-page modes, and a
    static/bookmark mode that sets `Row.bookmark` and honors
    `start_row`/`bookmark`/`bookmark_offset` on the catalog cursor;
  - `GetTypeInfo` arms in `request_name` (`mod.rs:1831`),
    `unimplemented_reply` (`:1875`, `SQLGetTypeInfo`), and
    `page_bounds_violation` (`:2952`).
- **Samples.** The Rust sample (in the function PR, per the sample
  follow-up split) advertises `supports_type_info` and dispatches
  `get_type_info` to a backend table consistent with its own `SQLColumns`
  `TYPE_NAME` output. The proto change regenerates the C# and Java bindings,
  so the Java sample's exhaustive `GrpcService.governedOperation` switch and
  `buildContext`, and the C# sample's `GovernedOperation`/`BuildContext`,
  receive the minimal `get_type_info` arms in Slice 1 (compile/authorization
  parity); the full C# and Java handlers and their capability advertisement
  follow the standard `sample-csharp-<fn>` and `sample-java-<fn>` tasks. A
  sample that does not implement the request does not advertise the bit.
- **Tests.** SDK conformance covers both capability states:
  - fallback (withheld bit): the host-local 18-row table, unchanged;
  - sidecar-backed (mock default): the version-family table under ODBC 3.x
    and ODBC 2.x, with a sidecar-backed test proving `SQLGetTypeInfo`
    `DATA_TYPE` matches `SQLColumns` `DATA_TYPE` under ODBC 2.x; a distinct
    table with a driver-specific code; valid-unsupported codes (101, -80,
    144, 6, -6) as empty results and 9999 as `HY004`; backend failure;
    missing `Result`; malformed page; multi-page `fetch`; metadata via the
    IRD; static cursor and bookmarks; open cursor `24000`; prepared-state
    clearing on success and preservation on a backend rejection; clearing on
    a malformed success reply, timeout, or a cancel (both a locally tripped
    cancel and an in-flight cancel answered `HY008`); null/stale/disconnected
    handles; `SUCCESS_WITH_INFO`.
  - Existing tests that assume the call is host-local are revised:
    `test-harness/tests/catalog_call_template.rs:1361` ("`get_type_info` is
    host-local and must not send a request") keeps the template/preamble
    assertions but allows the capability-gated request;
    `test-harness/tests/statement_get_type_info.rs` (fallback assertions on
    the withheld bit; sidecar-backed assertions on the default mock);
    `test-harness/tests/statement_catalog_type_names.rs` (the parity check
    for the default mock's version-family table and the fallback's 18 rows);
    `test-harness/tests/statement_static_cursor.rs:566-620`
    (`static_host_catalog_is_served_locally`, withheld bit or sidecar
    counterpart); `test-harness/tests/statement_bookmarks.rs:393-459`
    (`host_local_catalog_pages_carry_bookmarks`, withheld bit plus a
    sidecar-backed bookmark test);
    `test-harness/tests/stmt_state_conformance.rs:1779`
    (`get_type_info_resets_the_catalog_state`, sidecar path);
    `test-harness/tests/domain_types.rs:2618-2628` (the `type_info.rs` source
    scan, kept while the fallback exists);
    `test-harness/src/function_baseline_replay.rs:718`
    (`call_attribution`) and `test-harness/tests/grpc_conformance.rs:1634`
    (the call is no longer unconditionally host-local);
    `sdk/abi-tests/tests/catalog_type_info.rs` (withheld bit for the
    host-local assertions plus a sidecar-backed ABI check);
    `tools/client-simulator/tests/replay_catalog.rs` (the mock-backed
    catalog replay).
  - The `max_bytes` test helper in `sdk/src/odbc/ffi/catalog.rs:850-864`
    (which matches every catalog request body and panics on an unexpected
    one) gains the `GetTypeInfoRequest` arm.
  - A parity test compares the mock's default type-info table (per effective
    ODBC version) and valid-type set with the host table while the fallback
    exists.
  - Proto pinned-byte tests in `crates/flex-odbc-proto/tests/wire.rs` cover
    the new request and hello fields, and the schema compatibility guard
    (`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test
    schema_compat`) must pass.
  - Exhaustive struct literals gain the new field: `HelloRequest`
    (`sdk/src/ipc/grpc.rs:1332`, `crates/flex-odbc-server/src/tests.rs:299`)
    and `HelloResponse` (`sdk/src/ipc/grpc.rs:1361`,
    `sdk/src/odbc/connect.rs:845`, `sdk/src/odbc/ffi/cancel.rs:453`,
    `sdk/src/odbc/ffi/env.rs:594`, `:651`, `:846`,
    `tools/perf/src/mock/server.rs:343`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`, the mock, and the
    samples). `SidecarCapabilities` literals use `..Default::default()` and
    need no edit; the struct and `From<&HelloResponse>` add the field.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability negotiation) and
  §6 (request/response contract table and paging rules);
  `docs/developer/conformance-matrix.md`; `docs/test-specs/phase-4/sql-get-type-info.md`
  (the contract note added by this ADR task),
  `docs/test-specs/phase-5/sql-get-type-info-w.md` (the wide form shares the
  path), and `docs/test-specs/phase-10/type-binding-conformance.md` (2.7,
  2.8, and 2.10 marked as fallback-only; the sidecar-backed expectations
  follow decision 4). The wire-protocol and ODBC-behavior rule updates are
  delivered as an
  operator-applied draft under `docs/agent-changes/` if the implementation
  lane cannot write `.claude/`.

### 8. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0026, its grill notes, and the
  phase-4 spec revision. No proto, SDK, mock, sample, or baseline change.
- **Slice 1 — wire, host branch, server SDK, mock, Rust sample, compile
  arms, tests, docs.** One implementation task and one PR: the shared files
  (`proto/driver.proto`, `proto/statement.proto`, `sdk/src/sidecar.rs`,
  `sdk/src/session.rs`, the mock, the Rust sample) change once (D2). It adds
  the fields and capability bits, the capability-gated host branch with the
  unchanged fallback and the state rules in decision 5, the unmapped install,
  the server SDK classification/authorization, the mock handler, the Rust
  sample handler, the minimal C#/Java compile/authorization arms, the tests
  above, and the docs. The fallback stays until the removal criterion is met.
- **Slice 2 — fallback removal (later, deferred).** The removal criterion
  follows ADR 0017's accepted stage-2 precedent and ADR 0022's concrete
  supported-sidecar set: the mock, the three samples, and any documented
  out-of-tree sidecar. When no supported sidecar predates `get_type_info`
  (field 44), the project owner decides to remove the fallback; make
  `get_type_info` unconditional, remove the host-local `type_info::BASIC`
  table and the host-side `is_valid_sql_type` validation, and reserve
  `HelloRequest` field 13 and `HelloResponse` field 18 without reuse. After
  removal, a sidecar that predates field 44 would receive `get_type_info` and
  fail the call (unknown-field/protocol error, surfaced as `HY000`/`08S01`),
  so removal waits until the owner confirms no supported sidecar is older
  than the field. Until then the fallback and the capability bit stay.

## Consequences

- A backend can report its own SQL types, sizes, prefixes/suffixes, create
  params, searchability, and driver-specific codes; an application sees the
  data source's catalog rather than the host's ANSI fallback.
- The wire change is additive and capability-gated: an old host and old
  sidecar keep working, an old sidecar never receives `get_type_info`, and
  no `PROTOCOL_VERSION` bump is needed.
- The reply reuses the catalog template: `OperationResponse`, the bounded
  `Page`, the existing `fetch` paging, the static cursor, bookmarks, and the
  query timeout/cancel path.
- The host-local table remains as the fallback and as the withheld-mock test
  oracle until Slice 2; the two paths must be kept behaviorally aligned
  (handle gates, `24000`, prepared-state clearing, row-count rule). The
  fallback's dual-family datetime list is a documented deviation.
- The backend owns the version code family and its `SQLColumns` parity; the
  host does not remap type-info rows for ODBC 2.x, unlike `SQLColumns`.
- The mock and the samples must maintain type tables consistent with their
  `SQLColumns` `TYPE_NAME` output and their static/bookmark behavior.
- The request is a governed data request with no new data class; its size is
  bounded by `max_rows`/`max_bytes` and the 64 MiB envelope cap.

## Alternatives considered

- **Extend `GetInfoRequest`.** Rejected: `SQLGetInfo` is connection-scoped,
  returns one text or numeric value, and has no result set or cursor;
  `SQLGetTypeInfo` needs a 19-column paged result set owned by a statement.
- **A dedicated `GetTypeInfoResponse` body.** Rejected: paging through the
  existing `fetch` needs the statement-keyed cursor state and the catalog
  reply shape; a new response entry would duplicate `Result`/`Page` and
  `install_catalog_reply`/`fetch` handling for no benefit.
- **Make the request unconditional (no capability bit).** Rejected: it breaks
  every sidecar that predates the request and violates the additive
  capability-gated evolution rule; the host-local fallback is what keeps old
  sidecars working.
- **Host merges or filters the backend's rows against its own table.**
  Rejected: the host cannot know whether the backend's list supersedes or
  extends its table; mixing would claim types the data source does not
  support, and filtering would mask backend bugs and complicate paging.
- **Map type-info rows for ODBC 2.x like `SQLColumns`.** Rejected: the
  backend owns its declared list; the host remap can duplicate or collapse
  rows; the backend can emit the version-appropriate family directly.
- **Carry the type list in `hello` or `connect`.** Rejected: `hello` is
  environment-scoped and precedes connect and the ODBC version; the list can
  depend on the connection; a large list would bloat the handshake; the
  request is on demand.
- **A connection-scoped request with host-side paging.** Rejected: the cursor
  belongs to a statement and later pages must use the existing statement-keyed
  `fetch`.
- **Take `HelloResponse` field 17.** Rejected: the pending ADR 0022 draft
  claims field 17 for `supports_raw_sql`; field 18 avoids a collision.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of
  this docs-only task. The C# and Java sample handlers follow as the standard
  `sample-csharp-sqlgettypeinfo` / `sample-java-sqlgettypeinfo` tasks.
- The lane-2 docs task closes `DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s`
  when the ADR is accepted; this task does not edit `docs/deferred/open.md`
  or `docs/deferred/archive/2026-12.md`.
- Slice 2 (fallback removal) is tracked after every supported sidecar
  advertises the capability and the owner decides.
