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
  `HelloResponse.supports_type_info = 18`), `docs/tracking/items/`
  `WIR019-sql-txn-capable-stays-at-the-reference-d` and
  `WIR018-sidecar-hello-capability-advertisement-f`,
  `docs/tracking/items/2026-12/` (the entries' detail),
  `docs/audits/compliance/agreed-findings.md` CMP002-autocommit-endtran-txn-capable/H2 and X1,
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
- Compliance finding CMP002-autocommit-endtran-txn-capable/H2 records the disagreement between autocommit,
  `SQLEndTran`, `SQL_TXN_CAPABLE`, and the `SQL_SC_SQL92_ENTRY` claim. Its
  two candidate designs (an autocommit-only host gate, or real transactions
  with an `EndTran` RPC and a transaction capability) both reverse ADR 0012
  decision 3 and need their own ADR; no task is queued for it yet.

The deferred entries ask for two related decisions:
`WIR019-sql-txn-capable-stays-at-the-reference-d` asks for a
forwarding decision (`get_info` extension or `HelloResponse` capability bit)
with an ADR, and `WIR018-sidecar-hello-capability-advertisement-f`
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
(`WIR018-sidecar-hello-capability-advertisement-f`): this bit is the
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

**Relationship to the H2 transaction-policy ADR (CMP002-autocommit-endtran-txn-capable).** The H2 ADR owns the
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
`SQL_TC_NONE`. That contradiction is compliance CMP002-autocommit-endtran-txn-capable/H2. This ADR decides only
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
- The H2 transaction-policy ADR (CMP002-autocommit-endtran-txn-capable, not yet queued) owns autocommit
  ownership, `SQLEndTran` forwarding or an `EndTran` RPC, the
  `SQL_SQL_CONFORMANCE` claim, and the companion transaction InfoTypes
  (`SQL_DEFAULT_TXN_ISOLATION` 26, `SQL_TXN_ISOLATION_OPTION` 72). When it
  lands, the samples and real sidecars that implement transaction control
  advertise `supports_txn_capable` and report their backend's value.

### 4. Effect on the mock, the server crate, the samples, tests, and docs

Moved to [notes/0027-sql-txn-capable-forwarding.md](notes/0027-sql-txn-capable-forwarding.md). The ADR is the decision record.

### 5. Staged implementation slices

Moved to [notes/0027-sql-txn-capable-forwarding.md](notes/0027-sql-txn-capable-forwarding.md). The ADR is the decision record.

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
  would be false; the SQL-92 claim is part of CMP002-autocommit-endtran-txn-capable/H2.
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

Moved to [notes/0027-sql-txn-capable-forwarding.md](notes/0027-sql-txn-capable-forwarding.md). The ADR is the decision record.
