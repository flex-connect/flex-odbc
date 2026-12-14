# Agreed security findings

Current state (2026-12-14): the first security audit run is complete. It audited
`origin/main` @ `b86ae758` and accepted **five new low findings — S1–S5** — with
**0 rejected, 0 disputed, 0 withdrawn** this round. There were no prior findings
to carry; the ledger was seeded empty on 2026-12-13.

- Counts: **0 carried open, 0 closed this run, 5 new, 0 disputed, 0 withdrawn,
  0 rejected.** Cumulative: 5 findings, all accepted-open and all low. Header
  form: **5 accepted, 0 rejected, 0 disputed, 0 withdrawn.**
- Audit date: 2026-12-14. Base commit: `b86ae758` (`origin/main` at run start).
  Branch `feat/security-audit-20261214`. Base for the previous (seeded) ledger:
  `e5a2c97f`; it recorded no findings.
- Inputs: `docs/security/security-map.md` (cartographer refresh) and
  `docs/security/security-review.md` (evaluator, findings S1–S5). Both are
  git-ignored snapshots; this file is the tracked deliverable. Policy source:
  `docs/security-review.md` including its five-point checklist, automated
  checks, and approved-false-positive table (2026-12-12 test-only rows and the
  2026-12-13 perf-tool row), plus the `CodeQL test-only alerts` section of
  `docs/queue-lanes.md`.
- Dismissed-alert evidence: `.\scripts\codeql-alerts.ps1 -State dismissed
  -Format Json -OutFile target\codeql-dismissed.json` returned **48** dismissed
  alerts, numbers `1`–`33` and `89`–`103` (27
  `rust/cleartext-logging`, 21 `rust/hard-coded-cryptographic-value`). Every
  one was named and re-read at its current location; #103 is present
  (`tools/perf/src/lib.rs:60`, the approved perf-tool row). No alert was
  dismissed or un-dismissed by this audit.
- Reconciliation: one cartographer counter-round re-verified every finding and
  the requested policy claims in code (`file:line`). It **accepted S1–S5**,
  upheld the evaluator's correction that the "45 dismissed before 2026-12-12"
  claim is not a dismissal-date count, and corrected two imprecise map
  statements. Nothing remained disputed, so the optional second counter-round
  was not used.
- Role note: the queue brief permits only `task-tester` children. The
  cartographer and evaluator stages therefore ran as read-only `task-tester`
  instances against the same briefs (sonnet and opus respectively), and the
  architect performed the reconciliation and wrote this deliverable. No
  implementation code, test, spec, baseline, or configuration changed.
- Line numbers below are at base `b86ae758`.

These are findings, not a rewrite plan. Each is scoped to one reviewable change
through the normal roles.

## Queue intake (2026-12-14)

- Re-verified every accepted finding at current `origin/main` `6c09ec2f`: all
  five still reproduce, so none is `not-reproduced` and none was already
  covered by a queued task. `#588` shifted `scripts/queue-runner.ps1` line
  numbers, so the queued goals cite the current lines.
- Counts: **3 queued, 2 skipped (both operator-owned), 0 not-reproduced, 0
  already queued.** Each queued finding is one task, one PR, one reviewable
  change.
- Queued: **S2** (test coverage), **S3** (token zeroization), **S4**
  (constant-time compare), all on lane 1. Skipped: **S1** (an alert
  re-triage or documented-deviation decision) and **S5** (a policy
  prose-versus-CI-scope decision); both stay with the operator.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| S1 | low | policy / audit-trail coverage | Dismissed alerts #6 and #26 fall outside every approved-false-positive class; the current classifier would refuse both | `scripts/queue-runner.ps1` dismissal policy, alert triage trail |
| S2 | low | test coverage | Two `Get-CodeQlAlertLocationClass` refusal paths (line past EOF, unresolved braces) have no `delivery-codeql-dismissal` self-test | `scripts/queue-runner.ps1` self-tests |
| S3 | low | token zeroization | The bearer token is copied into a plain heap `String` and session-lifetime `AsciiMetadataValue`, neither zeroized | `sdk/src/ipc/grpc.rs` |
| S4 | low | authentication / timing | The Rust shared server compares the bearer token with ordinary `str` equality, unlike the constant-time C#/Java peers | `crates/flex-odbc-server/src/config.rs` |
| S5 | low | documentation / CI drift | The policy says CI runs "the same scan", but CI's `cargo deny check` omits `bans` | `.github/workflows/ci.yml`, `docs/security-review.md` |

### S1 — low — two dismissed alerts fall outside every approved class

- Evidence: `docs/security-review.md:69-75` (approved table plus "Any other
  rule or location is not covered"); classifier
  `scripts/queue-runner.ps1:2803-2826`. Alert #6 at
  `sdk/src/odbc/auth.rs:1620` classifies `shipped` (line 1620 precedes the
  file's single `#[cfg(test)]` at `:1784`). Alert #26 at
  `test-harness/src/bin/mock_sidecar.rs:7727` classifies `ambiguous`
  (`test-harness/src/bin/**` is not `test-harness/tests/**`,
  `sdk/abi-tests/tests/**`, `sdk/**`, or the perf-tool file). The current
  decision code refuses both and empties the dismissal set
  (`scripts/queue-runner.ps1:2906-2915`; self-tests `:6702-6709`, `:6737`).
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

### S2 — low — two refusal paths have no self-test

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

### S3 — low — bearer token copied into a non-zeroized String and session metadata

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

### S4 — low — Rust shared server bearer compare is not constant-time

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

### S5 — low — policy prose versus CI `cargo deny` scope

- Evidence: `docs/security-review.md:46-48` ("CI runs the same scan"); local
  gate `scripts/gate.ps1:82` runs bare `cargo deny check` (advisories, bans,
  licenses, sources); CI `.github/workflows/ci.yml:114` runs `cargo deny check
  advisories licenses sources`, omitting `bans`; `deny.toml` has no `[bans]`
  table.
- Problem: the policy statement is inaccurate. Practical impact is small
  because there is no `[bans]` configuration, so only the default bans lints
  differ, but the claim overstates CI coverage.
- Smallest proposed fix: run bare `cargo deny check` in CI, or narrow the
  prose to the explicit set; do not weaken the check.
- Scope: one PR touching either `ci.yml` or the policy sentence. Status:
  **open**.
- Skipped (operator): the resolution is a policy/CI-scope decision (run bare
  `cargo deny check` in CI or narrow the policy prose); either changes the
  security policy or CI scope and stays with the operator.

## Prior findings status

None. The seeded ledger recorded no findings; this run establishes the ledger
with S1–S5.

## Disputed — human decision required

None. Every finding was settled from code and artifacts in one counter-round;
all five were accepted, so no second counter-round was needed.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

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
  diagnostic record; the only token finding is the memory-residue gap S3.

## Unverified evidence (not findings)

- Per-alert dismissal reason, comment, dismissed-by, and dismissed-at:
  `scripts/codeql-alerts.ps1:74-88` does not project them and direct `gh` is
  denied in this lane. No dismissal comment was invented.
- Per-alert PR attribution: the projection omits `most_recent_instance.ref`.
- The prior map's "45 dismissed before the 2026-12-12 approval" claim is not a
  dismissal-date count: dismissal timestamps are unreadable. By creation date,
  33 alerts predate 2026-12-12 (#1–#33) and 15 are dated 2026-12-13 (#89–#103).
  45 is the test-only class count, not a date count.

## Suggested order

Ranked by security impact:

1. **S3** — a live residue of the bearer credential in the shipped DLL's TLS
   transport is the only finding that changes a security property in shipped
   code; the fix is small and local.
2. **S4** — a token-comparison timing channel, cheap to close and already
   closed in the C#/Java peers; defense-in-depth outside the shipped DLL.
3. **S1** — no live leak, but two dismissed alerts outside the standing policy
   weaken the audit trail the alert process depends on; resolve before the next
   code-scanning sweep.
4. **S2** — test coverage for two reachable refusal paths; prevents a future
   governance regression.
5. **S5** — documentation/CI accuracy; lowest impact, no behavior change.

## Deferred (operator)

Rule and agent-definition drift found this run, recorded here because queue
briefs cannot write under `.claude/` and the architecture audit owns
`docs/deferred.md` this round:

- `.claude/skills/security-audit/SKILL.md` and the `security-cartographer` /
  `security-evaluator` agent definitions describe spawning those two agents
  directly, but the queue brief permits only `task-tester` children. This run
  reused the briefs through read-only `task-tester` instances (sonnet for the
  cartographer, opus for the evaluator). An interactive session should
  reconcile the skill text and the queue role constraint, or add the two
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

## Cumulative rule

A repeated or scheduled run reads this ledger first, re-verifies every prior
finding against the current tree, carries every unresolved finding forward with
refreshed `file:line` evidence, adds new findings with the next unused IDs, and
never drops, renumbers, or reuses an ID. After writing, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/security/agreed-findings.md -Prefix S`.
The audit never edits source, tests, specs, baselines, configuration, or policy,
and never dismisses or un-dismisses a CodeQL alert.
