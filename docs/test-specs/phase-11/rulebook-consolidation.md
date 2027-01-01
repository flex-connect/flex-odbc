# Phase 11 — Rulebook consolidation (`11-rulebook-consolidation`)

Docs-only task. Branch `feat/rulebook-consolidation`, lane 1. No ODBC entrypoint.

## Reference

None — docs-only task, no ODBC reference. The contract below and the existing
repository docs are the authority.

## Scope

Touches only `CLAUDE.md` and `docs/**` (the queue record's `touches`:
`CLAUDE.md`, `docs/developer/queue-lanes.md`, `docs/archive/roadmap.md`,
`docs/developer/ai-assisted-development.md`, `docs/archive/deferred.md`, `docs/archive/deferred/`,
`docs/archive/agent-changes/`, `docs/test-specs/phase-11/`). Do not edit `.claude/`,
`.github/`, `scripts/`, `test-data/`, `tools/`, or `DEVELOPMENT.md`. Do not
commit. Rule, agent, settings, and hook changes are operator-applied drafts
under `docs/archive/agent-changes/`.

Anchors below are against the branch base `cd4f5047` (the current tree). The
coder re-checks every anchor before writing a draft.

## Contract

### 1. Rule split draft (`docs/archive/agent-changes/rules-split.md`)

Write an operator-applied draft at `docs/archive/agent-changes/rules-split.md`. Do not
edit `.claude/**`. The draft targets:

- `.claude/rules/odbc-behavior.md` — split into per-area files and deleted;
- `.claude/rules/wire-protocol.md` — paths only;
- new `.claude/rules/config.md` — the moved `Configuration and lifecycle`
  section.

The draft header follows `docs/archive/agent-changes/wire-protocol-proto-guard.md`:

```markdown
# Rule split and config rule — applyable proposal

- Targets: `.claude/rules/odbc-behavior.md` (split and delete),
  `.claude/rules/wire-protocol.md` (paths), and new `.claude/rules/config.md`
- Status: open (operator-applied).
- Contract: `CLAUDE.md`, `docs/developer/ai-assisted-development.md` §8, and the
  per-area rule files below.
- Why: `odbc-behavior.md` is one 46,801-byte section and `test-harness/**`
  loads both broad rules; split it by area with narrow `paths:`, drop
  `test-harness/**` from the broad lists, add `crates/flex-odbc-server/**` to
  the wire rule and `sdk/abi-tests/**` to the ODBC rule, and move the
  configuration section out of `CLAUDE.md`.
- Verification: anchors checked against `cd4f5047` on 2026-12-18.
```

#### 1.1 Per-area rule files and `paths:` frontmatter

The five named areas are the contract: strings/wide, diagnostics, descriptors,
statement, catalog. The statement area is split into two files
(`odbc-statement.md` and `odbc-fetch.md`) so every rule file stays under the
15 KB budget that `11-repo-hygiene-checks` will enforce. Create these six files
and delete `.claude/rules/odbc-behavior.md`:

| File | Heading | Content |
|---|---|---|
| `.claude/rules/odbc-strings-wide.md` | `## ODBC strings and wide forms` | ANSI/wide intro + `To add an entrypoint` |
| `.claude/rules/odbc-diagnostics.md` | `## ODBC diagnostics` | Diagnostics bullet |
| `.claude/rules/odbc-descriptors.md` | `## ODBC descriptors and attributes` | Descriptors, `SQLBindCol`, `SQLBindParameter`, `SQLSetStmtAttr`/`SQLGetStmtAttr`, `SQLSetConnectAttr`/`SQLGetConnectAttr` |
| `.claude/rules/odbc-statement.md` | `## ODBC statement and connection` | Synchronization, `SQLCancel`, Connection, `SQLDisconnect`, `SQLExecDirect`, `SQLPrepare`, `SQLExecute`, `SQLMoreResults`, `SQLFreeStmt`, `SQLCloseCursor`, `SQLFreeHandle(STMT)`, `SQLNumParams`, `SQLDescribeParam`, `SQLEndTran`, `SQLSetEnvAttr`/`SQLGetEnvAttr` |
| `.claude/rules/odbc-fetch.md` | `## ODBC fetch and result metadata` | `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLRowCount`, `SQLGetData` |
| `.claude/rules/odbc-catalog.md` | `## ODBC catalog and information` | `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLForeignKeys`/`SQLStatistics`/`SQLSpecialColumns`/`SQLProcedures`/`SQLProcedureColumns`/`SQLTablePrivileges`/`SQLColumnPrivileges` |

Exact frontmatter for each file (paths are repo-relative globs; keep the
`/**` and `/**/*` pairs):

`.claude/rules/odbc-strings-wide.md`:

```yaml
---
paths:
  - "sdk/src/odbc/ffi/**"
  - "sdk/src/odbc/ffi/**/*"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/**"
  - "sdk/abi-tests/**/*"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---
```

`.claude/rules/odbc-diagnostics.md`:

```yaml
---
paths:
  - "sdk/src/odbc/diag.rs"
  - "sdk/src/odbc/ffi/diagnostics.rs"
  - "sdk/src/odbc/ffi/common.rs"
  - "sdk/abi-tests/tests/diagnostics.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-10/**"
  - "docs/test-specs/phase-10/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---
```

`.claude/rules/odbc-descriptors.md`:

```yaml
---
paths:
  - "sdk/src/odbc/descriptor.rs"
  - "sdk/src/odbc/attributes.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/convert/parameter.rs"
  - "sdk/abi-tests/tests/statement.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-5/**"
  - "docs/test-specs/phase-5/**/*"
  - "tools/sqlserver-baseline/Scenarios/DescriptorScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
---
```

`.claude/rules/odbc-statement.md`:

```yaml
---
paths:
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/ffi/cancel.rs"
  - "sdk/src/odbc/ffi/allocation.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/src/odbc/handles/**"
  - "sdk/src/odbc/handles/**/*"
  - "sdk/src/odbc/parameters.rs"
  - "sdk/src/odbc/response.rs"
  - "sdk/src/odbc/connect.rs"
  - "sdk/src/odbc/mod.rs"
  - "sdk/abi-tests/tests/statement.rs"
  - "sdk/abi-tests/tests/connect.rs"
  - "docs/test-specs/phase-0/**"
  - "docs/test-specs/phase-0/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrepareScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ExecuteScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---
```

`.claude/rules/odbc-fetch.md`:

```yaml
---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/tests/statement.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/FetchScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
---
```

`.claude/rules/odbc-catalog.md`:

```yaml
---
paths:
  - "sdk/src/odbc/info.rs"
  - "sdk/src/odbc/functions.rs"
  - "sdk/src/odbc/type_info.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/abi-tests/tests/catalog.rs"
  - "docs/test-specs/phase-4/**"
  - "docs/test-specs/phase-4/**/*"
  - "tools/sqlserver-baseline/Scenarios/InfoScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/FunctionsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TypeInfoScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TablesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrimaryKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ForeignKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatisticsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/SpecialColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProceduresScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProcedureColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TablePrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/MetadataScenarios.cs"
---
```

Notes:

- `test-harness/**` is dropped from every rule path. `sdk/abi-tests/**` is
  added to the ODBC rule set (the strings/wide file carries the broad
  `sdk/abi-tests/**`; the area files carry their domain test file).
- `sdk/src/odbc/ffi/statement.rs` is shared by the descriptors, statement,
  fetch, and catalog rules because it holds those entrypoints; the narrow paths
  still separate the domain modules, specs, and scenario files.
- The draft must contain the complete verbatim text of each new file: the
  frontmatter above, the heading, and the bullets copied verbatim from the
  line ranges in §1.2. Do not reword or reflow the bullets.

#### 1.2 Partition of `.claude/rules/odbc-behavior.md` (666 lines)

The draft records the before block (lines 1-13: frontmatter and
`## ODBC behavior`) and the after blocks (the six files). Move each line range
verbatim:

| Current lines | Bullet / block | New file |
|---|---|---|
| 15-45 | ANSI/wide intro paragraph | `odbc-strings-wide.md` |
| 46-52 | Synchronization | `odbc-statement.md` |
| 53-72 | `SQLCancel`/`SQLCancelHandle` | `odbc-statement.md` |
| 73-92 | Connection | `odbc-statement.md` |
| 93-95 | `SQLDisconnect` | `odbc-statement.md` |
| 96-110 | `SQLExecDirect` | `odbc-statement.md` |
| 111-123 | `SQLPrepare` | `odbc-statement.md` |
| 124-139 | `SQLExecute` | `odbc-statement.md` |
| 140-156 | `SQLMoreResults` | `odbc-statement.md` |
| 157-169 | `SQLFreeStmt` | `odbc-statement.md` |
| 170-182 | `SQLCloseCursor` | `odbc-statement.md` |
| 183-185 | `SQLFreeHandle(SQL_HANDLE_STMT)` | `odbc-statement.md` |
| 186-198 | Descriptors | `odbc-descriptors.md` |
| 199-211 | `SQLFetch` | `odbc-fetch.md` |
| 212-220 | `SQLFetchScroll` | `odbc-fetch.md` |
| 221-228 | `SQLExtendedFetch` | `odbc-fetch.md` |
| 229-240 | `SQLNumResultCols` | `odbc-fetch.md` |
| 241-259 | `SQLDescribeCol` | `odbc-fetch.md` |
| 260-288 | `SQLColAttribute` | `odbc-fetch.md` |
| 289-306 | `SQLRowCount` | `odbc-fetch.md` |
| 307-331 | `SQLBindCol` | `odbc-descriptors.md` |
| 332-352 | `SQLBindParameter` | `odbc-descriptors.md` |
| 353-396 | `SQLSetStmtAttr`/`SQLGetStmtAttr` | `odbc-descriptors.md` |
| 397-424 | `SQLSetConnectAttr`/`SQLGetConnectAttr` | `odbc-descriptors.md` |
| 425-432 | `SQLNumParams` | `odbc-statement.md` |
| 433-450 | `SQLDescribeParam` | `odbc-statement.md` |
| 451-491 | `SQLGetInfo` | `odbc-catalog.md` |
| 492-505 | `SQLGetFunctions` | `odbc-catalog.md` |
| 506-523 | `SQLGetTypeInfo` | `odbc-catalog.md` |
| 524-543 | `SQLTables` | `odbc-catalog.md` |
| 544-564 | `SQLColumns` | `odbc-catalog.md` |
| 565-583 | `SQLPrimaryKeys` | `odbc-catalog.md` |
| 584-599 | `SQLForeignKeys` and the other catalog functions | `odbc-catalog.md` |
| 600-632 | `SQLGetData` | `odbc-fetch.md` |
| 633-639 | `SQLEndTran` | `odbc-statement.md` |
| 640-650 | `SQLSetEnvAttr`/`SQLGetEnvAttr` | `odbc-statement.md` |
| 651-662 | Diagnostics | `odbc-diagnostics.md` |
| 663-666 | To add an entrypoint | `odbc-strings-wide.md` |

Delete `.claude/rules/odbc-behavior.md` in the same operator change. The draft
notes that ten existing drafts target the old file and must be applied before
the split or rebased onto the new files:
`sql-nullable-unknown-wire-rule.md`, `sqlbindparameter-null-indicator-rule.md`,
`sqlbindparameter-validation-rule.md`, `sql-binary-target-layout-rule.md`,
`sql-bind-parameter-character-binary-rule.md`, `sql-get-data-2x-c-ids-rule.md`,
`rules-input-conversion.md`, `rules-doc-sweep.md`,
`colattribute-numeric-buffer-length.md`, `page-size-wire-rule.md`.

#### 1.3 `.claude/rules/wire-protocol.md` paths

Before (lines 1-14):

```yaml
---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "samples/**"
  - "samples/**/*"
  - "test-harness/**"
  - "test-harness/**/*"
---
```

After:

```yaml
---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "crates/flex-odbc-server/**"
  - "crates/flex-odbc-server/**/*"
  - "samples/**"
  - "samples/**/*"
---
```

#### 1.4 New `.claude/rules/config.md` draft

The draft contains the complete file verbatim:

```markdown
---
paths:
  - "sdk/src/config.rs"
  - "sdk/src/transport.rs"
  - "sdk/src/sidecar.rs"
  - "sdk/src/launcher.rs"
  - "sdk/src/setup_engine/**"
  - "sdk/src/setup_engine/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "docs/test-specs/phase-6/**"
  - "docs/test-specs/phase-6/**/*"
  - "docs/test-specs/phase-7/**"
  - "docs/test-specs/phase-7/**/*"
---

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
```

The bullet text is CLAUDE.md lines 252-268 verbatim.

#### 1.5 CLAUDE.md pointer updates for the rule split

The coder updates `CLAUDE.md` (not the operator draft):

- Intro lines 4-6: replace "Per-function ODBC behavior is in
  `.claude/rules/odbc-behavior.md` (path-scoped; it loads when a matching file
  is read — do not Read that file separately)." with "Per-function ODBC
  behavior is in the path-scoped `.claude/rules/odbc-*.md` files (they load
  when a matching file is read — do not Read them separately)."
- Wire protocol lines 106-108: replace the path list with "path-scoped to
  `proto/`, `sdk/src/ipc/`, `sdk/src/sidecar.rs`, `crates/flex-odbc-proto/`,
  `crates/flex-odbc-server/`, and `samples/`" (drop `test-harness/`, add
  `crates/flex-odbc-server/`).
- Add a one-line pointer after the wire-protocol paragraph: "Configuration
  discovery and lifecycle: `.claude/rules/config.md` (path-scoped; do not Read
  it separately)."
- `docs/developer/ai-assisted-development.md` §8 "Path-scoped rules" (lines 458-461):
  replace `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`
  with "the path-scoped `.claude/rules/odbc-*.md`, `.claude/rules/config.md`,
  and `.claude/rules/wire-protocol.md` files".

### 2. CLAUDE.md shrink plan (target 10 KB or less)

Current `CLAUDE.md` is 22,473 bytes, 372 lines. Target: **≤ 10,240 bytes**
(10 KB). Keep the `## Auto mode context` trust and sensitivity boundaries in
`CLAUDE.md`; keep pointers so no normative content is lost. Do not edit
`DEVELOPMENT.md` (not in `touches`); move trimmed content to
`docs/developer/ai-assisted-development.md` or rely on existing `DEVELOPMENT.md` content
with a pointer.

#### 2.1 Section budget

| Section | Current lines | Approx. bytes | Action | Target bytes |
|---|---|---|---|---|
| Title, intro, What this is, Supported platform | 1-29 | 1,750 | Trim wording; keep ODBC 3.5 and platform facts | 1,500 |
| Build, lint, test | 31-75 | 2,720 | Keep PowerShell 7, `--test-threads=1`, gate command, compact tier list; point to `DEVELOPMENT.md` for the full tier table | 1,100 |
| Architecture and invariants | 77-102 | 1,570 | Keep verbatim | 1,600 |
| Wire protocol | 104-108 | 300 | Keep pointer; update paths per §1.5 | 250 |
| Specification precedence and test-first workflow | 110-135 | 1,570 | Keep reference URL, reference-decides, capture-oracle, ANSI/ODBC capture, skill pointer; move detail to `docs/developer/ai-assisted-development.md` §5 | 700 |
| Roles and role boundary | 137-153 | 1,030 | Keep 2-line summary + pointer to `docs/developer/ai-assisted-development.md` §3 and `docs/archive/roadmap.md` | 250 |
| Agent sequencing and consultation | 155-176 | 1,330 | Keep one-function order, fixture freeze, 3-round bound; move detail to `docs/archive/roadmap.md` Orchestration protocol | 450 |
| Guardrails | 178-214 | 2,230 | Keep baseline hand-edit rule, D18 exception, D2/D4, worktree pointer, merge policy with CODEOWNERS, sample follow-up split; move worktree detail to `docs/developer/queue-lanes.md` | 1,400 |
| Task queue | 216-248 | 2,000 | Move verbatim to `docs/developer/queue-lanes.md`; leave one-line pointer | 100 |
| Configuration and lifecycle | 250-268 | 1,150 | Move verbatim to `.claude/rules/config.md` draft; leave one-line pointer | 100 |
| Repository map | 270-284 | 900 | Move to `docs/developer/ai-assisted-development.md`; leave one-line pointer to `DEVELOPMENT.md` | 100 |
| Working conventions | 286-340 | 3,320 | Move verbatim to `docs/developer/ai-assisted-development.md`; leave compact 6-line summary + pointer | 600 |
| Auto mode context | 342-372 | 1,870 | Keep verbatim; update the sensitive-data bullet per §5 | 1,900 |
| **Total** | | **22,473** | | **≤ 10,050** |

The coder measures after editing and trims wording until
`(Get-Item CLAUDE.md).Length` is ≤ 10,240.

#### 2.2 Moves

- **Task queue** (lines 216-248): insert as a new `## Task queue` section in
  `docs/developer/queue-lanes.md` after the intro paragraph (after line 5, before
  `## Lane model` at line 7). Copy verbatim, except update the D18 sentence
  "One task is one function (D18) and one branch/PR" to "One task is one
  function (D18) and one branch/PR, except an intake batch of at most 5
  functions in one PR (§3)". In `CLAUDE.md`, replace the section with:
  "Task queue state, roles, and timeouts: `docs/developer/queue-lanes.md`."
- **Configuration and lifecycle** (lines 250-268): move verbatim to the
  `.claude/rules/config.md` draft (§1.4). In `CLAUDE.md`, replace with the
  pointer in §1.5.
- **Repository map** (lines 270-284): append to `docs/developer/ai-assisted-development.md`
  as `## 14. Repository map` (verbatim). In `CLAUDE.md`, replace with:
  "Repository map: `DEVELOPMENT.md` (layout) and
  `docs/developer/ai-assisted-development.md` §14 (Power BI and sample paths)."
- **Working conventions** (lines 286-340): append to
  `docs/developer/ai-assisted-development.md` as `## 15. Working conventions` (verbatim).
  In `CLAUDE.md`, keep a compact summary of the non-negotiables (PowerShell 7;
  never `Read` a file over ~300 lines whole; Rust edition 2024 and ODBC names;
  ADR 0003 placement and D16 flat tests; no mapped ODBC 2.x alloc/free exports;
  comments describe current behavior; expectations come from the reference and
  capture) and a pointer to `docs/developer/ai-assisted-development.md` §15.
- **Build, lint, test** (lines 31-75): keep the PowerShell 7 rule,
  `--test-threads=1`, the gate command, and a compact tier list (unit, ABI, SDK
  conformance, cross-implementation, C#, Java, CI-only). Point to
  `DEVELOPMENT.md` for the full tier table and build commands. Keep the
  CI-only tiers line added by `11-ci-gate-parity`.
- **Specification precedence** (lines 110-135): keep the reference URL, the
  reference-decides rule, the capture-oracle rule, the ANSI/ODBC capture rule,
  and the `.claude/skills/odbc-test-author/SKILL.md` pointer; point to
  `docs/developer/ai-assisted-development.md` §5 for the digest and consultation detail.
- **Roles / role boundary** (lines 137-153): keep a 2-line summary and point to
  `docs/developer/ai-assisted-development.md` §3 and `docs/archive/roadmap.md`.
- **Agent sequencing** (lines 155-176): keep the one-function order, fixture
  freeze, and 3-round bound; point to `docs/archive/roadmap.md` Orchestration protocol
  for the parallelism and consultation detail.
- **Guardrails** (lines 178-214): keep the baseline hand-edit rule, D18
  exception (§3), D2/D4, worktree pointer to `docs/developer/queue-lanes.md`, merge policy
  (§6), and sample follow-up split (§4). Move the detailed worktree rules to
  `docs/developer/queue-lanes.md` (already there) and keep a one-line pointer.

#### 2.3 Verification

```powershell
(Get-Item CLAUDE.md).Length   # must be <= 10240
.\scripts\check-agent-docs.ps1
```

### 3. D18 intake-batch exception

Choose **N = 5**. Rationale: the recent intake batches were #747 (7 commits)
and #749 (37 files); a cap of 5 keeps one PR reviewable while allowing a
coherent intake batch, and one commit pair plus one reviewer pass per function
keeps the fixture-first and independent-review guarantees.

#### 3.1 CLAUDE.md wording

Replace the D18 guardrail bullet (lines 184-187) with:

```markdown
- One ODBC function per branch and PR (D18), one commit pair. Intake-batch
  exception: at most 5 functions may share one PR when they are one intake
  batch; each function gets its own commit pair (fixture commit then
  implementation commit) and its own reviewer pass. The fixture commit precedes
  implementation. Shared files change once per PR (D2). A minor bug in an
  already-landed function gets its own fix PR first; a major bug is recorded in
  `docs/archive/deferred/open.md`, filed, and deferred (D4).
```

#### 3.2 `docs/archive/roadmap.md` D2 and D18

In D2 (lines 272-282), add after the first sentence: "An intake batch may
bundle at most 5 functions in one PR (D18 exception); each function keeps its
own fixture commit, implementation commit, and reviewer pass."

Replace D18 (lines 284-289) with:

```markdown
**D18 — one ODBC function per branch and PR.** Each function gets its own
branch and PR; a second function is never bundled into a function branch/PR.
Intake-batch exception: an intake batch may bundle at most 5 functions in one
PR when they are one intake batch; each function gets its own commit pair
(fixture commit then implementation commit) and its own reviewer pass. If work
on the function reveals a minor defect in an already-implemented function, land
a separate fix PR first and base the new function PR on it. A major defect is
recorded in `docs/archive/deferred/open.md`, filed as a GitHub issue in the next
approved batch (D4), and deferred rather than blocking the function.
```

#### 3.3 `docs/developer/ai-assisted-development.md`

- §8 "main is protected" (lines 427-429): replace "One function per branch and
  PR." with "One function per branch and PR; an intake batch may bundle at most
  5 functions in one PR, with one commit pair and one reviewer pass per
  function."
- §10.1 invariant 3 (line 561): replace "One task, one branch (`feat/` or
  `fix/`), one PR." with "One task, one branch (`feat/` or `fix/`), one PR; an
  intake batch may bundle at most 5 functions in one PR, with one commit pair
  and one reviewer pass per function."

#### 3.4 Intended `.github/PULL_REQUEST_TEMPLATE.md` wording

Record this in the spec for `11-repo-hygiene-checks` to apply; do not edit
`.github/` here. Replace checklist item 1 (line 7) with:

```markdown
- [ ] One ODBC function per branch and PR (D18); an intake batch may bundle at most 5 functions in one PR, with one commit pair and one reviewer pass per function.
```

### 4. Sample follow-up split rule

The coder lands the host, mock, and tests in the function PR; the Rust sample
stays in the function PR. The runner queues per-sample follow-up tasks
`sample-csharp-<fn>` and `sample-java-<fn>` that depend on the function task.

#### 4.1 CLAUDE.md

Add a new guardrail bullet after the D18 bullet:

```markdown
- Sample follow-up split: the coder lands the host, mock, and tests in the
  function PR; the Rust sample stays in the function PR. The runner queues
  per-sample follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that
  depend on the function task.
```

#### 4.2 `docs/developer/ai-assisted-development.md`

Insert after the paragraph ending "the brief wins." (line 200):

```markdown
**Sample follow-up split.** The coder lands the host, mock, and tests in the
function PR; the Rust sample stays in the function PR. The runner queues
per-sample follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that
depend on the function task, so the C# and Java samples follow without widening
the function PR.
```

#### 4.3 `docs/archive/roadmap.md`

- Definition of done item 4 (line 455): replace "Rust, C#, and Java sample
  dispatchers (all three implement protocol v1)." with "Rust sample dispatcher
  in the function PR; the runner queues per-sample follow-up tasks
  `sample-csharp-<fn>` and `sample-java-<fn>` that depend on the function task
  (all three implement protocol v1)."
- Orchestration protocol ownership paragraph (lines 731-736): add "The coder
  lands the host, mock, and tests in the function PR; the Rust sample stays in
  the function PR. The runner queues per-sample follow-up tasks
  `sample-csharp-<fn>` and `sample-java-<fn>` that depend on the function
  task."
- Coder brief sample events (lines 836-842): replace the slug list and the
  following sentence with:

```text
Slugs in order:
`sdk-implemented`, `mock-implemented`, `sample-rust`, `gate-start`,
`gate-done`; each marks completion, so the interval from the previous event is
that sub-stage's duration. The coder lands the host, mock, tests, and the Rust
sample in the function PR; the runner queues `sample-csharp-<fn>` and
`sample-java-<fn>` follow-up tasks that depend on the function task, so the
coder does not emit `sample-csharp` or `sample-java` in the function PR.
Host-local functions skip the sample event; wide forms normally skip
`mock-implemented` and the sample event. Write `gate-start` right before the D3
gate and `gate-done` when it is green. Missing events are valid. Publish
progress only through `-Checkpoint`; never print progress to stdout.
```

### 5. Baseline trust-boundary wording

#### 5.1 CLAUDE.md sensitive-data bullet

Replace lines 367-370 with:

```markdown
- **Sensitive data**: sanitized baselines in `test-data/expected/*.json` and
  scenario sources in `tools/sqlserver-baseline/Scenarios/` are committed. Raw
  captures, DSNs, connection strings, `.env`, and `SQL.LOG` files stay local
  and are never printed, committed, or uploaded. Assume nothing is declassified
  by age.
```

#### 5.2 `docs/developer/ai-assisted-development.md` §8 "Public-repository hygiene"

Replace lines 455-457 with:

```markdown
- **Public-repository hygiene.** Sanitized baselines in
  `test-data/expected/*.json` and scenario sources in
  `tools/sqlserver-baseline/Scenarios/` are committed. Raw captures, DSNs,
  connection strings, `.env`, and `SQL.LOG` files stay local; they are never
  printed, committed, or uploaded, and they are not placed in prompts.
```

### 6. Merge-policy doc fix

Rule: outside the queue, the agent that opened the PR opens it and watches its
checks; it does not merge. A human merges PRs that touch CODEOWNERS paths.
Under the task queue, the runner performs the mechanical push, PR, checks, and
merge after the architect records `stage: reviewed`; the runner still
auto-merges everything else (queued tasks not touching CODEOWNERS paths), while
a PR that touches a CODEOWNERS path waits for a human merge.

#### 6.1 CLAUDE.md

Replace lines 204-214 with:

```markdown
- The architect approves the change once the gate is green, review findings
  are resolved or explicitly deferred, and the branch is clean. Do not ask for
  a merge go-ahead. Outside the queue, the agent that opened the PR opens it
  and watches its checks; it does not merge. A human merges PRs that touch
  CODEOWNERS paths. Under the task queue, the runner performs the mechanical
  push, PR, checks, and merge after the architect records `stage: reviewed`;
  the runner still auto-merges everything else (queued tasks not touching
  CODEOWNERS paths), while a PR that touches a CODEOWNERS path waits for a
  human merge. Direct pushes to `main` stay forbidden. The exception is a
  genuine decision or question for the user (an unresolved trade-off, a
  spec/reference conflict, a change to a guarded invariant); in that case pose
  the branch/PR and continue with the next task rather than blocking.
```

#### 6.2 `docs/developer/ai-assisted-development.md` occurrences

Update every occurrence that says the agent squash-merges outside the queue or
that no model ever merges so they agree with the new policy: no model merges
its own work; outside the queue the agent that opened the PR opens it and
watches its checks; a human merges PRs that touch CODEOWNERS paths; the runner
still auto-merges everything else (queued tasks not touching CODEOWNERS paths).

- Line 70: "runner performs every push, PR, and merge, so no model ever
  delivers its own work." → "Under the task queue, the runner performs every
  push, PR, and merge, so no model ever delivers its own work. Outside the
  queue, the agent that opened the PR opens it and watches its checks; it does
  not merge. A human merges PRs that touch CODEOWNERS paths; the runner still
  auto-merges everything else (queued tasks not touching CODEOWNERS paths)."
- Line 174 (pipeline diagram): keep the queue path; add after the diagram
  paragraph: "Outside the queue, the agent that opened the PR opens it and
  watches its checks; it does not merge. A human merges PRs that touch
  CODEOWNERS paths; the runner still auto-merges everything else (queued tasks
  not touching CODEOWNERS paths)."
- Line 181: "A model never pushes, merges, or approves its own work." → "Under
  the task queue, a model never pushes, merges, or approves its own work.
  Outside the queue, the agent that opened the PR opens it and watches its
  checks; it does not merge. A human merges PRs that touch CODEOWNERS paths;
  the runner still auto-merges everything else (queued tasks not touching
  CODEOWNERS paths)."
- Line 193: "No model pushes or merges." → "Under the task queue, no model
  pushes or merges. Outside the queue, the agent that opened the PR opens it
  and watches its checks; it does not merge. A human merges PRs that touch
  CODEOWNERS paths; the runner still auto-merges everything else (queued tasks
  not touching CODEOWNERS paths)."
- Lines 195-200: after "The runner is the only **automated** actor that pushes,
  opens or merges a PR, or mutates `tasks.json`; the human operator is the
  other authority and may do any of these deliberately." add "Outside the
  queue, the agent that opened the PR opens it and watches its checks; it does
  not merge. A human merges PRs that touch CODEOWNERS paths; the runner still
  auto-merges everything else (queued tasks not touching CODEOWNERS paths)."
- Lines 430-432: replace "The model never merges its own work." with "Outside
  the queue, the agent that opened the PR opens it and watches its checks; it
  does not merge. A human merges PRs that touch CODEOWNERS paths; the runner
  still auto-merges everything else (queued tasks not touching CODEOWNERS
  paths)."
- Lines 440-441: after "The runner, in the user shell, is the only process that
  pushes, opens or merges a PR, or mutates the queue." add "Outside the queue,
  the agent that opened the PR opens it and watches its checks; it does not
  merge. A human merges PRs that touch CODEOWNERS paths; the runner still
  auto-merges everything else (queued tasks not touching CODEOWNERS paths)."
- Lines 557-558: replace invariant 1 with "Under the task queue, the runner is
  the only actor that pushes, opens or merges a PR, or mutates `tasks.json`.
  Outside the queue, the agent that opened the PR opens it and watches its
  checks; it does not merge. A human merges PRs that touch CODEOWNERS paths;
  the runner still auto-merges everything else (queued tasks not touching
  CODEOWNERS paths)."
- Lines 615-616: "keep the runner the sole queue mutator and the only
  push/PR/merge actor." → "keep the runner the sole queue mutator and the only
  push/PR/merge actor under the task queue; outside the queue the agent that
  opened the PR opens it and watches its checks and does not merge; a human
  merges PRs that touch CODEOWNERS paths; the runner still auto-merges
  everything else (queued tasks not touching CODEOWNERS paths)."
- Lines 719-721: "the runner owns push, PR, checks, and merge." → "the runner
  owns push, PR, checks, and merge under the task queue; outside the queue the
  agent that opened the PR opens it and watches its checks and does not merge;
  a human merges PRs that touch CODEOWNERS paths; the runner still auto-merges
  everything else (queued tasks not touching CODEOWNERS paths)."
- Line 726: "no self-merge" → "no self-merge under the task queue; outside the
  queue the agent that opened the PR opens it and watches its checks and does
  not merge; a human merges PRs that touch CODEOWNERS paths; the runner still
  auto-merges everything else (queued tasks not touching CODEOWNERS paths)".

Keep the queue-role statements that remain true: line 77 (`task-architect`
"never pushes or merges"), line 83 (`task-pr-watcher` "never edits, pushes, or
merges"), and the §4.1 table's runner row (qualify it as the queue path).

#### 6.3 `docs/developer/queue-lanes.md` consistency

In `## Branch and delivery` (lines 1032-1048), add after the delivery
paragraph: "The runner auto-merges everything else (queued tasks not touching
CODEOWNERS paths); a PR that touches a CODEOWNERS path waits for a human merge.
Outside the queue, the agent that opened the PR opens it and watches its checks
and does not merge; a human merges PRs that touch CODEOWNERS paths." In
`## Hotfix and tooling tasks` (lines 24-36), keep the rejected-prefix rule; an
out-of-queue PR on a rejected prefix has no owner.

### 7. Deferred log split

#### 7.1 Files and structure

- `docs/archive/deferred.md` — short index (target ≤ 4 KB). Keeps the path valid for
  existing references. Contains the title, a short explanation, the updated
  "How to record an item" format, and an index table of archive months with
  item counts and the open count.
- `docs/archive/deferred/open.md` — open items only, target **< 30,720 bytes** (30 KB).
  Compact entries, newest first by item date, then original file order.
- `docs/archive/deferred/archive/YYYY-MM.md` — full original body of every item (open
  and archived), grouped by the item's heading date (`YYYY-MM`). All 349
  original items are dated 2026-12-01 through 2026-12-18, so the split creates
  `docs/archive/deferred/archive/2026-12.md`; future items go to their month file.
  The archive is the full record; open items appear in both open.md (compact)
  and the archive (full).

#### 7.2 Stable ID scheme and `function:` tags

- ID: `DEF-<YYYY-MM-DD>-<slug>`, where `<YYYY-MM-DD>` is the item's heading
  date and `<slug>` is a lowercase kebab-case ASCII slug from the title, max 40
  characters, letters/digits/hyphens, no leading or trailing hyphen. On a
  same-date collision, append `-2`, `-3`, ... in original file order. The ID is
  assigned once and never changes; resolving an item keeps its ID. The archive
  anchor is the lowercase ID (`#def-2026-12-18-oauth-token-buffers`) and is
  dashboard-only: GitHub's heading slug includes the full heading text (title
  and status), so the written anchor does not match GitHub. The dashboard
  resolves the id-only anchor to the GitHub heading slug in memory when
  linking, and `tools/backlog-dashboard/backlog_scan.py` validates the written
  anchor (id-only form, target path exists, target file has a
  `### <ID> — ...` heading).
- `function:` tag: `- Function: <tag>`. Use the ODBC function name when the
  item's `##` section names one (`## SQLGetData (Phase 2)` → `SQLGetData`;
  `## SQLParamData / SQLPutData (Phase 3)` → `SQLParamData, SQLPutData`;
  `## Descriptor handles (Phase 1)` → `SQLGetDescField, SQLSetDescField,
  SQLGetDescRec, SQLSetDescRec, SQLCopyDesc`; `## Statement and connection
  attributes (Phase 5)` → `SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr,
  SQLGetConnectAttr`; `## Scrollable cursors (Phase 9)` → `SQLFetchScroll,
  SQLExtendedFetch`). For non-function sections use: `Secrets and auth
  hardening` and `Data-source authentication` → `security`; `Documentation and
  specifications` → `docs`; `Task queue`, `Setup engine`, `Configuration` →
  `tooling`; `Supply chain`, `CI conformance` → `ci`; `Samples`, `Driver
  Manager compatibility`, `Query baselines`, `Function baselines`, `IPC and
  concurrency`, `Statement surface`, `ODBC object model and host query
  pipeline`, `Export gate`, `Test environment cleanup`, `Fetch loop bounds`,
  `Power BI replay gaps`, `Type, binding, and capability conformance`, `Call
  lifetime` → `cross-cutting`. Multiple tags are comma-separated.

#### 7.3 Classification of the 13 non-open/non-resolved items

The original file has 350 `###` headings: 1 template heading (line 14) and 349
real items. 75 headings end ` — open` (62 exact `open` + 13 `open (...)`); 261
headings contain ` — resolved` (254 end ` — resolved` or ` — resolved (...)`;
7 continue with other text, of which line 5098 is open); 13 real items contain
neither ` — open` nor ` — resolved`. Classify:

- **Open**: `open` or `open (...)`; or a non-resolved status that records
  unfinished work or a standing deviation/limitation: `scheduled`,
  `documented deviation`, `capture deviation`, `accepted deviation`,
  `accepted`, `deferred`, `sidecar-dependent ... open`, `... resolved; ... open`,
  `captured ...; models deferred`; and line 5098 (`... — resolved for
  SQLSetDescField and SQLSetDescRec; SQLCopyDesc reuse open`), which is counted
  among the 261 ` — resolved` headings but records unfinished work.
- **Archived**: `resolved...`, `implemented`, `retired`, `superseded`.
- The template heading (line 14) is not an item; update the example in
  `docs/archive/deferred.md`.

The 13 non-matching real items:

| Line | Heading status | Class |
|---|---|---|
| 423 | `Java epic — scheduled` | open |
| 1331 | `Sidecar-authoritative OAuth2 provider configuration — implemented (3fdd0ef6)` | archived |
| 1765 | `The auth sentinel test cannot assert the mock sidecar's stderr — retired (...)` | archived |
| 2574 | `SQL_DRIVER_ODBC_VER capture is "03.52"; the host reports "03.50" — documented deviation` | open |
| 2782 | `Parameter markers are captured; bind/execute capture landed (2026-12-15) — sidecar-dependent 07002 open` | open |
| 3516 | `Output parameters and data-at-execution are not implemented — output values and data-at-execution resolved; streamed kinds open` | open |
| 4553 | `Exact numeric to a single-field interval C type is 07006 — superseded (2026-12-15 policy: HYC00)` | archived |
| 5284 | `SQLSetDescRec SubType, bookmark records, and HY021 are uncaptured — captured 2026-12-08; models deferred` | open |
| 5412 | `SQLGetDescRec rejects populated implicit ARD record 0 with 07009 — capture deviation` | open |
| 6500 | `SQLSetPos on an unpositioned forward-only cursor reports HY109 before 24000 — accepted deviation` | open |
| 7125 | `Secrets/auth hardening accepted limitations — accepted` | open |
| 7141 | `Launch executable signature pin — deferred` | open |
| 7148 | `End-to-end 30x no-resend over a real HTTPS listener — deferred` | open |

#### 7.4 Counts before and after

- Before: 349 real items = **86 open** (75 ` — open` + 10 of the 13
  non-matching items + line 5098) + **263 archived** (254 ` — resolved` end +
  6 ` — resolved ...` + 3 of the 13: lines 1331, 1765, 4553).
- After: **87 open** (86 migrated + 1 new `.gitattributes` item in §7.8) +
  **263 archived** = 350 items. The archive month file has 350 `### DEF-`
  headings; `open.md` has 87 `### DEF-` headings. No open entry is lost.

#### 7.5 `docs/archive/deferred/open.md` format and condensation rule

Header:

```markdown
# Deferred work — open items

Open items only. Full history and detail: `docs/archive/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/archive/deferred.md`.
```

Each open item is exactly four lines:

```markdown
### DEF-2026-12-18-oauth-token-buffers — OAuth token/device response buffers and Basic client-secret copies are not zeroized — open
- Function: security
- Needed: wrap response bodies in `Zeroizing`, parse without retaining secret `Value` strings, make `ConsentGrant.code` a `Secret<String>`, and zeroize header strings.
- Detail: `docs/archive/deferred/archive/2026-12.md#def-2026-12-18-oauth-token-buffers`
```

The `- Detail:` anchor in the example is the lowercase ID, not GitHub's
heading slug (the slug includes the title and status); it is dashboard-only
per §7.2.

- Heading: ID, original title (truncated to 60 characters with `…` if longer),
  and the original status (`open` or the original non-resolved status).
- `- Function:` per §7.2.
- `- Needed:` the original `Needed` text condensed to one line, truncated to
  100 characters with `…` if longer. If the item has no `Needed` line, use its
  last `Status:`/`Decision:`/`Residual:` line condensed the same way.
- `- Detail:` the archive path and lowercase-ID anchor (dashboard-only per
  §7.2; the written anchor is validated in id-only form, and the dashboard
  resolves it to the GitHub heading slug in memory when linking).
- Hard cap: `(Get-Item docs/archive/deferred/open.md).Length` < 30,720. If the file is
  over, shorten titles to 40 characters and `Needed` to 80 characters; if still
  over, drop the `Needed` line and keep the heading, `Function`, and `Detail`.
  The archive always holds the full text.

#### 7.6 Archive month files

`docs/archive/deferred/archive/2026-12.md`:

- Header: `# Deferred work archive — 2026-12` and a one-line note that this is
  the full record, grouped by item date.
- Every item keeps its full original body (`Found by`, `Observed`, `Expected`,
  `Needed`, and any `Decision`/`Status`/`Resolved` lines) verbatim, with the
  heading changed to `### DEF-<YYYY-MM-DD>-<slug> — <original title> — <original status>`
  and a `- Function: <tag>` line added after the heading.
- Order: newest first by item date, then original file order.
- The new `.gitattributes` item (§7.8) is appended in date order.

#### 7.7 `docs/archive/deferred.md` index

Replace the file with a short index (≤ 4 KB):

```markdown
# Deferred work

Open items are in `docs/archive/deferred/open.md`. Full history is in
`docs/archive/deferred/archive/YYYY-MM.md`, grouped by item date. This file is the
index and the recording instructions; existing references to `docs/archive/deferred.md`
remain valid.

## How to record an item

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates the log and is the only one who files GitHub issues, in a batch the
user approves. Add a new open item to `docs/archive/deferred/open.md` and its full
entry to the archive month file for the item's date. Use this format — a
single `###` heading per item, newest first:

~~~markdown
### DEF-<YYYY-MM-DD>-<slug> — <short title> — <open|resolved>
- Function: <ODBC function name | tooling | docs | security | ci | cross-cutting>
- Found by: <role>, while <phase / scenario / function>
- Observed: <capture or host behavior, with file/scenario references>
- Expected: <ODBC reference section, or the decision that governs it>
- Needed: <what must be decided or done, and by when / by whom>
~~~

The ID is stable and never reused. When an item is resolved, change its status
to `resolved (...)` in the archive month file and remove it from
`docs/archive/deferred/open.md`; keep the ID. The archive month file is named by the
item's date (`YYYY-MM`), not the resolution date.

Spec-vs-capture conflicts are recorded the same way. The ODBC reference decides
behavior and SQLSTATEs; a capture is the oracle only where the reference is
silent or explicitly driver-defined. A contradicting capture stays in the
baseline as a documented deviation and may be an explicit `PENDING_REPLAY`
entry, never the host expectation. Record the deviation and proceed; escalate
only when the reference is genuinely ambiguous. Never change a capture or
driver behavior to resolve an item silently.

## Index

| Month | Archive | Items |
|---|---|---|
| 2026-12 | `docs/archive/deferred/archive/2026-12.md` | 350 |

Open items: 87 in `docs/archive/deferred/open.md`.
```

#### 7.8 New operator item for `.gitattributes` normalization

Add to `docs/archive/deferred/open.md` (compact) and
`docs/archive/deferred/archive/2026-12.md` (full):

```markdown
### DEF-2026-12-18-gitattributes-normalize — Full-repo .gitattributes normalization — open
- Function: tooling
- Found by: architect, while `11-rulebook-consolidation` (Grok 07 G7-24).
- Observed: the tree has 343 CRLF files including 18 under `.claude/`;
  `.gitattributes` is scoped to `*.ps1 text eol=lf` only.
- Expected: a full-repo normalization with `.gitattributes` covering the
  tracked text files, applied by the operator because the lane cannot write
  `.claude/`.
- Needed: an operator applies full-repo line-ending normalization and the 18
  `.claude/` renormalizations; the lane cannot write `.claude/`.
```

#### 7.9 Primary reference updates

Replace `docs/archive/deferred.md` with `docs/archive/deferred/open.md` in the active
instructions and primary references:

- `CLAUDE.md`: lines 128, 187.
- `docs/developer/queue-lanes.md`: lines 92, 853-854, 1087.
- `docs/developer/ai-assisted-development.md`: lines 142, 277, 500, 683.
- `docs/archive/roadmap.md`: lines 288, 314, 470, 528, 579, 599, 617, 871, 885, and
  the ledger table rows 927-937.

`docs/archive/deferred.md` remains the index and stays valid for existing references.

#### 7.10 `docs/archive/agent-changes/task-architect-deferred-read.md` draft

Write an operator-applied draft targeting `.claude/agents/task-architect.md`
lines 15-18. Header:

```markdown
# task-architect deferred-read brief — applyable proposal

- Target: `.claude/agents/task-architect.md:15-18`
- Status: open (operator-applied).
- Contract: `docs/archive/deferred/open.md`, `docs/archive/deferred.md`, and
  `docs/claude-code-token-tuning.md` Part B item 1.
- Why: the architect brief reads `docs/archive/deferred.md` whole; search
  `docs/archive/deferred/open.md` for the function name and `PENDING_REPLAY` instead.
```

Before (verbatim lines 15-18):

```markdown
Start by reading `CLAUDE.md`, the roadmap section for the task's phase
(search the heading; do not read `docs/archive/roadmap.md` whole), the queue record,
and `docs/archive/deferred.md`. Resume at the record's `stage`; do not redo a
completed stage.
```

After:

```markdown
Start by reading `CLAUDE.md`, the roadmap section for the task's phase
(search the heading; do not read `docs/archive/roadmap.md` whole), and the queue
record. Search `docs/archive/deferred/open.md` for the task's function name and for
`PENDING_REPLAY`; read only the matching `###` items (Grep, then Read with
offset and limit). Never read `docs/archive/deferred/open.md` or
`docs/archive/deferred/archive/` whole. Resume at the record's `stage`; do not redo a
completed stage.
```

Note in the draft that the proposed `queue-proposer.md` brief
(`docs/archive/agent-changes/queue-proposer-agent.md`) also names `docs/archive/deferred.md`
and should be updated to `docs/archive/deferred/open.md` when the rename is applied.

### 8. Verification and acceptance checklist

Run from the repository root in PowerShell 7:

```powershell
(Get-Item CLAUDE.md).Length                         # <= 10240
(Get-Item docs/archive/deferred.md).Length                  # <= 4096
(Get-Item docs/archive/deferred/open.md).Length             # < 30720
(Select-String -Path docs/archive/deferred/open.md -Pattern '^### DEF-').Count   # 87
(Select-String -Path docs/archive/deferred/archive/*.md -Pattern '^### DEF-').Count  # 350
$open = Select-String -Path docs/archive/deferred/open.md -Pattern '^### (DEF-[^ ]+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }
$arch = Select-String -Path docs/archive/deferred/archive/*.md -Pattern '^### (DEF-[^ ]+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }
Compare-Object $open $arch | Where-Object SideIndicator -eq '<='   # must be empty
Select-String -Path CLAUDE.md -Pattern 'captured baselines under'   # no match
Select-String -Path CLAUDE.md -Pattern 'squash-merge once the gate and review are green, then remove'  # no match
Select-String -Path CLAUDE.md -Pattern 'squash-merge'               # no match
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'watches its checks and squash-merges'  # no match
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'squash-merges unless the PR touches a CODEOWNERS path'  # no match
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'squash-merges it once the gate and review are green'  # no match
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'does not merge'  # present
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'A human merges PRs that touch CODEOWNERS paths'  # present
Select-String -Path CLAUDE.md,docs/developer/ai-assisted-development.md -Pattern 'queued tasks not touching CODEOWNERS paths'  # present
Select-String -Path CLAUDE.md -Pattern 'samples/`, and `test-harness/`'  # no match
Select-String -Path CLAUDE.md -Pattern 'crates/flex-odbc-server/'        # present
Select-String -Path docs/archive/agent-changes/rules-split.md -Pattern 'sdk/abi-tests'  # present
Select-String -Path docs/archive/agent-changes/rules-split.md -Pattern 'crates/flex-odbc-server'  # present
Select-String -Path docs/archive/deferred.md -Pattern '^### DEF-2026'       # no match
.\scripts\check-agent-docs.ps1
.\scripts\check-docs-export-surface.ps1
.\scripts\gate.ps1 -Base origin/main
```

Acceptance checklist:

- [ ] `docs/archive/agent-changes/rules-split.md` has the six per-area files with the
      exact frontmatter and paths, the line-range partition, the
      `wire-protocol.md` before/after, the `config.md` draft, and the
      verification note.
- [ ] `docs/archive/agent-changes/task-architect-deferred-read.md` has the before/after
      anchor and the search-only instruction.
- [ ] `CLAUDE.md` is ≤ 10,240 bytes; the Task queue and Configuration sections
      are moved; the Auto mode context trust/sensitivity boundaries remain;
      the D18 exception, sample follow-up split, sensitive-data bullet, and
      merge policy are updated (outside the queue the agent opens the PR and
      watches checks and does not merge; a human merges CODEOWNERS-path PRs;
      the runner auto-merges queued tasks not touching CODEOWNERS paths);
      pointers are valid.
- [ ] `docs/developer/queue-lanes.md` has the new `## Task queue` section and the
      deferred/merge-policy updates.
- [ ] `docs/archive/roadmap.md` has the D2/D18 exception, Definition of done item 4,
      Orchestration protocol, coder brief sample events, and deferred
      references.
- [ ] `docs/developer/ai-assisted-development.md` has the D18 exception, sample follow-up
      split, sensitive-data wording, merge-policy updates (same policy as
      `CLAUDE.md`), and the moved Repository map and Working conventions
      sections.
- [ ] `docs/archive/deferred.md` is a short index; `docs/archive/deferred/open.md` has 87 open
      items and is < 30,720 bytes; `docs/archive/deferred/archive/2026-12.md` has 350
      full items; every open ID is in the archive; the new `.gitattributes`
      item is present.
- [ ] `.\scripts\check-agent-docs.ps1`, `.\scripts\check-docs-export-surface.ps1`,
      and `.\scripts\gate.ps1 -Base origin/main` pass (docs-only skip).
- [ ] No file under `.claude/`, `.github/`, `scripts/`, `test-data/`, `tools/`,
      or `DEVELOPMENT.md` is edited.

## Conflicts / pending

- `.claude/**` cannot be edited by the lane. The rule split, config rule, and
  task-architect deferred-read are operator-applied drafts under
  `docs/archive/agent-changes/`.
- Ten existing drafts target `.claude/rules/odbc-behavior.md`; the operator
  must apply them before the split or rebase them onto the new per-area files.
- `.github/PULL_REQUEST_TEMPLATE.md` wording is recorded for
  `11-repo-hygiene-checks`; `.github/` is not edited here.
- `DEVELOPMENT.md` is not in `touches`; trimmed CLAUDE.md content moves to
  `docs/developer/ai-assisted-development.md` or relies on existing `DEVELOPMENT.md`
  content with a pointer.
- The `docs/archive/deferred.md` split changes line numbers for existing references;
  the path stays valid as the index. The 716 existing references to
  `docs/archive/deferred.md` remain valid as a path, but line-number citations may
  drift; the primary references in the four docs are updated.
- `docs/archive/deferred/open.md` stays under 30 KB by compact entries; full detail is
  in `docs/archive/deferred/archive/2026-12.md`.
- `docs/developer/queue-lanes.md` and `docs/developer/ai-assisted-development.md` are scanned by
  `scripts/check-agent-docs.ps1`; the moved text must pass the script.
