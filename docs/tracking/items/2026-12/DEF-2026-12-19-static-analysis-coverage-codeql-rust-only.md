---
id: DEF-2026-12-19-static-analysis-coverage-codeql-rust-only
kind: def
state: resolved
status_text: resolved (2026-12-22, codeql-scorecard-hygiene)
title: Static analysis coverage: CodeQL analyzes Rust only
date: 2026-12-19
track: ci
order: 40
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: ci
- Task: codeql-scorecard-hygiene
- Found by: architecture review (2026-12-10 memo), filed as issue #519.
- Observed: `.github/workflows/codeql.yml` runs CodeQL with `languages: rust`
  and `build-mode: none` on pull requests, pushes to `main`, a weekly schedule,
  and manual dispatch; its SARIF goes to code scanning. C#
  (`samples/csharp-sample/`, `tools/sqlserver-baseline/`), Java
  (`samples/java-sample/`), and `.github/workflows/` are not analyzed. GitHub
  Code Quality is off; the code scanning workflow runs the default CodeQL
  security suite with no quality query pack. `scorecard.yml` scores repository
  and supply-chain practices, not source code.
- Expected: decision deferred. The host DLL is Rust and covered for security;
  the C#/Java code is sample and tooling code, not the shipped driver. The
  lowest-risk incremental step, if one is wanted, is to add `actions` to the
  CodeQL matrix (buildless, covers the workflow files). Add C#/Java security
  analysis only if the samples become shipped artifacts or a sample sidecar is
  promoted beyond a sample. Do not enable Code Quality just for the samples: it
  does not cover Rust and adds a product and a bill.
- Needed: decide whether to add `csharp`/`java-kotlin`/`actions` to the CodeQL
  matrix, enable GitHub Code Quality, or accept the gap; revisit when the
  samples ship in a release, a C#/Java sidecar becomes a supported
  implementation, a C#/Java security issue appears, or CI has budget for a
  compiled-language CodeQL build. Tracked in issue #519.
- Resolved: task `codeql-scorecard-hygiene` added the `actions` CodeQL job
  (`analyze-actions` / `Analyze Actions`) and documented the C#/Java and
  GitHub Code Quality decision in `docs/developer/static-analysis.md`.
