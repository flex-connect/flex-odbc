---
id: DEF-2026-12-30-nuget-maven-dependency-scan-gap
kind: def
state: wontfix
status_text: resolved (2026-12-31, won't-do, PR #1200)
title: NuGet and Maven sample dependencies have no CI vulnerability or license scan
date: 2026-12-30
track: security
order: 1
priority: low
effort: M
rationale: The dependency_scan job scans the root and fuzz Cargo.lock files only; the C# and Java sample NuGet/Maven dependencies rely on Dependabot version updates, and the GitHub security-updates setting is not verifiable from this checkout.
evidence: `.github/workflows/ci.yml` (`dependency_scan`), `.github/dependabot.yml:6-7,51-121`, `samples/csharp-sample/src/Sidecar.csproj`, `samples/java-sample/pom.xml`
action: Operator confirms the repository's Dependabot security-updates setting; if it is off, enable it or add `dotnet list package --vulnerable` / `mvn dependency-check` to CI. No license scan exists for the NuGet/Maven samples.
summary: NuGet and Maven sample dependencies have no CI vulnerability or license scan; Dependabot version updates cover them, and the GitHub security-updates setting needs operator confirmation.
source: docs/security/agreed-findings.md
updated: 2026-12-31
---

- Function: security
- Found by: security audit (S9), while reviewing supply-chain coverage.
- Observed: the `dependency_scan` CI job runs `cargo deny` for the root workspace and `fuzz/Cargo.toml`; the C# sample (`samples/csharp-sample/src/Sidecar.csproj`) and Java sample (`samples/java-sample/pom.xml`) NuGet/Maven dependencies have no CI vulnerability or license scan. `.github/dependabot.yml` covers `/fuzz`, NuGet, and Maven for version updates and says security advisories open their own PR, which is a GitHub security-update setting not represented in the file.
- Expected: owner decision 2026-12-27 (S9): no NuGet/Maven CI scans; confirm the Dependabot security-updates setting and record the residual gap.
- Needed: operator confirms the repository's Dependabot security-updates setting; if it is off, enable it or add `dotnet list package --vulnerable` / `mvn dependency-check` to CI. No license scan exists for the NuGet/Maven samples.
- PR: #1200
- Resolved (2026-12-31, won't-do): operator confirmed the repository's Dependabot security updates are enabled, so vulnerable NuGet and Maven sample dependencies open Dependabot pull requests. No NuGet/Maven CI vulnerability or license scan is added (owner decision 2026-12-27, S9); the residual gap is the absence of a license scan for the NuGet/Maven samples.
