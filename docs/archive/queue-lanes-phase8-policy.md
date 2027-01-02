# Queue lanes: Phase 8 policy

Archived from `docs/developer/queue-lanes.md`. The Phase 8 authentication
chain is complete; this file keeps the lane split used for it.

## Phase 8 auth policy

The Phase 8 data-source authentication chain mixes documentation and code, so
it is split across lanes by kind:

- lane 2 — `8-auth-adr`, `8-auth-test-spec`, and `8-auth-docs-status` (the
  ADR, the frozen specs, and the status/docs pass);
- lane 1 — `8-auth-wire-static`, `8-oauth-engine`, `8-oauth-interactive`, and
  `8-oauth-host` (proto, `sdk/`, mock sidecar, and sample changes).

The code tasks share `proto/`, `sdk/`, the mock, and the samples, so they run
sequentially on lane 1. `depends_on` spans the lanes (`8-auth-wire-static`
depends on `8-auth-test-spec`), so the runner holds the code task until the
lane-2 spec is `done`.

## Phase 8 follow-up lane policy

The follow-up chain after the Phase 8 implementation (device authorization
grant, custom CA and proxy, cancel-during-connect) repeats the same split:

- lane 2 — one docs/contract task per follow-up, which owns the ADR
  amendment, the frozen spec under `docs/test-specs/phase-8/`, the phase
  README index, `docs/developer/queue-lanes.md`, and the
  `docs/tracking/items/<YYYY-MM>/<id>.md` entry;
- lane 1 — the matching implementation task, which owns `proto/`, `sdk/`, the
  mock, and the samples and must not edit `docs/`;
- the lane-1 task `depends_on` the lane-2 contract, so the contract is `done`
  and frozen before code starts;
- exactly one docs writer per contract: the lane-2 architect. A lane-1
  implementation that finds a spec gap routes the question through the
  architect; it never edits a spec, baseline, or deferred entry.
