---
id: DEF-2026-12-18-sql-normalization-seam-adr
kind: def
state: resolved
status_text: resolved (2026-12-24, ADR 0022 implementation #876/#879)
title: SQL normalization extension seam and sidecar opt-out (S2)
date: 2026-12-18
track: cross-cutting
order: 54
rationale: ADR 0022 accepted and implemented; seam, capability bit, and tsql/ansi profiles landed
evidence: `docs/deferred/archive/2026-12.md:1109-1132`, #876 (`5b56eda9`), #879 (`8e8d13ab`), #969 (`8f4e6b81`)
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while `11-adr-sql-normalization-seam` (Grok 08 G8-8 / S2; deferred item B4).
- Observed: the host normalizes SQL unconditionally to a T-SQL/ODBC ANSI subset
  (ADR 0017 §7 stage 2); `sdk/src/odbc/sql_normalize/mappings.rs` hard-codes
  `map_escape`, `CONVERT_TYPES`, `top_rewrite`, `rewrite_count_big`, and
  `normalize_core`, and the scanner rewrites `[...]` for every dialect (G1-9).
  There is no extension seam and no sidecar opt-out.
- Expected: ADR 0022 (`docs/adr/0022-sql-normalization-seam.md`) decides the
  `Rewrite`/`Normalizer` seam, the `SqlDialect` profiles, the injected
  `SqlTranslator` interface, and the additive `HelloResponse.supports_raw_sql`
  opt-out (field 17; field 12 stays reserved).
- Needed: S2 is ADR-pending: the owner approves ADR 0022, then a follow-up
  implementation task lands the seam, the capability bit, the `SqlDialect`
  key, the mock/sample hello responses, the tests, and the sidecar-guide
  update.
- Resolved (2026-12-24, ADR 0022 implementation #876/#879): ADR 0022 is
  `Accepted and implemented` (2026-12-24, project-owner approval). #876
  (`5b56eda9`) landed the `Rewrite`/`Normalizer` seam,
  `HelloResponse.supports_raw_sql = 17`, the `SqlDialect` key, the `tsql`
  profile, the `SqlTranslator` interface, the raw branch, the mock/sample
  hello responses, the tests, and the `docs/sidecar-guide.md` §5b update;
  #879 (`8e8d13ab`) landed the ANSI/ODBC profile. The PostgreSQL/ODBC profile
  and an injected parser/translator remain follow-ups.
