---
id: DOC-2027-01-01-test-specs-refs
kind: issue
state: resolved
status_text: resolved (2027-01-01, test-specs stale path references updated, PR #1223)
title: docs/test-specs stale path references updated to the current docs layout
date: 2027-01-01
track: docs
priority: low
effort: M
rationale: docs/test-specs/ stayed frozen during the docs cleanup campaign, so its references to moved docs paths (deferred, roadmap, agent-changes, developer guides, audit ledgers, ADR grill notes) no longer resolve.
evidence: `docs/test-specs/` (250 files), `docs/archive/`, `docs/developer/`, `docs/audits/`, `docs/adr/grill-notes/`
action: Rewrite stale docs paths inside docs/test-specs/ to their current locations; keep the directory in place (frozen, referenced by rules, scripts, and Rust doc comments).
source: operator note (2027-01-01)
updated: 2027-01-01
---

- Function: docs
- Found by: operator, following the docs cleanup campaign
- Observed: `docs/test-specs/` references `docs/deferred.md`, `docs/deferred/`,
  `docs/roadmap.md`, `docs/agent-changes/`, `docs/ai-assisted-development.md`,
  `docs/queue-lanes.md`, `docs/grpc-deployment.md`,
  `docs/<domain>/agreed-findings.md`, and `docs/adr/*-grill-notes.md` at paths
  that moved during the docs cleanup.
- Expected: every moved docs path in `docs/test-specs/` points at its current
  location under `docs/archive/`, `docs/developer/`, `docs/audits/`, or
  `docs/adr/grill-notes/`.
- Needed: rewrite the stale paths in one PR with a `Fixture-Revision:` trailer;
  keep `docs/test-specs/` in place (frozen; referenced by `.claude/rules/`,
  `scripts/check-fixture-freeze.ps1`, queue scripts, and Rust doc comments).
- Resolved (2027-01-01): rewrote stale docs paths in 250 files under
  `docs/test-specs/` to the current layout; fixed the ADR 0032 reference in
  `phase-5/driver-owned-call-trace-log.md`; left historical paths with no
  current location (`docs/handoff.md`, `docs/claude-code-token-tuning.md`,
  `docs/export-surface.md`, `docs/architecture/code-map.md`, bundle-internal
  `docs/developer/dm-proxy.md`, and deleted pipe-era specs) unchanged; left the
  `phase-7/grpc-only-slice*` names and the 8 ADR 0043-superseded specs (already
  bannered) unchanged.
- PR: #1223
