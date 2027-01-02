---
id: DOC225-docs-cleanup-readmes
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1243)
title: READMEs are lengthy, duplicated, and carry stale facts
date: 2027-01-02
track: docs
priority: medium
effort: L
rationale: READMEs repeat canonical developer docs and state stale counts, flags, and paths, so readers get crowded and wrong guidance.
evidence: `docs/tracking/README.md`, `test-harness/README.md`, `tools/client-simulator/README.md`, `tools/sqlserver-baseline/README.md`, `samples/*/README.md`
action: Trim each README to its own content, link canonical docs, fix stale facts, and keep frozen paths untouched.
source: operator note (2027-01-02)
updated: 2027-01-02
---

- Function: docs
- Found by: operator, reviewing docs length and accuracy
- Observed: READMEs under `docs/`, `samples/`, `test-harness/`, and `tools/`
  repeat canonical developer docs and carry stale counts, flags, paths, and
  claims (for example `test-harness/README.md` 494 lines,
  `tools/client-simulator/README.md` 413 lines, `samples/rust-sample/README.md`
  221 lines).
- Expected: each README covers only its own tool or sample, links canonical
  docs for shared detail, and states current facts.
- Needed: trim and correct the READMEs; move SQL Server baseline detail to
  `tools/sqlserver-baseline/README.md`; update the `grpc-deployment.md`
  server-side CLI synopsis; leave `docs/test-specs/**` untouched.
- PR: #1243
- Resolved (2027-01-02, PR #1243): READMEs trimmed and corrected; shared detail
  linked to canonical developer docs; `grpc-deployment.md` synopsis updated;
  `docs/README.md` Folders deduplicated.
