# Agreed architecture findings

Current state (2026-12-12): the architecture audit was re-run against
`origin/main` @ `c83a601b`. It accepted four new findings — **F15, F16 (medium)**
and **F17, F18 (low)** — with **0 rejected, 0 disputed, 0 withdrawn** this
round. The prior ledger's findings (F1–F12) are all closed: F1, F2, F3, F5, F6,
F7, F8, F9, F10, and F11 remain fixed, F4 remains withdrawn, and F12 remains
rejected. Each prior fix was re-verified in code at `c83a601b` with no
regression.

- Counts: **0 carried open** (F7–F11 were fixed by PRs #402, #403,
  #405/#423, #399/#420, and #400/#422 after the 2026-12-10 ledger was written;
  this round re-verified each as fixed), **0 closed this run, 4 new,
  0 disputed, 0 withdrawn, 0 rejected.** Cumulative: 10 prior findings fixed,
  1 withdrawn, 1 rejected, and 4 accepted-open findings from this round.
- Audit date: 2026-12-12. Base commit: `c83a601b` (`origin/main` at audit
  start; `main` has since advanced by the docs-only #482 and the
  integrated-auth #477. F17 was re-checked at #477 and still reproduces; F15,
  F16, and F18 are in files #477 did not touch). Branch
  `feat/architecture-audit-round`. Prior audit base: `d6904bb` (2026-12-10).
- Inputs: `docs/architecture/code-map.md` (cartographer refresh) and
  `docs/architecture/design-review.md` (evaluator, findings F15–F18). Both are
  git-ignored snapshots; this file is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified every new finding
  and every prior status in code (`file:line`). It accepted all four and
  corrected several citations (the `F15` statement and proto ranges). Nothing
  remained disputed, so the optional second counter-round was not used and no
  finding required a human decision.
- Intake (2026-12-12): every accepted finding was re-verified at `cda15480`
  (`origin/main` after #483). **3 queued** — F16
  `arch-f16-connection-test-orchestration` (lane 1), F17
  `arch-f17-oauth2-acquire-helper` (lane 1), and F18
  `arch-f18-setup-unsafe-lint` (lane 2) — and **1 skipped** — F15, already
  covered by the pending `7-rules-doc-sweep` proposal and requiring the
  interactive `.claude/` apply recorded in `docs/deferred.md`. No finding was
  found fixed, withdrawn, or no longer reproducing.
- Role note: the queue brief permits only `odbc-tester`, `odbc-coder`, and
  `odbc-reviewer` children. The cartographer and evaluator stages therefore ran
  as read-only `odbc-tester` instances against the same briefs, and the
  architect performed the counter-round and wrote this deliverable; no
  implementation code changed.
- Line numbers below are at base `c83a601b`. The later docs-only #482 moved
  `docs/adr/0003-odbc-object-model.md` §4 from `:110-122` to `:120-132` (ten
  lines); the quoted rule text is unchanged. The #477 auth change shifts
  `sdk/src/odbc/connect.rs` by six lines; F17 is re-checked below.
- `.claude/` rule and agent-definition drift found this round is recorded in
  `docs/deferred.md`, because queue briefs cannot write under `.claude/`.
- No source code, test, spec, baseline, or configuration changed in this task.
  Each accepted finding maps to one reviewable change through the normal roles;
  F15's rule edit needs an interactive session and is already tracked by the
  `7-rules-doc-sweep` proposal task.

These are findings, not a rewrite plan. Each is scoped to one reviewable change.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F15 | medium | specification drift / documented-rule violation | The normative `.claude/rules` still call output/input-output parameter binds `HYC00` and omit the wire direction, while #479 implements both | `.claude/rules/odbc-behavior.md`, `.claude/rules/wire-protocol.md`, `docs/architecture/doc-code-audit.md` |
| F16 | medium | layering / placement / duplication | Connection-Test orchestration lives in the C-ABI adapter, duplicates alloc/free policy, and makes the setup domain depend on `ffi/` (ADR 0003 §4) | `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/setup_engine/dialog.rs` |
| F17 | low | duplication (judgment call) | The two OAuth2 acquisition arms in `connect_forwarded` are the same code with a different provider source | `sdk/src/odbc/connect.rs` |
| F18 | low | lint hygiene (judgment call) | The setup DLL suppresses `clippy::undocumented_unsafe_blocks` crate-wide for tests although all 27 blocks are documented | `setup/src/lib.rs` |

### F15 — medium — normative rule files contradict the implemented output-parameter support

- Evidence:
  - `.claude/rules/odbc-behavior.md:330-335` — "`SQL_PARAM_INPUT` is the only
    implemented kind: `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT`, and the
    ODBC 3.8 streamed kinds ... are defined but unsupported (`HYC00`)".
  - `.claude/rules/wire-protocol.md:51-57` — the envelope bullet still
    describes `repeated Parameter { number, sql_type, value }` with no
    direction field; a tree-wide grep finds no `OutputParameter`,
    `output_parameters`, or `supports_output_parameters` in the file.
  - `.claude/rules/odbc-behavior.md:347-349` — repeats the same directionless
    `repeated Parameter { number, sql_type, value }` shape for the execute
    snapshot.
  - Code: `sdk/src/odbc/ffi/statement.rs:1181-1196` binds
    `SQL_PARAM_INPUT`, `SQL_PARAM_INPUT_OUTPUT`, and `SQL_PARAM_OUTPUT` and
    rejects only the two streamed kinds with `HYC00`; the execute gate is
    `sdk/src/odbc/ffi/statement.rs:264-286` and `:836-858`; conversion and
    write-back are `sdk/src/odbc/convert/parameter.rs:93-100,984-998,1014-1032`.
  - Proto: `proto/statement.proto:47-65` adds `input_output_type = 4` and
    `OutputParameter`; `proto/driver.proto:93,104,185` adds
    `supports_output_parameters` and `output_parameters`.
  - `docs/deferred.md:2484-2494` records the behavior as implemented and
    resolved by `feat/bind-parameter-output` (#479);
    `docs/architecture/doc-code-audit.md:99` ("SQLBindParameter rejects
    output/streamed kinds") is stale too.
- Problem: the two `.claude/rules` files are the path-scoped **normative**
  contract that every agent loads when it reads a matching file. After #479 they
  tell agents that output/input-output binds are `HYC00` and that the wire
  `Parameter` has no direction, while the code implements both. A coder or
  tester following the rule would revert or mis-test the feature. This violates
  CLAUDE.md's "comments/docs describe current behavior" and the rule-first
  precedence.
- Smallest fix: update the `SQLBindParameter` bullet to accept
  `SQL_PARAM_INPUT`/`_INPUT_OUTPUT`/`_OUTPUT`, keep the streamed kinds
  `HYC00`, and describe the capability-gated execute and write-back; add
  `input_output_type`, `OutputParameter`, `output_parameters`, and
  `supports_output_parameters` to the wire bullet and to the directionless
  `repeated Parameter { number, sql_type, value }` sentence at
  `.claude/rules/odbc-behavior.md:348`; correct the `doc-code-audit.md` row.
- Scope: one reviewable change. The `.claude/rules` edits require an
  interactive session; a queue task cannot write under `.claude/`
  (`docs/deferred.md`, entry of 2026-12-12). The tracked `doc-code-audit.md`
  correction can ride the same change.
- Not queued: the pending `7-rules-doc-sweep` task already covers this finding
  (its goal includes the bind-parameter output behavior and wire-envelope
  entries), and its apply needs the interactive `.claude/` session recorded in
  `docs/deferred.md`; queuing a second task would duplicate it.
- Status: open. Classification: documented-rule violation.

### F16 — medium — connection-test orchestration lives in the C-ABI adapter and inverts ADR 0003 §4

- Evidence:
  - `sdk/src/odbc/ffi/connection.rs:892-933` — `HostConnectionTester` is a
    non-export helper in the C-ABI adapter; it allocates an environment and
    connects. `:964-1013` — `allocate_test_connection` re-implements
    `SQLAllocHandle(SQL_HANDLE_DBC)`; `:1058-1072` —
    `free_test_connection`/`free_test_environment` re-implement
    `SQLFreeHandle(DBC/ENV)`.
  - `sdk/src/odbc/ffi/allocation.rs:54-126` and `:172-213` are the originals
    being duplicated (config-failure branch, `AllocConnectRequest`,
    `env_handshake_deadline`, and `release_connection` + `dissolve` ordering).
  - `sdk/src/odbc/ffi/mod.rs:34` re-exports the helper from the module
    documented as "The exported ODBC entrypoints".
  - `sdk/src/setup_engine/dialog.rs:561` imports
    `crate::odbc::ffi::HostConnectionTester`, and `:1523-1529` constructs it
    inside the Win32 window procedure, hard-coding the concrete driver tester
    even though `DialogModel::test_connection` (`:384-405`) already takes a
    `&mut dyn ConnectionTester` seam.
  - Rule: `docs/adr/0003-odbc-object-model.md:110-122` — the FFI layer stays
    thin, and "the domain never depends on an `ffi/` module". #474 applied the
    same rule to the connect entrypoints.
- Problem: the #474 refactor left the setup dialog's Test path behind in the
  adapter. It re-implements allocation and teardown that `ffi/allocation.rs`
  already owns (two copies to keep aligned as the alloc/free gates change), and
  it makes `setup_engine/dialog.rs` depend on an `ffi/` module — the exact
  reverse dependency ADR 0003 §4 forbids. The `ConnectionTester` seam is
  bypassed by each production caller of the dialog
  (`sdk/src/odbc/connect.rs:605` and `setup/src/config_dsn.rs:89`).
- Smallest fix: move `HostConnectionTester` and its
  `allocate_test_connection`/`free_test_*` helpers into
  `sdk/src/odbc/connect.rs` (reusing `handles` allocation and the existing
  `SQLFreeHandle` teardown), drop the `ffi/mod.rs:34` re-export, and pass a
  `Box<dyn ConnectionTester>` into `Win32Dialog::new` from
  `sdk/src/odbc/connect.rs` and `setup/src/config_dsn.rs`.
- Scope: one PR in `sdk/src/odbc/{connect,ffi/connection,ffi/mod}.rs`,
  `sdk/src/setup_engine/dialog.rs`, and `setup/src/config_dsn.rs`, plus tests.
  No behavior change; the Test button still runs one connect on an explicit
  click.
- Queued as: `arch-f16-connection-test-orchestration` — branch
  `feat/connection-test-orchestration`, lane 1 (the pending
  `fix/sql-odbc-ver-open-connection` also edits
  `sdk/src/odbc/ffi/connection.rs`). Evidence re-verified at `cda15480`; the
  task goal carries the current `file:line`.
- Status: open. Classification: documented-rule violation (ADR 0003 §4) plus
  duplication.

### F17 — low — duplicated OAuth2 acquisition branch in `connect_forwarded`

- Evidence: `sdk/src/odbc/connect.rs:407-424` (`Selection::Family(OAuth2)`) and
  `:440-462` (`Selection::OAuth2Acquire`) contain the same
  `auth::oauth2_material(&explicit, <provider>, allow_interactive, Some(cancel))`
  call, the same `cache_key`/`refresh_context` assignment, and the same error
  handling; only the provider source differs (`provider.as_ref()` versus
  `Some(&provider)`). At the later #477 tip (`3b22541a`) the same two calls sit
  at `sdk/src/odbc/connect.rs:413` and `:458`; the duplication is unchanged.
- Problem: two copies of the acquisition arm must stay aligned as consent,
  cancel, and cache-key behavior changes; a fix in one arm can silently miss
  the other.
- Smallest fix: extract one helper
  `acquire_oauth2(dbc, parsed, provider, allow_interactive, cancel)` returning
  the material, cache key, and refresh context, and call it from both arms.
- Scope: one PR in `sdk/src/odbc/connect.rs` plus a unit test; judgment call.
- Queued as: `arch-f17-oauth2-acquire-helper` — branch
  `feat/oauth2-acquire-helper`, lane 1 (it shares `sdk/src/odbc/connect.rs`
  with F16). Evidence re-verified at `cda15480`: the two arms are at
  `sdk/src/odbc/connect.rs:411-428` and `:448-470`.
- Status: open. Classification: judgment call (duplication).

### F18 — low — crate-wide test-time suppression of `undocumented_unsafe_blocks` in the setup DLL

- Evidence: `setup/src/lib.rs:10` —
  `#![cfg_attr(test, allow(clippy::undocumented_unsafe_blocks))]`. The
  workspace denies the lint (`Cargo.toml:30-31`), and `setup` is a workspace
  member, so `cargo clippy --workspace --all-targets` would lint its tests. All
  27 setup unsafe operations already carry a `// SAFETY` comment (`ffi.rs` 14,
  `installer.rs` 10, `config_dsn.rs` 2, `confirm.rs` 1), so the suppression
  currently hides nothing; it only removes the compiler's signal for future
  test code.
- Problem: a crate-wide suppression is broader than any current need and
  contradicts the repository's "every unsafe block carries an auditable SAFETY
  comment" convention (`Cargo.toml:26-28`). This is the same class as prior F9.
- Smallest fix: delete the crate attribute; the existing blocks are documented.
  If a specific test ever needs an exception, use an item-scoped, commented
  `#[allow]` like `sdk/src/transport.rs:298`.
- Scope: one PR in `setup/src/lib.rs`; `cargo clippy --workspace --all-targets
  -- -D warnings` is the verification.
- Queued as: `arch-f18-setup-unsafe-lint` — branch `feat/setup-unsafe-lint`,
  lane 2. Evidence re-verified at `cda15480` (`setup/src/lib.rs:10`).
- Status: open. Classification: judgment call (lint hygiene).

## Prior findings status (F1–F12)

Every prior ID is re-verified against `c83a601b`. None regressed, and no ID was
renumbered, reused, or dropped.

| ID | Status | Current evidence |
|---|---|---|
| F1 | fixed — PR #307 | Notification-only frees take the fixed 1 s `TEARDOWN_TIMEOUT` (`sdk/src/odbc/ffi/env.rs:27`), shared `notify_free_stmt` (`ffi/statement.rs:114`), and `release_connection` (`ffi/connection.rs:864`). |
| F2 | fixed — PR #310 | `DiagSink::set_warning` stores `SQL_SUCCESS_WITH_INFO`, `set` keeps `SQL_ERROR` (`sdk/src/odbc/diag.rs:69-96`); record-return tests present. |
| F3 | fixed — PR #308 | `transport_applied_fate` includes `Server` (`sdk/src/error.rs:210-215`); `sdk/src/ipc/grpc.rs:454-476` maps only the contained-panic `Internal`/`FailedPrecondition` to `Server`; no shutdown. |
| F4 | withdrawn (2026-12-09) | `docs/adr/0002-ipc-concurrency-cancellation.md:223` still defines cancellation as advisory; the original operation finishes with `HY008`. Not re-opened. |
| F5 | fixed — PR #309 | Only `CommandSpec::parse_absolute` remains (`sdk/src/platform.rs:1120`); its sole caller is `sdk/src/setup_engine/provider.rs:204`; no relative parsing or `resolve_program`. |
| F6 | fixed — PR #315 | `sdk/abi-tests/tests/` is split into nine domain files plus `tests/common/mod.rs`; per-test symbol rebinding remains, which was the accepted resolution. |
| F7 | fixed — PR #402 | Acquisition carries the DBC host-work cancel window (`sdk/src/odbc/auth.rs:1095,1195,1230`), checked before the POST and at the frame/retry boundaries (`sdk/src/sidecar.rs:269-293,326-334`); one whole-exchange deadline plus a cancel-observing WinHTTP watchdog (`sdk/src/platform/winhttp.rs:74-96`); cancel test at `sidecar.rs:1546`. |
| F8 | fixed — PR #403 | `TokenCache` caps at `protected_store::MAX_ENTRIES` (64) and prunes idle flights (`sdk/src/oauth/cache.rs:413-450`); `DiscoveryCache` the same (`sdk/src/oauth/discovery.rs:26,203-240`); bound tests present. |
| F9 | fixed — PR #405, closed out #423 | No module-wide `allow(dead_code)` in `sdk/src/oauth/`; `OAuth2Config::is_confidential` is gone; only the documented contrasts remain (`platform/winhttp.rs:15`, item-scoped `transport.rs:298`). |
| F10 | fixed — PR #399, #420 | `New-DmProvisioning`/`Remove-DmProvisioning` are the one tracked path (`scripts/test-dm.ps1:412,516,436,441,480-482,544-546`), used by both lifecycle and `SetupSmoke` (`:570,673,751,792`); `-SelfTest` covers the throwaway root (`:854-993`). |
| F11 | fixed — PR #400, #422 | The stage block is `.github/actions/stage-binaries` and the conformance step is `.github/actions/sample-conformance`; `ci.yml:244,285,440,475,505` call them. Sample jobs stay literal so required contexts report. |
| F12 | rejected (prior) | `sdk/src/odbc/ffi/statement.rs` remains one domain module (7,394 lines), permitted by ADR 0003 and D16; F6 concerned the ABI *test* file. Not re-filed. |

### Historical IDs from the superseded ledger (do not reuse)

The 2026-12-04 ledger used F13 and F14; both were fixed before the current
ledger began. Their IDs stay retired so a reader never confuses a new finding
with an old one.

- **F13** (no aggregate parameter-size cap): fixed —
  `sdk/src/odbc/convert/parameter.rs:88-121` accumulates each encoded
  `Parameter` and rejects the request past `MAX_MESSAGE_SIZE`.
- **F14** (`SQL_DIAG_RETURNCODE` after a warning-only success): fixed —
  `sdk/src/odbc/diag.rs:82-96` records `SQL_SUCCESS_WITH_INFO`.

## Disputed — human decision required

None this round. All four findings were accepted by both agents, and no high or
medium finding was disputed, rejected, or proposed for withdrawal.

## Withdrawn (low, with evidence)

None this round. F4 (2026-12-09) remains withdrawn; the withdrawal and its ADR
0002 §5 evidence are recorded in the prior-findings table above.

## Rejected (non-actionable)

None this round. F12 (prior) remains rejected for the reason in the table above.

## Accepted by design (not findings)

- **Advisory cancellation** — ADR 0002 §5 and the phase-7 implementation-status
  note; the host's statement-cancel no-op and the server's late-result discard
  follow it (F4). F7 concerned the separate host-side acquisition window.
- **Setup Win32 adapters beside the engine** — `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` are the accepted
  exception to the `platform.rs` rule (ADR 0005 decision 13).
- **Cross-language sample duplication** — accepted by the prior audit; the
  shared `crates/flex-odbc-server` prevents a second server implementation.
- **`sdk/src/odbc/ffi/statement.rs` as one domain module** — ADR 0003/D16 allow
  a per-domain module; prior F12 was rejected. F6 concerned the ABI *test*
  file, not this module.
- **Registry/locking invariants** — re-verified: the registry is never held
  across an object lock or I/O, and fetch releases the result lock across the
  round trip.
- **Documentation drift** — stale prose and export-count text remain tracked in
  `docs/architecture/doc-code-audit.md`; they are not re-filed here. The F15
  rule contradiction is filed because it is a normative, path-scoped contract,
  not ordinary prose.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; the
  `Internal`-status consequence was resolved by F3.

## Code-map corrections and non-filed drift

- `docs/architecture/code-map.md` said "Each test binary runs one test so
  process-global variables cannot race." That is false for most binaries (for
  example `test-harness/tests/auth_wire.rs` has 18 tests); the actual safety is
  `--test-threads=1` in `scripts/test.ps1` plus `EnvGuard`. The snapshot is
  corrected in place; no finding.
- `sdk/abi-tests/exported-symbols.txt:8` still names the deleted
  `sdk/abi-tests/tests/exports.rs`; recorded in `docs/deferred.md`.
- `setup/src/lib.rs:5` says the setup path "never opens a window and never
  spawns a sidecar". Read in context, the sentence is scoped to the *headless*
  setup path, so it is not drift; the ConfigDSN dialog's Test button is an
  explicit click, as ADR 0005 qualifies.
- `samples/java-sample/pom.xml:12-13` sets compiler source/target 17 while
  CLAUDE.md names JDK 21. This is consistent (build with the JDK 21 toolchain,
  target 17), not drift.
- `.claude/agents/architecture-evaluator.md` still names the pre-rename
  `sdk/src/setup/dialog.rs`; recorded in `docs/deferred.md` because the queue
  brief cannot write under `.claude/`.

## Suggested order

Ranked by structural impact, not effort:

1. **F15** (medium) — the normative rules now contradict the shipped
   `SQLBindParameter` behavior; every agent reads them. Needs an interactive
   `.claude/` edit.
2. **F16** (medium) — the last #474-shaped layering inversion plus duplicated
   allocation/teardown in the adapter.
3. **F17** (low) — one duplicated credential-acquisition arm.
4. **F18** (low) — an unnecessary crate-wide test lint suppression.
