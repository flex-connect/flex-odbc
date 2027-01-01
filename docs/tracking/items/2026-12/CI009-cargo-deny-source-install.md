---
id: CI009-cargo-deny-source-install
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI6, PR #1188)
title: cargo-deny installed from source every run, no cache
date: 2026-12-31
track: ci
priority: low
effort: S
rationale: cargo-deny installed from source every run, no cache
evidence: `.github/workflows/ci.yml:230-231` runs `cargo install cargo-deny --locked --version 0.22.3` with no cache; Dependency scan takes 111-144 s
action: Cache the installed binary keyed by version, or use a prebuilt release download
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: Every run recompiles cargo-deny.
- Expected: Dependency scan restores a cached cargo-deny binary.
- Needed: Cache the installed binary keyed by version, or use a prebuilt release download.
- Task: CI6
- PR: #1188
- Resolved (2026-12-31, task CI6): `dependency_scan` caches `~/.cargo/bin/cargo-deny` keyed by `0.22.3` and skips the install on a cache hit; gate self-test `ci-cargo-deny-cache`.
