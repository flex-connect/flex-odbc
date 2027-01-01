# Static analysis coverage

This document records the repository's static-analysis coverage decision:
which CodeQL languages run, what is intentionally out of scope, and how the
OpenSSF Scorecard checks relate to it. See `DEVELOPMENT.md` for the workflow
inventory, `BUILD.md` for build prerequisites, and `docs/developer/security-review.md`
for the reviewer checklist.

## CodeQL coverage

CodeQL analyzes two targets, each in its own job in
`.github/workflows/codeql.yml`:

- **Rust** — the `analyze` job (`Analyze Rust`) analyzes the Rust workspace
  buildlessly with `build-mode: none`: CodeQL does not autobuild Rust, and
  rust-analyzer extraction needs no cargo build.
- **GitHub Actions workflows** — the `analyze-actions` job (`Analyze Actions`)
  analyzes `.github/workflows/` buildlessly with `languages: actions` and no
  `build-mode` input.

Both jobs run on pull requests and pushes to `main` outside `paths-ignore`,
weekly, and on manual dispatch, and upload SARIF to code scanning. Neither is
a required check, so skipping a documentation-only change never blocks a
merge. `.github/workflows/**` is not in `paths-ignore`, so a workflow change
triggers both jobs.

The Rust job is scoped by `.github/codeql/codeql-config.yml` to shipped and
core code. The developer bundle ships `test-harness/src` as
`flex-odbc-test-harness.exe` and `flex-odbc-mock-sidecar.exe`, and
`tools/dm-proxy` as `flex_odbc_dm_proxy.dll`, so both stay in scope. Excluded
are test-only code that is not shipped (`sdk/abi-tests/**`,
`crates/flex-odbc-test-support/**`, `test-harness/tests/**`, `**/tests/**`,
`**/tests.rs`, `fuzz/**`), non-shipped developer tools
(`tools/client-simulator/**`, `tools/perf/**`, `tools/sqlserver-baseline/**`),
and `samples/**` (reference source, consistent with the C#/Java sample
exclusion). The workflow's `paths-ignore` lists mirror that scope, so a change
that touches only excluded paths does not start the workflow. Keep the two
lists in sync.

Test-only code that runs locally and in CI is skipped because it is not part
of a shipped artifact and often contains intentional test patterns (test
certificates, fixture credentials, disabled verification) that CodeQL reports
as noise. It is still compiled, linted, and tested in CI, and code review
covers it. Revisit if a test crate ships or a test-only security issue
appears.

## C# and Java intentionally out of scope

C# (`samples/csharp-sample/`, `tools/sqlserver-baseline/`) and Java
(`samples/java-sample/`) are sample and baseline-tooling code, not the shipped
driver, so they are intentionally not analyzed. Revisit this decision when a
sample ships as a supported implementation, when a C# or Java security issue
appears, or when CI has budget for a compiled-language CodeQL build.

## GitHub Code Quality intentionally off

GitHub Code Quality stays off: it does not cover Rust and adds a product and a
bill. The code scanning workflow runs the default CodeQL security suite with
no quality query pack.

## Scorecard scope

The `Scorecard` workflow (`.github/workflows/scorecard.yml`) scores repository
and supply-chain practices, not source code. It runs on pushes to `main`,
weekly, on branch-protection changes, and on manual dispatch, uploads its
SARIF to code scanning, and publishes the score to the public OpenSSF API
backing the README badge.

## Scorecard checks

- **Security-Policy check.** `SECURITY.md` at the repository root contains
  linked URLs (the private advisory submission form
  `https://github.com/flex-connect/flex-odbc/security/advisories/new` and the
  published advisories list
  `https://github.com/flex-connect/flex-odbc/security/advisories`), and the
  README links `SECURITY.md`, so the repository Security > Policy page reads it
  automatically. The Scorecard `SecurityPolicyID` check passes on the next run
  (the linked URLs landed in #447).
- **CII-Best-Practices check.** The README links the OpenSSF Best Practices
  badge for project 18024 (`https://www.bestpractices.dev/projects/18024`)
  since #450; completing the bestpractices.dev self-assessment is external
  maintainer work.
