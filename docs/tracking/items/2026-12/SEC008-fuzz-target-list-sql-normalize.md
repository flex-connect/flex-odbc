---
id: SEC008-fuzz-target-list-sql-normalize
kind: issue
state: resolved
status_text: resolved (2026-12-31, task S8, PR #1186)
title: Policy fuzz-target list omits `sql_normalize`
date: 2026-12-27
track: security
priority: low
effort: M
rationale: Policy fuzz-target list omits `sql_normalize`
evidence: `docs/security-review.md`, `.github/workflows/fuzz.yml`
action: add `cargo +nightly fuzz run sql_normalize` to the policy list (drift correction).
source: docs/security/agreed-findings.md
plan: PT-26
updated: 2026-12-31
---

- Evidence: `docs/security-review.md:53-56` listed `protobuf` and `config`;
  `.github/workflows/fuzz.yml:48-49` runs `protobuf` only (the `config` and
  `sql_normalize` targets need the Windows-only host crate); `fuzz/Cargo.toml`
  defines the three targets.
- Problem: the `sql_normalize` fuzz target added for SEC060 is not documented in
  the policy.
- Smallest proposed fix: add `cargo +nightly fuzz run sql_normalize` to the
  policy list (drift correction).
- Scope: one docs PR to `docs/security-review.md`. Status: **open**.
- Policy: violates "policy matches implementation" (drift). Operator-owned
  policy edit; not a code finding.
- PR: #1186
- Resolved (2026-12-31, task S8): `docs/security-review.md:53-57` lists
  `cargo +nightly fuzz run sql_normalize` alongside `protobuf` and `config`,
  matching the three targets in `fuzz/Cargo.toml:52-73`.
