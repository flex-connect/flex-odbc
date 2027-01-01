---
id: CI001-ci-docs-only-rust-read
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI1, PR #1187)
title: ci.yml docs-only classification ignores Rust-read docs
date: 2026-12-31
track: ci
priority: high
effort: M
rationale: ci.yml docs-only classification ignores Rust-read docs
evidence: `.github/workflows/ci.yml:66-92` treats every `docs/*` and `*.md` path as docs-only; `scripts/gate.ps1:98-117` lists 12 Rust-read docs plus `docs/deferred/archive/*` that force the full gate; `crates/flex-odbc-server/tests/server_sdk_router.rs:2881-3027` and `sdk/src/odbc/sql_normalize/mod.rs:923` read those docs at runtime
action: Mirror `Test-RustSurfaceDoc` in the `changes` job's `docs_only` loop, or extract the list to one shared file both read
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: A PR touching only a Rust-read doc skips Build, Unit tests, Conformance, ABI, E2E, perf, and samples in CI while the local gate runs them.
- Expected: CI docs-only classification matches `scripts/gate.ps1:98-117`.
- Needed: Mirror `Test-RustSurfaceDoc` in the `changes` job's `docs_only` loop, or extract the list to one shared file both read.
- PR: #1187
- Resolved (2026-12-31, task CI1): `changes` defines `rust_read_docs` and treats those paths and `docs/deferred/archive/*` as code; `Get-RustSurfaceDocs` in `scripts/gate.ps1` and a gate self-test assert parity with `triage.ps1` `$rustDocs`.
