# Architecture audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b` (`origin/main`)
Skill: `.claude/skills/architecture-audit/SKILL.md`
Tracked ledger (read only): `docs/architecture/agreed-findings.md`

## Scope and method

The skill has three stages: cartographer, evaluator, then reconciliation. Claude Code subagents could not be spawned here, so those stages ran in this session, in order.

1. Cartographer map: host layers, module edges, and the alloc-to-free flow.
2. Evaluator cold read of layering, module cycles, guards, and lifetime edges, then a check against the map.
3. Reconciliation against the ledger. Open IDs were re-read in code. Fixed IDs were not all re-opened.

No code and no tracked ledger were edited.

Limits: this host is Linux. The driver is Windows-only, so no build or ABI run was done. Claims below are marked verified (read) or inferred.

## Findings

No Critical finding.

### High

#### AR-H1 — statement lifecycle still has side state outside the state enum

- Severity: High (tracked as high design debt; the original "flag soup" claim is only partly true now)
- Tracking: ALREADY TRACKED `G8-7`. Update: `StmtState` now exists.
- Evidence (verified): `sdk/src/odbc/handles/statement.rs:632-659` defines `Allocated`, `Prepared`, `Executed`, `Executing`, `Preparing`, and `NeedData`. Side flags still sit beside it: `diag_row_count` (`:926`), `bulk_position_undefined` (`:933`), `closed_after_execute` (`:936`), `streamed` (`:930`), `async_op` (`:938`).
- Impact: a second thread can still see a mix of enum state and side flags. The tracking item `docs/tracking/items/2026-12/G8-7.md` still describes the old nine-field shape.
- Fix: fold the side flags into the state enum, or document which flags are allowed beside each state. Refresh the G8-7 evidence.
- Effort: L

### Medium

#### AR-M1 — `sidecar` and `odbc` still depend on each other

- Severity: Medium
- Tracking: ALREADY TRACKED as the residual of `DP4` (`docs/design-patterns/agreed-findings.md:198-199`). Not a new architecture ID.
- Evidence (verified): `sdk/src/sidecar.rs:106` calls `crate::odbc::functions::id` in `FunctionBitmap::from_names`. `sdk/src/odbc/handles/env.rs:32-35` imports `crate::sidecar`.
- Impact: the transport layer still needs the ODBC domain to name functions. A change in `odbc` can break sidecar compile and the reverse.
- Fix: move the function-id table to a neutral module, as DP4 already asks.
- Effort: M

#### AR-M2 — core flows still need the ABI plus gRPC to test

- Severity: Medium
- Tracking: ALREADY TRACKED `G8-30`
- Evidence (verified): `test-harness/Cargo.toml:27-31` still depends on `flex-odbc`, `flex-odbc-rust-sample`, `flex-odbc-server`, and `flex-odbc-test-support`. Fetch domain logic now lives in `sdk/src/odbc/stmt/fetch.rs`, but exec, set-pos, and bulk remain under `sdk/src/odbc/ffi/statement/` (see DP8).
- Impact: a unit test of those paths still needs the DLL boundary or a fake sidecar wired through handles.
- Fix: finish moving exec, set-pos, and bulk into `odbc::stmt` with typed results.
- Effort: L

#### AR-M3 — `connect` and `setup_glue` still form an internal cycle

- Severity: Medium
- Tracking: ALREADY TRACKED as the residual of `DP4`
- Evidence (verified): `sdk/src/odbc/connect.rs:44-48` imports `setup_glue`. `setup_glue` is an `odbc` submodule (`sdk/src/odbc/mod.rs:35`). This is an internal cycle, not a crate cycle.
- Impact: connect and setup glue cannot be read or tested as separate units.
- Fix: give connect a small trait or move the shared helpers to a neutral module.
- Effort: M

### Low

#### AR-L1 — export-count guard still misses "exported symbols"

- Severity: Low
- Tracking: ALREADY TRACKED `F27`
- Evidence (verified): `scripts/check-docs-export-surface.ps1:89` matches `exports|entrypoints`, not `exported symbols`. `$CountFiles` at `:480-486` still omits `.claude/rules/`. `docs/developer/conformance-matrix.md:134` still says `95 exported symbols`. The export list has 96 symbols and 31 wide forms (counted). `.claude/rules/odbc-info.md:86-87` still says 93 symbols and 30 wide forms. `.claude/rules/odbc-strings-wide.md:44` still says thirty wide entrypoints.
- Impact: the docs gate can stay green while the counts drift.
- Fix: extend the pattern, scan `.claude/rules/`, and correct the counts.
- Effort: S

#### AR-L2 — wire rule still omits `date` and `time` value kinds

- Severity: Low
- Tracking: ALREADY TRACKED `F28` (residual of `G1-X2`)
- Evidence (verified): `.claude/rules/wire-protocol.md:100-101` lists integer, decimal, double, bit, text, timestamp, or binary. `proto/row.proto:31-32` also defines `date` and `time`.
- Impact: a new decoder can treat date and time as unknown.
- Fix: add `date` and `time` to the rule. This is an operator edit under `.claude/`.
- Effort: S

#### AR-L3 — wire rule names the wrong home for `PAGE_SIZE`

- Severity: Low
- Tracking: NEW
- Evidence (verified): `.claude/rules/wire-protocol.md:110` says `PAGE_SIZE` 500 is in `sdk/src/odbc/mod.rs`. The constant is `sdk/src/odbc_types.rs:335`. `sdk/src/odbc/mod.rs:42` re-exports `odbc_types`.
- Impact: a reader looking in `odbc/mod.rs` will not find the constant.
- Fix: point the rule at `sdk/src/odbc_types.rs`.
- Effort: S

#### AR-L4 — launcher and sidecar import each other

- Severity: Low
- Tracking: NEW
- Evidence (verified): `sdk/src/launcher.rs:30` imports `crate::sidecar::Sidecar`. `sdk/src/sidecar.rs:1075` calls `crate::launcher::acquire`.
- Impact: launch and session code cannot move apart. This cycle is outside the F30 seven-module check.
- Fix: have the launcher return a trait object and keep `Sidecar` construction on one side.
- Effort: M

#### AR-L5 — config and transport import each other

- Severity: Low
- Tracking: NEW
- Evidence (verified): `sdk/src/config.rs:29` imports `crate::transport::TransportEndpoint`. `sdk/src/transport.rs:313` takes `crate::config::GrpcAuthKeys`.
- Impact: config parsing and transport setup are tied together.
- Fix: move the shared endpoint and auth-key types to a neutral module.
- Effort: M

## Prior findings re-check

| ID | Ledger status | This run |
|---|---|---|
| F27 | open | still open, verified |
| F28 | open | still open, verified |
| F29–F34 except F27/F28 | fixed in ledger | not fully re-read; F30's seven-module claim was not re-run as a test |
| G8-7 | open design debt | update: state enum exists; side flags remain |
| G8-30 | open design debt | still open, verified |
| G1-X2 | residual is F28 | still open via F28 |

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 1 |
| Medium | 0 | 3 | 0 |
| Low | 3 | 2 | 0 |

Low findings listed: 5. None cut.
