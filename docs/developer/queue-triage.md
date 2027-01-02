# Queue triage and recovery

Blocked-task triage, delivery conflict repair, and the fixture-freeze and
reviewer-tree guards. The lane model and rules are in
[queue-lanes.md](./queue-lanes.md); the command reference is in
[queue-commands.md](./queue-commands.md).

## Conflict repair

While both waits run, the runner also polls PR mergeability with
`gh pr view --json mergeable,mergeStateStatus`. GitHub reports
`mergeable: UNKNOWN` while it recomputes after a push, so the runner polls that
state for a bounded window (a fixed script constant, 60 seconds at 10-second
intervals, not a queue setting) and never treats it as a conflict. Only
`mergeable: CONFLICTING` (or `mergeStateStatus: DIRTY` with a known mergeable
state) can stop the wait instead of spending `check_wait_minutes` on checks
GitHub will not start, and even then only after a refreshed local
`git merge-tree` reports at least one conflicting path. A report with no local
paths is not a conflict and keeps waiting, so it never consumes
`conflict_repair_attempts`. A conflict seen between that check and the repair
records a `pr-conflict-unverified` event, waits one poll interval, and
re-samples without spending an attempt; the repair cycle reports an
unverified conflict as its own sentinel so the wait keeps polling rather than
failing. A verified conflict records a `pr-conflict` event naming the paths and
repairs the branch. When `origin/main`
advanced since the last successful repair's verified base tip, the conflict is
a race: the runner re-runs the replay without consuming a `conflict_repair_attempts`
attempt, up to the fixed race-retry bound of two, and records a distinct
race-retry progress and log detail (not `repair i/limit`). A mergeability
sample that stays UNKNOWN can add up to the fixed poll window of latency; the
configured `check_wait_minutes` budgets are unchanged. This check wait is the
backstop for a conflict that appears after the early PR probe or after review;
the early conflict probe in [queue-lanes.md](./queue-lanes.md#delivery-overlap)
uses the same repair cycle and progress events.

Conflicting paths are computed locally with
`git merge-tree --write-tree --name-only --no-messages origin/main
origin/<branch>` after a `git fetch`, falling back to the local `<branch>` when
the remote ref does not exist; it writes tree objects but changes no worktree.
The output is read with `core.quotepath=false` and decoded as UTF-8 so a
non-ASCII conflicting path is not quoted, and merge-tree's non-zero conflict
exit still yields its stdout. `--no-messages` keeps `Auto-merging` and
`CONFLICT` diagnostics out of the path list. Repair is bounded by the queue
setting `conflict_repair_attempts`
(integer, `3` when absent, `0` disables), counted per delivery attempt. A
conflict that is a race — `origin/main` advanced during the check wait since the
last successful repair, or during a replay before the push — is re-run within
the same repair cycle without spending a normal attempt, bounded by the fixed
race-retry bound of two. A failed or exhausted repair blocks the task
immediately instead of retrying; the blocked-task recovery pass then decides
what to do. Each repair attempt works like this:

- before spawning the architect, the runner records the reviewed commit subjects
  and the current remote tip of the branch (`git rev-parse origin/<branch>`,
  after a fetch);
- the runner first tries `git merge origin/main` on the lane branch. A clean
  merge keeps every existing SHA, including the recorded fixture commit, as an
  ancestor. The runner pushes that merge when the reviewed subjects survive;
- when the merge conflicts, the runner leaves the merge in progress
  (`MERGE_HEAD` present) and starts `task-architect` in
  delivery-conflict-repair mode with the task record, the conflicting paths,
  and the rule that `git rebase`, `git merge`, `git cherry-pick`, `git reset`,
  `git update-ref`, `git checkout -B`, `git branch -f`, `git switch -c`,
  `git checkout -b`, and `git push` are denied;
- the architect spawns `task-coder` in its delivery-conflict-repair mode and
  passes the same steps. The coder runs `git fetch origin`, checks out the
  task branch, resolves each conflict in the in-progress merge keeping the
  reviewed slice content plus main's changes, runs `git add` on the resolved
  files, commits the merge, verifies with `cargo fmt --all -- --check` and a
  targeted `cargo check` for the touched crates, and reports the new branch
  tip. Neither agent runs `git merge` or pushes: the runner started the merge
  and owns the push;
- the architect (or the coder it spawned) never edits `test-data` baselines or
  changes specs or expectations
  so a check can pass, and never resolves a conflict by dropping reviewed
  code. A substantive conflict (spec, baseline, or protocol change) is reported
  instead of resolved;
- the runner verifies the replay before it pushes: the range
  `git rev-list --cherry-pick --right-only --no-merges origin/main...<branch>`
  must be non-empty and contain every recorded subject (cherry-pick preserves
  subjects). Merge commits are never reviewed commits: a triage
  conflict-resolution merge commit is excluded from the recorded subjects and
  skipped by the replay (`git rev-list --reverse --no-merges
  origin/main..<replay source>`), and a merge record is never reported missing.
  The same patch-equivalent range records the subjects before the
  repair, so a reviewed commit whose patch already landed upstream is not
  required: its replay is an empty pick that drops it. A reviewed commit whose
  changes `origin/main` already carries is upstream-subsumed: every line the
  commit removed is absent from `origin/main` and every line it added is
  present, allowing an upstream extension of the same added line. Its
  cherry-pick resolves to main's version (empty or already applied) and it is
  not required after replay. A zero agent exit
  whose branch lost a reviewed commit that is neither already upstream nor
  upstream-subsumed is treated as a failed repair, "reviewed commits missing
  after replay";
- when the task also carries a known deterministic `checks-failed` fingerprint
  and a bounded failed-CI excerpt, and the evidence is not substantive, the
  same architect/coder pass fixes that failure: it adds exactly one fix
  commit on top of the replayed commits, never amends a reviewed commit, and
  the runner runs the path-scoped gate on the final tip. The runner additionally
  verifies that the fix commit descends from the replay parent, is the only
  commit on top of it, touches no forbidden path, the worktree is on the task
  branch, and the tree is clean. The fix's changed paths are read raw
  (`core.quotepath=false`, NUL-delimited, `--no-renames`, UTF-8 decoded) so a
  non-ASCII or renamed forbidden path is refused. The single force-push then carries the replay
  plus the fix, saving one full CI round. A failed combined fix or gate leaves
  the task blocked for triage and is not pushed;
- before the leased push, the runner re-fetches `origin` and verifies with
  `git merge-tree --write-tree --name-only --no-messages` (UTF-8,
  `core.quotepath=false`) that the replayed local branch still merges cleanly
  with the refreshed `origin/main`. A conflict means `origin/main` advanced
  during the repair: the runner re-runs the replay agent within the same repair
  cycle, rebuilding the plan and brief from the refreshed `origin/main` (the
  remote branch tip lease source stays the fetched `origin/<branch>`), up to
  two race retries (three replay attempts). Exhausted retries fail naming the
  still-conflicting paths; a merge-tree exit above 1 fails closed. A successful
  repair records the verified `origin/main` tip as its base;
- only after that verification does the runner push, with the recorded remote
  tip as an explicit lease:
  `git push --force-with-lease=refs/heads/<branch>:<recorded tip> origin <branch>`.
  A remote branch that moved since the runner recorded it fails the lease
  instead of being overwritten; a failed lease is a failed repair and never
  drops reviewed code;
- a successful repair appends a `pr-repair` event and the attempt log, and the
  runner re-polls checks. A race retry records a distinct `pr-repair` detail
  (not `repair i/limit`); only non-race conflicts, or races past the bound,
  consume a `conflict_repair_attempts` attempt. An exhausted or failed repair
  records the reason and blocks the task.


## Fixture freeze and reviewer tree check

`scripts/check-fixture-freeze.ps1` guards the frozen fixture surface
(`test-data/expected/`, `docs/test-specs/`, and
`tools/sqlserver-baseline/Scenarios/`). It has two modes and `-SelfTest`:

- `-FixtureCommit <sha>` checks the commits after the fixture commit up to
  `-Head <ref>` (default `HEAD`). An empty, missing, or unresolvable SHA fails
  closed. When the recorded SHA is not an ancestor of the head, the check
  remaps it by `git patch-id --stable` or by the frozen fixture files'
  contents on an ancestor commit, logs `fixture freeze: remapped fixture
  commit <old> to <new>`, and continues. A missing equivalent still fails
  closed. A changed frozen path
  is a violation unless every offending commit carries a `Fixture-Revision:`
  trailer line matching `^Fixture-Revision:[ \t]*\S`; a trailer on a different
  commit does not exempt the path. Commits reachable from `origin/main` are
  upstream, not the task's fixture revisions: a merge of `origin/main` brings
  upstream frozen-path changes into the range without a trailer, and a merge
  commit that takes an upstream parent's tree entry for the path unchanged is
  exempt. A merge resolution that changes the path relative to every upstream
  parent is the task's own change and still needs the trailer. Without a
  resolvable `origin/main` nothing is excluded (fail closed). Violations print
  `fixture freeze: <path> changed after fixture commit <short-sha> without a Fixture-Revision trailer`
  (short SHA is the first 12 characters), sorted ordinal, and exit 1. A clean
  run prints `fixture freeze passed (<n> files checked)` and exits 0.
- `-PrBase <ref>` is the CI rule. A changed `test-data/expected/*.json`
  requires either a scenario change under `tools/sqlserver-baseline/Scenarios/`
  or an added or removed `# query:` line in the diff of
  `test-data/expected/*.csv`; a `# name:` change alone does not satisfy it. An
  unresolvable base fails closed.
- `-SelfTest` runs the deterministic cases in temp repositories.

The checkpoint fields the guards read are in
[queue-lanes.md](./queue-lanes.md#checkpoint-fields). The runner reads them in
two guards:

- `Test-FixtureFreezeForTask` resolves the task branch tip and runs
  `check-fixture-freeze.ps1 -FixtureCommit <recorded> -Head <task-branch-tip>`.
  A missing recorded commit fails with
  `no recorded fixture commit (fixture-committed event has no commit)`; an
  unresolvable task branch fails with `cannot resolve task branch '<branch>'`.
  A tooling fix task (`tooling_fix_for` set) skips the tester and fixture
  stages, so it has no fixture commit; the guard returns skipped/ok. Its diff
  is restricted to `scripts/` and `docs/` by the delivery guard. A task whose
  declared `touches` overlap no frozen path (for example an ADR task touching
  only `docs/adr/`) and that has no recorded fixture commit also skips the
  freeze; the guard returns skipped/ok with reason `task touches no frozen
  path`. Missing or empty `touches` fail closed, and a recorded fixture commit
  always runs the freeze check.
- `Test-ReviewerTreeUnchanged` compares the recorded `tip` with the task branch
  tip, and compares the recorded `status` with `git status --porcelain` when the
  worktree is at that tip. No `reviewer-start` event is skipped; missing fields
  fail with `reviewer-start has no recorded tip/status`; a tip change reports
  `tip <recorded> -> <branch-tip>`; a status change reports
  `working tree changed during review`. A `triage-fix` event recorded after the
  last `reviewer-start` whose `commit` is the task branch tip is accepted only
  when that commit differs from the recorded `tip` and the recorded `tip` is an
  ancestor of it (an amend or rebase is refused): the runner gated that commit
  and it advances the tip past the reviewed snapshot. When the recorded commit
  equals the recorded `tip`, the event does not bypass the working-tree status
  check.
  A `review-fix-done` or `operator-fixed` event recorded after the last
  `reviewer-start` is also accepted: when it records a `commit`, the branch tip
  must equal that commit, the commit must differ from the recorded `tip`, and
  the recorded `tip` must be an ancestor of it (an amend or rebase is refused);
  a legacy `review-fix-done` without a `commit` accepts only an immediate child
  of the recorded `tip` (one commit, not a later unrelated commit). An
  `operator-fixed` event (recorded by `-MarkReady` when an operator or the
  monitor's mechanical pre-repair path fixed the branch outside the queue)
  carries the branch tip as `commit` and is accepted like a `review-fix-done`
  with a `commit`. An unchanged tip, including a recorded commit equal to the
  recorded `tip`, still runs the working-tree status check.
  A `pr-link` event recorded by the runner after the last `reviewer-start`
  carries the docs-only commit that records the PR link in the closed tracking
  items; the branch tip must equal that commit and the recorded `tip` must be
  an ancestor of it. A later fix commit or catch-up merge on top of it is
  accepted by the same rules as above.
  A `review-fix-done` or `operator-fixed` before the last `reviewer-start` is
  ignored.
  The reviewer must use `$env:TEMP` for scratch files or clean them up, because
  untracked files count.

Both guards evaluate the task branch, not the lane worktree's current HEAD, so
a lane worktree left on another branch does not produce a false
`not an ancestor of HEAD` or tip-mismatch block. The status snapshot is only
compared when the worktree is at the task branch tip; the post-checkout guard
inside `Invoke-Delivery` verifies it after the branch is checked out.

Both guards run before the runner accepts `reviewed` or `pr_open` in the
post-architect path and the resumed delivery-stage path, and inside
`Invoke-Delivery` before any push, PR, or merge. On failure the runner blocks
the task with `last_error = 'fixture freeze: <reason>'` (a single
`fixture freeze: ` prefix, even though `check-fixture-freeze.ps1` output
already starts with it) or
`last_error = 'reviewer tree changed during review: <Reason>'` and appends a
`fixture-freeze-blocked` or `reviewer-tree-violation` progress event.

When the runner itself rewrites the branch — a delivery-time amended-tip
replay, a `replayed` push-state replacement, or a conflict-repair replay — it
re-records the progress: a conflict-repair replay re-records the replayed SHAs
after verification and the combined-fix gate pass but before the force-push, so
a failed push or retry does not leave stale SHAs. A retried delivery also
re-records them before the delivery guards run when the local branch is a
`replayed` tip of the pushed branch, when either the last `reviewer-start` tip
equals the branch tip (the reviewer reviewed the current tip) or the task
progress carries a runner-recorded replay marker (`pr-conflict`, `pr-repair`,
or `tip-replayed`) after the last `reviewer-start`; a manual rebase or amend
after review has no marker and is not re-recorded. `Sync-DeliveryBranch` records `tip-replayed` and
`Invoke-Delivery` re-records whenever it reports a replay/fast-forward detail
(amended-tip replay, `replayed` push state, behind fast-forward). Each
`fixture-committed` / `fixture_committed` `commit`, `triage-fix` `commit`,
`review-fix-done` `commit`, and `pr-link` `commit` that is no longer an ancestor of the branch tip is
matched by subject, then by `git patch-id --stable`, against the commits in
`origin/main..<branch-tip>` and updated to its rewritten counterpart when
exactly one commit matches. The last
`reviewer-start` `tip` moves to the new branch tip only when its recorded SHA
was rewritten and uniquely mapped; earlier `reviewer-start` snapshots are left
untouched. A missing or ambiguous subject match is left stale, so the guards
fail closed. A manual rebase or amend after review (the branch tip advanced
past the last `reviewer-start` tip) is not re-recorded; the architect must
re-checkpoint `fixture-committed` after a rebase/amend. Existing in-flight
tasks without the recorded fields fail closed
and block until the operator re-checkpoints or unblocks them.


## Triage and first response on block

Triage is on by default; `-NoTriageOnBlock` opts out for a deterministic run.
The runner starts one `claude -p --agent task-triage` per blocked task, in the
lane worktree, one child at a time, before the runner claims the next task, and
again right after a delivery or architect outcome leaves a task blocked. The
triage agent is the first responder: it may fix a mechanical failure itself, or
return `repair` for the runner to route to the architect. An operator block — a
task whose `last_error` starts with `operator block:` — is never triaged: only
`-Unblock <id>` returns it to the queue, and `-Done <id>` can finish it.

The triage child runs with
`--permission-mode acceptEdits` and may edit code, run builds/tests, and commit
on the task branch. The runner also passes a `--disallowedTools` list that
denies `git push`, mutating `gh pr` commands (`create`, `merge`, `comment`,
`ready`), branch rewrites (`reset`, `checkout -B`, `branch -f`), worktree
changes, and `queue-control`/`queue-runner` calls, so the child cannot push,
open/merge a PR, or mutate the queue even if it ignores the
brief. It may not hand-edit `.local/queue/tasks.json`, kill processes, or write
under `.claude/`. It may not change specs, baselines, protocol definitions, or
the CodeQL dismissal policy. Direct triage repair is limited to
`scripts/`, `docs/`, and configuration: a fix under `sdk/`, `proto/`,
`test-harness/src/bin/` (the mock), or `samples/` is implemented by
`task-coder`. `task-triage` is a leaf for mechanical/tooling diagnosis, never
for driver, mock, or sample code. The runner remains the sole mutator of the task
record and the gate authority; it applies the verdict under a fresh queue lock
after re-checking that the task is still blocked and still needs triage. The
verdict is strict JSON:

```json
{"action":"fix|retry|skip|defer|escalate|repair|tooling",
 "reason":"...","evidence":"short","commit":"<sha or empty>",
 "gate":"<one-line gate result>","substantive":false}
```

The runner is the information authority. The brief carries the compact task
record, the progress timeline, the tail of the task's attempt log,
`git status --short` and `git log --oneline -8` from the lane worktree, the
current branch tip, the last CI conclusion, and a bounded excerpt of the actual
failed CI log (fetched once by the runner with `gh run view --log-failed`).
When the block came from a merge conflict, it also carries the PR number and
branch, the latest `pr-conflict` paths and `pr-repair` detail, and the locally
detected conflicting paths.

While the child runs, the runner polls the task every 10 seconds and kills the
child's process tree as soon as the task no longer needs triage (an operator
`-MarkReady`, another verdict, or removal). A verdict that arrives after that
is dropped: when the task is no longer blocked, the drop is recorded as
`triage-abandoned` (or `triage-fix-abandoned` for a `fix`, naming the commit);
a blocked-but-settled task is logged only so its settling `triage` event stays
last. Before spawning, the runner checks whether the last `operator-fixed`
commit is an ancestor of a branch tip that moved after it on a reviewer-tree
violation; it records a settling
`triage escalate: operator-fixed commit <sha> is an ancestor of tip <sha>; re-run -MarkReady <id> with the current tip`
event instead of spawning another child.

- `fix` — the triage child repaired a mechanical failure itself. Only for a
  delivery-stage block (`reviewed` or `pr_open`). It must commit on the task
  branch and report the commit SHA; it may run narrow tests, but the runner is
  the gate authority and runs the gate on the committed tip in a child process.
  - Gate scope: a docs change gets 5 minutes and `gate.ps1 -Base origin/main`
    (its docs-only self-detection skips Rust); a scripts-only change (only
    `scripts/` and non-Rust-read `docs/`, with at least one `scripts/` path)
    gets 10 minutes and the same `gate.ps1 -Base origin/main` command (its
    scripts-only self-detection skips Rust and runs the CI script self-tests);
    a Java sample change gets 12 minutes and the CI test step
    `mvn -B -f samples/java-sample/pom.xml verify`; anything else, including an
    empty or mixed list, gets the full D3 gate with 20 minutes.
  - Commit checks: the runner verifies that the commit exists, descends from
    the pre-triage tip (or is a pure commit-message amend of the tip: same tree
    and single parent, different message), is the branch tip, the worktree is
    on the task branch, the tracked tree is clean, and no forbidden path was
    touched (`.claude/`, `test-data/expected/`, `docs/test-specs/`, `proto/`,
    `.github/workflows/`, `docs/developer/security-review.md`). A workflow
    change is refused with a pointer to `repair`, so the architect/coder owns
    it. A `scripts/` path is allowed only
    when it overlaps the task's declared `touches` (so a tooling task can fix
    its own script), never for a normal task.
  - Amend: a pure commit-message amend of the tip is accepted so a missing
    `Fixture-Revision:` trailer can be added without rewriting the tree; the
    runner scopes the gate to the amended commit's own paths (its diff against
    its parent) and re-records the `fixture-committed`, `review-fix-done`,
    `triage-fix`, and `reviewer-start` SHAs that pointed at the pre-amend tip,
    so the fixture-freeze and reviewer-tree guards pass. The `triage-fix` event
    carries `amend: true`.
  - Merge base: a triage fix may merge `origin/main` and then commit the fix on
    top, so the merge commit is not necessarily the tip. The runner fetches
    `origin` first and finds the newest merge commit on the first-parent chain
    in `OldTip..commit`; only a non-first parent that is `origin/main` or an
    ancestor of it is the merged upstream base. Path rules are in Triage fix
    verification below.
  - Refusal: a green runner gate sets the task to `pending` at stage `reviewed`
    with `attempts = 0` and records a `triage-fix` event; delivery pushes,
    opens/updates the PR, and merges. A refused fix records
    `triage escalate: fix refused: <reason>` with a settling `triage` event, so
    it is not respawned on every poll; a gate timeout or gate failure instead
    records `triage escalate: fix refused: <reason>; fix commit <full-sha>
    remains on <branch>`, so the queue never leaves the gated commit unnamed.
    If the task state changes while the gate runs, the runner records
    `triage-fix-abandoned` instead of applying the fix.
- `retry` — reset to `pending` with `attempts = 0` and record
  `triage retry <n>/2: <reason>`. The runner counts prior `triage retry`
  entries and stops at two per task; a third draw records
  `triage retry budget exhausted: <reason>` and leaves the task blocked. A
  retry is refused when the last two `checks-failed` entries share a
  deterministic fingerprint on the current tip: the same tree and checks would
  only repeat the same failure.
- `skip` — keep the task blocked, set `last_error` to `triage skip: <reason>`,
  and record the verdict. A skipped task does not satisfy dependents.
- `defer` — leave it blocked, record `triage defer: <reason>`, and print a
  ready-to-paste `docs/tracking/items/<YYYY-MM>/<id>.md` entry (title, body,
  rationale) to stdout and the attempt log. The runner does not edit
  `docs/tracking/items/`.
- `escalate` — leave it blocked, record the verdict, and print an operator
  note. The lane keeps running on the other queued tasks; the escalated task
  stays blocked until an operator unblocks it with `-Unblock <id>`. An
  escalation never kills a lane or child.
- `repair` — return a delivery-stage block to the architect for a dedicated
  repair run with the diagnosis, the CI excerpt, and the full task context.
  Allowed only
  when the task is blocked at `reviewed` or `pr_open` and records a
  machine-checkable failure signal: a `pr-conflict` event (the branch does not
  merge `origin/main` cleanly) or a delivery-failure fingerprint from a
  `checks-failed` event (the merged tree fails to build or test). A verdict
  with neither signal is refused, so a bogus `repair` spends no budget.
  The runner resets the task to `pending` at stage `implemented` with
  `attempts = 0`, clears the claim and `last_error`, and records an
  `architect-repair` event with detail
  `architect repair <n>/3: <reason>`; it does not append a trailing `triage`
  event. The repair architect is the authority: it may fix the failure itself
  or spawn `task-tester`, `task-coder`, and `task-reviewer`; it fast-forwards
  the branch, merge-forwards `origin/main`, runs the full D3 gate, commits the
  fix, checkpoints `review-fix-done` (recording the fix commit so the
  reviewer-tree guard accepts the repair tip), and checkpoints `reviewed` with
  `-Notes`. It does not push, open a PR, or merge. The budget is one repair per distinct failure signature, with a
  hard cap of three, counted only from `architect-repair` events and
  independent of `conflict_repair_attempts` and `pr-repair`. The same
  fingerprint is refused (`this failure signature was already repaired`), so a
  newly revealed, distinct CI failure gets a new repair while a loop cannot.
  A `repair` verdict whose evidence names a substantive spec, baseline, or
  protocol item (`test-data/expected/`, `function-baselines.json`,
  `query-baselines.json`, `docs/test-specs/`, `proto/`, or a spec/baseline/
  protocol conflict) is refused unless the verdict carries
  `"substantive": false`; marker matching ignores a marker inside a negated
  clause ("not a protocol conflict"). A refusal keeps the task blocked with
  `triage escalate: architect repair refused: <reason>` and a settling
  `triage` event.
  A repair run that exits without reaching `reviewed`/`done` (no change
  committed) or exits non-zero blocks the task once with an operator marker
  (`repair-no-fix` plus `blocked`, `last_error` starting `operator block:`)
  instead of retrying the same brief. The operator fixes the branch outside
  the queue and runs `-MarkReady <id>` to resume delivery from the marker.
- `tooling` — queue a runner or tooling hotfix and leave the blocked task for
  it to unblock. Allowed only when the task is blocked at `reviewed` or
  `pr_open`, the failure is in the runner or its tooling rather than the task's
  driver code, and no earlier `tooling-fix-queued` event spent the budget. The
  runner appends a `fix/tooling-<slug>-<n>` task whose `tooling_fix_for` is the
  blocked task's id, records `tooling-fix-queued`, and leaves the blocked task
  blocked. When that fix merges, delivery resets the original task to
  `pending` with `attempts = 0`, clears its claim and `last_error`, and
  records `tooling-fix-merged`. Delivery also sets the reload flag when any
  merged PR changed `scripts/queue-runner.ps1`, `scripts/harness-invocation.ps1`,
  or any `scripts/queue-runner/*.ps1` submodule, so a runner fix merged by a
  normal feature task is picked up too; the lane reloads from the primary
  checkout only when that checkout is clean and on `main` and the script hash
  actually changed. The same sync runs after every task and periodically while
  idle, so a merge by a human or another lane is picked up without waiting for
  a delivery. A `tooling` verdict whose evidence names a substantive spec,
  baseline, test-spec, protocol, or security-policy item
  (`test-data/expected/`, `function-baselines.json`, `query-baselines.json`,
  `docs/test-specs/`, `proto/`, a CodeQL dismissal, or a standing approval) is
  refused: the task stays blocked with
  `triage escalate: tooling repair refused: <reason>` and a settling `triage`
  event. Marker matching ignores a marker inside a negated clause ("not a
  `test-data/expected/` change"), as for `repair`. The fix task is limited to
  `scripts/` and `docs/`; delivery refuses
  its PR when the diff touches anything else, is empty, or edits a dismissed
  rule list or the standing approval, and a task that is itself a tooling fix
  never queues another. The hard budget is one tooling fix per task, counted
  only from `tooling-fix-queued` events.

### Triage fix verification

The runner verifies a triage `fix` commit's paths against the merged upstream
base:

- Paths the merge brings in unchanged from the upstream parent are excluded
  from the forbidden-path and `scripts/` checks, while the fix's own changes
  remain subject to them. A parent ahead of `origin/main` is not upstream, and
  a range with no merge commit (a non-merge or fast-forward commit) treats
  every path as its own.
- The fix's own paths are the net diff `OldTip..commit` plus paths in
  `mainParent..commit` that are also upstream, so a merge resolution that
  deletes an upstream path (or keeps a path upstream deleted) is still checked
  even when `OldTip..commit` is empty; the empty-change refusal applies only
  when both the net diff and the fix's own paths are empty and the fix is not
  a pure commit-message amend of the tip.
- A path is excluded only when it is upstream and its full tree entry (content
  and mode) is identical to the current `origin/main` tip, not merely to the
  merged parent: merging an old ancestor of `origin/main` cannot hide a path
  `origin/main` has since deleted. Without `origin/main`, every candidate path
  is the fix's own.
- A diff that cannot be read fails closed: an unreadable upstream diff excludes
  nothing, and an unreadable merge-changed diff treats every upstream path as
  the fix's own.
- Changed paths are read raw (`core.quotepath=false`, NUL-delimited,
  `--no-renames`, with git's stdout decoded as UTF-8 rather than the OEM
  console code page) so non-ASCII paths reach the checks and both sides of a
  rename are listed; a mode-only change, addition, or deletion is the fix's
  own.
- The runner gate is scoped to the union of the net changed paths and the
  fix's own paths, so it sees merge-resolution changes to upstream paths too;
  a pure commit-message amend gates the amended commit's own paths.

### Delivery failure fingerprints

Every `checks-failed` event records a `fingerprint` (a hash of the sorted
failing check names and the normalized first failing assertion), the branch
`tip` that produced it, and a `kind` (`deterministic`, `check-wait`,
`stale-base`, or `unknown`). The task record mirrors `failure_signature`,
`failure_tip`, and `failure_kind`. The fingerprint excludes the branch tip, so
a repair that changes the tip but not the failure is recognized as the same
failure.

Before claiming a `pr_open` task, the runner compares the trailing two
`checks-failed` entries with the current tip. When both carry the same
`deterministic` fingerprint and the tip is unchanged, the runner records
`delivery-blocked-identical`, blocks the task, and does **not** spend another
attempt: re-running the same tree would only reproduce the same checks. The
task then goes to triage (or `fix`/`repair`). A different tip, a different
fingerprint, or a `check-wait`/`unknown` outcome does not trigger the guard.
`checks-failed` entries recorded before the last `tooling-fix-merged` event are
ignored: a runner fix changes the checks without changing the branch tip, so the
failures from before the fix no longer predict the next run. The guard also
treats a `runner-reloaded` event as the same boundary.

### Triage-invalid verdicts

An invalid or missing verdict is recorded as a `triage-invalid` progress event
with detail `triage invalid: ...` and changes no status, so a bad response
cannot move a task. Credential-shaped text is scrubbed from `last_error` and
triage details, and the `[claude-code:unrecognized_model]` banner is never used
as a failure reason. It is not a settled verdict, so a later poll may triage
the task again; after two consecutive `triage-invalid` events the runner
records a settling `triage` event so a persistently bad child is not respawned
on every poll. The guard that skips a blocked task whose latest progress entry
is `triage` keeps `skip`, `defer`, `escalate`, a refused `repair`/`fix`, and an
accepted `tooling` from spawning a child on every poll; a `retry`, an allowed
`repair`, or a `fix` re-claims the task, so its next block is triaged again.
Every verdict and triage stdout is appended to the task's attempt log, or to
`<task>-triage.log` in the queue logs directory when no attempt log exists.

