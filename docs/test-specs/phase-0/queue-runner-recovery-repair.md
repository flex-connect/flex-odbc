# Queue-runner delivery recovery: follow-up repair, scoped triage gate, and the repair role boundary (Phase 0)

This spec covers queued task `fix-triage-gate-scope-and-followup-repair`. It is a
**tooling** fixture for `scripts/queue-runner.ps1`, not an ODBC function capture:
there is no SQL Server reference page, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
change under `tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`,
`proto/`, `test-harness/src/bin/` (the mock), `samples/`, or `test-data/`. The
tester artifact is this spec plus failing self-test cases in
`scripts/queue-runner.ps1`; the coder implements the functions and the docs.
This spec does not implement them.

## Incident (2026-12-16)

PR #729 (task `7-build-sdk-register-launch-mode`) had a flaky Java check. The
architect's PR follow-up returned `repair`, but the runner ran only its
mechanical `gh pr checks --watch` wait, which cannot re-run a failed job; the
task then blocked into triage. The architect then edited
`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcTestSupport.java`
directly, which the role boundary forbids. Separately, `Invoke-TriageFixGate`
always ran the full `scripts/gate.ps1` with a 20-minute cap, so a one-line Java
test fix paid for the whole D3 gate; the gate timed out, the fix was refused,
and commit `fa3fb2c9` was left on the branch with no full SHA in the queue.

## Gaps

1. **Follow-up `repair` is advisory.** `Invoke-Delivery` runs the mechanical
   check wait first and then throws `PR follow-up requested repair ...`; the
   only architect→coder repair path exists in blocked recovery. A `repair`
   verdict needs a real repair route that preserves the repair budget (one per
   distinct failure signature, hard cap 3) and the identical-failure guard.
2. **The triage fix gate is unscoped.** `Invoke-TriageFixGate` runs the full D3
   gate with a 20-minute cap for every fix, and a gate timeout/failure leaves
   the fix commit unnamed in the queue (`last_error`/the settling `triage`
   event carry no full SHA).
3. **The recovery brief lets the architect repair directly.** It does not limit
   direct architect/triage repair to `scripts/`, `docs/`, and configuration, so
   driver, mock, and sample code can be edited outside `task-coder`.

## Chosen design (settled by the architect; do not redesign)

### Deliverable 1 — follow-up repair routes to the existing architect repair

- Keep the mechanical check wait first: it owns CodeQL-only dismissal and the
  stale-base refresh. If the wait passes, delivery continues to merge.
- If the wait fails and the follow-up verdict was `repair`, route the task to
  the architect repair brief instead of blocking:
  - status `pending`, stage `implemented`, attempts `0`, `claimed_at` /
    `claimed_by_pid` / `last_error` cleared;
  - one trailing `architect-repair` event with the existing detail format
    `architect repair <n>/<limit>: <reason>` and the extra fields
    `fingerprint`, `tip`, `kind`, `diagnosis`, `substantive`;
  - `failure_signature` mirrored from the event's fingerprint;
  - the delivery call returns a requeued result (not blocked, not done).
- The route reuses `Get-ArchitectRepairRefusal` **unchanged**. A refusal blocks
  with `PR follow-up requested repair for PR #<n>; repair refused: <reason>`.
- One implementation is shared with the triage `repair` verdict so the budget
  and identical-failure guard cannot diverge:
  `Invoke-ArchitectRepairRoute($Task, $Verdict)` returns
  `[pscustomobject]@{ Routed = <bool>; Refusal = <string>; Detail = <string>; Fingerprint = <string> }`.
  It calls `Get-ArchitectRepairRefusal`; on refusal it returns
  `Routed = $false` and the reason and mutates nothing; on success it performs
  the transition above and returns `Routed = $true`, the event detail, and the
  fingerprint. `Invoke-TriageVerdict`'s `repair` branch and the follow-up route
  both call it and format their own blocked message from `Refusal`.
- `ConvertFrom-PrFollowUpVerdict` gains an optional `Substantive` member
  (a `[bool]` or `$null`). It accepts a real JSON boolean and the spellings
  `true|yes|1` / `false|no|0` (case-insensitive), exactly like
  `ConvertFrom-TriageVerdict`, and still returns the last parseable verdict
  object in stdout. The follow-up brief's JSON contract gains
  `"substantive":false`.

### Deliverable 2 — path-scoped triage gate

New pure function
`Get-TriageGatePlan([string[]]$Paths)` returning
`[pscustomobject]@{ Kind = 'docs'|'java'|'full'; TimeoutMinutes = <int>; Command = @(...) }`:

| Kind | Condition | TimeoutMinutes | Command |
|---|---|---|---|
| `docs` | non-empty and every path is `docs/*` or a `*.md` outside `.claude/`, `config/`, `scripts/`, `.github/` (mirror `scripts/gate.ps1` `Test-DocsOnly`) | 5 | `gate.ps1 -Base origin/main` (the gate self-detects docs-only and skips Rust) |
| `java` | non-empty and every path is under `samples/java-sample/` | 12 | `mvn -B -f samples/java-sample/pom.xml verify` (exactly the Java CI job's test step) |
| `full` | otherwise, including an empty or mixed list | 20 | `gate.ps1 -Base origin/main` |

`Command` is the argv array the gate child runs (the executable is the current
PowerShell host, as today).

`Invoke-TriageFixGate([string]$Commit, [string[]]$Paths = @())` gains a
`-Paths` parameter and derives `TimeoutMinutes` and the command from
`Get-TriageGatePlan $Paths`. It keeps the `$script:TriageFixGatePath` test
override, the `HEAD == $Commit` check, the `origin` fetch, the bounded child
process, and the 12-line failure tail. Both callers pass their changed paths:
the triage `fix` verdict (`$changedPaths`) and the combined replay fix
(`$fixPaths`).

New pure helper
`Format-TriageFixRefusalDetail($Reason, $Commit, $Branch)`:

- commit present: `triage escalate: fix refused: <reason>; fix commit <full-sha> remains on <branch>`
- commit empty: `triage escalate: fix refused: <reason>`

`Invoke-TriageFixVerdict` uses it for the gate-timeout and gate-failure
refusals and records the result in the settling `triage` progress event, so the
commit is visible in the queue. (A pre-gate refusal with no verified commit has
no SHA clause.)

### Deliverable 3 — role boundary in the briefs

`Build-ArchitectRecoveryBrief`, `Build-ArchitectRepairBrief`, and
`Build-ArchitectPrFollowUpBrief` state the boundary:

- direct architect/triage repair is limited to `scripts/`, `docs/`, and
  configuration;
- a fix under `sdk/`, `proto/`, `test-harness/src/bin/` (the mock), or
  `samples/` is implemented by `task-coder`;
- `task-triage` is a leaf for mechanical/tooling diagnosis, never for driver,
  mock, or sample code.

`Build-ArchitectPrFollowUpBrief` also says a `repair` verdict runs the
mechanical check wait first and then routes to the architect repair brief
(budget one per distinct fingerprint, hard cap 3), instead of saying it blocks
the task.

## Acceptance self-test cases

All cases are host-only tooling (`replay: none`, `portability: host`). They live
in the `-SelfTestTooling` / `-SelfTestTriage` sections of
`scripts/queue-runner.ps1`, use the existing `Assert-Tl*` / `Assert-Tr*` helpers,
and build fake tasks with no queue file and no network.

### `-SelfTestTooling` (appended after the existing cases)

- `followup-repair-route` — `Invoke-ArchitectRepairRoute` routes a `pr_open`
  task whose `checks-failed` event carries fingerprint `fp-java` (no prior
  repair) to `pending`/`implemented`/attempts `0`, clears the claim and
  `last_error`, records one `architect-repair` event with detail
  `architect repair 1/3: ...` and `fingerprint`/`tip`/`kind`/`diagnosis`/
  `substantive`, and mirrors `failure_signature`; it refuses the same
  fingerprint, a spent budget of three `architect-repair` events, and
  substantive evidence, returning `Routed = $false` and a matching `Refusal`;
  `ConvertFrom-PrFollowUpVerdict` parses `substantive` as a bool and as
  `true|yes|1|false|no|0` and still returns the last verdict.
- `triage-gate-scope` — `Get-TriageGatePlan` returns `docs`/5 for
  `docs/developer/queue-lanes.md` + `README.md`, `java`/12 for a
  `samples/java-sample/...` path with the `mvn -B -f samples/java-sample/pom.xml verify`
  command, `full`/20 for an `sdk/` path, `full`/20 for a mixed docs+java list,
  and `full`/20 for an empty list; every scoped timeout is below 20.
- `triage-gate-refusal-detail` — `Format-TriageFixRefusalDetail` emits the
  exact `triage escalate: fix refused: <reason>` text with a 40-character SHA
  and the branch, and omits the SHA clause for an empty commit.

### `-SelfTestTriage` (appended at the end)

- `triage-brief-agent` (extended) — `Build-ArchitectRecoveryBrief` names
  `task-coder` for `samples/` on one line (the existing assertions stay).
- `triage-repair-brief-agent` — `Build-ArchitectRepairBrief` states the same
  `scripts/`/`docs/`/configuration limit and names `task-coder` for `samples/`.

The boundary assertions are appended after the existing triage cases so a red
`triage-brief-agent` does not abort the pre-existing cases; the extended case
name is kept for continuity.

The existing `delivery-followup-repair` case's comment and detail text are
updated to say a `repair` verdict proceeds to the mechanical wait and then
routes, not that it blocks. Its assertions stay green at the fixture commit
(`Get-PrFollowUpDeliveryStop 'repair'` is still `''` and the brief still says
`mechanical check wait`); the route itself, the refusal cases, and the brief's
repair-route wording are asserted by `followup-repair-route`, which is appended
after it.

## Expected outcomes

| Case | Command | Red at the fixture commit | Green after implementation |
|---|---|---|---|
| `followup-repair-route` | `.\scripts\queue-runner.ps1 -SelfTestTooling` | `Invoke-ArchitectRepairRoute` is not defined | route/refusal/parser assertions pass |
| `triage-gate-scope` | `.\scripts\queue-runner.ps1 -SelfTestTooling` | `Get-TriageGatePlan` is not defined | plan table passes |
| `triage-gate-refusal-detail` | `.\scripts\queue-runner.ps1 -SelfTestTooling` | `Format-TriageFixRefusalDetail` is not defined | detail text passes |
| `triage-brief-agent` | `.\scripts\queue-runner.ps1 -SelfTestTriage` | the recovery brief has no `samples/` + `task-coder` line | boundary line present |
| `triage-repair-brief-agent` | `.\scripts\queue-runner.ps1 -SelfTestTriage` | the repair brief has no `samples/` + `task-coder` line | boundary line present |

Every pre-existing case in both suites stays green. Because the suites throw on
the first failing case, only the first not-yet-implemented case reports red per
run; the later new cases report red once the earlier ones exist. The new
tooling blocks are appended after every existing tooling case, and the new
triage blocks after every existing triage case, so no pre-existing case is
skipped.

## Docs the coder updates

- `docs/developer/queue-lanes.md`: the PR follow-up section (a `repair` verdict runs the
  mechanical wait, then routes to the repair brief with the one-per-fingerprint
  budget and hard cap 3); the triage `fix` gate (path-scoped, 5/12/20 minutes,
  full SHA in the refusal detail); the triage/repair role boundary.
- `docs/developer/ai-assisted-development.md`: the triage/repair role boundary, the
  follow-up `repair` route, and the self-test coverage table rows.
- The `scripts/queue-runner.ps1` header comment that describes
  `-SelfTestTooling` / `-SelfTestTriage` coverage.

## Non-goals

- No change under `sdk/`, `proto/`, `test-harness/src/bin/` (the mock),
  `samples/`, `test-data/`, or `tools/sqlserver-baseline/`.
- No change to `scripts/gate.ps1` default behavior; the docs path relies on its
  existing docs-only self-detection.
- No new budget, no change to `Get-ArchitectRepairRefusal`'s conditions, and no
  change to `conflict_repair_attempts` or the CodeQL dismissal policy.
- No SQL Server capture, no baseline, no `PENDING_REPLAY` entry, and no
  `docs/archive/deferred.md` change: this is host-only tooling with no ODBC behavior.

## Conflicts / pending

- None. The incident, the three gaps, and the contract above are the settled
  design; there is no reference-versus-capture conflict and no capture
  question to escalate.
