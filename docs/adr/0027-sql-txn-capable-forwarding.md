# 0027 — Forward SQL_TXN_CAPABLE through a capability-gated get_info request

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`
- **Date:** 2026-12-20
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0007 (gRPC transport, governed
  requests, additive evolution), ADR 0012 (attribute pass-through; autocommit
  and transaction isolation are forwarded raw), ADR 0017 (reserved-field and
  stage-2 removal precedent), ADR 0019 (capability-gated additive request
  precedent), ADR 0022 (the pending `HelloResponse.supports_raw_sql = 17`
  draft), ADR 0023 (the pending server SDK router and its
  `Capabilities`/hello mapping), ADR 0024 (the pending client seam and
  `SidecarCapabilities`), ADR 0026 (the pending type-info request and
  `HelloResponse.supports_type_info = 18`), `docs/deferred/open.md`
  `DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d` and
  `DEF-2026-12-15-sidecar-hello-capability-advertisement-f`,
  `docs/deferred/archive/2026-12.md` (the entries' detail),
  `docs/compliance/agreed-findings.md` C4-2/H2 and X1,
  `docs/test-specs/phase-4/sql-get-info.md`,
  `docs/test-specs/phase-5/sql-end-tran.md`,
  `docs/test-specs/phase-10/type-binding-conformance.md`,
  `docs/developer/sidecar-guide.md` §5–§6,
  `docs/developer/conformance-matrix.md`,
  `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/handles/connection.rs`,
  `sdk/src/odbc/mod.rs`, `sdk/src/sidecar.rs`, `proto/driver.proto`,
  `proto/connection.proto`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-server/src/authorization.rs`,
  `crates/flex-odbc-server/src/service.rs`, `test-harness/src/lib.rs`,
  `test-harness/src/bin/mock_sidecar/`, the three samples
- **Amends:** the phase-4 SQLGetInfo spec's per-driver override rule that
  `SQL_TXN_CAPABLE` is a defaulted row without an override name (it joins
  `INFO_OVERRIDE_NAMES`, and its payload is validated against the five
  `SQL_TC_*` values rather than the generic 0–65535 range), its precedence
  chain (ODBCINST override > sidecar value > host fallback > connector-side
  override), its "Capability defaults"/"Conflicts" note that
  `SQL_TXN_CAPABLE` (46) stays at the inapplicable default (it becomes a
  capability-gated forwarded value, with the `SQL_SQL_CONFORMANCE` tension
  still recorded), and required override tests #1 and #10 that name
  `SQL_TXN_CAPABLE` as non-overridable. The phase-4 spec revision is this
  task's Slice 0 fixture commit and lands before the ADR commit; its new
  contract sections are marked "effective with Slice 1 (ADR 0027)". The
  phase-10 F6 note in
  `docs/test-specs/phase-10/type-binding-conformance.md` that
  `SQL_TXN_CAPABLE` is unchanged is a slice-scoped record and is not edited by
  this task; the phase-4 spec carries the forwarding contract. No accepted ADR
  decision is rewritten: ADR 0012's raw attribute forwarding and the host's
  autocommit/`SQLEndTran` behavior are unchanged.
- **Wire impact:** additive. One new optional capability bit,
  `HelloResponse.supports_txn_capable = 19` (field 17 is claimed by the pending
  ADR 0022 draft, field 18 by the pending ADR 0026 draft); no new request or
  response message. The value rides the existing connection-scoped `get_info`
  request (`Request.get_info = 23` at `proto/driver.proto:40`; messages at
  `proto/connection.proto:33-48`) with `info_type = 46` and the existing
  `GetInfoResponse.number` arm. No `PROTOCOL_VERSION` bump. The default when
  the bit is absent or false is `SQL_TC_NONE` (0), with no request sent.
- **Grill:** required — [notes](grill-notes/0027-sql-txn-capable-forwarding-grill-notes.md)

## Context

`SQLGetInfo` "returns general information about the driver and data source
associated with a connection"
([SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17);
the phase-4 spec's
[Reference digest](https://github.com/flex-connect/flex-odbc/blob/main/docs/test-specs/phase-4/sql-get-info.md)
is the repository's verbatim extract). The reference page's Information Types
table defines `SQL_TXN_CAPABLE` (ODBC 1.0, `SQLUSMALLINT`) as "An SQLUSMALLINT
value describing the transaction support in the driver or data source", with
`SQL_TC_NONE` = "Transactions not supported" and the five values
`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2, `SQL_TC_DDL_COMMIT` 3,
`SQL_TC_DDL_IGNORE` 4. The numeric InfoType id 46 and the `SQL_TC_*` values
come from the Windows SDK headers (`um/sqlext.h`, as recorded in the phase-4
spec's Defined InfoTypes catalog; the Learn table gives names, versions, and
descriptions, not numeric ids). The same row carries the sentence, verbatim:

> (Because support of transactions is mandatory in SQL-92, a SQL-92
> conformant driver [any level] will never return SQL_TC_NONE.)

`SQL_TXN_CAPABLE` is defined at 2 bytes and is not a host-owned value.

**The InfoType id is 46, not 26.** The task record and the deferred entry's
prose say "InfoType 26"; InfoType 26 is `SQL_DEFAULT_TXN_ISOLATION`
(`SQLUINTEGER`, plain default 0). Compliance finding X1 records the mislabel
at `sdk/src/odbc/info.rs:1201-1202` (now `:1262`, the comment
"SQL_TXN_CAPABLE (26)") and says to fix the wording when next touched; this
ADR extends that correction to the current comment and to the
`get_info(connection, 26)` assertion beside it, which tests InfoType 26, not
46. This ADR addresses InfoType 46 only; `SQL_DEFAULT_TXN_ISOLATION` (26) and
`SQL_TXN_ISOLATION_OPTION` (72) stay at their defined defaults, owned by the
transaction-policy decision below.

The host today:

- `defined_format(46)` is `InfoFormat::SmallInt`
  (`sdk/src/odbc/info.rs:250`); 46 is not in `host_value`/`capability_value`
  and not in `INFO_OVERRIDE_NAMES` (`:276`), so `get_info` (`:105`) falls to
  `InfoFormat::SmallInt.default_value()` = `SmallInt(0)` = `SQL_TC_NONE`.
- `is_host_owned(46)` is false, so the FFI adapter
  (`sdk/src/odbc/ffi/connection.rs:506`, availability at `:524-526`) requires
  an open connection: `SQL_ERROR`/`08003` on an allocated-but-never-connected
  DBC and after a later disconnect, as for every non-host-owned value (the
  reference: "All calls to SQLGetInfo require an open connection, except when
  the InfoType is SQL_ODBC_VER").
- `forward` (`sdk/src/odbc/info.rs:674`) forwards only `SQL_DBMS_NAME` (17)
  and `SQL_DBMS_VER` (18), both as text, cached per connection. A numeric
  `GetInfoResponse.number` reply is currently `InfoError::Malformed`
  (`HY000`).
- `SQL_TXN_CAPABLE` has no override name, so `SqlGetInfo.SQL_TXN_CAPABLE` is
  ignored; the spec's per-driver override section
  (`docs/test-specs/phase-4/sql-get-info.md` "Per-driver ODBCINST override")
  lists it as the example of a defaulted row without an override name.
- The phase-4 spec's "Conflicts / pending" records that the host advertises
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` (`sdk/src/odbc/info.rs:642`)
  while `SQL_TXN_CAPABLE` (46), `SQL_TXN_ISOLATION_OPTION` (72),
  `SQL_SUBQUERIES` (95), and `SQL_UNION` (96) stay at 0.

The existing wire and capability machinery already supports the shape:

- **`get_info` request and reply.** `proto/connection.proto:33-48`:
  `GetInfoRequest { connection_id, info_type }` and `GetInfoResponse {
  success, sql_state, error_message, oneof value { string text = 4; int64
  number = 5; }, diagnostics }`. The numeric arm exists and is unused by the
  host. `get_info` is a governed request (`crates/flex-odbc-proto/build.rs:4`,
  `GOVERNED` includes `"get_info"`), and
  `crates/flex-odbc-server/src/authorization.rs:174` already extracts its
  `connection_id`; no classification or authorization change is needed.
  `ServerConfig` overrides only `supports_cancel` in the hello reply
  (`crates/flex-odbc-server/src/service.rs:200`); every other capability is
  the handler's hello response.
- **Capability negotiation.** Additive optional behavior is negotiated by
  `HelloRequest`/`HelloResponse` bits with no version bump (ADR 0019;
  `docs/developer/sidecar-guide.md` §5). `SidecarCapabilities`
  (`sdk/src/sidecar.rs:107`) copies the response bits once at handshake
  (`:146`); a proto3 `false`/absent bit is "not advertised"; a sidecar that
  does not advertise a bit never receives the gated request. `HelloResponse`
  uses fields 1–16; field 12 is reserved (ADR 0017); field 17 is claimed by
  the pending ADR 0022 draft (`supports_raw_sql`), field 18 by the pending
  ADR 0026 draft (`supports_type_info`), so field 19 is next free.
- **Mock and samples.** The mock answers `get_info` 17/18 and `HYC00` for
  anything else (`test-harness/src/bin/mock_sidecar/mod.rs:4081`), advertises
  its hello bits at `:3661`, and reports each request by name (`request_name`
  at `:1841` maps `GetInfo(_)` to `"get_info"`). The Rust, C#, and Java samples
  likewise answer 17/18 and `HYC00` for anything else
  (`samples/rust-sample/src/backend/csv_backend.rs:678`,
  `samples/csharp-sample/src/Backend/CsvBackend.cs:714`,
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/WireBackend.java:1439`)
  and build their hello in `samples/rust-sample/src/view/response_factory.rs:218`,
  `samples/csharp-sample/src/View/ResponseFactory.cs:178`, and
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java:144`.

The transaction behavior around the value is inconsistent and is a separate
decision:

- `SQLEndTran` is a host no-op (`sdk/src/odbc/handles/connection.rs:240`,
  "The host is autocommit-only"; the reference's SQLEndTran rule is at
  [SQLEndTran function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlendtran-function?view=sql-server-ver17));
  `SQL_ATTR_AUTOCOMMIT` (102) and `SQL_ATTR_TXN_ISOLATION` (108) are forwarded
  raw under ADR 0012 (see
  [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
  and [Auto-Commit Mode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/auto-commit-mode?view=sql-server-ver17)).
  The mock and the Java sample accept only `SQL_AUTOCOMMIT_ON` and
  `SQL_TXN_READ_COMMITTED` and refuse `SQL_AUTOCOMMIT_OFF` or another
  isolation level with `HYC00`
  (`test-harness/src/bin/mock_sidecar/handlers/attributes.rs:249`, `:272`;
  `WireBackend.java:1966`, `:1988`); the Rust and C# CSV starters refuse
  every connection attribute with `HYC00`
  (`samples/rust-sample/src/backend/csv_backend.rs:655-676`,
  `samples/csharp-sample/src/Backend/CsvBackend.cs:397`). The shipped driver
  and sidecars are therefore autocommit-only today, and `SQL_TC_NONE` is the
  truthful report for them, while the deferred entry notes that the samples'
  backends (H2, SQL Server) do support transactions and the report therefore
  understates the data source.
- Compliance finding C4-2/H2 records the disagreement between autocommit,
  `SQLEndTran`, `SQL_TXN_CAPABLE`, and the `SQL_SC_SQL92_ENTRY` claim. Its
  two candidate designs (an autocommit-only host gate, or real transactions
  with an `EndTran` RPC and a transaction capability) both reverse ADR 0012
  decision 3 and need their own ADR; no task is queued for it yet.

The deferred entries ask for two related decisions:
`DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d` asks for a
forwarding decision (`get_info` extension or `HelloResponse` capability bit)
with an ADR, and `DEF-2026-12-15-sidecar-hello-capability-advertisement-f`
asks for a general hello advertisement for host-owned SQLGetInfo values
(queued as the `hello-capability-adr` task, which depends on this task and
must extend this decision if it already decides a `HelloResponse` capability
mechanism). This task changes no protocol and adds no request.

## Decision

### 1. Mechanism: a `HelloResponse` capability bit gating the existing `get_info` request (both)

Add one capability bit to the existing `hello` exchange:

- `HelloResponse.supports_txn_capable = 19` — the sidecar answers `get_info`
  with `info_type = 46` with the connection's `SQL_TXN_CAPABLE` value. Field
  19 is next free; field 17 is left for the pending ADR 0022 draft and field
  18 for the pending ADR 0026 draft. If either draft is rejected, its field
  simply stays unused. The host sets no `HelloRequest` bit: no new request
  body is introduced, the sidecar's response bit is the only gate, mirroring
  `supports_wide_decimal` (16) and the pending `supports_raw_sql` (17); the
  host sends InfoType 46 only after the sidecar advertised the bit, so the
  sidecar already knows the host supports the numeric reply.

The bit advertises a **reporting capability**, not transaction execution: "this
sidecar answers `get_info` InfoType 46 with the connection's true
`SQL_TXN_CAPABLE` value". The value itself rides the existing connection-scoped
`get_info` request with `info_type = 46` and the existing numeric
`GetInfoResponse.number` arm; there is no new request or response message, no
new `Request.body` entry, no `build.rs` classification change, no
`authorization.rs` change, and no `ServerConfig` flag. Advertising is the
hello handler's choice, exactly as for enumeration and wide decimal.

The host sends `get_info` InfoType 46 only when the connected sidecar
advertised `supports_txn_capable = true`. A proto3 `false` or absent bit is the
absence semantics: an old sidecar omits field 19, so the host uses the fallback
below and sends no request; an old host ignores field 19 and never sends
InfoType 46. No `PROTOCOL_VERSION` bump, no required behavior, and no change to
any existing request.

Why both a capability bit and the `get_info` extension:

- **`get_info` alone (an unconditional probe, with a sidecar `HYC00` treated
  as "not supported")** is rejected: every existing sidecar answers `HYC00`
  for InfoType 46, so the host would either return `SQL_ERROR`/`HYC00` instead
  of the `SQL_SUCCESS`/`SQL_TC_NONE` fallback or have to interpret a sidecar
  error as implicit negotiation. Error-based negotiation masks real failures
  and violates the capability-gated additive evolution rule (ADR 0019,
  ADR 0026).
- **A `HelloResponse` boolean capability bit alone** is rejected: a boolean
  cannot express the five `SQL_TC_*` values; a `supports_transactions` flag
  would only let the host guess a value it has no basis for.
- **A `HelloResponse` value field alone** (for example `optional uint32
  txn_capable = 19`) is rejected: `hello` is environment-scoped and precedes
  connect, while `SQL_TXN_CAPABLE` is a connection-scoped data-source property
  (the reference describes the driver or data source "associated with a
  connection"; SQLGetInfo takes a connection handle; the host caches forwarded
  values per connection). The existing hello fields are sidecar implementation
  capabilities, not data-source values, and the queued `hello-capability-adr`
  owns the environment-scoped advertisement of host-owned values.
- **Both** — the bit gates the request and the connection-scoped reply carries
  the exact value — keeps the wire change to one additive optional bool and
  uses the existing governed request.

Relationship to the queued `hello-capability-adr`
(`DEF-2026-12-15-sidecar-hello-capability-advertisement-f`): this bit is the
first `HelloResponse` capability advertisement tied to a SQLGetInfo InfoType.
That ADR extends this decision instead of duplicating it: it reuses this bit
or explicitly supersedes it, and it does not add a second independent gate for
`SQL_TXN_CAPABLE`. It must **not** carry `SQL_TXN_CAPABLE` (or another
data-source value) in `hello`: `hello` precedes connect and is
environment-scoped, while `SQL_TXN_CAPABLE` is connection-scoped; the same
objection applies to any data-source value (for example DBMS name/version).
Its environment-scoped advertisement is limited to driver/implementation
values the host would otherwise default, and that ADR owns the scope decision
for every other value.

**Relationship to the H2 transaction-policy ADR (C4-2).** The H2 ADR owns the
final transaction capability shape, including any execution capability (for
example a `supports_transactions` bit gating autocommit OFF and `SQLEndTran`
forwarding). It may redefine, extend, or reserve `supports_txn_capable`
following ADR 0017's stage-2 precedent, but it must not add a second
independent gate for `SQL_TXN_CAPABLE`. This ADR's bit is the reporting gate;
Slice 1 lands only that gate and the host forwarding path, with only the mock
advertising (and only in a fixture mode for non-zero values). No real sidecar
advertises a non-`NONE` value until H2 forwards transaction control.

If the pending ADR 0023 server router or ADR 0024 client seam lands first,
this bit extends their capability surface; whichever lands second reconciles
all current `HelloResponse` bits plus `supports_txn_capable` (ADR 0023's draft
`Capabilities` struct currently omits `supports_enumeration`, `supports_set_pos`,
`supports_auth_config`, and `supports_auth_refresh`, so the reconciliation
covers those as well).

### 2. Host value path: precedence, reply validation, cache, fallback

The value source precedence, highest first:

1. **Per-driver ODBCINST `SqlGetInfo.SQL_TXN_CAPABLE` override.** Existing
   registry spelling, case-insensitivity, empty-as-absent, malformed-as-absent,
   and alias rules apply; the payload is ASCII decimal at the InfoType's
   `SmallInt` format (`SQLUSMALLINT`) and must be one of the five
   `SQL_TC_*` values (0–4). A payload outside 0–4 (for example 5 or 65535) is
   malformed and ignored, so the built-in value applies with no SQLSTATE, like
   every other malformed override. `SQL_TXN_CAPABLE` joins
   `INFO_OVERRIDE_NAMES` (76 → 77 spellings; the distinct-id set grows
   71 → 72, since five ODBC 2.0 alias pairs share ids; the "override names are
   exactly the host-owned set" invariant becomes "the host-owned set plus
   `SQL_TXN_CAPABLE`"). The override is consulted before the sidecar path and
   the fallback. It does not change `is_host_owned` or availability:
   `SQL_TXN_CAPABLE` still requires an open connection (`08003` on an
   allocated-but-never-connected DBC and after a later disconnect), the same
   as the value it replaces.
2. **Sidecar value.** When the environment has a connected sidecar that
   advertised `HelloResponse.supports_txn_capable = true`, the host sends
   `get_info` with `info_type = 46` through the existing forwarding path
   (`env.request_with_refresh` under the connection's
   `SQL_ATTR_CONNECTION_TIMEOUT` deadline, the same path and refresh handling
   as `SQL_DBMS_NAME`/`SQL_DBMS_VER`) and returns the reply's numeric value.
3. **Host fallback.** When a connected DBC's sidecar did not advertise the
   bit (absent or false), return `SQL_TC_NONE` (0) at 2 bytes and send no
   request. This is the reference's defined `SQL_TC_NONE` answer ("Transactions
   not supported") for an autocommit-only driver, not the inapplicable-default
   table. A host-only environment cannot connect a DBC; an unconnected or
   disconnected DBC is `SQL_ERROR`/`08003` before `get_info` is reached, so it
   never reaches the fallback.
4. **Connector-side `SQLGetInfo` override** — last resort, implemented in
   flex-powerbi-connector outside this repository; unchanged.

Reply validation on the sidecar path is strict:

- `success = true` with `value = Number(n)` and `0 <= n <= 4` →
  `InfoValue::SmallInt(n as SQLUSMALLINT)`. The wire value is the raw ODBC
  `SQLUSMALLINT` value (`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2,
  `SQL_TC_DDL_COMMIT` 3, `SQL_TC_DDL_IGNORE` 4), not a new enum. If a future
  ODBC version adds a value, the host's accepted set grows; the wire does not
  change.
- `success = true` with `value = Text`, no value, or `Number(n)` outside
  0..=4 → `InfoError::Malformed` → `SQL_ERROR`/`HY000`, the same malformed
  reply policy as the text-forwarded mismatch today.
- `success = false` → `InfoError::Sidecar` → `SQL_ERROR` with the reply's
  SQLSTATE/diagnostics (an empty SQLSTATE becomes `HY000`), as today.
- Transport failure, timeout, or an unexpected response body → the existing
  mapping (`08S01`, `HYT00`, or `HY000`; a server failure is `HY000`), as
  today.

The override and the wire reply share one accepted set (0–4): an out-of-set
override is malformed-as-absent, and an out-of-set reply is `Malformed`/`HY000`.
The phase-4 spec's override payload section records this `SQL_TXN_CAPABLE`
exception to the generic "not validated against the enumerated value set"
rule.

The first successful sidecar reply is cached on the `Connection` alongside the
DBMS name/version cache (`sdk/src/odbc/handles/connection.rs`, `DbmsCache` at
`:55`, cleared on disconnect/teardown at `:296`), reused on later calls without
a request, and cleared on disconnect/teardown. A failure or malformed reply
caches nothing. The override is consulted before the cache on every call.

Availability and the C ABI are unchanged: `SQLGetInfo`
(`sdk/src/odbc/ffi/connection.rs:433`) and `SQLGetInfoW` (`:467`) share the
path; numeric output is 2 bytes with `StringLengthPtr` 2 and ignores
`BufferLength`; the DBC must be open (`08003` before connect and after a later
disconnect); a null, freed, or stale handle is `SQL_INVALID_HANDLE`;
diagnostics are cleared on entry; an override does not relax the connection
rule. Slice 1 adds the `SQL_TXN_CAPABLE: SQLUSMALLINT = 46` constant and the
five `SQL_TC_*` constants (`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2,
`SQL_TC_DDL_COMMIT` 3, `SQL_TC_DDL_IGNORE` 4, from `um/sqlext.h`) to
`sdk/src/odbc/mod.rs` and replaces the literal `46` in `defined_format` with
the constant; the coder confirms the header values against the local Windows
SDK headers, as the phase-4 spec requires for the other ODBC constants.

No change is made to `SQL_SQL_CONFORMANCE`, `SQLEndTran`, `SQL_ATTR_AUTOCOMMIT`,
`SQL_ATTR_TXN_ISOLATION`, `SQL_DEFAULT_TXN_ISOLATION` (26), or
`SQL_TXN_ISOLATION_OPTION` (72).

### 3. Conformance boundary: the SQL-92 tension and the transaction-policy ADR

The reference says an SQL-92 conformant driver never returns `SQL_TC_NONE`;
the host advertises `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY`
(`sdk/src/odbc/info.rs:642`) and, with the fallback, still returns
`SQL_TC_NONE`. That contradiction is compliance C4-2/H2. This ADR decides only
how the host obtains and reports `SQL_TXN_CAPABLE`; it does not decide
transaction execution or the conformance claim. The fallback stays
`SQL_TC_NONE` because the host has no transaction control (`SQLEndTran` is a
no-op; the shipped sidecars refuse `SQL_AUTOCOMMIT_OFF`), so claiming
`SQL_TC_DML` or `SQL_TC_ALL` from the host side would be false. The phase-4
spec revision records this dynamic tension explicitly: the host constant
remains `SQL_SC_SQL92_ENTRY`, the forwarded value can be 0–4 when a sidecar
advertises, and the companion InfoTypes 72/95/96 stay at 0 until H2 decides.

The sidecar contract follows from the bit's meaning:

- A sidecar advertises `supports_txn_capable = true` only when it answers
  `get_info` InfoType 46 with the connection's true `SQL_TXN_CAPABLE` value.
- Because the host's `SQLEndTran` is a no-op until H2, a real sidecar must not
  advertise a non-`NONE` value until the H2 ADR forwards transaction control
  (autocommit OFF, commit, rollback); an autocommit-only sidecar either leaves
  the bit false (host fallback `SQL_TC_NONE`) or advertises it and answers
  `SQL_TC_NONE`. The host does not add an execution guard: it validates 0–4
  and trusts the capability contract, as for every other hello bit. The H2 ADR
  owns any execution gate or guard.
- The mock is a test fixture. Its default mode advertises the bit and answers
  `SQL_TC_NONE`, matching its autocommit-only attribute policy. Its non-zero
  mode (`MOCK_SIDECAR_TXN_CAPABLE=1..4`) is an internal fixture that
  deliberately exercises the host forwarding path without changing the mock's
  attribute policy or InfoType 72; it is not a conforming deployment.
- The H2 transaction-policy ADR (C4-2, not yet queued) owns autocommit
  ownership, `SQLEndTran` forwarding or an `EndTran` RPC, the
  `SQL_SQL_CONFORMANCE` claim, and the companion transaction InfoTypes
  (`SQL_DEFAULT_TXN_ISOLATION` 26, `SQL_TXN_ISOLATION_OPTION` 72). When it
  lands, the samples and real sidecars that implement transaction control
  advertise `supports_txn_capable` and report their backend's value.

### 4. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Hello (`mod.rs:3661`) sets `supports_txn_capable` from a helper in
    `handlers/info.rs` next to `wide_decimal_advertised` (`:49`) and
    `enumeration_advertised` (`:55`): advertised by default (like wide
    decimal), withheld by `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` so the
    fallback path stays testable.
  - The `get_info` dispatch (`mod.rs:4081`) answers a connected InfoType 46
    with a numeric reply carrying the fixture value. The per-InfoType fixture
    switches, checked before the value/default arm and taking precedence over
    the global `get-info-fail`/`get-info-malformed` modes for InfoType 46,
    are:
    - `MOCK_SIDECAR_TXN_CAPABLE=<0-4>` — the numeric value answered; default
      `SQL_TC_NONE` (0), matching the mock's autocommit-only attribute policy
      (`handlers/attributes.rs:249`); a non-zero value is the internal fixture
      mode described in decision 3;
    - `MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE=<state>` (with optional
      `MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE`) — a failure reply with that
      SQLSTATE; tests assert the exact SQLSTATE the mock returns;
    - `MOCK_SIDECAR_TXN_CAPABLE_MALFORMED=<text|missing|out-of-range>` — a
      success reply with a text value, no value, or an out-of-range number
      (for example 5), each of which the host must reject as `HY000`.
    A `handlers/info.rs` helper builds the numeric
    `GetInfoResponse { value: Some(Number(n)) }` reply beside `info_text`
    (`:4`), `info_failure` (`:18`), and `info_malformed` (`:33`).
  - `request_name` (`mod.rs:1841`) already maps `GetInfo(_)` to `"get_info"`;
    tests assert the report line's presence on the advertised path and its
    absence on the withheld path.
- **Server crate.** `get_info` is already governed (`build.rs:4`) and
  `authorization.rs:174` already extracts `connection_id`; there is no
  classification, authorization, generated-operation, or `ServerConfig`
  change. The hello handler returns the `HelloResponse`, so advertising the
  bit is its choice. The exhaustive `HelloResponse` literal in
  `crates/flex-odbc-server/src/tests.rs:169` gains `supports_txn_capable:
  false`; the pending ADR 0023 `Capabilities` struct and hello mapping gain
  the field if ADR 0023 lands first.
- **Samples.** The Rust sample (in the function PR, per the sample follow-up
  split) adds `supports_txn_capable: false` to its `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`); its CSV backend is
  autocommit-only and its `get_info` handler keeps returning `HYC00` for 46
  (unreachable while the bit is false). The C# and Java samples regenerate the
  proto bindings; the new field defaults to false (`ResponseFactory.cs:178`
  may set `SupportsTxnCapable = false` for clarity; the Java builder at
  `ResponseFactory.java:144` defaults it false), and their `GetInfo` handlers
  are unchanged. A sample advertises the bit and answers 46 only after
  transaction control lands (Slice 2).
- **Tests.**
  - Host unit tests (`sdk/src/odbc/info.rs`):
    `sqlgetinfo_name_parses_to_info_type` (`:1083`) changes the invariant to
    the host-owned set plus `SQL_TXN_CAPABLE` (72 distinct ids, 77 spellings)
    and moves `SQL_TXN_CAPABLE` out of the negative list;
    `non_host_owned_names_are_ignored` (`:1224`) removes `SQL_TXN_CAPABLE`,
    replaces the stale `get_info(connection, 26)` assertion and the "(26)"
    comment (`:1262`) with the 46 fallback (`SmallInt(0)`) and a separate
    assertion that 26 (`SQL_DEFAULT_TXN_ISOLATION`) remains a plain
    `SQLUINTEGER` default 0; new tests cover the `SqlGetInfo.SQL_TXN_CAPABLE`
    parse (0–4 accepted; 5 and 65535 malformed-as-absent; 65536 malformed),
    override precedence over the sidecar value and the fallback, availability
    unchanged, fallback without the bit, advertised + numeric 0–4,
    text/missing/5 → `Malformed`, failure mapping, and the cache (hit, miss,
    clear on disconnect).
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): the
    default mock returns a 2-byte 0 and sends `get_info` (report line
    present); the withheld bit (`MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1`) on a
    connected DBC returns a 2-byte 0 with no request;
    `MOCK_SIDECAR_TXN_CAPABLE=2` returns 2; `SqlGetInfo.SQL_TXN_CAPABLE=1`
    beats the mock's 2; the override on an unconnected DBC is `08003`;
    malformed (`text`, `missing`, `out-of-range`) is `HY000`; the failure
    switch maps its configured SQLSTATE; `08003` before connect, after
    disconnect, and on a host-only environment; `SQLGetInfoW` returns the
    2-byte numeric value; a cached second call sends no second request. The
    SDK-conformance override test needs a driver-key setter on `SidecarConfig`
    (`test-harness/src/lib.rs:99-261`, whose `DriverConfigFixture` is
    private); Slice 1 adds `SidecarConfig::set_driver_value(name, value)` (or
    exposes the fixture) and lists `test-harness/src/lib.rs`.
  - ABI (`sdk/abi-tests/tests/connect.rs`): override precedence and `08003`
    availability for `SQL_TXN_CAPABLE`, alongside the existing override tests
    (`:2788`, `:2841`, `:2996`, `:3064`).
  - Proto (`crates/flex-odbc-proto/tests/wire.rs`): pin
    `HelloResponse.supports_txn_capable` field 19 (tag `(19 << 3) | 0 = 152`,
    varint `0x98 0x01`; encoded `[0x98, 0x01, 0x01]`), absent decodes false,
    the default reply adds no bytes, and fields 17/18 stay unclaimed here; the
    schema compatibility guard (`PROTO_COMPAT_BASE=main; cargo test -q -p
    flex-odbc-proto --test schema_compat`) must pass.
  - Exhaustive `HelloResponse` literals gain `supports_txn_capable`:
    `sdk/src/ipc/grpc.rs:1361`, `sdk/src/odbc/connect.rs:845`,
    `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:651`,
    `:846`, `crates/flex-odbc-server/src/tests.rs:169`,
    `test-harness/src/bin/mock_sidecar/mod.rs:3661`,
    `test-harness/src/grpc_conformance.rs:616`, `:675`,
    `tools/perf/src/mock/server.rs:343`,
    `samples/rust-sample/src/view/response_factory.rs:218`. The
    `SidecarCapabilities` literals use `..Default::default()` and need no
    edit; the struct and `From<&HelloResponse>` (`sdk/src/sidecar.rs:146`) add
    the field. The host hello (`sdk/src/sidecar.rs:781`) is unchanged.
  - `sdk/src/sidecar.rs` tests: the handshake copies the bit into
    `SidecarCapabilities`; a hello with the bit absent leaves it false.
  - Baseline (`tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`): no
    `SQL_TXN_CAPABLE` scenario exists today and Slice 0 adds none. Slice 1
    adds the return-only `get_info_txn_capable` scenario source for parity
    with `get_info_dbms_name`/`get_info_dbms_ver`; the operator re-captures
    (baselines are never hand-edited), the replay matches `return` only, and
    the captured value is recorded, not asserted, so the mock's default
    `SQL_TC_NONE` need not match SQL Server's value. The mock and host tests
    pin both paths.
- **Docs.** `docs/developer/sidecar-guide.md` §5 (capability table row for
  `supports_txn_capable`, advertised only when InfoType 46 is answered
  truthfully and not for a non-`NONE` value until H2 forwards transaction
  control) and §6 (`get_info` row notes InfoType 46 when advertised);
  `docs/developer/conformance-matrix.md` (SQLGetInfo row: forwarded
  `SQL_TXN_CAPABLE` when advertised, the override, and the fallback);
  `docs/test-specs/phase-4/sql-get-info.md` (the contract note added by this
  ADR task, marked "effective with Slice 1 (ADR 0027)"). The wire-protocol
  and ODBC-behavior rule updates are delivered as an operator-applied draft
  under `docs/agent-changes/` if the implementation lane cannot write
  `.claude/`. No `test-data/expected` edit: the baseline change is the
  operator's re-capture of the new scenario source.

### 5. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0027, its grill notes, and the
  phase-4 spec revision (the fixture commit, landing before the ADR commit;
  the amended sections are marked "effective with Slice 1 (ADR 0027)"). No
  proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — wire, host, server-crate literal, mock, Rust sample literal,
  compile parity, tests, docs, scenario source.** One implementation task and
  one PR: the shared files (`proto/driver.proto`, `sdk/src/sidecar.rs`,
  `sdk/src/odbc/info.rs`, `sdk/src/odbc/handles/connection.rs`,
  `test-harness/src/lib.rs`, the mock, the Rust sample) change once (D2). It
  adds `HelloResponse.supports_txn_capable = 19`,
  `SidecarCapabilities.supports_txn_capable` and its handshake copy, the
  `SQL_TXN_CAPABLE`/`SQL_TC_*` constants, the override name, 0–4 payload
  validation, and precedence, the numeric forward/validate/cache/fallback
  path, the exhaustive literal updates, the `get_info_txn_capable` scenario
  source, the tests above, and the docs. It does not change `SQLEndTran`,
  autocommit, `SQL_SQL_CONFORMANCE`, or InfoTypes 26/72. The mock advertises
  by default and answers `SQL_TC_NONE`; the samples leave the bit false.
- **Slice 2 — transaction policy and advertisement (later, after the H2
  ADR).** The H2 transaction-policy ADR decides autocommit ownership,
  `SQLEndTran`, `SQL_SQL_CONFORMANCE`, InfoTypes 26/72, and the final
  transaction capability shape (it may redefine, extend, or reserve
  `supports_txn_capable`, with no second independent gate). With transaction
  control, the samples and real sidecars that implement it advertise
  `supports_txn_capable` and answer their backend's value, and the sample
  handlers implement InfoType 46. The host fallback stays: it is a meaningful
  answer (`SQL_TC_NONE` for an autocommit-only sidecar), not a legacy shim, so
  there is no fallback-removal slice. The queued `hello-capability-adr`
  extends decision 1.

## Consequences

- A transaction-capable sidecar can report the connection's `SQL_TXN_CAPABLE`
  value; old sidecars never receive InfoType 46 and keep `SQL_TC_NONE`; an
  operator can override the value per driver.
- The wire change is one additive optional bool; no `PROTOCOL_VERSION` bump;
  `get_info` stays governed with no server-crate classification,
  authorization, or `ServerConfig` change.
- The host gains a numeric `get_info` forwarding path, strict 0–4 reply
  validation, and a connection cache for the value.
- `SQL_TXN_CAPABLE` joins the override table; the "override names are exactly
  the host-owned set" invariant becomes "the host-owned set plus
  `SQL_TXN_CAPABLE`"; the override payload is validated against the same 0–4
  set as the wire reply; availability stays connection-required.
- The SQL-92 Entry conformance tension remains until the H2 ADR; the fallback
  stays `SQL_TC_NONE`; the shipped samples do not advertise a non-`NONE` value
  until transaction control lands. The H2 ADR owns the final transaction
  capability shape and may redefine or reserve `supports_txn_capable`.
- The mock, the server crate, and the samples carry the new hello field; only
  the mock advertises it in Slice 1 (with a fixture-only non-zero mode).
- The stale InfoType 26 mislabel is corrected in the spec and the unit-test
  comment/assertion.
- Slice 1 adds a return-only `get_info_txn_capable` scenario source; the
  operator re-captures the baseline, and the captured value is recorded, not
  asserted.

## Alternatives considered

- **Unconditional `get_info` probe, treating a sidecar `HYC00` as fallback.**
  Rejected: error-based negotiation; masks real failures; old sidecars would
  receive a request they do not implement; violates the capability-gated
  additive evolution rule (ADR 0019, ADR 0026).
- **A `HelloResponse` boolean capability bit alone.** Rejected: cannot express
  the five `SQL_TC_*` values; environment-scoped.
- **A `HelloResponse` value field alone.** Rejected: `hello` is
  environment-scoped and precedes connect; `SQL_TXN_CAPABLE` is connection-
  scoped; the queued `hello-capability-adr` owns the environment-scoped
  advertisement of host-owned values.
- **A new `GetTxnCapable` request/response body.** Rejected: `get_info`
  already exists for one connection-scoped text or numeric value; a new body
  duplicates the request/reply and adds a governed operation.
- **Host fallback `SQL_TC_DML`/`SQL_TC_ALL` to satisfy the SQL-92 Entry
  claim.** Rejected: the host has no transaction control (`SQLEndTran` is a
  no-op; the sidecars refuse `SQL_AUTOCOMMIT_OFF`); claiming transactions
  would be false; the SQL-92 claim is part of C4-2/H2.
- **Keep `SQL_TC_NONE` and do not forward.** Rejected: the deferred entry; a
  transaction-capable sidecar cannot report its capability; the reference
  says the value describes the driver or data source.
- **Accept any `SQLUSMALLINT` (0–65535) on the wire or in the override.**
  Rejected: the reference defines only the five `SQL_TC_*` values; one
  accepted set (0–4) applies to both the override and the wire reply, so the
  driver never returns a value it does not define.
- **A general `supports_get_info_values` bit.** Rejected for this slice: a
  general bit would obligate an old sidecar to answer future InfoTypes; a
  per-InfoType bit keeps the contract exact; the queued `hello-capability-adr`
  can generalize.
- **Take `HelloResponse` field 17 or 18.** Rejected: the pending ADR 0022 and
  ADR 0026 drafts claim them; field 19 avoids a collision.
- **Defer Slice 1 until the H2 transaction-policy ADR lands.** Rejected: the
  task's decision is the forwarding mechanism; the queued
  `hello-capability-adr` depends on it; Slice 1 is additive and inert until a
  sidecar advertises, with only the mock advertising in a fixture mode, and
  the H2 ADR can redefine or reserve the bit.

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the `SidecarConfig::set_driver_value` fixture
  extension and the `get_info_txn_capable` scenario source with the operator's
  re-capture.
- The queued `hello-capability-adr` task extends decision 1 and must not carry
  `SQL_TXN_CAPABLE` (or another data-source value) in `hello`.
- The H2 transaction-policy ADR (C4-2) decides autocommit, `SQLEndTran`,
  `SQL_SQL_CONFORMANCE`, InfoTypes 26/72, and the final transaction capability
  shape (it may redefine, extend, or reserve `supports_txn_capable`, with no
  second independent gate); sample transaction support and advertisement
  follow it.
- The lane-2 docs task closes
  `DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d` when the ADR is
  accepted; this task does not edit `docs/deferred/open.md` or
  `docs/deferred/archive/2026-12.md`.
