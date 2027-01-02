# Security review checklist

Use this checklist when a change touches the FFI boundary, authentication,
TLS, token handling, diagnostics, or any parser that consumes data from the
application, the registry, or the sidecar. It is the reviewer companion to
`docs/tracking/items/`; the automated checks below do not replace the reading.

## Reviewer checklist

1. **No secrets in logs, SQLSTATE text, or error strings.** A token, password,
   private key, or authorization header must not reach stderr, a diagnostic
   record, a SQLSTATE message, a `Debug` implementation, or a sidecar request
   that does not need it. Test with a sentinel value.
2. **Zeroize on token paths.** Access and refresh tokens, bearer metadata, and
   PEM key material live in `Secret`/`Zeroize` types and are wiped when their
   owner drops. Do not copy a token into a `String` that outlives the request
   or into a log line.
3. **TLS verification is never disabled.** The release client uses the Windows
   system store; hostname verification and the TLS floor are always on. A
   test-only trust-root seam is feature-gated (`test-trust-roots`) and must not
   exist in the release DLL or its export table.
4. **Validate lengths before allocating or reading.** Check a C length and a
   null pointer before constructing a slice or a `Vec`, and bound the size
   (`MAX_MESSAGE_SIZE`, `MAX_ROOT_BUNDLE`, `MAX_SCHEMA_BYTES`, and each
   entrypoint's own limit). Do not trust a `BufferLength`, a `TextLength`, or a
   protobuf length prefix.
5. **Treat registry and configuration values as untrusted.** The driver key,
   `ODBCINST.INI` values, the DSN/connection string, the setup schema, and the
   transport endpoint are input: validate before use, never interpolate them
   into a command line or a log, and keep the existing fail-closed behavior
   (`IM002`/`IM001` for unusable configuration).

## Automated checks

```powershell
cargo install cargo-deny --locked --version 0.22.3   # once per machine
cargo deny check                                      # advisories, licenses, sources, bans
cargo deny --manifest-path fuzz/Cargo.toml --config deny.toml check advisories licenses sources  # detached fuzz workspace
.\scripts\gate.ps1 -Security                           # the handoff gate plus cargo deny
```

`deny.toml` is an allow list: only the licenses already present in the tree are
accepted, so GPL/AGPL and any new copyleft license fail the check. A yanked or
vulnerable crate is updated, never ignored; an unavoidable advisory is recorded
in `docs/tracking/items/` and ignored explicitly.

CI runs the same scans in the `Dependency scan` job on every pull request and
push that changes more than documentation, and weekly on a schedule: the root
workspace and the detached `fuzz/Cargo.toml` workspace. `gate.ps1 -Security`
runs the root scan only; run the fuzz command above to match CI locally. The
fuzz targets run on a weekly/manual schedule, not on a pull request:

```powershell
cargo +nightly fuzz run protobuf       # version-1 envelope decode, both directions
cargo +nightly fuzz run config         # ODBCINST-free config parsers
cargo +nightly fuzz run sql_normalize  # SQL normalizer: arbitrary UTF-16 units, no panic or stack overflow
```

Dependabot security updates are enabled for the repository (operator-confirmed
2026-12-31), so vulnerable NuGet and Maven sample dependencies open Dependabot
pull requests. There is no CI vulnerability or license scan for the NuGet and
Maven samples (owner decision 2026-12-27); the residual no-license-scan gap is
accepted.

The CodeQL workflow analyzes Rust (`build-mode: none`) and GitHub Actions
workflows (buildless) on pull requests and pushes to `main` that change more
than documentation, and weekly; see Static analysis coverage below.

PR delivery auto-dismisses test-only `rust/cleartext-logging` and
`rust/hard-coded-cryptographic-value` alerts under the standing operator
approval of 2026-12-12, plus the 2026-12-13 perf-tool false positive
(`rust/cleartext-logging` at `tools/perf/src/lib.rs`, reason `false positive`)
(see `docs/developer/queue-lanes.md`). Every other rule and every shipped-code location
still requires human triage: the classifier refuses the whole set when any
alert is another rule, outside `test-harness/tests/` or
`sdk/abi-tests/tests/`, not inside an enclosing `#[cfg(test)]` module, or not
attributable to the PR. A test is never weakened to silence the scanner.

| Rule | Path / scope | Why it is ignored | Approval |
|---|---|---|---|
| `rust/cleartext-logging` | `test-harness/tests/**`, `sdk/abi-tests/tests/**`, or `sdk/**` inside `#[cfg(test)]` | provably test-only | 2026-12-12 |
| `rust/hard-coded-cryptographic-value` | same test-only locations | provably test-only | 2026-12-12 |
| `rust/cleartext-logging` | exactly `tools/perf/src/lib.rs` | perf tool `serve()` error message, not a credential (for example alert #103) | 2026-12-13 |

Any other rule or location is not covered. The per-alert audit trail is the
`codeql-dismissed` progress event (alert number, rule, `path:line`) plus the
GitHub dismissal comment naming the standing approval; this table is the policy.

### Documented deviations

Two dismissed alerts predate the 2026-12-12 test-only approval and sit outside
the table above. They are recorded as documented deviations, not as approved
classes; the table and the classifier are unchanged (owner decision
2026-12-27; recorded 2026-12-31, task SEC001). Alert #6
(`rust/cleartext-logging`, `sdk/src/odbc/auth.rs:1620`, dismissed 2026-12-11)
was a test-only `panic!` inside `#[cfg(test)]`, now at
`sdk/src/odbc/auth/infer.rs:491`; alert #26 (`rust/cleartext-logging`,
`test-harness/src/bin/mock_sidecar.rs:8273`, dismissed 2026-12-11) was a
test-only assertion inside `#[cfg(test)]`, and the file was split into
`mock_sidecar/mod.rs` and `handlers/`. Both classify `ambiguous` in
`scripts/queue-runner/delivery.ps1`; the dismissal metadata and full evidence
are in `docs/audits/security/agreed-findings.md` (SEC001).

## Static analysis coverage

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

C# (`samples/csharp-sample/`, `tools/sqlserver-baseline/`) and Java
(`samples/java-sample/`) are sample and baseline-tooling code, not the shipped
driver, so they are intentionally not analyzed. Revisit this decision when a
sample ships as a supported implementation, when a C# or Java security issue
appears, or when CI has budget for a compiled-language CodeQL build.

GitHub Code Quality stays off: it does not cover Rust and adds a product and a
bill. The code scanning workflow runs the default CodeQL security suite with
no quality query pack.

The `Scorecard` workflow (`.github/workflows/scorecard.yml`) scores repository
and supply-chain practices, not source code. It runs on pushes to `main`,
weekly, on branch-protection changes, and on manual dispatch, uploads its
SARIF to code scanning, and publishes the score to the public OpenSSF API
backing the README badge.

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

## Dependency update policy

Dependabot minor and patch updates auto-merge after required checks with no
human review. This is the owner decision of 2026-12-31, keeping the policy
adopted 2026-12-10 (PR #392): `.github/dependabot.yml` ignores major bumps for
Cargo, NuGet, and Maven, so those Dependabot pull requests are minor or patch
updates; GitHub Actions majors stay enabled (`.github/dependabot.yml:7-8,123-137`)
and auto-merge too. `.github/workflows/dependabot-auto-merge.yml` enables
auto-merge for every Dependabot pull request; the squash merge still waits for
the required checks.
Actions are pinned by SHA and `cargo deny` runs on every pull request that
changes more than documentation, which lowers the risk. The owner accepted the
residual risk that a compromised or malicious minor/patch release can land
without review rather than require human review or narrow auto-merge to
patch-only or a trusted allowlist. No workflow change.
