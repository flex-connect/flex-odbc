---
id: DEF-2026-12-02-sidecar-query-catalogs-must-accept-host
kind: def
state: resolved
status_text: resolved (2026-12-13, tasks `0-starters-normalized`, `0-java-normalized-catalog`)
title: Sidecar query catalogs must accept host-rewritten SQL
date: 2026-12-02
track: cross-cutting
order: 393
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while designing the object model (ADR 0003)
- Observed: the Rust, C#, and Java samples normalize SQL and match exact
  catalog strings; host-side rewriting will change the text they receive.
- Expected: the golden `--queries` tier compares the samples against the SQL
  Server oracle, so a catalog mismatch fails immediately.
- Resolution: every sample catalog now stores the host normalizer's ANSI
  output. The Rust and C# starters were rekeyed in `0-starters-normalized`;
  the Java sample advertises `supports_normalized_sql` and rekeys the two
  wide bracket-alias keys in `0-java-normalized-catalog`
  (`docs/test-specs/phase-0/java-normalized-catalog.md`). A raw T-SQL
  spelling that reaches a backend misses the one catalog and is `HYC00`; no
  sample falls back to a raw lookup.
