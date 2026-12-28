---
id: DEF-2026-12-10-rust-codeql-workflow-is-manual-only-and
kind: def
state: resolved
status_text: resolved (2026-12-10, PR #404)
title: Rust CodeQL workflow is manual-only and unverified
date: 2026-12-10
track: tooling
order: 167
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: task-coder, while implementing `7-security-scanning-ci` (Phase 7)
- Observed: `.github/workflows/codeql.yml` analyzes Rust on `windows-latest` with
  `github/codeql-action` autobuild, but it was added without a workflow run.
  The queue cannot push a branch or dispatch Actions, and the agent environment
  had no network access to the GitHub CodeQL documentation to confirm that
  Rust autobuild supports this Windows-only `cdylib`/C-ABI workspace.
- Expected: CodeQL analyzes the host crate without breaking a required check.
  The workflow is deliberately `workflow_dispatch` only, so it can never gate a
  pull request or leave a red scheduled run; a dispatch that cannot build the
  workspace stays an Actions-history failure until it is fixed or removed.
- Needed: dispatch the workflow from a session that can push/publish, read the
  autobuild log, and either fix the build command or remove the workflow. Do
  this before treating CodeQL as coverage. No driver, wire, or baseline change.
- Resolved (2026-12-10, PR #404): Rust supports only `build-mode: none`, so the
  workflow analyzes buildlessly and no longer autobuilds. It runs on pull
  requests, pushes to `main`, and weekly; the PR's own CodeQL check proved the
  analysis succeeds on `windows-latest`. It stays out of the required checks.
