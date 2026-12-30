# CLAUDE.md

Instructions. `DEVELOPMENT.md` is layout and tests;
`BUILD.md` is prerequisites and build. Per-function ODBC behavior:
path-scoped `.claude/rules/odbc-*.md` (do not Read separately).

## What this is

flex-odbc is an open-source ODBC driver framework. A Rust host library,
`flex_odbc.dll`, exports the ODBC C ABI and delegates database work to a
per-environment **sidecar** server over the v1 protobuf envelope carried
by unary gRPC `Sidecar.Call` over TLS.

Conformance target: **ODBC 3.5** (Microsoft ODBC 3.5 Programmer's Reference);
`SQL_ATTR_ODBC_VERSION` accepts only `SQL_OV_ODBC2` and `SQL_OV_ODBC3` (no 3.5
attribute value).

## Supported platform

64-bit Windows (MSVC) only; 32-bit is rejected at compile time. Linux/unixODBC
are #4 (`SQLWCHAR` is 16-bit on Windows, 32-bit on unixODBC).
OS-specific host-core: `sdk/src/platform.rs`, `sdk/src/ipc/`. Setup Win32
adapters: `sdk/src/setup_engine/dialog/win32.rs`, `setup/src/confirm.rs`,
`setup/src/installer.rs` (ADR 0005 decision 13).

## Build, lint, test

Run from repo root in **PowerShell 7 (`pwsh`)**, not Git Bash (Git Bash
resolves `link` to coreutils' `/usr/bin/link`, so the MSVC linker fails);
subagents inherit this. Always pass `--test-threads=1`: conformance and config
tests mutate `FLEX_ODBC_ODBCINST_ROOT` and `MOCK_SIDECAR_*`.

Before handoff, run `.\scripts\gate.ps1`.
Skips Rust for docs-only or scripts-only diffs (`scripts/` plus non-Rust-read
`docs/`, at least one `scripts/`), runs docs checks and script self-tests, and
reuses a green Rust tier when only docs or scripts changed since it; `-Full`
forces the full gate. Otherwise it runs `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`.\scripts\test.ps1 -Parallel` (`-Sequential` for a parallel failure). Docs
pre-checks run concurrently with the build; the test suite runs after them.
The gate's live-queue tracking check is scoped to the current task.
Queue agents must not rebase, replay, cherry-pick onto `origin/main`,
`git update-ref`, or recreate the branch; the runner merges `origin/main`
at delivery.

Test tiers: unit, ABI, SDK conformance, cross-implementation, C#, Java;
CI-only: Driver Manager — `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`;
E2E replay — `.\scripts\replay-scenarios.ps1 -Parallel` (DM-backed:
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator`).
Full table: `DEVELOPMENT.md`.

DM-only failures: when a Driver Manager failure differs from direct FFI or a
diagnostic is missing through `odbc32.dll`, trace the DM→driver calls with
`tools/dm-proxy/` (see its README).

## Architecture and invariants

Layers: `sdk/src/odbc/ffi/` → `sdk/src/odbc/handles/` → `sdk/src/sidecar.rs` →
`sdk/src/ipc/` → sidecar server.

- Every export is `extern "system"`, `#[unsafe(no_mangle)]`, wrapped in
  `guard`/`guard_with_handle`: a panic becomes `SQL_ERROR`/`HY000` and never
  unwinds into the host.
- Handles are opaque monotonic tokens cast to `SQLHANDLE` and never
  dereferenced; stale or bogus handles return `SQL_INVALID_HANDLE`.
- The environment owns the sidecar channel and its `hello`/`alloc_env` session;
  a connection holds the sidecar-assigned `connection_id` and a connected flag.
- Parents track children in `Environment.connections`,
  `Connection.statements`, and `Connection.descriptors`; freeing a parent with
  live children is `SQL_ERROR`/`HY010`. The Driver Manager gates a concurrent
  child alloc against that free; direct-FFI callers must not race it until the
  transport close marker lands.
- Never hold the registry lock while taking an object lock or doing I/O; do not
  import the ODBC Driver Manager (`odbc32`).
- Keep `unsafe` at the FFI boundary with a `SAFETY` comment; prefer borrowing
  and validate lengths before allocating.
- Do not add a second transport; gRPC is the only one (ADR 0007 decision 6).
  Do not treat per-environment serialization as a Driver Manager rule without
  ADR 0002 and #1. A sidecar without `supports_cancel` must not receive cancel
  requests.

## Wire protocol

Field-level protocol rules: path-scoped `.claude/rules/wire-protocol.md`,
`.claude/rules/wire-capabilities.md`, and `.claude/rules/wire-results.md`
(`proto/`, `sdk/src/ipc/`, `sdk/src/sidecar.rs`, `crates/flex-odbc-proto/`,
`crates/flex-odbc-server/`, `samples/`). Configuration discovery and lifecycle:
path-scoped `.claude/rules/config.md`. Do not Read separately.

## Specification precedence and test-first workflow

Normative behavior: Microsoft ODBC Programmer's Reference —
https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

- The reference decides behavior and SQLSTATEs. A capture
  (`test-data/expected/function-baselines.json`, `query-baselines.json`) is the
  oracle only where the reference is silent or explicitly driver-defined; tests
  read the JSON, never the CSV views.
- A capture that contradicts the reference stays in the baseline as a documented
  deviation and may be an explicit `PENDING_REPLAY` entry, never the host
  expectation; record it in `docs/deferred/open.md`.
- Captured SQL is ANSI/ODBC, not SQL Server dialect; a construct with
  no ANSI/ODBC form is not captured (unit test plus mock-sidecar wire test).
- Tests come first: `.claude/skills/odbc-test-author/SKILL.md`; detail:
  `docs/ai-assisted-development.md` §5.

## Roles and role boundary

Roles: scheduler, `task-architect`, `queue-proposer`, `queue-repair`,
`task-tester`, `task-coder`, `task-reviewer`, `task-triage`,
`task-pr-watcher`, `adr-griller`. Every change
under `sdk/`, `proto/`, the mock, and `samples/` is implemented by `task-coder`,
not the architect. Detail: `docs/ai-assisted-development.md` §3,
`docs/roadmap.md`.

### Agent sequencing and consultation

- One function, in order: tester → fixture commit → coder → reviewer; never run
  them in parallel. The fixture is the contract and precedes
  implementation (D2).
- After implementation starts, the fixture is frozen unless a real capture/spec
  defect surfaces; resolve it with a new tester fixture commit and record why.
  Never hand-edit the baseline.
- Iteration is bounded: at most 3 rounds of coder↔tester spec/test revision and
  3 rounds of coder↔reviewer finding resolution; then the architect decides or
  checkpoints `architect-blocked`. Detail: `docs/roadmap.md` Orchestration
  protocol.

Guardrails:

- Never hand-edit `function-baselines.json`, `query-baselines.json`, or
  `test-data/expected/*.csv`; edit `tools/sqlserver-baseline/Scenarios/` and
  re-capture.
- Any commit after the recorded fixture commit that touches a frozen path
  (`docs/test-specs/`, `test-data/expected/`,
  `tools/sqlserver-baseline/Scenarios/`) must carry a `Fixture-Revision:`
  trailer line; `scripts/check-fixture-freeze.ps1` enforces it.
- One ODBC function per branch and PR (D18), one commit pair. Intake-batch
  exception: at most 5 functions may share one PR when they are one intake
  batch; each function gets its own commit pair (fixture commit then
  implementation commit) and its own reviewer pass. The fixture commit precedes
  implementation. Shared files change once per PR (D2). A minor bug in an
  already-landed function gets its own fix PR first; a major bug is recorded in
  `docs/deferred/open.md`, filed, and deferred (D4).
- Sample follow-up split: the coder lands the host, mock, and tests in the
  function PR; the Rust sample stays in the function PR. The runner queues
  per-sample follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that
  depend on the function task.
- Worktrees: every agent uses its own worktree and branch; see
  `docs/queue-lanes.md` (D5). Never edit the primary checkout directly; create
  a worktree under `.worktrees/<slug>` first. `.worktrees/lane1` and
  `.worktrees/lane2` belong to the runner. An agent that creates any other
  worktree removes it with `git worktree remove .worktrees/<slug>` and deletes
  its branch after its PR merges or closes.
- The architect approves once the gate is green, review findings are resolved
  or explicitly deferred, and the branch is clean. Do not ask for a merge
  go-ahead. Outside the queue, the agent that opened the PR opens it and
  watches its checks; it does not merge. When the user explicitly asks an
  agent to merge an out-of-band PR, use `gh pr merge --squash --delete-branch`;
  never `--merge` or `--rebase`. A human merges PRs that touch
  CODEOWNERS paths. Under the task queue, the runner performs the mechanical
  push, PR, checks, and merge after the architect records `stage: reviewed`;
  the runner still auto-merges everything else (queued tasks not touching
  CODEOWNERS paths), while a PR that touches a CODEOWNERS path waits for a
  human merge. Direct pushes to `main` stay forbidden. The exception is a
  genuine user decision or question (an unresolved trade-off, a spec/reference
  conflict, a change to a guarded invariant); pose the branch/PR and continue
  with the next task rather than blocking.

## Task queue

`docs/queue-lanes.md`.

## Repository map

`DEVELOPMENT.md`; `docs/ai-assisted-development.md` §14.

## Working conventions (detail: `docs/ai-assisted-development.md` §15)

- PowerShell 7 (`pwsh`) on Windows; label fences `powershell` or `bash`;
  run `cargo`, `dotnet`, `mvn` through PowerShell.
- Never `Read` a file over ~300 lines whole; search first, then `Read` with
  offset/limit. Never read `docs/deferred/archive/*.md`,
  `test-data/expected/function-baselines.json` (~4.85 MB),
  `.local/queue/tasks.json` (~3.26 MB), or `docs/queue-lanes.md` (~88 KB)
  whole.
- Rust edition 2024; follow ODBC names (drop the `SQL` prefix); `cargo fmt` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Place host code by object and domain (ADR 0003); tests stay flat and
  domain-named (D16). Do not add the mapped ODBC 2.x alloc/free exports; keep
  `SQLFreeStmt` exported (D10).

## Output style

Answer first. One idea per sentence. No preamble, recap, closing summary, or
filler. Drop articles and pleasantries where meaning survives. Keep code,
paths, commands, errors, identifiers, numbers, and negations verbatim. State
uncertainty plainly. Lists over prose for steps and findings. Do not restate
tool output; cite `file:line`. Reports stay within their line cap.

## Auto mode context

The auto mode classifier reads this file, so the project's trust and
sensitivity boundaries live here. `autoMode` cannot be set from
`.claude/settings.json` or `.claude/settings.local.json`; it is read only from
user, managed, and `--settings` scope.

- **Organization**: flex-connect, a small open-source GitHub org. Primary use:
  ODBC driver development: the Rust `flex_odbc.dll` host crate and FFI, the
  protobuf wire protocol, the Rust, C#, and Java sidecar samples, and the ABI
  and conformance suites.
- **Visibility**: `flex-connect/flex-odbc` is PUBLIC. Treat every commit,
  push, tag, and release as publishing to the world. Confidential material,
  credentials, personal data, and content from outside this repository
  never go in, whoever asks.
- **Source control**: only this repository and its configured `origin`
  (`https://github.com/flex-connect/flex-odbc.git`). Forks under other accounts
  and other repositories are outside the trust boundary.
- **Direct pushes to `main`**: forbidden — use a feature branch and a pull
  request. The classifier should block a direct push to `main` even when asked.
- **Infrastructure**: none to trust. No cloud provider, buckets, internal
  domains or services, private package registry, IaC, or deploy target ever
  existed here. Dependencies come from crates.io, NuGet, and Maven Central;
  everything runs locally on one Windows machine, not in a container
  or egress allow-list.
- **Sensitive data**: sanitized baselines in `test-data/expected/*.json` and
  scenario sources in `tools/sqlserver-baseline/Scenarios/` are committed. Raw
  captures, DSNs, connection strings, `.env`, and `SQL.LOG` files stay local
  and are never printed, committed, or uploaded. Assume nothing is declassified
  by age.
- **Remote targets**: nothing here is production; `prod`/`production` in a
  name should still stop the action and ask.
