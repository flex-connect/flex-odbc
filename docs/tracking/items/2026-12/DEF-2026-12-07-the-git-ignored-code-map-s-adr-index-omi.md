---
id: DEF-2026-12-07-the-git-ignored-code-map-s-adr-index-omi
kind: def
state: resolved
status_text: resolved
title: The git-ignored code map's ADR index omits 0007
date: 2026-12-07
track: tooling
order: 253
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing the gRPC transport ADR (`7-grpc-adr`)
- Observed: `docs/architecture/code-map.md` links `docs/adr/0001`...`0006` at
  the top and repeats that range in its docs section. The file is git-ignored,
  so the ADR 0007 link cannot be committed with the ADR even though the
  reviewer's cross-check used the map.
- Expected: the next architecture-cartographer refresh links ADR 0007 and updates the
  range to `0001`...`0007`.
- Resolved (2026-12-09, task `7-code-map-evaluation`): the refreshed map links
  ADRs `0001`...`0010`, including 0007–0010.
- Needed: nothing; the map is regenerated locally under the ignored path.
