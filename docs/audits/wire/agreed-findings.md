# Wire-protocol audit — agreed findings

Cumulative ledger of wire-protocol-audit findings (`WIR` IDs). The audit covers
proto field numbers and wire types, backward and forward compatibility,
unknown fields and defaults, capability negotiation and version pinning, parity
across the Rust, C#, and Java server SDKs and the mock, and drift between the
wire rules and the proto.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/wire/wire-map.md` and
`docs/wire/wire-review.md`) are git-ignored.

## Run header

- Date: 2026-12-27.
- Base commit: `2120401d` (worktree HEAD `3a542c71`; the diff since base is
  audit deliverables only).
- Inputs: `docs/wire/wire-map.md` (cartographer), `docs/wire/wire-review.md`
  (evaluator), and the prior ledger (no prior `WIR` IDs).
- Counts: **0 carried open, 0 closed this run, 11 new, 0 disputed.**

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| WIR001 | medium | V-PROTO | code-path | `ApiKeyAuth.location = 3` removed without `reserved 3;` | `proto/auth.proto` |
| WIR002 | medium | V-PARITY | code-path | server SDK reply shape omits `BrowseConnect` (Rust/C#/Java) and `AuthConfig` (C#/Java) | `crates/flex-odbc-server`, `samples/csharp-sample`, `samples/java-sample` |
| WIR003 | medium | V-PARITY | code-path | cancel for a target not in flight returns `success=false` + SQLSTATE, contradicting ADR 0002 | `samples/csharp-sample`, `samples/java-sample`, `test-harness/src/bin/mock_sidecar` |
| WIR004 | medium | V-PARITY | code-path | C#/Java server SDKs lack the one-data-request busy rule and release the in-flight entry on cancel | `samples/csharp-sample`, `samples/java-sample` |
| WIR005 | low | V-PARITY | code-path | C#/Java `RequestRouter` default returns `08001` + close for unhandled `GetTypeInfo`/`Bulk` | `samples/csharp-sample`, `samples/java-sample` |
| WIR006 | low | V-DOC | code-path | `wire-protocol.md` lists omit `get_type_info`/`end_tran`/`bulk`/`GetTypeInfoRequest`/`auth.proto`/`diagnostic.proto`; `service.proto` comment says pipe transport | `.claude/rules/wire-protocol.md`, `proto/service.proto` |
| WIR007 | low | V-DOC | code-path | `wire-results.md` scroll-field and diagnostics lists drift from the proto | `.claude/rules/wire-results.md` |
| WIR008 | low | V-DOC | code-path | `wire-capabilities.md` auth_config gate and redaction rule drift from code | `.claude/rules/wire-capabilities.md` |
| WIR009 | low | V-DOC | code-path | `SQL_POSITION` "never crosses the wire" contradicted by lock-changing `SetPosOperation::Position` | `.claude/rules/wire-protocol.md`, `.claude/rules/wire-results.md`, `proto/statement.proto` |
| WIR010 | medium | V-DOC | code-path | ADR 0041 proposed `supports_live_cursors = 19/26` collides with `supports_browse_connect = 19/26` | `docs/adr/0041-scrollable-cursor-concurrency.md` |
| WIR011 | low | V-PARITY | code-path | Rust/C#/Java samples ignore `max_bytes` on page-carrying requests | `samples/rust-sample`, `samples/csharp-sample`, `samples/java-sample` |

## Accepted findings

### WIR001 — medium — `V-PROTO` — `code-path` — resolved

- **Evidence.** `proto/auth.proto:95-101` (`ApiKeyAuth` has only `name = 1`,
  `value = 2`; no `reserved 3;`); `crates/flex-odbc-proto/tests/schema_compat.rs:214-228,271-287`
  (guard flags removal only against fields still in the base and rejects reuse
  only of numbers reserved in the base); commit `b9c9ec8e` removed
  `ApiKeyAuth.location = 3` and `ApiKeyLocation`.
- **Compatibility direction.** Old decoder (pre-removal) ↔ future peer that
  reuses field 3.
- **Failure mode.** A future field 3 with varint wire type would be read by an
  old decoder as `ApiKeyLocation` (silent wrong result); a length-delimited
  field 3 would be skipped as unknown. The schema guard does not catch this.
- **Problem.** A removed field number was not reserved.
- **Smallest proposed fix.** Add `reserved 3;` (and optionally
  `reserved "location";`) to `ApiKeyAuth` in `proto/auth.proto`.
- **Scope.** One reviewable PR (proto only).
- **Status.** resolved (2026-12-30, task WIR001). `ApiKeyAuth` in `proto/auth.proto` now reserves field 3 and name `"location"`, so a future field 3 cannot be read by an old decoder as the removed `ApiKeyLocation`.

### WIR002 — medium — `V-PARITY` — `code-path` — resolved

- **Evidence.** `crates/flex-odbc-server/src/service.rs:289-301` (`reply_shape`
  omits `BrowseConnect`); `samples/csharp-sample/src/Server/GrpcService.cs:480-492`
  (`Shape` omits `AuthConfig` and `BrowseConnect`);
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:402-418`
  (same); host `sdk/src/odbc/connect.rs:300-306` (browse unexpected reply →
  HY000) and `:1289-1304` (auth_config handles HY008 Operation, other Operation
  → HY000).
- **Compatibility direction.** Host → server SDK (Rust, C#, Java).
- **Failure mode.** A governed `browse_connect` denial (`42000`), a cancel
  (`HY008`), a busy second data request (`HY010`), or a deadline (`HYT00`)
  returns `OperationResponse` instead of `BrowseConnectResponse`; the host maps
  the unexpected body to `HY000`. For C#/Java, a busy/deadline `auth_config`
  returns `OperationResponse`; the host maps it to `HY000` instead of
  `HY010`/`HYT00`. Rust includes `AuthConfig` in `reply_shape`
  (`service.rs:296`), so only C#/Java have the auth_config gap.
- **Problem.** The reply-shape table used for pre-handler errors is incomplete.
- **Smallest proposed fix.** Add `ReplyShape::BrowseConnect` and its
  `BrowseConnectResponse` arm to Rust `service.rs`; add `AuthConfig` and
  `BrowseConnect` to C#/Java `Shape`, `CancelledResponse`, and `DeniedResponse`.
- **Scope.** One reviewable PR (server SDK + two samples).
- **Status.** resolved (2026-12-30, task WIR002). Rust `service.rs` now has `ReplyShape::BrowseConnect` with a `BrowseConnectResponse` error arm, and C#/Java `GrpcService` add `AuthConfig` and `BrowseConnect` reply shapes with matching failure arms.

### WIR003 — medium — `V-PARITY` — `code-path` — resolved

- **Evidence.** `samples/csharp-sample/src/Server/GrpcService.cs:162-182`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:156-173`;
  `test-harness/src/bin/mock_sidecar/mod.rs:6791-6801,6817-6827`;
  `docs/adr/0002-ipc-concurrency-cancellation.md:241-244`; host
  `sdk/src/session.rs:819-835`; `sdk/src/odbc/ffi/cancel.rs:186-236`.
- **Compatibility direction.** Host → C#/Java/mock sidecar.
- **Failure mode.** A cancel that loses the race (target already finished)
  returns `success=false` + `HY008` from C#/Java and `accepted=false,
  success=false` + `HY010` from the mock. The host maps `success=false` to
  `Rejected` → `SQL_ERROR` with the server state (`HY008`/`HY010`), whereas
  ADR 0002 says the server answers `success=true` and no SQLSTATE, and the host
  reports `SQL_SUCCESS`. The Rust service matches the ADR
  (`crates/flex-odbc-server/src/service.rs:229-246`).
- **Problem.** C#/Java/mock cancel replies deviate from ADR 0002 decision 5.
- **Smallest proposed fix.** Return `accepted=true, success=true` with empty
  `sql_state`/`error_message` when the target is not in flight in C#/Java
  `Cancel` and the mock's non-matching branches; keep the `HY008`/`HY010`
  detail only if the ADR is amended.
- **Scope.** One reviewable PR (two samples + mock).
- **Status.** resolved (2026-12-29, task WIR003). C#/Java `Cancel` and the mock's non-matching cancel branches now return `accepted=true, success=true` with empty `sql_state`/`error_message` per ADR 0002 decision 5.

### WIR004 — medium — `V-PARITY` — `code-path` — resolved

- **Evidence.** `samples/csharp-sample/src/Server/GrpcSession.cs:152-177`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcSession.java:135-153`;
  `crates/flex-odbc-server/src/session.rs:360-362`;
  `crates/flex-odbc-server/src/service.rs:150-157`;
  `docs/adr/0002-ipc-concurrency-cancellation.md:257-267`.
- **Compatibility direction.** Host/direct-frame → C#/Java sidecar.
- **Failure mode.** C#/Java `BeginCall` only rejects a duplicate request id; a
  second data request blocks on `handlerGate`/`gate` instead of returning
  `HY010`. `Cancel` removes the in-flight entry immediately, so a new data
  request can start while the cancelled handler still runs. ADR 0002 §5
  requires one data operation in flight, `HY010` for a second, and keeping the
  data slot busy until the handler returns.
- **Problem.** The C#/Java server SDKs do not implement the one-data-request
  busy rule or the late-release rule.
- **Smallest proposed fix.** Add a data-slot busy flag in `GrpcSession` (exempt
  `hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`), return
  `HY010` on a second data call, and keep the in-flight entry until
  `RunCall`/`runCall` returns; have `Cancel` trip the token without removing
  the entry.
- **Scope.** One reviewable PR (two samples).
- **Status.** resolved (2026-12-29, task WIR004). C#/Java server SDKs now enforce one in-flight data request (`HY010` for a second, exempting `hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`) and keep the entry and data slot busy until the handler returns, including after a cancel or dropped client RPC.

### WIR005 — low — `V-PARITY` — `code-path` — resolved

- **Evidence.** `samples/csharp-sample/src/Controller/RequestRouter.cs:400-405`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java:435-441`;
  `crates/flex-odbc-server/src/router.rs:630-633`.
- **Compatibility direction.** Direct-frame/new host → old C#/Java sidecar.
- **Failure mode.** `GetTypeInfo` and `Bulk` have no case in the C#/Java
  routers; the default returns `OperationResponse` `08001` "request had no
  body" with `Close=true`, closing the session. The Rust Router returns `HYC00`
  for an unregistered backend. The samples advertise
  `supports_type_info`/`supports_bulk_operations` false, so the host does not
  send these today; a direct-frame client or a future host that ignores the bit
  gets a session close instead of `HYC00`.
- **Problem.** The default branch conflates "no body" with "unsupported body".
- **Smallest proposed fix.** Add explicit `GetTypeInfo`/`Bulk` cases returning
  `HYC00` (or make the default return `HYC00` for any set body and keep `08001`
  only for `BodyCase.None`).
- **Scope.** One reviewable PR (two samples).
- **Status.** resolved (2026-12-30, task WIR005). C# and Java `RequestRouter` now answer `GetTypeInfo` and `Bulk` with an `OperationResponse` `success=false`, `sql_state="HYC00"`, `Close=false` (matching the Rust router's unsupported operation), while the default/`BodyCase.None` path still returns `08001` "request had no body" with `Close=true`.

### WIR006 — low — `V-DOC` — `code-path` — resolved

- **Evidence.** `.claude/rules/wire-protocol.md:27-39,40-49,106-108,165-167`;
  `proto/driver.proto:78-85`; `proto/statement.proto:212-218`;
  `proto/service.proto:5-7`.
- **Compatibility direction.** Docs vs proto/code.
- **Failure mode.** The normative envelope list omits `get_type_info = 44`,
  `end_tran = 45`, `bulk = 46`; the "host sends every envelope entry today"
  list omits them; the page-carrying list omits `GetTypeInfoRequest`; the
  domain-file list omits `auth.proto` and `diagnostic.proto`;
  `proto/service.proto` still says "same envelope as the pipe transport"
  although the pipe transport is removed (ADR 0007 decision 6).
- **Problem.** The wire rule and proto comment drift from the proto and code.
- **Smallest proposed fix.** Add the three envelope entries and
  `GetTypeInfoRequest` to the rule lists, add `auth.proto`/`diagnostic.proto`
  to the domain-file list, and update the `service.proto` comment.
- **Scope.** One reviewable PR (docs + proto comment).
- **Status.** resolved (2026-12-31, task WIR006).
  `docs/agent-changes/wire-protocol-domain-files.md` carries the exact
  operator-applied wording for `.claude/rules/wire-protocol.md:170-175` (adds
  `auth` and `diagnostic` to the domain-file list); the `get_type_info = 44`,
  `end_tran = 45`, `bulk = 46`, and `GetTypeInfoRequest` list entries are
  already carried by `docs/agent-changes/type-info-request-rule.md`,
  `end-tran-forwarding-wire-rule.md`, and `bulk-operations-wire-rule.md`. The
  `proto/service.proto:5-8` header comment now states that gRPC is the only
  transport (ADR 0007 decision 6) and no longer mentions the pipe transport.

### WIR007 — low — `V-DOC` — `code-path` — resolved

- **Evidence.** `.claude/rules/wire-results.md:44-50,57-58`;
  `proto/statement.proto:15-19,77-100,173-180`; `proto/connection.proto:80-87`;
  `proto/driver.proto:238-246,278-285`.
- **Compatibility direction.** Docs vs proto.
- **Failure mode.** The rule says `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`; `PrepareRequest` has only
  `connection_id`/`statement_id`/`query`, while `ExecuteRequest` and
  `ExecDirectRequest` carry them. The diagnostics list omits
  `BrowseConnectResponse.diagnostics = 6`, `ParameterRowResult.diagnostics = 7`,
  and `BulkRowResult.diagnostics = 4`; `EnumerateResponse` has `sql_state = 3`
  but no diagnostics field, while the rule says diagnostics ride on every
  sql_state-bearing reply.
- **Problem.** The wire-results rule drifts from the proto.
- **Smallest proposed fix.** Correct the scroll sentence to
  `ExecuteRequest`/`ExecDirectRequest` and add the three diagnostics fields (or
  state the `EnumerateResponse` exception).
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved (2026-12-31, task WIR007).
  `docs/agent-changes/wire-results-rule-drift.md` carries the exact
  operator-applied wording for `.claude/rules/wire-results.md:44-50,57-58`:
  the scroll sentence names `ExecuteRequest`/`ExecDirectRequest`, the
  diagnostics list adds `BrowseConnectResponse = 6`, `ParameterRowResult = 7`,
  and `BulkRowResult = 4`, and it states the `EnumerateResponse` exception.

### WIR008 — low — `V-DOC` — `code-path` — resolved

- **Evidence.** `.claude/rules/wire-capabilities.md:55,73-87`;
  `sdk/src/sidecar.rs:51-53`; `sdk/src/odbc/connect.rs:1255-1257`;
  `sdk/src/odbc/auth/echo.rs:39-63`.
- **Compatibility direction.** Docs vs code.
- **Failure mode.** The rule says the host sends `auth_config = 35` only when
  the sidecar advertised config support; the code requires
  `supports_auth_material && supports_auth_config` (`sends_auth_config`). The
  rule says `wire_connection_string` drops `PWD`, `ApiKey`, and `AccessToken`
  only when `ConnectRequest.auth` is present; the code drops all seven
  unconditionally, and `browse_wire_connection_string` drops only four
  (retaining `PWD`/`ApiKey`/`AccessToken`).
- **Problem.** The wire-capabilities rule drifts from the code. The underlying
  redaction behavior and browse residual are owned by security SEC049; this
  finding is the rule text.
- **Smallest proposed fix.** State the material+config gate and the
  unconditional connect redaction; note the browse four-key residual.
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved (2026-12-31, task WIR008).
  `docs/agent-changes/wire-capabilities-rule-drift.md` carries the exact
  operator-applied wording for `.claude/rules/wire-capabilities.md:55,73-87,129,135-138`:
  `auth_config = 35` is gated on `supports_auth_material && supports_auth_config`,
  `wire_connection_string` drops all seven secret keys unconditionally
  (`auth_config`, `connect`, and `browse_connect`), and the browse bullet names
  `BrowseConnectRequest.auth = 3` with the same capability gates. The browse
  four-key residual was resolved on 2026-12-30
  (`SEC046-browse-connect-pwd-residual`); the rule text states the
  current seven-key browse redaction instead of a residual.

### WIR009 — low — `V-DOC` — `code-path` — resolved

- **Evidence.** `.claude/rules/wire-protocol.md:45-46`;
  `.claude/rules/wire-results.md:69-70`; `.claude/rules/odbc-cursor.md`;
  `proto/statement.proto:115-116`;
  `sdk/src/odbc/ffi/statement/fetch.rs:599-604`;
  `test-harness/src/bin/mock_sidecar/mod.rs:2960`.
- **Compatibility direction.** Docs vs code.
- **Failure mode.** The rule and proto comment say `SQL_POSITION` never crosses
  the wire; the host sends `SetPosOperation::Position` when `SQL_POSITION`
  carries a lock change (`lock_type != SQL_LOCK_NO_CHANGE`), and the mock
  handles `Position`.
- **Problem.** The documented invariant is false for a lock-changing
  `SQL_POSITION`.
- **Smallest proposed fix.** Update the rule and proto comment to say a plain
  `SQL_POSITION` stays host-local while a lock-changing `SQL_POSITION` crosses
  as `SetPosOperation::Position`.
- **Scope.** One reviewable PR (docs + proto comment).
- **Status.** resolved (2026-12-31, task WIR009).
  `docs/agent-changes/static-cursor-self-update-detection-rules.md` carries the
  exact operator-applied wording for `.claude/rules/wire-protocol.md:44-46`
  (the `set_pos` envelope entry) and `.claude/rules/wire-results.md:66-70`
  (the positioned-updates bullet): a plain `SQL_POSITION` with
  `SQL_LOCK_NO_CHANGE` stays host-local, while a lock-changing `SQL_POSITION`
  with `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` crosses as
  `SET_POS_OPERATION_POSITION`. The `proto/statement.proto:115-119` comment on
  `SetPosOperation` now states the same distinction.

### WIR010 — medium — `V-DOC` — `code-path` — resolved

- **Evidence.** `docs/adr/0041-scrollable-cursor-concurrency.md:60-61,265-267`;
  `proto/driver.proto:129,161`.
- **Compatibility direction.** Proposed ADR vs implemented proto.
- **Failure mode.** ADR 0041 (Proposed) assigns
  `HelloRequest.supports_live_cursors = 19` and
  `HelloResponse.supports_live_cursors = 26`, which are already
  `supports_browse_connect = 19/26`. If implemented as written, the capability
  bit would be reused with a different meaning; the schema guard would reject
  the rename, but the ADR is the design record and its "next free" claim is
  wrong.
- **Problem.** Proposed wire field numbers collide with an implemented
  capability bit.
- **Smallest proposed fix.** Update ADR 0041's proposed field numbers to the
  next free (20/27) and note the `supports_browse_connect` occupancy.
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved (2026-12-30, task WIR010). ADR 0041 now proposes `HelloRequest.supports_live_cursors = 20` and `HelloResponse.supports_live_cursors = 27` and notes the implemented `supports_browse_connect = 19/26` occupancy.

### WIR011 — low — `V-PARITY` — `code-path` — resolved

- **Evidence.** `samples/rust-sample/src/backend/csv_backend.rs:723-725,784-789,813`;
  `samples/csharp-sample/src/Controller/RequestRouter.cs:130-313`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java:152-369`;
  `test-harness/src/bin/mock_sidecar/mod.rs:2213-2313,3715-3758`.
- **Compatibility direction.** Host → Rust/C#/Java sample sidecar.
- **Failure mode.** The host sends `max_bytes = HOST_PAGE_BYTES` on every
  page-carrying request; the Rust/C#/Java samples pass only `max_rows` and
  ignore `max_bytes`, while the mock stops a page at the byte budget
  (`take_page`/`page_bounds`). A sample page can exceed the requested byte
  budget; the host still decodes it, so no wrong result, but the protocol bound
  is not honored.
- **Problem.** The three sample server SDKs do not implement the `max_bytes`
  page bound.
- **Smallest proposed fix.** Thread `max_bytes` into the sample page builders
  and stop at the encoded page length (or document the samples as row-only).
- **Scope.** One reviewable PR (three samples).
- **Status.** resolved (2026-12-30, task WIR011). The Rust, C#, and Java samples now bound each page by the encoded `Page` length as well as `max_rows`, matching the mock (`max_bytes = 0` disables the byte stop; one row is always returned).

## Disputed — human decision required

None. The cartographer accepted all 11 findings in the counter-round.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

Cold-read candidates refuted in code (full list in `docs/wire/wire-review.md`):

- `HelloRequest.min_version`/`max_version` no consumer: version pin enforced via
  `HelloResponse.version` (`sdk/src/sidecar.rs:1057`) and
  `Request.protocol_version` (`crates/flex-odbc-server/src/service.rs:63`);
  fields are advisory.
- `HelloResponse.implementation` no consumer: informational.
- 14 of 17 `HelloRequest` bool bits ignored by in-repo servers: host gates on
  `HelloResponse` bits; request bits advisory.
- `GetInfoResponse.number` `int64` vs `GetInfoValue.number` `uint64`
  (`proto/connection.proto:45,70`): both varint wire type 0; no negative
  advertisement values.
- `schema_compat.rs` does not require reserving a removed base field: guard gap
  noted in WIR001; test change out of scope.
- `proto/service.proto` stale pipe comment: included in WIR006.
- `wire-protocol.md:138-140` mock/Java declare nothing: mock default empty
  (`test-harness/src/bin/mock_sidecar/mod.rs:4706`); Java none.
- `wire-protocol.md:171-174` schema guard skip: documented; CI sets
  `origin/main` and the gate sets the merge base.
- ADR 0023 older `Capabilities` struct: historical; later ADRs extend.
- C#/Java `RequestRouter` `SetAttribute` text ignored: samples return an error;
  no capability bit.
- C#/Java `GrpcService` duplicate hello: host sends one hello per channel.
- C#/Java `GrpcService` protocol version mismatch shape: both map to `08001`;
  host always sends 1.
- Rust Router `supports_browse_connect=false`: capability-gated; host returns
  `HYC00`; mock is browse-capable.
- `EnumerateResponse` no diagnostics: included in WIR007.
- `BrowseConnectResponse.diagnostics` host consumer: verified
  `sdk/src/odbc/connect.rs:341-345`.

## Accepted by design (not findings)

- `HelloRequest.min_version`/`max_version` advisory; version pin enforced by
  `HelloResponse.version` and `Request.protocol_version`.
- 14 of 17 `HelloRequest` bool bits advisory; host gates on `HelloResponse`.
- Rust Router hardcodes `supports_browse_connect: false` and returns `HYC00`
  for `browse_connect` (`crates/flex-odbc-server/src/router.rs:304,630-633`):
  capability-gated; host returns `HYC00` before sending
  (`sdk/src/odbc/connect.rs:236`); mock is the browse-capable sidecar.
- `HelloResponse.implementation` informational.
- `GetInfoResponse.number` `int64` vs `GetInfoValue.number` `uint64`: same
  varint wire type; no negative advertisement values.
- ADR 0023's 8-field `Capabilities` struct is historical; later ADRs extend it;
  no wire impact.
- `wire-protocol.md:171-174` schema guard skips without `PROTO_COMPAT_BASE`:
  documented; CI sets `origin/main`, gate sets merge base.
- `wire-protocol.md:138-140` mock/Java declare nothing: mock default empty;
  Java none.
- C#/Java statement-scope `SetAttribute` ignores the `text` oneof: samples
  return an error for unsupported attribute values; no capability bit.
- C#/Java `GrpcService` duplicate hello and protocol-version mismatch shape:
  host sends one hello per channel and always version 1; both map to
  `08001`/transport failure.

## Suggested order

Ranked by compatibility risk:

1. **WIR001** — reserve removed proto field 3 before any future reuse.
2. **WIR002** — complete the server SDK reply-shape table (host-visible SQLSTATE
   mapping on browse/auth error paths).
3. **WIR003** — align C#/Java/mock cancel replies with ADR 0002.
4. **WIR004** — add the one-data-request busy rule and late release to C#/Java.
5. **WIR010** — fix the ADR 0041 field-number collision before implementation.
6. **WIR011** — honor `max_bytes` in the three sample sidecars.
7. **WIR005** — return `HYC00` for unhandled `GetTypeInfo`/`Bulk` in C#/Java.
8. **WIR006**, **WIR007**, **WIR008**, **WIR009** — wire-rule and proto-comment drift.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs
through `scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task
is one area, one PR, with a non-empty `touches`. Never queue a disputed
finding, a protocol/ADR change, a baseline refresh, or a finding that touches
`.claude/`.

- Queueable code findings: **WIR002, WIR003, WIR004, WIR005, WIR011**.
- Not queued: **WIR001** (proto change), **WIR010** (ADR change), **WIR006–WIR009**
  (`.claude/rules/` edits).

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `WIR` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `WIR` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind wire-protocol` or
`/wire-protocol-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/wire/agreed-findings.md -Prefix WIR -BaselineRef HEAD`.
