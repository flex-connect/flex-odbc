# Agreed security findings

Current state (2026-12-26): the second security audit run is complete. It
audited base `64fbc701` (HEAD `b04edd78`, branch `chore/audit-2026-12-26`) and
accepted **four new findings — SEC006–SEC009** (1 medium, 3 low), with **0 rejected,
2 disputed scope questions (SEC007, SEC009), 0 withdrawn** this round. Prior findings
SEC001–SEC005 were re-verified: SEC002, SEC003, SEC004 are fixed; SEC001 and SEC005 were open at that run
(SEC005 fixed 2026-12-30; SEC001 closed 2026-12-31). The
2026-12-27 Grok review reconciliation
(`.local/grok-reviews/06-security-resilience-review.md`, Pass 6 re-run at
`8bda09a2`) added **five findings — SEC010–SEC014** (1 high, 1 medium, 3 low); see
the reconciliation section at the end.

- Counts: **2 carried open (SEC001, SEC005), 1 closed this run (SEC002), 4 new (SEC006–SEC009),
  2 disputed at intake (SEC007 resolved 2026-12-30, SEC009 resolved 2026-12-30), 0
  withdrawn, 0 rejected; 5 Grok-reconciliation findings (SEC010–SEC014: 0 open;
  SEC014 accepted by owner decision 2026-12-31).**
  Cumulative: 14 `SEC` findings — 0 open, 13 fixed
  (SEC001, SEC002, SEC003, SEC004, SEC005, SEC006, SEC007, SEC008, SEC009, SEC010, SEC011, SEC012, SEC013), 1 accepted by
  owner decision (SEC014). Header form: **14 accepted, 0 rejected, 0 disputed, 0
  withdrawn.**
- Owner decisions (2026-12-27): SEC007 — ADR 0042 replaces the admin-only-tree
  requirement: check the immediate-parent and ancestor directory DACLs with the
  accepted-principal rule (including `TrustedInstaller`), and hold the
  executable and immediate-parent handles through `CreateProcessW`. SEC009 — add `cargo deny` for
  `fuzz/Cargo.toml` in CI; no NuGet/Maven CI scans; confirm the Dependabot
  security-updates setting and record the residual gap. SEC001 — record #6 and #26
  as documented deviations; operator reads the dismissal metadata; do not widen
  the policy. SEC005 — run bare `cargo deny check` in CI.
- Owner decision (2026-12-31): SEC014 — keep the current Dependabot minor/patch
  auto-merge policy (owner decision 2026-12-10, PR #392); no workflow change;
  record the decision and rationale in `docs/security-review.md`.
- Audit date: 2026-12-26. Base commit: `64fbc701` (HEAD `b04edd78`, branch
  `chore/audit-2026-12-26`).
- Inputs: `docs/security/security-map.md` (cartographer refresh) and
  `docs/security/security-review.md` (evaluator, findings SEC006–SEC009 and
  prior-finding re-verification). Both are git-ignored snapshots; this file is
  the tracked deliverable. Policy source: `docs/security-review.md` including
  its five-point checklist, automated checks, and approved-false-positive table
  (2026-12-12 test-only rows and the 2026-12-13 perf-tool row), plus the
  `CodeQL test-only alerts` section of `docs/queue-lanes.md`.
- Dismissed-alert evidence: `.\scripts\codeql-alerts.ps1 -State dismissed
  -Format Json` and `gh api --paginate 'repos/flex-connect/flex-odbc/code-scanning/alerts?state=dismissed&per_page=100'`
  were denied in this lane; no live API result was obtained. The prior ledger
  records **48** dismissed alerts, numbers `1`–`33` and `89`–`103` (27
  `rust/cleartext-logging`, 21 `rust/hard-coded-cryptographic-value`). Every
  one is reported as **absent from the API result**, not as zero alerts; #103
  is present in the prior record (`tools/perf/src/lib.rs:60`, the approved
  perf-tool row; current sink `tools/perf/src/lib.rs:66-73`). No alert was
  dismissed or un-dismissed by this audit.
- Reconciliation: one cartographer counter-round re-verified SEC006–SEC009 and the
  prior-finding statuses in code (`file:line`). It **accepted SEC006–SEC009**; SEC007 and
  SEC009 remain human-decision scope questions. It corrected two evaluator
  citations: `sdk/src/odbc/convert/parameter/mod.rs:893,1071` are direct
  `String::from_utf16_lossy` calls, not `read_wide_string` call sites; and
  "all other G6 fixed" is not exact (SEC054 argv, SEC057 cancel-before-policy,
  SEC049 browse residual, and SEC064 residual SEC007 remain). Nothing remained
  disputed as a finding, so the optional second counter-round was not used.
- Role note: this run spawned `security-cartographer` and `security-evaluator`
  directly. No implementation code, test, spec, baseline, or configuration
  changed.
- Line numbers below are at base `64fbc701` / HEAD `b04edd78` unless noted.

These are findings, not a rewrite plan. Each is scoped to one reviewable change
through the normal roles.

## Prior run (2026-12-14)

The first security audit run audited `origin/main` @ `b86ae758` and accepted
**five new low findings — SEC001–SEC005** — with **0 rejected, 0 disputed, 0
withdrawn**. There were no prior findings to carry; the ledger was seeded empty
on 2026-12-13. Branch `feat/security-audit-20261214`; base for the seeded
ledger `e5a2c97f`. Its dismissed-alert command
`.\scripts\codeql-alerts.ps1 -State dismissed -Format Json -OutFile target\codeql-dismissed.json`
returned 48 dismissed alerts; every one was named and re-read at its then
current location. The cartographer and evaluator stages ran as read-only
`task-tester` instances because that queue brief permitted only `task-tester`
children. Line numbers in the SEC001–SEC005 sections below are refreshed to the
2026-12-26 tree where the code moved.

## Queue intake (2026-12-14)

- Re-verified every accepted finding at current `origin/main` `6c09ec2f`: all
  five still reproduce, so none is `not-reproduced` and none was already
  covered by a queued task. `#588` shifted `scripts/queue-runner.ps1` line
  numbers, so the queued goals cite the current lines.
- Counts: **3 queued, 2 skipped (both operator-owned), 0 not-reproduced, 0
  already queued.** Each queued finding is one task, one PR, one reviewable
  change.
- Queued: **SEC002** (test coverage), **SEC003** (token zeroization), **SEC004**
  (constant-time compare), all on lane 1. Skipped: **SEC001** (an alert
  re-triage or documented-deviation decision) and **SEC005** (a policy
  prose-versus-CI-scope decision); both stay with the operator.

## Queue intake (2026-12-26)

- Accepted code finding to queue: **SEC006** (medium, `sdk/src/oauth/device.rs`).
  Ready-to-run `-AddTask` JSON and command are printed in the architect's
  report; `.local/queue/tasks.json` was not modified.
- Not queued: **SEC007** and **SEC009** (scope disputed; human decision), **SEC008**
  (operator-owned policy doc edit), **SEC001** and **SEC005** (operator-owned alert
  triage / policy-CI decision).

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| SEC001 | low | policy / audit-trail coverage | Dismissed alerts #6 and #26 fall outside every approved-false-positive class; the current classifier would refuse both | `scripts/queue-runner/delivery.ps1` dismissal policy, alert triage trail |
| SEC002 | low | test coverage | Two `Get-CodeQlAlertLocationClass` refusal paths (line past EOF, unresolved braces) have no `delivery-codeql-dismissal` self-test | `scripts/queue-runner/selftest.ps1` |
| SEC003 | low | token zeroization | The bearer token is copied into a plain heap `String` and session-lifetime `AsciiMetadataValue`, neither zeroized | `sdk/src/ipc/grpc.rs` |
| SEC004 | low | authentication / timing | The Rust shared server compares the bearer token with ordinary `str` equality, unlike the constant-time C#/Java peers | `crates/flex-odbc-server/src/config.rs` |
| SEC005 | low | documentation / CI drift | The policy says CI runs "the same scan", but CI's `cargo deny check` omits `bans` | `.github/workflows/ci.yml`, `docs/security-review.md` |
| SEC006 | medium | resilience / OAuth browser launch | Device-code `verification_uri_complete` is opened via `ShellExecuteW("open", url)` without scheme validation | `sdk/src/oauth/device.rs`, `sdk/src/platform/windows.rs` |
| SEC007 | low | launch trust / filesystem | Launch path trust checks the exe file DACL/SHA-256 only, not its parent folders | `sdk/src/config.rs`, `sdk/src/platform/security.rs` |
| SEC008 | low | policy drift | Policy fuzz-target list omits `sql_normalize` | `docs/security-review.md`, `.github/workflows/fuzz.yml` |
| SEC009 | low | supply chain | Detached `fuzz/Cargo.lock` and NuGet/Maven dependencies have no vulnerability/license scan | `Cargo.toml`, `.github/workflows/ci.yml`, `.github/dependabot.yml` |
| SEC010 | high | resilience / deadline handling | A gRPC `DeadlineExceeded` maps to fatal `IpcError::Protocol`, so a timed-out call shuts the session down | `sdk/src/ipc/grpc.rs`, `sdk/src/error.rs` |
| SEC011 | medium | launch trust / setup provider | `SetupProvider` exe is spawned with no DACL or SHA-256 check | `sdk/src/setup_engine/provider.rs`, `sdk/src/platform.rs` |
| SEC012 | low | OAuth / token-response field map | Reserved-name check omits `id_token`, so a sidecar can map `access_token` to `id_token` | `sdk/src/oauth/config.rs` |
| SEC013 | low | configuration / file read | `read_material` reads the whole token, cert, or key file with no size cap | `sdk/src/transport.rs` |
| SEC014 | low | supply chain / review policy | Dependabot minor/patch updates auto-merge after required checks with no human review | `.github/workflows/dependabot-auto-merge.yml` |

### Cumulative status (2026-12-26)

| ID | Status | Evidence |
|---|---|---|
| SEC001 | fixed (2026-12-31, task SEC001) — documented deviations recorded | `docs/security-review.md` "Documented deviations"; `docs/security/agreed-findings.md` SEC001 record; classifier `scripts/queue-runner/delivery.ps1:157-181,213-272` |
| SEC002 | fixed | `scripts/queue-runner/selftest.ps1:2932-2933`; loop `:2926-2937` |
| SEC003 | fixed | `sdk/src/ipc/grpc.rs:386-403`; tests `grpc.rs:1566,1582` |
| SEC004 | fixed | `crates/flex-odbc-server/src/config.rs:156-178`; tests `config.rs:364-389` |
| SEC005 | fixed (2026-12-30, task SEC005) | `.github/workflows/ci.yml:220` runs bare `cargo deny check`; `docs/security-review.md:37,46-48`; `deny.toml` no `[bans]`; `scripts/gate.ps1:1117` |
| SEC006 | fixed (2026-12-29, task SEC006) | `sdk/src/oauth/device.rs:220-227,396-405` `valid_verification_uri` gates the launch on both URIs being `https://` with no whitespace or control character; tests `:1498-1788` |
| SEC007 | fixed (2026-12-30, task SEC007) | `sdk/src/platform/security.rs:206-217` `check_launch_path_dacl_guard` checks path shape, executable reparse/final-path, file DACL, immediate parent (`PARENT_WRITE_MASK`, `:75`) and ancestors (`ANCESTOR_WRITE_MASK`, `:80`) and returns a `LaunchPathGuard` (`:182-192`) holding the executable and immediate-parent handles; `walk_dacl` (`:429`) skips inherit-only and non-access system ACEs; `SidBuffer` (`:738`) accepts `TrustedInstaller` (`is_accepted_sid`, `:758`); `check_launch_directory_dacl` (`:296`); `sdk/src/config.rs:782-838` `validate_launch_path`/`recheck_launch_path` return and drop the guard; `sdk/src/launcher.rs:1319-1331` `spawn` holds it across `spawn_child`; `sdk/src/platform/windows.rs:489` `handle_sha256` (re-exported at `sdk/src/platform.rs:48`); tests `security.rs:1126,1201,1263-1558,1636-1767`, `config.rs:3227-3340`, `launcher.rs:1759-1851`, `platform.rs:908-964` |
| SEC008 | fixed (2026-12-31, task SEC008) | `docs/security-review.md:53-57` lists `protobuf`, `config`, and `sql_normalize`; `fuzz/Cargo.toml:52-73` defines the three targets; `.github/workflows/fuzz.yml:48-49` runs `protobuf` |
| SEC009 | fixed (2026-12-30, task SEC009) | `.github/workflows/ci.yml:222-225` runs `cargo deny --manifest-path fuzz/Cargo.toml --config deny.toml check advisories licenses sources`; `fuzz/Cargo.toml:5` `license = "Apache-2.0"`; `deny.toml:27-32` scopes an NCSA exception to `libfuzzer-sys`; residual NuGet/Maven gap `SEC048-nuget-maven-dependency-scan-gap` (closed won't-do 2026-12-31: operator confirmed Dependabot security updates enabled; no license scan) |
| SEC010 | fixed (2026-12-28, task CMP025) | `sdk/src/ipc/grpc.rs:839` `map_status` maps `DeadlineExceeded` and tonic's timeout cancellation to `IpcError::Timeout`; tests `deadline_exceeded_maps_to_a_per_request_timeout` (`:2169`) and `a_server_expired_grpc_timeout_is_a_per_request_timeout` (`:1973`) |
| SEC011 | fixed (2026-12-29, task SEC011) | `sdk/src/setup_engine/provider.rs:277-309` `invoke` holds `check_launch_path_dacl_guard` across `Command::spawn()` and checks `SetupProviderSha256`; `sdk/src/platform/security.rs:108-134` guard; `sdk/src/config.rs:74,94,145,709-712,830-862,1010-1017` pin; tests `config.rs:1647-1775`, `security.rs:757-788`, `provider.rs:781-887` |
| SEC012 | fixed (2026-12-28) | `sdk/src/oauth/config.rs:122-163,1842`; fixtures `test-harness/tests/oauth_flows.rs`, `test-harness/tests/auth_wire.rs` |
| SEC013 | fixed (2026-12-28) | `sdk/src/transport.rs:623-651,736`; tests `:1316-1472`; fixture `test-harness/tests/read_material_cap.rs` |
| SEC014 | accepted by owner decision (2026-12-31, task SEC014) | `docs/security-review.md` "Dependency update policy"; `.github/workflows/dependabot-auto-merge.yml:20-33`; `.github/dependabot.yml:10-11,27-30,46-49` |

### SEC001 — low — two dismissed alerts fall outside every approved class

- Evidence (2026-12-26): `docs/security-review.md:70-78` (approved table plus
  "Any other rule or location is not covered"); classifier
  `scripts/queue-runner/delivery.ps1:157-181`; decision
  `scripts/queue-runner/delivery.ps1:213-272`. Alert #6 at
  `sdk/src/odbc/auth.rs:1620` classifies `shipped` (the current file is 258
  lines; the old line does not exist and no logging macro was found in
  `sdk/src/odbc/auth.rs` or `sdk/src/odbc/auth/*`). Alert #26 at
  `test-harness/src/bin/mock_sidecar.rs:7727` classifies `ambiguous`
  (`test-harness/src/bin/**` is not `test-harness/tests/**`,
  `sdk/abi-tests/tests/**`, `sdk/**`, or the perf-tool file; the single file
  is absent and the current tree has `test-harness/src/bin/mock_sidecar/mod.rs`
  and `handlers/*.rs`). The current decision code refuses both and empties the
  dismissal set (`delivery.ps1:244-266`; self-tests
  `scripts/queue-runner/selftest.ps1:2884-2939`). Prior evidence at 2026-12-14
  cited `scripts/queue-runner.ps1:2803-2826` and `:2906-2915`, now moved to
  `delivery.ps1`.
- Problem: both alerts were created 2026-12-11, before the 2026-12-12
  approval (their dismissal dates are unverified), and neither sits in an
  approved rule/path class. The code at both
  locations is benign: #6's recorded line is a function parameter and the file
  has no logging macro; #26 is a usage/IO `eprintln!` carrying no credential.
  This is a governance and audit-trail gap, not a live secret leak. Whether an
  earlier undocumented approval existed is not recoverable from the artifacts.
- Smallest proposed fix: re-triage #6 and #26 through the runner (the only
  alert mutator) under the current policy, or record them as documented
  deviations with this evidence once `docs/deferred.md` is free again; do not
  widen the policy.
- Scope: operator/runner alert triage plus one docs note. No source change.
  Status: **open**.
- Skipped (operator): the fix is an alert re-triage under the current policy
  or a documented-deviation decision, and an alert/standing-approval change is
  not a lane deliverable.
- **Status update (2026-12-26): still open.** Classification logic is
  unchanged; #6 and #26 remain outside every approved class. The live CodeQL
  API was denied in this lane, so the per-alert dismissal metadata is still
  unverified.
- **Decision (2026-12-27, owner).** Record #6 and #26 as documented deviations
  with this evidence (security ledger plus a short "documented deviations" note
  in `docs/security-review.md` below the approved table; no new table row, no
  policy widening). Re-triage through the runner is not achievable: the runner
  lists only `state=open` alerts (`delivery.ps1:297`) and has no reopen path;
  if reopened, both refuse (#6 `ambiguous` past EOF `delivery.ps1:176`; #26
  `ambiguous` path `delivery.ps1:169`) and any refusal empties the whole
  dismissal set (`:268-271`). Operator reads `dismissed_reason`,
  `dismissed_comment`, `dismissed_by`, `dismissed_at`, and
  `most_recent_instance.ref` for #6 and #26 and attaches them to the record;
  close SEC001 when that record exists. Evidence correction: with the current tree
  #6 classifies `ambiguous` (not `shipped`): `sdk/src/odbc/auth.rs` is 228
  lines, so line 1620 is past EOF (`delivery.ps1:176`); #26 is also `ambiguous`
  (`delivery.ps1:169`).
- **Documented deviations (2026-12-31, task SEC001).** Both alerts are recorded as
  documented deviations under the 2026-12-27 owner decision; the policy table
  is unchanged and no class is widened. Operator-supplied dismissal metadata
  from `gh api repos/flex-connect/flex-odbc/code-scanning/alerts/{6,26}`
  (2026-12-31):
  - Alert #6: rule `rust/cleartext-logging`, path `sdk/src/odbc/auth.rs`,
    line 1620, state `dismissed`, ref `refs/heads/main`, dismissed_by
    `xsgao-github`, dismissed_at `2026-12-11T05:48:20Z`, dismissed_reason
    `used in tests`, dismissed_comment "Test-only assertion, `#[cfg(test)]`
    module, or mock fixture; no production log sink. Test assertions that a
    secret is absent are retained."
  - Alert #26: rule `rust/cleartext-logging`, path
    `test-harness/src/bin/mock_sidecar.rs`, line 8273 (the earlier SEC001 record's
    7727 was wrong), state `dismissed`, ref `refs/heads/main`, dismissed_by
    `xsgao-github`, dismissed_at `2026-12-11T05:48:36Z`, dismissed_reason
    `used in tests`, dismissed_comment "Test-only assertion, `#[cfg(test)]`
    module, or mock fixture; no production log sink. Test assertions that a
    secret is absent are retained."
  - Both dismissals predate the 2026-12-12 approval of the test-only class by
    one day.
  - Current-tree evidence: #6's flagged test-only `panic!` moved to
    `sdk/src/odbc/auth/infer.rs:491` inside `#[cfg(test)] mod tests` (starts
    line 359) in the auth split (#785, `f5c75ce4`, 2026-12-18); the recorded
    `sdk/src/odbc/auth.rs:1620` no longer exists (`auth.rs` is 153 lines at
    this base, so line 1620 is past EOF and classifies `ambiguous`,
    `delivery.ps1:176`). #26's `test-harness/src/bin/mock_sidecar.rs` no
    longer exists (split into `mock_sidecar/mod.rs` and `handlers/` in #782,
    `f1bef384`, 2026-12-18); the flagged line was a test-only assertion inside
    `#[cfg(test)]`, and the path classifies `ambiguous` (`delivery.ps1:169`).
  - Re-triage through the runner remains unachievable: it lists only
    `state=open` alerts (`delivery.ps1:297`) and has no reopen path; if
    reopened, both refuse and any refusal empties the whole dismissal set
    (`delivery.ps1:268-271`).
- **Status (2026-12-31, task SEC001).** Closed — documented deviations recorded in
  this ledger and in `docs/security-review.md`; no policy widening.

### SEC002 — low — two refusal paths have no self-test

- Evidence: `scripts/queue-runner.ps1:2822` (`line` greater than the line
  count returns `ambiguous`), `:2823-2824` with
  `Test-RustLineInCfgTestModule` returning `$null` for an unbalanced brace
  (`:2780`) or an unclosed string/comment (`:2796`). The
  `delivery-codeql-dismissal` ambiguous loop `:6733-6742` covers line 0, an
  unreadable file, not-inside-`cfg(test)`, neither test path, and another ref,
  but not line-past-EOF and not the `$null` path. The `braces.rs` fixture
  `:6667-6674` is a positive string-brace case, not a null case.
- Problem: a regression that dismissed a stale-line or brace-unresolved
  `sdk/**` alert would not be caught by the self-test.
- Smallest proposed fix: add two cases to `delivery-codeql-dismissal` — an
  alert on a readable `sdk/src/*.rs` at `line > line count`, and an alert whose
  file has an unbalanced brace or open string — asserting `Dismiss` 0 and
  `Refusals` 1.
- Scope: one test-only PR to `scripts/queue-runner.ps1` (self-tests). Status:
  **open**.
- Queued as `sec-s2-codeql-refusal-selftests`, branch
  `fix/codeql-refusal-selftests`, lane 1.
- **Status update (2026-12-26): fixed.** The two missing refusal self-tests now
  exist: line past end of file (`scripts/queue-runner/selftest.ps1:2932`) and
  untrackable brace state (`:2933`), inside the ambiguous loop `:2926-2937`.
  The prior evidence no longer holds.

### SEC003 — low — bearer token copied into a non-zeroized String and session metadata

- Evidence: `sdk/src/ipc/grpc.rs:191`
  (`format!("Bearer {}", token.expose())`), `:244` (stored as
  `token: Option<AsciiMetadataValue>`), `:406` (inserted per request). Policy:
  `docs/security-review.md:14-17` requires bearer metadata in
  `Secret`/`Zeroize` types wiped on drop.
- Problem: after the plan token's `Secret<String>` zeroizes, the bearer value
  lives in a plain heap `String` dropped un-zeroized and in the transport
  state's `AsciiMetadataValue` for the session, neither wiped. The value is
  never logged or emitted; this is a narrow memory-residue gap.
- Smallest proposed fix: zeroize the intermediate `String` immediately after
  `AsciiMetadataValue::from_str`, and document the residual
  `AsciiMetadataValue` (a third-party type with no `Zeroize`) as an accepted
  limitation.
- Scope: one PR in `sdk/src/ipc/` with a unit test where practical. Status:
  **open**.
- Queued as `sec-s3-bearer-token-zeroize`, branch
  `feat/bearer-token-zeroize`, lane 1.
- **Status update (2026-12-16): closed by #595; task merged.** `token_metadata`
  now zeroizes the intermediate bearer `String` immediately after parsing
  (`sdk/src/ipc/grpc.rs:274-289`). The session-lifetime `AsciiMetadataValue`
  remains the documented accepted limitation; `set_sensitive(true)` on it and
  the other residue sites are folded into SEC015 of the Grok intake below.
- **Status update (2026-12-24, OOB fix):** the session-lifetime
  `AsciiMetadataValue` is now backed by a `Bytes` whose `Zeroizing` owner wipes
  the header bytes when the last clone drops (`sdk/src/ipc/grpc.rs`,
  `token_metadata`); `set_sensitive(true)` stays set.
- **Status update (2026-12-26): fixed (re-verified).** `bearer_metadata` uses
  `Bytes::from_owner(Zeroizing<Vec<u8>>)` and `token_metadata` wraps the value
  in `Zeroizing::new(value)` with `set_sensitive(true)`
  (`sdk/src/ipc/grpc.rs:386-403`); tests `grpc.rs:1566,1582`. The plain `String`
  and session `AsciiMetadataValue` are gone.

### SEC004 — low — Rust shared server bearer compare is not constant-time

- Evidence: `crates/flex-odbc-server/src/config.rs:97-101` (`token == self.0`)
  versus C# `samples/csharp-sample/src/Server/GrpcConfig.cs:93`
  (`CryptographicOperations.FixedTimeEquals`) and Java
  `samples/java-sample/.../server/GrpcConfig.java:121`
  (`MessageDigest.isEqual`).
- Problem: the Rust sidecar server validates the bearer token with a
  short-circuiting comparison, exposing a token-comparison timing channel,
  unlike its constant-time peers. Scope excludes the shipped
  `flex_odbc.dll`: `crates/flex-odbc-server` is used by
  `samples/rust-sample`, `test-harness`, and `tools/perf`.
- Smallest proposed fix: compare through a constant-time primitive (for
  example a fixed-length digest compare) inside `AuthToken::authorizes`.
- Scope: one PR in `crates/flex-odbc-server` plus a unit test. Status:
  **open**.
- Queued as `sec-s4-constant-time-bearer-compare`, branch
  `feat/constant-time-bearer-compare`, lane 1.
- **Status update (2026-12-16): closed by #604; task merged.**
  `constant_time_eq` folds every byte of an equal-length pair into one
  accumulator and tests once at the end (`crates/flex-odbc-server/src/config.rs:129-151`).
  The length early-return that remains is deliberate and documented in the doc
  comment; minted tokens are fixed 32 characters, so the review's 1.6 length
  item is Info, not a finding (SEC055).
- **Status update (2026-12-26): fixed (re-verified).** `AuthToken::authorizes`
  calls `constant_time_eq` (`crates/flex-odbc-server/src/config.rs:156-178`);
  tests `config.rs:364-389`. Ordinary `==` is gone.

### SEC005 — low — policy prose versus CI `cargo deny` scope

- Evidence: `docs/security-review.md:46-48` ("CI runs the same scan"); local
  gate `scripts/gate.ps1:83` runs bare `cargo deny check` (advisories, bans,
  licenses, sources); CI `.github/workflows/ci.yml:211` runs `cargo deny check
  advisories licenses sources`, omitting `bans`; `deny.toml` has no `[bans]`
  table.
- Problem: the policy statement is inaccurate. Practical impact is small
  because there is no `[bans]` configuration, so only the default bans lints
  differ, but the claim overstates CI coverage.
- Smallest proposed fix: run bare `cargo deny check` in CI, or narrow the
  prose to the explicit set; do not weaken the check.
- Scope: one PR touching either `ci.yml` or the policy sentence. Status:
  **fixed** (2026-12-30, task SEC005) — `.github/workflows/ci.yml:220` runs bare
  `cargo deny check`, matching the policy (`docs/security-review.md:37,46-48`)
  and the local gate (`scripts/gate.ps1:1117`); the prose is unchanged and a
  future `[bans]` table is picked up automatically.
- Skipped (operator): the resolution is a policy/CI-scope decision (run bare
  `cargo deny check` in CI or narrow the policy prose); either changes the
  security policy or CI scope and stays with the operator.
- **Status update (2026-12-26): still open.** `docs/security-review.md:37,46-48`
  still says `cargo deny check` covers bans and "CI runs the same scan";
  `.github/workflows/ci.yml:211` still runs `cargo deny check advisories
  licenses sources`; `deny.toml` has no `[bans]`; local gate
  `scripts/gate.ps1:83` runs bare `cargo deny check`.
- **Decision (2026-12-27, owner).** Run bare `cargo deny check` in CI
  (`.github/workflows/ci.yml:211`), matching the policy and the local gate
  (`scripts/gate.ps1:83`); `deny.toml` has no `[bans]` table today, so the
  change is one line and picks up a future `[bans]` table automatically. Do
  not narrow the prose.
- **Status (2026-12-27).** Decided — CI change pending.
- **Resolved (2026-12-30, task SEC005).** CI's `dependency_scan` job runs bare
  `cargo deny check` (`.github/workflows/ci.yml:220`), so advisories, bans,
  licenses, and sources are all checked and a future `[bans]` table is picked
  up automatically; the policy prose is unchanged.

### SEC006 — medium — OAuth device-code `verification_uri_complete` opened without scheme validation

- Evidence: `sdk/src/oauth/device.rs:220-224`
  (`runner.browser.launch(complete.expose())`); `sdk/src/oauth/device.rs:417-429`
  (`parse_authorization_response` accepts any non-empty string for
  `verification_uri` and `verification_uri_complete`); `sdk/src/oauth/browser.rs:29-31`
  (`SystemBrowser::launch` → `platform::open_browser`);
  `sdk/src/platform/windows.rs:663-699` (`ShellExecuteW("open", url)`).
- Problem: a malicious or compromised authorization server (or a
  sidecar-configured device endpoint) can return `file://`, `javascript:`, a
  UNC path, or an executable path; `ShellExecuteW("open", ...)` opens or
  executes it. Tests only use `https://` URLs (`sdk/src/oauth/device.rs:1357-1438`).
  The launch failure is ignored (`:220-223`), so the message box still shows
  the base URI and code, but the invalid URL has already been handed to the
  shell.
- Smallest proposed fix: validate `verification_uri_complete` (and
  `verification_uri`) is `https://` with no whitespace or control characters
  before `browser.launch`; skip the launch on invalid.
- Scope: one PR in `sdk/src/oauth/device.rs` (plus a unit test with a
  non-https `verification_uri_complete`). Status: **fixed** (2026-12-29, task
  SEC006) — `poll` validates both `verification_uri` and
  `verification_uri_complete` (`https://` ASCII case-insensitive, no whitespace
  or control character) before `browser.launch`; an invalid URI skips the
  launch silently with no error or SQLSTATE change, and
  `parse_authorization_response` acceptance is unchanged. Unit tests cover
  non-https complete and base URIs, whitespace/control characters, uppercase
  scheme, absent complete URI, no URI echo in errors, and parse acceptance in
  `sdk/src/oauth/device.rs`.
- Policy: violates the resilience lens ("OAuth device-code and loopback URLs
  are validated before opening a browser or sending a request");
  `docs/security-review.md` has no OAuth URL rule (judgment call).
- Queue: accepted code finding; ready-to-run `-AddTask` JSON and command are
  printed in the architect's report (not added to `.local/queue/tasks.json`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 H2 (matched; same
  finding, High in Grok's scale).

### SEC007 — low — launch path trust checks the exe file only, not its parent folders

- Evidence: `sdk/src/config.rs:750-775` (`validate_launch_path` checks
  absolute, exists, is_file, DACL, SHA-256); `sdk/src/config.rs:779-793`
  (`recheck_launch_path`); `sdk/src/platform/security.rs:108-118`
  (`check_launch_path_dacl` opens the file only); `security.rs:146-237`
  (`walk_dacl` walks file ACEs only); `sdk/src/launcher.rs:1225` (recheck at
  spawn, before `CreateProcessW` at `:1234`).
- Problem: a writable parent folder allows replacement with a file whose DACL
  passes (an attacker can set an ACE for the current user); without a SHA-256
  pin the replacement runs; with a pin, TOCTOU between the recheck and
  `CreateProcessW` remains.
- Smallest proposed fix: check the executable's parent directory DACL (and any
  user-writable ancestor) with the same `walk_dacl`, or require the exe under
  an admin-only directory.
- Scope: one PR in `sdk/src/config.rs` and `sdk/src/platform/security.rs` plus
  tests. Status: **fixed** (2026-12-30, task SEC007, ADR 0042) —
  `check_launch_path_dacl_guard` (`sdk/src/platform/security.rs:206-217`)
  validates the path shape (`normalize_launch_path`, `:326`), refuses a
  reparse point and a final path that resolves elsewhere
  (`check_launch_file_handle`, `:220`), checks the executable file DACL, walks
  the immediate parent (`PARENT_WRITE_MASK`, `:75`) and every ancestor to the
  volume root (`ANCESTOR_WRITE_MASK`, `:80`) holding each directory handle
  until the walk completes, and returns a `LaunchPathGuard` (`:182-192`)
  holding the executable and immediate-parent handles. `walk_dacl` (`:429`)
  skips inherit-only ACEs and non-access system ACE types; `SidBuffer` (`:738`)
  is 32 bytes and `is_accepted_sid` (`:758`) accepts `TrustedInstaller`.
  `check_launch_directory_dacl` (`:296`) is the single-directory check.
  `recheck_launch_path` (`sdk/src/config.rs:815-838`) returns the guard and
  hashes the held executable handle for `SidecarLaunchSha256`
  (`check_launch_path_sha256`, `security.rs:307`);
  `validate_launch_path` (`sdk/src/config.rs:782-809`) drops the guard after
  the check; `spawn` (`sdk/src/launcher.rs:1319-1331`) holds the guard across
  `spawn_child`; `handle_sha256` (`sdk/src/platform/windows.rs:489`,
  re-exported at `sdk/src/platform.rs:48`) hashes a borrowed handle. Tests:
  `sdk/src/platform/security.rs:1126,1201,1263-1558,1636-1767`;
  `sdk/src/config.rs:3227-3340`; `sdk/src/launcher.rs:1759-1851`;
  `sdk/src/platform.rs:908-964`.
- Residual: the DACL check is point-in-time, not an integrity proof; a
  previously writable parent needs `SidecarLaunchSha256`. A mounted-volume
  backing file is not checked.
- Policy: judgment call (lens gap; `docs/security-review.md` does not mention
  folders).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M2 (matched; same
  finding, Medium in Grok's scale).
- **Decision (2026-12-27, owner).** Add an immediate-parent directory DACL
  check (reuse `walk_dacl` with a directory mask: `FILE_ADD_FILE`,
  `FILE_ADD_SUBDIRECTORY`, `DELETE`, `WRITE_DAC`, `WRITE_OWNER`,
  `FILE_DELETE_CHILD`; open with `FILE_FLAG_BACKUP_SEMANTICS`; check at load
  and at spawn) and close the TOCTOU by holding the `FILE_SHARE_READ` handle
  from `recheck_launch_path` through `CreateProcessW`. Do not walk every
  ancestor to the root; document that the executable must sit under an
  admin-only tree (ancestors are not checked). The change touches
  credential/execution handling, so it needs a grill under
  `.claude/rules/adr-process.md`.
- **Status (2026-12-27).** Decided — follow-up task pending.

### SEC008 — low — policy fuzz-target list omits `sql_normalize`

- Evidence: `docs/security-review.md:53-56` listed `protobuf` and `config`;
  `.github/workflows/fuzz.yml:48-49` runs `protobuf` only (the `config` and
  `sql_normalize` targets need the Windows-only host crate); `fuzz/Cargo.toml`
  defines the three targets.
- Problem: the `sql_normalize` fuzz target added for SEC060 is not documented in
  the policy.
- Smallest proposed fix: add `cargo +nightly fuzz run sql_normalize` to the
  policy list (drift correction).
- Scope: one docs PR to `docs/security-review.md`. Status: **fixed**
  (2026-12-31, task SEC008) — `docs/security-review.md:53-57` lists `protobuf`,
  `config`, and `sql_normalize`, matching `fuzz/Cargo.toml:52-73` and
  `.github/workflows/fuzz.yml:48-49`.
- Policy: violates "policy matches implementation" (drift). Operator-owned
  policy edit; not a code finding.
- **Resolved (2026-12-31, task SEC008).** The policy fuzz-target list now includes
  `cargo +nightly fuzz run sql_normalize` alongside `protobuf` and `config`,
  matching the three targets in `fuzz/Cargo.toml`.

### SEC009 — low — detached `fuzz/Cargo.lock` and NuGet/Maven dependencies are not scanned

- Evidence: `Cargo.toml:15-17` (`exclude = ["fuzz"]`);
  `.github/workflows/ci.yml:220` (`cargo deny check` in the root workspace);
  `fuzz/Cargo.toml` (detached `[workspace]`, no `license` field); `deny.toml`
  (no NCSA exception);
  `.github/dependabot.yml:6-7,32-49,51-121` (version updates; the file says
  security advisories open their own PR, which is a GitHub security-update
  setting not represented in the file); `samples/csharp-sample/src/Sidecar.csproj`;
  `samples/java-sample/pom.xml`.
- Problem: the detached fuzz lock and the NuGet/Maven dependencies have no
  vulnerability or license scan; Dependabot only updates versions (the
  security-update setting is external and unverified from this checkout).
- Smallest proposed fix: run `cargo deny check` against `fuzz/Cargo.toml` in
  CI; add `dotnet list package --vulnerable` / `mvn dependency-check`, or record
  the gap in `docs/deferred.md`.
- Scope: one CI/docs PR. Status: **fixed** (2026-12-30, task SEC009) —
  `.github/workflows/ci.yml:222-225` runs `cargo deny --manifest-path
  fuzz/Cargo.toml --config deny.toml check advisories licenses sources` in the
  `dependency_scan` job; `fuzz/Cargo.toml:5` declares `license = "Apache-2.0"`
  and `deny.toml:27-32` scopes an NCSA exception to `libfuzzer-sys` (the
  fuzz-only cargo-fuzz runtime); the NuGet/Maven residual gap is recorded as
  `SEC048-nuget-maven-dependency-scan-gap` and the operator is asked to
  confirm the Dependabot security-updates setting (confirmed enabled
  2026-12-31; the gap is closed won't-do with the no-license-scan residual).
- Policy: judgment call (lens gap; map 7.4 records it as a gap).
- **Decision (2026-12-27, owner).** Add `cargo deny --manifest-path
  fuzz/Cargo.toml --config deny.toml check advisories licenses sources` to the
  existing `dependency_scan` CI job (same pinned `cargo-deny 0.22.3`, no new
  tool/secret/allowlist entry). Do not add NuGet/Maven CI scans; ask the
  operator to confirm the Dependabot security-updates setting and record the
  residual gap (no license scan, no CI-enforced vulnerability scan for the
  samples) in `docs/deferred.md`.
- **Status (2026-12-27).** Decided — follow-up task pending.
- **Resolved (2026-12-30, task SEC009).** The `dependency_scan` job scans
  `fuzz/Cargo.toml` with the same pinned `cargo-deny 0.22.3` and root
  `deny.toml`; the fuzz crate declares its Apache-2.0 license and the
  `libfuzzer-sys` NCSA license is a crate-scoped exception; the NuGet/Maven
  residual gap is recorded as `SEC048-nuget-maven-dependency-scan-gap`.
- **Follow-up (2026-12-31).** Operator confirmed the repository's Dependabot
  security updates are enabled, so vulnerable NuGet and Maven sample
  dependencies open Dependabot pull requests. No NuGet/Maven CI vulnerability or
  license scan is added (owner decision 2026-12-27); the residual gap is the
  absence of a license scan for the NuGet/Maven samples.
  `SEC048-nuget-maven-dependency-scan-gap` is closed won't-do.

### SEC010 — high — gRPC `DeadlineExceeded` is mapped to fatal `IpcError::Protocol`

- Evidence: `sdk/src/ipc/grpc.rs:807-826` (`map_status` has no
  `Code::DeadlineExceeded` arm; the fallback at `:820-824` returns
  `IpcError::Protocol`); `sdk/src/ipc/grpc.rs:842-847` (`is_fatal` treats
  `Protocol` as fatal); `sdk/src/ipc/grpc.rs:523-530` (`Shared::record` marks
  the transport dead on a fatal error); `sdk/src/ipc/grpc.rs:587-591`
  (`GrpcReceiver::recv` marks the transport dead on `Protocol`);
  `sdk/src/error.rs:572-582` (`transport_applied_fate` excludes `Protocol`);
  `sdk/src/ipc/grpc.rs:683-700` (`with_deadline` attaches `grpc-timeout`);
  `sdk/src/config.rs:49` (`DEFAULT_TRANSPORT_MAX_CALL` 300 s);
  `sdk/src/session.rs:607-618,629-631` (the host's local timer maps a missed
  deadline to `IpcError::Timeout`, which keeps the session).
- Problem: when the gRPC `grpc-timeout` expires, the peer/tonic reports
  `DeadlineExceeded`; `map_status` turns it into `Protocol`, which is fatal, so
  the whole session is torn down instead of returning a per-request timeout
  (`HYT00`). The result depends on which timer wins the race: the host's local
  timer keeps the session, the gRPC status kills it.
- Smallest proposed fix: map `Code::DeadlineExceeded` to
  `IpcError::Timeout { deadline_ms }` (or a per-request timeout error) in
  `map_status`; add a test where the server lets `grpc-timeout` expire.
- Decision (2026-12-27, owner): option 1 — keep the ODBC timeout attributes
  (`SQL_ATTR_QUERY_TIMEOUT`/`SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`)
  as the deadline source and map `Code::DeadlineExceeded` to `IpcError::Timeout`
  so the call returns `HYT00`/`HYT01` and the session stays usable; option 2
  (`SQL_STILL_EXECUTING`) is not chosen.
- Scope: one PR in `sdk/src/ipc/grpc.rs` plus a test. Status: **fixed**
  (2026-12-28, task CMP025) — `map_status` maps `Code::DeadlineExceeded` and
  tonic's server timeout cancellation (`Cancelled` `"Timeout expired"`) to
  `IpcError::Timeout { deadline_ms }` with the call's whole-millisecond budget,
  so `request_failure` posts `HYT00`/`HYT01` and the session stays usable;
  tests `deadline_exceeded_maps_to_a_per_request_timeout` and
  `a_server_expired_grpc_timeout_is_a_per_request_timeout` in
  `sdk/src/ipc/grpc.rs`.
- Policy: violates the resilience lens ("deadline propagation"); a timed-out
  call must not tear down the session.
- From the Grok review reconciliation (Grok 2026-12-24 H1); re-verified at HEAD
  `ea76897d`.

### SEC011 — medium — `SetupProvider` exe is spawned with no DACL or SHA-256 check

- Evidence: `sdk/src/setup_engine/provider.rs:239-244` (`from_command` only
  calls `CommandSpec::parse_absolute`); `sdk/src/platform.rs:87-116`
  (`parse_absolute` checks absolute and `is_file()` only);
  `sdk/src/setup_engine/provider.rs:272-278` (`Command::new(...).spawn()`);
  `sdk/src/config.rs:73,1013` (`SetupProvider` read from the driver key);
  `sdk/src/setup_engine/engine.rs:398` (`SetupProvider::from_config`).
  Compare `sdk/src/config.rs:750-775,779-793` and
  `sdk/src/platform/security.rs:108-118` (the sidecar launch path checks the
  exe DACL and optional SHA-256).
- Problem: the setup provider is an exe named in the driver key and started by
  the driver, but it gets none of the launch-path DACL or hash checks. A
  user-writable folder or a replaced exe runs when the DSN setup dialog or a
  prompted `SQLDriverConnect` invokes the provider.
- Smallest proposed fix: call `check_launch_path_dacl` (and the parent-folder
  check from SEC007) on the provider program before spawn, and add an optional
  `SetupProviderSha256` pin.
- Scope: one PR in `sdk/src/setup_engine/provider.rs` and `sdk/src/config.rs`
  plus tests.
- Status: **fixed** (2026-12-29, task SEC011) — `SetupProvider::invoke`
  (`sdk/src/setup_engine/provider.rs:277-309`) checks the provider program with
  `check_launch_path_dacl_guard` (`sdk/src/platform/security.rs:115-134`),
  holds the `GENERIC_READ`/`FILE_SHARE_READ` file handle across
  `Command::spawn()`, and drops the guard once spawn returns. The optional
  `SetupProviderSha256` pin (`sdk/src/config.rs:74,94,145,709-712,1010-1017`)
  is read only when `SetupProvider` is present and non-empty, parsed with
  `parse_setup_provider_sha256`/`parse_launch_sha256`
  (`sdk/src/config.rs:830-862`) as `IM001` (`sdk/src/error.rs:69-73`) when
  malformed, and checked before spawn on all platforms; mismatch or read
  failure is `ProviderError::LaunchPath`
  (`sdk/src/setup_engine/provider.rs:188`). Tests:
  `sdk/src/config.rs:1647-1775`, `sdk/src/platform/security.rs:757-788`,
  `sdk/src/setup_engine/provider.rs:781-887`.
- Residual: SEC007's parent-folder/ancestor directory DACL check and the sidecar
  launcher's held-handle contract landed (2026-12-30, task SEC007, ADR 0042).
  `check_launch_path_dacl_guard` now also checks the immediate parent and every
  ancestor directory and holds the immediate-parent handle, so the provider
  guard inherits the directory DACL check and holds both handles across spawn.
  A previously writable parent folder remains a point-in-time DACL residual;
  the SHA-256 pin is the integrity control.
- Policy: violates the resilience lens ("launch DACL/hash/argv checks"); the
  same risk SEC064 fixed for `SidecarLaunch`.
- From the Grok review reconciliation (Grok 2026-12-24 M3); re-verified at HEAD
  `ea76897d`.

### SEC012 — low — token-response reserved-name check omits `id_token`

- Evidence: `sdk/src/oauth/config.rs:122-161` (`TokenResponseFields::validate`;
  `DEFAULT_NAMES` at `:134-140` lists `access_token`, `token_type`,
  `expires_in`, `refresh_token`, `scope`, but not `id_token`);
  `sdk/src/oauth/token.rs:276-280` (`parse_token_response` reads the
  `fields.access_token` key from the JSON); `sdk/src/oauth/token.rs:178`
  (comment names `id_token` as an unknown field).
- Problem: a sidecar can set `access_token = "id_token"`; the check accepts it
  because `id_token` is not a reserved default name, and the host then reads
  the ID token from the token response and sends it to the sidecar as the
  access token. This is a gap in the SEC050 reserved cross-name fix.
- Smallest proposed fix: add `id_token` to the reserved names in
  `TokenResponseFields::validate` (and its unit matrix).
- Scope: one PR in `sdk/src/oauth/config.rs` plus a unit test. Status: **fixed**
  (2026-12-28) — `TokenResponseFields::validate` reserves `id_token` alongside
  the five RFC 6749 default names (`sdk/src/oauth/config.rs:122-163`), so no
  slot can map to it; `AuthError::config` / `IM001` mapping and diagnostics are
  unchanged; unit matrix `:1842`; fixtures
  `test-harness/tests/oauth_flows.rs` and `test-harness/tests/auth_wire.rs`
  (`provider_validation_failures_are_im001_end_to_end`).
- Policy: judgment call (resilience lens; token-response field mapping).
- From the Grok review reconciliation (Grok 2026-12-24 m4); re-verified at HEAD
  `ea76897d`.

### SEC013 — low — `read_material` reads token, cert, and key files with no size cap

- Evidence: `sdk/src/transport.rs:622-629` (`read_material` calls
  `std::fs::read(path)` with no size bound); callers `:632` (`read_pem_certs`),
  `:654` (`read_pem_key`), `:712` (`read_token_file`).
- Problem: a token, certificate, or key file of arbitrary size is read whole
  into memory. The path is admin configuration, so impact is low; a large or
  wrong file can exhaust memory or stall the connect path.
- Smallest proposed fix: cap the read (for example a bounded read with a
  fixed maximum) and return a configuration error above the cap.
- Scope: one PR in `sdk/src/transport.rs` plus a unit test. Status: **fixed**
  (2026-12-28) — `read_material_capped` checks `std::fs::metadata(path)?.len()`
  against the per-material cap (token 64 KiB, PEM cert/key 1 MiB) with a strict
  `>` before `std::fs::read` (`sdk/src/transport.rs:623-651`), returning
  `ConfigError::UnreadableMaterial` on excess; token caller `:736`; unit tests
  `sdk/src/transport.rs:1316-1472`; fixture
  `test-harness/tests/read_material_cap.rs` (6 tests).
- Policy: judgment call (resilience lens; bounded reads).
- From the Grok review reconciliation (Grok 2026-12-24 m7); re-verified at HEAD
  `ea76897d`.

### SEC014 — low — Dependabot minor/patch updates auto-merge with no human review

- Evidence: `.github/workflows/dependabot-auto-merge.yml:20-33` (the
  `auto-merge` job runs `gh pr merge --auto --squash` for every Dependabot PR);
  `.github/dependabot.yml:10-11` (a green Dependabot PR enables auto-merge and
  merges once required checks pass); `.github/dependabot.yml:27-30,46-49,64-67,82-85,100-103,118-121`
  (major bumps ignored for Cargo, NuGet, and Maven; GitHub Actions majors stay
  enabled at `:7-8,123-137`).
- Problem: minor and patch dependency updates from Dependabot are auto-merged
  after required checks with no human review. Actions are pinned by SHA and
  `cargo deny` runs, which lowers the risk, but a compromised or malicious
  minor/patch release can land without review.
- Smallest proposed fix: require human review for dependency PRs, or restrict
  auto-merge to a narrower class (for example patch-only or a trusted
  allowlist); record the decision in the policy.
- Scope: one CI/policy PR. Status: **accepted by owner decision (2026-12-31,
  task SEC014)** — no workflow change.
- Policy: judgment call (supply-chain lens; review policy).
- **Decision (2026-12-31, owner).** Keep the current Dependabot minor/patch
  auto-merge policy (owner decision 2026-12-10, PR #392); no workflow change.
  Record the decision and rationale in `docs/security-review.md`; close SEC014 as
  accepted by decision.
- From the Grok review reconciliation (Grok 2026-12-24 m9); re-verified at HEAD
  `ea76897d`.

## Prior findings status

Re-verified at 2026-12-26 against base `64fbc701` / HEAD `b04edd78`:

| ID | Prior status | Current status | Evidence |
|---|---|---|---|
| SEC001 | low, open | **fixed** (2026-12-31, task SEC001) — documented deviations recorded | `docs/security-review.md` "Documented deviations"; `docs/security/agreed-findings.md` SEC001 record; classifier `scripts/queue-runner/delivery.ps1:157-181,213-272` |
| SEC002 | low, open | **fixed** | `scripts/queue-runner/selftest.ps1:2932-2933`; loop `:2926-2937` |
| SEC003 | low, closed by #595 | **fixed** | `sdk/src/ipc/grpc.rs:386-403`; tests `grpc.rs:1566,1582` |
| SEC004 | low, closed by #604 | **fixed** | `crates/flex-odbc-server/src/config.rs:156-178`; tests `config.rs:364-389` |
| SEC005 | low, open | **fixed** (2026-12-30, task SEC005) | `.github/workflows/ci.yml:220` runs bare `cargo deny check`; `docs/security-review.md:37,46-48`; `deny.toml` no `[bans]`; `scripts/gate.ps1:1117` |

The SEC015–SEC018, SEC049–SEC066 intake entries are re-verified in the Grok review intake
section below; each carries a 2026-12-26 status update.

## Disputed — human decision required

Both findings below are accepted as factual by the evaluator and the
cartographer; only the scope/coverage decision is disputed. Both scope
questions were decided by the owner on 2026-12-27 and resolved (SEC007 task SEC007, SEC009
task SEC009); the decisions are recorded under each item.

- **SEC007 scope.** Is a parent-folder DACL check required, or is the exe-file DACL
  plus SHA-256 pin plus spawn-time recheck sufficient? Both sides:
  `sdk/src/config.rs:750-793` checks the file and rechecks at spawn;
  `sdk/src/platform/security.rs:108-118,146-237` does not walk parent folders;
  a writable folder allows replacement with a passing DACL. Question: should
  `validate_launch_path`/`recheck_launch_path` also check parent folder DACLs,
  or is the exe-file check the intended boundary?
  - **Decision (2026-12-27, owner).** Immediate-parent directory DACL check
    plus holding the `FILE_SHARE_READ` check handle through `CreateProcessW`;
    ancestors stay a documented deployment requirement (admin-only tree).
- **SEC009 scope.** Should the detached `fuzz/Cargo.lock` and NuGet/Maven
  dependencies be scanned in CI, or is Dependabot version updates the accepted
  coverage? Both sides: `.github/workflows/ci.yml:211` scans the root workspace
  only; `.github/dependabot.yml:6-7,32-49,51-121` covers `/fuzz`, NuGet, and
  Maven for version updates (and says security advisories open their own PR,
  an external GitHub setting not verifiable from this checkout); map 7.4
  records the gap. Question: is a vulnerability/license scan required for the
  detached fuzz lock and NuGet/Maven samples, or is Dependabot the accepted
  coverage?
  - **Decision (2026-12-27, owner).** Add `cargo deny` for `fuzz/Cargo.toml`
    in CI; no NuGet/Maven CI scans; confirm the Dependabot security-updates
    setting and record the residual gap in `docs/deferred.md`.
  - **Resolved (2026-12-30, task SEC009).** `cargo deny` scans `fuzz/Cargo.toml` in
    CI; the NuGet/Maven residual gap is recorded as
    `SEC048-nuget-maven-dependency-scan-gap`; the operator is asked to
    confirm the Dependabot security-updates setting.

## Withdrawn (low, with evidence)

None. No finding was withdrawn this run.

## Rejected (non-actionable)

None. The evaluator's cold-read candidates that were refuted or already known
are recorded in the git-ignored `docs/security/security-review.md`; they are
not findings. Refuted candidates: `pkce::validate_state` non-constant-time
`!=` (CSPRNG state echoed in a single-shot loopback callback; no practical
timing oracle); `map_status` "message length too large" handling (peer-
controlled status; channel stays usable; no secret or authority impact);
`authorize` returning `Ok` when `config.token` is `None` (`ServerConfig::validate`
requires a token or a client CA; mTLS enforces); `auth_method(false, false)`
returning `BearerToken` (unreachable; validate requires a token or client CA);
`launch_material.rs` `payload.len() - start` underflow (`get(offset..offset+4)`
succeeded before the subtraction); `split_authority` accepting `user@host`
(WinHTTP host string with `@` fails DNS; no userinfo is sent); `interactive.rs`
checking `request.len() > MAX_REQUEST_BYTES` after extending (reads bounded by
1024-byte chunks; check runs before further reads); `skip_block_comment` depth
counter with no cap (counter only, no recursion; O(n) scan); `validate_endpoint`
with no length cap (https, control characters, and fragments validated; reply
bounded by 64 MiB; diagnostics bounded); `parse_authorization_response`
accepting unbounded strings (reply bounded by 64 MiB; diagnostics bounded; the
launch risk is SEC006); `oauth/token.rs` `classify` including the server error code
(bounded at the diagnostic sink); `oauth/discovery.rs` `parse` accepting
unbounded issuer/endpoints (https and issuer match validated; diagnostics
bounded); `registry.rs` `read_string` allocating `size` bytes (Windows registry
value size is bounded; `RegQueryValueExW` returns the actual size).

## Accepted by design (not findings)

- The 45 test-only dismissed alerts (#1–#33 excluding #6 and #26, 31 in all,
  plus #89–#102, 14 in all) and #103 (`tools/perf/src/lib.rs:60`) are accepted
  under the 2026-12-12 test-only and 2026-12-13 perf-tool rows; the code at
  each sink confirms no real secret, credential, token, password, connection
  string, or unredacted error.
- The release-DLL test-seam export check is skipped when `dumpbin.exe` is
  missing (`scripts/test.ps1:478-480`). This is a gate robustness note, not a
  code defect; the release DLL carries no `test-trust-roots` seam.
- Bearer metadata is not logged, echoed in a SQLSTATE message, or placed in a
  diagnostic record; the only token finding is the memory-residue gap SEC003.
- `PinnedServerVerifier::verify_server_cert` ignores `_now`/`_server_name`
  (`sdk/src/ipc/grpc.rs:302-318`): the SPKI pin of the minted leaf replaces the
  system store (ADR 0008 decision 12).
- `launch_failure_diagnostic` logs configured `args` verbatim
  (`sdk/src/launcher.rs:1192-1207`): the token is delivered over stdin, not
  argv (`sdk/src/launcher.rs:1215-1229`); `InvalidLaunchArgs` omits the value
  (`sdk/src/error.rs:65-66,181-184`); SEC054 argv by-design.
- `cancel` is handled before the policy gate
  (`crates/flex-odbc-server/src/service.rs:95-97`): cancel is exempt (ADR 0007
  §4a; SEC066 recorded exemption).
- The policy runs only when `config.policy` is `Some`
  (`crates/flex-odbc-server/src/service.rs:121`): policy is optional; default
  `None` allows all (documented).
- The host request channel is unbounded (`sdk/src/ipc/grpc.rs:202`): the host
  allows one data request per environment (ADR 0002).
- Launcher port TOCTOU (`sdk/src/launcher.rs:1311`): the SPKI pin verifies the
  minted leaf (ADR 0008 decision 12).
- `echo_connection_string` echoes `PWD` (`sdk/src/odbc/auth/echo.rs:107-120`):
  ADR 0009 decision 9 and ADR 0011 decision 9; SEC055.
- `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken`
  (`sdk/src/odbc/auth/echo.rs:55-63`): documented residual
  `SEC046-browse-connect-pwd-residual` (ADR 0009 decision 9).
- `{fn <any>(…)}` drops braces (`sdk/src/odbc/sql_normalize/mappings.rs`):
  ADR 0017 §3; SEC062.
- Loopback listener first-connection-wins (`sdk/src/oauth/interactive.rs`
  `serve_one`): ADR 0009:879-881; SEC065.
- `FLEX_ODBC_*` env seams are compiled into release (`sdk/src/config.rs:36`;
  `sdk/src/platform/token_store.rs:25`; `sdk/src/setup_engine/registry.rs:23`):
  documented deployment/test seam; SEC018.
- `constant_time_eq` length early-return
  (`crates/flex-odbc-server/src/config.rs:169-178`): deliberate and documented;
  minted tokens are fixed 32 characters (SEC055).

## Unverified evidence (not findings)

- Live dismissed CodeQL alert list (2026-12-26): `.\scripts\codeql-alerts.ps1
  -State dismissed -Format Json` and `gh api --paginate 'repos/flex-connect/flex-odbc/code-scanning/alerts?state=dismissed&per_page=100'`
  were denied in this lane; no API result was obtained. Every alert is reported
  as absent from the API result, not as zero alerts.
- Per-alert dismissal reason, comment, dismissed-by, and dismissed-at:
  `scripts/codeql-alerts.ps1:74-88` does not project them and direct `gh` is
  denied in this lane. No dismissal comment was invented.
- Per-alert PR attribution: the projection omits `most_recent_instance.ref`.
- Per-alert current code location for the 45 test-only alerts: not re-read per
  alert because the API result was unavailable; known/historical locations were
  read (`tools/perf/src/lib.rs:66-73`, `sdk/src/odbc/auth.rs`,
  `test-harness/src/bin/mock_sidecar/mod.rs`, `handlers/auth.rs:664`).
- The prior map's "45 dismissed before the 2026-12-12 approval" claim is not a
  dismissal-date count: dismissal timestamps are unreadable. By creation date,
  33 alerts predate 2026-12-12 (#1–#33) and 15 are dated 2026-12-13 (#89–#103).
  45 is the test-only class count, not a date count.
- Scorecard actual score and branch-protection setting: the workflow runs; the
  score is not readable from this checkout.
- GitHub Actions allowlist: external organization/repository setting; no
  in-tree file found; cannot verify from this checkout.
- Dependabot security-update setting: `.github/dependabot.yml:6-7` says security
  advisories open their own PR; the repository setting is external and not
  verifiable from this checkout.

## Suggested order

Ranked by security impact (open findings first; fixed findings listed last).
Grok-reconciliation findings SEC010–SEC014 are ranked in the reconciliation section
below.

1. **SEC001** — closed 2026-12-31 (task SEC001): #6 and #26 are recorded as documented
   deviations with the operator-supplied dismissal metadata; no policy
   widening. No open findings remain.
2. **SEC002, SEC003, SEC004, SEC005, SEC006, SEC007, SEC008, SEC009, SEC011** — fixed; no action. SEC005: CI runs bare
   `cargo deny check` (`.github/workflows/ci.yml:220`), matching the policy
   and the local gate. SEC006: device-code URIs are
   validated as `https://` with no whitespace or control characters before
   launch (`sdk/src/oauth/device.rs`). SEC007: the launch path checks the file,
   immediate-parent, and ancestor directory DACLs (accepted principals include
   `TrustedInstaller`), refuses reparse points and non-fixed/UNC/device paths,
   and holds the executable and immediate-parent handles from recheck through
   `CreateProcessW` (ADR 0042; `sdk/src/platform/security.rs`,
   `sdk/src/config.rs`, `sdk/src/launcher.rs`). SEC008: the policy fuzz-target list
   includes `sql_normalize` (`docs/security-review.md:53-57`). SEC009: CI scans
   `fuzz/Cargo.toml` with `cargo deny`; the NuGet/Maven residual gap is
   recorded as `SEC048-nuget-maven-dependency-scan-gap`. SEC011: the setup
   provider program is checked with the same guard (now including the parent
   and ancestor check) across spawn and an optional `SetupProviderSha256` pin.

## Deferred (operator)

Rule and agent-definition drift found this run, recorded here because queue
briefs cannot write under `.claude/` and the architecture audit owns
`docs/deferred.md` this round:

- `.claude/skills/security-audit/SKILL.md` and the `security-cartographer` /
  `security-evaluator` agent definitions describe spawning those two agents
  directly. This 2026-12-26 run spawned them directly; the 2026-12-14 run's
  queue brief permitted only `task-tester` children. An interactive session
  should reconcile the skill text and the queue role constraint, or add the two
  security agents to the permitted set.
- The skill's guardrail says to record `.claude/` drift in `docs/deferred.md`;
  the task brief directs it into this deliverable so the lanes stay disjoint.
  Reconcile the two instructions.
- `scripts/codeql-alerts.ps1` does not project `dismissed_reason`,
  `dismissed_comment`, `dismissed_by`, `dismissed_at`, or the instance `ref`,
  and direct `gh` is denied in the lane, so the policy's per-alert audit trail
  (the GitHub dismissal comment plus the `codeql-dismissed` progress event)
  cannot be verified from a lane. Extend the projection, or provide an
  allow-listed read for dismissal metadata.
- SEC007 and SEC009 scope decisions (see **Disputed — human decision required**): both
  were decided by the owner on 2026-12-27 and resolved (SEC007 task SEC007; SEC009 task
  SEC009: fuzz `cargo deny` in CI, no NuGet/Maven CI scans, residual gap recorded
  as `SEC048-nuget-maven-dependency-scan-gap`).
- SEC009 nuance: `.github/dependabot.yml:6-7` says security advisories open their
  own PR; that is a GitHub security-update setting not represented in the file
  and not verifiable from this checkout. Operator: confirm the repository
  setting before treating Dependabot as vulnerability coverage for the
  NuGet/Maven samples.

## Cumulative rule

A repeated or scheduled run reads this ledger first, re-verifies every prior
finding against the current tree, carries every unresolved finding forward with
refreshed `file:line` evidence, adds new findings with the next unused IDs, and
never drops, renumbers, or reuses an ID. After writing, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/security/agreed-findings.md -Prefix SEC`.
The audit never edits source, tests, specs, baselines, configuration, or policy,
and never dismisses or un-dismisses a CodeQL alert.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/06-security-resilience-review.md` is a
  third-party Grok pass read 2026-12-16 against `9c9444dd` (its own HEAD
  `446b28e`), reconciled at `81f8b949` in worktree `.worktrees/grok-findings`
  (branch `feat/grok-review-findings`); `9c9444dd..81f8b949` is #740–#743.
  Verifiers: `target/grok-reviews/verified/06-a.md` (1.1–1.6, 2.1–2.2),
  `06-b.md` (2.3–2.5, 3.1–3.4), `06-c.md` (4.1–4.5 and the ranking).
- **Method.** ACCEPTED only when the verifier's `file:line` evidence was
  reopened here. ADRs 0001/0002/0007/0009/0017/0021 decide design; the Microsoft
  ODBC reference decides ODBC behavior; Microsoft's WinHTTP option-flags page
  decides the redirect default. No source, test, spec, baseline, or
  configuration changed. The 2026-12-16 intake is scoped; the `SEC` rule still
  governs SEC001–SEC005.
- **Dedupe and counts.** `docs/deferred.md` (grepped), the four other ledgers,
  and the pending `10-*` tasks; topic 05's FFI/ABI/panic items are not absorbed.
  22 findings: 10 accepted, 7 accepted-partial, 2 by-design, 1 already-fixed,
  2 already-queued; two new lane-2 tasks plus four extensions. Line numbers are
  current `81f8b949`.

### SEC049 — accepted-partial — High — raw connection string crosses the wire twice
- **Evidence.** `auth_config_request` copies the string
  (`sdk/src/odbc/auth.rs:904-908`); `connect.rs:440` sends it before the family
  is chosen and `:597` again; `forwarded` is DSN-completed
  (`connect.rs:242-244`); only the echo is redacted (`auth.rs:1226`).
- **Correction.** `:206-208` forbids secrets on the wire, but `:209-211` and
  decision 4 (`:245-248`) require the raw string, so the ADR contradicts itself
  and the code follows decision 4. High stands for a logging sidecar.
- **Disposition.** `10-secrets-auth` Part 1: `wire_connection_string()` at
  `connect.rs:440,597`; ADR 0009 amendment; sentinel ABI test.
- **Status update (2026-12-24, `structured-auth-mandatory`):** the legacy
  connection-string credential path is resolved. `wire_connection_string`
  drops all seven secret keys (`OAuth2ClientSecret`, `OAuth2RefreshToken`,
  `OAuth2AccessToken`, `CertificatePassword`, `PWD`, `ApiKey`, `AccessToken`)
  unconditionally at the `auth_config` and `connect` send sites, and Basic
  (`UID`/`PWD`) requires `supports_auth_material` (else `IM001` before
  `auth_config` or `connect`); a UID-only or anonymous connect carries no
  secret. `browse_connect` keeps `PWD`, `ApiKey`, and `AccessToken` in
  `in_connection_string` because `BrowseConnectRequest` has no auth material
  field; that residual is `SEC046-browse-connect-pwd-residual` (ADR
  0009 decision 9).
- **Status update (2026-12-26): fixed** for `auth_config`/`connect`; browse
  residual documented. `wire_connection_string` drops seven keys
  (`sdk/src/odbc/auth/echo.rs:39-50`); `browse_wire_connection_string`
  (`echo.rs:55-63`) keeps `PWD`/`ApiKey`/`AccessToken`; tests `echo.rs:239-313`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.1
  marks fixed; browse residual noted.

### SEC050 — resolved by contract — High — sidecar can remap token-response field names
- **Evidence.** `from_provider` adopts the sidecar's names
  (`sdk/src/oauth/config.rs:82-115`); `validate` (`:117-143`) rejects only
  empty, >128 bytes, control characters, `"error"`, and duplicates, so
  `access_token = "refresh_token"` passes and `token.rs:219-234` sends the IdP
  refresh token as `OAuth2Auth.access_token`.
- **Correction.** None material; the review is correct.
- **Disposition.** Resolved by contract in `8-oauth-sidecar-config` (owner
  decision 2026-12-17): the sidecar is the only source of
  `token_response_fields`, and an effective name may not reuse another slot's
  reserved RFC 6749 default name (`access_token`, `token_type`, `expires_in`,
  `refresh_token`, `scope`), so `access_token="refresh_token"` is `IM001`
  before any token request (ADR 0009 decision 4; `oauth-flows.md` §1/§3;
  `auth-wire.md` §4). Implemented by `3fdd0ef6`: the reserved cross-name check
  in `TokenResponseFields::validate` (`sdk/src/oauth/config.rs`), its unit
  matrix, and the end-to-end conformance tests.
- **Status update (2026-12-26): fixed.** Reserved cross-name check at
  `sdk/src/oauth/config.rs:122-161`; tests `oauth/config.rs:839,1840`.
  `access_token = "refresh_token"` is rejected.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.2
  marks fixed; gap `id_token` added as SEC012.

### SEC051 — by-design — Medium — sidecar-chosen endpoints, scope, and discovery URL (SSRF)
- **Evidence.** `merge_provider_defaults` fills endpoints, client id,
  `OAuth2Scope` (`sdk/src/odbc/auth.rs:1009-1050,1030`), and `discovery_url`
  (`:1041-1044`) when the app omitted them; the only check is `require_https`
  (`sdk/src/oauth/config.rs:479-484`). `discovery.rs:288-306` fetches a sidecar
  URL verbatim and `:501-507` adopts its issuer with no match.
- **Correction.** ADR 0009 decision 4 (`:304-309`) and `:324-336` bless
  sidecar-filled endpoints when the app leaves them absent, so endpoint fill is
  by design. The unrecorded gaps are SSRF (the host GETs/POSTs to a
  sidecar-chosen host from inside the BI process), scope widening, and POSTing
  an app client secret to a sidecar-chosen URL. Medium; the review's High
  over-rates a recorded decision.
- **Disposition.** Accepted by design under the sidecar-authoritative owner
  decision (2026-12-17, `8-oauth-sidecar-config`): the sidecar is the
  admin-configured source of truth for OAuth2 provider and client
  configuration, so the host must use its endpoints, discovery URL, scope, and
  client id. The connection-string/DSN provider keys are rejected `IM001` by
  presence, so an application cannot override or widen the admin configuration;
  every provided provider value is validated fail-closed (`IM001`), endpoints
  and `discovery_url` must be `https`, the fetched document's endpoints must be
  `https` (`HY000`), and the issuer must match (`IM001`). Secrets stay
  host-side: the sidecar never supplies a client secret, refresh token, or
  access token, and the host posts the application's `OAuth2ClientSecret` only
  to the admin-configured token endpoint. The residual SSRF surface is the
  admin-configured sidecar itself, which is the trust boundary (ADR 0009
  decision 4; `docs/sidecar-guide.md` §5).
- **Status update (2026-12-26): by-design (re-verified).**
  `sdk/src/oauth/config.rs:467-538`; `sdk/src/oauth/discovery.rs:482-495`;
  `sdk/src/odbc/auth/oauth_flow.rs:54-110`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.2
  marks by design.

### SEC052 — accepted — Medium — WinHTTP redirect policy is not pinned
- **Evidence.** `sdk/src/platform/winhttp.rs:126-136` sets only
  `WINHTTP_OPTION_PROXY`; the file has no `WINHTTP_OPTION_REDIRECT_POLICY` or
  `WINHTTP_OPTION_DISABLE_FEATURE`, and `WinHttpReceiveResponse` (`:215`)
  follows redirects before `query_status` (`:379`). Microsoft documents
  `DISALLOW_HTTPS_TO_HTTP` as the default, so https→https is followed and a
  307/308 can re-POST the form body.
- **Correction.** The default is correctly flagged; the 307 body-resend is
  unverified without a test (the review says so). Medium because with SEC050/SEC051
  it is an exfiltration chain.
- **Disposition.** `10-secrets-auth` Part 3:
  `WINHTTP_OPTION_DISABLE_FEATURE` + `WINHTTP_DISABLE_REDIRECTS` after
  `WinHttpOpenRequest` (`:157`); 3xx is `AuthError::protocol`; 307 test.
- **Status update (2026-12-26): fixed.** Redirects are disabled
  (`sdk/src/platform/winhttp.rs:296-316`); tests `winhttp.rs:604-627,763-821`;
  CI TLS 307 `ci.yml:580-613`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.3
  marks fixed.

### SEC015 — accepted-partial — Low — secrets in non-zeroized buffers
- **Evidence.** `grpc.rs:377` clones the whole `Request`; the bearer
  `AsciiMetadataValue` lives for the session with no `set_sensitive`
  (`:330-339`); `read_material`/`read_token_file` return plain buffers
  (`transport.rs:614-618,701-716`); the WinHTTP body holds the token JSON
  (`winhttp.rs:400-426`); prost auth messages derive `Debug` with no
  `skip_debug` (`crates/flex-odbc-proto/build.rs:43-46`). The unlisted fifth
  site is the OAuth form (`token.rs:79,139`; `oauth/http.rs:134-140`).
- **Correction.** Two of the review's four items are already fixed: the bearer
  `String` is zeroized (`grpc.rs:274-289`, #595/SEC003) and the token file is
  `Secret`-wrapped (`transport.rs:701-716`, #740). Medium over-rates the rest;
  SEC003 rated it low.
- **Disposition.** `10-secrets-auth` Part 4: send by value (already landed in
  `fdbaccda`), `set_sensitive`, `Zeroizing` buffers, `skip_debug` plus
  redacting `Debug`, zeroize form fields.
- **Status update (2026-12-24, OOB fix):** the tonic `AsciiMetadataValue`
  Zeroize limitation is resolved (PR #987, commit `e74447dc`): `token_metadata`
  backs the bearer metadata with a `Zeroizing<Vec<u8>>` owner via
  `Bytes::from_owner`, so the header bytes are wiped when the last clone drops;
  `set_sensitive(true)` stays set. The other Part 4 items landed:
  `set_sensitive(true)` (`sdk/src/ipc/grpc.rs`), `Zeroizing` buffers and form
  fields (`sdk/src/oauth/http.rs`), and `skip_debug` plus redacting `Debug`
  for the auth messages (`crates/flex-odbc-proto/build.rs`).
- **Status update (2026-12-26): still open (partially fixed).** Fixed:
  `sdk/src/ipc/grpc.rs:386-403`; `crates/flex-odbc-proto/build.rs:223-227`
  `skip_debug`; `sdk/src/oauth/http.rs:224-249`; `http.rs:25-33`. Residual:
  `sdk/src/odbc/auth/material.rs:164` and
  `sdk/src/odbc/auth/oauth_flow.rs:744` clone the token into a plain
  `OAuth2Auth.access_token`; `oauth_flow.rs:672-673` clones the retry body.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.4
  marks fixed; this ledger keeps the residual open (see Disputes).
- **Status update (2026-12-28): fixed.** `OAuth2Auth` zeroizes
  `access_token` on drop, and `Request` zeroizes every secret-bearing body
  field on drop through `zeroize_body` (connect/browse/auth-config strings,
  Basic/Bearer/API-key/OAuth2/certificate material, refresh auth, query
  text, parameter cells, attribute text, set-pos and bulk values) in
  `crates/flex-odbc-proto/src/lib.rs` on the host send path. The
  `RetryPolicy::run` guard (`sdk/src/odbc/auth/oauth_flow.rs`) zeroizes
  the original body on every non-retry return and moves it into `send` on
  the retry path; the retry body clone is wiped by `Request` drop.
  `sdk/src/sidecar.rs` `request_as` also zeroizes a body on its
  pre-request early returns. The server-side `Request.body.take()` bypass
  is deferred. No wire, proto field, diagnostic, or behavior change.

### SEC053 — accepted — Low–Medium — `RequestContext` Debug carries the raw connection string
- **Evidence.** `#[derive(Debug, Clone, Copy)]` with
  `pub connection_string: Option<&'a str>`
  (`crates/flex-odbc-server/src/authorization.rs:34-44`), filled at `:136-141`;
  `format_audit_line` (`:231-248`) omits it, but a policy can still log Debug.
- **Correction.** No policy ships and the samples install `None`, so this is
  third-party-policy risk only. Low–Medium, not Medium.
- **Disposition.** `10-secrets-auth` Part 1: hand-written `Debug` printing
  `Some("<redacted>")`; one redactor serves SEC049 and SEC053.
- **Status update (2026-12-26): fixed.** `Debug` redacts `connection_string`
  (`crates/flex-odbc-server/src/authorization.rs:51-66`); tests
  `tests.rs:2045-2074`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.5
  marks fixed.

### SEC054 — accepted (mint, echo) / by-design (argv) — Low — launch token and launch-arg diagnostics
- **Evidence.** `TOKEN_FIRST + byte % 94` (`sdk/src/launcher.rs:63-64,84-88`) is
  a real bias (256 mod 94 = 68) and `token_bytes` is never wiped;
  `InvalidLaunchArgs`/`InvalidLaunchPath` render the full registry text
  (`sdk/src/error.rs:49,57`). The custom-scheme callback helper that received
  the callback URI with `code`/`state` on argv
  (`crates/flex-odbc-oauth-callback/src/main.rs:18-28`) was removed by
  `8-remove-oauth-custom-scheme` (owner decision 2026-12-17).
- **Correction.** Entropy is ~209 bits, so the bias is not a practical break.
  The helper argv finding no longer applies: the helper is removed.
- **Disposition.** `10-secrets-auth` Part 5: rejection sampling or base64url,
  `token_bytes.zeroize()`, echo only the reason or redact `=`-values. The
  helper argv item is superseded by `8-remove-oauth-custom-scheme`.
- **Status update (2026-12-26): fixed (mint/echo); by-design (argv).**
  `sdk/src/launcher.rs:108-110`; `sdk/src/error.rs:65-66,181-184`; tests
  `launcher.rs:1541,1673`, `error.rs:859-912`. The token is delivered over
  stdin, not argv (`launcher.rs:1215-1229`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.6
  marks fixed (mint/echo); argv by design.

### SEC055 — already-fixed / by-design — Info — constant-time length and `PWD` echo
- **Evidence.** `constant_time_eq` folds every byte with one final test
  (`crates/flex-odbc-server/src/config.rs:129-151`, #604/SEC004); the length
  early-return is deliberate and documented, and tokens are fixed 32 chars.
  `echo_connection_string` (`sdk/src/odbc/auth.rs:1212-1260`) echoes `PWD` by
  ADR 0009 decision 9 and ADR 0011 decision 9; OAuth keys are masked.
- **Correction.** The review rates both Low; the length leak is Info and the
  echo is documented. SEC004's status is updated in place above.
- **Disposition.** No task.
- **Status update (2026-12-26): already-fixed/by-design (re-verified).**
  `crates/flex-odbc-server/src/config.rs:169-178`;
  `sdk/src/odbc/auth/echo.rs:107-120`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §1.6
  and m2/m3 (matched; by design).

### SEC016 — already-queued — Medium — auth after a 64 MiB decode, no connection cap, session before TLS
- **Evidence.** `service.rs:176-180` authorizes after decode; `server.rs:174-176`
  sets `max_decoding_message_size`; `server.rs:85-97` creates a session on
  accept and only increments `live`; `server.rs:192-201` sets only `tls_config`;
  `idle_watch` (`:298-316`) never fires while connected.
- **Correction.** Medium, not High: nothing deploys a network-exposed sidecar
  and the default bind is loopback. Already queued verbatim.
- **Disposition.** `10-server-resource-bounds` (no new task).
- **Status update (2026-12-26): still open (partially fixed).** Fixed: lazy
  session `crates/flex-odbc-server/src/session.rs:218-233,246-271`;
  `server.rs:144`. Still open: auth after tonic decode
  `service.rs:251-259`; `server.rs:210-211` allows 64 MiB decode; no
  accepted-connection cap `server.rs:130-159`; `max_connections` caps live
  sessions only `session.rs:141-159`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M1 (matched; partly
  fixed; Grok adds no TLS handshake timeout).
- **Status update (2026-12-29): fixed.** Authorization now runs before the
  tonic decode (`AuthService` in `crates/flex-odbc-server/src/service.rs`,
  applied in `server.rs`); the decode bound is lowered to 16 MiB
  (`MAX_DECODING_MESSAGE_SIZE` in `config.rs`, encoding stays 64 MiB); the
  accepted/pre-auth connection cap is fixed by MEM014 (#1016) (`server.rs`,
  `session.rs`); no TLS handshake timeout was added.

### SEC056 — accepted — Medium — no h2/TCP keepalive; `None` deadlines wait forever (host)
- **Evidence.** `tls_endpoint` sets only `.connect_timeout(CONNECT_TIMEOUT)`
  (`sdk/src/ipc/grpc.rs:133-146`; plaintext `:80-82`); no
  `http2_keep_alive_*`/`tcp_keepalive`. `sidecar.rs:218-232` documents "`None`
  waits without a deadline" and `session.rs:417-431` calls `recv()` with no
  bound. `SQL_ATTR_QUERY_TIMEOUT = 0` maps to `None`
  (`sdk/src/odbc/attributes.rs:250,313-315`); `login_deadline` is also `None` by
  default.
- **Correction.** The review is right; the server half is already in
  `10-server-resource-bounds`, the host half is unrecorded. Medium
  (availability).
- **Disposition.** `10-transport-runtime` (extend): host keepalive plus a
  transport backstop deadline.
- **Status update (2026-12-26): fixed.** `sdk/src/ipc/grpc.rs:108-115`;
  `sdk/src/config.rs:49,198`; `crates/flex-odbc-server/src/service.rs:181`;
  `with_deadline`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §2.2
  marks fixed.

### SEC057 — already-queued — Medium — hello/cancel bypass the busy rule; cancelled work keeps running
- **Evidence.** `service.rs:80,91` `begin_call(id, !is_hello)`; `:111-113`
  `spawn_blocking`; `:121` drops the guard; `session.rs:158` skips `Busy` for a
  non-data call; `session.rs:194-225` holds `lock(&self.handler)` for the call.
- **Correction.** Already queued twice (`10-server-resource-bounds` hello;
  `10-call-lifetime` Part 2/3 slot). The review missed the RPC-drop path: the
  guard is a local of `dispatch`, so it drops when the RPC future is dropped
  with no `CancelRequest`; `Cancel` also runs before the policy (`:75-77`).
  Medium, not High.
- **Disposition.** Extend `10-server-resource-bounds` (hello cap) and
  `10-call-lifetime` Part 3 (RPC-drop path, per-call deadline). No new task.
- **Status update (2026-12-26): fixed** (cancel-before-policy by-design).
  `crates/flex-odbc-server/src/service.rs:100-106` (hello once); `:175-179`
  (guard moved into `spawn_blocking`); `session.rs:485-495` (`InFlightGuard`
  drop); `service.rs:181` (`call_timeout`); `service.rs:95-97` (cancel before
  policy, by-design).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §2.3
  marks fixed.

### SEC058 — accepted — Low — server does not check `Request.protocol_version`
- **Evidence.** `service.rs:70-147` never reads `request.protocol_version`; the
  only uses write the constant into replies (`:161,255`). The host checks at
  `grpc.rs:516` and `sidecar.rs:299`; ADR 0001 §3 requires a protocol error.
- **Correction.** None; the review is right.
- **Disposition.** `10-server-resource-bounds` (extend): one check at the top of
  `dispatch`, a sidecar-guide bullet, and a server unit test.
- **Status update (2026-12-26): fixed.** `crates/flex-odbc-server/src/service.rs:63-68`;
  test `tests.rs:2306`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §2.4
  marks fixed.

### SEC059 — accepted — Low–Medium — diagnostic text has no length bound
- **Evidence.** `DiagSink::set`/`push` store `message.into()` with no cap
  (`sdk/src/odbc/diag.rs:69-105`; `MAX_RECORDS = 16` bounds count only).
  `response.rs:51` formats a second `String`; `diag.rs:120-122` clones every
  message per `SQLGetDiagRec` (`ffi/diagnostics.rs:32,82,128,238`);
  `grpc.rs:562-568` copies `status.message()`.
- **Correction.** Worse than the review states: a 64 MiB message is held twice
  per failed call and copied per diagnostic call.
- **Disposition.** `10-wire-evolution` (extend): 4 KiB truncation on a char
  boundary, control-character stripping except `\n`/`\t`, and a borrow/copy of
  only the requested record.
- **Status update (2026-12-26): fixed.** `sdk/src/error.rs:506-525`;
  `sdk/src/odbc/diag.rs:801-809`; `diag.rs:18`; tests `diag.rs:1403,1448`,
  `error.rs:915`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §2.5
  marks fixed.

### SEC060 — accepted — High — unbounded normalizer recursion and quadratic rescans
- **Evidence.** Five recursion sites: `mappings.rs:256` (`rewrite_count_big`),
  `:365`, `:374`, `:396`, `:414`; `map_escape` rescans at `:320`; `escape_span`
  (`:286-315`) and `find_matching_paren` (`:454-477`) walk to the end on no
  match. Six entrypoints: `statement.rs:551,614,772,848` and
  `connection.rs:1263,1365`; no depth cap and no fuzz target.
- **Correction.** The review's scale is wrong in both directions: measured
  overflow at ~3,000 nested `{fn` levels (~24 KB, 8 units per level), not tens
  of thousands; it omits `SQLNativeSql[W]` and the unterminated-`COUNT_BIG(`
  quadratic trigger. High stands and is more exploitable.
- **Disposition.** `10-sql-rewrite-safety` Part 2: `MAX_ESCAPE_DEPTH` with
  pass-through, an O(n) brace/paren match table, a fuzz target, and a
  10k-nesting regression.
- **Status update (2026-12-26): fixed.** `sdk/src/odbc/sql_normalize/mappings.rs:35,376,456`;
  tests `mappings.rs:1238,1268`; fuzz target `sql_normalize`; `fuzz.yml:44-45`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §3.1
  marks fixed.

### SEC061 — accepted-partial — Medium — bracket subscript corruption; dialect gaps by design
- **Evidence.** `engine.rs:64-109,78-81` starts a `BracketIdentifier` at any
  `[`; `mappings.rs:188-192` rewrites every terminated bracket, so
  `ARRAY[1,2]` → `ARRAY"1,2"` and `m['k']` → `m"'k'"`. `skip_quoted`
  (`:130-144`) has no backslash escape; `$tag$` and MySQL `#` are unknown.
- **Correction.** The review misquotes ADR 0017: §2 passes only unrecognized
  text through and §3 maps `[identifier]` → `"identifier"`; the defect is a
  subscript wrongly recognized as an identifier. The dollar-quote/backslash gaps
  need a PG/MySQL backend, excluded by the ODBC-only corpus
  (`docs/deferred.md:477-478`); a framework limitation, not a corpus defect.
- **Disposition.** `10-sql-rewrite-safety` Part 1 (absorbs the held
  `10-normalizer-bracket-context`): context-aware bracket recognition, goldens,
  and an ADR 0017 §3 plus sidecar-guide amendment. No dialect opt-in (reverses
  ADR 0017 §7).
- **Status update (2026-12-26): fixed.** `sdk/src/odbc/sql_normalize/engine.rs:147-177`;
  `engine.rs:88,133`; tests `engine.rs:432-450`, `mappings.rs:1328-1358`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §3.2
  marks mostly fixed; m6 dialect gaps by design.

### SEC017 — accepted-partial — Low — ANSI double decode and lone-surrogate loss
- **Evidence.** `mappings.rs:74-80` decodes, normalizes, converts with
  `String::from_utf16_lossy`, and re-encodes; `statement.rs:551-552` decodes
  again. `platform.rs:1353-1386` uses flags 0; `:1398-1445` encodes with
  best-fit. The wide path runs `from_utf16_lossy` at `statement.rs:615`.
- **Correction.** The second decode cannot lose bytes (it decodes valid ACP
  output); the first round trip loses only invalid CP_ACP input. The reachable
  loss the review missed is the wide path: a lone surrogate becomes U+FFFD,
  contradicting ADR 0017 §2 and `docs/deferred.md:431`.
- **Disposition.** `10-sql-rewrite-safety` Part 3: normalize once;
  `MB_ERR_INVALID_CHARS` + `22018`; correct ADR 0017 §2 and the deferred text.
- **Status update (2026-12-26): still open (partially fixed).** Fixed:
  `sdk/src/odbc/sql_normalize/mod.rs:191`;
  `sdk/src/odbc/ffi/statement/exec.rs:578-597`; call sites `:808-816,1082-1091`;
  `sdk/src/odbc/ffi/connection.rs:2051-2060,2173-2186`. Residual:
  `sdk/src/odbc/ffi/strings.rs:161-168` lossy `read_wide_string` at
  `connection.rs:208,483,704`, `catalog.rs:264,307`, `attributes.rs:134`,
  `descriptor.rs:1175`; `sdk/src/odbc/convert/parameter/mod.rs:893,1071` are
  direct `String::from_utf16_lossy` calls on `SQL_C_WCHAR` parameter data.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §3.3
  marks fixed per ledger scope; this ledger keeps the residual open (see
  Disputes).
- **Status update (2026-12-28): fixed.** `sdk/src/odbc/ffi/strings.rs`
  `read_wide_string` decodes with `String::from_utf16` and returns
  `DriverError::InvalidUtf16` on a lone surrogate. The wide callers
  (`connection.rs` `SQLConnectW`/`SQLDriverConnectW`/`SQLBrowseConnectW`/
  `SQLSetConnectAttrW`, `catalog.rs` wide filters,
  `statement/attributes.rs` `SQLSetCursorNameW`, `statement/descriptor.rs`
  `SQLSetDescFieldW`) post `SQL_ERROR`/`22018` for a lone surrogate and keep
  `HY090` for an invalid length;
  `sdk/src/odbc/convert/parameter/mod.rs` rejects a lone surrogate in bound
  and data-at-execution `SQL_C_WCHAR` parameter data with
  `ConvertError::invalid_character` (`22018`). Valid UTF-16 is unchanged.

### SEC062 — by-design — Low — `{fn <any>(…)}` drops braces with no allowlist
- **Evidence.** `mappings.rs:392-397` drops the braces, but ADR 0017 §3 line 93
  mandates it and `mappings.rs:819-832` pins `{fn UCASE([a])}` → `UCASE("a")`.
  Braces are validated by `escape_span`; only the name has no allowlist, which
  is the ADR's "any other function" rule.
- **Correction.** The review frames a documented decision as a defect. An ODBC
  scalar map (`UCASE→UPPER`, `IFNULL→COALESCE`) is a new ADR decision.
- **Disposition.** No task.
- **Status update (2026-12-26): by-design (re-verified).**
  `sdk/src/odbc/sql_normalize/mappings.rs`; ADR 0017 §3; tests
  `mappings.rs:819-832`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §3.4
  marks by design.

### SEC063 — accepted — Medium — TOP rewrite duplicates OFFSET/FETCH/LIMIT
- **Evidence.** `top_rewrite` calls `has_top_level_disqualifier`
  (`mappings.rs:152-156`), which checks only `;`, `UNION`/`EXCEPT`/`INTERSECT`,
  `OPTION`, `FOR` (`:509-539`) and a trailing line comment; it does not
  disqualify an existing `OFFSET`/`FETCH`/`LIMIT` or a second `TOP`. `SELECT TOP
  5 … OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY` becomes invalid SQL with two FETCH
  clauses.
- **Correction.** The review missed this; a correctness bug (invalid SQL).
- **Disposition.** `10-sql-rewrite-safety` Part 4: disqualify on a top-level
  `OFFSET`/`FETCH`/`LIMIT`/second `TOP`; golden.
- **Status update (2026-12-26): fixed.** `sdk/src/odbc/sql_normalize/mappings.rs:866`;
  tests `mappings.rs:1328-1358`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 does not address this
  finding (ours-only).

### SEC018 — accepted-partial — Low — env-var seams compiled into release
- **Evidence.** Three path-moving variables, not two: `FLEX_ODBC_ODBCINST_ROOT`
  (`sdk/src/config.rs:35,275-283`), `FLEX_ODBC_OAUTH_CACHE_ROOT`
  (`sdk/src/platform.rs:49,139-156`), and `FLEX_ODBC_ODBCINI_ROOT`
  (`sdk/src/setup_engine/registry.rs:23,92-95`). `FLEX_ODBC_SCHEME_ROOT` was
  removed with the custom-scheme redirect removal
  (`8-remove-oauth-custom-scheme`, owner decision 2026-12-17).
- **Correction.** The code matches the documented deployment/test seam
  (ADR 0007:141, ADR 0021:86, CLAUDE.md; ADR 0005:234 calls `ODBCINI_ROOT`
  test-only). The cache-swap detail is refuted: DPAPI user-scope blobs
  cannot be decrypted by another user; only deletion/DoS is possible.
- **Disposition.** No task (documented seam). Ledger note: `ODBCINI_ROOT` is
  broader than its ADR; a future consistency change. `FLEX_ODBC_SCHEME_ROOT`
  is removed with the custom-scheme redirect removal.
- **Status update (2026-12-26): still open (documented seam).**
  `sdk/src/config.rs:36`; `sdk/src/platform/token_store.rs:25`;
  `sdk/src/setup_engine/registry.rs:23,92-95`; not `cfg(test)`-gated.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.1
  and m1 (matched; still open documented seam).

### SEC064 — accepted — Low–Medium — launch and pipe trust hardening
- **Evidence.** `validate_launch_path` checks absolute/exists/is_file only
  (`sdk/src/config.rs:570-587`); the spawn path (`launcher.rs:666-704` →
  `platform.rs:1595-1621`) does no owner/DACL/signature check.
  `validate_launch_args` checks only for `{port}` (`config.rs:589-604`), so
  `--bind 0.0.0.0:{port}` passes. The OAuth pipe
  (`platform/oauth_pipe.rs:84-98`, `oauth/scheme.rs:31-38`) was removed by
  `8-remove-oauth-custom-scheme` (owner decision 2026-12-17).
- **Correction.** The review's "default DACL gives Everyone read" is false: the
  default admits the token user, SYSTEM, and Administrators, and a remote client
  has no local PID. The OAuth pipe findings are superseded by
  `8-remove-oauth-custom-scheme`; the launch-path findings remain.
- **Disposition.** `10-secrets-auth` Part 6: spawn-time owner/DACL check
  rechecked on relaunch; reject a non-loopback `--bind`. The OAuth pipe
  DACL/flags and deterministic-name items are superseded by
  `8-remove-oauth-custom-scheme`.
- **Status update (2026-12-26): fixed** (residual parent-folder gap is SEC007,
  fixed 2026-12-30 by task SEC007, ADR 0042).
  `sdk/src/config.rs:750-775,779-793,855-882`; `sdk/src/launcher.rs:1225`;
  `sdk/src/platform/security.rs:108-118`; tests `launcher.rs:1561`,
  `security.rs:551-762`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.2
  marks mostly fixed; folder DACL gap is SEC007.

### SEC065 — by-design — Low — loopback listener first-connection-wins
- **Evidence.** `serve_one` accepts one socket and drops the listener
  (`sdk/src/oauth/interactive.rs:216-248`); `handle_callback` (`:250-294`)
  validates path/state and errors on mismatch.
- **Correction.** ADR 0009:879-881 and the phase-8 spec `:326-327` freeze the
  one-shot listener; "keep listening" reverses a recorded decision. Low DoS.
- **Disposition.** No task.
- **Status update (2026-12-26): by-design (re-verified).**
  `sdk/src/oauth/interactive.rs` `serve_one`; `handle_callback`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.4
  and m8 (matched; by design).

### SEC066 — accepted-partial — Medium — authorization policy fails open on ungoverned operations
- **Evidence.** `governed_operation` ends `_ => return None`
  (`crates/flex-odbc-server/src/authorization.rs:103-127`); `dispatch` runs the
  policy only `if let (Some(operation), Some(policy))` (`service.rs:82-89`);
  `Cancel` returns before the gate (`:75-77`); `body: None`/unknown reaches the
  handler. The same `_ => null` list is in C# `GrpcService.cs:244-270` and Java
  `GrpcService.java:224-269`.
- **Correction.** `free_cursor`, `auth_config`, and the fixed principal are
  recorded exemptions (ADR 0007 §4a `:320-326`; phase-7 spec `:73,136`), not
  fail-open defects. Genuine gaps: `set_pos` (a positioned UPDATE/DELETE
  bypasses a write-deny policy), `more_results`, `enumerate`, and `body:
  None`/unknown (no policy and no audit). Medium for `set_pos`/`enumerate`/
  unknown, Low otherwise; the mTLS-principal change needs an ADR amendment.
- **Disposition.** `10-secrets-auth` Part 7: add the three operations in Rust,
  C#, and Java; make the match exhaustive; reject `body: None` when a policy is
  configured; amend ADR 0007 §4a and the phase-7 spec first.
- **Status update (2026-12-26): fixed.** `crates/flex-odbc-proto/build.rs:4-32`;
  `crates/flex-odbc-server/src/authorization.rs:136-146,149-262`;
  `service.rs:121-140`; C# `GrpcService.cs:96,261,307`; Java
  `GrpcService.java:86,238,308-389`; tests `tests.rs:1886-1933,1954-1996,2011-2023`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.5
  marks fixed.

### Queue mapping
| G6 | Task |
|---|---|
| SEC049, SEC052, SEC015, SEC053, SEC054, SEC064, SEC066 | `10-secrets-auth` (new, lane 2) |
| SEC050, SEC051 | `8-oauth-sidecar-config` (owner decision 2026-12-17: SEC050 resolved by the reserved cross-name check contract; SEC051 accepted by design under sidecar-authoritative provider configuration) |
| SEC060, SEC061, SEC017, SEC063 | `10-sql-rewrite-safety` (new, lane 2; absorbs the held `10-normalizer-bracket-context`) |
| SEC016, SEC057, SEC058 | `10-server-resource-bounds` (extend: hello repeat, RPC-drop guard, per-call deadline, envelope version) |
| SEC056 | `10-transport-runtime` (extend) and `10-server-resource-bounds` (server half) |
| SEC059 | `10-read-path-cost` (extend Part 6) |

The RPC-drop and diagnostic-cap extensions were placed on pending tasks
(`10-server-resource-bounds`, `10-read-path-cost`) instead of the already
claimed `10-call-lifetime` and `10-wire-evolution`, because the runner builds
the PR body from the goal it read at claim time; an in-flight goal edit would
claim unimplemented scope. Both pending tasks run after the claimed ones.
| SEC055, SEC062, SEC018, SEC065 | No task (ledger only: fixed/by-design/documented seam) |

The custom-scheme parts of SEC054, SEC018, and SEC064 are superseded by
`8-remove-oauth-custom-scheme` (owner decision 2026-12-17).

Counts: **9 accepted** (SEC052, SEC053, SEC054, SEC056, SEC058, SEC059, SEC060, SEC063, SEC064), **1 resolved by
contract** (SEC050, `8-oauth-sidecar-config`), **6 accepted-partial** (SEC049, SEC015,
SEC061, SEC017, SEC018, SEC066), **3 by-design** (SEC051, SEC062, SEC065), **1 already-fixed** (SEC055),
**2 already-queued** (SEC016, SEC057).

**2026-12-26 re-verification:** 14 fixed (SEC049, SEC050, SEC052, SEC053, SEC054, SEC056, SEC057, SEC058, SEC059, SEC060, SEC061, SEC063, SEC064, SEC066),
4 still open (SEC015, SEC016, SEC017, SEC018), 4 by-design (SEC051, SEC055, SEC062, SEC065).
SEC054 argv, SEC057 cancel-before-policy, SEC049 browse residual, and SEC064 residual
SEC007 remain as noted in each section.

**`10-secrets-auth` implementation scope.** After `3fdd0ef6` and
`8-remove-oauth-custom-scheme`, the task lands Part 1 (wire and
`RequestContext` redaction), Part 3 (WinHTTP redirect refusal at the token,
discovery, and device consumers), Part 4 (zeroize on token paths,
`skip_debug` and redacting `Debug`, form-field zeroization including
`device_code`; send-by-value already landed in `fdbaccda`), Part 5 (launch-token
mint and `InvalidLaunchArgs` diagnostics), Part 6 (spawn-time launch-path DACL
and non-loopback `--bind` rejection), and Part 7 (governed `set_pos`,
`more_results`, and `enumerate`, `EnumerateResponse` denial, and `body: None`
rejection in Rust, C#, and Java). Part 2(a) is already satisfied on main by
`3fdd0ef6`; Part 2(b) is removed under the sidecar-authoritative model (SEC051 by
design). The custom-scheme helper and OAuth named pipe are removed and are not
part of the task.

**`10-sql-rewrite-safety` implementation scope.** The task closes SEC060, SEC061,
SEC017, and SEC063 to the extent frozen in
`docs/test-specs/phase-10/sql-rewrite-safety.md`:
- SEC061 (bracket context): a `[` starts a bracketed identifier only when the
  immediately preceding code unit is start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
  passes through unchanged. `ARRAY[1,2]`, `arr[1]`, `m['k']`, and nested
  subscripts stay unchanged; existing bracket goldens stay green.
- SEC060 (recursion and rescans): `MAX_ESCAPE_DEPTH` (64) with verbatim
  pass-through at depth 64 and deeper; one O(n) brace/paren match table so
  `escape_span` and `find_matching_paren` are O(1); no `scan_units(content)`
  rescan in `map_escape`; an unterminated-`COUNT_BIG(` guard; a 10,000-nesting
  regression, an unterminated-`{fn` timing bound, and a `sql_normalize` fuzz
  target wired into `fuzz/Cargo.toml` and the fuzz workflow.
- SEC017 (encoding): ANSI entrypoints decode `CP_ACP` once with
  `MB_ERR_INVALID_CHARS` and post `SQL_ERROR`/`22018` on invalid input with no
  request; `SQLExecDirect`/`SQLPrepare` send the normalized `String` directly;
  `SQLNativeSql` re-encodes `CP_ACP`; wide wire entrypoints convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request; `SQLNativeSqlW` stays host-local and preserves lone surrogates.
- SEC063 (TOP disqualifiers): the `TOP` rewrite is disqualified by a top-level
  `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP`, in addition to the
  existing disqualifiers; `SELECT TOP 5 ... OFFSET 10 ROWS FETCH NEXT 5 ROWS
  ONLY` passes through unchanged.
The `.claude/rules/wire-protocol.md` edit is operator-owned and recorded in
`docs/deferred.md` (2026-12-18).

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/06-security-resilience-review.md` (Grok,
Pass 6 re-run, reviewed `main` `8bda09a2`, 2026-12-24). Reconciled 2026-12-27
against this ledger at `ea76897d` (code identical to the audit base `64fbc701`
for `sdk/`, `crates/`, and `.github/workflows/dependabot-auto-merge.yml`). The
review's 14 findings (2 High, 3 Medium, 9 Minor) are diffed by substance, not
ID. Every Grok-only finding was re-verified in code at `ea76897d`. No source,
test, spec, baseline, or configuration changed in this reconciliation.

Counts: **9 matched** (H2, M1, M2, m1, m2, m3, m5, m6, m8), **5 Grok-only**
(H1, M3, m4, m7, m9; added as SEC010–SEC014), **8 ours-only findings** (SEC001–SEC005, SEC008,
SEC009, SEC063; plus ledger entries Grok did not address, listed below).

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| H2 | High | SEC006 (fixed) | Device-code `verification_uri_complete` opened with no `https` check; now gated on `https://` plus no whitespace/control characters before launch. |
| M1 | Medium | SEC016 (open, partly fixed) | Auth after decode, no accepted-connection cap; Grok adds no TLS handshake timeout. |
| M2 | Medium | SEC007 (fixed (2026-12-30, task SEC007)) | Launch DACL check now covers parent and ancestor folders; executable and parent handles held through spawn (ADR 0042). |
| m1 | Low | SEC018 (open, documented seam) | Env overrides move the trust root. |
| m2 | Low/Info | SEC055 / accepted by design | `constant_time_eq` length early-return. |
| m3 | Low | SEC055 / accepted by design | `PWD` echoed in `OutConnectionString`. |
| m5 | Low | accepted by design | Failed launch logs `SidecarLaunchArgs` and stderr tail; token is on stdin, not argv. |
| m6 | Low | SEC061 (fixed; dialect gaps by design) | `tsql` dollar quotes and backslash escapes not lexed. |
| m8 | Low | SEC065 (by design) | Loopback listener first-connection-wins. |

Grok's progress table also confirms the status of the Dec 16 findings:
SEC049, SEC050, SEC052, SEC053, SEC054, SEC056, SEC057, SEC058, SEC059, SEC060, SEC061,
SEC064, SEC066 fixed; SEC051, SEC055, SEC062, SEC065 by design; SEC016 partly fixed
(M1); SEC018 still open documented seam (m1); SEC015 and SEC017 marked fixed by
Grok but still open (partially fixed) in this ledger (see Disputes). Grok does
not address SEC063 (TOP rewrite) or SEC001–SEC005, SEC008, SEC009.

### Grok-only findings (added as SEC010–SEC014)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| H1 | SEC010 | High | A gRPC `DeadlineExceeded` maps to fatal `IpcError::Protocol`, so a timed-out call shuts the session down | fixed (2026-12-28, task CMP025) |
| M3 | SEC011 | Medium | `SetupProvider` exe is spawned with no DACL or SHA-256 check | fixed (2026-12-29, task SEC011) |
| m4 | SEC012 | Low | Token-response reserved-name check omits `id_token` | fixed |
| m7 | SEC013 | Low | `read_material` reads token, cert, and key files with no size cap | fixed |
| m9 | SEC014 | Low | Dependabot minor/patch updates auto-merge with no human review | accepted by owner decision (2026-12-31, task SEC014) |

### Ours-only findings (missed by Grok)

| Deliverable entry | Ours-only finding |
|---|---|
| SEC001 | Two dismissed alerts (#6, #26) fall outside every approved class; Grok does not review the dismissed-alert ledger. Closed 2026-12-31 (task SEC001): recorded as documented deviations with the operator-supplied dismissal metadata; no policy widening. |
| SEC002 | Two CodeQL refusal paths have no self-test; Grok does not review the runner self-tests. |
| SEC003 | Bearer token copied into a non-zeroized `String` and session metadata (fixed); Grok's §1.4 marks the area fixed without naming this finding. |
| SEC004 | Rust shared server bearer compare was not constant-time (fixed); Grok's §1.6/m2 only notes the length early-return. |
| SEC005 | Policy prose versus CI `cargo deny` scope (`bans` omitted); Grok does not review the policy/CI drift. Fixed 2026-12-30 (task SEC005): CI runs bare `cargo deny check`. |
| SEC008 | Policy fuzz-target list omits `sql_normalize`; Grok notes the fuzz target exists but not the policy drift. Fixed 2026-12-31 (task SEC008): the policy list includes `sql_normalize`. |
| SEC009 | Detached `fuzz/Cargo.lock` and NuGet/Maven dependencies have no vulnerability/license scan; Grok does not address this coverage gap. Fixed 2026-12-30 (task SEC009): CI scans `fuzz/Cargo.toml` with `cargo deny`; the NuGet/Maven residual gap is recorded as `SEC048-nuget-maven-dependency-scan-gap`. |
| SEC063 | TOP rewrite duplicates OFFSET/FETCH/LIMIT (fixed); Grok does not mention the TOP rewrite. |

### New findings (SEC010–SEC014)

#### SEC010 — H1 — High — gRPC `DeadlineExceeded` kills the session

- **Evidence.** `sdk/src/ipc/grpc.rs:807-826` (`map_status`; the fallback at
  `:820-824` returns `IpcError::Protocol`), `:842-847` (`is_fatal` treats
  `Protocol` as fatal), `:523-530` (`Shared::record` marks the transport dead),
  `:587-591` (`GrpcReceiver::recv` marks the transport dead on `Protocol`),
  `:683-700` (`with_deadline` attaches `grpc-timeout`); `sdk/src/error.rs:572-582`
  (`transport_applied_fate` excludes `Protocol`); `sdk/src/config.rs:49`
  (`DEFAULT_TRANSPORT_MAX_CALL` 300 s); `sdk/src/session.rs:607-618,629-631`
  (the host's local timer maps a missed deadline to `IpcError::Timeout`).
- **Trigger.** A slow query or slow remote sidecar hits the gRPC timeout; the
  peer/tonic reports `DeadlineExceeded` before the host's local timer fires.
- **Consequence.** `map_status` turns `DeadlineExceeded` into `Protocol`, which
  is fatal, so the whole session is torn down instead of returning a per-request
  timeout (`HYT00`). All statements and connections on the channel fail.
- **Problem.** The result depends on which timer wins the race: the host's
  local timer keeps the session, the gRPC status kills it.
- **Smallest proposed fix.** Map `Code::DeadlineExceeded` to
  `IpcError::Timeout { deadline_ms }` (or a per-request timeout error) in
  `map_status`; add a test where the server lets `grpc-timeout` expire.
- **Scope.** One reviewable PR in `sdk/src/ipc/grpc.rs` plus a test.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 H1);
  re-verified at HEAD `ea76897d`.

#### SEC011 — M3 — Medium — `SetupProvider` exe is spawned with no DACL or hash check

- **Evidence.** `sdk/src/setup_engine/provider.rs:239-244` (`from_command` only
  calls `CommandSpec::parse_absolute`), `:272-278` (`Command::new(...).spawn()`);
  `sdk/src/platform.rs:87-116` (`parse_absolute` checks absolute and `is_file()`
  only); `sdk/src/config.rs:73,1013` (`SetupProvider` read from the driver key);
  `sdk/src/setup_engine/engine.rs:398` (`SetupProvider::from_config`). Compare
  `sdk/src/config.rs:750-775,779-793` and `sdk/src/platform/security.rs:108-118`
  (the sidecar launch path checks the exe DACL and optional SHA-256).
- **Trigger.** An admin sets `SetupProvider` to an exe in a user-writable
  folder; a local user replaces it; the next DSN setup dialog or prompted
  `SQLDriverConnect` runs it.
- **Consequence.** The same risk SEC064 fixed for `SidecarLaunch` applies to the
  setup provider: a replaced exe runs as the user who opens the dialog.
- **Problem.** The setup provider is an exe named in the driver key and started
  by the driver, but it gets none of the launch-path DACL or hash checks.
- **Smallest proposed fix.** Call `check_launch_path_dacl` (and the
  parent-folder check from SEC007) on the provider program before spawn, and add an
  optional `SetupProviderSha256` pin.
- **Scope.** One reviewable PR in `sdk/src/setup_engine/provider.rs` and
  `sdk/src/config.rs` plus tests.
- **Status.** fixed (2026-12-29, task SEC011) — `SetupProvider::invoke` checks the
  provider program with `check_launch_path_dacl_guard`, holds the file handle
  across `Command::spawn()`, and checks the optional `SetupProviderSha256` pin
  before spawn; SEC007's parent-folder/ancestor directory DACL check and held
  immediate-parent handle landed 2026-12-30 (task SEC007, ADR 0042), so the same
  guard now checks the containing directories too. From the Grok review
  reconciliation (Grok 2026-12-24 M3); re-verified at HEAD `ea76897d`.

#### SEC012 — m4 — Low — token-response reserved-name check omits `id_token`

- **Evidence.** `sdk/src/oauth/config.rs:122-161` (`TokenResponseFields::validate`;
  `DEFAULT_NAMES` at `:134-140` lists `access_token`, `token_type`,
  `expires_in`, `refresh_token`, `scope`, but not `id_token`);
  `sdk/src/oauth/token.rs:276-280` (`parse_token_response` reads the
  `fields.access_token` key from the JSON); `sdk/src/oauth/token.rs:178`
  (comment names `id_token` as an unknown field).
- **Trigger.** A sidecar sets `access_token = "id_token"` in
  `token_response_fields`.
- **Consequence.** The check accepts it because `id_token` is not a reserved
  default name; the host reads the ID token from the token response and sends
  it to the sidecar as the access token.
- **Problem.** A gap in the SEC050 reserved cross-name fix.
- **Smallest proposed fix.** Add `id_token` to the reserved names in
  `TokenResponseFields::validate` (and its unit matrix).
- **Scope.** One reviewable PR in `sdk/src/oauth/config.rs` plus a unit test.
- **Status.** fixed (2026-12-28) — `TokenResponseFields::validate` reserves
  `id_token` alongside the five RFC 6749 default names
  (`sdk/src/oauth/config.rs:122-163`); unit matrix `:1842`; fixtures
  `test-harness/tests/oauth_flows.rs` and `test-harness/tests/auth_wire.rs`
  (`provider_validation_failures_are_im001_end_to_end`). From the Grok review
  reconciliation (Grok 2026-12-24 m4); re-verified at HEAD `ea76897d`.

#### SEC013 — m7 — Low — `read_material` reads token, cert, and key files with no size cap

- **Evidence.** `sdk/src/transport.rs:622-629` (`read_material` calls
  `std::fs::read(path)` with no size bound); callers `:632` (`read_pem_certs`),
  `:654` (`read_pem_key`), `:712` (`read_token_file`).
- **Trigger.** A token, certificate, or key file of arbitrary size.
- **Consequence.** The whole file is read into memory; a large or wrong file
  can exhaust memory or stall the connect path. The path is admin
  configuration, so impact is low.
- **Problem.** No size cap on the material read.
- **Smallest proposed fix.** Cap the read (for example a bounded read with a
  fixed maximum) and return a configuration error above the cap.
- **Scope.** One reviewable PR in `sdk/src/transport.rs` plus a unit test.
- **Status.** fixed (2026-12-28) — `read_material_capped` checks
  `std::fs::metadata(path)?.len()` against the per-material cap (token 64 KiB,
  PEM cert/key 1 MiB) with a strict `>` before `std::fs::read`
  (`sdk/src/transport.rs:623-651`); tests `:1316-1472`; fixture
  `test-harness/tests/read_material_cap.rs`. From the Grok review
  reconciliation (Grok 2026-12-24 m7); re-verified at HEAD `ea76897d`.

#### SEC014 — m9 — Low — Dependabot minor/patch updates auto-merge with no human review

- **Evidence.** `.github/workflows/dependabot-auto-merge.yml:20-33` (the
  `auto-merge` job runs `gh pr merge --auto --squash` for every Dependabot PR);
  `.github/dependabot.yml:10-11` (a green Dependabot PR enables auto-merge and
  merges once required checks pass); `.github/dependabot.yml:27-30,46-49,64-67,82-85,100-103,118-121`
  (major bumps ignored for Cargo, NuGet, and Maven; GitHub Actions majors stay
  enabled at `:7-8,123-137`).
- **Trigger.** A Dependabot minor or patch update PR passes the required
  checks.
- **Consequence.** The update merges with no human review. Actions are pinned
  by SHA and `cargo deny` runs, which lowers the risk, but a compromised or
  malicious minor/patch release can land without review.
- **Problem.** The auto-merge policy has no human-review gate for dependency
  updates.
- **Smallest proposed fix.** Require human review for dependency PRs, or
  restrict auto-merge to a narrower class (for example patch-only or a trusted
  allowlist); record the decision in the policy.
- **Scope.** One CI/policy PR.
- **Status.** accepted by owner decision (2026-12-31, task SEC014); rationale in
  `docs/security-review.md` under "Dependency update policy". From the Grok
  review reconciliation (Grok 2026-12-24 m9); re-verified at HEAD `ea76897d`.

### Suggested order (Grok reconciliation)

1. **SEC010** — high; map `DeadlineExceeded` to a per-request timeout so a timed-out
   call keeps the session.
2. **SEC011** — medium; apply the launch DACL/hash check to `SetupProvider`.
3. **SEC012** — low; add `id_token` to the reserved token-response names.
4. **SEC013** — low; cap `read_material`.
5. **SEC014** — low; decided 2026-12-31: keep the current Dependabot minor/patch
   auto-merge policy; no workflow change.

### Disputes / uncertainties

- No finding is disputed.
- SEC015 vs Grok: Grok's progress table §1.4 marks secrets in non-zeroized
  buffers fixed; this ledger now agrees. The 2026-12-26 residual
  (`sdk/src/odbc/auth/material.rs:164` and
  `sdk/src/odbc/auth/oauth_flow.rs:745` plain `OAuth2Auth.access_token`,
  `oauth_flow.rs:674` retry body clone) is fixed by the 2026-12-28
  `OAuth2Auth`/`Request` drop zeroization
  (`crates/flex-odbc-proto/src/lib.rs`).
- SEC017 vs Grok: Grok's progress table §3.3 marks ANSI double decode fixed
  "per ledger scope; not re-checked line by line"; this ledger keeps SEC017 open
  (partially fixed) because `sdk/src/odbc/ffi/strings.rs:161-168` still uses
  `String::from_utf16_lossy` and `sdk/src/odbc/convert/parameter/mod.rs:893,1071`
  are direct lossy calls. No status change.
- SEC010 severity: Grok rates H1 High; this ledger keeps High (a timed-out call
  tears down the whole session, affecting all statements and connections on the
  channel).
- SEC011 severity: Grok rates M3 Medium; this ledger keeps Medium (same risk class
  as SEC064/SEC007 for a driver-key exe).
- SEC012–SEC014 are Low per Grok; kept Low.
- Grok's line numbers are from `8bda09a2`; this ledger cites `ea76897d` (code
  identical to the audit base `64fbc701` for the cited files). For example Grok
  cites `sdk/src/ipc/grpc.rs:725-746` for `map_status`; at `ea76897d` it is
  `:807-826`.
