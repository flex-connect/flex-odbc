# Backlog audit

Cumulative verdicts for the deferred log and backlog grooming. Run with
`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button); the
format and rules are in `.claude/skills/backlog-audit/SKILL.md`.

- Date: 2026-12-24
- Base: `origin/main` at `e6bbb33e` (worktree `docs/backlog-wont-do-closeout`; verdicts first written at `8964e0f3`)
- Inputs: `.local/queue/backlog-scan.json` (scan of `8964e0f3`), `docs/deferred/open.md`, `docs/deferred/archive/2026-12.md`, `docs/roadmap.md`, `.local/queue/tasks.json`, owner decision 2026-12-24 (OAuth2 grants won't-do; CSV samples integrated-auth won't-do / by design; DM 01004 won't-do)
- Counts: 1 open, 9 closed, 3 actionable, 1 conditional, 3 accepted, 0 blocked, 0 needs-human, 0 disputed, 2 G (17 rows: 7 open DEFs, 8 closed DEFs, 2 G)

## Current verdicts

| ID | Kind | Status | Priority | Effort | Rationale | Evidence | Action / Trigger | Task |
|---|---|---|---|---|---|---|---|---|
| DEF-2026-12-24-tonic-bearer-metadata-zeroize | DEF | accepted | low | S | accepted limitation: tonic 0.14.11's `AsciiMetadataValue` has no `Zeroize`, so the session-lifetime bearer metadata copy is not wiped on drop; the source `String` is zeroized and `set_sensitive(true)` is set | `docs/deferred/archive/2026-12.md#def-2026-12-24-tonic-bearer-metadata-zeroize`, `sdk/src/ipc/grpc.rs:380-399,493-507` | upstream tonic issue #3170; revisit when tonic adds `Zeroize` | — |
| DEF-2026-12-24-perf-ci-stage2-compare-enforce | DEF | open | medium | M | Stage 2 landed in `perf-ci-stage2` (runner-captured release baselines, merge-base `-Compare ... -Enforce -RequireMatch`, `commit` and `cpu` ignored in every comparison); the job stays non-required until the Stage 3 evidence rule is met | `.github/workflows/ci.yml` (`perf` job), `.github/workflows/perf-benchmark.yml` (`perf_release_capture`), `docs/performance/agreed-findings.md` P4 Stage 2 line, `docs/adr/0016-performance-benchmarking.md` §4 amendment and §8 Stage 2, `tools/perf/baselines/local-release.json`, `tools/perf/baselines/mock-release.json` | collect 20 green enforced runs across ≥2 runner images; owner decision for the required-check promotion (Stage 3) | — |
| DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type | DEF | conditional | low | S | fixture-table portability landed (#972); only the Trino sidecar's missing LONGVARCHAR metadata and fixture seed remain | `docs/deferred/archive/2026-12.md:532-566`, #972 (`8964e0f3`), `docs/test-specs/phase-10/longvarchar-20kb.md` | Trino sidecar baseline or documented skip; seed `dbo.longvarchar_fixture` | — |
| DEF-2026-12-17-secrets-auth-hardening-accepted-limitati | DEF | accepted | low | S | accepted limitation: tonic bearer metadata has no Zeroize and legacy keys cross the wire only when no structured auth is sent | `docs/deferred/archive/2026-12.md:1344-1360` | accepted; revisit if tonic adds Zeroize or structured auth becomes mandatory | — |
| DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt | DEF | closed | — | — | resolved by task real-tls-307-no-resend-tier: `winhttp_does_not_follow_a_307` drives the production `https_request` against a real loopback HTTPS listener answering 307 and asserts one request and one body; it stays GH-runner-only and ignored in the default hermetic gate | `sdk/src/platform/winhttp.rs`, `.github/workflows/ci.yml` (`real_tls_307`), `docs/deferred/archive/2026-12.md#def-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt` | — | — |
| DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit | DEF | actionable | low | S | capture deviation; the host follows the reference (bookmark record 0 on the ARD); queued closeout task | `docs/deferred/archive/2026-12.md:2133-2152`, queue task `sql-documented-deviation-closeout` | — | sql-documented-deviation-closeout |
| DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag | DEF | actionable | low | S | reference gap; the Driver Manager owns output-pointer validation; queued closeout task | `docs/deferred/archive/2026-12.md:2759-2775`, queue task `sql-documented-deviation-closeout` | — | sql-documented-deviation-closeout |
| DEF-2026-12-11-csv-samples-route-integratedauth-but-do | DEF | closed | — | — | owner decision 2026-12-24: the CSV/H2 samples stay accept-and-route only and will not run SSPI; the host contract is verified against the mock sidecar | `docs/deferred/archive/2026-12.md:2988-3006`, ADR 0011 decision 2 | — | — |
| DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the | DEF | actionable | low | S | documented deviation; the host reports 03.50 per ODBC 3.5; queued closeout task | `docs/deferred/archive/2026-12.md:4752-4768`, queue task `sql-documented-deviation-closeout` | — | sql-documented-deviation-closeout |
| DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq | DEF | closed | — | — | owner decision 2026-12-24: the recordless DM path is a Driver Manager behavior, not a host defect; won't-do | `docs/deferred/archive/2026-12.md:4827-4851` | — | — |
| DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr | DEF | closed | — | — | owner decision 2026-12-24: JWT bearer, token exchange, DPoP, and OAuth2 over mTLS are explicitly not supported and won't be done | `docs/deferred/archive/2026-12.md:5411-5433`, ADR 0009 decision 10 | — | — |
| DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is | DEF | closed | — | — | resolved by task sql-get-cursor-name-multibyte-ansi-capture; UTF-8 manifest capture and CP_ACP replay landed | `docs/deferred/archive/2026-12.md:7133-7175`, queue task `sql-get-cursor-name-multibyte-ansi-capture` | — | — |
| DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no | DEF | closed | — | — | resolved by task sql-native-sql-w-invalid-handle-direct-ffi; the direct-FFI host-local test pins `SQL_INVALID_HANDLE` for a freed and never-issued DBC and the wide DM crash is DM-owned | `docs/deferred/archive/2026-12.md:7245-7266` | — | — |
| DEF-2026-12-24-perf-mock-dm-baseline-stale | DEF | closed | — | — | resolved by #970; `mock-dm.json` refreshed to 28 phases and the legacy-prefix allowance removed | `docs/deferred/archive/2026-12.md:12-40`, #970 (`d3eca0f6`) | — | — |
| DEF-2026-12-18-sql-normalization-seam-adr | DEF | closed | — | — | ADR 0022 accepted and implemented; seam, capability bit, and tsql/ansi profiles landed | `docs/deferred/archive/2026-12.md:1065-1089`, #876 (`5b56eda9`), #879 (`8e8d13ab`), #969 (`8f4e6b81`) | — | — |
| G1 | G | closed | — | — | stale-DEF warning for `perf-mock-dm-baseline-stale` is gone after #970 closed the DEF | `scripts/check-backlog.ps1` on `8964e0f3` reports no G1 warning; `docs/deferred/archive/2026-12.md:12-40` | — | — |
| G2 | G | accepted | low | S | false positive: done task `longvarchar-200kb-fixture` mentions the DEF, which stays conditional on the Trino sidecar; no open task link | `scripts/check-backlog.ps1` warning on `8964e0f3`; `docs/deferred/archive/2026-12.md:532-566,1567-1584` | accept the warning as a false positive; revisit if a Trino baseline task is queued | — |

## Grooming findings

### G1 — stale-DEF warning for `DEF-2026-12-24-perf-mock-dm-baseline-stale` (closed)

- Evidence: the scan at `d3eca0f6` reported the stale-def warning; #970
  (`d3eca0f6`) refreshed `tools/perf/baselines/mock-dm.json` to the 28
  `mock::PHASES` names and removed the legacy-prefix allowance, and the DEF is
  resolved in `docs/deferred/archive/2026-12.md:12-40`.
  `scripts/check-backlog.ps1` on `8964e0f3` reports no warning for it.
- Smallest action: none; closed.

### G2 — stale-DEF warning for `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type` (accepted)

- Evidence: `scripts/check-backlog.ps1` warns that done task
  `longvarchar-200kb-fixture` mentions the open DEF. The task's archive entry
  (`docs/deferred/archive/2026-12.md:1567-1584`) records the fixture-table
  resolution and names the remaining conditional; the DEF
  (`docs/deferred/archive/2026-12.md:532-566`) stays open as conditional on the
  Trino sidecar's missing `LONGVARCHAR` type and fixture seed. The scan reads
  open.md `- Task:` fields and task text, not archive `- Task:` fields, so
  annotating the archive would not silence it.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a Trino baseline task is queued.

## Disputed — human decision required

None.

## Closed this run

- `DEF-2026-12-24-perf-mock-dm-baseline-stale` — resolved by #970
  (`d3eca0f6`); archive entry `docs/deferred/archive/2026-12.md:12-40` is
  `resolved (2026-12-24, perf-dm-baseline-refresh)` with a
  `- Resolved (2026-12-24, perf-dm-baseline-refresh):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-18-sql-normalization-seam-adr` — resolved by ADR 0022
  implementation #876 (`5b56eda9`) and #879 (`8e8d13ab`), accepted in #969
  (`8f4e6b81`); archive entry `docs/deferred/archive/2026-12.md:1065-1089` is
  `resolved (2026-12-24, ADR 0022 implementation #876/#879)`; this run
  normalized its `- Resolved:` bullet to
  `- Resolved (2026-12-24, ADR 0022 implementation #876/#879):` so the
  closed-row check passes; absent from `docs/deferred/open.md`.
- `DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr` — owner decision
  2026-12-24: the JWT bearer grant (RFC 7523), token exchange (RFC 8693),
  DPoP/token binding (RFC 9449), and OAuth2 over mutual TLS (RFC 8705) are
  explicitly not supported and won't be done; archive entry
  `docs/deferred/archive/2026-12.md:5411-5433` is
  `resolved (2026-12-24, won't-do)` with a
  `- Resolved (2026-12-24, won't-do):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-11-csv-samples-route-integratedauth-but-do` — owner decision
  2026-12-24: the CSV/H2 samples stay accept-and-route only and will not run
  SSPI (won't-do / by design); the host contract is verified against the mock
  sidecar and the samples' own tests cover accepting and recording the marker;
  archive entry `docs/deferred/archive/2026-12.md:2988-3006` is
  `resolved (2026-12-24, won't-do / by design)` with a
  `- Resolved (2026-12-24, won't-do / by design):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq` — owner decision
  2026-12-24: the recordless DM path is a Driver Manager behavior, not a host
  defect (won't-do); the driver's own `01004` stays pinned by the ABI tier and
  the DM tier keeps accepting `01004` or no record with a `NOTE`; archive entry
  `docs/deferred/archive/2026-12.md:4827-4851` is
  `resolved (2026-12-24, won't-do)` with a
  `- Resolved (2026-12-24, won't-do):` bullet; absent from
  `docs/deferred/open.md`.
