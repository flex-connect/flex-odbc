---
id: WIR010-live-cursors-field-collision
kind: issue
state: resolved
status_text: resolved (2026-12-30, task V10, PR #1125)
title: ADR 0041 proposed `supports_live_cursors = 19/26` collides with `supports_browse_connect = 19/26`
date: 2026-12-27
track: wire
priority: medium
effort: M
rationale: ADR 0041 proposed `supports_live_cursors = 19/26` collides with `supports_browse_connect = 19/26`
evidence: `docs/adr/0041-scrollable-cursor-concurrency.md`
action: Update ADR 0041's proposed field numbers to the next free (20/27) and note the `supports_browse_connect` occupancy.
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `docs/adr/0041-scrollable-cursor-concurrency.md:60-61,265-267`;
  `proto/driver.proto:129,161`.
- **Compatibility direction.** Proposed ADR vs implemented proto.
- **Failure mode.** ADR 0041 (Proposed) assigns
  `HelloRequest.supports_live_cursors = 19` and
  `HelloResponse.supports_live_cursors = 26`, which are already
  `supports_browse_connect = 19/26`. If implemented as written, the capability
  bit would be reused with a different meaning; the schema guard would reject
  the rename, but the ADR is the design record and its "next free" claim is
  wrong.
- **Problem.** Proposed wire field numbers collide with an implemented
  capability bit.
- **Smallest proposed fix.** Update ADR 0041's proposed field numbers to the
  next free (20/27) and note the `supports_browse_connect` occupancy.
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved.
- PR: #1125
- Resolved (2026-12-30, task V10): ADR 0041 now proposes
  `HelloRequest.supports_live_cursors = 20` and
  `HelloResponse.supports_live_cursors = 27`, notes the implemented
  `supports_browse_connect = 19/26` occupancy, and uses 27 for the capability
  bit throughout; the grill notes record the amendment. Marked V10 resolved in
  `docs/wire/agreed-findings.md`.
