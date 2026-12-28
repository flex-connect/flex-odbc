---
id: DEF-2026-12-06-sample-job-conformance-quoting-is-not-wo
kind: def
state: resolved
status_text: resolved (2026-12-11, task `7-sample-conformance-quoting`)
title: Sample-job conformance quoting is not workspace-space-safe
date: 2026-12-06
track: ci
order: 309
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: reviewer, while restructuring the sample conformance CI jobs
- Observed: `.github/workflows/ci.yml` pre-quoted each `--sidecar` command and
  passed it through `Start-Process -ArgumentList`, which joins arguments with
  spaces and does not escape them. The inner quotes were consumed by the
  harness's first argv parse, so each mode received the intended single
  `--sidecar` value only while `github.workspace` had no spaces (as on
  GitHub's `D:\a\<repo>\<repo>` runners). The sample jobs later moved to the
  `sample-conformance` composite action and `scripts/sample-conformance.ps1`,
  which used `& $harness`; the default-mode first parse was already safe, and
  the remaining latent defect was the Legacy mode (Windows PowerShell 5.1,
  pwsh 7.2 and earlier).
- Expected: the harness `--sidecar` value should survive both parses for any
  workspace path; backslash-escape the inner quotes or pass one pre-built
  argument string.
- Resolved: `scripts/sample-conformance.ps1` builds the value once and launches
  the harness through `ProcessStartInfo` with a CRT-escaped argument string,
  bypassing PowerShell's native `&` marshalling, so the value survives both
  parses under Legacy, Standard, and Windows modes. Its `-SelfTest` stages the
  mock under a path with spaces and `scripts/test.ps1` runs it in the D3 gate;
  roadmap D21 records the rule. Spec:
  `docs/test-specs/phase-7/sample-conformance-quoting.md`.
