# 0038 — Connection metadata prefetch and change notifications

- **Status:** Proposed
- **Implementation:** not implemented — connection metadata prefetch and change notifications are not in the protocol or host yet
- **Date:** 2026-12-22
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0003 (host code placement by object),
  ADR 0007 (gRPC transport, governed requests, additive evolution), ADR 0012
  (connection attribute pass-through), ADR 0019 (capability-gated additive
  request precedent), ADR 0027 (`SQL_TXN_CAPABLE` forwarding;
  `HelloResponse.supports_txn_capable = 19`), ADR 0028 (hello capability
  advertisement; environment-scoped values only), ADR 0031 (hello capability
  widening; proposed `SQL_KEYWORDS` advertisement), ADR 0036 (pending
  `HelloResponse.supports_transactions = 23` and `Request.end_tran = 45`),
  ADR 0037 (`SQL_USER_NAME` forwarding;
  `HelloResponse.supports_user_name = 24`), `docs/test-specs/phase-4/sql-get-info.md`,
  `docs/developer/sidecar-guide.md` §5–§6,
  `docs/developer/conformance-matrix.md`, `proto/driver.proto`,
  `proto/connection.proto`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/handles/env.rs`,
  `sdk/src/odbc/connect.rs`, `sdk/src/odbc/ffi/connection.rs`,
  `sdk/src/sidecar.rs`, `sdk/src/sidecar_test_support.rs`,
  `sdk/src/odbc/auth/oauth_flow.rs`, `sdk/src/session.rs`,
  `sdk/src/ipc/grpc.rs`, `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/connection_get_info.rs`, `test-harness/src/lib.rs`,
  `crates/flex-odbc-proto/tests/wire.rs`,
  `crates/flex-odbc-server/src/tests.rs`,
  `crates/flex-odbc-server/src/service.rs`,
  `samples/rust-sample/src/view/response_factory.rs`,
  `tools/perf/src/mock/server.rs`; Microsoft ODBC 3.5 Programmer's Reference:
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17),
  [SQLSetConnectAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17),
  [SQLGetConnectAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17),
  [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17),
  [SQLPrepare](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17),
  [SQLExecute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17),
  [SQLMoreResults](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17),
  [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17),
  [SQLCancel](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancel-function?view=sql-server-ver17)
- **Amends:** ADR 0027 decision 2 and ADR 0037 decision 2: for
  `SQL_TXN_CAPABLE` and `SQL_USER_NAME`, the connection bundle is consulted
  before the lazy `get_info` path; the per-driver override and the
  capability-absent fallback are unchanged. ADR 0028's environment-scoped-only
  advertisement rule is unchanged: the bundle is connection-scoped and never
  rides `hello`. ADR 0031's proposed `SQL_KEYWORDS` advertisement, if accepted,
  is lower precedence than the bundle; if ADR 0031 lands, this ADR amends its
  proposed host-owned treatment of `SQL_KEYWORDS`: `SQL_KEYWORDS` remains in
  `INFO_OVERRIDE_NAMES` (the override still applies) but is not host-owned, and
  `SQLGetInfo` before connect or after disconnect is `08003`. No accepted
  decision is reversed.
- **Wire impact:** additive. `HelloRequest.supports_connection_info = 18` (next
  free; field 17 is claimed by the pending ADR 0036 draft
  `supports_transactions`), `HelloResponse.supports_connection_info = 25` (next
  free; field 23 is claimed by ADR 0036, field 24 by ADR 0037), and
  `Response.connection_info = 3` (top-level `repeated GetInfoValue`, outside
  `oneof body`). No new request or response body, no new governed request, no
  `ServerConfig` flag, and no `PROTOCOL_VERSION` bump. The host sets the
  `HelloRequest` bit; the sidecar populates `Response.connection_info` only
  when both bits are true. On `connect` it carries the initial bundle; on later
  connection-scoped responses it carries deltas. Old hosts ignore the unknown
  field; old sidecars omit it.
- **Grill:** required — [notes](grill-notes/0038-connection-metadata-prefetch-grill-notes.md)

## Context

### Shipped state: one `get_info` round trip per value

`SQLGetInfo` "returns general information about the driver and data source
associated with a connection"
([SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)).
The host currently classifies the ODBC 3.5 InfoTypes as follows
(`sdk/src/odbc/info.rs`):

- **Host-owned, no IPC:** `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`,
  `SQL_DRIVER_ODBC_VER`, `SQL_ODBC_VER`, `SQL_MAX_CONCURRENT_ACTIVITIES` /
  `SQL_ACTIVE_STATEMENTS`, `SQL_GETDATA_EXTENSIONS`, `SQL_DATA_SOURCE_NAME`,
  the ADR 0010 §8 cursor values, and the parameter-array values.
- **Hello-advertised or host-designed capability defaults:** the 61-id
  advertisable set in `capability_value` (ADR 0028), plus the four excluded
  ids (`SQL_MAX_IDENTIFIER_LEN`, `SQL_MAX_STATEMENT_LEN`,
  `SQL_SQL_CONFORMANCE`, `SQL_ODBC_INTERFACE_CONFORMANCE`).
- **Forwarded through `get_info`:** `SQL_DBMS_NAME` (17) and `SQL_DBMS_VER`
  (18) unconditionally; `SQL_TXN_CAPABLE` (46) only when
  `HelloResponse.supports_txn_capable` (ADR 0027); `SQL_USER_NAME` (47) only
  when `HelloResponse.supports_user_name` (ADR 0037).
- **Reference default:** every other defined InfoType, including
  `SQL_SERVER_NAME` (13), `SQL_DATABASE_NAME` (16), `SQL_DATA_SOURCE_READ_ONLY`
  (25), `SQL_COLLATION_SEQ` (10004), `SQL_ACCESSIBLE_TABLES` (19),
  `SQL_ACCESSIBLE_PROCEDURES` (20), `SQL_SPECIAL_CHARACTERS` (94),
  `SQL_KEYWORDS` (89), `SQL_DEFAULT_TXN_ISOLATION` (26), and
  `SQL_TXN_ISOLATION_OPTION` (72).

`DbmsCache` on `Connection` (`sdk/src/odbc/handles/connection.rs`) currently
holds the cached `SQL_DBMS_NAME`, `SQL_DBMS_VER`, `SQL_TXN_CAPABLE`, and
`SQL_USER_NAME` values. `clear_dbms_cache` is called on disconnect/teardown,
reconnect, and transparent reopen (`sdk/src/odbc/connect.rs:580`,
`sdk/src/odbc/ffi/connection.rs:949`, `sdk/src/odbc/handles/env.rs:914`).

The wire envelope (`proto/driver.proto`) is `Request { protocol_version,
request_id, oneof body }` and `Response { protocol_version, request_id, oneof
body }`. `Sidecar::request` (`sdk/src/sidecar.rs`) returns only
`response::Body`, discarding any top-level response field. Connection-scoped
request helpers in `Environment` (`request_with_connection`,
`request_with_connection_then`, `request_with_refresh`) have the `Connection`
handle; env-level `request_on` does not. `send_connect`
(`sdk/src/odbc/connect.rs`) uses `request_with_connection_then` and marks the
connection connected in its callback.

Only four of the 14 bundle ids are forwarded today (17/18 unconditionally,
46/47 capability-gated); the other 10 return host defaults with no IPC. The
bundle therefore replaces up to four round trips today and adds 10 new
sidecar-answerable values on their own merits (SQL Server metadata and client
use), not as round-trip savings.

`SQL_DATA_SOURCE_NAME` is host-owned and never crosses the wire. The host
currently returns `dbc.server_name()` (the `Server` keyword), not the DSN name
the reference defines; that existing deviation is unchanged by this ADR and is
a follow-up.

### What SQL Server does

SQL Server does not fetch a full metadata dump after authentication. It uses a
hybrid:

- The TDS login response carries `LOGINACK` (`ProgName` = server name,
  `ProgVersion` = major/minor/build) and `ENVCHANGE` tokens (database,
  language, character set, packet size, SQL collation).
- Microsoft ODBC client libraries call `sp_server_info` once at connection
  time for attributes 1, 2, 18, 22, and 500 (`DBMS_NAME`, `DBMS_VER`,
  `COLLATION_SEQ`, `ACCESSIBLE_TABLES`, `SYS_SPROC_VERSION`).
- `SQL_USER_NAME` is lazy (`SELECT USER_NAME()`), cached by catalog and
  database-change count and invalidated on session change, catalog switch,
  reset, and any `ENV_DATABASE` token. `SQL_DATA_SOURCE_READ_ONLY` is lazy
  (`DATABASEPROPERTYEX(DB_NAME(), 'Updateability')`).
- Most capability InfoTypes are static constants.

SQL Server can be lazy because its calls are cheap. In flex-odbc every
sidecar-backed `SQLGetInfo` is a gRPC round trip, and the user name is widely
used in queries and logs. The host should therefore combine the
connection-scoped values into one post-connect bundle and let the sidecar push
changes, rather than paying one round trip per InfoType.

### Why the bundle is connection-scoped

The values in the bundle depend on the authenticated connection, the current
database, the current user, and the current session state. They cannot ride
`hello` (ADR 0028: `hello` is environment-scoped and precedes connect), and
the host cannot derive them from the connection string. The sidecar is the
only party that can answer them.

## Decision

### 1. Mechanism: a top-level `Response.connection_info` field gated by capability

Add one additive field to the response envelope:

```proto
message Response {
    uint32 protocol_version = 1;
    uint64 request_id = 2;
    repeated GetInfoValue connection_info = 3;
    oneof body { ... }
}
```

`GetInfoValue` already exists (`proto/connection.proto`): `info_type` plus a
`oneof value { string text = 2; uint64 number = 3; }`. Reusing it keeps the
bundle, the hello advertisement, and the lazy `get_info` reply on one value
shape. Field 3 is outside `oneof body`; an old decoder ignores the unknown
field, and an old sidecar omits it.

Add two capability bits:

- `HelloRequest.supports_connection_info = 18` — the host can process
  `Response.connection_info`. Field 17 is claimed by the pending ADR 0036
  draft (`supports_transactions`); the host sets this bit on every hello like
  the other request bits.
- `HelloResponse.supports_connection_info = 25` — the sidecar populates
  `Response.connection_info` on `connect` and sends change deltas on later
  connection-scoped responses. Field 23 is claimed by ADR 0036, field 24 by
  ADR 0037.

The sidecar sends `connection_info` only when both bits are true. A proto3
`false` or absent bit is "not advertised": an old sidecar omits field 25, so
the host uses the existing lazy/default paths and sends no bundle-specific
request; an old host omits field 18, so the sidecar does not populate the
field. No `PROTOCOL_VERSION` bump, no new request body, no new governed
request, no `authorization.rs` change, and no `ServerConfig` flag.

**Initial bundle and deltas.** On a successful `connect` reply, the sidecar
populates `Response.connection_info` with the initial bundle. On any later
connection-scoped response, it populates the field with only the values that
changed since the previous response for that connection. The host merges the
list into the connection's cache; the last value for an InfoType wins. A
missing InfoType in a delta leaves the cached value unchanged; a missing
InfoType in the initial bundle leaves the cache empty and the host falls back
to lazy `get_info` or the host default.

**Host plumbing.** The `SidecarClient` trait returns a `Reply { body,
connection_info }` struct (or an equivalent envelope result) instead of only
`response::Body`; `sdk/src/sidecar.rs`, `sdk/src/sidecar_test_support.rs`,
`sdk/src/odbc/auth/oauth_flow.rs`, and `sdk/src/session.rs` carry the change,
and `FakeSidecarClient` returns an empty `connection_info` by default.
`Environment::request_with_connection`, `request_with_connection_then`, and
`request_with_refresh` apply the list to the `Connection`; env-level
`request_on` ignores it. The host applies `connection_info` only when the
connection is connected and the connection's sidecar advertised
`supports_connection_info`; pre-connect `set_attribute` replies are ignored.
`send_connect` is special-cased: the initial bundle is applied inside its
callback after `operation_succeeded` and after the connection is marked
connected, so a failed connect never installs a bundle. For
`request_with_connection_then`, the list is applied after `then` returns `Ok`.
`request_with_refresh` applies the first `28000` reply's delta inside the send
closure before the retry policy discards the body, and applies the final
reply's delta too. `notify` (teardown) and `cancel` ignore the field.

### 2. Bundle contents: the 14 connection-scoped values

The bundle carries exactly these 14 InfoTypes:

| InfoType | Id | Format | Mutability | Notes |
| --- | ---: | --- | --- | --- |
| `SQL_DBMS_NAME` | 17 | Text | immutable | Existing forwarded value. |
| `SQL_DBMS_VER` | 18 | Text | immutable | Existing forwarded value. |
| `SQL_SERVER_NAME` | 13 | Text | immutable | Server name, not the DSN. |
| `SQL_DATABASE_NAME` | 16 | Text | mutable | Current database/catalog. |
| `SQL_USER_NAME` | 47 | Text | mutable | Database user, not necessarily the login name. |
| `SQL_DATA_SOURCE_READ_ONLY` | 25 | YesNo | mutable | Actual data-source read-only status. |
| `SQL_COLLATION_SEQ` | 10004 | Text | immutable | Default collation for the server's default character set. |
| `SQL_ACCESSIBLE_TABLES` | 19 | YesNo | mutable | Whether all tables returned by `SQLTables` are accessible. |
| `SQL_ACCESSIBLE_PROCEDURES` | 20 | YesNo | mutable | Whether all procedures returned by `SQLProcedures` are accessible. |
| `SQL_SPECIAL_CHARACTERS` | 94 | Text | immutable | Special characters in identifiers. |
| `SQL_KEYWORDS` | 89 | Text | immutable | Comma-separated keyword list; may be long. |
| `SQL_DEFAULT_TXN_ISOLATION` | 26 | Integer | immutable | Default isolation level, 0 when no transactions. |
| `SQL_TXN_ISOLATION_OPTION` | 72 | Integer | immutable | Supported isolation-level bitmask. |
| `SQL_TXN_CAPABLE` | 46 | SmallInt | immutable | 0–4; existing forwarded value. |

**Not in the bundle:**

- `SQL_DATA_SOURCE_NAME` (2) is host-owned and never crosses the wire. The
  host currently returns `dbc.server_name()` (the `Server` keyword), not the
  DSN name the reference defines; that existing deviation is unchanged.
- The ADR 0010 §8 cursor values (`SQL_CURSOR_COMMIT_BEHAVIOR`,
  `SQL_CURSOR_ROLLBACK_BEHAVIOR`, `SQL_SCROLL_OPTIONS`, etc.) are host-owned
  by decision (ADR 0010 §8), not because every one describes the host's cursor
  implementation. `SQL_CURSOR_COMMIT_BEHAVIOR`/`ROLLBACK_BEHAVIOR` describe
  data-source behavior, but the host reports `SQL_CB_PRESERVE` and a backend
  whose behavior differs cannot override it under this ADR.
- The 61-id advertisable capability set, the four excluded capability ids,
  data-source `SQL_MAX_*` limits, terminology values, and
  `SQL_IDENTIFIER_CASE`/`SQL_QUOTED_IDENTIFIER_CASE` stay environment-scoped
  in `hello` (ADR 0028/0031) or host defaults. They do not require a
  per-connection round trip today. If a backend later needs a per-connection
  value for one of them, a new ADR extends the allowed set.
- `SQL_MULT_RESULT_SETS` is in `capability_value` (environment-scoped hello
  advertisement). `SQL_ROW_UPDATES` is a host-owned cursor value (ADR 0010
  §8). `SQL_PROCEDURES`, `SQL_DESCRIBE_PARAMETER`, `SQL_MULTIPLE_ACTIVE_TXN`,
  `SQL_NEED_LONG_DATA_LEN`, `SQL_POS_OPERATIONS`, `SQL_LOCK_TYPES`, and
  `SQL_CURSOR_SENSITIVITY` are not in `host_value`/`capability_value`; they
  return the reference default. `SQL_ACCESSIBLE_PROCEDURES` is now in the
  bundle.

**Overlaps with pending ADRs:**

- `SQL_KEYWORDS` (89) is in the bundle. If ADR 0031 lands and makes it
  advertisable, the bundle value takes precedence over the hello
  advertisement; the advertisement remains the fallback when the bundle omits
  it. If ADR 0031 lands, this ADR amends its proposed host-owned treatment:
  `SQL_KEYWORDS` remains in `INFO_OVERRIDE_NAMES` (the override still applies)
  but is not host-owned; `SQLGetInfo` before connect or after disconnect is
  `08003`. If ADR 0031 does not land, `SQL_KEYWORDS` is not in the override
  table and is not host-owned.
- `SQL_TXN_CAPABLE` (46) and `SQL_USER_NAME` (47) are in the bundle. The
  existing `supports_txn_capable` and `supports_user_name` bits remain for
  sidecars that do not advertise `supports_connection_info`; the bundle value
  takes precedence when present.
- `SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72) are in
  the bundle. If ADR 0036 lands, its transaction execution bits and
  `SQLEndTran` path coexist with the bundle; the bundle reports the values,
  and ADR 0036 owns transaction execution.

**Semantics owned by the sidecar:**

- `SQL_DATA_SOURCE_READ_ONLY` reports the data source's own read-only status;
  `SQL_ATTR_ACCESS_MODE` is a connection-level indicator and does not change
  it. The sidecar sends a change if the reported value changes.
- `SQL_DATABASE_NAME` and `SQLGetConnectAttr(SQL_ATTR_CURRENT_CATALOG)` are
  both sidecar-owned. The host does not answer `SQLGetConnectAttr` from the
  bundle cache; the sidecar keeps the two consistent and sends a
  `SQL_DATABASE_NAME` change when the catalog changes.
- `SQL_ACCESSIBLE_TABLES` is the sidecar's answer for the current user and
  database; it sends a change when permissions or user context change.
- `SQL_ACCESSIBLE_PROCEDURES` is the sidecar's answer for the current user's
  execute privilege over `SQLProcedures` results; it sends a change when
  permissions or user context change.
- `SQL_COLLATION_SEQ` is the default collation for the server's default
  character set; it is immutable per connection, though the sidecar may send a
  change if it changes.

### 3. Host value path: precedence, validation, cache, fallback

For each of the 14 InfoTypes, the value source precedence, highest first:

1. **Per-driver ODBCINST override**, where the InfoType already has an entry
   in `INFO_OVERRIDE_NAMES`. The override table is the host-owned set plus
   `SQL_TXN_CAPABLE` and `SQL_USER_NAME`, plus any ids ADR 0031 adds. The 10
   new bundle ids are not added to the override table in this ADR; a future
   ADR can extend it. If ADR 0031 lands, `SQL_KEYWORDS` is in the override
   table and its override applies, but it is not host-owned. The override is
   consulted before the bundle and the fallback, and does not change
   availability.
2. **Connection bundle cache.** The value installed from the `connect` reply
   or a later `connection_info` delta.
3. **Hello advertisement**, only for an InfoType that is advertisable (for
   example `SQL_KEYWORDS` if ADR 0031 lands). The bundle is connection-scoped
   and wins over the environment-scoped advertisement.
4. **Lazy `get_info`**, when the sidecar advertised
   `supports_connection_info` and the bundle has no value for the InfoType.
   The new branch precedes `defined_format`. The host sends the existing
   `get_info` request for that InfoType under the connection's
   `SQL_ATTR_CONNECTION_TIMEOUT` deadline, validates the reply, caches a
   successful value, and maps a failure/malformed/transport reply as today.
   This applies to all 14 ids, including 17/18/46/47; the bundle capability
   subsumes the older per-InfoType bits, so a sidecar with
   `supports_connection_info` but not `supports_txn_capable`/
   `supports_user_name` receives `get_info` for 46/47. For the 10 new ids, a
   failure reply or malformed reply falls back to the host default; a
   transport failure remains `08S01`. For 17/18/46/47, the existing failure
   mapping is unchanged.
5. **Host default.** The reference default at the InfoType's named format
   (`""`, `"N"`, or `0`).

Without `supports_connection_info`, behavior is unchanged: 17/18 forward
unconditionally, 46/47 use their existing capability-gated paths, and the
other 10 ids return the reference default. `SQL_DATA_SOURCE_NAME` remains
host-owned and is never read from the bundle.

**Validation.** The host accepts only the 14 allowed ids. For each entry:

- `info_type` must be one of the 14; any other id (host-owned, environment-
  scoped, unknown, or driver-specific) is ignored.
- The value must match `defined_format(info_type)`: Text/YesNo require
  `text`; SmallInt/Integer require `number`. A YesNo value must be exactly
  `"Y"` or `"N"`. A SmallInt must fit `SQLUSMALLINT`; `SQL_TXN_CAPABLE` must
  be 0–4. An Integer must fit `SQLUINTEGER`.
- A text value is capped per InfoType: 8192 UTF-8 bytes for `SQL_KEYWORDS`,
  128 bytes for every other Text id. The cap is a separate
  `MAX_CONNECTION_INFO_TEXT_BYTES` rule and does not change
  `MAX_ADVERTISED_TEXT_BYTES`. A longer value is malformed.
- A malformed entry is ignored (malformed-as-absent) in the initial bundle;
  valid entries in the same list still apply. In a delta, a malformed entry
  clears the cached entry for that id (if any) so the next `SQLGetInfo`
  lazily re-fetches.
- A duplicated id is malformed-as-absent regardless of list order, matching
  ADR 0028's advertisement policy.

**Cache.** `DbmsCache` becomes the per-connection cache for the 14 bundle
values (a `BTreeMap<SQLUSMALLINT, InfoValue>` or equivalent), with the
existing `cached_dbms_name`/`cache_dbms_name`, `cached_dbms_version`/
`cache_dbms_version`, `cached_txn_capable`/`cache_txn_capable`, and
`cached_user_name`/`cache_user_name` accessors delegating to it.
`cached_dbms()`/`cache_dbms()` are reimplemented over the map (or removed if
no callers remain); the unit test and
`docs/test-specs/phase-10/read-path-cost.md` are updated. The initial bundle
populates the map; deltas merge into it. `clear_dbms_cache` clears the whole
map. `SQLGetInfo` and `SQLGetInfoW` share the path; the wide form's UTF-16LE
conversion and byte-counted `BufferLength`/`StringLengthPtr` are unchanged.

**Availability.** All 14 ids remain connection-scoped and non-host-owned:
`SQLGetInfo` before connect or after disconnect is `SQL_ERROR`/`08003`; a
stale token is `SQL_INVALID_HANDLE`. Host-owned values keep their existing
pre-connect availability. The bundle does not change `is_host_owned`. If ADR
0031 lands, this ADR amends its host-owned treatment of `SQL_KEYWORDS` as
above.

**Privacy.** The host does not log `connection_info` values, including
`SQL_USER_NAME`; the call trace log (ADR 0030) must not include them. The
sidecar must not log the user name either. The mock logs only the InfoType id,
never the value, for `connection_info` switches and deltas; a test asserts the
report contains no user-name value. Diagnostics carry only the sidecar's own
error message. No SQL Server baseline scenario is added for `SQL_USER_NAME`; a
capture would record a login name.

### 4. Change notifications and invalidation

**Delta semantics.** On a later connection-scoped response, the sidecar sends
only changed values. The host applies them to the connection's cache before
returning the operation result to the caller. A missing InfoType leaves the
previous cached value unchanged. A malformed entry in a delta clears the
cached entry for that id; a duplicated id is malformed-as-absent. The sidecar
may send a change for any of the 14 ids, including an immutable one if it
changed (for example after a reconnect, which is a new `connect` bundle).

**Freshness bound.** Mutable values are refreshed only when the sidecar sends
a delta on a connection-scoped response. External changes (another session
granting or revoking privileges, a DBA changing database read-only status, a
collation change) are not detected until the next connection-scoped response
and only if the sidecar re-checks. The host does not poll. The sidecar should
re-check mutable values on each connection-scoped response.

**Which responses carry changes.** Any response to a connection-scoped request
may carry `connection_info`: `connect`, `prepare`, `execute`, `exec_direct`,
`fetch`, `more_results`, `free_cursor`, `set_pos`, the catalog requests,
`describe_param`, `get_type_info`, `get_info`, `set_attribute`,
`get_attribute`, `refresh_auth`, and `enumerate` with a DBC. The host applies
the list before mapping the reply, so a change is visible to the next
`SQLGetInfo` even when the operation itself failed. Env-level responses
(`hello`, `alloc_env`, `free_env`, `auth_config`, and an `enumerate` without a
DBC) ignore the field. Teardown responses (`disconnect`, `free_connect`,
`free_stmt`) ignore it. `cancel` ignores it; the host invalidates mutable
entries instead (below).

**Routing.** The host applies changes to the connection of the request. The
connection-scoped helpers already hold the `Connection`; the `request_id`
echo identifies the in-flight request. The host applies `connection_info` only
when the connection is connected; pre-connect `set_attribute` replies are
ignored. For `connect`, the initial bundle is applied only after the
connection is marked connected and `operation_succeeded` is true; a failed
connect never installs a bundle. A response whose request already gave up
(timeout, cancel, stale `request_id`) is dropped, so its changes are lost.

**Discarded responses.** On a timeout, cancel, or transport error for any
request carrying the connection (including statement-scoped `execute`,
`exec_direct`, `fetch`, and catalog requests, not only the
`request_with_connection*` helpers), the host clears the mutable entries
(`SQL_DATABASE_NAME` 16, `SQL_USER_NAME` 47, `SQL_DATA_SOURCE_READ_ONLY` 25,
`SQL_ACCESSIBLE_TABLES` 19, `SQL_ACCESSIBLE_PROCEDURES` 20) for that
connection. The next `SQLGetInfo` lazily re-fetches them. Immutable entries
stay cached. If the transport shuts down, connection teardown clears the whole
cache. The OAuth2 refresh retry path applies the first `28000` reply's
`connection_info` inside the send closure before the retry policy discards the
body, so that delta is not lost.

**Attribute-set invalidation.** Before forwarding a connection attribute set
that can change context, the host clears the affected cache entries; after
the reply, it applies any `connection_info` changes the sidecar sent:

- `SQL_ATTR_CURRENT_CATALOG` set: clear the five mutable entries before the
  request. The sidecar should send the new `SQL_DATABASE_NAME` (and any other
  changed values) in the `AttributeResponse`. If the set fails, the cache
  remains cleared; the next `SQLGetInfo` lazily re-fetches.
- `SQL_ATTR_RESET_CONNECTION` (raw id 116, ODBC 3.8 / DM-only and optional,
  outside the ODBC 3.5 conformance target): if the sidecar accepts it, clear
  all 14 entries after a successful reset reply and apply any delta; on a
  failure reply leave the cache unchanged. The sidecar should send the new
  bundle values in the reply.

`SQL_ATTR_ACCESS_MODE` does not change `SQL_DATA_SOURCE_READ_ONLY` and does not
clear the cache.

**Lifecycle clearing.** Clear the whole cache on disconnect/teardown,
reconnect, transparent reopen (`restore_connections_on`), and a successful
`SQL_ATTR_RESET_CONNECTION`. The existing `clear_dbms_cache` call sites cover
the first three; the reset path adds the fourth.

**`SQLGetConnectAttr`.** `SQLGetConnectAttr(SQL_ATTR_CURRENT_CATALOG)` remains
sidecar-owned and is not answered from the bundle cache. The sidecar keeps it
consistent with `SQL_DATABASE_NAME`.

### 5. Sidecar contract

A sidecar that advertises `HelloResponse.supports_connection_info = true`:

- Answers `get_info` for every one of the 14 ids with `success = true` and a
  value matching the InfoType's format (empty string, `"N"`, or `0` when the
  value is inapplicable). It never answers `HYC00` for these ids; the host
  maps any failure reply, including `HYC00`, through the reply's SQLSTATE
  (with the new-id fallback in Decision 3).
- On a successful `connect`, includes the initial bundle in
  `Response.connection_info`. It should include all 14 values it can answer;
  an omitted value is lazily fetched by the host.
- On later connection-scoped responses, includes a delta for every bundle
  value that changed. It must send changes for the mutable values
  (`SQL_DATABASE_NAME`, `SQL_USER_NAME`, `SQL_DATA_SOURCE_READ_ONLY`,
  `SQL_ACCESSIBLE_TABLES`, `SQL_ACCESSIBLE_PROCEDURES`) whenever they change,
  including changes caused by `USE`, `EXECUTE AS`, catalog switch, access-mode
  change, reset, or any other operation. It should re-check mutable values on
  each connection-scoped response. It may also send changes for immutable
  values if they change.
- Does not send host-owned ids (`SQL_DATA_SOURCE_NAME`, cursor values, driver
  identity) or environment-scoped ids; the host ignores them.
- Does not log the user name.

A sidecar that cannot answer all 14 ids or cannot detect changes must not
advertise `supports_connection_info`; it keeps the existing lazy/default
behavior. The older `supports_txn_capable` and `supports_user_name` bits
remain valid for sidecars that do not advertise the bundle.

### 6. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello sets `supports_connection_info` by default, withheld by
    `MOCK_SIDECAR_WITHHOLD_CONNECTION_INFO=1` so the fallback path stays
    testable.
  - The `connect` reply includes the initial bundle for the 14 ids. The mock
    answers `get_info` for all 14 ids when the bit is advertised.
  - Switches cover: overriding each bundle value; omitting selected ids from
    the initial bundle (`MOCK_SIDECAR_CONNECTION_INFO_OMIT=<id,...>`);
    malformed entries (`MOCK_SIDECAR_CONNECTION_INFO_MALFORMED=<id,...>`);
    and emitting a delta on a chosen connection-scoped response (for example
    `MOCK_SIDECAR_CONNECTION_INFO_CHANGE_ON_EXECUTE=<id>=<value>` and
    `MOCK_SIDECAR_CONNECTION_INFO_CHANGE_ON_SET_ATTRIBUTE=<id>=<value>`).
    The exact switch names are chosen by the coder and added to the
    `EnvGuard` cleanup list in `test-harness/src/lib.rs`.
  - The mock logs only the InfoType id, never the value, for
    `connection_info` switches and deltas; a test asserts the report contains
    no user-name value.
  - `request_name` already maps the request bodies; tests assert the report
    line shows no per-id `get_info` request when the bundle supplies the
    value, and shows the lazy `get_info` when the bundle omits it.
- **Server crate.** `HelloRequest`/`HelloResponse` literals gain
  `supports_connection_info`; every exhaustive `Response` literal in the
  workspace gains `connection_info: Vec::new()` (or `..Default::default()`).
  The production literals in `crates/flex-odbc-server/src/service.rs` and
  `sdk/src/sidecar.rs` are included; `controller/mod.rs:413` is a `Request`
  literal, not a `Response`. The server crate does not need a new governed
  request, authorization change, or `ServerConfig` flag.
- **Samples.** The Rust sample adds the new fields to its literals; its CSV
  backend keeps returning `HYC00` for unsupported ids while the bit is false.
  The C# and Java samples regenerate the proto bindings; the new fields
  default to false/empty and their handlers are unchanged. A sample advertises
  the bit only when its backend can answer all 14 ids and send changes.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`): bundle validation (allowed ids,
    format, YesNo, SmallInt bounds, Integer bounds, per-InfoType text cap,
    malformed entries ignored in the initial bundle and clearing in a delta,
    unknown/host-owned ids ignored, duplicate malformed-as-absent),
    precedence (override > bundle > hello advertisement > lazy `get_info` >
    default), cache hit/miss/clear, lazy fallback for all 14 ids, new-id
    failure/malformed fallback to host default, old
    `supports_txn_capable`/`supports_user_name` fallback, `SQL_DATA_SOURCE_NAME`
    and cursor values unchanged, change application, mutable invalidation on
    timeout/cancel/transport error, attribute-set invalidation, and lifecycle
    clearing.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock returns the bundle values without per-id `get_info` requests;
    withheld bit falls back; omitted id triggers lazy `get_info`; malformed
    entry is ignored in the initial bundle and clears in a delta; a change on
    execute updates the cache; a change on `SQL_ATTR_CURRENT_CATALOG` set
    updates `SQL_DATABASE_NAME`; a change on an error reply is applied; a
    change on the first `28000` refresh reply is applied; pre-connect
    `set_attribute` does not install a bundle; a failed connect installs no
    bundle; timeout/cancel clears mutable entries; disconnect/reconnect clears
    the cache; `SQL_ATTR_RESET_CONNECTION` success clears and failure leaves
    the cache unchanged; ANSI and `SQLGetInfoW`; `SQL_DATA_SOURCE_NAME` and
    `SQL_CURSOR_COMMIT_BEHAVIOR` unchanged; the mock report contains no
    user-name value.
  - ABI (`sdk/abi-tests/tests/connect.rs`): bundle values through the DLL,
    override precedence for 46/47, `08003` before connect/after disconnect,
    and the wide form.
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloRequest.supports_connection_info` field 18 (tag `(18 << 3) | 0 =
    144`, varint `0x90 0x01`; encoded `[0x90, 0x01, 0x01]`),
    `HelloResponse.supports_connection_info` field 25 (tag `(25 << 3) | 0 =
    200`, varint `0xC8 0x01`; encoded `[0xC8, 0x01, 0x01]`), and
    `Response.connection_info` field 3 (tag `(3 << 3) | 2 = 26 = 0x1A`,
    repeated `GetInfoValue`); absent decodes empty; the default reply adds no
    bytes; the schema compatibility guard
    (`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test
    schema_compat`) must pass.
  - Exhaustive literals compile parity across the host, server crate, mock,
    harness, perf mock, and Rust sample.
  - No new SQL Server baseline scenario is required for this ADR; the
    existing scenarios cover only 17/18/46 (and no capture covers the 10 new
    ids), so the mock-sidecar wire tests are the oracle. A return-only
    scenario can be added later with an operator re-capture if baseline parity
    is wanted.
- **Docs.** `docs/test-specs/phase-4/sql-get-info.md` (bundle section,
  precedence, 14 ids, change signal, invalidation, tests);
  `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_connection_info`) and §6 (`Response.connection_info` contract,
  `get_info` for the 14 ids); `docs/developer/conformance-matrix.md`
  (SQLGetInfo and SQLGetInfoW rows); `.claude/rules/wire-protocol.md`
  (capability bits, `Response.connection_info`, sidecar contract);
  `.claude/rules/odbc-behavior.md` (SQLGetInfo bundle/precedence/invalidation);
  `docs/test-specs/phase-10/read-path-cost.md` (`cached_dbms`/`cache_dbms`).
  The rule updates are delivered as an operator-applied draft under
  `docs/agent-changes/` if the implementation lane cannot write `.claude/`.
  No `test-data/expected` edit.

### 7. Staged implementation slices

- **Slice 0 — docs only.** ADR 0038, its grill notes, the phase-4 spec
  revision, the sidecar guide/conformance matrix updates, and the rule drafts.
  No proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, mock, tests, docs.** One implementation commit (or a
  small commit series within one PR): the shared files (`proto/driver.proto`,
  `sdk/src/sidecar.rs`, `sdk/src/sidecar_test_support.rs`,
  `sdk/src/odbc/auth/oauth_flow.rs`, `sdk/src/session.rs`,
  `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `test-harness/src/lib.rs`, the mock, the
  Rust sample) change once (D2). It adds the two capability bits,
  `Response.connection_info = 3`, the per-connection cache, the connect
  bundle, validation, lazy fallback, change application, invalidation, the
  mock switches, the exhaustive literal updates, the tests above, and the
  docs. It does not add new InfoTypes outside the 14 or change the override
  table.

## Consequences

- One post-connect bundle replaces up to four per-InfoType gRPC round trips
  today (17/18/46/47) and adds 10 new sidecar-answerable values on their own
  merits; change notifications keep mutable values fresh when the sidecar
  sends a delta, without host polling.
- Old sidecars keep the existing lazy/default behavior; old hosts ignore the
  additive field. No `PROTOCOL_VERSION` bump and no new governed request.
- The host gains a per-connection cache, validation, lazy fallback, and
  invalidation rules; the sidecar contract is stronger: an advertising sidecar
  must answer all 14 ids and send changes for mutable values.
- `SQL_TXN_CAPABLE` and `SQL_USER_NAME` keep their existing capability bits
  as fallback; the bundle capability subsumes them when advertised.
- `SQL_KEYWORDS` bundle values take precedence over a future ADR 0031 hello
  advertisement; if ADR 0031 lands, `SQL_KEYWORDS` is not host-owned.
- `SQL_DATA_SOURCE_NAME` and the cursor values remain host-owned; the override
  table is unchanged except for any ids ADR 0031 adds.
- `SQL_ACCESSIBLE_PROCEDURES` is bundled with `SQL_ACCESSIBLE_TABLES`;
  `SQL_COLLATION_SEQ` is immutable per connection.
- The mock, server crate, samples, and exhaustive literals carry the new
  fields; only the mock advertises the bundle by default.
- The host does not log bundle values, including the user name; the mock logs
  only InfoType ids.

## Alternatives considered

- **A separate `get_connection_info` request after connect.** Rejected: it
  adds a gRPC round trip and a second timeout/failure path; the `connect`
  reply is already a round trip and can carry the initial bundle.
- **Extend `OperationResponse` only.** Rejected: changes can ride
  `AttributeResponse` (for `SQL_ATTR_CURRENT_CATALOG`) and `GetInfoResponse`;
  a top-level `Response` field covers every connection-scoped reply.
- **A full snapshot on every response.** Rejected: larger payloads and
  repeated unchanged values; deltas are smaller and the host merges them.
- **A boolean `database_changed` flag or a context generation only.**
  Rejected: a boolean cannot express user, collation, read-only, or
  accessible-table/procedure changes; a generation would force the host to
  re-fetch, adding the round trips the bundle is meant to remove. A
  `GetInfoValue` delta carries the new values directly.
- **Put the bundle in `hello`.** Rejected: `hello` is environment-scoped and
  precedes connect; ADR 0028 forbids connection-scoped values there.
- **Lazy-only `get_info` for all 14 ids.** Rejected: one gRPC round trip per
  InfoType; the user name and other values are widely used.
- **Unconditional `get_info` for all 14 ids without a capability bit.**
  Rejected: error-based negotiation; old sidecars would receive requests they
  do not implement; violates ADR 0019/0026/0027.
- **Include all capability values, limits, and terminology in the bundle.**
  Rejected: duplicates the environment-scoped `hello` advertisement and grows
  the bundle; those values do not require per-connection round trips today.
- **Include `SQL_DATA_SOURCE_NAME` or cursor values.** Rejected: host-owned;
  the sidecar cannot answer them truthfully.
- **Add all 14 ids to `INFO_OVERRIDE_NAMES`.** Rejected for this ADR: it
  expands the override surface and changes the ADR 0027/0037 invariant; the
  existing overrides for 46/47 remain, and a future ADR can extend the table.
- **Cache `SQL_ATTR_CURRENT_CATALOG` in the host.** Rejected: the sidecar owns
  the attribute; the host keeps `SQLGetConnectAttr` sidecar-backed and uses
  `SQL_DATABASE_NAME` for `SQLGetInfo`.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- Sidecar implementations (including flex-odbc-trino and the samples) that
  want the bundle advertise `supports_connection_info = 25`, answer all 14
  `get_info` ids, include the initial bundle on `connect`, and send deltas for
  mutable values.
- If ADR 0031 lands, apply the `SQL_KEYWORDS` reconciliation (override remains,
  not host-owned, `08003` availability, bundle over hello advertisement) and
  add a precedence test.
- If ADR 0036 lands, verify `SQL_DEFAULT_TXN_ISOLATION` and
  `SQL_TXN_ISOLATION_OPTION` bundle values coexist with its transaction
  execution bits.
- If the sidecar accepts `SQL_ATTR_RESET_CONNECTION` (raw id 116, ODBC 3.8 /
  DM-only), add the host-side cache clear after a successful reply and a
  conformance test; the host currently has no named constant for it.
- Record and fix the existing `SQL_DATA_SOURCE_NAME` deviation
  (`dbc.server_name()` vs the reference's DSN name) separately.
- A return-only `SQLGetInfo` scenario source with an operator re-capture can
  be added later if baseline parity for the non-user-name bundle values is
  wanted; this change adds none.
