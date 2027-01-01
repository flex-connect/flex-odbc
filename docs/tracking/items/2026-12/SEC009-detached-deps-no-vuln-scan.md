---
id: SEC009-detached-deps-no-vuln-scan
kind: issue
state: resolved
status_text: resolved (2026-12-30, task S9, PR #1164)
title: Detached `fuzz/Cargo.lock` and NuGet/Maven dependencies have no vulnerability/license scan
date: 2026-12-27
track: security
priority: low
effort: L
rationale: Detached `fuzz/Cargo.lock` and NuGet/Maven dependencies have no vulnerability/license scan
evidence: `Cargo.toml`, `.github/workflows/ci.yml`, `.github/dependabot.yml`
action: run `cargo deny check` against `fuzz/Cargo.toml` in CI; add `dotnet list package --vulnerable` / `mvn dependency-check`, or record the gap in `docs/deferred.md`.
source: docs/security/agreed-findings.md
plan: PT-21
updated: 2026-12-31
---

- Evidence: `Cargo.toml:15-17` (`exclude = ["fuzz"]`);
  `.github/workflows/ci.yml:211` (`cargo deny check advisories licenses sources`
  in the root workspace); `fuzz/Cargo.toml` (detached `[workspace]`);
  `.github/dependabot.yml:6-7,32-49,51-121` (version updates; the file says
  security advisories open their own PR, which is a GitHub security-update
  setting not represented in the file); `samples/csharp-sample/src/Sidecar.csproj`;
  `samples/java-sample/pom.xml`.
- Problem: the detached fuzz lock and the NuGet/Maven dependencies have no
  vulnerability or license scan; Dependabot only updates versions (the
  security-update setting is external and unverified from this checkout).
- Smallest proposed fix: run `cargo deny check` against `fuzz/Cargo.toml` in
  CI; add `dotnet list package --vulnerable` / `mvn dependency-check`, or record
  the gap in `docs/deferred.md`.
- Scope: one CI/docs PR. Status: **open**; scope disputed (see below).
- Policy: judgment call (lens gap; map 7.4 records it as a gap).
- **Decision (2026-12-27, owner).** Add `cargo deny --manifest-path
  fuzz/Cargo.toml --config deny.toml check advisories licenses sources` to the
  existing `dependency_scan` CI job (same pinned `cargo-deny 0.22.3`, no new
  tool/secret/allowlist entry). Do not add NuGet/Maven CI scans; ask the
  operator to confirm the Dependabot security-updates setting and record the
  residual gap (no license scan, no CI-enforced vulnerability scan for the
  samples) in `docs/deferred.md`.
- **Status (2026-12-27).** Decided — follow-up task pending.
- PR: #1164
- Resolved (2026-12-30, task S9): `.github/workflows/ci.yml:222-225` runs
  `cargo deny --manifest-path fuzz/Cargo.toml --config deny.toml check
  advisories licenses sources` in the `dependency_scan` job; `fuzz/Cargo.toml:5`
  declares `license = "Apache-2.0"` and `deny.toml:27-32` scopes an NCSA
  exception to `libfuzzer-sys`; the NuGet/Maven residual gap is recorded as
  `SEC048-nuget-maven-dependency-scan-gap` and the operator is asked to
  confirm the Dependabot security-updates setting.
