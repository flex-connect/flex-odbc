# Agreed architecture findings

Current state (2026-12-14): the architecture audit was re-run against
`origin/main` @ `b86ae758` (#587; the tree includes the Java H2 epic, the
nightly DM perf job, and queue tooling). Carried from the 2026-12-12 ledger
(F1–F18), **two findings remain open** — F15 (medium) and F16 (medium) — and
**two closed this run** — F17 and F18, fixed by #503 and #493. Three new
findings were evaluated: **F19 (medium) and F21 (low) are accepted**, and
**F20 (low) was withdrawn** by the evaluator on new evidence. Nothing is
disputed.

- Counts: **2 carried open** (F15, F16), **2 closed this run** (F17, F18),
  **3 new** (F19, F20, F21), **0 disputed**, **1 withdrawn this run** (F20).
  Cumulative: **14 fixed, 2 withdrawn, 1 rejected, 4 accepted-open.**
- Intake (2026-12-14, re-verified at `ef8eada4`): **3 queued**, **1 skipped**.
  Queued F16 → `arch-f16-connect-domain-ffi` (`feat/connect-domain-ffi`, lane 1),
  F19 → `arch-f19-dm-provisioning-helper` (`fix/dm-provisioning-helper`, lane 1),
  and F21 → `arch-f21-default-c-type-interval` (`feat/default-c-type-interval`,
  lane 1). Skipped F15: the completed `7-rules-doc-sweep` already delivered the
  applyable `.claude/rules` proposal at `docs/agent-changes/rules-doc-sweep.md`,
  and applying it is an interactive main-session step a lane cannot run.
- Audit date: 2026-12-14. Base commit: `b86ae758` (`origin/main` at audit
  start). Prior audit base: `c83a601b` (2026-12-12). Branch
  `feat/architecture-audit-20261214`.
- Inputs: `docs/architecture/code-map.md` (cartographer refresh at this
  commit) and `docs/architecture/design-review.md` (evaluator; new findings
  F19–F21). Both are git-ignored snapshots; this file is the tracked
  deliverable.
- Reconciliation: one cartographer counter-round re-verified every finding and
  the two reopened priors in code (`file:line`), accepting F15, F16, F19, and
  F21 (as low naming drift) and disputing F20. The evaluator's single reply on
  F20 withdrew it on new evidence; the second counter-round introduced no new
  findings and is a hard stop. Nothing is disputed and no human decision is
  required.
- Role note: the queue brief permits only `task-tester`, `task-coder`, and
  `task-reviewer` children. The cartographer and evaluator stages therefore
  ran as read-only `task-tester` instances against the same briefs; the
  architect resolved the F21 interval question against the ODBC specification,
  performed the counter-round, and wrote this deliverable. No implementation
  code changed.
- Line numbers below are at base `b86ae758`.
- No source code, test, spec, baseline, or configuration changed in this task.
  Each accepted finding maps to one reviewable change through the normal roles.
  Rule and agent-definition drift is recorded in `docs/deferred.md`.

These are findings, not a rewrite plan. Each is scoped to one reviewable change.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F15 | medium | specification drift / documented-rule violation | The normative `.claude/rules` still contradict shipped output-parameter, C-target, sample-backend, and export-count behavior | `.claude/rules/odbc-behavior.md`, `.claude/rules/wire-protocol.md` |
| F16 | medium | layering / placement (ADR 0003 §4) | #501 moved the connection-test orchestrator, but `odbc/connect.rs` now imports `ffi::alloc_env`/`ffi::release_connection`, so the domain still depends on `ffi/` | `sdk/src/odbc/connect.rs`, `sdk/src/odbc/ffi/mod.rs`, `sdk/src/odbc/ffi/{env,connection}.rs` |
| F19 | medium | duplication (privileged tooling) | #587 duplicated HKLM/HKCU Driver Manager provisioning between `perf.ps1` and `test-dm.ps1` | `scripts/perf.ps1`, `scripts/test-dm.ps1` |
| F21 | low | naming drift (judgment call) | `default_c_type` matches SQL type codes against `SQL_C_INTERVAL_*` names; the values coincide in ODBC 3.x, so it is correct but misnamed | `sdk/src/odbc/convert/to_c.rs` |

### F15 — medium — normative `.claude/rules` still contradict shipped behavior

The original output-parameter claim still holds and the drift is broader this
round. #502 (`80acaabc`) changed only `docs/agent-changes/rules-doc-sweep.md`
(the proposal) and `docs/deferred.md`; it touched no `.claude/` file, so no
rule text changed. The proposal self-describes as "proposal only; not applied".

- Evidence (current rule text vs code):
  - Output/input-output parameters are still declared unsupported:
    `.claude/rules/odbc-behavior.md:332-335` ("`SQL_PARAM_INPUT` is the only
    implemented kind ... `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT` ...
    `HYC00`") and `:348` still describe a directionless
    `repeated Parameter { number, sql_type, value }`; `.claude/rules/wire-protocol.md:53-54,57`
    likewise, with no `OutputParameter`/`supports_output_parameters` in the
    file. Code accepts all three kinds and rejects only the streamed ones at
    `sdk/src/odbc/ffi/statement.rs:1646-1653`; capability gates at
    `:300,349,966,1015`; write-back at `sdk/src/odbc/convert/parameter.rs:1263-1359`;
    wire shape at `proto/statement.proto:47-65` and `proto/driver.proto:97,111,199`.
  - The C-target matrix is stale: `.claude/rules/odbc-behavior.md:336` and
    `:619-620` still list `SQL_C_NUMERIC`/`GUID`/`BINARY` and the interval C
    types as "known-but-deferred ... `HYC00`", but
    `sdk/src/odbc/convert/to_c.rs:92-96` implements NUMERIC, GUID, BINARY, and
    the interval targets (`docs/deferred.md:3796-3805` records the NUMERIC
    resolution).
  - Export count: `.claude/rules/odbc-behavior.md:492` says "89 exported
    symbols, 30 wide"; the tree has 92
    (`sdk/abi-tests/exported-symbols.txt`, `DEVELOPMENT.md:390`), and the
    guard `scripts/check-docs-export-surface.ps1:251-257` does not scan
    `.claude/rules/`, so it cannot catch this.
  - Sample backend: `.claude/rules/wire-protocol.md:155` still says "the three
    samples are CSV-backed ... fail ... if it is unset"; the Java sample now
    defaults to H2 (`DEVELOPMENT.md:267-268,837-838`).
- Problem: these two `.claude/rules` files are the path-scoped **normative**
  contract every agent loads when it reads a matching file. They now tell
  agents that output/input-output binds, several C targets, and non-CSV sample
  defaults are unsupported, while the code ships them. A coder or tester
  following the rule would revert or mis-test the feature. This violates
  CLAUDE.md's "comments/docs describe current behavior" and the rule-first
  precedence.
- Smallest fix: update the `SQLBindParameter` bullet to accept
  `SQL_PARAM_INPUT`/`_INPUT_OUTPUT`/`_OUTPUT` (keeping the streamed kinds
  `HYC00`) and describe the capability-gated execute and write-back; add
  `input_output_type`, `OutputParameter`, `output_parameters`, and
  `supports_output_parameters` to the wire bullet and the directionless
  `repeated Parameter` sentence; correct the C-target `HYC00` lists, the "89
  exported symbols" count, and the CSV-only sample sentence.
- Scope: one reviewable change to `.claude/rules/{odbc-behavior,wire-protocol}.md`;
  these require an interactive session because a queue task cannot write under
  `.claude/` (`docs/deferred.md`, entry of 2026-12-12, to be extended with the
  C-target, count, and sample sentences). The stale
  `docs/architecture/doc-code-audit.md:99` row can ride the same change.
- Classification: documented-rule violation. Counter-round: accepted.
- Status: open. Skipped by intake (not queued): the completed
  `7-rules-doc-sweep` already delivered the applyable `.claude/rules` proposal
  at `docs/agent-changes/rules-doc-sweep.md`, and applying it is an interactive
  main-session step that a non-interactive lane cannot run.

### F16 — medium — the ADR 0003 §4 reverse dependency survived the fix

#501 (`438a523d`) fixed the placement and the alloc/free duplication:

- `HostConnectionTester` and its helpers moved to
  `sdk/src/odbc/connect.rs:770-921`; it delegates to `alloc_connect` (`:851`),
  `connect` (`:877`), `release_connection` (`:901`), and `dissolve` (`:910`).
- `sdk/src/setup_engine/dialog.rs:144,521-535` now takes
  `Box<dyn ConnectionTester>`, and both production callers inject it
  (`sdk/src/odbc/connect.rs:708-711`, `setup/src/config_dsn.rs:13,92`).
- `sdk/src/odbc/ffi/mod.rs` no longer re-exports `HostConnectionTester`;
  `sdk/src/odbc/ffi/connection.rs` no longer contains it.

But the rule the finding cites is not satisfied:

- `sdk/src/odbc/connect.rs:32-33` has
  `use super::ffi::{alloc_env, release_connection};`, used at `:802`
  (`alloc_env(&env)`) and `:901` (`release_connection(&dbc)`).
- The adapter was changed to expose them: `sdk/src/odbc/ffi/mod.rs:33`
  (`pub(crate) use connection::release_connection;`) and `:40`
  (`pub(crate) use env::alloc_env;`) — neither exists at `438a523d^`, so #501
  added them.
- `docs/adr/0003-odbc-object-model.md:132` is explicit: "Sidecar operation-reply
  mapping lives in `sdk/src/odbc/response.rs`, which both the domain and
  adapter layers use, so **the domain never depends on an `ffi/` module**."

So the dependency moved from `setup_engine/dialog.rs` into `odbc/connect.rs`
rather than disappearing, and the adapter now re-exports its internals so the
domain can reach them. Both helpers are `#[cfg(windows)]` and `pub(crate)`,
which changes the blast radius, not the fact. The strongest counterargument is
that `alloc_env`/`release_connection` are behavior helpers, not exports, and
the domain merely reuses them; the ADR sentence decides against that reading,
so the finding stands unless the ADR is amended.

- Smallest fix: move the env-handshake orchestration (`sdk/src/odbc/ffi/env.rs:39`
  `alloc_env`) and the session teardown (`sdk/src/odbc/ffi/connection.rs:860`
  `release_connection`) into the domain (for example `odbc/connect.rs` or
  `handles`) and have `ffi/env.rs`/`ffi/allocation.rs` call them, or inline the
  `handles`-level teardown in the Test path. No behavior change.
- Scope: one PR in `sdk/src/odbc/{connect.rs,ffi/{env,connection,mod}.rs}`, plus
  the existing unit and `test-harness/tests/setup_connection_tester.rs` coverage.
- Classification: documented-rule violation (ADR 0003 §4). Counter-round:
  accepted.
- Status: open (partially fixed by #501). Prior evidence for the adapter
  placement no longer holds; the refreshed evidence is the inversion at
  `connect.rs:33`. Queued as `arch-f16-connect-domain-ffi`
  (`feat/connect-domain-ffi`, lane 1); re-verified at `ef8eada4`.

### F19 — medium — duplicate privileged Driver Manager provisioning in two scripts

- Evidence:
  - `scripts/perf.ps1:79-230`: `New-PerfProvisioning` (`:82`),
    `Remove-PerfProvisioning` (`:165`), and the survivor check (`:200-208`)
    write HKLM `SOFTWARE\ODBC\ODBCINST.INI` (`:85`) and HKCU
    `SOFTWARE\ODBC\ODBC.INI` (`:86`), track every created key/value, and refuse
    a pre-existing registration (`:80-81`).
  - `scripts/test-dm.ps1:634-820`: the same hive/key/value set (`:634-636`)
    with `New-DmProvisioning` (`:654`) and `Remove-DmProvisioning` (`:758`),
    each tracking what it created.
  - The new spec records the copy: `docs/test-specs/phase-0/perf-dm-nightly.md:40-42,71-76`
    says perf provisioning is "modeled on `scripts/test-dm.ps1`". The perf
    tool's registry module only looks up; `set_value`/`delete_tree`
    (`tools/perf/src/dm/registry.rs:327-385`) are `#[cfg(test)]`.
- Problem: two independent implementations of a privileged registration and a
  rollback list. A change to the ODBCINST/ODBC.INI shape, the elevation check,
  or cleanup ordering must land twice; drift can leave HKLM/HKCU residue on the
  elevated nightly runner, which is exactly the class F10 removed when it made
  `test-dm.ps1` the single tracked path. #587 added the second copy.
- Smallest fix: extract one dot-sourced helper (for example
  `scripts/dm-provisioning.ps1`) with the provisioning, cleanup, and survivor
  check, and call it from both `test-dm.ps1` and `perf.ps1`; keep each script's
  tier-specific defaults/wrapper.
- Scope: one PR in `scripts/{test-dm,perf}.ps1` plus the new helper and the
  `perf-dm-nightly.md` note.
- Classification: judgment call (duplication), with F10's accepted resolution
  as direct precedent. Counter-round: accepted (same hives, key/value set, and
  cleanup model; differences are tier switches, not the registry algorithm).
- Status: open. Queued as `arch-f19-dm-provisioning-helper`
  (`fix/dm-provisioning-helper`, lane 1); re-verified at `ef8eada4`.

### F21 — low — `default_c_type` matches SQL type codes against C interval identifiers

- Evidence: `sdk/src/odbc/convert/to_c.rs:106-140` documents this as "The
  appendix's default C type for a concise SQL type" and is called with
  `column.type_code` (`:77-86`), yet the interval arms at `:125-137` are
  `SQL_C_INTERVAL_*`. ODBC 3.x pairs each interval SQL identifier with a
  matching interval C identifier, and in this tree the SQL interval ids
  (`sdk/src/odbc/convert/types.rs:43-55`) and the C interval ids (`:80-92`) are
  both 101–113, so the match is behaviorally correct; unit tests assert those
  values (`:250,262`).
- Problem: the SQL-to-C default map is written in the C namespace and silently
  relies on the two namespaces sharing values (they legitimately do in ODBC
  3.x). A reader can mistake an SQL-code switch for a C-target switch, and a
  search for `SQL_INTERVAL_*` misses this mapping. There is no correctness bug
  today; the finding is readability and naming drift, not a live defect. The
  evaluator's conditional escalation to high is resolved: the values coincide,
  so the interval C targets are reachable.
- Smallest fix: use the `SQL_INTERVAL_*` constants in `default_c_type`; add one
  test that an interval SQL column resolves through `SQL_C_DEFAULT` to the
  matching C interval target.
- Scope: one PR in `sdk/src/odbc/convert/to_c.rs` plus a unit test.
- Classification: judgment call (naming drift). Counter-round: accepted as low
  (naming only).
- Status: open. Queued as `arch-f21-default-c-type-interval`
  (`feat/default-c-type-interval`, lane 1); re-verified at `ef8eada4`.

## Prior findings status (F1–F18)

Every prior ID is re-verified against `b86ae758`. None regressed into a new
finding, and no ID was renumbered, reused, or dropped. F17 and F18 closed this
run; F15 and F16 remain open (see their sections above).

| ID | Status | Current evidence |
|---|---|---|
| F1 | fixed — PR #307 | Notification-only frees take the fixed 1 s `TEARDOWN_TIMEOUT` (`sdk/src/odbc/ffi/env.rs:27`), shared `notify_free_stmt` (`ffi/statement.rs:109`, deadline `:127`), and `release_connection` (`ffi/connection.rs:860`, deadline `:867`). |
| F2 | fixed — PR #310 | `DiagSink::set_warning` stores `SQL_SUCCESS_WITH_INFO`, `set` keeps `SQL_ERROR` (`sdk/src/odbc/diag.rs:69-90`); record-return tests at `:177-207`. |
| F3 | fixed — PR #308 | `transport_applied_fate` includes `Server` (`sdk/src/error.rs:210-215`); `sdk/src/ipc/grpc.rs:448-469` maps `FailedPrecondition` and the handler-panic `Internal` to `Server`, other `Internal` stays a protocol error. |
| F4 | withdrawn (2026-12-09) | `docs/adr/0002-ipc-concurrency-cancellation.md:223` still defines cancellation as advisory; the original operation finishes with `HY008`. Not re-opened (see drift note on `:204`). |
| F5 | fixed — PR #309 | Only `CommandSpec::parse_absolute` remains (`sdk/src/platform.rs:1120`); sole production caller `sdk/src/setup_engine/provider.rs:204`; no relative parsing or `resolve_program`. |
| F6 | fixed — PR #315 | `sdk/abi-tests/tests/` is nine behavior files plus `export_table.rs` and `tests/common/mod.rs`; per-test symbol rebinding remains (accepted). |
| F7 | fixed — PR #402 | DBC host-work cancel window (`sdk/src/odbc/auth.rs:1106,1120,1331`); WinHTTP whole-exchange deadline plus cancel-observing watchdog (`sdk/src/platform/winhttp.rs:74-96,189-194`); 30 s handshake (`sdk/src/sidecar.rs:508`). |
| F8 | fixed — PR #403 | `TokenCache` caps at `protected_store::MAX_ENTRIES` (`sdk/src/oauth/cache.rs:422`), `DiscoveryCache` the same (`sdk/src/oauth/discovery.rs:26,223`); bound tests present. |
| F9 | fixed — PR #405, #423 | No module-wide `allow(dead_code)` under `sdk/src/oauth/`; only the item-scoped `#[allow(dead_code)]` at `sdk/src/transport.rs:298`. |
| F10 | fixed — PR #399, #420 | `New-DmProvisioning`/`Remove-DmProvisioning` are the tracked DM path (`scripts/test-dm.ps1:654,758`), used by lifecycle and `SetupSmoke`; `-SelfTest` at `:2166`. Holds for the DM tier; the new second provisioning path is F19. |
| F11 | fixed — PR #400, #422 | The stage block is `.github/actions/stage-binaries` and the conformance step is `.github/actions/sample-conformance`; `ci.yml:268,313,475,513,546` call them. |
| F12 | rejected (prior) | `sdk/src/odbc/ffi/statement.rs` remains one domain module, permitted by ADR 0003 and D16; F6 concerned the ABI *test* file. Not re-filed. |
| F13 | retired — fixed | Aggregate parameter-size cap: `sdk/src/odbc/convert/parameter.rs:236-276` accumulates `encoded_len` and rejects past `MAX_MESSAGE_SIZE`. |
| F14 | retired — fixed | Warning-only success records `SQL_SUCCESS_WITH_INFO` (`sdk/src/odbc/diag.rs:82-96,104`). |
| F15 | still open (medium) | Rule files still contradict shipped output-parameter, C-target, sample-backend, and export-count behavior; #502 added only a proposal. See F15. |
| F16 | still open (medium), partially fixed by #501 | Placement and alloc/free duplication fixed, but `odbc/connect.rs:32-33` now imports `ffi::alloc_env`/`ffi::release_connection` (re-exported at `ffi/mod.rs:33,40`), so the ADR 0003 §4 reverse dependency survived. See F16. |
| F17 | fixed — PR #503 (`896db730`) | One helper `sdk/src/odbc/connect.rs:629-641`, called from both arms at `:489-498` and `:530-539`; the prior duplication is gone. A non-finding name collision with `auth.rs:1134` is noted below. |
| F18 | fixed — PR #493 (`caa4a830`) | `setup/src/lib.rs` no longer carries `#![cfg_attr(test, allow(clippy::undocumented_unsafe_blocks))]`; the 4-line crate attribute was removed and the blocks keep their `// SAFETY` comments. |

### Historical IDs from the superseded ledger (do not reuse)

The 2026-12-04 ledger used F13 and F14; both were fixed before the current
ledger began. Their IDs stay retired so a reader never confuses a new finding
with an old one. Both remain fixed (see the table above).

## Disputed — human decision required

None this round. F20 was the only contested finding and the evaluator withdrew
it on new evidence, so no high or medium finding is disputed.

## Withdrawn (low, with evidence)

- **F20 — duplicated perf phase scaffolding between the mock and sidecar
  workloads — withdrawn 2026-12-14 by the evaluator.** The evaluator filed it
  as low: `tools/perf/src/mock/workload.rs:309-396,609-657` and
  `tools/perf/src/sidecar/workload.rs:193-258,466-514` share
  `phase_handshake`/`connect`/`prepare`/`execute` and `one_env_cycle`, with the
  sidecar module importing the shared helpers (`sidecar/workload.rs:18-21`).
  New evidence retired it: `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333`
  explicitly *suggests* "a `src/sidecar/` module mirroring `src/mock/` —
  `workload.rs` (the 11 phases), and `PHASES`", and the implemented mirror
  matches that convention record. The two phase lists legitimately differ
  (16 vs 11), and the shared constants already live in the imported helpers, so
  a dedup refactor is a spec change first, not a defect. The cartographer
  disputed the classification; the evaluator proposed the withdrawal.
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
  layout `docs/test-specs/phase-0/java-sidecar-perf-target.md:331-333` suggests;
  the shared phase functions already live in the imported helpers, so the
  mirror is by design (F20 was withdrawn).
- **Registry/locking invariants** — re-verified: the registry is never held
  across an object lock or I/O, and fetch releases the result lock across the
  round trip.
- **Documentation drift** — stale prose and export-count text remain tracked in
  `docs/architecture/doc-code-audit.md` and `docs/deferred.md`; they are not
  re-filed here. F15 is the exception because the two `.claude/rules` files are
  a normative, path-scoped contract, not ordinary prose.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; the
  `Internal`-status consequence was resolved by F3.

## Code-map corrections and non-filed drift

- `docs/architecture/code-map.md` omits `sdk/src/test_certs.rs` (test-only TLS
  material) and the Java `model/QuerySelection.java`. The map's open question on
  the export count is closed in favor of 92 (`sdk/abi-tests/exported-symbols.txt`,
  `DEVELOPMENT.md:390`); the snapshot is git-ignored and is not committed.
- `.claude/agents/architecture-evaluator.md:39` still names the pre-rename
  `sdk/src/setup/dialog.rs`; the module is `sdk/src/setup_engine/dialog.rs`.
  Recorded in `docs/deferred.md` with the apply proposal at
  `docs/agent-changes/architecture-evaluator-setup-path.md`.
- `scripts/check-docs-export-surface.ps1:251-257` does not scan `.claude/rules/`,
  so the "89 exported symbols" drift in `odbc-behavior.md:492` is unguarded;
  noted in the extended F15 `docs/deferred.md` entry.
- Two `acquire_oauth2` functions (`sdk/src/odbc/connect.rs:629` wrapper and
  `sdk/src/odbc/auth.rs:1134` engine) share a name across layers — a grep
  hazard, not a defect; rename when next touched.
- `samples/java-sample/.../backend/SidecarBackend.java:33` calls the
  two-argument `connect` default a "(legacy path)"; CLAUDE.md's comment
  convention excludes history wording. Cosmetic.
- `docs/adr/0002-ipc-concurrency-cancellation.md:204` says a statement cancel
  is no longer an advisory no-op while `:223` says cancellation is advisory;
  F4 stays withdrawn, but the ADR owner should reconcile the sentence.
- `.github/workflows/ci.yml:552-554` says the DM perf job "is the only job on
  the nightly cron", but the `changes` job also runs on the nightly event
  (skips the scan, `:17-18`). Prose only.

## Suggested order

Ranked by structural impact, not effort:

1. **F16** (medium) — the one documented-rule violation that survived its own
   fix; remove the `connect.rs -> ffi/` import by moving the two helpers into
   the domain.
2. **F15** (medium) — normative rules contradict output parameters, the
   C-target matrix, the H2 default, and the export count; needs the interactive
   `7-rules-doc-sweep` apply, extended with the new sentences.
3. **F19** (medium) — privileged DM provisioning is now duplicated by #587;
   fold it into one helper as F10 did.
4. **F21** (low) — SQL/C interval namespace naming in the default-C-type map;
   use the `SQL_INTERVAL_*` constants and add one test.
