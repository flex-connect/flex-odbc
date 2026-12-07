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

- The ODBC reference decides behavior and SQLSTATEs. A baseline is the oracle
  only where the reference is silent or explicitly leaves the behavior
  driver-defined. Every expectation in the tables comes from
  `test-data/expected/function-baselines.json` (function behavior) or
  `test-data/expected/query-baselines.json` (query SQL, columns, and
  rows); cite scenario/step or case ids, never invented values. The
  `test-data/expected/*.csv` files are generated human-readable views.
- If a scenario cannot replay yet, say which `PENDING_REPLAY` entry covers it
  and why (see the replay policy in `docs/roadmap.md#orchestration-protocol`).
- Driver-Manager-origin behavior (the DM screens a call before the driver sees
  it) must be called out, because the capture shows DM behavior the host adopts
  deliberately.
- Pending timeout/cancel tests are noted here per DoD #10 until issue #1 lands.
- A baseline that contradicts the reference is a documented deviation in
  `docs/deferred.md` under the format there and may be an explicit
  `PENDING_REPLAY` entry, never the expected host behavior; the spec cites the
  deferred item. The tester records the deviation and proceeds, escalating only
  when the reference is genuinely ambiguous.
