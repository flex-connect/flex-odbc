---
id: WIR001-apikey-location-reserved-field
kind: issue
state: resolved
status_text: resolved (2026-12-30, task V1, PR #1119)
title: `ApiKeyAuth.location = 3` removed without `reserved 3;`
date: 2026-12-27
track: wire
priority: medium
effort: M
rationale: `ApiKeyAuth.location = 3` removed without `reserved 3;`
evidence: `proto/auth.proto`
action: Add `reserved 3;` (and optionally `reserved "location";`) to `ApiKeyAuth` in `proto/auth.proto`.
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `proto/auth.proto:95-101` (`ApiKeyAuth` has only `name = 1`,
  `value = 2`; no `reserved 3;`); `crates/flex-odbc-proto/tests/schema_compat.rs:214-228,271-287`
  (guard flags removal only against fields still in the base and rejects reuse
  only of numbers reserved in the base); commit `b9c9ec8e` removed
  `ApiKeyAuth.location = 3` and `ApiKeyLocation`.
- **Compatibility direction.** Old decoder (pre-removal) ↔ future peer that
  reuses field 3.
- **Failure mode.** A future field 3 with varint wire type would be read by an
  old decoder as `ApiKeyLocation` (silent wrong result); a length-delimited
  field 3 would be skipped as unknown. The schema guard does not catch this.
- **Problem.** A removed field number was not reserved.
- **Smallest proposed fix.** Add `reserved 3;` (and optionally
  `reserved "location";`) to `ApiKeyAuth` in `proto/auth.proto`.
- **Scope.** One reviewable PR (proto only).
- **Status.** resolved.
- PR: #1119
- Resolved (2026-12-30, task V1): `ApiKeyAuth` in `proto/auth.proto` now
  reserves field 3 and the name `"location"`, so a future field 3 cannot be
  read by an old decoder as the removed `ApiKeyLocation`. Marked V1 resolved
  in `docs/wire/agreed-findings.md`.
