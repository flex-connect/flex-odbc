# Test specs

This directory holds the durable tester → coder handoff artifact: one spec per
entrypoint or behavior, written by the tester **before** implementation and
committed with the fixture (scenario, captured JSON, `REQUIRED_SCENARIOS`) in
the fixture commit of the phase PR (roadmap D2, orchestration protocol).

Layout: `docs/test-specs/<phase>/<function-or-behavior>.md`.

Template:

```markdown
# <Function> (<phase>)

## Reference
- <ODBC reference URL(s) for the function>

## Scenarios
- <scenario name> — <what it proves>

## Expected outcomes
| Call | Return | SQLSTATE | Match |
|---|---|---|---|

## Replay plan
- `DriverApi` methods needed:
- Replay test location and scenario filter:
- `PENDING_REPLAY` entries this spec adds or removes (with reasons):
- Assertions: `step_matches`

## Conflicts / pending
- <spec vs capture conflict, or a pending replay dependency>
```

Rules:

- Every expectation in the tables comes from
  `test-harness/data/expected/function-baselines.json` (function behavior) or
  `test-harness/data/expected/query-baselines.json` (query SQL, columns, and
  rows); cite scenario/step or case ids, never invented values. The
  `data/expected/*.csv` files are generated human-readable views.
- If a scenario cannot replay yet, say which `PENDING_REPLAY` entry covers it
  and why (see the replay policy in `docs/roadmap.md#orchestration-protocol`).
- Driver-Manager-origin behavior (the DM screens a call before the driver sees
  it) must be called out, because the capture shows DM behavior the host adopts
  deliberately.
- Pending timeout/cancel tests are noted here per DoD #10 until issue #1 lands.
- Spec-vs-capture conflicts are recorded in `docs/deferred.md` under the format
  there and escalated; the spec cites the deferred item instead of resolving it.
