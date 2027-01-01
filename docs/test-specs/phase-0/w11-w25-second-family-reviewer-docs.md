# W11 + W25 — second-family reviewer docs and risky-diff script (Phase 0)

Plan task: `W11` (closes `W25`). Docs/script-only task. There is no ODBC
entrypoint, no SQL Server capture, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY`, and no
`docs/archive/deferred/open.md` change. No ODBC reference URL or Reference digest is
needed.

Tester owns this spec and the red test harness in
`scripts/check-risky-diff.ps1` (self-test cases plus a stub implementation).
The coder replaces the stub `$script:RiskyPrefixes = @()` list (keeping the
self-test harness), implements the trigger, and edits
`docs/developer/ai-assisted-development.md`
and `docs/archive/agent-changes/second-family-reviewer.md`. Do not edit `.claude/`:
the reviewer hook and agent drafts stay operator-applied. Do not edit
`docs/audits/workflow/agreed-findings.md` or `docs/tracking/items/`.

## Reference

- `docs/audits/workflow/agreed-findings.md` W11 (lines 365-385): §4.1 names
  `block-reviewer-writes.mjs` and `second-family-reviewer` as applied; neither
  exists. Smallest fix: reword to say they are pending the operator-applied
  drafts (or apply the drafts). Architect chose reword.
- `docs/audits/workflow/agreed-findings.md` W25 (lines 605-625): the risky-path list
  misses security paths and the trigger is a hand-run PowerShell snippet.
  Smallest fix: add the missing prefixes to both lists and move the check into
  a script.
- `docs/developer/ai-assisted-development.md` §3, §3.1 (lines 62-240) and §4.1
  (lines 343-385).
- Drafts: `docs/archive/agent-changes/reviewer-readonly-hooks.md` (open,
  operator-applied; creates `block-reviewer-writes.mjs`) and
  `docs/archive/agent-changes/second-family-reviewer.md` (open, operator-applied;
  creates the `second-family-reviewer` agent and its trigger).
- Phase 11 spec: `docs/test-specs/phase-11/second-family-reviewer.md`
  (risky-path list, sample matrix, and Conflicts/pending).

## Scope

In scope:

- `scripts/check-risky-diff.ps1`: mechanical risky-path trigger script and its
  hermetic `-SelfTest` harness.
- `docs/developer/ai-assisted-development.md`: W11 wording (pending drafts) and W25
  risky-path list + script invocation.
- `docs/archive/agent-changes/second-family-reviewer.md`: W25 risky-path list +
  script reference in the check/verification section.
- This spec.

Out of scope:

- `.claude/**` (operator-applied drafts), `.github/**`, `sdk/`, `proto/`,
  `samples/`, `test-data/`, baselines, and tracking items.
- No changes to the reviewer role, hook behavior, or agent files.

## W11 — describe the hook and role as pending the operator-applied drafts

Expected behavior in `docs/developer/ai-assisted-development.md`:

- The guide references both drafts:
  `docs/archive/agent-changes/second-family-reviewer.md` and
  `docs/archive/agent-changes/reviewer-readonly-hooks.md`.
- The guide describes the `block-reviewer-writes.mjs` hook as pending the
  operator-applied drafts (or once/when the drafts are applied), not as
  currently denying writes.
- The guide describes `second-family-reviewer` as pending the operator-applied
  drafts (not yet applied/wired), not as wired through an applied draft.
- The guide does not claim `second-family-reviewer` "is wired" or that writes
  "are denied by the `block-reviewer-writes.mjs` hook" in the present tense.
- The guide does not backtick `.claude/agents/second-family-reviewer.md` or
  `.claude/hooks/block-reviewer-writes.mjs` (they do not exist in the tree;
  `scripts/check-agent-docs.ps1` flags backticked nonexistent paths). Refer to
  the draft paths instead.

Test: `scripts/check-risky-diff.ps1 -SelfTest` case `w11-pending-drafts`
(assertions run against `docs/developer/ai-assisted-development.md` via `-RepoRoot`).

## W25 — full risky-path list and scripted trigger

Expected behavior in `scripts/check-risky-diff.ps1`:

- Interface: parameters `-Base <ref>`, `-Head <ref>` (default `HEAD`),
  `-Paths <string[]>` (explicit paths, alternative to `-Base`/`-Head`),
  `-RepoRoot` (default parent of `PSScriptRoot`), `-SelfTest`.
- Changed paths: `git diff --name-only <base>..<head>` when `-Base`/`-Head`
  are used (or the explicit `-Paths` array). Normalize backslashes to `/` and
  match prefixes case-insensitively with `StartsWith`.
- Output: print each matching risky path; print `spawn second-family-reviewer`
  when any path matches and `do not spawn second-family-reviewer` otherwise.
- Exit code: 1 when risky, 0 when non-risky. Missing `-Base` with no `-Paths`
  is an error (exit 1).
- Single source of truth: the prefix list is defined once in the script; the
  two docs keep the human-readable table/list. The docs no longer contain the
  inline `$riskyPrefixes = @(` PowerShell list.
- Prefix list: the 34 existing prefixes plus the 11 missing prefixes plus
  `scripts/check-risky-diff.ps1` itself:
  - Existing: `sdk/src/odbc/ffi/`, `sdk/src/odbc/handles/`,
    `sdk/src/odbc/auth.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/odbc/diag.rs`,
    `sdk/src/odbc/convert/`, `sdk/src/odbc/result_set.rs`, `sdk/src/ipc/`,
    `sdk/src/sidecar.rs`, `sdk/src/transport.rs`, `sdk/src/config.rs`,
    `sdk/src/launcher.rs`, `sdk/src/setup_engine/`, `sdk/src/platform.rs`,
    `sdk/src/platform/`, `proto/`, `crates/`, `scripts/queue-`,
    `scripts/gate.ps1`, `scripts/test`, `.claude/`, `CLAUDE.md`,
    `docs/archive/agent-changes/`, `docs/developer/security-review.md`, `.github/workflows/`,
    `.github/CODEOWNERS`, `test-data/expected/`, `tools/sqlserver-baseline/`,
    `deny.toml`, `Cargo.toml`, `Cargo.lock`, `sdk/Cargo.toml`,
    `setup/Cargo.toml`, `test-harness/Cargo.toml`.
  - Missing security paths added: `sdk/src/oauth/`, `sdk/src/secret.rs`,
    `sdk/src/session.rs`, `sdk/src/connstr.rs`, `sdk/src/odbc/descriptor/`,
    `sdk/src/odbc/sql_normalize/`, `sdk/src/odbc/parameters.rs`, `setup/`,
    `sdk/abi-tests/`, `scripts/check-fixture-freeze.ps1`,
    `scripts/check-secrets.ps1`.
  - Security tooling itself: `scripts/check-risky-diff.ps1`.

Expected behavior in the two docs:

- `docs/developer/ai-assisted-development.md` risky-path table includes every prefix in
  the script list (new rows for the 11 paths and the script). Its inline
  PowerShell snippet is replaced by an invocation of
  `scripts/check-risky-diff.ps1` (`-Base`/`-Head`, or `-Paths`/`-SelfTest`).
- `docs/archive/agent-changes/second-family-reviewer.md` §4 risky-path table includes
  every prefix in the script list, and its §6 check/verification references
  `scripts/check-risky-diff.ps1` (with a flag such as `-SelfTest`, `-Paths`,
  `-Base`). Its operator-applied task-architect `implemented` bullet also
  references the script invocation and keeps the `.claude/agents/task-architect.md`
  call site as an operator-applied note, not a lane edit.
- The coder may add a line for the script to the guide's commands and
  source-of-truth map (documentation only). This spec does not require editing
  `scripts/gate.ps1` or `.github/workflows/ci.yml` (see Conflicts/pending).

Sample matrix (hermetic `-SelfTest` case `risky-prefix-matrix`; the phase-11
matrix with `sdk/abi-tests/tests/statement.rs` moved from non-risky to risky):

- Non-risky (expected: no match, `do not spawn second-family-reviewer`, exit
  0): `docs/developer/ai-assisted-development.md`, `docs/archive/deferred.md`,
  `docs/test-specs/phase-11/second-family-reviewer.md`,
  `samples/csharp-sample/Program.cs`,
  `test-harness/src/function_baseline_replay.rs`, `DEVELOPMENT.md`,
  `README.md`.
- Risky (expected: match, `spawn second-family-reviewer`, exit 1): all
  phase-11 risky samples plus `sdk/src/odbc/connect.rs`,
  `sdk/src/platform/windows.rs`, `setup/Cargo.toml`,
  `test-harness/Cargo.toml`, every new-prefix sample
  (`sdk/src/oauth/device.rs`, `sdk/src/secret.rs`, `sdk/src/session.rs`,
  `sdk/src/connstr.rs`, `sdk/src/odbc/descriptor/field.rs`,
  `sdk/src/odbc/sql_normalize/engine.rs`, `sdk/src/odbc/parameters.rs`,
  `setup/src/installer.rs`, `sdk/abi-tests/tests/connect.rs`,
  `sdk/abi-tests/tests/statement.rs`, `scripts/check-fixture-freeze.ps1`,
  `scripts/check-secrets.ps1`, `scripts/check-risky-diff.ps1`).
- CLI coverage: `-Paths` and a throwaway-git-repo `-Base`/`-Head` case check
  the printed path, decision line, and exit code for one risky and one
  non-risky path.

Tests (all in `scripts/check-risky-diff.ps1 -SelfTest`):

- `risky-prefix-matrix`: the script prefix list contains every expected
  prefix; every risky sample matches; every non-risky sample does not.
- `risky-prefix-matrix-cli-paths`: `-Paths` output and exit code.
- `risky-prefix-matrix-cli-diff`: `-Base`/`-Head` output and exit code in a
  throwaway git repo.
- `docs-prefix-parity`: every prefix in the script's list appears as a listing
  token in the risky-path table/list section of both
  `docs/developer/ai-assisted-development.md` and
  `docs/archive/agent-changes/second-family-reviewer.md` (list must be non-empty;
  fenced code blocks ignored).
- `w11-pending-drafts`: assertions in the W11 section above.
- `w25-script-reference`: both docs reference `scripts/check-risky-diff.ps1`
  with a flag; the guide's inline list is replaced by a script invocation; the
  draft's check/verification references the script; neither doc contains the
  inline `$riskyPrefixes = @(` list.

## Replay plan

This is a docs/script task; no ODBC scenario replay, no SQL Server capture,
no baseline fixture, and no `PENDING_REPLAY` entries.

- W11 test: `.\scripts\check-risky-diff.ps1 -SelfTest` case
  `w11-pending-drafts` (red before the guide is reworded; green after).
- W25 tests: `.\scripts\check-risky-diff.ps1 -SelfTest` cases
  `risky-prefix-matrix`, `risky-prefix-matrix-cli-paths`,
  `risky-prefix-matrix-cli-diff`, `docs-prefix-parity`, and
  `w25-script-reference` (red with the stub prefix list and current docs;
  green after the script list and both docs are updated).
- Existing docs guards: `.\scripts\check-agent-docs.ps1` (green now; must stay
  green after the guide edits and the new script reference) and
  `.\scripts\check-secrets.ps1` (no secrets in the new script or docs).
- Script lint: PSScriptAnalyzer over `scripts/` must report no errors or
  warnings for the new script.

## Conflicts / pending

- The operator-applied drafts remain open; this task rewords the guide to say
  they are pending and does not apply `.claude/` changes. The role and hook
  stay absent until the operator applies the drafts.
- `scripts/gate.ps1` (script self-test plan, fixed 15-command list and 8 docs
  checks) and `.github/workflows/ci.yml` (fixed script self-test list) do not
  enumerate `scripts/check-risky-diff.ps1`. Wiring it into the gate/CI plans
  is not in this task's touches; the architect can schedule a follow-up or
  include it if the touches allow.
- The prefix list is the script's single source of truth. The two docs keep
  the readable table and must match the script list (enforced by
  `docs-prefix-parity`). If docs gain a prefix that the script lacks, extend
  the script list in the same change.
- `docs/developer/ai-assisted-development.md` and the draft are outside this spec's
  tester edits; the coder updates them, and the architect closes the tracking
  items.
