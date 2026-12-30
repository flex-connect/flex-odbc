# Performance audit

Date: 2026-12-30
Commit: `3e5420a80c81cf06330d6d0d114c1725a880854b`
Skill: `.claude/skills/performance-audit/SKILL.md`
Tracked ledger (read only): `docs/performance/agreed-findings.md`

## Scope and method

Stages ran in order. The skill requires the report-only benchmark:

```text
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out .local/perf/audit-local-1.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-1.json
```

Those commands were not run. The driver and the perf crate use Windows dependencies (`sdk/Cargo.toml:57`, `tools/perf/Cargo.toml:31`), and this machine is Linux. No new timing number is claimed. Open P25 was re-read. Fixed P items were not re-measured.

## Findings

No Critical or High finding is still open. P19 and P20 are marked fixed in the ledger and were not re-measured.

### Low

#### PE-L1 — the server still runs every call on the blocking pool

- Severity: Low
- Tracking: ALREADY TRACKED `P25`
- Evidence (verified from the ledger text, code not re-timed): `docs/performance/agreed-findings.md:1420-1436` says `SessionHandler::call` is synchronous and `spawn_blocking` keeps the async runtime free. Status is open, and the effect is unmeasured.
- Impact: each call pays a blocking-pool hop. The cost is unknown without a measurement.
- Fix: measure first. Do not change the pool until a same-tag run shows a real cost.
- Effort: M
- Measurement: unmeasured / operator-run. This host cannot run the Windows benchmark.

## Prior findings re-check

| ID | Ledger status | This run |
|---|---|---|
| P1–P24 | fixed, or P23 accepted by design | not re-measured |
| P16 | fixed | spot-check only: `bulk.rs:1155-1156` now uses one scratch sink. `fetch.rs:1003` still creates a sink in `set_pos_refresh_row`. That is not the multi-row fetch loop. Not filed as a regression. |
| P25 | open | still open; unmeasured |

## Counts

| Severity | New | Already tracked | Update of tracked |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 0 | 0 | 0 |
| Medium | 0 | 0 | 0 |
| Low | 0 | 1 | 0 |

Low findings listed: 1. None cut.
