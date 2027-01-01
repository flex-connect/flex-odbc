---
id: CI007-ci-cargo-cache-duplication
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI6, PR #1188)
title: Cargo cache restore duplicated 7x; Install Rust 10x
date: 2026-12-31
track: ci
priority: low
effort: M
rationale: Cargo cache restore duplicated 7x; Install Rust 10x
evidence: Cargo dependency cache restore at `.github/workflows/ci.yml:371-379, 599-607, 879-887, 938-946, 1048-1056, 1170-1178, 1294-1302`; debug target cache restore in six jobs; `Install Rust` in ten jobs (`:223, 253, 365, 440, 594, 874, 933, 1043, 1165, 1288`)
action: Extract `.github/actions/cargo-cache` and `.github/actions/install-rust` composite actions
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: A cache key or path change must be edited in seven places.
- Expected: One composite action per repeated block.
- Needed: Extract `.github/actions/cargo-cache` and `.github/actions/install-rust` composite actions.
- Task: CI6
- PR: #1188
- Resolved (2026-12-31, task CI6): extracted `.github/actions/install-rust` and `.github/actions/cargo-cache` composite actions; `ci.yml` uses them in all 10/8 jobs; gate self-tests `ci-install-rust-action` and `ci-cargo-cache-action`.
