# Agreed architecture findings

Current state (2026-12-14): the architecture audit ran against `origin/main` @
`98983e42` (#610; the tree includes the Java H2/sample chain, the portable query
fixture, `S4` constant-time token comparison, the queue
triage/architect-recovery/conflict-repair tooling, and the F16/F19/F21 fixes).
While it ran, #609 (Java `CsvBackend` removal) and #611 (D54–D58 rule apply)
landed, so every finding is re-verified against `4b2f09a0` (#611). Carried from
the 2026-12-14 ledger (F1–F21), **one finding remains open** — F15 (medium),
reduced by #611 to one residual wire bullet — and **three closed this run** —
F16, F19, and F21, fixed by #597, #601, and #603. Four new findings were
evaluated: **F22–F25 are accepted (low)**. Nothing is disputed.

- Counts: **1 carried open** (F15), **3 closed this run** (F16, F19, F21),
  **4 new** (F22–F25), **0 disputed**, **0 withdrawn this run**.
  Cumulative: **17 fixed, 2 withdrawn, 1 rejected, 5 accepted-open.**
- Intake: `7-arch-findings-intake-r5-20261214` re-verified F22–F25 at
  `origin/main` (`68013557`) and queued each as one task; F15 stays
  interactive-only because its fix edits `.claude/rules/`, which a
  non-interactive lane cannot write. Counts: **4 queued, 1 skipped**. See
  "Intake — queue mapping" below.
- Audit date: 2026-12-14. Audit-start base: `98983e42` (`origin/main` at run
  start, #610); re-verified at `4b2f09a0` (#611). Prior audit base:
  `b86ae758` (#587). Branch `feat/architecture-audit-r5-20261214`.
- Inputs: `docs/architecture/code-map.md` (cartographer refresh at `98983e42`)
  and `docs/architecture/design-review.md` (evaluator; new findings F22–F25),
  both re-checked against `4b2f09a0`. They are git-ignored snapshots; this file
  is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified F15 and F22–F25 in
  code (`file:line`), accepting all four new findings and confirming F15 is
  still open. After #611 landed, F15 was re-scoped to its one residual wire
  bullet. No finding was disputed, so no second counter-round ran. Nothing
  requires a human decision.
- Role note: the queue brief permits only `task-tester`, `task-coder`, and
  `task-reviewer` children. The cartographer and evaluator stages therefore ran
  as read-only `task-tester` instances against the same briefs; the architect
  ran the counter-round and wrote this deliverable, and one `task-reviewer`
  reviews the committed diff. No implementation code changed.
- Line numbers below are at base `4b2f09a0` (#611); #609/#611 did not touch
  `sdk/`, `test-harness/`, `scripts/`, or the two Java files behind F25, so the
  F22–F25 cites are unchanged from the audit-start tree.
- No source code, test, spec, baseline, or configuration changed in this task.
  Each accepted finding maps to one reviewable change through the normal roles.
  Rule and agent-definition drift is recorded in `docs/deferred.md`.

These are findings, not a rewrite plan. Each is scoped to one reviewable change.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F15 | medium | specification drift / documented-rule violation | #611 fixed the count, output-parameter, C-target, and sample-backend drift; the normative wire rule still omits the parameter direction field (`input_output_type`/`OutputParameter`) | `.claude/rules/wire-protocol.md`, `scripts/check-docs-export-surface.ps1` |
| F22 | low | dead-code suppression (judgment call) | A module-wide `#![allow(dead_code)]` in `platform/winhttp.rs` hides real dead code; the repo uses item-scoped allows | `sdk/src/platform/winhttp.rs` |
| F23 | low | test-design correctness / documented-rule violation | The harness ANSI execute path sends UTF-8 `as_bytes()` where the rule requires the active code page (CP_ACP) | `test-harness/src/query_baseline_replay.rs`, `test-harness/src/dm/query.rs` |
| F24 | low | test coverage (judgment call) | The shared privileged DM provisioning helper has no self-test beyond `-EnsureIniRoot` | `scripts/dm-provisioning.ps1`, `scripts/test-dm.ps1` |
| F25 | low | comment convention / documented-rule violation | Two Java comments carry "legacy" history wording | `samples/java-sample/.../backend/SidecarBackend.java`, `.../backend/H2QueryFixtureCoverageTest.java` |

### F15 — medium — normative wire rule still omits the parameter direction (reduced by #611)

#611 (`4b2f09a0`, D54–D58) applied most of this finding in the main session:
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
- Status: open (medium). Carried from round 4, reduced by #611.
- Not queued — operator-applied: the residual `.claude/rules/wire-protocol.md:53`
  edit is a sensitive deliverable, so no lane task can apply it. The exact
  before/after text is already in `docs/agent-changes/rules-doc-sweep.md`
  §16–§17; apply it together with `scripts/check-docs-export-surface.ps1:251-257`
  adding `.claude/rules/` to `$CountFiles`. The 2026-12-12 `docs/deferred.md`
  F15 entry should be narrowed when it is next touched.

### F22 — low — module-wide dead-code suppression in production host code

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
- Status: open (low).
- Queued as `arch-f22-winhttp-dead-code`, branch
  `feat/winhttp-scoped-dead-code`, lane 1.

### F23 — low — harness ANSI execute path encodes UTF-8, not the active code page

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
- Status: open (low).
- Queued as `arch-f23-harness-ansi-codepage`, branch
  `fix/harness-ansi-codepage`, lane 2.

### F24 — low — shared DM provisioning helper lacks a mutating-path self-test

- Evidence: `scripts/dm-provisioning.ps1:91` (`New-DmRegistryProvisioning`),
  `:196` (`Remove-DmRegistryProvisioning`), and `:226-244`
  (`Test-DmRegistryProvisioningClean`) are now the single implementation behind
  `scripts/test-dm.ps1` and `scripts/perf.ps1` (F19). The flags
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
- Status: open (low).
- Queued as `arch-f24-dm-provision-selftest`, branch
  `fix/dm-provisioning-selftest`, lane 1.

### F25 — low — history wording in Java comments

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
- Status: open (low).
- Queued as `arch-f25-java-comment-wording`, branch
  `feat/java-comment-convention`, lane 2.

## Intake — queue mapping (2026-12-14)

`7-arch-findings-intake-r5-20261214` re-verified each accepted finding at
`origin/main` (`68013557`) and mapped every accepted, actionable,
still-reproducing one. F15's residual fix edits `.claude/rules/`, which a
non-interactive lane cannot write, so it stays operator-applied. F22–F25 all
reproduce and each became exactly one queue task.

| ID | Disposition | Task / branch / lane |
|---|---|---|
| F22 | Queued | `arch-f22-winhttp-dead-code` — `feat/winhttp-scoped-dead-code` — lane 1 |
| F23 | Queued | `arch-f23-harness-ansi-codepage` — `fix/harness-ansi-codepage` — lane 2 |
| F24 | Queued | `arch-f24-dm-provision-selftest` — `fix/dm-provisioning-selftest` — lane 1 |
| F25 | Queued | `arch-f25-java-comment-wording` — `feat/java-comment-convention` — lane 2 |
| F15 | Not queued — operator-applied | residual rule-direction text in `docs/agent-changes/rules-doc-sweep.md` §16–§17 plus the `scripts/check-docs-export-surface.ps1:251-257` `.claude/rules/` scan |

Counts: **4 queued, 1 skipped** (F15, operator-applied sensitive deliverable).
All four tasks are pending on their lane with no `depends_on` edge and no
cycle, confirmed with `queue-runner.ps1 -Status`. F25 sits on lane 2 because
lane 2 already owns the in-flight `samples/java-sample/` tasks
(`java-h2-arbitrary-sql`, `java-catalog-identity`, `java-power-bi-gaps`,
`java-power-bi-demo`), whose `touches` cover its two files, so
`docs/queue-lanes.md` keeps them on the same lane; F23 is test-harness
test-device code, which the same file keeps on lane 2. No source, test, spec,
baseline, or configuration changed in this task.

## Prior findings status (F1–F21)

Every prior ID is re-verified against `4b2f09a0` (#611). None regressed into a
new finding, and no ID was renumbered, reused, or dropped. F16, F19, and F21
closed this run; F15 remains open (see above).

| ID | Status | Current evidence |
|---|---|---|
| F1 | fixed — PR #307 | Notification-only frees take the central 1 s `TEARDOWN_TIMEOUT` (`sdk/src/odbc/handles/mod.rs:39`), used by `handles/connection.rs:90` and `ffi/statement.rs:127`. |
| F2 | fixed — PR #310 | `DiagSink::set_warning` stores `SQL_SUCCESS_WITH_INFO` (`sdk/src/odbc/diag.rs:82-90`); record tests `:177-207`. |
| F3 | fixed — PR #308 | `transport_applied_fate` includes `Server` (`sdk/src/error.rs:210-213`); `sdk/src/ipc/grpc.rs:467-477` maps `FailedPrecondition` and handler-panic `Internal` to `Server`. |
| F4 | withdrawn (2026-12-09) | `docs/adr/0002-ipc-concurrency-cancellation.md:204,223` still defines cancellation as advisory; not reopened (see non-filed drift). |
| F5 | fixed — PR #309 | Only `CommandSpec::parse_absolute` remains (`sdk/src/platform.rs:1120`); sole production caller `sdk/src/setup_engine/provider.rs:204`. |
| F6 | fixed — PR #315 | `sdk/abi-tests/tests/` is nine behavior files plus `export_table.rs` and `tests/common/`; per-test symbol rebinding remains (accepted). |
| F7 | fixed — PR #402 | DBC host-work cancel window (`sdk/src/odbc/auth.rs:1115-1202`); WinHTTP whole-exchange deadline plus cancel-observing watchdog (`sdk/src/platform/winhttp.rs:74-96,189-194`); 30 s handshake (`sdk/src/sidecar.rs:508`). |
| F8 | fixed — PR #403 | `TokenCache` and `DiscoveryCache` bounded (`sdk/src/oauth/cache.rs:422`, `sdk/src/oauth/discovery.rs:26,223`). |
| F9 | fixed — PR #405, #423 | No module-wide `allow(dead_code)` under `sdk/src/oauth/`. The earlier "only `transport.rs:298`" was globally inaccurate; the `winhttp.rs:15` allow is new F22, not a regression of F9. |
| F10 | fixed — PR #399, #420 | `test-dm.ps1` wrappers (`:637,687`) delegate to the shared helper (see F19); `-SelfTest` at `:1873,1926`. Holds for the DM tier. |
| F11 | fixed — PR #400, #422 | The stage block is `.github/actions/stage-binaries` and the conformance step `.github/actions/sample-conformance`; `ci.yml:268,313,475,513,546` call them. |
| F12 | rejected (prior) | `sdk/src/odbc/ffi/statement.rs` remains one domain module, permitted by ADR 0003 and D16; F6 concerned the ABI *test* file. Not refiled. |
| F13 | fixed | Aggregate parameter-size cap: `sdk/src/odbc/convert/parameter.rs:265-271` accumulates `encoded_len` and rejects past `MAX_MESSAGE_SIZE`. |
| F14 | fixed | Warning-only success records `SQL_SUCCESS_WITH_INFO` (`sdk/src/odbc/diag.rs:82-96,104`). |
| F15 | open (medium), reduced by #611 (`4b2f09a0`) | #611 fixed the count, output-parameter, C-target, and sample-backend drift; the residual is the directionless `Parameter` bullet at `.claude/rules/wire-protocol.md:53` versus `proto/statement.proto:52-57,62`, plus the export guard not scanning `.claude/rules`. See F15. |
| F16 | fixed — PR #597 (`42f53dae8564`) | `sdk/src/odbc/connect.rs` imports no `ffi::` item; `ffi/mod.rs` no longer re-exports `alloc_env`/`release_connection`; `connect.rs:800` `env.establish_sidecar()`, `:899` `dbc.release()`, `:908` `env.dissolve(env_handshake_deadline())`. ADR 0003 §4 (`docs/adr/0003-odbc-object-model.md:120-132`) holds. |
| F17 | fixed — PR #503 (`896db730`) | One helper `sdk/src/odbc/connect.rs:627-639`, called at `:487,528`; `auth.rs:1134` is a distinct function (name collision only). |
| F18 | fixed — PR #493 (`caa4a830`) | `setup/src/lib.rs` no longer carries the crate-level `allow(clippy::undocumented_unsafe_blocks)`; the blocks keep their `// SAFETY` comments. |
| F19 | fixed — PR #601 (`e9dd7f6ac3a1`) | `scripts/dm-provisioning.ps1` is the single implementation; `scripts/test-dm.ps1:86` and `scripts/perf.ps1:48` dot-source it and keep only tier wrappers/path constants. The missing mutating-path self-test is new F24. |
| F20 | withdrawn (2026-12-14) | Perf mock/sidecar mirroring is the layout the phase-0 spec suggests; do not reopen (see Withdrawn). |
| F21 | fixed — PR #603 (`90d7e93d24ed`) | `sdk/src/odbc/convert/to_c.rs:112-144` `default_c_type` maps the SQL-side `SQL_INTERVAL_*` constants; test `default_target_resolves_interval_sql_types` `:432-456`. |

### Historical IDs from the superseded ledger (do not reuse)

The 2026-12-04 ledger used F13 and F14; both were fixed before the current
ledger began. Their IDs stay retired so a reader never confuses a new finding
with an old one. Both remain fixed (see the table above).

## Disputed — human decision required

None this round. F15 is accepted open (medium) and was not contested; F22–F25
were accepted by the counter-round. No high or medium finding is disputed, so
no human decision is required.

## Withdrawn (low, with evidence)

- **F20 — duplicated perf phase scaffolding between the mock and sidecar
  workloads — withdrawn 2026-12-14 by the evaluator.** `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333`
  explicitly *suggests* "a `src/sidecar/` module mirroring `src/mock/` ...
  `workload.rs` (the 11 phases), and `PHASES`", and the implemented mirror
  matches that convention record. The two phase lists legitimately differ (16
  vs 11), and the shared helpers already live in the imported modules, so a
  dedup is a spec change first, not a defect.
- **F4 — host-side statement-cancel no-op — withdrawn 2026-12-09.** Prior
  withdrawal stands: `docs/adr/0002-ipc-concurrency-cancellation.md:223` defines
  cancellation as advisory (see F4 in the table).

## Rejected (non-actionable)

None this round. F12 (prior) remains rejected for the reason in the table
above.

## Accepted by design (not findings)

- **Advisory cancellation** — ADR 0002 §5 and the phase-7 implementation-status
  note; the host's statement-cancel no-op and the server's late-result discard
  follow it (F4).
- **Setup Win32 adapters beside the engine** — `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` are the accepted
  exception to the `platform.rs` rule (ADR 0005 decision 13).
- **Cross-language sample duplication** — accepted by the prior audit; the
  shared `crates/flex-odbc-server` prevents a second server implementation.
- **`sdk/src/odbc/ffi/statement.rs` as one domain module** — ADR 0003/D16 allow
  a per-domain module; prior F12 was rejected. F6 concerned the ABI *test* file.
- **Perf mock/sidecar mirroring layout** — the `src/sidecar/` module is the
  layout `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333`
  suggests; F20 was withdrawn.
- **Registry/locking invariants** — re-verified: the registry is never held
  across an object lock or I/O, and fetch releases the result lock across the
  round trip.
- **Documentation drift** — stale prose remains tracked in
  `docs/architecture/doc-code-audit.md` and `docs/deferred.md`; #611 corrected
  the export-count text. They are not refiled here. F15 is the exception
  because the two `.claude/rules` files are a normative, path-scoped contract,
  not ordinary prose.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; the
  `Internal`-status consequence was resolved by F3.

## Code-map corrections and non-filed drift

- `docs/architecture/code-map.md` was refreshed at `98983e42` (693 lines; 14
  sections) and re-verified at `4b2f09a0`. It records the F16/F19/F21 fixes,
  `#598` portable query fixture, `#602`/`#605` Java coverage, the `S4`
  constant-time token compare, and #609's Java `CsvBackend` removal. The export
  count is 92 (30 wide), matching `sdk/abi-tests/exported-symbols.txt` and
  `DEVELOPMENT.md:390-391`; the snapshot is git-ignored and is not committed.
- `.claude/agents/architecture-evaluator.md:39` still names the pre-rename
  `sdk/src/setup/dialog.rs`; the module is `sdk/src/setup_engine/dialog.rs`.
  Recorded in `docs/deferred.md` (2026-12-12) with the apply proposal at
  `docs/agent-changes/architecture-evaluator-setup-path.md`.
- `scripts/check-docs-export-surface.ps1:251-257` does not scan
  `.claude/rules/`; #611 corrected the count to 92/30, but the guard still
  cannot catch future drift. This is part of the F15 residual.
- `docs/deferred.md` D54–D58 and D77/D81 were marked resolved by #611; the
  2026-12-12 F15 entry still lists the four original drift classes and should
  be narrowed to the residual wire bullet when next touched.
- Two `acquire_oauth2` functions (`sdk/src/odbc/connect.rs:627-639` wrapper and
  `sdk/src/odbc/auth.rs:1134` engine) share a name across layers — a grep
  hazard, not a defect; rename when next touched.
- `docs/adr/0002-ipc-concurrency-cancellation.md:204` says a statement cancel
  is no longer an advisory no-op while `:223` says cancellation is advisory;
  F4 stays withdrawn, but the ADR owner should reconcile the sentence.
- `.github/workflows/ci.yml:552-554` says the DM perf job "is the only job on
  the nightly cron", but the `changes` job also runs on the nightly event
  (skips the scan, `:17-18`). Prose only.

## Suggested order

Ranked by structural impact, not effort:

1. **F15** (medium, docs-only, interactive) — #611 fixed the count,
   output-parameter, C-target, and sample-backend drift; finish the wire
   `Parameter` direction bullet and add `.claude/rules/` to the export guard.
2. **F23** (low, test-design correctness) — guard or CP_ACP-encode the harness
   ANSI execute path before a non-ASCII case can silently mis-encode.
3. **F24** (low, test coverage) — add a self-test for the shared privileged DM
   provisioning create/refuse/remove/clean cycle.
4. **F22** (low, no runtime effect) — replace the module-wide `allow(dead_code)`
   with item-scoped allows.
5. **F25** (low, cosmetic) — reword the two Java "legacy" comments.

Nothing above is roadmap-deferred; F12 stays rejected and F4/F20 stay
withdrawn.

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
| 1.3 | already tracked — F12 rejected | — |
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
| X2 | accepted (low) — normative rule drift | operator-applied |

### G1-1 — low — transport runs OAuth and creates SQLSTATEs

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
  "the DBC branch avoids this" claim is false and is corrected under G1-5.
- Fix shape: `Sidecar` speaks envelopes only; move refresh/retry to
  `odbc::auth::RetryPolicy` called from `Environment::request_with_refresh`;
  clone only when `refresh.is_some() && supports_auth_refresh()`; move SQLSTATE
  creation to the ODBC layer. Tasked with 3.3.

### G1-2 — medium — the execute path installs the IRD before the cursor can fail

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

### G1-3 — medium — diagnostics carry one record with no backend detail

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

### G1-4 — high — the deadline starts after the round-trip slot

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

### G1-5 — high — cancel misses queued and need-data statements and rejects "finished first"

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

### G1-6 — medium — the server never learns the deadline and keeps cancelled work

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

### G1-7 — medium — one runtime and a pipe-style thread chain per environment

- Defect: each transport builds a multi-thread tokio runtime; the reader/writer
  threads and `request_id` routing remain from the pipe model; each request
  body is cloned twice.
- Evidence: `grpc.rs:86-91`; `sidecar.rs:831-856`;
  `handles/channel.rs:380-399`; `grpc.rs:377`; `sidecar.rs:332`.
- Fix shape: process-wide `OnceLock<Runtime>` with a small fixed worker count;
  `block_on(timeout(deadline, client.call(req)))`; remove the sender/receiver
  split and the per-environment runtime. Tasked with 1.2.

### G1-8 — high — DECIMAL(38) cannot cross the wire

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

### G1-9 — medium — bracket rewriting hits every dialect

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

### G1-10 — medium — pages and requests have no byte budget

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
  `docs/performance/agreed-findings.md:309-310` (P6) requires a wide-table page
  to confirm the byte bound before a budget is added.
- Fix shape: `uint32 max_bytes` on `FetchRequest`/`ExecuteRequest`/
  `ExecDirectRequest` (next free fields) plus a protocol default/max for
  `max_rows = 0`; size `max_rows` from the ARD; reserve envelope/query
  overhead so a host-built request can never exceed 64 MiB. The
  oversize-request half is cross-cutting G1-X1.

### G1-11 — low — version pinning and an ad-hoc capability list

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

### G1-X1 — high — a host-built oversize request kills the environment

- Defect: the aggregate parameter cap compares parameter bytes to
  `MAX_MESSAGE_SIZE` before the query and envelope are added; the resulting
  `Protocol` error is raised inside the writer loop, which treats it as a dead
  transport.
- Evidence: `convert/parameter.rs:642-654`; `ipc/grpc.rs:365-370`;
  `sidecar.rs:945-956`.
- Impact: a large parameter set can make the driver unusable for every
  connection under the HENV until the app reallocates it. The memory ledger M1
  records the peak-memory side, not this fatal path.
- Fix shape: reserve the envelope/query overhead (or check the final
  `Request::encoded_len` before enqueue) and return a request-level
  `22001`/`HY000` without stopping the transport. Tasked with G1-10.

### G1-X2 — low — the normative wire rule is stale on page size and value kinds

- Defect: `.claude/rules/wire-protocol.md:87` says `PAGE_SIZE`, 100 rows; code
  is 500 since #727. `:80-81` lists the `Value` kinds without `date`/`time`
  (`proto/row.proto:8,9`). `docs/deferred.md:3992` also says "PAGE_SIZE (100)".
- Impact: the path-scoped rule is the normative contract a coder or tester
  follows; F15 already establishes that rule drift is a finding, and a lane
  cannot write `.claude/`.
- Disposition: operator-applied (same constraint as F15); no lane task. The
  edits are the two lines in the rule and the stale historical sentence in
  `deferred.md`.

### Accepted by design

- **1.1 wire types in the domain** — ADR 0003 §3
  (`docs/adr/0003-odbc-object-model.md:103-106`): behavior objects own the
  protobuf payloads; `ResultSet`/`Cursor` keep `Page`/`Row`/`Cell`.
  Correction: `SqlValue` and `DescriptorRecord` are host models; the gap is
  only a result-set row/column layer. A `ColumnMeta`/`RowBatch` refactor
  reverses this decision and is not tasked.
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
  share the slot) is real but is the decision.
- **3.2 a fatal transport error is not reopened** — the fatal mapping and
  no-reopen are pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:75-118` and ADR 0007
  (`:396-400`). Correction: in tonic 0.14.9 a message-size overflow is
  `OutOfRange`, not `Internal`; the fatal outcome is unchanged. The real gap is
  that an ordinary wide page or oversize request reaches the limit, tasked as
  G1-10/G1-X1.
- **X3 no wire kind for an unmappable backend type** — `proto/row.proto:18-21`
  makes the nine `Value` kinds the contract and a family mismatch a protocol
  error; a backend type outside the nine must map to one of them. A typed
  interval/opaque kind is a feature, not a defect.

### Already tracked

- **1.3 domain logic in `ffi/statement.rs`** — F12 was rejected (ADR 0003 §4
  and D16 allow a per-domain FFI module);
  `docs/architecture/agreed-findings.md:226`. No new task.
- **3.4 registry check-then-act** — `docs/deferred.md:5726` ("Parent teardown
  is not locally atomic") plus CLAUDE.md's Driver Manager gate. The verifier's
  wider window (`ffi/allocation.rs:111-131` checks, then `Connection::release`
  does two sidecar round trips before `registry.rs:216` re-checks) is a
  refinement of the same record, not a new defect.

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
- `10-wire-evolution` — 4.3, 3.2 trigger, G1-X1 (and `max_rows = 0`).
- `10-wire-evolution` — 2.2 (and the `DiagSink` return-code split).
- `pending SQL-rewrite grouping (topic 06)` — 4.2 (bracket false positive only).
- `10-wire-evolution` — 4.4 (`buf breaking` only).
- Operator-applied: G1-X2. Not queued: 1.1, 1.3, 2.3, 2.4, 3.1, 3.2
  (mechanism), 3.4, X3.

Counts: **13 accepted** (11 review findings + 2 cross-cutting), **6 accepted
by design**, **2 already tracked**, **0 wholly refuted**, **7 sub-claims
corrected**, **2 ADR decisions needed**.

Consolidation note (scheduler, 2026-12-16, final): after the owner asked for fewer gate/CI runs, every finding from this intake and the performance intake is grouped into four subsystem PRs: `10-call-lifetime` (deadline, cancel, server slot, install atomicity), `10-wire-evolution` (wide decimal, page byte budget, multi-record diagnostics, schema guard), `10-transport-runtime`, and `10-read-path-cost`. The two tasks that had been claimed mid-flight were killed and folded into the first two. The bracket-context fix is held for the SQL-rewrite safety task from the security intake.


