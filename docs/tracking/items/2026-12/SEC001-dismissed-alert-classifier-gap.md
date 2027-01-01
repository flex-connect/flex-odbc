---
id: SEC001-dismissed-alert-classifier-gap
kind: issue
state: resolved
status_text: resolved (2026-12-31, task S1, PR #1205)
title: Dismissed alerts #6 and #26 fall outside every approved-false-positive class; the current classifier would refuse both
date: 2026-12-27
track: security
priority: low
effort: L
rationale: Dismissed alerts #6 and #26 fall outside every approved-false-positive class; the current classifier would refuse both
evidence: `scripts/queue-runner/delivery.ps1` dismissal policy, alert triage trail
action: re-triage #6 and #26 through the runner (the only alert mutator) under the current policy, or record them as documented deviations with this evidence once `docs/deferred.md` is free again; do not widen the policy.
source: docs/security/agreed-findings.md
plan: PT-21
updated: 2026-12-31
---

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
  close S1 when that record exists. Evidence correction: with the current tree
  #6 classifies `ambiguous` (not `shipped`): `sdk/src/odbc/auth.rs` is 228
  lines, so line 1620 is past EOF (`delivery.ps1:176`); #26 is also `ambiguous`
  (`delivery.ps1:169`).
- **Status (2026-12-27).** Decided — documented-deviation record pending.
- PR: #1205
- Resolved (2026-12-31, task S1): #6 and #26 are recorded as documented
  deviations with the operator-supplied dismissal metadata and current-tree
  evidence in `docs/security/agreed-findings.md` (S1) and
  `docs/security-review.md` ("Documented deviations"); no policy widening.
