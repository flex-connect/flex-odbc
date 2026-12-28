---
id: DEF-2026-12-11-local-sample-tiers-still-pre-quote-sidec
kind: def
state: resolved
status_text: resolved (2026-12-12, task `7-sample-conformance-sidecar-quoting`)
title: Local sample tiers still pre-quote `--sidecar` through native marshalling
date: 2026-12-11
track: ci
order: 158
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Found by: reviewer, while reviewing `7-sample-conformance-quoting` (Phase 7)
- Observed: `scripts/test.ps1`'s local sample tiers still pass a pre-quoted
  value through PowerShell's native `&` marshalling: the sequential
  `cargo run ... --sidecar "\"$Sidecar\""` lines and the `Invoke-ParallelJobs`
  `Start-Job` script block that forwards `$Job.Args` (which carry a pre-quoted
  sample command) to `& $Job.FilePath @arguments`. On a workspace path that
  contains spaces under Legacy `$PSNativeCommandArgumentPassing` (Windows
  PowerShell 5.1, pwsh 7.2 and earlier) the first parse can split the value —
  the failure the CI sample jobs no longer have (roadmap D21). The default
  Windows/Standard mode is already safe, and GitHub's workspace has no spaces,
  so CI is unaffected.
- Expected: the local tiers should deliver the quoted `--sidecar` value through
  both parses on any workspace path, like `scripts/sample-conformance.ps1`.
- Resolved: the construction and launch helpers moved out of
  `scripts/sample-conformance.ps1` into a shared `scripts/harness-invocation.ps1`
  dot-sourced by both scripts. The local sequential tiers call
  `Invoke-SampleHarness` and the `Invoke-ParallelJobs` `Start-Job` runner calls
  `Invoke-Process`, both of which hand one CRT-escaped command line to
  `ProcessStartInfo`, so the quoted `--sidecar` value survives any workspace path
  under every `$PSNativeCommandArgumentPassing` mode. Tier names, arguments,
  ordering, and observable output are unchanged; no driver, wire, sample, or
  baseline change.
