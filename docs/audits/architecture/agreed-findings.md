# Agreed architecture findings

Current state (2026-12-27): the architecture audit ran against `origin/main` @
`64fbc701` (#998; the tree is `b91f730c`, whose code is identical to the base —
only docs differ). Carried from the 2026-12-14 ledger (ARC001–ARC025), **five findings
were open** — ARC015 (medium) and ARC022–ARC025 (low) — and **all five closed this run**:
the intervening work fixed ARC015's residual wire-direction text and ARC022–ARC025.
Three new findings were evaluated: **ARC026 (medium), ARC027 (low), ARC028 (low)**.
The 2026-12-27 Grok review reconciliation added **six findings: ARC029 (high),
ARC030–ARC032 (medium), ARC033–ARC034 (low)**. Nothing is disputed.

- Counts: **5 carried open** (ARC015, ARC022–ARC025), **5 closed this run** (ARC015,
  ARC022–ARC025), **3 new** (ARC026–ARC028), **6 Grok-reconciliation new** (ARC029–ARC034),
  **0 disputed**, **0 withdrawn this run**. Cumulative: **22 fixed, 2
  withdrawn, 1 rejected, 9 accepted-open.**
- Audit date: 2026-12-26; Grok reconciliation: 2026-12-27. Audit base:
  `64fbc701` (`origin/main`, #998); tree `b91f730c` (document-audit commit;
  code identical to the base). Prior audit base: `98983e42` (#610),
  re-verified at `4b2f09a0` (#611). Branch `chore/audit-2026-12-26`.
- Inputs: `docs/architecture/code-map.md` (cartographer refresh at `64fbc701`,
  767 lines) and `docs/architecture/design-review.md` (evaluator; new findings
  ARC026–ARC028), both re-checked against `b91f730c`; `.local/grok-reviews/01-architecture-review.md`
  (Grok, tree `1b7ff536`, 2026-12-23) for the reconciliation. The code-map and
  design-review are git-ignored snapshots; this file is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified ARC026–ARC028 in code
  (`file:line`), accepting all three, and confirmed the prior-finding statuses
  (ARC015, ARC022–ARC025 fixed; ARC036 still open; ARC038 was already resolved by
  S1 + S6 + P1 + A5 and is closed; DP021 was already fixed by #802/#806 and is
  closed). No finding was disputed, so no second counter-round ran. The
  2026-12-27 Grok reconciliation re-verified every Grok-only finding at
  `b91f730c` (code identical to `64fbc701`); see the reconciliation section at
  the end. Nothing requires a human decision.
- Role note: the cartographer and evaluator stages ran as their own read-only
  agents against the same briefs; the architect ran the counter-round and wrote
  this deliverable. No implementation code changed.
- Line numbers below are at `b91f730c` (code identical to `64fbc701`).
- No source code, test, spec, baseline, or configuration changed in this task.
  Each accepted finding maps to one reviewable change through the normal roles.
  Rule and agent-definition drift is recorded in `docs/deferred.md`.

These are findings, not a rewrite plan. Each is scoped to one reviewable change.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| ARC026 | medium | adversarial input / performance | ANSI whole-character truncation re-encodes the growing prefix per character (O(n²)) on sidecar-controlled descriptor text | `sdk/src/odbc/ffi/strings.rs` |
| ARC027 | low | guard that cannot fail / documented-rule violation | Fixed: the export-surface guard matches "N exported symbols" and scans `.claude/rules/`; counts are 67/96/31 | `scripts/check-docs-export-surface.ps1`, `docs/developer/conformance-matrix.md`, `.claude/rules/odbc-info.md`, `.claude/rules/odbc-strings-wide.md` |
| ARC028 | low | documented-rule violation | The normative wire rule still omits the `date`/`time` `Value` kinds (ARC036 residual) | `.claude/rules/wire-protocol.md` |
| ARC029 | high | transport error mapping / documented-rule violation | gRPC `DeadlineExceeded` maps to fatal `Protocol`, so a query timeout can shut down the session instead of returning `HYT00` | `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs`, `sdk/src/odbc/response.rs`, `sdk/src/odbc/handles/channel.rs` |
| ARC030 | medium | module boundaries / dependency cycles | Host modules form production dependency cycles (`oauth`↔`odbc`, `platform`↔`oauth`, `launcher`↔`odbc`, `config`↔`odbc`/`setup_engine`, `trace`↔`odbc`) | `sdk/src/{oauth,odbc,platform,launcher,config,setup_engine,trace}` |
| ARC031 | medium | concurrency / latent race | `CursorGuard` takes the cursor out of `StmtState` and `restore_cursor` can overwrite a state change made during a fetch | `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/handles/statement.rs` |
| ARC032 | medium | SQL normalization / design gap | The default `tsql` profile unwraps `{fn ...}` without Appendix E renames, so ODBC scalar function names reach the sidecar | `sdk/src/odbc/sql_normalize/mappings.rs`, `sdk/src/odbc/sql_normalize/mod.rs` |
| ARC033 | low | teardown / deferred notice | Deferred teardown notices flush only when a later request or notice takes the slot; an idle session keeps them queued | `sdk/src/sidecar.rs` |
| ARC034 | low | encapsulation / visibility | `Cursor.page`, `ResultSet.result`, and `TypeInfo` fields expose proto types as `pub` | `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/type_info.rs` |

Closed this run (sections below, status updated):

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| ARC015 | medium | specification drift / documented-rule violation | Fixed: the wire rule now carries `input_output_type`; the residual guard gap is ARC027 | `.claude/rules/wire-protocol.md`, `scripts/check-docs-export-surface.ps1` |
| ARC022 | low | dead-code suppression (judgment call) | Fixed: the module-wide `#![allow(dead_code)]` is gone | `sdk/src/platform/winhttp.rs` |
| ARC023 | low | test-design correctness / documented-rule violation | Fixed: non-ASCII `ExecMode::Char` cases are rejected | `test-harness/src/query_baselines.rs` |
| ARC024 | low | test coverage (judgment call) | Fixed: the shared DM provisioning helper has a mutating-path self-test | `scripts/dm-provisioning.ps1` |
| ARC025 | low | comment convention / documented-rule violation | Fixed: the two cited Java comments no longer say "legacy" | `samples/java-sample/.../backend/SidecarBackend.java`, `.../backend/H2QueryFixtureCoverageTest.java` |

### ARC015 — medium — normative wire rule still omits the parameter direction (reduced by #611)

#611 (`4b2f09a0`, DOC054–DOC058) applied most of this finding in the main session:
the export/function counts (now "64 supported ids (92 exported symbols, 30
wide)"), the `SQLBindParameter` kinds (`SQL_PARAM_INPUT`/`_INPUT_OUTPUT`/
`_OUTPUT` implemented; only the 3.8 streamed kinds `HYC00`; other values
`HY105`), the C-target matrix (`SQL_C_DEFAULT`/`NUMERIC`/`BINARY`/`GUID`/
interval implemented; `SQL_C_BINARY` on a non-binary source `HYC00`; an
undefined pair `07006`), and the sample-backend split (Rust/C# CSV-backed, Java
H2 by default); it also added the normalization and `unimplemented_functions`
wire bullets. One drift class remains.

- Evidence (residual): `.claude/rules/wire-protocol.md:53` still describes
  `` `repeated Parameter { number, sql_type, value }` `` with no direction
  field, while the wire carries `input_output_type` and `OutputParameter`
  (`proto/statement.proto:52-57,62`) and the capability
  `supports_output_parameters`. `git grep input_output_type 4b2f09a0 --
  .claude/rules` returns nothing. The export-surface guard
  `scripts/check-docs-export-surface.ps1:251-257` still does not scan
  `.claude/rules/`, so the now-correct count is unguarded.
- Problem: the normative, path-scoped wire rule tells a reader that
  `SQLBindParameter` sends no direction, which contradicts the shipped
  `input_output_type`/`OutputParameter` fields and the capability. A coder or
  tester following the rule would omit the direction on a new path or
  mis-test it. This violates CLAUDE.md's "comments/docs describe current
  behavior" and the rule-first precedence.
- Smallest fix: add `input_output_type` to the `Parameter` bullet and name
  `OutputParameter`/`supports_output_parameters`; add `.claude/rules/` to the
  export-surface guard's `$CountFiles`.
- Scope: one docs-only change to `.claude/rules/wire-protocol.md` plus the
  guard. The rule-file edit is interactive-only (queue tasks cannot write
  `.claude/`); the guard edit can ride the same change.
- Classification: documented-rule violation. Counter-round: accepted as still
  open; #611 reduced it to the wire bullet.
- Status: **fixed** (2026-12-26). `.claude/rules/wire-protocol.md:63,67` now
  carries `input_output_type` and `.claude/rules/wire-capabilities.md:26-29`
  covers `supports_output_parameters`; the directionless `Parameter` bullet no
  longer exists. The residual export-guard gap is ARC027.
- Not queued — operator-applied (historical): the residual
  `.claude/rules/wire-protocol.md:53` edit was a sensitive deliverable, so no
  lane task could apply it. The 2026-12-12 `docs/deferred.md` ARC015 entry should
  be narrowed when it is next touched.

### ARC022 — low — module-wide dead-code suppression in production host code

- Evidence: `sdk/src/platform/winhttp.rs:15` carries `#![allow(dead_code)]`
  covering the whole file; its rationale comment `:11-13` says it exists for
  test-only helpers. The repo's established idiom is item-scoped
  (`sdk/src/transport.rs:298`).
- Problem: a module-wide allow hides real dead code across a large WinHTTP
  helper instead of only the intended test-only items. There is no live defect;
  this is a containment and reviewability concern.
- Smallest fix: delete the inner attribute and put `#[allow(dead_code)]` on the
  test-only helpers.
- Scope: one PR in `sdk/src/platform/winhttp.rs` plus a build/clippy check.
- Classification: judgment call. Counter-round: accepted.
- Status: **fixed** (2026-12-26). `sdk/src/platform/winhttp.rs:12-15` states no
  `dead_code` allow is needed; no module-wide allow remains in `:1-25`.
- Queued as `arch-f22-winhttp-dead-code`, branch
  `feat/winhttp-scoped-dead-code`, lane 1 (closed).

### ARC023 — low — harness ANSI execute path encodes UTF-8, not the active code page

- Evidence: `test-harness/src/query_baseline_replay.rs:98` sends
  `case.sql.as_bytes()` for `ExecMode::Char`; the pattern recurs at
  `test-harness/src/dm/query.rs:237,437,472,517,556,626,665,798`.
  `.claude/rules/wire-protocol.md:145` states ANSI entrypoints receive the
  active code page and the host must encode/decode via `CP_ACP`
  (`sdk/src/platform.rs:1317` `encode_ansi`), not UTF-8. The parse site is
  `test-harness/src/query_baselines.rs:216-224`.
- Problem: latent today because every non-ASCII row uses `execAs: wchar` and
  reaches the `W` entrypoints. A future ANSI case with non-ASCII SQL would
  silently mis-encode. This is a test-device correctness issue, not driver
  behavior.
- Smallest fix: reject non-ASCII SQL for `ExecMode::Char` in
  `query_baselines.rs::parse_case`, or execute `Char` through
  `flex_odbc::platform::encode_ansi`; apply the same at the `dm/query.rs` sites.
- Scope: one PR in
  `test-harness/src/{query_baseline_replay.rs,query_baselines.rs,dm/query.rs}`
  plus a unit test that a non-ASCII ANSI case is rejected or encoded with
  CP_ACP.
- Classification: documented-rule violation (test device). Counter-round:
  accepted.
- Status: **fixed** (2026-12-26). `test-harness/src/query_baselines.rs:272-275`
  rejects non-ASCII `ExecMode::Char`; test `non_ascii_char_case_is_rejected` at
  `:782`. `dm/query.rs` consumes `QueryCase` from `query_baselines`.
- Queued as `arch-f23-harness-ansi-codepage`, branch
  `fix/harness-ansi-codepage`, lane 2 (closed).

### ARC024 — low — shared DM provisioning helper lacks a mutating-path self-test

- Evidence: `scripts/dm-provisioning.ps1:91` (`New-DmRegistryProvisioning`),
  `:196` (`Remove-DmRegistryProvisioning`), and `:226-244`
  (`Test-DmRegistryProvisioningClean`) are now the single implementation behind
  `scripts/test-dm.ps1` and `scripts/perf.ps1` (ARC019). The flags
  `-RefusePreExisting`/`-DriverRegistration`/`-CreateUserDsn` are exercised only
  in the elevated tier (`scripts/test-dm.ps1:1256,1442`), and `-SelfTest`
  (`:1545-1548,1873,1926`) passes only `-EnsureIniRoot`.
- Problem: a regression in the refuse-pre-existing, registration, DSN
  create/remove, or exception-cleanup branches surfaces only in the elevated DM
  tier (and only on the nightly runner), not in the ordinary self-test.
- Smallest fix: extend `-SelfTest` with an HKCU throwaway root through the
  create/refuse/remove/clean cycle.
- Scope: one PR in `scripts/{dm-provisioning,test-dm}.ps1`.
- Classification: judgment call (D2 concentrated the logic into one shared
  file). Counter-round: accepted.
- Status: **fixed** (2026-12-26). `scripts/dm-provisioning.ps1:307`
  `Invoke-DmRegistryProvisioningSelfTest` exercises create/refuse/clean;
  `-SelfTest` dispatch at `:492`.
- Queued as `arch-f24-dm-provision-selftest`, branch
  `fix/dm-provisioning-selftest`, lane 1 (closed).

### ARC025 — low — history wording in Java comments

- Evidence:
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/SidecarBackend.java:33`
  ("(legacy path)") and
  `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2QueryFixtureCoverageTest.java:77`
  ("The three legacy cases this slice must not disturb.").
- Problem: CLAUDE.md "Working conventions" requires comments to describe
  current behavior and forbids history wording ("legacy", "formerly", "used
  to"); history belongs in the ADR and git.
- Smallest fix: reword both comments to state what the path/case is.
- Scope: one PR in the two Java files.
- Classification: documented-rule violation. Counter-round: accepted.
- Status: **fixed** (2026-12-26). Both cited sites no longer contain "legacy"
  (`SidecarBackend.java:33`, `H2QueryFixtureCoverageTest.java:77`). Spread:
  six remaining "legacy" comments in `samples/` (`csharp-sample/.../ResponseFactory.cs:129`,
  `ResultProjection.cs:96`; `java-sample/.../ResponseFactory.java:108`,
  `H2NullabilityTest.java:22`; `rust-sample/.../response_factory.rs:114,291`)
  describe the current fallback fields; `H2QueryFixtureCoverageTest.java:94,99`
  has the identifier `LEGACY_KEYS`, not a comment. Judgment call, not refiled.
- Queued as `arch-f25-java-comment-wording`, branch
  `feat/java-comment-convention`, lane 2 (closed).

### ARC026 — medium — quadratic ANSI whole-character truncation on sidecar-controlled descriptor text

- Evidence:
  - `sdk/src/odbc/ffi/strings.rs:252-266` (`write_output_string_whole_chars`):
    per character, `prefix.clone()` then `encode_ansi(&candidate)` over the
    growing prefix.
  - `sdk/src/odbc/ffi/strings.rs:364-378` (`write_desc_rec_name`): the same
    prefix-clone + re-encode loop.
  - Callers: `sdk/src/odbc/ffi/statement/descriptor.rs:456-466` (ANSI
    `SQLGetDescField` character fields) and `sdk/src/odbc/ffi/catalog.rs:204`
    (`SQLGetDescRec` name).
  - Source strings: `sdk/src/odbc/descriptor/record.rs:364-385`
    (`column.name`, `detail.type_name`, `detail.local_type_name`,
    `detail.table_name`, `detail.base_column_name`, `detail.schema_name`,
    `detail.catalog_name`) — sidecar `Column`/`ColumnDetail` values with no
    read-side length bound. `MAX_IDENTIFIER_LEN = 128`
    (`sdk/src/odbc/descriptor/mod.rs:68`) is enforced only on `SQLSetDescField`
    (`descriptor/mod.rs:1113`), not on materialization.
- Problem: a sidecar reply can carry a large `Column.name`/`type_name` (the
  only cap is `MAX_MESSAGE_SIZE`, 64 MiB). An application that calls
  `SQLGetDescField`/`SQLGetDescRec` with a large `BufferLength` makes the host
  re-encode the growing prefix once per character: O(n²) `WideCharToMultiByte`
  work and allocations. A 64 KiB name with a 64 KiB buffer is ~4 billion
  character operations; a 1 MiB name is ~10¹². The host hangs on a reply it
  accepted as valid.
- Spread checked: `write_output_string_whole_chars_short`
  (`strings.rs:288-328`) encodes each character once (O(n) calls, no prefix
  clone); `write_desc_rec_name_wide` (`:402-440`), `write_wide_output_string`
  (`:449-492`), `write_wide_output_string_bytes_whole_units` (`:506+`),
  `write_output_string` (`:215-224`), and `write_bytes` (`:180-213`) are O(n).
  Only the two ANSI whole-character helpers are quadratic.
- Smallest fix: replace the prefix-clone loop in both helpers with the
  per-character accumulate loop already used by
  `write_output_string_whole_chars_short` (encode each character once into a
  `Vec<u8>` until `capacity`), or encode the full string once and truncate at
  the last character boundary that fits. Add a unit test with a long
  multi-byte source and a large buffer.
- Scope: one PR in `sdk/src/odbc/ffi/strings.rs` plus the unit test.
- Classification: judgment call (no explicit rule against O(n²), but the host
  must not perform unbounded work on a sidecar reply; CLAUDE.md's
  "validate lengths before allocating" and the adversarial-input lens).
- Counter-round: accepted (medium).
- Status: **fixed** (2026-12-29, task ARC026). Both helpers now use the shared
  `encode_whole_char_prefix` scan (each character encoded once, O(n)); the unit
  test `whole_char_writers_scan_long_multibyte_sources` covers long multi-byte
  sources.

### ARC027 — low — export-surface guard cannot fail on the export count and does not scan `.claude/rules/`

- Evidence:
  - `scripts/check-docs-export-surface.ps1:89`:
    `$ExportCountPattern = '(?i)\b(' + $NumberToken + ')\s+(?:exported\s+)?(?:exports|entrypoints)\b'`.
    It matches "N exports"/"N entrypoints" but not the "N exported symbols"
    phrasing used by the docs, so the export-count check is inert for them.
  - `scripts/check-docs-export-surface.ps1:480-486`: `$CountFiles` lists
    `docs/developer/conformance-matrix.md`, `docs/developer/odbc-support.md`,
    `docs/roadmap.md`, `README.md`, `DEVELOPMENT.md`; it does not include
    `.claude/rules/`.
  - Concrete drift: `docs/developer/conformance-matrix.md:134` says "66
    supported ids, 95 exported symbols, 31 wide"; `docs/developer/odbc-support.md:118`
    says "67 supported ids, 96 exported symbols, 31 wide forms";
    `sdk/abi-tests/exported-symbols.txt` has 96 symbols and 31 wide forms
    (verified by count). `.claude/rules/odbc-info.md:83-84` says "65 supported
    ids (93 exported symbols, 30 of them wide forms)";
    `.claude/rules/odbc-strings-wide.md:44` says "thirty wide entrypoints".
  - The wide-count pattern (`:90`, `:503-507`) does match "31 wide", so the
    wide count is guarded; the export count is not.
- Problem: the guard is the documented surface check for the export list, but
  it cannot catch a wrong "N exported symbols" count, and it never reads the
  normative `.claude/rules/` files. The docs already disagree (95 vs 96) and
  the rules are stale (93/30 vs 96/31). This is the residual of ARC015's guard
  gap.
- Smallest fix: extend `$ExportCountPattern` to match `exported symbols`
  (e.g. `(?:exports|entrypoints|exported\s+symbols)`), add `.claude/rules/`
  to `$CountFiles`, and correct the stale counts in
  `conformance-matrix.md:134`, `odbc-info.md:83-84`, and
  `odbc-strings-wide.md:44`. Add a self-test case using the "N exported
  symbols" phrasing.
- Scope: one PR in `scripts/check-docs-export-surface.ps1` plus the doc/rule
  count corrections. The `.claude/rules/` edit is interactive-only, as ARC015
  noted.
- Classification: documented-rule violation (the guard is the documented
  surface check; the rule files are normative).
- Counter-round: accepted (low).
- Status: **fixed** (2026-12-31, PR #1163). `$ExportCountPattern` matches "N exported symbols"; `$CountFiles` enumerates `.claude/rules/*.md`; counts in `docs/developer/conformance-matrix.md`, `.claude/rules/odbc-info.md`, and `.claude/rules/odbc-strings-wide.md` are 67 supported ids, 96 exported symbols, 31 wide. Self-tests cover the phrasing and the rules scan path.

### ARC028 — low — normative wire rule still omits `date`/`time` `Value` kinds

- Evidence: `.claude/rules/wire-protocol.md:100-101` says a non-NULL cell
  carries a typed `Value` "(integer, decimal, double, bit, text, timestamp, or
  binary)"; `proto/row.proto:31-32` defines `DateValue date = 8` and
  `TimeValue time = 9`.
- Problem: the path-scoped wire rule is the normative contract a coder or
  tester follows; it lists seven kinds where the schema has nine. A reader
  could treat `date`/`time` as unknown or omit them from a new decoder.
- Smallest fix: add `date` and `time` to the list at
  `.claude/rules/wire-protocol.md:100-101`.
- Scope: one docs-only change to `.claude/rules/wire-protocol.md`.
- Classification: documented-rule violation. Operator-applied (a lane cannot
  write `.claude/`), same constraint as ARC015/ARC036.
- Counter-round: accepted (low).
- Status: **fixed** (2026-12-31, task WIR007).
  `docs/agent-changes/wire-protocol-date-time-kinds.md` carries the exact
  operator-applied wording for `.claude/rules/wire-protocol.md:100-101` (adds
  `date` and `time` to the `Value` kinds). Residual of ARC036.

### ARC029 — high — gRPC `DeadlineExceeded` is treated as a fatal protocol error

- Evidence:
  - `sdk/src/ipc/grpc.rs:683-700` (`with_deadline`) attaches the operation's
    absolute deadline as `grpc-timeout`; `:807-826` (`map_status`) handles
    `Cancelled`, `Unavailable`, auth codes, `FailedPrecondition`,
    `ResourceExhausted`, the message-limit text, and handler-panic `Internal`;
    every other code, including `Code::DeadlineExceeded`, falls to
    `IpcError::Protocol` at `:820-824`.
  - `sdk/src/ipc/grpc.rs:842-847` (`is_fatal`) treats `Protocol` as fatal;
    `sdk/src/error.rs:572-582` (`transport_applied_fate`) does not list
    `Protocol`; `sdk/src/odbc/response.rs:61-65` sets
    `Fate::ShutdownTransport`; `sdk/src/odbc/error.rs:106-112` (`finish`) calls
    `env.shutdown()`.
  - `sdk/src/odbc/handles/channel.rs:62-70` has `HostOnly`, `Open`,
    `IdleClosed`, `Dead`; only `IdleClosed` reopens (`:198-268`).
  - The normative wire rule says a missed deadline cancels only that RPC and
    keeps the session usable (`.claude/rules/wire-protocol.md`, "Data dispatch
    is ordered" bullet); `docs/developer/sidecar-guide.md:1335-1342` says the
    server answers `HYT00` in the envelope, not a gRPC `DeadlineExceeded`
    status; `docs/test-specs/phase-10/server-resource-bounds.md:155-159,391-394`
    records that `map_status` treats unknown statuses as fatal and `sdk/` is out
    of scope.
- Problem: the host sends the same absolute deadline to the server and enforces
  it locally. When the client-side gRPC deadline expires first, tonic reports
  `DeadlineExceeded`; `map_status` turns that into fatal `Protocol`, so a query
  that hits `SQL_ATTR_QUERY_TIMEOUT` can shut down every connection on the
  session instead of returning `HYT00`. The two timeouts race, and no code
  handles `DeadlineExceeded`; the phase-10 spec records the fatal mapping as
  out of scope.
- Smallest fix: map `Code::DeadlineExceeded` to the per-request timeout
  (`IpcError::Timeout` or `Server`) so the session stays usable; add a unit test
  next to the message-limit case in `status_mapping_is_explicit` at
  `sdk/src/ipc/grpc.rs:1942-2030`.
- Scope: one PR in `sdk/src/ipc/grpc.rs` plus the unit test.
- Decision (2026-12-27, owner): option 1 — keep the ODBC timeout attributes as
  the deadline source (`SQL_ATTR_QUERY_TIMEOUT` for query/catalog,
  `SQL_ATTR_LOGIN_TIMEOUT` for connect/auth, `SQL_ATTR_CONNECTION_TIMEOUT` for
  info/describe/attribute/disconnect) and map `Code::DeadlineExceeded` to
  `IpcError::Timeout` so `request_failure` posts the operation's timeout
  SQLSTATE (`HYT00` for query/login, `HYT01` for connection) and the session
  stays usable. Option 2 (a `SQL_STILL_EXECUTING` response path) is not chosen.
- Classification: documented-rule violation (wire rule) / transport error
  mapping.
- Counter-round: accepted (high) from the Grok review reconciliation (Grok H1);
  re-verified at `b91f730c`.
- Status: **fixed** (2026-12-28, task CMP025). `map_status` maps
  `Code::DeadlineExceeded` and tonic's server timeout cancellation to
  `IpcError::Timeout { deadline_ms }` with the call's whole-millisecond budget
  (`sdk/src/ipc/grpc.rs`); `request_failure` posts the operation's timeout
  SQLSTATE and the session stays usable. Tests:
  `deadline_exceeded_maps_to_a_per_request_timeout` and
  `a_server_expired_grpc_timeout_is_a_per_request_timeout`.

### ARC030 — medium — module dependency cycles inside the host crate

- Evidence (production code only):
  - `oauth` → `odbc`: `sdk/src/oauth/browser.rs:17`, `oauth/config.rs:18`,
    `oauth/device.rs:24`, `oauth/discovery.rs:19`, `oauth/http.rs:17`,
    `oauth/mod.rs:161`, `oauth/token.rs:20`, `oauth/cache.rs:26`,
    `oauth/interactive.rs:22`, `oauth/pkce.rs:20` import
    `crate::odbc::auth::AuthError` (and `odbc::SQLUSMALLINT`). `odbc` → `oauth`:
    `sdk/src/odbc/auth.rs:21-43`, `odbc/auth/oauth_flow.rs:13-19`,
    `odbc/auth/seams.rs:9-19`, `odbc/handles/connection.rs:12-13`.
  - `platform` → `oauth`: `sdk/src/platform/token_store.rs:18-19`,
    `platform/winhttp.rs:37`. `oauth` → `platform`: `oauth/browser.rs:30`,
    `oauth/cache.rs:202`, `oauth/device.rs:98`, `oauth/http.rs:1034`.
  - `launcher` → `odbc`: `sdk/src/launcher.rs:28` (`use crate::odbc::handles::Channel`).
    `odbc` → `launcher`: `odbc/handles/channel.rs:19`, `odbc/handles/env.rs:18`.
  - `config` → `odbc`: `sdk/src/config.rs:24-26`; `config` → `setup_engine`:
    `config.rs:28`. `setup_engine` → `config`: `setup_engine/engine.rs:23`;
    `setup_engine` → `odbc`: `setup_engine/engine.rs:1321`
    (`crate::odbc::sql_normalize::SqlDialect`).
  - `trace` → `odbc`: `sdk/src/trace.rs:24-25`. `odbc` → `trace`:
    `odbc/handles/channel.rs:512`, `odbc/ffi/allocation.rs:95`,
    `odbc/auth/echo.rs:759`.
- Problem: lower layers depend on the ODBC domain for error types, constants,
  and small enums, and the domain depends back on them. Modules cannot be
  understood, tested, or moved on their own; a change in `odbc` can ripple into
  `config`, `oauth`, and `trace`.
- Smallest fix: move `AuthError`, `SqlDialect`, and the ODBC constants that
  `config`/`oauth`/`trace` need into neutral modules (next to `connstr`,
  `secret`, `error`); make `config` import `Schema` from `connstr` directly
  (`setup_engine/schema.rs:7` already re-exports it from there); give
  `launcher` a small callback trait instead of `Channel`.
- Scope: one PR per cycle group, or one module-boundary PR; overlaps the
  existing `11-connstr-neutral`, `11-auth-split`, `11-platform-split`,
  `11-trace-facade`, and `11-adr-sidecar-client-seam` tasks (ARC057, ARC060, ARC061,
  ARC066, ARC085).
- Decision (2026-12-27, owner): still open; needs a follow-up task. The five
  named tasks are landed and closed and did not break the import cycles; queue
  a new module-boundary task (or one per cycle group) to move `AuthError`,
  `SqlDialect`, and the shared ODBC constants into neutral modules, make
  `config` import `Schema` from `connstr`, and give `launcher` a callback trait
  instead of `Channel`.
- Classification: module boundaries / dependency cycles (judgment call).
- Counter-round: accepted (medium) from the Grok review reconciliation (Grok
  M2); re-verified at `b91f730c`.
- Status: **fixed** (2026-12-30, task `refactor-f30-host-module-cycles`).
  The shared token-cache types and HTTP policy types now live in neutral
  `sdk/src/token_cache.rs` and `sdk/src/http_policy.rs` (re-exported at their
  old `oauth` paths); `platform` imports them from those modules, removing
  `platform -> oauth`. `oauth/config.rs` imports `ConnectionString` from
  `connstr`, removing `oauth -> setup_engine`. The production graph among the
  seven host modules is acyclic, pinned by
  `test-harness/tests/host_module_cycles.rs`.

### ARC031 — medium — a fetch holds the cursor outside the statement state

- Evidence:
  - `sdk/src/odbc/ffi/statement/fetch.rs:1430-1462` (`CursorGuard`) takes the
    cursor with `statement.take_cursor()` and returns it on drop with
    `statement.restore_cursor(...)`; callers at `:1184`, `:1264`, `:1321`,
    `:1486`, `:2186`, `:2765`, and `ffi/statement/bulk.rs:849`.
  - `sdk/src/odbc/handles/statement.rs:1017-1025` (`has_open_cursor`) is false
    while the cursor is out; `:1041-1047` (`take_cursor`) leaves `cursor: None`;
    `:1050-1078` (`restore_cursor`) writes the cursor back and can rebuild
    `Executed` from `Prepared` or `Allocated`.
  - `sdk/src/odbc/ffi/statement/mod.rs:285`, `:837-840`, `:1896-1899` also
    take/restore the cursor.
- Problem: taking the cursor out avoids holding the state lock across I/O,
  which is good, but while a fetch runs the statement looks like it has no open
  cursor. `restore_cursor` does not check whether another call changed the
  state in between; it can put the old cursor back into a `Prepared` or
  `Allocated` state. ODBC forbids most concurrent calls on one statement but
  allows `SQLCancel`/`SQLCancelHandle` from another thread; any path that
  changes statement state during a fetch can be overwritten by the restore.
  Today cancel does not change cursor state, so this is latent.
- Smallest fix: add a `cursor_checked_out` flag (or an `Executing` state); make
  `restore_cursor` drop the cursor if the state changed while it was out.
- Scope: one PR in `sdk/src/odbc/handles/statement.rs` and
  `sdk/src/odbc/ffi/statement/fetch.rs` plus a regression test; overlaps the
  DP021 `StmtState` design debt and ARC079 cursor ownership.
- Decision (2026-12-27, owner): confirmed bug/latent race; no test covers
  execute → fetch with the cursor out → an ODBC function that checks the open
  cursor. Current `StmtState` is `Allocated`, `Prepared { query, columns }`,
  `Executed { origin, row_count, cursor: Option<ResultSet> }`, and
  `NeedData { prior, dae }` (`statement.rs:629-648`). Keep `Executed` as the
  post-execution state: it may or may not hold a cursor/result set (a query
  with no result has no cursor, and `SQLMoreResults` may close or open a
  cursor); do not add a separate `CursorOpen` state. Add an `Executing` state
  for an in-flight query (cancel is allowed only while the query is executing);
  optionally add a `Preparing` state so a prepare can be cancelled too. The
  statement owns the cursor and delegates; while a fetch has the cursor checked
  out, the statement stays in `Executed` (with a checked-out flag or
  equivalent) so `has_open_cursor` stays true and `restore_cursor` cannot
  overwrite a state change made during the fetch. Add a regression test:
  execute, fetch with the cursor out, call an ODBC function that checks the
  open cursor (e.g. `SQLPrepare`/`SQLExecute` → `24000`), plus a concurrent
  cancel case.
- Classification: concurrency / latent race (judgment call).
- Counter-round: accepted (medium, latent) from the Grok review reconciliation
  (Grok M4); re-verified at `b91f730c`.
- Status: **fixed** (2026-12-29, task ARC031). `Executed` keeps a
  `cursor_checked_out` flag so `has_open_cursor` stays true during a fetch and
  `restore_cursor` only restores into the same generation and state;
  `Executing`/`Preparing` states gate calls to `HY010` while allowing cancel;
  `clear_data_at_execution`/`advance_data_at_execution` leave a checked-out
  cursor and generation untouched.

### ARC032 — medium — the default T-SQL profile passes ODBC scalar function names through

- Evidence:
  - `sdk/src/odbc/sql_normalize/mod.rs:20-24` makes `SqlDialect::Tsql` the
    default.
  - `sdk/src/odbc/sql_normalize/mappings.rs:65-72` defines `EscapeDialect::Tsql`
    ("`{fn name(args)}` unwraps generically") and `EscapeDialect::Ansi`
    (Appendix E mappings); `:596-632` (`map_escape`) drops `{ fn ` and the
    trailing `}` for any non-`convert` function in the `Tsql` profile and
    normalizes the arguments, leaving the function name unchanged; `:642-703`
    (`map_ansi_fn`) applies `ANSI_RENAMES` (`:122-130`, e.g. `ucase` → `UPPER`)
    and `ANSI_IDENTITY_FUNCTIONS` only in the `Ansi` profile.
  - `docs/developer/sidecar-guide.md:670-685,800-838` documents the `tsql`
    profile as the shared ODBC escape rewrite and the `ansi` profile as the one
    with Appendix E scalar mappings.
- Problem: the seam, dialect key, and raw-SQL opt-out exist (ADR 0022), and the
  bracket false positive is fixed by context checks, but with the default
  profile `{fn UCASE(x)}` still goes to the sidecar as `UCASE(x)`. Sidecars for
  non-ODBC backends still need to know ODBC scalar function names unless the
  DSN sets `SqlDialect=ansi` or the sidecar sets `supports_raw_sql`.
- Smallest fix: add the Appendix E renames and `TIMESTAMPADD`/`TIMESTAMPDIFF`
  handling to the `tsql` profile, or document that sidecar authors must handle
  ODBC function names.
- Scope: one PR in `sdk/src/odbc/sql_normalize/` plus tests; overlaps ARC062
  (normalization seam) and ARC052 (bracket rewriting).
- Decision (2026-12-27, owner): the host normalizer is dialect-neutral:
  tokenize the query and unescape ODBC escape sequences only. Remove the
  dialect-specific parser and rewrites (T-SQL `TOP`, `COUNT_BIG`, bracket
  identifiers) and do not rewrite function names (no Appendix E renames such as
  `UCASE` → `UPPER`, and no `{fn CONVERT(...)}` → `CAST(...)` rewrite;
  `{fn name(args)}` unwraps to `name(args)`). Positive tests use ANSI standard
  SQL (e.g. `FETCH FIRST N ROWS ONLY OFFSET M ROWS` instead of `TOP`/`LIMIT`);
  negative tests assert non-ANSI syntax (`LIMIT N OFFSET M`, `TOP N`) passes
  through unchanged.
- Classification: SQL normalization / design gap (judgment call).
- Counter-round: accepted (medium) from the Grok review reconciliation (Grok
  M5); re-verified at `b91f730c`.
- Status: **fixed** (2026-12-29, task ARC032). The host normalizer is
  dialect-neutral (ADR 0043): one profile for every `SqlDialect` value, ODBC
  escape unescaping only; the T-SQL `TOP`/`COUNT_BIG`/bracket rewrites,
  `{fn CONVERT}` to `CAST`, and Appendix E renames are removed; exact-text
  consumers and docs are rekeyed.

### ARC033 — low — deferred teardown notices wait for the next request

- Evidence:
  - `sdk/src/sidecar.rs:548-571` (`notify`) uses `try_acquire`; when the slot is
    busy it pushes a `DeferredNotice` (`:556-566`) and returns
    `NotifyOutcome::Deferred`.
  - `sdk/src/sidecar.rs:439-441` flushes deferred notices only when a later
    request takes the slot; `:568-569` flushes only when a later notice takes
    the slot; `:579-597` (`flush_deferred`) has no timer or background caller.
  - Tests at `:2186` and `:2267` cover delivery on the next request.
- Problem: if nothing else runs after a deferred `free_stmt`/`disconnect`
  notice, the notice stays queued indefinitely. The sidecar keeps the
  statement/connection state until the next request or notice.
- Smallest fix: flush deferred notices when the slot frees (for example from
  the slot guard's drop or a short background task), or document that the
  notice is delivered on the next request.
- Scope: one PR in `sdk/src/sidecar.rs` plus a test.
- Classification: teardown / deferred notice (judgment call).
- Counter-round: accepted (low) from the Grok review reconciliation (Grok Minor
  2); re-verified at `b91f730c`.
- Status: **fixed** (2026-12-28, task `refactor-f33-deferred-notices`).
  `sdk/src/sidecar.rs:250-259` adds `SlotFlushGuard`, whose `Drop` calls
  `flush_deferred` while the owned slot guard is still held; `request_as`
  (`:448-452`) and `notify` (`:591-594`) wrap their slot acquisition in it
  while keeping the pre-frame flush; tests at `:2418`, `:2463`, `:2511` cover
  flush on release, FIFO order, and `08S01` reporting on failure.

### ARC034 — low — public cursor and result fields expose proto types

- Evidence:
  - `sdk/src/odbc/result_set.rs:407-409` `Cursor { pub page: Page, ... }`;
    `:987-991` `ResultSet { pub result: ResultMeta, ... }`.
  - `sdk/src/odbc/type_info.rs:41-44` `TypeInfo { pub result: ResultMeta, pub page: Page }`.
  - `sdk/src/odbc/descriptor/mod.rs:204` `pub diags: DiagSink` is a handle-object
    public field covered by ARC059.
- Problem: `Cursor`, `ResultSet`, and `TypeInfo` expose proto types as `pub`
  fields. A wire change (columnar page, new value kind) reaches into cursor and
  descriptor code; the fields are part of the crate's public surface.
- Smallest fix: make the fields private and expose intent methods, or record
  the ADR 0003 §3 decision in code comments if the fields must stay public.
- Scope: one PR in `sdk/src/odbc/result_set.rs` and `sdk/src/odbc/type_info.rs`;
  overlaps G1 1.1 (accepted by design) and ARC059 (handle encapsulation).
- Classification: encapsulation / visibility (judgment call).
- Counter-round: accepted (low) from the Grok review reconciliation (Grok Minor
  4); re-verified at `b91f730c`.
- Status: **fixed** (2026-12-28, task `refactor-f34-proto-boundary`).
  `ResultSet.result` and `TypeInfo.result`/`TypeInfo.page` are private, and
  `ResultSet::columns`/`column_names`/`column_type_code` and
  `TypeInfo::columns`/`is_empty`/`into_result_set` replace direct field access
  in `catalog.rs`, `fetch.rs`, `ffi/statement/mod.rs`, and
  `handles/statement.rs`.

## Intake — queue mapping (2026-12-14)

`7-arch-findings-intake-r5-20261214` re-verified each accepted finding at
`origin/main` (`68013557`) and mapped every accepted, actionable,
still-reproducing one. ARC015's residual fix edits `.claude/rules/`, which a
non-interactive lane cannot write, so it stays operator-applied. ARC022–ARC025 all
reproduce and each became exactly one queue task.

| ID | Disposition | Task / branch / lane |
|---|---|---|
| ARC022 | Queued | `arch-f22-winhttp-dead-code` — `feat/winhttp-scoped-dead-code` — lane 1 |
| ARC023 | Queued | `arch-f23-harness-ansi-codepage` — `fix/harness-ansi-codepage` — lane 2 |
| ARC024 | Queued | `arch-f24-dm-provision-selftest` — `fix/dm-provisioning-selftest` — lane 1 |
| ARC025 | Queued | `arch-f25-java-comment-wording` — `feat/java-comment-convention` — lane 2 |
| ARC015 | Not queued — operator-applied | residual rule-direction text in `docs/agent-changes/rules-doc-sweep.md` §16–§17 plus the `scripts/check-docs-export-surface.ps1:251-257` `.claude/rules/` scan |

Counts: **4 queued, 1 skipped** (ARC015, operator-applied sensitive deliverable).
All four tasks are pending on their lane with no `depends_on` edge and no
cycle, confirmed with `queue-runner.ps1 -Status`. ARC025 sits on lane 2 because
lane 2 already owns the in-flight `samples/java-sample/` tasks
(`java-h2-arbitrary-sql`, `java-catalog-identity`, `java-power-bi-gaps`,
`java-power-bi-demo`), whose `touches` cover its two files, so
`docs/queue-lanes.md` keeps them on the same lane; ARC023 is test-harness
test-device code, which the same file keeps on lane 2. No source, test, spec,
baseline, or configuration changed in this task.

## Intake — queue mapping (2026-12-26)

ARC026 is a bounded code finding in `sdk/src/odbc/ffi/strings.rs` and was queued
as one task. ARC027's fix includes `.claude/rules/odbc-info.md` and
`.claude/rules/odbc-strings-wide.md` edits, which a non-interactive lane cannot
write, so it is operator-applied (the guard-script change rides the same
change). ARC028 is a docs-only `.claude/rules/wire-protocol.md` edit, also
operator-applied.

| ID | Disposition | Task / branch / lane |
|---|---|---|
| ARC026 | Queued | `arch-f26-ansi-whole-char-quadratic` — `fix/ansi-whole-char-quadratic` — lane 1 |
| ARC027 | Not queued — operator-applied | guard pattern + `.claude/rules/` count corrections |
| ARC028 | Not queued — operator-applied | `.claude/rules/wire-protocol.md:100-101` `date`/`time` kinds |

Counts: **1 queued, 2 skipped** (ARC027, ARC028, operator-applied sensitive
deliverables). No source, test, spec, baseline, or configuration changed in
this task.

## Prior findings status (ARC001–ARC025)

Every prior ID is re-verified against `b91f730c` (code identical to
`64fbc701`). None regressed into a new finding, and no ID was renumbered,
reused, or dropped. ARC015 and ARC022–ARC025 closed this run; ARC001–ARC014, ARC016–ARC021 remain
fixed, ARC004/ARC020 withdrawn, ARC012 rejected.

| ID | Status | Current evidence |
|---|---|---|
| ARC001 | fixed — PR #307 | `sdk/src/odbc/handles/mod.rs:59` `TEARDOWN_TIMEOUT = 1s`; used at `handles/connection.rs:404`, `ffi/statement/mod.rs:203`, `connect.rs:426,1061`, `ffi/env.rs:1131`. |
| ARC002 | fixed — PR #310 | `sdk/src/odbc/diag.rs:581-594` `set_warning` sets `SQL_SUCCESS_WITH_INFO`. |
| ARC003 | fixed — PR #308 | `sdk/src/error.rs:572-578` `transport_applied_fate` includes `Server`; `ipc/grpc.rs` maps `FailedPrecondition` and handler-panic `Internal` to `Server`. |
| ARC004 | withdrawn (2026-12-09) | ADR 0002 advisory cancellation; not reopened (see non-filed drift). |
| ARC005 | fixed — PR #309 | `sdk/src/platform.rs:87` `CommandSpec::parse_absolute`; sole production caller `setup_engine/provider.rs:241`. |
| ARC006 | fixed — PR #315 | `sdk/abi-tests/tests/` now 20 files (was nine behavior files + `export_table.rs` + `common/`); per-test symbol rebinding remains. |
| ARC007 | fixed — PR #402 | `odbc/auth/oauth_flow.rs` `ConnectCancel`; `platform/winhttp.rs:86-240` whole-exchange deadline + watchdog; `sidecar.rs:961` `ENV_HANDSHAKE_TIMEOUT = 30s`. |
| ARC008 | fixed — PR #403 | `oauth/cache.rs:407` `MAX_ENTRIES`; `oauth/discovery.rs:27,198` `MAX_ENTRIES`. |
| ARC009 | fixed — PR #405, #423 | No `allow(dead_code)` under `sdk/src/oauth/`. |
| ARC010 | fixed — PR #399, #420 | `scripts/test-dm.ps1:84` dot-sources `dm-provisioning.ps1`; `-SelfTest` at `dm-provisioning.ps1:492`. |
| ARC011 | fixed — PR #400, #422 | `.github/actions/stage-binaries/action.yml`, `.github/actions/sample-conformance/action.yml`; `ci.yml:719,763,893,930,962`. |
| ARC012 | rejected (prior) | ADR 0003/D16; `ffi/statement/` is now split into submodules. Not refiled. |
| ARC013 | fixed | `convert/parameter/mod.rs:765` budget `MAX_MESSAGE_SIZE - reserve`; `encoded_len` at `:804`; `array.rs:270`. |
| ARC014 | fixed | `diag.rs:581-594` warning-only success records `SQL_SUCCESS_WITH_INFO`. |
| ARC015 | **fixed** (2026-12-26) | `.claude/rules/wire-protocol.md:63,67` carries `input_output_type`; `wire-capabilities.md:26-29` covers `supports_output_parameters`. Residual guard gap is ARC027. |
| ARC016 | fixed — PR #597 (`42f53dae8564`) | `odbc/connect.rs` imports no `ffi::` item in production (only the test module at `:1621`). |
| ARC017 | fixed — PR #503 (`896db730`) | `connect.rs:1526` wrapper + `auth/oauth_flow.rs:175` engine (name collision only). |
| ARC018 | fixed — PR #493 (`caa4a830`) | `setup/src/lib.rs` has no crate-level `allow(clippy::undocumented_unsafe_blocks)`. |
| ARC019 | fixed — PR #601 (`e9dd7f6ac3a1`) | `scripts/dm-provisioning.ps1` is the single implementation; `test-dm.ps1:84` dot-sources it. |
| ARC020 | withdrawn (2026-12-14) | Perf mock/sidecar mirroring is the phase-0 spec layout; not reopened (see Withdrawn). |
| ARC021 | fixed — PR #603 (`90d7e93d24ed`) | `convert/to_c.rs:490,587-594` `default_c_type` maps interval SQL types. |
| ARC022 | **fixed** (2026-12-26) | `sdk/src/platform/winhttp.rs:12-15` no module-wide `#![allow(dead_code)]`; comment states no allow is needed. |
| ARC023 | **fixed** (2026-12-26) | `test-harness/src/query_baselines.rs:272-275` rejects non-ASCII `ExecMode::Char`; test `non_ascii_char_case_is_rejected` at `:782`. |
| ARC024 | **fixed** (2026-12-26) | `scripts/dm-provisioning.ps1:307` `Invoke-DmRegistryProvisioningSelfTest` exercises create/refuse/clean; `-SelfTest` at `:492`. |
| ARC025 | **fixed** (2026-12-26) | Cited sites `SidecarBackend.java:33` and `H2QueryFixtureCoverageTest.java:77` no longer contain "legacy"; six remaining "legacy" comments in `samples/` describe the current fallback fields (judgment call, not refiled). |

### Historical IDs from the superseded ledger (do not reuse)

The 2026-12-04 ledger used ARC013 and ARC014; both were fixed before the current
ledger began. Their IDs stay retired so a reader never confuses a new finding
with an old one. Both remain fixed (see the table above).

## Disputed — human decision required

None this round. ARC026–ARC028 were accepted by the counter-round; ARC015 and ARC022–ARC025
closed. No high or medium finding is disputed, so no human decision is
required.

## Withdrawn (low, with evidence)

- **ARC020 — duplicated perf phase scaffolding between the mock and sidecar
  workloads — withdrawn 2026-12-14 by the evaluator.** `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333`
  explicitly *suggests* "a `src/sidecar/` module mirroring `src/mock/` ...
  `workload.rs` (the 11 phases), and `PHASES`", and the implemented mirror
  matches that convention record. The two phase lists legitimately differ (16
  vs 11), and the shared helpers already live in the imported modules, so a
  dedup is a spec change first, not a defect.
- **ARC004 — host-side statement-cancel no-op — withdrawn 2026-12-09.** Prior
  withdrawal stands: `docs/adr/0002-ipc-concurrency-cancellation.md:223` defines
  cancellation as advisory (see ARC004 in the table).

## Rejected (non-actionable)

None this round. ARC012 (prior) remains rejected for the reason in the table
above.

## Accepted by design (not findings)

- **Advisory cancellation** — ADR 0002 §5 and the phase-7 implementation-status
  note; the host's statement-cancel no-op and the server's late-result discard
  follow it (ARC004).
- **Setup Win32 adapters beside the engine** — `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` are the accepted
  exception to the `platform.rs` rule (ADR 0005 decision 13).
- **Cross-language sample duplication** — accepted by the prior audit; the
  shared `crates/flex-odbc-server` prevents a second server implementation.
- **`sdk/src/odbc/ffi/statement.rs` as one domain module** — ADR 0003/D16 allow
  a per-domain module; prior ARC012 was rejected. ARC006 concerned the ABI *test* file.
- **Perf mock/sidecar mirroring layout** — the `src/sidecar/` module is the
  layout `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333`
  suggests; ARC020 was withdrawn.
- **Registry/locking invariants** — re-verified: the registry is never held
  across an object lock or I/O, and fetch releases the result lock across the
  round trip.
- **Documentation drift** — stale prose remains tracked in
  `docs/architecture/doc-code-audit.md` and `docs/deferred.md`; #611 corrected
  the export-count text. They are not refiled here. ARC027 and ARC028 are the
  exceptions because the `.claude/rules` files are a normative, path-scoped
  contract, not ordinary prose. Grok 2026-12-23 Minor 7 (`sdk/src/lib.rs:3-5`
  still says "per-environment sidecar" after ADR 0034) and Minor 8
  (`proto/diagnostic.proto:3` package comment says `github.com/flex-connect/odbc`)
  are specific instances; neither is currently listed in `doc-code-audit.md` or
  `docs/deferred.md`, so the document audit should pick them up.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; the
  `Internal`-status consequence was resolved by ARC003. Grok 2026-12-23 H2
  (matched) recommends a reopenable `Broken` state for transport loss, not for
  protocol errors; the fatal mapping and no-reopen remain the decision.

## Code-map corrections and non-filed drift

- `docs/architecture/code-map.md` was refreshed at `64fbc701` (767 lines) and
  re-verified at `b91f730c`. It records the current module layout (the
  `ffi/statement/` split, `connstr`, `platform/`, `auth/`, `api`, `sync`,
  `trace`, `odbc/error.rs`, `handles/ids.rs`, `descriptor/`), the end-to-end
  flows, and the test-tier topology. The export count is 96 (31 wide), matching
  `sdk/abi-tests/exported-symbols.txt`; the snapshot is git-ignored and is not
  committed.
- `.claude/agents/architecture-evaluator.md:61` now names
  `sdk/src/setup_engine/dialog.rs`; the earlier pre-rename path drift is fixed.
- `scripts/check-docs-export-surface.ps1:89` does not match the "N exported
  symbols" phrasing and `:480-486` does not scan `.claude/rules/`; the guard
  cannot catch the current count drift. This is ARC027.
- `docs/deferred.md` DOC054–DOC058 and DOC077/DOC081 were marked resolved by #611; the
  archived 2026-12-12 ARC015 entry still lists the four original drift classes and
  should be narrowed to the residual wire bullet when next touched.
- Two `acquire_oauth2` functions (`sdk/src/odbc/connect.rs:1526` wrapper and
  `sdk/src/odbc/auth/oauth_flow.rs:175` engine) share a name across layers — a
  grep hazard, not a defect; rename when next touched.
- `docs/adr/0002-ipc-concurrency-cancellation.md:239` now says a statement
  cancel "is no longer an advisory no-op"; the earlier contradictory sentence
  is gone. ARC004 stays withdrawn.
- The earlier `.github/workflows/ci.yml` "only job on the nightly cron" prose
  drift is gone.

## Suggested order

Ranked by structural impact, not effort:

1. **ARC026** (medium, host hot path) — replace the prefix-clone loop in the two
   ANSI whole-character helpers with the O(n) per-character accumulate loop;
   add a long multi-byte unit test.
2. **ARC027** (low, guard + docs) — make the export-count pattern match "exported
   symbols", add `.claude/rules/` to `$CountFiles`, and correct the stale
   counts; the `.claude/rules/` edit is interactive-only.
3. **ARC028** (low, docs-only, interactive) — add `date` and `time` to the
   `Value` kinds in `.claude/rules/wire-protocol.md:100-101`.

Nothing above is roadmap-deferred; ARC012 stays rejected and ARC004/ARC020 stay
withdrawn. ARC036 remains open (low) with its residual raised as ARC028; ARC038 is
resolved by S1 + S6 + P1 + A5; DP021 is fixed (#802/#806).

Grok reconciliation additions (2026-12-27), ranked by structural impact:

1. **ARC029** (high, transport) — map `Code::DeadlineExceeded` to a per-request
   timeout so a query timeout cannot shut down the session; add a unit test.
2. **ARC030** (medium, module boundaries) — still open; needs a follow-up task to
   break the host dependency cycles with neutral types. The five named
   module-split tasks are landed and closed and did not break the cycles.
3. **ARC031** (medium, latent race) — confirmed bug/latent race; keep `Executed`
   (optional cursor), add `Executing` (and optional `Preparing`) states, and
   keep the cursor checked out in `Executed` so `has_open_cursor` stays true
   and `restore_cursor` cannot overwrite a state change during a fetch; add the
   regression test.
4. **ARC032** (medium, SQL normalization) — host normalizer is dialect-neutral:
   tokenize and unescape ODBC escapes only; remove dialect-specific rewrites
   and function-name renames. Positive tests use ANSI standard SQL; negative
   tests assert non-ANSI syntax passes through unchanged.
5. **ARC033** (low, teardown) — flush deferred notices without waiting for the
   next request.
6. **ARC034** (low, encapsulation) — make the `Cursor`/`ResultSet`/`TypeInfo` proto
   fields private.

## Grok review intake (2026-12-16)

Provenance: third-party review `target/grok-reviews/01-architecture-review.md`
(Grok, tree `9c9444dd`); three independent verifiers
(`target/grok-reviews/verified/01-a.md`, `01-b.md`, `01-c.md`) checked it
against `de3260f6` (only the docs-only #741 separates the trees). Reconciled
2026-12-16; every accepted finding's central claim was reopened in code here.
The review's 18 findings (1.1–4.4) and the verifiers' cross-cutting items are
adjudicated below. No source, test, spec, baseline, or configuration changed
in this intake.

| Grok | Verdict | Task |
|---|---|---|
| 1.1 | accepted by design — ADR 0003 §3 | — |
| 1.2 | accepted (low) | `10-transport-runtime` |
| 1.3 | already tracked — ARC012 rejected | — |
| 2.1 | accepted (medium) | `10-call-lifetime` |
| 2.2 | accepted (medium) | `10-wire-evolution` |
| 2.3 | accepted by design / needs ADR | — |
| 2.4 | accepted by design / needs ADR | — |
| 2.5 | accepted (high) | `10-call-lifetime` |
| 2.6 | accepted (high) | `10-call-lifetime` |
| 2.7 | accepted (medium) | `10-call-lifetime` |
| 3.1 | accepted by design — ADR 0002 §1 | — |
| 3.2 | accepted by design; trigger tasked | `10-wire-evolution` |
| 3.3 | accepted (medium) | `10-transport-runtime` |
| 3.4 | already tracked — deferred 2026-12-14 | — |
| 4.1 | accepted (high) | `10-wire-evolution` |
| 4.2 | accepted (medium); forced half by design | `pending SQL-rewrite grouping (topic 06)` |
| 4.3 | accepted (medium); pull-only by design | `10-wire-evolution` |
| 4.4 | accepted (low); guard only | `10-wire-evolution` |
| X1 | accepted (high) — oversize request kills env | `10-wire-evolution` |
| X2 | accepted (low) — normative rule drift; still open at 2026-12-26 (page size fixed; `Value` kinds residual raised as ARC028) | operator-applied |

### ARC035 — low — transport runs OAuth and creates SQLSTATEs

- Defect: `Sidecar::request_with_refresh` owns the OAuth refresh/retry loop and
  synthesizes ODBC SQLSTATEs; `CancelOutcome::sql_state` does the same in
  `session.rs`. Every data request pays a `request::Body` clone even without a
  refresh context.
- Evidence: `sdk/src/sidecar.rs:25` imports `odbc::auth`; `:323`
  `request_with_refresh`; `:347` `refresh_oauth2`; `:350,355,364,396,408,423,436,439`
  SQLSTATE literals; `:332` `body.clone()` precedes the refresh check at `:333`.
  `sdk/src/session.rs:192-206` (`HYC00`/`08001`), `:484-503` (`HY000`).
- Scope expansion: the layering defect is in `session.rs` too, not only
  `sidecar.rs`; the refresh path re-arms the deadline at `sidecar.rs:383,412,495`.
- Correction: no behaviour defect; the review's medium is low. The review's
  "the DBC branch avoids this" claim is false and is corrected under ARC048.
- Fix shape: `Sidecar` speaks envelopes only; move refresh/retry to
  `odbc::auth::RetryPolicy` called from `Environment::request_with_refresh`;
  clone only when `refresh.is_some() && supports_auth_refresh()`; move SQLSTATE
  creation to the ODBC layer. Tasked with 3.3.
- Grok 2026-12-23: Minor 5 (matched; residual `sdk/src/ipc/grpc.rs:717-721`
  `CallGuard` records `HY000` for a panicked call task, and the guard test at
  `sdk/src/sidecar.rs:3040-3062` scans only `sidecar.rs` and `session.rs`).
- Status: **fixed** (2026-12-28, task `refactor-g1-1-sqlstate-layer`).
  `CallGuard` now records a transport-level `Internal` server failure, the ODBC
  layer maps it to `HY000`, and the guard test scans `ipc/grpc.rs` too.

### ARC045 — medium — the execute path installs the IRD before the cursor can fail

- Defect: `install_result` materializes the IRD, then calls
  `ResultSet::with_cursor`; a malformed static page leaves the rejected
  result's columns in the IRD with no cursor. `install_catalog_result` already
  does the reverse.
- Evidence: `sdk/src/odbc/ffi/statement.rs:198-232` (materialize `:205`,
  `with_cursor` `:213`, error `:223-230`); `sdk/src/odbc/handles/statement.rs:975-993`
  builds the `ResultSet` first.
- Reachable impact: after a failed `SQLExecute` on a prepared statement,
  `prepared` stays true and `num_result_cols`
  (`handles/statement.rs:1134-1141`) reports the rejected IRD count. On the
  direct path neither `executed` nor `prepared` is set, so the call returns
  `HY010`.
- Correction: the review's "rows from two cursors in one rowset" needs two
  concurrent calls on one HSTMT, which ODBC forbids; "SQLNumResultCols reports
  columns with no cursor" is prepared-path only.
- Fix shape: build the `ResultSet` first and materialize the IRD only on `Ok`
  (as the catalog path does), or install both under one lock; regression test
  for a malformed page on a prepared statement. The full `StmtState` refactor
  stays design debt and is not tasked.

### ARC046 — medium — diagnostics carry one record with no backend detail

- Defect: every reply carries one `sql_state`/`error_message`; native codes are
  always 0; `SQL_DIAG_ROW_NUMBER`, `SQL_DIAG_COLUMN_NUMBER`, and
  `SQL_DIAG_CLASS_ORIGIN` are not answered; `push` always records
  `SQL_SUCCESS_WITH_INFO`, so a warning after `set(error)` loses the error
  return code.
- Evidence: `proto/driver.proto:198-210`; `sdk/src/odbc/diag.rs:20-25,104`;
  `sdk/src/odbc/response.rs:88,115`;
  `sdk/src/odbc/ffi/diagnostics.rs:11-16`.
- Scope expansion: `AttributeResponse`, `CancelResponse`,
  `DescribeParamResponse`, `GetInfoResponse`, and the connect/auth replies
  (`ffi/common.rs:252,279`; `ffi/statement.rs:2038-2049`; `info.rs:658-661`;
  `connect.rs:396-715`; `auth.rs:915-923`; `ffi/cancel.rs:174-190`;
  `proto/auth.proto:117-120,182-185`; `proto/connection.proto:38-41`;
  `proto/statement.proto:28-31`).
- Fix shape: add `repeated Diagnostic diagnostics` to every sql_state-bearing
  reply (old fields stay as fallback); extend `DiagRecord` with native, row,
  column, and class origin; answer the new fields; `push` preserves an
  already-`SQL_ERROR` code.

### ARC047 — high — the deadline starts after the round-trip slot

- Defect: `request_as` takes the slot with a plain lock before `wait_for` arms
  `recv_timeout`, so the slot wait and the channel-reopen wait are unbounded;
  the deadline is a `Duration` re-armed per stage.
- Evidence: `sdk/src/sidecar.rs:244`; `sdk/src/session.rs:286,322,417`;
  `sdk/src/odbc/handles/channel.rs:149-186`; `sidecar.rs:332,383,412,495`
  re-arm the full attribute.
- Impact: with one long query (`SQL_ATTR_QUERY_TIMEOUT = 0` is common),
  `SQLFreeHandle(STMT)`, `SQLDisconnect`, or a query on another connection
  hangs with no limit; the 1 s teardown limit applies only after the slot.
- Fix shape: `Instant` at entry; fair semaphore with `acquire_until(Instant)`
  (`HYT00` on expiry); `try_acquire` for teardown notices with a deferred
  queue; bound `begin_reopen`.

### ARC048 — high — cancel misses queued and need-data statements and rejects "finished first"

- Defect: (1) a statement queued on the slot is not in `in_flight`, so cancel is
  `NoOperation`/success and the statement then runs; (2) the statement branch
  never clears `data_at_execution`, so cancel during `SQL_NEED_DATA` does not
  end the sequence; (3) both branches clear diagnostics from the cancelling
  thread; (4) the server answers `success=false`/`HY008` when the target
  already finished, and `cancel_outcome` maps it to `Rejected` → `SQL_ERROR`.
- Evidence: `session.rs:227-247`; `sidecar.rs:268-271`;
  `ffi/statement.rs:298-322`; `handles/statement.rs:774-794`;
  `ffi/cancel.rs:110,124`; `crates/flex-odbc-server/src/service.rs:149-159`;
  `session.rs:464-499`; ADR 0002:183.
- Correction: gap 5 (`08001` on a cancel transport failure) is ADR 0002:186,
  not a gap; the review's "the DBC branch avoids this" is false —
  `cancel.rs:110` clears the DBC diagnostics too.
- Fix shape: a queued/cancelled marker the semaphore can trip (return `HY008`
  without sending); clear `data_at_execution` when no request is in flight;
  drop both unconditional clears; server answers success when the target
  finished (or host treats `HY008` + not-in-flight as `Accepted`).

### ARC049 — medium — the server never learns the deadline and keeps cancelled work

- Defect: the host enforces the deadline only on its side; the server frees the
  data slot on cancel or host timeout while the blocking handler keeps running
  and holds the handler mutex, so the next request passes `begin_call` and
  stalls.
- Evidence: `sdk/src/ipc/grpc.rs:487-507` (metadata only, no timeout);
  `crates/flex-odbc-server/src/service.rs:110-121` (`spawn_blocking`,
  `drop(guard)`); `crates/flex-odbc-server/src/session.rs:199` (handler lock
  for the whole call).
- Scope expansion: the stall also happens without cancel when a host timeout
  drops the RPC future.
- Fix shape: tonic timeout from the ODBC deadline; keep the data slot busy
  until `run_call` returns; make `CancelToken` mandatory in `SessionHandler`.

### ARC050 — medium — one runtime and a pipe-style thread chain per environment

- Defect: each transport builds a multi-thread tokio runtime; the reader/writer
  threads and `request_id` routing remain from the pipe model; each request
  body is cloned twice.
- Evidence: `grpc.rs:86-91`; `sidecar.rs:831-856`;
  `handles/channel.rs:380-399`; `grpc.rs:377`; `sidecar.rs:332`.
- Fix shape: process-wide `OnceLock<Runtime>` with a small fixed worker count;
  `block_on(timeout(deadline, client.call(req)))`; remove the sender/receiver
  split and the per-environment runtime. Tasked with 1.2.
- Grok 2026-12-23: M3 (matched; the shared runtime landed, the writer/reader
  thread chain remains).

### ARC051 — high — DECIMAL(38) cannot cross the wire

- Defect: `DecimalValue.unscaled` is `sint64` (18 digits) while the host
  advertises DECIMAL precision 38 and renders 38-digit `SQL_C_NUMERIC`; the
  Java H2 backend truncates with `longValue()` instead of failing.
- Evidence: `proto/row.proto:37-40`; `convert/numeric.rs:91-129`;
  `convert/parameter.rs:1955-1972,2002,2015-2017`; `type_info.rs:140-160`;
  `numeric.rs:446-447,539-564`; `docs/deferred.md:4404-4415`;
  `H2Backend.java:462-463`; C# `DecimalValue.cs:4`, `DataCell.cs:74-89`.
- Correction: the review's "no interval kind" sub-claim is not a defect — the
  host rewrites `{interval}` to ANSI text (`mappings.rs:344-368`) and interval
  C targets are character-only (`convert/interval.rs:9-15`). The review's
  `supports_wide_decimal = 19` is stale; the next free `HelloResponse` field is
  16 (15 is `supports_enumeration`, 12 is reserved).
- Fix shape: add `bytes unscaled_be = 3` (two's-complement big-endian); host,
  mock, C# and Java widen to 128-bit/big-integer (Java must reject, not
  truncate); gate with `supports_wide_decimal`.

### ARC052 — medium — bracket rewriting hits every dialect

- Defect: the scanner treats any `[` as a bracket identifier and
  `normalize_core` rewrites every terminated bracket token, so `ARRAY[1,2]`
  becomes `ARRAY"1,2"` and `m['k']` becomes `m"'k'"`.
- Evidence: `engine.rs:78-81`; `mappings.rs:188-189`.
- Correction: the "forced on every sidecar" half is ADR 0017 §1 (not
  negotiated, no raw branch) and is intentional; the false positive violates
  ADR 0017 §2 ("rewrite only constructs it recognizes; text it does not
  recognize passes through unchanged"). No test covers array/subscript; the
  only bracket goldens are identifiers (`mappings.rs:821`).
- Fix shape: context-aware bracket recognition (only where a delimited
  identifier can appear) or an equivalent conservative rule; keep the existing
  `[ident]` goldens. Do not add a profile or raw branch.

### ARC053 — medium — pages and requests have no byte budget

- Defect: fetch pages are a fixed 500 rows with no byte budget; `max_rows = 0`
  has no protocol bound; the parameter cap allows parameter bytes alone to
  reach `MAX_MESSAGE_SIZE`, and the envelope/query push the request over, so
  `GrpcSender::send` returns `Protocol` inside `write_loop`, which stops the
  transport and kills every connection under the HENV.
- Evidence: `sdk/src/odbc/mod.rs:329`; `proto/statement.proto`
  (`FetchRequest`, `ExecDirectRequest`); every host page request hard-codes
  `PAGE_SIZE` (`ffi/statement.rs:396,1048,1526,3045,3600` plus catalog);
  `convert/parameter.rs:642-654`; `grpc.rs:365-370`; `sidecar.rs:945-956`.
- Correction: pull-only is ADR 0002 §6 and stays; the 500-row page is a
  measured tuning constant (#727), not an ADR.
  `docs/performance/agreed-findings.md:309-310` (PRF006) requires a wide-table page
  to confirm the byte bound before a budget is added.
- Fix shape: `uint32 max_bytes` on `FetchRequest`/`ExecuteRequest`/
  `ExecDirectRequest` (next free fields) plus a protocol default/max for
  `max_rows = 0`; size `max_rows` from the ARD; reserve envelope/query
  overhead so a host-built request can never exceed 64 MiB. The
  oversize-request half is cross-cutting ARC055.

### ARC054 — low — version pinning and an ad-hoc capability list

- Defect: `protocol_version` is checked on every reply and every request (four
  host places), the two Hello messages have divergent number spaces
  (`supports_enumeration` is 12 in the request and 15 in the response), the
  host hard-codes all 11 `HelloRequest` bits to `true`, and there is no
  `buf breaking` guard.
- Evidence: `sidecar.rs:598-630`; `grpc.rs:516`; `session.rs:475`;
  `proto/driver.proto:105-129`; `crates/flex-odbc-server/src/service.rs:135`;
  `.github/workflows/ci.yml:257-258`; `crates/flex-odbc-proto/tests/wire.rs`.
- Correction: the review's "12 booleans" is 11 and its "one version check" is
  four; its `Internal` decode diagnosis is corrected under 3.2.
- Fix shape: only the `buf breaking --against '.git#branch=main'` guard is
  tasked. A `map<string,uint32> features` and hello-only version checking
  change the frozen hello exchange
  (`docs/test-specs/phase-7/grpc-transport-client.md:75-118`, ADR 0012 §4) and
  need an ADR; see Needs an ADR.
- Grok 2026-12-23: Minor 6 (matched; the schema guard exists, and the version
  is still checked per reply).

### ARC055 — high — a host-built oversize request kills the environment

- Defect: the aggregate parameter cap compares parameter bytes to
  `MAX_MESSAGE_SIZE` before the query and envelope are added; the resulting
  `Protocol` error is raised inside the writer loop, which treats it as a dead
  transport.
- Evidence: `convert/parameter.rs:642-654`; `ipc/grpc.rs:365-370`;
  `sidecar.rs:945-956`.
- Impact: a large parameter set can make the driver unusable for every
  connection under the HENV until the app reallocates it. The memory ledger MEM001
  records the peak-memory side, not this fatal path.
- Fix shape: reserve the envelope/query overhead (or check the final
  `Request::encoded_len` before enqueue) and return a request-level
  `22001`/`HY000` without stopping the transport. Tasked with ARC053.

### ARC036 — low — the normative wire rule is stale on page size and value kinds

- Defect: `.claude/rules/wire-protocol.md:87` says `PAGE_SIZE`, 100 rows; code
  is 500 since #727. `:80-81` lists the `Value` kinds without `date`/`time`
  (`proto/row.proto:8,9`). `docs/deferred.md:3992` also says "PAGE_SIZE (100)".
- Impact: the path-scoped rule is the normative contract a coder or tester
  follows; ARC015 already establishes that rule drift is a finding, and a lane
  cannot write `.claude/`.
- Disposition: operator-applied (same constraint as ARC015); no lane task. The
  edits are the two lines in the rule and the stale historical sentence in
  `deferred.md`.
- Status at 2026-12-26: **still open (low)**. The page-size half is fixed
  (`.claude/rules/wire-protocol.md:110` `PAGE_SIZE` 500); the `Value` kinds
  still omit `date`/`time` (`:100-101` vs `proto/row.proto:31-32`), raised as
  ARC028.

### Accepted by design

- **1.1 wire types in the domain** — ADR 0003 §3
  (`docs/adr/0003-odbc-object-model.md:103-106`): behavior objects own the
  protobuf payloads; `ResultSet`/`Cursor` keep `Page`/`Row`/`Cell`.
  Correction: `SqlValue` and `DescriptorRecord` are host models; the gap is
  only a result-set row/column layer. A `ColumnMeta`/`RowBatch` refactor
  reverses this decision and is not tasked. Grok 2026-12-23 M1 (matched); the
  public-field sub-point is raised as ARC034.
- **2.3 transactions** — `docs/odbc-support.md:40` documents `SQLEndTran` as an
  autocommit-only no-op, and ADR 0012 §3 assigns autocommit policy to the
  sidecar (shipped sidecars reject `SQL_AUTOCOMMIT_OFF` with `HYC00`).
  Correction: `SQL_TXN_CAPABLE` already returns `Integer(0)` = `SQL_TC_NONE`
  (`info.rs:1201-1202`), so that recommendation is met. The stronger host-owned
  gate reverses ADR 0012 decision 3 (see Needs an ADR).
- **2.4 parameter arrays** — ADR 0012 §3 forwards the parameter-array group and
  assigns `HYC00` rejection to the sidecar; the mock and Java reject
  `PARAMSET_SIZE > 1`. The latent one-row send is a contract hole for a
  non-conforming sidecar. Host-owned gating reverses ADR 0012 decision 3 (see
  Needs an ADR).
- **3.1 one data request per environment** — ADR 0002 §1 (`:64-69`), ADR 0007
  (`:402-404`), `docs/deferred.md`, and performance A-1
  (`docs/performance/agreed-findings.md:633`). Intentional; the review's
  amplifier (a per-connection limit of 1 pushes apps to more connections that
  share the slot) is real but is the decision. Grok 2026-12-23 C1 (matched;
  ADR 0034 narrows the rule to one slot per session, so different driver keys
  under one environment no longer share it).
- **3.2 a fatal transport error is not reopened** — the fatal mapping and
  no-reopen are pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:75-118` and ADR 0007
  (`:396-400`). Correction: in tonic 0.14.9 a message-size overflow is
  `OutOfRange`, not `Internal`; the fatal outcome is unchanged. The real gap is
  that an ordinary wide page or oversize request reaches the limit, tasked as
  ARC053/ARC055. Grok 2026-12-23 H2 (matched; recommends a reopenable `Broken`
  state for transport loss, not for protocol errors).
- **X3 no wire kind for an unmappable backend type** — `proto/row.proto:18-21`
  makes the nine `Value` kinds the contract and a family mismatch a protocol
  error; a backend type outside the nine must map to one of them. A typed
  interval/opaque kind is a feature, not a defect.

### Already tracked

- **1.3 domain logic in `ffi/statement.rs`** — ARC012 was rejected (ADR 0003 §4
  and D16 allow a per-domain FFI module);
  `docs/architecture/agreed-findings.md:226`. No new task.
- **3.4 registry check-then-act** — `docs/deferred.md:5726` ("Parent teardown
  is not locally atomic") plus CLAUDE.md's Driver Manager gate. The verifier's
  wider window (`ffi/allocation.rs:111-131` checks, then `Connection::release`
  does two sidecar round trips before `registry.rs:216` re-checks) is a
  refinement of the same record, not a new defect. Grok 2026-12-23 Minor 1
  (matched; still tracked in `docs/deferred.md`).

### Refuted / withdrawn

No finding was wholly refuted. Sub-claims corrected: (1) 2.3 "report
`SQL_TXN_CAPABLE = SQL_TC_NONE`" — already `Integer(0)`
(`info.rs:1201-1202`); (2) 2.6 "the DBC branch avoids the diags clear" —
`ffi/cancel.rs:110` clears DBC diagnostics too; (3) 4.1 "no interval kind is a
defect" — the host rewrites `{interval}` to ANSI text and interval C targets
are character-only; (4) 4.4 "12 booleans / one version check" — 11 booleans and
four checks; (5) 3.2 "decode/size failures arrive as `Internal`" — size
overflow is `OutOfRange` in tonic 0.14.9; (6) 1.1 "no host-side row or column
model" — `SqlValue`/`DescriptorRecord` exist, the result-set layer is missing;
(7) 2.1 "rows from two cursors in one rowset" as a general impact — it needs a
concurrent same-HSTMT call ODBC forbids, and the direct path is `HY010`.

### Needs an ADR

- **2.3 / 2.4 host-owned `SQL_ATTR_AUTOCOMMIT` and parameter-array gating**
  (reject `OFF` and `PARAMSET_SIZE > 1` with `HYC00`) reverses ADR 0012
  decision 3 (forwarded attributes, sidecar-owned policy). No task until the
  ADR records the change.
- **4.4 / X3 a `features` map, one shared capability number space, hello-only
  version checking, and host capability bits that are not hard-coded** reverse
  the frozen hello/version contract
  (`docs/test-specs/phase-7/grpc-transport-client.md:75-118`; ADR 0012 §4
  "hello exchange is unchanged"). Only the `buf breaking` guard is tasked.

### Queue mapping

- `10-call-lifetime` — 2.5 (and the re-armed `Duration` and unbounded
  reopen).
- `10-call-lifetime` — 2.6 (queued cancel, need-data, diagnostics,
  finished-first; DBC-clear correction).
- `10-call-lifetime` — 2.7 (and the host-timeout stall).
- `10-call-lifetime` — 2.1 (IRD/result install ordering;
  prepared-path impact).
- `10-transport-runtime` — 1.2 and 3.3 (and SQLSTATEs in `session.rs`).
- `10-wire-evolution` — 4.1 (and `SqlValue`/mock/sample width, Java truncation).
- `10-wire-evolution` — 4.3, 3.2 trigger, ARC055 (and `max_rows = 0`).
- `10-wire-evolution` — 2.2 (and the `DiagSink` return-code split).
- `pending SQL-rewrite grouping (topic 06)` — 4.2 (bracket false positive only).
- `10-wire-evolution` — 4.4 (`buf breaking` only).
- Operator-applied: ARC036. Not queued: 1.1, 1.3, 2.3, 2.4, 3.1, 3.2
  (mechanism), 3.4, X3.

Counts: **13 accepted** (11 review findings + 2 cross-cutting), **6 accepted
by design**, **2 already tracked**, **0 wholly refuted**, **7 sub-claims
corrected**, **2 ADR decisions needed**.

Consolidation note (scheduler, 2026-12-16, final): after the owner asked for fewer gate/CI runs, every finding from this intake and the performance intake is grouped into four subsystem PRs: `10-call-lifetime` (deadline, cancel, server slot, install atomicity), `10-wire-evolution` (wide decimal, page byte budget, multi-record diagnostics, schema guard), `10-transport-runtime`, and `10-read-path-cost`. The two tasks that had been claimed mid-flight were killed and folded into the first two. The bracket-context fix is held for the SQL-rewrite safety task from the security intake.

## Grok review intake (2026-12-18)

Provenance: third-party review `.local/grok-reviews/08-design-patterns-review.md`
(Grok, tree `8c03bbc4`, 2026-12-17). Three independent verifiers checked every
finding against `307f4781` in two rounds; the scheduler adjudicated and all six
verifiers agreed on every disposition and fix shape before this section was
written. The review's 0 Critical, 8 High, 19 Medium, and 6 Low findings are
adjudicated below. No source, test, spec, baseline, or configuration changed
in this intake.

| Grok | Verdict | Task |
|---|---|---|
| M1 | accepted (re-evaluated 2026-12-18) | `11-ffi-statement-split` |
| M2 | accepted (high) | `11-connstr-neutral` |
| M3 | accepted (medium) | `11-visibility-facade` |
| M4 | accepted (medium) | `11-handle-encapsulation` |
| M5 | accepted (medium) | `11-auth-split` |
| M6 | accepted (medium) | `11-platform-split` |
| S1 | accepted (high), design debt | OOB multi-agent discussion 2026-12-18 |
| S2 | accepted (partial, medium) | `11-adr-sql-normalization-seam` (ADR-only) |
| S3 | accepted (medium) | `11-ctype-enum` |
| S4 | accepted (medium) | `11-capabilities-value-object` |
| S5 | accepted (medium) | `11-adr-server-sdk-router` (ADR-only) |
| S6 | accepted (medium) | `11-adr-sidecar-client-seam` (ADR-only) |
| S7 | accepted (low) | `11-test-seams-feature-gate` |
| P1 | accepted (medium) | `11-catalog-call-template` |
| P2 | accepted (medium) | `11-catalog-call-template` |
| P3 | accepted (low) | `11-reply-mapper` |
| P4 | accepted (low–medium) | `11-capabilities-value-object` |
| P5 | accepted (low–medium) | `11-descriptor-record-binding` |
| P6 | accepted (partial, low) | `11-server-operation-enum` |
| P7 | accepted (low) | `11-type-info-type-row` |
| A1 | accepted (medium) | `11-sqlstate-diag` |
| A2 | accepted (medium) | `11-handle-newtypes` |
| A3 | accepted (medium) | `11-sqlstate-diag` |
| A4 | accepted (medium) | `11-long-function-extraction` |
| A5 | accepted (medium) | `11-cursor-ownership` |
| A6 | accepted (medium) | `11-establish-reopen-classify` |
| A7 | accepted (low) | `11-wide-text-generic` |
| A8 | accepted (low) | `11-mutex-ext` |
| E1 | accepted (medium) | `11-odbc-error-model` |
| E2 | accepted (medium), not standalone | — |
| E3 | accepted (low) | `11-workspace-lint-guardrails` (merged with WFL052) |
| E4 | accepted (low) | `11-trace-facade` |
| E5 | accepted (low), folded | `11-sqlstate-diag` / `11-odbc-error-model` |

### ARC056 — high — `ffi/statement.rs` is a God module

- Defect: `sdk/src/odbc/ffi/statement.rs` is 9,917 lines with 63 exported entry
  points; it holds execution, data-at-execution, three fetch engines, SetPos,
  eleven catalog flows, descriptors, and attributes; 171 of the crate's 267
  SQLSTATE literals; 9 `#[allow(clippy::too_many_arguments)]`.
- Correction: ARC012 rejected splitting `ffi/statement.rs` (ADR 0003 §4, D16
  allow a per-domain FFI module); see `docs/architecture/agreed-findings.md:226,277`.
  The logic-extraction parts are tasked separately (ARC068, ARC069, ARC078,
  ARC079).
- Re-evaluated 2026-12-18: ADR 0003 §4 forbids one module per function, not
  one file per domain; `ffi/statement.rs` holds several sub-domains. The ARC012
  reading was overbroad.
- Disposition: accepted (high) → `11-ffi-statement-split` (amends ADR 0003 §4,
  pure move after `11-ffi-hot-path`).

### ARC057 — high — circular conceptual dependency: `odbc` ↔ `setup_engine`

- Defect: `sdk/src/odbc/auth.rs:28-29` imports
  `setup_engine::dsn::{ConnectionString, quote_value}` and
  `setup_engine::schema::Schema`; `sdk/src/odbc/connect.rs:24-50` imports
  `setup_engine::{dialog, engine, enumerate, registry, dsn}`;
  `sdk/src/setup_engine/enumerate.rs:23-26` imports
  `crate::odbc::{connect, diag::DiagSink, handles::{self, Environment}}`;
  `sdk/src/odbc/ffi/strings.rs:124` delegates to `setup_engine::dsn::quote_value`.
- Fix shape: move `ConnectionString`, `quote_value`, and `Schema` into a
  neutral `crate::connstr`; put the probe seam in setup and implement it in one
  glue module.
- Correction: `test-harness/tests/setup_schema_enumeration.rs:17-18` imports
  `setup_engine::enumerate::enumerate` and moves to `odbc::enumerate::enumerate`
  (types stay in `setup_engine::enumerate`); `sdk/src/setup_engine/dsn.rs:8`
  imports `crate::odbc::{SQL_NTS, SQLSMALLINT}` and moves to `connstr` or a
  neutral types module; `fuzz` uses `setup_engine::dsn::ConnectionString` and
  `setup_engine::schema::Schema`, so keep the re-exports.
- Disposition: accepted (high) → `11-connstr-neutral`.

### ARC058 — medium — visibility is `pub` by default, so internals are a public API

- Defect: `sdk/src/lib.rs` exposes `pub mod odbc; pub mod sidecar; pub mod ipc;
  pub mod transport; pub mod platform; pub mod setup_engine;`;
  `sdk/src/odbc/mod.rs:9-25` makes every submodule `pub mod` plus
  `pub use functions::*`; `sdk/src/odbc/handles/mod.rs` re-exports `alloc_dbc,
  alloc_stmt, free, free_statements, get_*, to_handle, from_handle` as `pub`;
  342 `pub fn` vs 50 `pub(crate)` and 30 `pub(super)`.
- Fix shape: default to `pub(crate)`; one curated `api` facade; test-only
  reach-through behind an `sdk-internals` feature; `unreachable_pub = "warn"`.
- Correction: no publish/release workflow exists; `sdk/Cargo.toml` has no
  `publish` field while 8 other workspace crates set `publish = false`. Add
  `publish = false` to `sdk/Cargo.toml` (optionally `crates/flex-odbc-proto/Cargo.toml`
  and `tools/perf/Cargo.toml`). `unreachable_pub` alone will not force
  narrowing while the `pub mod` roots stay public; the facade and narrowing
  are the substantive change. Also touches `fuzz/Cargo.toml` and
  `sdk/abi-tests/Cargo.toml`.
- Disposition: accepted (medium) → `11-visibility-facade` (depends on
  `11-connstr-neutral`, `11-handle-encapsulation`, `11-auth-split`,
  `11-platform-split`).

### ARC059 — medium — handle objects expose mutable state through public fields

- Defect: `sdk/src/odbc/handles/statement.rs:592` `Statement { pub connection,
  pub result: Mutex<Option<ResultSet>>, pub ard/apd/ird/ipd: Arc<Descriptor>,
  pub attributes, pub diags }`; `handles/connection.rs:15` `Connection { pub
  env, pub statements, pub descriptors, pub connected: AtomicBool, pub
  ever_connected: AtomicBool, pub cursor_name_lock: Mutex<()> }`;
  `handles/env.rs:37` `Environment { pub odbc_version: Mutex<SQLINTEGER>, pub
  connections: Mutex<HashSet<usize>> }`; the FFI locks `stmt.result` 49 times
  in `ffi/statement.rs` and reads `dbc.connected.load` 39 times.
- Fix shape: private fields; intent methods `ensure_no_open_cursor`,
  `with_cursor`, `is_connected`.
- Correction: also `tools/perf/src/local.rs:122-123` (`dbc.connected` /
  `dbc.ever_connected` stores), `:176-181`, `:673-677`
  (`statement.result.lock()`), plus 52 `lock(&stmt.result)` and 39
  `dbc.connected.load` sites in `sdk/src/odbc/ffi/statement.rs`. Does not
  require the `StmtState` enum.
- Disposition: accepted (medium) → `11-handle-encapsulation` (after
  `11-handle-newtypes`).
- Grok 2026-12-23: Minor 3 (matched; `sdk/src/odbc/descriptor/mod.rs:204`
  `pub diags: DiagSink` is an additional handle-object site).

### ARC060 — medium — `odbc/auth.rs` mixes five responsibilities

- Defect: `sdk/src/odbc/auth.rs` is 4,555 lines (2,063 non-test): family
  inference, wire material, a second connection-string scanner (`Segment`,
  `scan_segment`, `connection_string_value`, `connection_string_has_key`,
  `echo_connection_string`), OAuth orchestration (`acquire_oauth2` 247 lines,
  `refresh_oauth2`, `RefreshContext`), and global test seams
  (`ScriptedTokenClock`, `install_scripted_token_clock`, `clear_token_cache`).
- Fix shape: split into `odbc/auth/{infer.rs, material.rs, echo.rs,
  oauth_flow.rs, seams.rs}`; make `echo_connection_string` work on the parsed
  `ConnectionString` (keep the original spans) and delete `scan_segment`.
- Disposition: accepted (medium) → `11-auth-split` (depends on
  `11-connstr-neutral`).

### ARC061 — medium — `platform.rs` is a grab-bag with twin `cfg` functions

- Defect: `sdk/src/platform.rs` is 2,441 lines (1,903 non-test): the DPAPI
  token store, inline `pub mod registry`, ANSI code page (`decode_ansi`,
  `encode_ansi`, `is_ansi_lead_byte`), processes (`spawn_child`,
  `keep_child_on_host_exit`), and `open_browser`; each function exists twice,
  interleaved under `#[cfg(windows)]`/`#[cfg(not(windows))]`.
- Fix shape: `platform/{mod.rs, windows/…, fallback/…}` with one switch; move
  the token store to `platform/token_store.rs` and the registry to
  `platform/registry.rs`.
- Correction: keep `platform.rs` as the module root; `platform/windows.rs` +
  `platform/fallback.rs` via one `#[cfg_attr(windows, path =
  "platform/windows.rs")] mod imp;`; `platform/winhttp.rs` and
  `platform/security.rs` already exist; `CLAUDE.md:26` and ADR 0005 decision
  13 stay accurate because the root path is unchanged.
- Disposition: accepted (medium) → `11-platform-split`.

### DP021 — high — the statement lifecycle is flag soup, not a state machine

- Defect: nine fields (`executed`, `row_count`, `zero_row_searched_dml`,
  `prepared`, `prepared_query`, `direct_executed_query`, `prepared_columns`,
  `result`, `data_at_execution`) behind separate locks and atomics; transitions
  `reset_execution`, `mark_executed`, `mark_more_results_count`,
  `mark_prepared`, `clear_prepared`, `close_cursor`, `begin_exec_direct`,
  `begin_catalog_call`; invalid states are representable and another thread
  (`SQLCancel`, `SQLGetDiagField` `SQL_DIAG_CURSOR_ROW_COUNT`) can see a
  half-done state.
- Correction: ARC045 already recorded "The full `StmtState` refactor stays design
  debt and is not tasked" (`docs/architecture/agreed-findings.md:412-413`).
  The review's own checklist ranks it #24 (high risk, after P2/P1/M4/A5).
- Disposition: accepted (high), design debt, not tasked in this intake.
- Status at 2026-12-26: **still open (design debt)**. `handles/statement.rs`
  still carries the flag/state fields (`:646` `dae`, `:811` `state`, `:858`
  `streamed`, `:861` `bulk_position_undefined`, `:866` `async_op`); S1 OOB
  discussion. Not refiled.
- Resolution (2026-12-30): **fixed** by `11-stmt-state` (#802, `5b559693`,
  2026-12-19) and `11-stmt-state-conformance` (#806, `7adb20a5`, 2026-12-19).
  `Statement` holds one `Mutex<StmtState>` (`sdk/src/odbc/handles/statement.rs:883`)
  over the `StmtState` sum type (`:632`); the nine flag fields are gone. The
  2026-12-26 re-verification misread the post-refactor `StmtState` fields as
  the old flag soup.

### ARC062 — high — SQL normalization has no extension seam

- Defect: `sdk/src/odbc/sql_normalize/mappings.rs` `map_escape` (318, an
  if-chain), `CONVERT_TYPES` (31), `top_rewrite` (92), `rewrite_count_big`
  (231), and `normalize_core` (177) calls `push_bracket_identifier` for every
  `[...]`; called unconditionally from `ffi/statement.rs:663,726,884,960` and
  `ffi/connection.rs:1274,1376`.
- Correction: the forced T-SQL half is by design at this stage (ADR 0017 §7
  stage 2; the sidecar opt-out needs a proto capability bit and an ADR). The
  `Rewrite` trait + `Normalizer` refactor is recorded in `docs/deferred.md`.
- Re-evaluated 2026-12-18: the host is dialect-agnostic but unconditionally
  normalizes T-SQL, and stage 2 removed the capability bit; this is a real
  design tension, not settled by the stage plan.
- Disposition: accepted (partial, medium) → `11-adr-sql-normalization-seam`
  (ADR-only; decides the capability bit and the `Rewrite`/`Normalizer` seam).

### ARC063 — medium — C and SQL type ids are raw `i16` checked by parallel lists

- Defect: `sdk/src/odbc/convert/types.rs` `is_known_c_type` (114, a 39-arm
  `matches!`), `is_known_parameter_c_type` (163), `normalize_output_c_type`
  (171), `is_character_c_type` (232), `c_type_size` (238);
  `sdk/src/odbc/convert/to_c.rs` `default_c_type` (141) and the `convert`
  dispatch (92-137) with `debug_assert!(c_type_size(target).is_some())` as the
  only guard.
- Fix shape: `enum CType` (`#[repr(i16)]`, `TryFrom<i16>`, exhaustive `size`,
  `is_character`, `normalized`) and `enum SqlType`; delete the parallel lists.
- Disposition: accepted (medium) → `11-ctype-enum`.

### ARC064 — medium — telescoping `StatementAttributes::set*`

- Defect: `sdk/src/odbc/attributes.rs` `set` (464) → `set_with_capability`
  (477) → `set_with_cursor_capabilities` (490) →
  `set_with_all_cursor_capabilities` (518, 218 lines, params
  `static_supported, bookmarks_supported, set_pos_supported, cursor_open`).
- Fix shape: `CursorCapabilities { static_cursor, bookmarks, set_pos }`
  parameter object; one `set(attr, value, caps, cursor)`.
- Disposition: accepted (medium) → `11-capabilities-value-object` (with
  ARC071).

### ARC065 — medium — kitchen-sink `Backend` trait and envelope-only server SDK

- Defect: `samples/rust-sample/src/backend/mod.rs:22` `trait Backend` (~30
  methods, defaults returning `HYC00`); `samples/rust-sample/src/controller/mod.rs:73-373`
  a ~40-arm `request::Body` router; `crates/flex-odbc-server/src/session.rs:42`
  `trait SessionHandler { fn call(&mut self, request: Request) -> SessionReply; … }`.
- Correction: public SDK change; needs an ADR and versioning.
- Disposition: accepted (medium) → `11-adr-server-sdk-router` (ADR-only).

### ARC066 — medium — the ODBC domain depends on the concrete `Sidecar` and a global registry

- Defect: `sdk/src/sidecar.rs:838-847` `TransportRuntime::connect` hard-codes
  `GrpcTransport::connect(plan)`; `handles/env.rs:644` `connect_plan`
  hard-codes `launcher::acquire` / `Sidecar::connect_grpc`; registry look-ups
  in `info.rs` (5), `connect.rs` (7), `handles/statement.rs` (3).
- Correction: large; depends on S1/P1/P2.
- Disposition: accepted (medium) → `11-adr-sidecar-client-seam` (ADR-only).

### ARC067 — medium — DIP through process-global test seams that ship in release

- Defect: 7 `static SCRIPTED_*: Mutex<Option<Arc<…>>>` slots:
  `oauth/browser.rs:277`, `oauth/device.rs` (2), `oauth/discovery.rs`,
  `oauth/http.rs`, `oauth/scheme.rs`, `odbc/auth.rs:2024`
  (`SCRIPTED_TOKEN_CLOCK`), `setup_engine/engine.rs`; `install_scripted_browser`,
  `install_scripted_token_clock`, `clear_token_cache`; production reads them in
  `browser_launcher()` and `unix_now()`.
- Fix shape: build `AcquisitionSeams` at the connect call site from a `Seams`
  value held by `Environment`; gate the installers behind
  `#[cfg(any(test, feature = "test-seams"))]` like `test-trust-roots`.
- Correction: 7 statics, not 8.
- Disposition: accepted (low) → `11-test-seams-feature-gate` (low priority).

### ARC068 — high — Template Method / Command for the eleven catalog entry points

- Defect: `ffi/statement.rs` `tables` (4930), `columns` (5141), `primary_keys`
  (5357, 164 lines), `statistics` (5601), `special_columns` (5843),
  `foreign_keys` (6098), `procedures` (6340), `table_privileges` (6554),
  `column_privileges` (6770), `procedure_columns` (7018); `get_type_info`
  (4740) is similar; ten near-identical `*Filters` structs with
  `request(...)` in `handles/statement.rs:40-400`; ~1,500 lines.
- Fix shape: `trait CatalogCall` + `run_catalog<C>`; fold the ten
  `*Filters::request`.
- Disposition: accepted (medium) → `11-catalog-call-template` (with ARC069).

### ARC069 — high — a handle-context extractor instead of a hand-written preamble

- Defect: `ffi/statement.rs` `handles::from_handle(` 45×, `let Some(stmt) =
  handles::get_stmt(` 39×, `dbc.connected.load` 39×, `get_env(dbc.env)` 32×,
  "The environment is not available" 23×; `ffi/connection.rs` 12
  `from_handle`, 7 `connected.load`.
- Fix shape: `StmtCtx::resolve` / `DbcCtx::resolve` with `?` and one
  `finish()`.
- Disposition: accepted (medium) → `11-catalog-call-template` (with ARC068).

### ARC070 — medium — one generic reply mapper

- Defect: `sdk/src/odbc/response.rs` `handle_operation_ref` + `operation_error`;
  `sdk/src/odbc/ffi/common.rs` `handle_attribute_reply` + `attribute_error` +
  `attribute_status` (the same 5-way status logic and `01000`/`HY000` defaults
  for `AttributeResponse`).
- Fix shape: `trait StatusReply` + `map_reply<R: StatusReply>`.
- Disposition: accepted (low) → `11-reply-mapper`.

### ARC071 — medium — a capabilities Value Object instead of 12 atomics with setters

- Defect: `sdk/src/sidecar.rs:31-68` 12 `supports_*: AtomicBool` +
  `unimplemented_functions: Mutex<Vec<String>>`, ~24 `set_*`/getter methods at
  113-225; `handles/env.rs:248-310` re-wraps 7 of them;
  `unimplemented_functions` is cloned on every read.
- Correction: 11 atomics + cancel (not 12); env wraps 5 (not 7).
- Fix shape: `SidecarCapabilities` value object built once from
  `HelloResponse`; `unimplemented` as a `FunctionBitmap` via `functions::id`.
- Disposition: accepted (low–medium) → `11-capabilities-value-object` (with
  ARC064).

### ARC072 — medium — make descriptor kinds and record bindings types, not doc comments

- Defect: `sdk/src/odbc/descriptor.rs:918` `Descriptor { kind:
  Option<DescriptorKind>, parent: usize, … }` (`None` = explicit); runtime role
  checks such as `set_field` (1964); `DescriptorRecord` (245) carries both
  `binding: Option<ColumnBinding>` and `parameter: Option<ParameterBinding>`;
  `descriptor.rs` is 2,544 non-test lines with 58 `pub fn`.
- Fix shape: `enum RecordBinding { None, Column(ColumnBinding),
  Parameter(ParameterBinding) }`, `enum DescriptorRole { Implicit(DescriptorKind),
  Explicit }`, `require_writable`.
- Disposition: accepted (low–medium) → `11-descriptor-record-binding`.

### ARC073 — medium — an exhaustive `Operation` enum instead of stringly dispatch with wildcards

- Defect: `crates/flex-odbc-server/src/authorization.rs:103`
  `governed_operation(..) -> Option<&'static str>` ending in `_ => return None`;
  `RequestContext { operation: &'static str }` (39); a second match over the
  same body in `request_context` (130).
- Correction: `governed_operation` is now exhaustive (already fixed in part);
  the remaining items are `RequestContext.operation: &'static str`, the
  `request_context` wildcard, and the C#/Java `_ => null` dispatchers.
- Fix shape: generate `pub enum Operation` in `flex-odbc-proto/build.rs` from
  the `oneof`, `fn of(&request::Body) -> Operation` (exhaustive),
  `const fn governed(self) -> bool`; `RequestContext.operation: Operation`.
  Needs an ADR 0007 §4a amendment (server API change).
- Disposition: accepted (partial, low) → `11-server-operation-enum`.

### ARC074 — low — named-field table for `SQLGetTypeInfo` rows

- Defect: `sdk/src/odbc/type_info.rs:72-73` `#[allow(clippy::too_many_arguments)]
  fn basic(..)` with 14 positional arguments; `basic_types` (120, 295 lines).
- Fix shape: `const BASIC: [TypeRow; 18] = [TypeRow { type_name, data_type,
  column_size, literal_prefix, ..TypeRow::CHARLIKE }, …]`.
- Disposition: accepted (low) → `11-type-info-type-row`.

### ARC075 — high — primitive obsession: SQLSTATE as string literals everywhere

- Defect: 267 `diags.set/push("XXXXX", …)` calls (`ffi/statement.rs` 171,
  `ffi/connection.rs` 40, `result_set.rs` 19, `connect.rs` 13, others); 58
  distinct codes; parallel conventions `ConvertError.sql_state: &'static str`,
  `AuthError.sql_state` + `STATE_*` consts (`auth.rs:57-67`),
  `ConfigFailure.sql_state` (`env.rs:32`), `AttributeError::sql_state()`,
  `DescriptorSetError::sql_state()`, `handle_request_failure(.., timeout_state,
  transport_state, ..)`; `diag.rs:235` `state_bytes` pads or truncates.
- Correction: 62 codes counted by the verifier (the review says 58); the
  `WireState` validation half is already tracked as CMP008/D2 deferred Part 6
  (`docs/deferred.md:60-70`).
- Fix shape: `enum SqlState` (all codes) + `as_str()`; `DiagSink::set/push`
  take `impl Into<StateCode>`; replace the 267 literals mechanically.
  `WireState` stays with Part 6.
- Disposition: accepted (medium) → `11-sqlstate-diag` (with ARC077).

### ARC076 — medium — primitive obsession: handle and wire ids are bare integers

- Defect: `Statement.connection: usize`, `Connection.env: usize`,
  `Descriptor.parent: usize`; `registry.rs` `alloc_dbc(env_id: usize,
  connection_id: u64)`, `alloc_stmt(dbc_id: usize)`, `get_*(id: usize)`;
  `stmt_id as u64` casts in every catalog request (e.g.
  `ffi/statement.rs:5024`); `AssociatedDescriptor.handle: usize`.
- Fix shape: `StmtId(NonZeroUsize)`, `DbcId`, `EnvId`, `DescId`,
  `WireConnId(u64)`, `WireStmtId(u64)`, `From<StmtId> for WireStmtId` in one
  place.
- Disposition: accepted (medium) → `11-handle-newtypes`.

### ARC077 — medium — copy-paste diagnostics and messages

- Defect: "Invalid string or buffer length" 57× (statement.rs 44,
  connection.rs 9); "Sidecar communication failed" 30× (statement.rs 19);
  "returned an unexpected response" 26×; "String data, right truncated" 19× in
  5 files; "Invalid cursor state: the statement has an open cursor" 14×; the
  pair `"HYT01", "08S01"` 13×.
- Fix shape: `OdbcError` constructors (`invalid_length`, `open_cursor`,
  `unexpected_reply`, `transport`), `DiagSink::truncated()`.
- Disposition: accepted (medium) → `11-sqlstate-diag` (with ARC075).

### ARC078 — medium — long functions and deep nesting

- Defect: `ffi/statement.rs` `set_pos` 379 lines, `fetch_static` 352,
  `fetch_forward_only` 291 (nesting ~10), `SQLBindParameter` 211,
  `get_desc_field` 195; `result_set.rs` `write_bound_row` 312, `get_data` 257;
  `connect.rs` `connect_forwarded_with_deadline` 298; `auth.rs` `acquire_oauth2`
  247; `attributes.rs` `set_with_all_cursor_capabilities` 218; 14
  `#[allow(clippy::too_many_arguments)]` in `sdk/src` (9 in `ffi/statement.rs`).
- Fix shape: extract named steps; argument structs (`FetchPlan`, `BindTarget`);
  `too_many_lines`/`too_many_arguments` warn with a ratchet.
- Disposition: accepted (medium) → `11-long-function-extraction` (after
  `11-cursor-ownership`; perf benchmark required).

### ARC079 — medium — feature envy: fetch logic in the FFI pokes at `ResultSet` internals

- Defect: `ffi/statement.rs` `fetch_static` (16 `.cursor.` field accesses, 8
  locks), `fetch_forward_only` (5 `.cursor.` accesses), `set_pos`;
  `Statement::cursor_row_count` reaches into `result_set.cursor.last_result_row`
  (`statement.rs:934`).
- Fix shape: `Cursor::{next_rowset, needs_page, absorb}`; the FFI copies a
  `RowsetStep` into bound buffers.
- Disposition: accepted (medium) → `11-cursor-ownership` (before
  `11-long-function-extraction`; perf benchmark required).

### ARC080 — medium — duplicated establish/reopen error mapping, and sources lost in strings

- Defect: `handles/env.rs` `establish_sidecar` (121-169) and `reopen`
  (338-387) match the same `SidecarError::{Config, Launch, _}` arms;
  `SidecarError::Launch(String)`, `IpcError::Reestablish(String)`,
  `IpcError::Protocol(String)`, `EstablishFailure::Transport(error.to_string())`
  (`env.rs:362`).
- Fix shape: `fn classify(e: SidecarError) -> EstablishOutcome {
  ConfigDefect(ConfigError), LaunchFailed(LaunchError), Transport(SidecarError) }`
  used by both; `#[error("…")] Launch(#[source] LaunchError)`.
- Disposition: accepted (medium) → `11-establish-reopen-classify`.

### ARC081 — low — boolean `wide` flag threaded through entry points

- Defect: `wide: bool` parameters: 12 in `ffi/statement.rs`, 3 in
  `ffi/connection.rs`, 1 in `ffi/common.rs` `write_attribute_output`.
- Fix shape: `trait OdbcText { type Unit; … } struct Ansi; struct Wide;` and
  `unsafe fn tables<E: OdbcText>(..)`.
- Disposition: accepted (low) → `11-wide-text-generic`.

### ARC082 — low — poison recovery re-implemented next to the helper

- Defect: `handles::lock()` exists (`handles/mod.rs`), but ~110 inline
  `.unwrap_or_else(|poisoned| poisoned.into_inner())` across 18 files (e.g.
  `oauth/discovery.rs` 14, `handles/connection.rs` 13, `oauth/device.rs` 12,
  `auth.rs` 10).
- Correction: 113 occurrences in 20 files (verifier count).
- Fix shape: `pub(crate) trait MutexExt<T> { fn lock_recover(&self) ->
  MutexGuard<'_, T>; }` in `crate::sync`, plus `clippy::disallowed_methods` on
  `Mutex::lock` outside that module.
- Disposition: accepted (low) → `11-mutex-ext`.

### ARC083 — high — four competing error conventions, and side effects in error mappers

- Defect: (a) `thiserror` enums in `sdk/src/error.rs`; (b) `{ sql_state:
  &'static str, message: String }` structs (`ConvertError`, `AuthError`,
  `ConfigFailure`); (c) enums with `sql_state()`/`message()` (`AttributeError`,
  `DescriptorSetError`); (d) `Result<_, SQLRETURN>` where the diagnostic was
  already posted (`connect.rs` 5, `ffi/statement.rs` 3, `ffi/common.rs`
  `request_attribute`); (e) `Result<(), String>` in
  `Environment::establish_sidecar` (`env.rs:121`), which returns `Ok(())` on a
  config failure after `record_config_failure`; `response.rs`
  `handle_request_failure` calls `env.shutdown()` inside a mapping function.
- Fix shape: one `OdbcError { state: SqlState, native, message, source, fate }`
  + `SqlOk` + one `finish()` at the ABI edge; `Fate` replaces the shutdown
  inside mappers; typed `establish_sidecar` result (`EnvReady::{Connected,
  HostOnly(ConfigFailure)}`).
- Disposition: accepted (medium) → `11-odbc-error-model` (after
  `11-sqlstate-diag` and `11-catalog-call-template`).

### ARC038 — medium — core flows need the ABI plus gRPC to test

- Defect: `sdk/src/lib.rs` says "Unit tests call the exported ABI directly";
  catalog, exec, and fetch logic sit inside `unsafe fn` in `ffi/statement.rs`
  and reach the global `REGISTRY` and a concrete `Sidecar`;
  `test-harness/Cargo.toml` depends on `flex-odbc` + `flex-odbc-server` +
  `flex-odbc-rust-sample`.
- Correction: not standalone; falls out of S1 + S6 + P1 + A5.
- Disposition: accepted (medium), not standalone; no separate task.
- Status at 2026-12-26: **still open (design debt)**.
  `test-harness/Cargo.toml:27-31` still depends on `flex-odbc`,
  `flex-odbc-rust-sample`, `flex-odbc-server`, and `flex-odbc-test-support`;
  depends on S1. Not refiled.
- Resolution (2026-12-31): **resolved** by the four dependencies named in the
  correction, all merged before the 2026-12-26 status note: S1 `StmtState`
  (#802/#806, 2026-12-19), S6 sidecar client seam (ADR 0024 #793, #912,
  2026-12-22), P1 catalog template (#796, 2026-12-19), A5 cursor ownership
  (#799, 2026-12-19); DP008 (2026-12-30) moved fetch domain logic to
  `sdk/src/odbc/stmt/fetch.rs`. Production code under `ffi/statement/` and
  `odbc/stmt/` has no `REGISTRY` and no concrete `Sidecar`; `odbc::stmt::fetch`
  tests drive `fetch_rowset` through `FakeSidecarClient`/`FakeSidecarConnector`
  with no gRPC and no exported ABI call (`sdk/src/odbc/stmt/fetch.rs:1248-1337`).
  `test-harness/Cargo.toml:27-31` keeps its deps by design: the rust sample is
  the reference sidecar (`grpc_conformance.rs:30`), the server SDK builds the
  mock sidecar, and `flex-odbc` supplies shared types/helpers. Residual:
  `sdk/src/lib.rs:16` comment still holds, some statement tests still use a
  live `TestServer` + concrete `Sidecar` (`ffi/statement/mod.rs`), and
  catalog/exec entrypoints remain `unsafe fn` for raw pointer reads.

### ARC084 — low — lints don't enforce the conventions the code already follows

- Defect: root `Cargo.toml` `[workspace.lints]` sets only
  `unsafe_op_in_unsafe_fn = "deny"` and `clippy::undocumented_unsafe_blocks =
  "deny"`.
- Fix shape: `missing_docs = "warn"`, `unreachable_pub = "warn"`,
  `clippy::too_many_lines = "warn"` (`too-many-lines-threshold = 120`),
  `clippy::fn_params_excessive_bools = "warn"`, `clippy::wildcard_enum_match_arm`
  on the server crate.
- Correction: `todo`, `dbg_macro`, `mem_forget` are clippy lints;
  `let_underscore_must_use`, `let_underscore_future` are rustc lints. Zero
  churn today for `todo!`/`dbg!`/`mem::forget` in `sdk/src`; `let _ =` has 117
  sites. `unwrap_used`/`expect_used`/`panic` hit test code hard (254
  `.unwrap()`, 1,560 `.expect()`, 180 `panic!` in `sdk/src`; ~65 non-test
  unwrap/expect), so use `clippy.toml` `allow-unwrap-in-tests`,
  `allow-expect-in-tests`, `allow-panic-in-tests` plus crate-level allows or
  fix the ~65 non-test sites. `missing_docs`/`unreachable_pub`/`too_many_lines`
  as `warn` still fail `scripts/gate.ps1:137` (`-D warnings`), so each is
  "fix or ratchet".
- Disposition: accepted (low) → merged into `11-workspace-lint-guardrails`
  (with WFL052); `unreachable_pub` lands with `11-visibility-facade`,
  `too_many_lines` with `11-long-function-extraction`.

### ARC085 — low — `eprintln!` as the diagnostic channel inside a host-loaded DLL

- Defect: `handles/channel.rs:397` ("could not start the idle timer"),
  `ffi/allocation.rs`, `launcher.rs` (3), `setup_engine/provider.rs` (3).
- Correction: 12 sites.
- Fix shape: a `crate::trace` facade (`fn warn(args: fmt::Arguments)`) routing
  to ODBC tracing or an env-configured file.
- Disposition: accepted (low) → `11-trace-facade`.

### ARC086 — low — naming and API shape nits

- Defect: `handle_operation` vs `handle_operation_ref` differ only by
  ownership; `set_with_all_cursor_capabilities` (ARC064); `narrow(value: i32) ->
  SQLSMALLINT` (`ffi/statement.rs:4418`) hides a lossy conversion.
- Fix shape: keep only `handle_operation(&OperationResponse)`; rename `narrow`
  → `saturate_to_smallint`.
- Disposition: accepted (low), folded into `11-sqlstate-diag` /
  `11-odbc-error-model`; no separate task.

### Accepted by design

None. Re-evaluated 2026-12-18: M1 (`ffi/statement.rs` split) moved to accepted
(`11-ffi-statement-split`); S2 (forced T-SQL half) moved to accepted
(`11-adr-sql-normalization-seam`).

### Design debt (not tasked)

- **S1 `StmtState` enum** — ARC045 already recorded it as design debt
  (`docs/architecture/agreed-findings.md:412-413`); the review's checklist
  ranks it last (#24, high risk). An out-of-band multi-agent discussion
  (ODBC reference researcher, code mapper, design proposer) started
  2026-12-18 to check the implementation against the ODBC statement state
  model before any task is queued. **Fixed** by `11-stmt-state` (#802) and
  `11-stmt-state-conformance` (#806), both merged 2026-12-19.

### Deferred

None. Re-evaluated 2026-12-18: S2, S5, and S6 each have an ADR-only task
(`11-adr-sql-normalization-seam`, `11-adr-server-sdk-router`,
`11-adr-sidecar-client-seam`).

### Refuted / withdrawn

No finding was wholly refuted. Sub-claims corrected: (1) A1 has 62 distinct
codes, not 58; (2) P4 has 11 atomics + cancel and env wraps 5, not 12 and 7;
(3) S7 has 7 statics, not 8; (4) P6 `governed_operation` is already
exhaustive; (5) A8 has 113 occurrences in 20 files; (6) E4 has 12 sites;
(7) M3 `sdk/Cargo.toml` has no `publish` field and no publish workflow exists.

### Queue mapping

- `11-workspace-lint-guardrails` — E3 (merged with WFL052).
- `11-large-file-splits` — H7 (ABI tests, mock sidecar, `convert/parameter`,
  `descriptor`).
- `11-module-boundaries` — M2, M5, M6.
- `11-server-operation-enum` — P6.
- `11-handle-encapsulation` — A2, M4.
- `11-crate-surface` — M3, S7, and DOC110 (Low).
- `11-domain-types` — S3, S4, P4, P5, P7.
- `11-catalog-call-template` — P1, P2.
- `11-sqlstate-diag` — A1, A3, E5, P3.
- `11-odbc-error-model` — E1, A6.
- `11-ffi-hot-path` — A5, A4.
- `11-mechanical-sweeps` — A7, A8, E4.
- `11-ffi-statement-split` — M1 (ARC056; re-evaluated; amends ADR 0003 §4).
- `11-adr-sql-normalization-seam` — S2 (ADR-only; lane 1).
- `11-adr-server-sdk-router` — S5 (ADR-only; lane 1).
- `11-adr-sidecar-client-seam` — S6 (ADR-only; lane 1).
- Not queued: S1 (design debt; OOB multi-agent discussion 2026-12-18), E2 (not
  standalone).

Counts: **31 accepted** (some partial; M1, S2, S5, S6 re-evaluated from
accepted-by-design/deferred), **0 accepted by design**, **1 design debt**
(S1, OOB discussion), **0 deferred**, **1 not standalone** (E2), **0 wholly
refuted**, **7 sub-claims corrected**.

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/01-architecture-review.md` (Grok, tree
`1b7ff536`, 2026-12-23; "Pass 1, re-run"). Reconciled 2026-12-27 against this
ledger at `b91f730c` (code identical to `64fbc701`). The review's 16 findings
(1 Critical, 2 High, 5 Medium, 8 Minor) are diffed by substance, not ID. Every
Grok-only finding was re-verified in code at `b91f730c`; the 53 commits between
`1b7ff536` and `64fbc701` did not fix any of them. No source, test, spec,
baseline, or configuration changed in this reconciliation.

Counts: **10 matched**, **6 Grok-only** (added as ARC029–ARC034), **3 current open
ours-only** (ARC026–ARC028), plus prior ARC001–ARC025 ours-only/related as listed below.

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| C1 | Critical (intentional) | G1 3.1 (accepted by design) | One data request per session; ADR 0002 §1, ADR 0034 narrows to per session. |
| H2 | High (intentional) | G1 3.2 (accepted by design) | Fatal transport error not reopened; ADR 0007 / phase-7 spec. Grok recommends a reopenable `Broken` state for transport loss. |
| M1 | Medium (accepted by design) | G1 1.1 (accepted by design) | Wire types in cursor/descriptors; ADR 0003 §3. Public-field sub-point raised as ARC034. |
| M3 | Medium (partly fixed) | ARC050 / 3.3 (accepted, tasked `10-transport-runtime`) | Shared runtime landed; writer/reader thread chain remains. |
| Minor 1 | Low | G1 3.4 (already tracked) | Parent teardown not atomic; `docs/deferred.md:5726`. |
| Minor 3 | Low | ARC059 (accepted, `11-handle-encapsulation`) | `Descriptor.diags` at `descriptor/mod.rs:204` is an additional handle-object site. |
| Minor 5 | Low | ARC035 (fixed, `refactor-g1-1-sqlstate-layer`) | `CallGuard` records a transport-level `Internal` server failure, mapped to `HY000` in the ODBC layer; guard test scans `sidecar.rs`/`session.rs`/`ipc/grpc.rs`. |
| Minor 6 | Low | ARC054 / 4.4 (accepted; guard only) | Version still checked per reply; schema guard exists. |
| Minor 7 | Low | Documentation drift (accepted by design, not refiled) | `sdk/src/lib.rs:3-5` still says "per-environment sidecar"; not currently in `doc-code-audit.md`/`docs/deferred.md`. |
| Minor 8 | Low | Documentation drift (accepted by design, not refiled) | `proto/diagnostic.proto:3` package comment says `github.com/flex-connect/odbc`; not currently in `doc-code-audit.md`/`docs/deferred.md`. |

### Grok-only findings (added as ARC029–ARC034)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| H1 | ARC029 | high | gRPC `DeadlineExceeded` maps to fatal `Protocol`; a query timeout can shut down the session instead of `HYT00` | fixed (2026-12-28, task CMP025) |
| M2 | ARC030 | medium | Host module dependency cycles (`oauth`↔`odbc`, `platform`↔`oauth`, `launcher`↔`odbc`, `config`↔`odbc`/`setup_engine`, `trace`↔`odbc`) | fixed — task `refactor-f30-host-module-cycles` |
| M4 | ARC031 | medium | `CursorGuard` takes the cursor out of `StmtState`; `restore_cursor` can overwrite a state change during a fetch | fixed (2026-12-29, ARC031) |
| M5 | ARC032 | medium | Default `tsql` profile unwraps `{fn ...}` without Appendix E renames; ODBC scalar function names reach the sidecar | fixed (2026-12-29, ARC032) |
| Minor 2 | ARC033 | low | Deferred teardown notices flush only on the next request/notice; an idle session keeps them queued | fixed |
| Minor 4 | ARC034 | low | `Cursor.page`, `ResultSet.result`, and `TypeInfo` fields expose proto types as `pub` | fixed — task `refactor-f34-proto-boundary` |

### Ours-only findings (not in the Grok 2026-12-23 review)

Current open findings:

| ID | Severity | One line | Grok mention |
|---|---|---|---|
| ARC026 | medium | Quadratic ANSI whole-character truncation on sidecar-controlled descriptor text | none — ours-only |
| ARC027 | low | Export-surface guard cannot fail on "N exported symbols" and does not scan `.claude/rules/` | none — ours-only |
| ARC028 | low | Normative wire rule omits `date`/`time` `Value` kinds | none — ours-only |

Prior findings (ARC001–ARC025): all remain in the ledger with their existing statuses.
Grok's progress table touches the substance of ARC002/ARC014 (2.2 diagnostics return
code), ARC003 (H1/H2 gRPC status mapping), ARC004 (2.6 cancel / ADR 0002), ARC007 (1.2/2.5
OAuth and deadline), ARC012 (1.3 `ffi/statement.rs` split), and ARC013 (ARC055/H2
oversize request budget), but names none of them. The remaining prior findings
are ours-only: ARC001, ARC005, ARC006, ARC008, ARC009, ARC010, ARC011, ARC015, ARC016, ARC017, ARC018, ARC019, ARC020, ARC021,
ARC022, ARC023, ARC024, ARC025.

G1/G8 entries are prior Grok intakes, not ours-only. The new review's progress
table confirms the G1 statuses: 1.1 still open by design, 1.2 fixed, 1.3 partly
fixed, 2.1 mostly fixed, 2.2 fixed, 2.3 fixed, 2.4 fixed, 2.5 fixed, 2.6 fixed,
2.7 fixed with new gap H1, 3.1 still open by design, 3.2 partly fixed, 3.3
partly fixed, 3.4 partly fixed, 4.1 fixed, 4.2 mostly fixed, 4.3 mostly fixed,
4.4 partly fixed, ARC055 fixed. The review does not re-list the G8 findings.

### Disputes / uncertainties

- No finding is disputed. H1 (ARC029) is the only new high finding; it contradicts
  the normative wire rule's "a missed deadline cancels only that RPC and keeps
  the session usable" sentence and the phase-10 spec's note that `map_status`
  treats unknown statuses as fatal.
- M2 (ARC030) overlaps existing module-split tasks (ARC057, ARC060, ARC061, ARC066,
  ARC085); the new finding records the cycles as a whole, not a duplicate task.
  Owner decision (2026-12-27): still open; needs a follow-up task.
- M4 (ARC031) is latent today because cancel does not change cursor state; it
  becomes live if a cancel path starts changing statement state during a fetch.
  Owner decision (2026-12-27): confirmed bug/latent race; keep `Executed`
  (optional cursor), add `Executing` (and optional `Preparing`) states, and
  keep the cursor checked out in `Executed` so `has_open_cursor` stays true and
  `restore_cursor` cannot overwrite a state change during a fetch; add the
  regression test.
- M5 (ARC032) is a design gap, not a documented-rule violation: the sidecar guide
  documents the `ansi` profile as the one with Appendix E mappings. Owner
  decision (2026-12-27): host normalizer is dialect-neutral — tokenize and
  unescape ODBC escapes only; remove dialect-specific rewrites and
  function-name renames; positive tests use ANSI standard SQL, negative tests
  assert non-ANSI syntax passes through unchanged.
- Minor 7 and Minor 8 are documentation drift; the architecture ledger does not
  refile ordinary prose, and neither is currently listed in
  `docs/architecture/doc-code-audit.md` or `docs/deferred.md`.


