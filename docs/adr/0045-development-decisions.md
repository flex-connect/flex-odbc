# 0045 — Development decisions register (D1–D21)

- **Status:** Proposed (owner direction 2026-12-31)
- **Implementation:** no code — records existing decisions; no behavior change
- **Date:** 2026-12-31
- **Deciders:** project owner (direction, 2026-12-31), task architect (record)
- **Related:** ADR 0002, ADR 0003, ADR 0006, ADR 0007, ADR 0010, ADR 0024,
  `docs/archive/roadmap.md`, `docs/ai-assisted-development.md`,
  `docs/queue-lanes.md`, `docs/tracking/README.md`
- **Amends:** none
- **Wire impact:** none
- **Grill:** not required — records existing decisions; changes no wire, API, or invariant

## Context

`docs/roadmap.md` defined the development decisions D1–D21 alongside the phase
ledger. The roadmap is archived at `docs/archive/roadmap.md`; this ADR is the
durable record of the decisions. Each entry either points to the kept document
that records the decision in full or carries the decision text where no kept
document does.

## Decisions

### D1 — statement handles are host-local tokens, but allocation requires a connected connection

Captured SQL Server behavior (`alloc_stmt_on_allocated_connection`) returns
`SQL_ERROR`/`08003` when a statement is allocated on a connection that is not
connected, and `SQLDisconnect` invalidates live statement handles. Keep the
token host-local (no sidecar round-trip), reject allocation while disconnected,
and treat statements as closed by disconnect. The sidecar learns a statement on
its first statement-scoped request and keys cursor state by
`(connection_id, statement_id)`. Statement ids may repeat across processes;
they are scoped to their connection in every message.

Governing: ADR 0003 decision 1 (handle identity/lifetime), ADR 0024 decision 3
(explicit parent handles), `docs/developer/conformance-matrix.md`
(`SQLAllocHandle`, `SQLDisconnect`), `docs/developer/sidecar-guide.md`
(handles), `.claude/rules/wire-protocol.md` (statement keying).

### D2 — one PR per function, one commit pair per function

An intake batch may bundle at most 5 functions in one PR (D18 exception); each
function keeps its own fixture commit, implementation commit, and reviewer
pass. Shared files (`proto/*.proto`, the dispatch `match`, `ffi/`, the export
list `sdk/abi-tests/exported-symbols.txt` (read by
`sdk/abi-tests/tests/export_table.rs` and `scripts/test.ps1`),
`tools/sqlserver-baseline/`, and the three sample dispatchers) change once per
PR instead of colliding across functions. Within the function PR: the tester's
fixture commit (scenarios, captured JSON, `REQUIRED_SCENARIOS`, test spec —
green, adds no replay assertion) precedes every implementation commit, there is
one implementation commit per function, and shared spine files change only in
the first implementation commit. D18 makes the function the branch/PR boundary;
implementation is sequential within a phase and review fans out.

Governing: `CLAUDE.md` (agent sequencing and guardrails).

### D3 — every phase is gated

Recorded in full in `CLAUDE.md` (Build, lint, test),
`.claude/agents/task-architect.md`, and `.claude/agents/task-reviewer.md`: the
gate is `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, and `.\scripts\test.ps1`, plus the external-sidecar
conformance tier when sidecars are configured. Run the gate once per commit:
the reviewer does not repeat a full gate that the coder (or the architect)
already ran green on the same tree when review changes nothing. Any review fix
starts a new commit, so it gets a fresh full gate before `reviewed`.

### D4 — deferred findings

Recorded in `CLAUDE.md` (guardrails) and `docs/tracking/README.md`: deferred
findings are recorded in `docs/tracking/items/<YYYY-MM>/<id>.md` in the phase
PR. The architect files them as GitHub issues only in a batch the user
approves.

### D5 — every agent works in its own worktree on its own branch

The primary checkout is never used for agent work. Sequential tester → coder →
reviewer share the task's worktree and branch because they hand off commits in
order; agents running at the same time get disjoint worktrees and branches. The
branch and worktree are deleted once the PR merges. Queue-runner tasks always
run in their dedicated `.worktrees\lane<N>` worktrees, which the runner owns.
Any other agent-created worktree lives under `.worktrees\<slug>`; the agent
that creates it owns its cleanup and removes it with `git worktree remove`
(and deletes the branch) after its PR merges or closes.
`scripts\cleanup-local.ps1` removes merged, clean ad-hoc worktrees as a
backstop.

Same-tree parallelism stays rejected for two pairs, even though the gate now
overlaps the PR with review:

- **tester with coder** — the fixture is the coder's contract and must be
  committed first; a capture written while the coder reads the spec is not a
  contract.
- **gate with reviewer** — both build in the same `target/` and run the
  harness's process-global environment (`FLEX_ODBC_ODBCINST_ROOT`,
  `MOCK_SIDECAR_*`), and the SQL Server capture is a single shared resource.
  The measured gate is 3-6 minutes; two same-tree gates double that CPU and
  can flip timing-sensitive deadline tests, so the reviewer's second gate is
  removed by policy rather than run beside the first.

Governing: `CLAUDE.md` (worktrees), `docs/queue-lanes.md`.

### D6 — SQL Server baseline capture lives in one .NET tool

`tools/sqlserver-baseline` is a console app with `load`, `queries`,
`functions`, and `all` commands. It loads the fixture schema, writes
`test-data/expected/*.csv` and `query-baselines.json`, and writes
`test-data/expected/function-baselines.json`. Inline PowerShell `Add-Type` was
rejected as unreviewable, and separate scripts would duplicate the setup path;
one tool owns the SQL Server side of both baselines.

Governing: `DEVELOPMENT.md` (baselines), `tools/sqlserver-baseline/README.md`.

### D7 — `statement_id` is the host registry token

`statement_id` is the host registry token, scoped by `connection_id`. It is
never sidecar-assigned.

Governing: `docs/developer/sidecar-guide.md` (handles),
`.claude/rules/wire-protocol.md`.

### D8 — `SQLExecDirect` has its own `ExecDirectRequest` body

One round-trip; a later `SQLExecute` is a sequence error, matching the capture.

Governing: `.claude/rules/odbc-execute.md`, `.claude/rules/wire-protocol.md`.

### D9 — each baseline step has a `match` policy

Recorded in `.claude/skills/odbc-test-author/SKILL.md` and
`tools/sqlserver-baseline/README.md`: return code and SQLSTATE are asserted
where portable; SQL Server message text and native errors are recorded but
never asserted. Server-specific scenarios are `capture-only`.

### D10 — `SQLFreeStmt` options follow the capture

Recorded in `docs/developer/conformance-matrix.md` (`SQLFreeStmt`): CLOSE,
UNBIND, and RESET_PARAMS succeed; an unknown option is `SQL_ERROR`/`HY092`.
`CLAUDE.md` and `docs/ai-assisted-development.md` record that `SQLFreeStmt`
stays exported because only `SQL_DROP` is mapped.

### D11 — host serialization is a choice, not a Driver Manager rule

Recorded in ADR 0002 decision 1: the Driver Manager enforces per-handle
function-sequence rules (`HY010`) but explicitly permits out-of-band
`SQLCancel`; different connection handles may run concurrently subject to the
driver's thread-safety level. The host keeps one data request in flight per
environment; cancellation is the only control exception (ADR 0002 decision 4).

### D12 — gRPC over TLS is the only transport

Recorded in ADR 0007 decisions 1, 1a, 4, 6, and 7: the transport is a TLS gRPC
client built unconditionally and selected by the registry grammar rather than a
`transport.type` key; `TransportEndpoint=https://host[:port]` and
`ProtocolType=protobuf` are required, with `TransportTls*` material or a
`TransportTokenFile`; `transport.type` and `ipc.mode` are not configuration
keys and a stale `TransportType`, `SidecarCommand`, or `IpcTimeoutMs` is
ignored; a loopback endpoint needs a client certificate and key pair or a
token file, and a remote endpoint requires mutual TLS; requests carry deadlines
derived from the ODBC attributes (`SQL_ATTR_LOGIN_TIMEOUT`,
`SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_CONNECTION_TIMEOUT`), and the environment
handshake is bounded by a fixed host constant. ADR 0008 records the
authentication material.

### D13 — cancellation is a single-slot, capability-negotiated control call

Recorded in ADR 0002 decision 4: `CancelRequest`/`CancelResponse` and a
worker-side cancel hook over gRPC, out of band from the data slot; general
multiplexing and per-connection concurrency are not adopted (ADR 0002, #1).

### D14 — fetch is pull/unary

Recorded in ADR 0002 decision 6: the host sends a fetch request only when the
application calls `SQLFetch`; no server streaming or prefetch.

### D15 — statement-level async execution is implemented host-locally; idle reuse is implemented

Recorded in ADR 0002 decision 8 (host-local statement-level polling,
`SQL_ASYNC_MODE = SQL_AM_STATEMENT`, over the existing single data round-trip
slot with no wire change; the amendment landed 2026-12-24) and ADR 0007 §5
(the per-environment channel closes after an idle timeout and reopens
transparently on the next call, #22).

### D16 — tests and the scenario catalog are divided by domain; scripts are pipeline orchestration

Protos are flat domain files with one shared package; conformance tests are
flat files under `test-harness/tests/`; SQL Server scenarios live in
`Scenarios/<Domain>Scenarios.cs` with `Catalog.All` reproducing the checked-in
JSON order. `setup-env.py`, `build-sdk.ps1`, and `test.ps1` are pipeline stages
and are not split by object.

Governing: `CLAUDE.md` (working conventions), `docs/ai-assisted-development.md`.

### D17 — one active statement per connection; statement handles are unlimited

`SQLGetInfo` reports `SQL_MAX_CONCURRENT_ACTIVITIES = 1` and its ODBC 2.x
alias `SQL_ACTIVE_STATEMENTS = 1` (Phase 4). Allocation is not limited: any
number of statement handles may exist under a connection. "Active" follows ODBC
(results pending). The sidecar enforces the limit: a cursor-opening exec,
execute, or catalog call from another statement on the same connection returns
`SQL_ERROR`/`HY000` "Connection is busy with results for another hstmt"
(captured 2026-12-07; `concurrency_limit_second_statement_busy`). A non-query
on the active statement, `free_stmt`, disconnect, and `free_connect` release
the slot. The host will not duplicate the check; the per-environment transport
serialization (D11) is unrelated. `SQLCloseCursor` and
`SQLFreeStmt(SQL_CLOSE)` send the additive `free_cursor` when a cursor is open,
so the sidecar releases the slot on a close as well as on statement free,
disconnect, and `free_connect`; the two close paths' release scenarios
(`concurrency_limit_close_cursor_releases` and
`concurrency_limit_free_stmt_close_releases`) replay green.
`SQLAllocHandle(SQL_HANDLE_STMT)` returns `SQL_ERROR`/`08003` unless the
connection is open (D1).

Governing: `.claude/rules/odbc-info.md`, `DEVELOPMENT.md`,
`.claude/rules/wire-protocol.md`.

### D18 — one ODBC function per branch and PR

Each function gets its own branch and PR; a second function is never bundled
into a function branch/PR. Intake-batch exception: an intake batch may bundle
at most 5 functions in one PR when they are one intake batch; each function
gets its own commit pair (fixture commit then implementation commit) and its
own reviewer pass. If work on the function reveals a minor defect in an
already-implemented function, land a separate fix PR first and base the new
function PR on it. A major defect is recorded in
`docs/tracking/items/<YYYY-MM>/<id>.md`, filed as a GitHub issue in the next
approved batch (D4), and deferred rather than blocking the function.

Governing: `CLAUDE.md` (guardrails), `.claude/agents/queue-proposer.md`.

### D19 — one narrow vertical slice first, then horizontal expansion

Historical strategy, superseded by the completed phases; the full text is in
`docs/archive/roadmap.md`.

### D20 — multiple result sets use an additive `more_results` request

Execute/`exec_direct` returns the first result set and the sidecar keeps the
rest keyed by `(connection_id, statement_id)`. `SQLMoreResults` sends
`MoreResultsRequest { connection_id, statement_id, max_rows }` (request body
field 41) and receives the next result set's `Result` and first bounded `Page`,
a row-count-only `affected_rows`/`affected_rows_unavailable` reply with no
result or page, or `OperationStatus NO_DATA`. The host discards the current set
when it advances, and `free_cursor`/`free_stmt` discard the remainder. The entry
is additive with no protocol version bump and no hello capability, following the
D17 `free_cursor` precedent; pulling each set instead of returning a list in the
execute reply keeps pages bounded and the message-size rule uniform (D14).

Governing: `.claude/rules/wire-protocol.md`, `.claude/rules/odbc-execute.md`,
`docs/developer/conformance-matrix.md` (`SQLMoreResults`), ADR 0023, ADR 0029.

### D21 — CI passes one pre-built command-line string to the harness

The sample conformance `--sidecar` value is itself a command line: the harness
re-splits it with `CommandLineToArgvW` before spawning, so a workspace path
containing spaces must stay quoted through that second parse too.
`scripts/sample-conformance.ps1` builds the value once
(`New-SidecarCommandLine`) and launches the harness through `ProcessStartInfo`
with a CRT-escaped argument string instead of PowerShell's native `&`
marshalling, so the result does not depend on the caller's
`$PSNativeCommandArgumentPassing` mode (Legacy, Standard, or Windows, including
Windows PowerShell 5.1). Its `-SelfTest` stages the mock under a path with
spaces and probes every mode the host supports, and `scripts/test.ps1` runs it
in the D3 gate. The construction and launch helpers live in
`scripts/harness-invocation.ps1`; the local sample tiers in `scripts/test.ps1`
share them (`Invoke-SampleHarness` for the sequential tiers and `Invoke-Process`
for the `Start-Job` matrix), so those launches are safe on a workspace path with
spaces too. Do not reintroduce a pre-quoted `Start-Process -ArgumentList`
argument, an unquoted path, or a native `&` launch of a pre-quoted `--sidecar`
value.
