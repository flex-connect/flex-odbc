# 0037 — Forward SQL_USER_NAME through a capability-gated get_info request

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`
- **Date:** 2026-12-22
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0007 (gRPC transport, governed
  requests, additive evolution), ADR 0019 (capability-gated additive request
  precedent), ADR 0027 (`SQL_TXN_CAPABLE` forwarding;
  `HelloResponse.supports_txn_capable = 19`; the override invariant and the
  rejection of error-based negotiation), ADR 0028 (hello capability
  advertisement; environment-scoped values only), ADR 0031 (hello capability
  widening), ADR 0036 (pending `HelloResponse.supports_transactions = 23`
  draft), `docs/test-specs/phase-4/sql-get-info.md`,
  `docs/developer/sidecar-guide.md` §5–§6,
  `docs/developer/conformance-matrix.md`, `proto/driver.proto`,
  `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`,
  `sdk/src/odbc/mod.rs`, `sdk/src/sidecar.rs`, `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/connection_get_info.rs`, `test-harness/src/lib.rs`,
  `crates/flex-odbc-proto/tests/wire.rs`, `crates/flex-odbc-server/src/tests.rs`,
  `samples/rust-sample/src/view/response_factory.rs`, `tools/perf/src/mock/server.rs`;
  Microsoft ODBC 3.5 Programmer's Reference:
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
- **Amends:** ADR 0027 decision 2's override invariant ("the host-owned set plus
  `SQL_TXN_CAPABLE`") becomes "the host-owned set plus `SQL_TXN_CAPABLE` and
  `SQL_USER_NAME`"; ADR 0028's non-advertisable list gains `SQL_USER_NAME`
  (connection-scoped, never carried in `hello`). No accepted decision is
  reversed: ADR 0027's rejection of an unconditional `HYC00` probe and ADR
  0028's environment-scoped-only advertisement rule are applied unchanged.
- **Wire impact:** additive. One new optional capability bit,
  `HelloResponse.supports_user_name = 24` (field 23 is claimed by the pending
  ADR 0036 draft `supports_transactions`; field 22 is
  `supports_parameter_arrays`). No new request or response message: the value
  rides the existing connection-scoped `get_info` request
  (`Request.get_info = 23`) with `info_type = 47` and the existing
  `GetInfoResponse.text` arm. No `PROTOCOL_VERSION` bump. The default when the
  bit is absent or false is the reference's inapplicable-default empty string,
  with no request sent.
- **Grill:** required — [notes](grill-notes/0037-sql-user-name-forwarding-grill-notes.md)

## Context

`SQLGetInfo` "returns general information about the driver and data source
associated with a connection"
([SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)).
The reference's Information Types table defines `SQL_USER_NAME` (ODBC 1.0,
other character) verbatim:

> SQL\_USER\_NAME | 1.0 | A character string with the name used in a
> particular database, which can be different from the login name.

The numeric InfoType id 47 and the `other char` output format come from the
Windows SDK headers (`um/sqlext.h`), as recorded in the phase-4 spec's Defined
InfoTypes catalog (`docs/test-specs/phase-4/sql-get-info.md:523`). The
reference's default-value table gives a character string that is not `"Y"` or
`"N"` the empty string when the information type does not apply.

The host today:

- `defined_format(47)` is `InfoFormat::Text` (`sdk/src/odbc/info.rs:275`), but
  47 is not in `host_value`/`capability_value` and not in
  `INFO_OVERRIDE_NAMES`, so `get_info` falls to `InfoFormat::Text.default_value()`
  = `Text("")`.
- `is_host_owned(47)` is false, so the FFI adapter requires an open connection:
  `SQL_ERROR`/`08003` on an allocated-but-never-connected DBC and after a later
  disconnect, as for every non-host-owned value.
- `forward` (`sdk/src/odbc/info.rs:794`) forwards only `SQL_DBMS_NAME` (17) and
  `SQL_DBMS_VER` (18), both as text, cached per connection. `SQL_TXN_CAPABLE`
  (46) has its own capability-gated numeric path (`txn_capable`,
  `sdk/src/odbc/info.rs:844`).
- `SQL_USER_NAME` has no override name, so `SqlGetInfo.SQL_USER_NAME` is
  ignored.

The value is connection-scoped and data-source-dependent: the reference says
it is "the name used in a particular database, which can be different from the
login name". A sidecar that authenticates with a token (for example a JWT
user-login token whose `preferred_username` differs from the connection-string
UID) or maps a login to a database role is the only party that can answer it.
The host cannot derive it from the connection string.

The existing wire and capability machinery already supports the shape:

- **`get_info` request and reply.** `proto/connection.proto` defines
  `GetInfoRequest { connection_id, info_type }` and `GetInfoResponse {
  success, sql_state, error_message, oneof value { string text = 4; int64
  number = 5; }, diagnostics }`. `get_info` is a governed request
  (`crates/flex-odbc-proto/build.rs` `GOVERNED` includes `"get_info"`), and
  `crates/flex-odbc-server/src/authorization.rs` already extracts its
  `connection_id`; no classification, authorization, or `ServerConfig` change
  is needed.
- **Capability negotiation.** Additive optional behavior is negotiated by
  `HelloRequest`/`HelloResponse` bits with no version bump (ADR 0019;
  `docs/developer/sidecar-guide.md` §5). `SidecarCapabilities`
  (`sdk/src/sidecar.rs:113`) copies the response bits once at handshake; a
  proto3 `false`/absent bit is "not advertised"; a sidecar that does not
  advertise a bit never receives the gated request.
- **Mock and samples.** The mock answers `get_info` 17/18 and 46 and `HYC00`
  for anything else (`test-harness/src/bin/mock_sidecar/mod.rs:4227`),
  advertises its hello bits at `:3819`, and reports each request by name
  (`request_name` maps `GetInfo(_)` to `"get_info"`). The Rust, C#, and Java
  samples answer 17/18 and `HYC00` for anything else and build their hello in
  `samples/rust-sample/src/view/response_factory.rs`,
  `samples/csharp-sample/src/View/ResponseFactory.cs`, and
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java`.

### Why not the two mechanisms in the originating request

The originating request (from the flex-odbc-trino sidecar) proposed forwarding
InfoType 47 unconditionally and treating a sidecar `HYC00` as the fallback, or
alternatively adding a hello capability bit. It also proposed consulting the
hello `get_info_values` advertisement before the sidecar value.

- **Unconditional forwarding with `HYC00` fallback is rejected.** ADR 0027
  decision 1 rejects an unconditional probe with a sidecar `HYC00` treated as
  "not supported". The in-repo mock and the three samples answer `HYC00` for
  InfoType 47; the originating flex-odbc-trino sidecar already answers 47, but
  an unconditional probe would still send a request to every old sidecar that
  does not implement it and would have to interpret a sidecar error as implicit
  negotiation. Error-based negotiation masks real failures and violates the
  capability-gated additive evolution rule (ADR 0019, ADR 0026).
- **The hello `get_info_values` advertisement does not apply.** ADR 0027
  decision 1 and ADR 0028 limit `HelloResponse.get_info_values` to
  environment-scoped capability values the host would otherwise default.
  `hello` precedes connect and is environment-scoped, while `SQL_USER_NAME` is
  connection-scoped (it depends on the connection's authentication material).
  ADR 0027 explicitly forbids carrying a connection-scoped data-source value in
  `hello`; the same objection applies to `SQL_USER_NAME`. A hello entry for 47
  is therefore ignored (non-advertisable), and the precedence chain has no
  advertisement step.

## Decision

### 1. Mechanism: a `HelloResponse` capability bit gating the existing `get_info` request

Add one capability bit to the existing `hello` exchange:

- `HelloResponse.supports_user_name = 24` — the sidecar answers `get_info`
  with `info_type = 47` with the connection's `SQL_USER_NAME` value. Field 23
  is claimed by the pending ADR 0036 draft (`supports_transactions`); field 22
  is `supports_parameter_arrays`. The host sets no `HelloRequest` bit: no new
  request body is introduced, the sidecar's response bit is the only gate,
  mirroring `supports_txn_capable` (19).

The bit advertises a **reporting capability**, not authentication behavior:
"this sidecar answers `get_info` InfoType 47 with the connection's
`SQL_USER_NAME` value". The value itself rides the existing connection-scoped
`get_info` request with `info_type = 47` and the existing text
`GetInfoResponse.text` arm; there is no new request or response message, no
new `Request.body` entry, no `build.rs` classification change, no
`authorization.rs` change, and no `ServerConfig` flag. Advertising is the hello
handler's choice, exactly as for `supports_txn_capable`.

The host sends `get_info` InfoType 47 only when the connected sidecar
advertised `supports_user_name = true`. A proto3 `false` or absent bit is the
absence semantics: an old sidecar omits field 24, so the host uses the fallback
below and sends no request; an old host ignores field 24 and never sends
InfoType 47. No `PROTOCOL_VERSION` bump, no required behavior, and no change to
any existing request.

### 2. Host value path: precedence, reply validation, cache, fallback

The value source precedence, highest first:

1. **Per-driver ODBCINST `SqlGetInfo.SQL_USER_NAME` override.** Existing
   registry spelling, case-insensitivity, empty-as-absent, malformed-as-absent,
   and alias rules apply; the payload is literal text at the InfoType's `Text`
   format (an empty value is absent, so an override cannot force the empty
   string; the override is per-driver, so it applies to every connection under
   the resolved driver key). `SQL_USER_NAME` joins `INFO_OVERRIDE_NAMES`: the
   table grows from 77 to 78 spellings and its distinct-id set from 72 to 73
   (the tree at Slice 1 landing; ADR 0031 Slice 1 has not landed — if it lands
   first the counts are 80 → 81 spellings and 75 → 76 distinct ids, and the
   test asserts the tree's actual counts). The "override names are the
   host-owned set plus `SQL_TXN_CAPABLE`" invariant becomes "the host-owned set
   plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`". The override map is snapshotted
   at `SQLAllocHandle(SQL_HANDLE_ENV)`; a registry change takes effect on a new
   environment. The override is consulted before the sidecar path and the
   fallback. It does not change `is_host_owned` or availability:
   `SQL_USER_NAME` still requires an open connection (`08003` on an
   allocated-but-never-connected DBC and after a later disconnect), the same
   as the value it replaces.
2. **Sidecar value.** When the environment has a connected sidecar that
   advertised `HelloResponse.supports_user_name = true`, the host sends
   `get_info` with `info_type = 47` through the existing forwarding path
   (`env.request_with_refresh` under the connection's
   `SQL_ATTR_CONNECTION_TIMEOUT` deadline, the same path and refresh handling
   as `SQL_DBMS_NAME`/`SQL_DBMS_VER` and `SQL_TXN_CAPABLE`) and returns the
   reply's text value.
3. **Host fallback.** When a connected DBC's sidecar did not advertise the bit
   (absent or false), return the reference's inapplicable-default empty string
   at the InfoType's `Text` format and send no request. A host-only environment
   cannot connect a DBC; an unconnected or disconnected DBC is
   `SQL_ERROR`/`08003` before `get_info` is reached, so it never reaches the
   fallback.
4. **Connector-side `SQLGetInfo` override** — last resort, implemented in
   flex-powerbi-connector outside this repository; unchanged.

Reply validation on the sidecar path is strict:

- `success = true` with `value = Text(s)` → `InfoValue::Text(s)`. Any text,
  including the empty string, is a valid `SQL_USER_NAME` reply.
- `success = true` with `value = Number(_)` or no value → `InfoError::Malformed`
  → `SQL_ERROR`/`HY000`, the same malformed reply policy as the text-forwarded
  mismatch today.
- `success = false` → `InfoError::Sidecar` → `SQL_ERROR` with the reply's
  SQLSTATE/diagnostics (an empty SQLSTATE becomes `HY000`), as today.
- Transport failure, timeout, or an unexpected response body → the existing
  mapping (`08S01`, `HYT01`, or `HY000`; a server failure is `HY000`), as
  today. `HYT01` is the `SQLGetInfo` reference row for a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline and the host's
  `ConnectionTimeoutExpired` mapping.

The first successful sidecar reply is cached on the `Connection` alongside the
DBMS name/version and `SQL_TXN_CAPABLE` cache (`DbmsCache` in
`sdk/src/odbc/handles/connection.rs`), reused on later calls without a request,
and cleared on disconnect/teardown, on reconnect, and on a transparent reopen
(`clear_dbms_cache` is called from the disconnect teardown, `release`, the
connect/reconnect path, and `restore_connections_on` after `set_connection_id`,
consistent with `connect.rs:580`). A failure or malformed reply caches nothing.
The override is consulted before the cache on every call. The database user is
fixed for the connection across an auth refresh (`request_with_refresh` on
`28000`), so the cache is not cleared on refresh.

**Privacy.** The host does not log the `SQL_USER_NAME` value; the sidecar must
not log the user name either. Diagnostics carry only the sidecar's own error
message. No SQL Server baseline scenario is added because a capture would
record a login name.

Availability and the C ABI are unchanged: `SQLGetInfo` and `SQLGetInfoW` share
the path; character output is UTF-16LE for the wide form with byte-counted
`BufferLength`/`StringLengthPtr`; the DBC must be open (`08003` before connect
and after a later disconnect); a null, freed, or stale handle is
`SQL_INVALID_HANDLE`; diagnostics are cleared on entry; an override does not
relax the connection rule. Slice 1 adds the `SQL_USER_NAME: SQLUSMALLINT = 47`
constant to `sdk/src/odbc/mod.rs` and replaces the literal `47` in
`defined_format` with the constant; the coder confirms the header value against
the local Windows SDK headers, as the phase-4 spec requires for the other ODBC
constants.

`SQL_USER_NAME` is not advertisable: it is not in `capability_value`, so
`advertisable_info_type(47)` is false and a hello `get_info_values` entry for
47 is ignored. It is not host-owned: `is_host_owned(47)` stays false.

**Sidecar contract.** The bit is environment-scoped, so it cannot express
per-connection availability; the reply carries that. A sidecar that advertises
`supports_user_name = true` answers every connected connection's `get_info`
InfoType 47 with `success = true` and `Text`: the connection's database user,
or the empty string when the connection has none (for example an anonymous
connection with no database user). It never answers `HYC00` for a connected
connection; the host treats any failure reply, including `HYC00`, as
`InfoError::Sidecar` → `SQL_ERROR` with the reply's SQLSTATE. A sidecar that
knows the database user must advertise the bit; the host fallback below is the
reference's inapplicable-default empty string, not a truthful value for a
connected data source, and is recorded as a documented deviation in
`docs/deferred/open.md`.

For the originating flex-odbc-trino sidecar the expected values are: JWT
user-login token → the token's `preferred_username`; JWT client-credentials →
the service-account user; Basic auth → the authenticated user; Anonymous → the
connection user (or the sidecar's default). `SELECT current_user` and
`SQLGetInfo(SQL_USER_NAME)` agree because both read the same database user.
Those auth-mode acceptance criteria are verified in the flex-odbc-trino
sidecar's own tests; the host and mock tests in this repository cover the
forwarding mechanism (configurable value, empty reply, override, cache,
failure, malformed, fallback).

### 3. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3819`) sets `supports_user_name` from a helper in
    `handlers/info.rs` next to `txn_capable_advertised`: advertised by default,
    withheld by `MOCK_SIDECAR_WITHHOLD_USER_NAME=1` so the fallback path stays
    testable.
  - The `get_info` dispatch (`mod.rs:4227`) answers a connected InfoType 47
    with a text reply carrying the fixture value. The per-InfoType fixture
    switches, checked before the value/default arm and taking precedence over
    the global `get-info-fail`/`get-info-malformed` modes for InfoType 47, are:
    - `MOCK_SIDECAR_USER_NAME=<text>` — the text answered; default
      `"mock_user"`. The switch reads `std::env::var` directly (not the
      empty-filtering `env_var` helper) so `MOCK_SIDECAR_USER_NAME=` expresses
      an empty-string reply;
    - `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE=<state>` (with optional
      `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE`) — a failure reply with that
      SQLSTATE; tests assert the exact SQLSTATE the mock returns;
    - `MOCK_SIDECAR_USER_NAME_MALFORMED=<number|missing>` — a success reply
      with a numeric value or no value, each of which the host must reject as
      `HY000`.
    A `handlers/info.rs` helper builds the text reply beside `info_text`,
    `info_failure`, and `info_malformed`.
  - `request_name` already maps `GetInfo(_)` to `"get_info"`; tests assert the
    report line's presence on the advertised path and its absence on the
    withheld path.
  - The five switches (`MOCK_SIDECAR_WITHHOLD_USER_NAME`,
    `MOCK_SIDECAR_USER_NAME`, `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE`,
    `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE`, `MOCK_SIDECAR_USER_NAME_MALFORMED`)
    join the `EnvGuard` cleanup list at `test-harness/src/lib.rs:414-462` that
    removes every `MOCK_SIDECAR_*` variable before spawning a sidecar.
- **Server crate.** `get_info` is already governed and `authorization.rs`
  already extracts `connection_id`; there is no classification, authorization,
  generated-operation, or `ServerConfig` change. The exhaustive
  `HelloResponse` literal in `crates/flex-odbc-server/src/tests.rs:169` gains
  `supports_user_name: false`; the capability-copy test lives in
  `sdk/src/sidecar.rs`.
- **Samples.** The Rust sample adds `supports_user_name: false` to its
  `HelloResponse` literal (`samples/rust-sample/src/view/response_factory.rs`);
  its CSV backend keeps returning `HYC00` for 47 (unreachable while the bit is
  false). The C# and Java samples regenerate the proto bindings; the new field
  defaults to false and their `GetInfo` handlers are unchanged. A sample
  advertises the bit and answers 47 only when its backend has a database user
  to report.
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`):
    `sqlgetinfo_name_parses_to_info_type` changes the invariant to the
    host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME` (73 distinct ids,
    78 spellings on the current tree; the test asserts the tree's actual
    counts); new tests cover the `SqlGetInfo.SQL_USER_NAME` parse (literal text
    accepted, empty absent), override precedence over the sidecar value and the
    fallback, availability unchanged, fallback without the bit (empty string,
    no request), advertised + text reply, advertised + empty-string reply
    (cached, no second request), number/missing → `Malformed`, failure mapping,
    the cache (hit, miss, clear on disconnect and on reopen), and that a hello
    advertisement entry for 47 is ignored.
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the default
    mock returns `"mock_user"` and sends `get_info` (report line present); the
    withheld bit (`MOCK_SIDECAR_WITHHOLD_USER_NAME=1`) on a connected DBC
    returns the empty string with no request; `MOCK_SIDECAR_USER_NAME=alice`
    returns `"alice"`; `MOCK_SIDECAR_USER_NAME=` (empty) returns the empty
    string and caches it (no second request); `SqlGetInfo.SQL_USER_NAME=bob`
    beats the mock's value; the override on an unconnected DBC is `08003`;
    malformed (`number`, `missing`) is `HY000`; the failure switch maps its
    configured SQLSTATE; `08003` before connect, after disconnect, and on a
    host-only environment; `SQLGetInfoW` returns the UTF-16LE text; a cached
    second call sends no second request; disconnect/reconnect clears the cache
    (a new request is sent after reconnect).
  - ABI (`sdk/abi-tests/tests/connect.rs`): override precedence and `08003`
    availability for `SQL_USER_NAME`, alongside the existing override tests.
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloResponse.supports_user_name` field 24 (tag `(24 << 3) | 0 = 192`,
    varint `0xC0 0x01`; encoded `[0xC0, 0x01, 0x01]`), absent decodes false,
    the default reply adds no bytes; this ADR does not claim field 23 (ADR
    0036 claims it as `HelloResponse.supports_transactions`), and field 24 was
    the next free field when this ADR landed; the
    schema compatibility guard (`PROTO_COMPAT_BASE=main; cargo test -q -p
    flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain `supports_user_name`:
    `sdk/src/ipc/grpc.rs`, `sdk/src/odbc/connect.rs`,
    `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/env.rs`,
    `crates/flex-odbc-server/src/tests.rs`,
    `test-harness/src/bin/mock_sidecar/mod.rs`,
    `test-harness/src/grpc_conformance.rs`, `tools/perf/src/mock/server.rs`,
    `samples/rust-sample/src/view/response_factory.rs`. The
    `SidecarCapabilities` literals use `..Default::default()` and need no
    edit; the struct and `From<&HelloResponse>` (`sdk/src/sidecar.rs`) add the
    field. The host hello (`sdk/src/sidecar.rs`) is unchanged.
  - `sdk/src/sidecar.rs` tests: the handshake copies the bit into
    `SidecarCapabilities`; a hello with the bit absent leaves it false.
  - Baseline (`tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`): no
    `SQL_USER_NAME` scenario is added by this change. The value is
    connection-scoped and the SQL Server capture would record the capture
    login, not a portable expectation; the host unit and SDK conformance tests
    pin both paths. A return-only scenario source can be added later with an
    operator re-capture if parity with `get_info_txn_capable` is wanted.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_user_name`, advertised only when InfoType 47 is answered
  truthfully) and §6 (`get_info` row notes InfoType 47 when advertised);
  `docs/developer/conformance-matrix.md` (SQLGetInfo and SQLGetInfoW rows:
  forwarded `SQL_USER_NAME` when advertised, the override, and the fallback);
  `docs/test-specs/phase-4/sql-get-info.md` (the contract note added by this
  ADR task, marked "effective with Slice 1 (ADR 0037)"); `docs/deferred/open.md`
  and `docs/deferred/archive/2026-12.md` (the fallback deviation entry). The
  wire-protocol and ODBC-behavior rule updates are delivered as an
  operator-applied draft under `docs/agent-changes/` if the implementation lane
  cannot write `.claude/`. No `test-data/expected` edit.

### 4. Staged implementation slices

- **Slice 0 — docs only.** ADR 0037, its grill notes, the phase-4 spec
  revision, and the `docs/deferred/open.md` fallback-deviation entry (the
  fixture commit, landing before the implementation commit; the amended
  sections are marked "effective with Slice 1 (ADR 0037)"). No proto, SDK,
  mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs.** One implementation commit: the shared files
  (`proto/driver.proto`, `sdk/src/sidecar.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/mod.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `HelloResponse.supports_user_name = 24`,
  `SidecarCapabilities.supports_user_name` and its handshake copy, the
  `SQL_USER_NAME` constant, the override name, the text forward/validate/cache/
  fallback path, the exhaustive literal updates, the tests above, and the
  docs. It does not change `SQL_DBMS_NAME`/`SQL_DBMS_VER`, `SQL_TXN_CAPABLE`,
  or any other InfoType.

## Consequences

- A sidecar that knows the connection's database user can report it through
  `SQLGetInfo(SQL_USER_NAME)`; old sidecars never receive InfoType 47 and keep
  the reference's empty-string default; an operator can override the value per
  driver.
- The wire change is one additive optional bool; no `PROTOCOL_VERSION` bump;
  `get_info` stays governed with no server-crate classification,
  authorization, or `ServerConfig` change.
- The host gains a text `get_info` forwarding path gated on the new bit, strict
  text reply validation, and a connection cache for the value; the cache is
  cleared on disconnect, reconnect, and transparent reopen.
- `SQL_USER_NAME` joins the override table; the "override names are the
  host-owned set plus `SQL_TXN_CAPABLE`" invariant becomes "the host-owned set
  plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`"; availability stays
  connection-required.
- `SQL_USER_NAME` stays non-advertisable: the hello `get_info_values` list
  remains environment-scoped capability values only.
- The mock, the server crate, and the Rust sample carry the new hello field;
  only the mock advertises it by default. The C# and Java samples regenerate
  the proto bindings and default the field to false.
- The flex-odbc-trino sidecar must advertise `supports_user_name = 24` and
  answer `get_info` InfoType 47 with its database user (for example
  `SELECT current_user`) before the host forwards the value; the host change
  alone leaves the empty-string fallback in place.

## Alternatives considered

- **Unconditional `get_info` probe, treating a sidecar `HYC00` as fallback.**
  Rejected: error-based negotiation; masks real failures; old sidecars would
  receive a request they do not implement; violates the capability-gated
  additive evolution rule (ADR 0019, ADR 0026; ADR 0027 decision 1).
- **A `HelloResponse` value field alone** (for example `optional string
  user_name = 24`). Rejected: `hello` is environment-scoped and precedes
  connect, while `SQL_USER_NAME` is connection-scoped (it depends on the
  connection's authentication material); ADR 0027 forbids carrying a
  connection-scoped data-source value in `hello`.
- **The hello `get_info_values` advertisement.** Rejected: ADR 0028 limits the
  advertisement to environment-scoped capability values; `SQL_USER_NAME` is
  connection-scoped and a hello entry for 47 is ignored.
- **A new `GetUserName` request/response body.** Rejected: `get_info` already
  exists for one connection-scoped text or numeric value; a new body
  duplicates the request/reply and adds a governed operation.
- **Host-derived value from the connection string UID.** Rejected: the
  reference says the database user "can be different from the login name"; a
  token-authenticated or role-mapped connection has no host-visible database
  user.
- **Keep the empty-string default and do not forward.** Rejected: the
  reference defines the value as the database user; a sidecar that knows it
  cannot report it, and the originating flex-odbc-trino sidecar already answers
  InfoType 47.
- **Take `HelloResponse` field 23.** Rejected: the pending ADR 0036 draft
  claims field 23 (`supports_transactions`); field 24 avoids a collision.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The flex-odbc-trino sidecar advertises `supports_user_name = 24` and answers
  `get_info` InfoType 47 with its database user; the host change alone leaves
  the empty-string fallback in place.
- A return-only `get_info_user_name` scenario source with an operator
  re-capture can be added later if baseline parity with
  `get_info_txn_capable` is wanted; this change adds none.
