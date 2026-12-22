# ADR 0037 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-22. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens, reviewed the draft ADR
against the Microsoft ODBC 3.5 reference, the repository at `92118c2c`, and the
phase-4 `sql-get-info.md` spec:

- reference — verified every normative ODBC claim and SQLSTATE (SQL_USER_NAME,
  InfoType 47, default values, HYT01, 08003, HY000, HYC00) against the
  reference pages and the repo's ADR 0027/0028/0036 decisions;
- code-impact — verified every file, field number, literal, guard test, count,
  and claim about current host/mock/sample behavior against the code;
- adversarial — attacked the capability negotiation, the sidecar contract for
  connections with no database user, the auth-mode acceptance criteria, the
  cache lifetime, override scope, privacy, and the mock fixture design.

One counter-round: the architect answered every challenge, the same three
agents conceded or defended with new evidence, and the architect resolved every
challenge. The ADR and the phase-4 spec carry the accepted amendments.

## Outcome

18 challenges: 18 resolved, 0 partial, 0 open.

The largest amendments: the rejection premise is corrected (the in-repo mock
and samples answer `HYC00` for 47; the flex-odbc-trino sidecar already answers
47, but an unconditional probe is still error-based negotiation) (G1); the
sidecar contract requires `success = true` with `Text` (empty string when the
connection has no database user) and never `HYC00` for a connected connection
(G2); the auth-mode acceptance criteria are recorded in the sidecar contract
and attributed to the trino sidecar's own tests (G3); the timeout SQLSTATE is
`HYT01` (G4, G7); the override counts are 77 → 78 spellings and 72 → 73
distinct ids on the current tree, with the ADR 0031 conditional (G5, G6); the
cache is also cleared on transparent reopen via `restore_connections_on` (G9);
the mock's user-name switch reads `std::env::var` so an empty reply is
expressible (G11); the fallback is recorded as a documented deviation in
`docs/deferred/open.md` (G12); and the privacy note, ENV-snapshot override
rule, fixed-user-across-refresh rule, and proto-test phrasing are added
(G10, G14–G18).

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | adversarial | The rejection of the unconditional probe rests on a false premise ("every existing sidecar answers HYC00 for InfoType 47"), contradicted by the ADR's own statement that the flex-odbc-trino sidecar already answers 47. | resolved — premise corrected: the in-repo mock and samples answer `HYC00` for 47; the trino sidecar already answers 47; an unconditional probe is still rejected as error-based negotiation and would send a request to every old sidecar that does not implement it. | Context "Why not the two mechanisms"; Alternatives. |
| G2 | adversarial | Environment-scoped bit 24 cannot express per-connection availability; the ADR defines no reply for a connection with no database user (anonymous, client-credentials, Basic), and its `success = false` path would return `SQL_ERROR`/`HYC00` for those connections. | resolved — sidecar contract: an advertising sidecar answers every connected InfoType 47 with `success = true` and `Text` (the database user, or `""` when the connection has none), never `HYC00` for a connected connection; the host treats any failure reply, including `HYC00`, as `InfoError::Sidecar` → `SQL_ERROR` with the reply's SQLSTATE. | Decision 2 "Sidecar contract"; reply validation. |
| G3 | adversarial | The test plan and sidecar contract omit the originating request's acceptance criteria (JWT user-login, client-credentials, Basic, Anonymous, `SELECT current_user` agreement); the mock has one fixed value and no per-auth-mode fixture or cross-implementation test. | resolved — the sidecar contract lists each auth mode and expected value and states the flex-odbc-trino sidecar's own tests cover them; the host/mock tests cover the forwarding mechanism (configurable value, empty reply, override, cache, failure, malformed, fallback). | Decision 2 "Sidecar contract"; Decision 3 tests. |
| G4 | adversarial | Timeout SQLSTATE is `HYT01`, not `HYT00` (`sdk/src/odbc/ffi/connection.rs:767-768`, `sdk/src/odbc/diag.rs:158`, reference SQLGetInfo diagnostics table). | resolved — `HYT01` in the reply mapping; the Slice 0 spec revision also corrects the stale `HYT00` in the `SQL_TXN_CAPABLE` section. | Decision 2 reply validation; spec revision. |
| G5 | adversarial | Override-table counts 80 → 81 / 75 → 76 assume ADR 0031 Slice 1 landed; the current tree is 77 spellings / 72 distinct ids and ADR 0031 is still Proposed. | resolved — counts are 77 → 78 spellings and 72 → 73 distinct ids on the current tree, with the 80 → 81 / 75 → 76 conditional if ADR 0031 lands first; the test asserts the tree's actual counts. | Decision 2 item 1; Decision 3 tests. |
| G6 | code-impact | The override-table counts are wrong for the current tree: `INFO_OVERRIDE_NAMES` is 77 spellings / 72 distinct ids (`sdk/src/odbc/info.rs:1318-1319`), so adding `SQL_USER_NAME` gives 78 / 73. | resolved — same amendment as G5; the ADR 0031 dependency is stated. | Decision 2 item 1; Decision 3 tests. |
| G7 | reference | Decision 2 says a timeout maps to `HYT00`; the SQLGetInfo reference table names `HYT01` and the host already returns `HYT01`; the phase-4 spec's `SQL_TXN_CAPABLE` section repeats the stale `HYT00`. | resolved — `HYT01` in the ADR and the Slice 0 spec correction of `docs/test-specs/phase-4/sql-get-info.md:1488`. | Decision 2 reply validation; spec revision. |
| G8 | reference | The ADR says `SQL_USER_NAME` joins `INFO_OVERRIDE_NAMES` growing 80 → 81 / 75 → 76, but the tree and spec today are 77 / 72 because ADR 0031 Slice 1 has not landed. | resolved — same amendment as G5. | Decision 2 item 1; Decision 3 tests. |
| G9 | adversarial | Transparent reopen `restore_connections_on` does not call `clear_dbms_cache`, so the "cleared on reconnect" claim is incomplete; the test plan covers only explicit disconnect/reconnect. | resolved — `restore_connections_on` calls `clear_dbms_cache` after `set_connection_id` (consistent with `connect.rs:580`); the test plan adds reopen-clears-cache coverage. | Decision 2 cache paragraph; Decision 3 tests; Slice 1. |
| G10 | adversarial | The override cannot force the empty string (empty is absent), so an operator cannot suppress identity data; the override is per-driver, applying to every connection under the driver key. | resolved — empty stays absent (consistent with the driver-key rule); the ADR documents the limitation and the per-driver scope and adds a privacy note. | Decision 2 item 1 and "Privacy". |
| G11 | adversarial | The mock's `env_var` filters empty values, so `MOCK_SIDECAR_USER_NAME=` cannot express an empty-string reply; the test plan omits the advertised + empty-string reply case. | resolved — `MOCK_SIDECAR_USER_NAME` reads `std::env::var` directly; the test plan adds an advertised-empty-reply cached test. | Decision 3 mock bullet and tests. |
| G12 | adversarial | The fallback empty string is the reference's inapplicable default, not a truthful value for a connected data source whose sidecar does not advertise the bit; the ADR does not record it as a documented deviation. | resolved — recorded in `docs/deferred/open.md` (and the archive) as a documented deviation; the sidecar contract says a sidecar that knows the user must advertise. | Decision 2 "Sidecar contract"; Decision 3 docs; Slice 0. |
| G13 | code-impact | The server-crate literal note is inaccurate: `crates/flex-odbc-server/src/tests.rs:169` is the only exhaustive `HelloResponse` literal; the capability-test literal is a `HelloRequest`. | resolved — the parenthetical is dropped; the capability-copy test lives in `sdk/src/sidecar.rs`. | Decision 3 server-crate bullet. |
| G14 | code-impact | `test-harness/src/lib.rs` is listed as a Slice 1 shared file but the ADR never states the change: the five new mock switches must join the `EnvGuard` cleanup list. | resolved — a bullet names the five switches to add to the cleanup list at `test-harness/src/lib.rs:414-462`. | Decision 3 mock bullet. |
| G15 | adversarial | The proto test "field 23 stays unclaimed here" conflicts with ADR 0036 if it lands first; field 23 is claimed by ADR 0036. | resolved — the test is phrased "this ADR does not claim field 23; field 24 is the next free field" and asserts field 24 only. | Decision 3 proto test bullet. |
| G16 | adversarial | "The override is consulted before the cache on every call" implies a per-call registry read, but the override map is installed at ENV allocation. | resolved — the ADR states the override map is snapshotted at `SQLAllocHandle(SQL_HANDLE_ENV)` and a registry change takes effect on a new environment. | Decision 2 item 1. |
| G17 | adversarial | `request_with_refresh` can refresh auth on `28000`; the ADR does not state whether a successful refresh invalidates the cached `SQL_USER_NAME`. | resolved — the database user is fixed for the connection across an auth refresh; the cache is not cleared on refresh. | Decision 2 cache paragraph. |
| G18 | adversarial | Privacy: the ADR is silent on logging/diagnostics of identity data; the sidecar's error message passes through and the sidecar may log the value. | resolved — privacy note added: the host does not log the value; the sidecar must not log the user name; diagnostics carry only the sidecar's message; no baseline scenario is added because it would record a login name. | Decision 2 "Privacy"; Decision 3 baseline bullet. |
