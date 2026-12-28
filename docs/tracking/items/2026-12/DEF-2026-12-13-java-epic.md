---
id: DEF-2026-12-13-java-epic
kind: def
state: resolved
status_text: resolved (2026-12-20, java-strict-acceptance)
title: Java epic
date: 2026-12-13
track: docs
order: 111
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-java-normalized-catalog` (owner decision 2026-12-13)
- Observed: the Java sample is the strict showcase and performance target
  (ADR 0015 §1), but its expanded acceptance is not the current required
  job's bar: the job runs the existing strict tiers and stays green, while the
  strict zero-skip acceptance, the H2 backend and default, and the
  `JAVA_PENDING` policy are future work.
- Scope: strict zero-skip acceptance (every replayable function scenario plus
  the extended query fixture, its parameter cases, and lifecycle step 0) and
  H2 are the epic's definition of done. H2 executes the host-normalized ANSI
  text with no T-SQL dispatch; the catalog supplies metadata and the
  sidecar-owned escape results (ADR 0015 §2). `JAVA_PENDING` stays a
  visibility list, not a skip mechanism. The sidecar performance target
  (provisional 50% p95) and the nightly DM perf job `0-perf-dm` are
  scheduled after the starters and the SDK/harness chain. The deferred
  `ConnectionFactory` → `Connection` → `Statement` seam ADR is the epic's
  first slice, interface-first: the contract plus a golden test that runs one
  scenario through both the seam and `SidecarBackend`; then the sample
  interfaces, including catalog and metadata operations; then `CsvBackend`
  adapted behind them; then H2 implementing the seam with JDBC confined to the
  backend; then routing and the H2 default flip; then procedures and the
  sidecar-owned escapes. `java.sql` types never appear in the seam or
  `SidecarBackend`, metadata stays catalog-owned (never `DatabaseMetaData` or
  `INFORMATION_SCHEMA`), and the backend handles `{call}`, `{escape}`, and
  `{guid}` itself. The demo rationale: the sample shows a real embedded
  database while remaining the sidecar performance target.
- Start condition: after the starters and the SDK/harness chain (the
  normalized catalog, the dual-mode fixtures, and the capability removal of
  ADR 0017 §7) land.
- Closes: the 2026-12-12 "Java H2 backend default flip and execution floor"
  and 2026-12-12 "`ConnectionFactory` seam ADR" items, superseded by this
  scheduled epic. The 2026-12-12 "Performance-gate promotion to a required CI
  check" item is resolved in `0-perf-core` (ADR 0016 §4/§5); only the nightly
  DM perf job is scheduled inside the epic.
- Resolved in part 2026-12-14: the seam ADR, sample interfaces, `CsvBackend`
  seam, H2 backend, and H2 default flip landed (see the 2026-12-14 entries
  above); only `java-strict-acceptance` remains.
- Resolved: `java-strict-acceptance` landed the strict zero-skip Java
  acceptance and the `JAVA_PENDING` visibility list; every Java epic task
  (seam, interfaces, H2 backend, default flip, perf target, query fixture
  coverage, strict acceptance, Power BI gaps/demo) is done.
