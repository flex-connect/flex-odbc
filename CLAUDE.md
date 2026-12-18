# CLAUDE.md

Project instructions for Claude Code. `DEVELOPMENT.md` is the layout and test
strategy; `BUILD.md` is prerequisites and build steps. Per-function ODBC
behavior is in `.claude/rules/odbc-behavior.md` (path-scoped; it loads when a
matching file is read — do not Read that file separately).

## What this is

flex-odbc is an open-source ODBC driver framework (an alternative to SimbaEngine
and Progress DataDirect). A Rust host library, `flex_odbc.dll`, exports the ODBC
C ABI and delegates database work to a per-environment **sidecar** server — in
Rust, C#, Java, or any language — over the version-1 protobuf envelope carried
by the unary gRPC `Sidecar.Call` method over TLS. The goals are language-agnostic
driver development, memory-safe FFI, opaque handles, and bounded IPC.

The conformance target is **ODBC 3.5** (the Microsoft ODBC 3.5 Programmer's
Reference). `SQL_ATTR_ODBC_VERSION` accepts only `SQL_OV_ODBC2` and
`SQL_OV_ODBC3` because ODBC defines no 3.5 attribute value; 3.5 is the
conformance target, not an environment attribute value.

## Supported platform

64-bit Windows (MSVC) only; 32-bit is rejected at compile time. Linux and
unixODBC are #4 (`SQLWCHAR` is 16-bit on Windows, 32-bit on unixODBC).
OS-specific host-core code stays in `sdk/src/platform.rs` and `sdk/src/ipc/`.
The setup surfaces are the exception: their Win32 adapters live beside the setup
engine in `sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`, and
`setup/src/installer.rs` (ADR 0005 decision 13).

## Build, lint, test

Run from the repository root in **PowerShell 7 (`pwsh`)**, not Git Bash. In Git Bash
`link` resolves to coreutils' `/usr/bin/link`, so `cargo build` / `cargo test`
fail with a misleading linker error. Subagents inherit this rule
(`.claude/agents/*`).

Always pass `--test-threads=1`: conformance and config tests mutate
`FLEX_ODBC_ODBCINST_ROOT` and `MOCK_SIDECAR_*`.

While iterating, run only the affected tests, quietly:

- `cargo test -q -p <crate> --test <name> -- --test-threads=1` (this cargo
  already passes `-q` through to libtest; a second `-q` after `--` errors)
- the unified golden run, after `cargo build -q -p flex-odbc-test-harness`
  (that build produces the mock):
  `cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"`

Once, right before handoff — and the reviewer runs this once, not per finding —
run `.\scripts\gate.ps1`. It skips the Rust gate when the branch diff against
`main` is documentation-only (the same rule as the CI `changes` job) and
otherwise runs `cargo fmt --all -- --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, and `.\scripts\test.ps1 -Parallel`. Pass
`-Sequential` to run the canonical sequential test gate. That script builds the
release DLL, the mock, and the samples, runs the suite and the unified golden
run, and checks the export table. `cargo build
--release -p flex-odbc` writes `target\release\flex_odbc.dll`.
`.\scripts\build-sdk.ps1` builds the DLL and sample sidecar and stages
`config\setup-schema.json` beside the DLL.

Test tiers:

- unit — `#[cfg(test)]` in `sdk/src/**`, plus `samples/rust-sample` backend tests
- ABI — `sdk/abi-tests` loads the DLL with `libloading`; `FLEX_ODBC_ODBCINST_ROOT` points at a throwaway driver key for the mock
- SDK conformance — `test-harness/tests/` against `test-harness/src/bin/mock_sidecar/mod.rs`,
  including the golden tiers. Fault-injection and host-only tests stay here.
- cross-implementation — `flex-odbc-test-harness` with `--library` or `--dll <path>` and
  `FLEX_ODBC_CONFORMANCE_SIDECARS`. Samples compile first and never depend on the harness.
- C# — xunit in `samples/csharp-sample/test` (router, the CSV backend, and the gRPC server)
- Java — JUnit in `samples/java-sample/src/test/java/dev/flexconnect/odbc` (router, the H2 backend, backend selection, and the gRPC server)
- CI-only tiers: Driver Manager — `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`; E2E replay — `.\scripts\replay-scenarios.ps1 -Parallel` (DM-backed: `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator`).

Rust is pinned by `rust-toolchain.toml` (1.100.1, with rustfmt and clippy).
Samples implement protocol v1. C# needs .NET 10 (CSV-only starter; the removed `--odbc` flag is a usage error). Java needs JDK 21 and Maven (`java-sidecar.jar`).
Samples need `FLEX_ODBC_SAMPLE_DATA`; the harness sets it on every spawn.

## Architecture and invariants

Layers: `sdk/src/odbc/ffi/` (C ABI) → `sdk/src/odbc/handles/` (registry) →
`sdk/src/sidecar.rs` (transport supervision) → `sdk/src/ipc/` (gRPC transport) →
sidecar server.

- Every export is `extern "system"`, `#[unsafe(no_mangle)]`, and wrapped in
  `guard`/`guard_with_handle`: a panic becomes `SQL_ERROR`/`HY000` and must
  never unwind into the host.
- Handles are opaque monotonic tokens cast to `SQLHANDLE` and never
  dereferenced. Stale or bogus handles return `SQL_INVALID_HANDLE`.
- The environment owns the sidecar channel and its `hello`/`alloc_env` session.
  A connection holds the sidecar-assigned `connection_id` and a connected flag.
- Parents track children in `Environment.connections`,
  `Connection.statements`, and `Connection.descriptors`. Freeing a parent with
  live children is `SQL_ERROR`/`HY010`. The Driver Manager is expected to gate
  a concurrent child alloc against that free; direct-FFI callers must not race
  it until the future transport close marker lands.
- Never hold the registry lock while taking an object lock or doing I/O, and do
  not import the ODBC Driver Manager (`odbc32`).
- Keep `unsafe` at the FFI boundary with a `SAFETY` comment. Prefer borrowing,
  and validate lengths before allocating.
- Do not add a second transport; gRPC is the only one (ADR 0007 decision 6).
  Do not treat per-environment serialization as a Driver Manager rule without
  ADR 0002 and #1. A sidecar that does not advertise `supports_cancel` must not
  receive cancel requests.

## Wire protocol

Field-level protocol rules are in `.claude/rules/wire-protocol.md` (path-scoped
to `proto/`, `sdk/src/ipc/`, `sdk/src/sidecar.rs`, `crates/flex-odbc-proto/`,
`samples/`, and `test-harness/`). Do not Read that file separately.

## Specification precedence and test-first workflow

Normative behavior is the Microsoft ODBC Programmer's Reference:
https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

- The tester fetches the function's reference page once and puts a verbatim
  **Reference digest** in the spec (Returns table, SQLSTATE table, applicable
  argument rules). The coder uses that digest and fetches the page only when
  the digest and the captures leave a question open, and says so. The reviewer
  fetches the page independently. Cite the URL, for example https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- Use the reference to resolve disagreements and ambiguous docs.
- The reference decides behavior and SQLSTATEs. A capture
  (`test-data/expected/function-baselines.json`, `query-baselines.json`) is
  the oracle only where the reference is silent or explicitly leaves the
  behavior driver-defined. Tests read the JSON, never the generated
  `test-data/expected/*.csv` views.
- A capture that contradicts the reference stays in the baseline as a
  documented deviation and may be an explicit `PENDING_REPLAY` entry, never
  the host expectation. Record it in `docs/deferred.md`; the tester records
  the deviation and proceeds, escalating only when the reference is genuinely
  ambiguous.
- Captured SQL is ANSI/ODBC standard, not the SQL Server dialect. The tester
  converts a server spelling to its ANSI/ODBC form before capture; a construct
  with no such form is not captured, and its host pass-through is proven by a
  unit test plus a mock-sidecar wire test.
- Tests come first. See `.claude/skills/odbc-test-author/SKILL.md`.

Roles: scheduler (main session), `task-architect` (one queued task, launched
as a fresh process, and started again for blocked-task recovery and PR
follow-up), `queue-proposer`, `task-tester`, `task-coder`, `task-reviewer`,
`task-triage`, `task-pr-watcher`, and `adr-griller` (architect-dispatched
leaves). Conflict repair is a `task-coder` delivery mode, not a separate role.
Sequence and artifacts: `docs/roadmap.md` — read the section for the target
phase.

**Role boundary (strict).** Every change under `sdk/`, `proto/`, the mock
(`test-harness/src/bin/`), and `samples/` is implemented by `task-coder`, not by
the architect. The architect orchestrates, settles protocol/spine shape, writes
plans, ADRs, docs, and counts, commits, merges, and edits documentation; it does
not implement a slice itself. If a coder run fails or a one-line fallout fix is
needed, the architect may make that minimal fix but must say so explicitly in
its report and keep it out of a slice's substantive design. Under the task
queue, the fresh `task-architect` process holds the architect role for one
task; the main session is only the scheduler.

### Agent sequencing and consultation

- One function, in order: tester → fixture commit → coder → reviewer. Do not
  run the tester and coder in parallel on the same function. The fixture is
  the contract and precedes implementation (D2); both edit shared files and
  the same build tree (D5).
- Parallelism is only independent functions on disjoint worktrees with
  disjoint shared files, or read-only reviewer fan-out. Same-tree
  `cargo`/`dotnet`/`mvn`, the harness's process-global environment, and the
  SQL Server capture share make parallel builds flaky.
- Keep the tester resumable. The coder routes capture or spec questions through
  the architect, who resumes the tester. The coder and tester may revise the
  spec/test code and scenarios; the architect commits the new fixture and
  re-checkpoints `fixture-committed`. The tester does not edit implementation.
  The coder does not hand-edit the spec or baseline to make code pass.
- After implementation starts, the fixture is frozen unless a real capture/spec
  defect surfaces; that defect is resolved by a new fixture commit from the
  tester, with the reason recorded. Never hand-edit the baseline.
- Iteration is bounded: at most 3 rounds of coder↔tester spec/test revision
  and 3 rounds of coder↔reviewer finding resolution. After 3, the architect
  decides; if human input is needed, checkpoint `architect-blocked` and the
  runner blocks the task.

Guardrails:

- Never hand-edit `function-baselines.json`, `query-baselines.json`, or
  `test-data/expected/*.csv`. Change a scenario under
  `tools/sqlserver-baseline/Scenarios/` (or a query case's `# name:` / `# query:`
  lines) and re-capture.
- One ODBC function per branch and PR (D18), one commit pair. The fixture
  commit precedes implementation. Shared files change once per PR (D2). A
  minor bug in an already-landed function gets its own fix PR first; a major
  bug is recorded in `docs/deferred.md`, filed, and deferred (D4).
- Every agent that changes files works in its own git worktree on its own
  branch, never in the primary checkout. Sequential agents on one task
  (tester → fixture commit → coder → reviewer) share that task's worktree and
  branch because they hand off commits in order; agents running at the same
  time use disjoint worktrees and branches. Delete the branch and remove the
  worktree once the PR is merged (`scripts/cleanup-local.ps1` previews this
  with `-WhatIf`). The persistent queue-runner worktrees `.worktrees\lane1`
  and `.worktrees\lane2` are the only worktrees that outlive a merge: their
  worktrees stay, while their merged branches are still deleted (D5).
- A task's worktree lives under `.worktrees\<slug>`, one worktree per
  concurrent task; the lane worktrees are fixed because each lane runs its
  tasks sequentially. An out-of-band task takes its own `.worktrees\<slug>`
  worktree on a `feat/`/`fix/` branch like a queued one. Do not use the
  harness's agent worktree isolation (`isolation: "worktree"` on the Agent
  tool): it creates `.claude\worktrees\agent-<id>`, harness state outside the
  repository convention, and a PreToolUse hook refuses it.
- The architect approves the change once the gate is green, review findings
  are resolved or explicitly deferred, and the branch is clean. Do not ask for
  a merge go-ahead. Outside the queue, the agent that opened the PR owns it to
  the end: watch its checks, squash-merge once the gate and review are green,
  then remove its worktree and branch. Under the task queue, the runner
  performs the mechanical push, PR, checks, and merge after the architect
  records `stage: reviewed`; direct pushes to `main` stay forbidden. The
  exception is a genuine decision or question for the user (an unresolved
  trade-off, a spec/reference conflict, a change to a guarded invariant); in
  that case pose the branch/PR and continue with the next task rather than
  blocking.

### Task queue

`.local/queue/tasks.json` is local, git-ignored scheduler state under the
repository-root `.local/` directory (outside `target/`, so `cargo clean` and
`cleanup-local.ps1` leave it alone). One task is
one function (D18) and one branch/PR; the branch is `feat/<slug>` for feature
work or `fix/<slug>` for a tooling hotfix, and the runner refuses any other
prefix. The main session never implements: it proposes with
`.\scripts\queue-proposer.ps1`, applies the proposal and every mutation with
`.\scripts\queue-control.ps1`, and runs lanes with `.\scripts\queue-runner.ps1`
(`/queue init|next|status|unblock`), relaying the result. The runner starts a
fresh `claude -p` process per task with `--agent task-architect`, so
the model context resets every task; that process is the task's architect and
spawns only `task-tester`, `task-coder`, `task-reviewer`, `task-triage`,
`task-pr-watcher`, and (for an ADR task) `adr-griller`. Depth stops there —
`task-triage`, `task-pr-watcher`, and `adr-griller` are leaves. The architect
stops at `stage: reviewed`; the runner performs the mechanical push, PR,
checks, and squash merge, and after PR submission starts
the architect again with the PR number to direct follow-up. Every stage
is checkpointed to the queue, a stale claim is reclaimed after
`lease_minutes`, a task is killed after `task_timeout_minutes` (default 150),
a stage with no queue checkpoint for `stage_timeout_minutes` (default 60) is
killed and retried, and a `blocked` task never stops the queue; resume one
with `scripts\queue-control.ps1 -Unblock <id>` or `/queue unblock <id>`. Each
attempt logs to `.local/queue/logs/`. The per-machine, git-ignored
`.claude/settings.local.json` must allow `Agent`, `Skill`, repo-scoped
`Write`/`Edit`, `git add`/`commit`/`checkout`/`fetch`/`pull`, and the queue
scripts each process calls, named in both spellings Claude Code matches
literally: `PowerShell(.\scripts\queue-control.ps1:*)` and
`PowerShell(scripts\queue-control.ps1:*)` for the architect's checkpoints, and
the primary checkout's rules also list those two plus
`PowerShell(.\scripts\queue-proposer.ps1:*)` and
`PowerShell(scripts\queue-proposer.ps1:*)` for proposals; `claude -p` denies
anything else.

## Configuration and lifecycle

- Discovery: the resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key is the
  only source. There is no `driver.properties` and no `FLEX_ODBC_CONFIG`. A
  test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`, names a registry path
  relative to `HKCU`; production never sets it. The process CWD is never
  searched.
- Discovery yields a TLS gRPC client configuration: `ProtocolType=protobuf`
  (case-insensitive) and `TransportEndpoint=https://host[:port]` are required,
  with optional `TransportTls*` material and `TransportTokenFile` (the only
  token source). Server trust comes from the Windows system store. Stale
  pipe-era values, including `TransportType`, `SidecarCommand`, `IpcMode`, and
  `IpcTimeoutMs`, are ignored. A missing or unusable configuration allocates a
  host-only environment reporting `IM002`/`IM001` (ADR 0007; see also ADR 0002
  §7).
- `SQLAllocHandle(ENV)` opens the channel and runs `hello`/`alloc_env`.
  `SQLDisconnect` leaves the channel up. `SQLFreeHandle(DBC)` sends
  `free_connect`. `SQLFreeHandle(ENV)` sends `free_env` and closes the channel.
- Follow-ups: Linux/unixODBC (#4) and async execution (out of scope).

## Repository map

See `DEVELOPMENT.md` for the tree. `tools/client-simulator/` builds a
credential-free fixture from a Driver Manager `SQL.LOG` and replays it (direct
library/DLL, or opt-in `--dm`). Power BI scenarios live in
`test-data/power-bi/scenarios.json`: Import
(`test-data/power-bi/import/power-bi-import.json`) and DirectQuery
(`test-data/power-bi/direct-query/power-bi-directquery.json`, modeled for the
mock by `direct-query-cases.json`), specified by
`docs/test-specs/phase-4/power-bi-import-trace.md` and
`docs/test-specs/phase-4/power-bi-directquery-trace.md`. Samples share `model` /
`data` / `view` / `backend` / `controller` / `server`. Rust is a
`src/lib.rs` plus `src/main.rs` (`Program.cs` and the Java `Main` are the other
entry points); the harness CLI drives the compiled Rust sample. C# tests are in
`samples/csharp-sample/test`; Java tests are in `samples/java-sample/src/test`.

## Working conventions

### Shell commands

The interactive shell is **PowerShell 7 (`pwsh`)** on 64-bit Windows. The Bash
tool and a user's `!` prefix run Git Bash, which is a different language: a
command that works in one often fails in the other.

- Match the syntax to where the command runs, and label every code fence
  `powershell` or `bash` so the reader knows which shell it is for. Give
  PowerShell syntax for the user's prompt; give Bash syntax for a block you run
  with the Bash tool or that the user will run with `!`.
- PowerShell: backtick for continuation, `$env:NAME` for environment
  variables, `.\script.ps1` for a local script, backslash paths. Git Bash:
  backslash at end of line for continuation, `$NAME` environment variables,
  `./script.sh`, forward-slash paths; a backtick starts command substitution
  and is not a continuation.
- Never paste a multi-line PowerShell command into `!` or the Bash tool.
- Run `cargo`, `dotnet`, and `mvn` through the PowerShell tool. Git Bash
  resolves `link` to coreutils' `/usr/bin/link`, so the MSVC linker fails with
  a misleading error.
- Use `pwsh` in any command shown to the user. Do not hand out
  `powershell.exe` (Windows PowerShell 5.1) commands unless 5.1 is the target.

- Never `Read` a file over ~300 lines whole. Search first (`Grep`, or
  `Select-String -Context`), then `Read` with `offset` and `limit`. Query
  baseline JSON by scenario name; never print the whole file.
- Rust edition 2024. Follow ODBC names. Wrappers drop the `SQL` prefix
  (`SQLDriverConnect` → `driver_connect`, `SQLAllocHandle` → `alloc_handle`).
  Do not invent `try_` or `_raw`.
  Other helpers are named for what they do. `cargo fmt` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Place host code by object and domain, not by function (ADR 0003):
  `sdk/src/odbc/ffi/` is a thin C-ABI adapter; `Env`/`Dbc`/`Stmt`/`Desc` own
  identity, lifetime, and diagnostics; a statement owns its query lifecycle and
  `ResultSet`/`Cursor` own result behavior; conversion is
  `sdk/src/odbc/convert/`. No module per entrypoint
  and no object per function — add a method on the owning object and a thin
  FFI adapter. Tests stay flat and domain-named (D16).
- Do not add the mapped ODBC 2.x alloc/free exports (`SQLAllocEnv`,
  `SQLAllocConnect`, `SQLAllocStmt`, `SQLFreeEnv`, `SQLFreeConnect`); the
  Driver Manager maps them to `SQLAllocHandle` / `SQLFreeHandle`. `SQLFreeStmt`
  stays exported: only `SQL_DROP` is mapped (D10). The existing 2.x exports
  stay for back-compat; removing them is a separate change.
- Comments describe current behavior. No history comments ("legacy",
  "formerly", "used to"); history belongs in the ADR and git. Add tests for
  new behavior, and update `BUILD.md` / `DEVELOPMENT.md` when behavior or
  commands change.
- Expectations come from the reference, and from the SQL Server capture only
  where the reference is silent or explicitly driver-defined; never a guess.
  Regenerate
  with `dotnet run --project tools\sqlserver-baseline -c Release -- all`
  after editing `Scenarios/<Domain>Scenarios.cs` or a query case's `# name:` /
  `# query:` lines. The mock's rows mirror the query baselines; the SDK query
  tier fails if they drift.

## Auto mode context

The auto mode classifier reads this file's content, so the project's trust and
sensitivity boundaries live here. `autoMode` cannot be set from
`.claude/settings.json` or `.claude/settings.local.json`; Claude Code reads it
only from user, managed, and `--settings` scope.

- **Organization**: flex-connect, a small open-source GitHub org. Primary use
  is ODBC driver development: the Rust `flex_odbc.dll` host crate and its FFI,
  the protobuf wire protocol, the Rust, C#, and Java sidecar samples, and the
  ABI and conformance suites.
- **Visibility**: `flex-connect/flex-odbc` is PUBLIC. Treat every commit,
  push, tag, and release as publishing to the world. Confidential material,
  credentials, personal data, and content sourced from outside this repository
  never go in, whoever asks.
- **Source control**: only this repository and its configured `origin`
  (`https://github.com/flex-connect/flex-odbc.git`). Forks under other accounts
  and any other repository are outside the trust boundary.
- **Direct pushes to `main`**: forbidden — use a feature branch and a pull
  request. The classifier should block a direct push to `main` even when asked.
- **Infrastructure**: none to trust. No cloud provider, buckets, internal
  domains or services, private package registry, IaC, or deploy target ever
  existed here. Dependencies come from crates.io, NuGet, and Maven Central;
  everything runs locally on one Windows developer machine, not in a container
  or egress allow-list.
- **Sensitive data**: DSNs and connection strings, `.env`, and captured
  baselines under `test-data/expected/` and `tools/sqlserver-baseline/` stay
  local and are never printed, committed, or uploaded. Assume nothing is
  declassified by age.
- **Remote targets**: nothing here is production; `prod`/`production` in a
  name should still stop the action and ask.
