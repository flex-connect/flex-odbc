---
id: WFL043-doc-consistency-rust-tests
kind: issue
state: resolved
status_text: resolved (2026-12-31, task W43, PR #1206)
title: doc-consistency assertions live in the Rust test tier and read agent/developer markdown as test data
date: 2026-12-31
track: workflow
priority: medium
effort: M
rationale: Rust unit and integration tests read AGENTS.md, CONTRIBUTING.md, ADRs, developer guides, and the deferred ledger as test data and assert their text, so CI must classify those docs as Rust-surface (rust_read_docs) and a doc-only edit runs the full Rust tier; ADR implementation status is not traced to code (ADR 0013 is implemented without a code reference, many Proposed ADRs have code, and only a few ADR text facts are checked).
evidence: `sdk/src/odbc/sql_normalize/mod.rs:891-928`, `crates/flex-odbc-server/tests/server_sdk_router.rs:2880-3032`, `test-harness/tests/crate_surface.rs:2108-2153`, `test-harness/tests/ffi_statement_split.rs:1260`, `test-harness/tests/gitattributes_normalize.rs:37,232-260`, `test-harness/tests/module_boundaries.rs:1600`, `test-harness/tests/server_operation_enum.rs:1221-1276`, `test-harness/tests/dp9_connect_odbc_error.rs:990`, `test-harness/tests/stmt_fetch_domain.rs:23`, `tools/perf/tests/release_baselines.rs:275-299`, `.github/workflows/ci.yml` `rust_read_docs`, `scripts/gate.ps1` `Get-RustSurfaceDocs`, `scripts/queue-runner/triage.ps1` `$rustDocs`
action: move the doc-consistency assertions from the Rust tests into the docs checks (`scripts/check-*.ps1`) so the real docs stay the single source of truth without coupling the Rust tier to markdown; shrink `rust_read_docs`/`Get-RustSurfaceDocs`/`$rustDocs` to docs Rust code genuinely needs; add `docs/design-patterns/agreed-findings.md` and `docs/adr/0016-performance-benchmarking.md` to the three lists until those assertions move; add an ADR status/implementation trace check or record implementation status per ADR.
source: operator note (2026-12-31)
updated: 2027-01-01
---

- Function: workflow
- Found by: operator note (2026-12-31), CI1 review.
- Observed: Rust tests read agent/developer markdown as test data and assert
  its text. CI's `changes` job must therefore treat those docs as Rust-surface
  (`rust_read_docs`), so a doc-only edit runs the full Rust tier. Two doc paths
  read by Rust tests are missing from the three lists:
  `docs/design-patterns/agreed-findings.md`
  (`test-harness/tests/dp9_connect_odbc_error.rs:990`,
  `test-harness/tests/stmt_fetch_domain.rs:23`) and
  `docs/adr/0016-performance-benchmarking.md`
  (`tools/perf/tests/release_baselines.rs:275-299`); a doc-only edit to either
  skips the Rust tier while those tests read it. ADR
  implementation status is not traced: ADR 0013 is implemented without a code
  reference, many Proposed ADRs have code, and the tests check only a few ADR
  text facts.
- Expected: doc-consistency checks run in the docs checks, not the Rust test
  tier; the real docs remain the single source of truth; `rust_read_docs` and
  `Get-RustSurfaceDocs` shrink to docs Rust code genuinely needs; ADR
  implementation status is traceable.
- Needed: move the assertions from `sdk/src/odbc/sql_normalize/mod.rs`,
  `crates/flex-odbc-server/tests/server_sdk_router.rs`, and
  `test-harness/tests/{crate_surface,ffi_statement_split,gitattributes_normalize,module_boundaries,server_operation_enum}.rs`
  into `scripts/check-*.ps1`; update `rust_read_docs` in `ci.yml`,
  `Get-RustSurfaceDocs` in `gate.ps1`, and `$rustDocs` in `triage.ps1`; add
  `docs/design-patterns/agreed-findings.md` and
  `docs/adr/0016-performance-benchmarking.md` to the three lists until those
  assertions move; add an ADR status/implementation trace check.
- PR: #1206
- Resolved (2026-12-31, task W43): the doc assertions moved to `scripts/check-doc-consistency.ps1` and `scripts/check-adr-status.ps1`, wired into the gate docs checks and CI; the Rust tests no longer read docs, the three Rust-read lists are empty, and every ADR carries an `Implementation` header traced to code.
