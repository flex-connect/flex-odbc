---
id: DEF-2026-12-07-generated-architecture-snapshots-predate
kind: def
state: resolved
status_text: resolved
title: Generated architecture snapshots predate the gRPC deployment guide
date: 2026-12-07
track: docs
order: 234
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while writing `7-grpc-deployment-docs`
- Observed: `docs/architecture/code-map.md` and
  `docs/architecture/design-review.md` are git-ignored generated snapshots and
  were not refreshed by this docs task. The tracked layout in `DEVELOPMENT.md`
  now names `src/transport.rs`, `src/secret.rs`, and `src/ipc/grpc.rs`.
- Expected: refresh both snapshots with the `architecture-cartographer` and
  `architecture-evaluator` agents after the gRPC transport, authentication, and
  deployment work.
- Resolved (2026-12-09, task `7-code-map-evaluation`): both snapshots were
  regenerated against `origin/main` @ `5b13492`; the tracked deliverable is
  `docs/architecture/agreed-findings.md`. The snapshots stay git-ignored.
- Needed: nothing; the findings that need code fixes are tracked separately.
