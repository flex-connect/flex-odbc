---
id: DEF-2026-12-12-java-h2-backend-default-flip-and-executi
kind: def
state: resolved
status_text: resolved (2026-12-13, scheduled in the Java epic)
title: Java H2 backend default flip and execution floor
date: 2026-12-12
track: docs
order: 117
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-adr-migration-sections` (ADR 0015 amendment)
- Observed: ADR 0015 §2 and §8 dispatch each query `H2_EXECUTABLE` or `MODEL`;
  the Java sample currently uses the CSV backend.
- Expected: the owner decides the floor of constructs that must actually
  execute in H2 and when the shipped Java default flips from CSV to H2. The
  `H2_EXECUTABLE`/`MODEL` dispatch and the 722-scenario coverage test are
  settled in the ADR.
- Resolution: the owner scheduled one Java epic on 2026-12-13 (see the
  2026-12-13 "Java epic" entry). ADR 0015 §2 now says H2 executes the
  host-normalized ANSI text with no per-query dispatch, and §8 states the
  acceptance bar without a literal scenario count.
