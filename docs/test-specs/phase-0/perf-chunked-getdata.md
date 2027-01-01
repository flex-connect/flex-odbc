# Chunked `SQLGetData`: cache the encoded value across part calls (perf finding P5)

This spec covers queued task `perf-p5-chunked-getdata`. It is a **tooling /
performance** change, not an ODBC function capture: there is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` change, and no capture under `tools/sqlserver-baseline/`
or `test-data/expected/`. It adds no ODBC entrypoint, return code, or SQLSTATE,
so it has no reference digest and the coder fetches no reference page. The
governing documents are `docs/audits/performance/agreed-findings.md` (P5),
`docs/test-specs/phase-2/sql-get-data-c-data-types.md` (the `SQLGetData`
contract), `docs/test-specs/phase-0/perf-local.md` (the benchmark phase), and
`.claude/rules/odbc-behavior.md` (`SQLGetData`).

## Decision

Cache the encoded value bytes in the cursor's `ReadState` for the current part
read, keyed implicitly by the state's `(column, target_type)`:

- `sdk/src/odbc/result_set.rs`: `ReadState` (:26) gains
  `encoded: Option<Vec<u8>>` (the ANSI bytes for `SQL_C_CHAR`, UTF-16LE for
  `SQL_C_WCHAR`), `warning: Option<&'static str>` (the fresh conversion's
  warning), and `validated_buffer_length: SQLLEN` (the `BufferLength` the fresh
  conversion was validated at).
- `sdk/src/odbc/result_set.rs`: `get_data` (:709) decides the fast path before
  `value_from_cell` (:781) from the same `same_column`/`consumed`/`fresh`
  predicates it computes today (reading `read_state` earlier is side-effect
  free): a call is a **continuation** when `!fresh && !consumed &&
  encoded.is_some() && buffer_length == validated_buffer_length`. A continuation
  skips `value_from_cell`, `convert` (:822), and the whole-value encode
  (`encode_ansi` for `SQL_C_CHAR` at :889; the UTF-16LE loop for `SQL_C_WCHAR`
  at :897), then calls `write_character` (:1542) with the cached bytes and
  warning. Every other call runs today's path and, on success, installs the
  bytes, warning, and `BufferLength` in the state.
- `sdk/src/odbc/result_set.rs`: `write_character` must borrow the cached bytes
  from `ReadState` (or take ownership only on the fresh call). Receiving an
  owned `Vec` on the fast path would clone the value and restore the O(n) copy.
- `sdk/src/odbc/result_set.rs`: the other `ReadState` constructors
  (`get_data`'s NULL arm :813 and fresh arm :831; `get_bookmark_data`'s arms
  :991, :1003, :1040) set `encoded: None`, `warning: None`, and
  `validated_buffer_length: 0`. Fixed and binary targets keep today's code and
  never populate the cache.
- `reset_read_position` (:378 and its callers :387, :433, :459, :508, :531)
  already drops the whole `ReadState`, so a new row, page, rowset, execute, or
  cursor reset drops the cache with it.
- `sdk/src/odbc/convert/text.rs` does not move: `ansi_part_boundary` (:86) already
  stops at the chunk's capacity, so the boundary scan is O(chunk). `value.rs:90`
  and `text.rs:135` (the two clones) and `to_c.rs:433` (`convert_character`) are
  skipped on a continuation, not edited.

**Why `BufferLength` is part of the fast-path key.** `convert_character`
(`sdk/src/odbc/convert/to_c.rs:433-491`) validates the source's minimum width
against the call's `BufferLength` and returns `22003` when the whole part does
not fit. That check runs on every call today, including a continuation, and the
reference states the rule per conversion ("Returning the numeric value ... would
have caused the whole ... part ... to be truncated",
`docs/test-specs/phase-2/sql-get-data-c-data-types.md:106`). A continuation that
changes `BufferLength` therefore re-runs the conversion (the slow path) and
refreshes the cache; a constant `BufferLength` — the benchmark's 8-byte buffer
for calls 2-43 — takes the fast path. No `convert` API change is needed.

**Memory.** One encoded value per statement, bounded by the current cell, dropped
at the next row/page/column/target change. The 300-byte benchmark cell and a
1 MB LOB are both held once instead of re-encoded per call.

**Error precedence.** `value_from_cell` currently runs before the consumed check,
so a malformed cell on a consumed column reports `HY000` before `SQL_NO_DATA`.
The fast path excludes `consumed`, so that order is unchanged.

## Behavior-preservation contract

None of the following may change; the fast path serves the same bytes
`encode_ansi`/UTF-16LE would produce, so `write_character` computes the same
indicator, warning, offset, and consumed state.

| Behavior | Pinned by |
| --- | --- |
| Indicator is the byte count available at the start of the call | `test-harness/tests/statement_get_data.rs:137-148`, `:254-266`; `result_set.rs` unit tests `:2579`, `:2642` |
| `01004` on right truncation | the same part-read cases; `statement_get_data_ansi_part_boundaries` (`:538-631`) |
| Consumed state, `SQL_NO_DATA` after consumption (any target) | `statement_get_data.rs:425-435`; unit `reading_a_null_column_consumes_it_and_the_next_read_is_no_data` (`:2401`) |
| Target-type change starts over | `PENDING_REPLAY` `get_data_read_state_character_targets` (`function_baseline_replay.rs:528`, re-validated every suite run) |
| Column change starts over | `PENDING_REPLAY` `get_data_read_state_column_switch` (`function_baseline_replay.rs:524`) |
| ANSI active-code-page lead-byte boundary | `statement_get_data_ansi_part_boundaries` (`:538-631`, including the DBCS branch) |
| `SQL_C_WCHAR` surrogate-pair hold | unit `wchar_part_read_holds_a_split_surrogate_pair` (`:2579`), `wchar_part_read_with_one_unit_capacity_writes_only_the_terminator` (`:2642`) |
| Zero-length buffer | `statement_get_data.rs:150-156` |
| NULL cell + `22002`; a failed read does not consume | `statement_get_data.rs:466-488`; unit `a_null_cell_without_an_indicator_is_22002` (`:2481`), `a_consumed_null_cell_answers_no_data_before_the_indicator_check` (`:2520`) |
| Fixed and binary target paths | `statement_get_data.rs:160-185` (fixed matrix), `:323-333` (binary part read), `:342-343` (`07006`) |
| New row/page drops the read state | unit `advancing_to_a_new_row_resets_the_get_data_offset` (`:1868`), `replacing_a_page_resets_the_get_data_offset` (`:1878`) |

The two `PENDING_REPLAY` entries are contract pins, not to be moved: the cache
must keep the host's per-`(column, target)` restart, which is why those scenarios
still fail against the SQL Server capture. If either goes green, the cache
regressed the restart rule and the staleness test names it.

## Tests the coder must add or update

**No honest red-first test exists for this optimization.** The behavior before
and after is identical, so a red test would have to be white-box (assert that the
cache was populated or that `convert` was not called), which the P6 precedent and
this spec reject. The executable form is the acceptance benchmark plus the
contract tests above and the guards below; the new guards are green before the
change and must stay green after it.

| Test | Kind | Assertion |
| --- | --- | --- |
| `statement_get_data_ansi_part_boundaries` | integration | unchanged; a constant `BufferLength` within each loop (3, then 2) exercises the fast path across 43+ calls and reassembles the value |
| `statement_get_data` part-read block | integration | unchanged (`:137-148`, `:254-266`); its continuations change `BufferLength` (3→64, 4→64), so they exercise the slow path and pin that a buffer change still continues from the offset |
| new: continuation with a changed `BufferLength` | integration | `credit_limit` `5000.00` as `SQL_C_CHAR` buffer 6 → `"5000."`, indicator 7, `01004`; then buffer 4 → `SQL_ERROR`/`22003` (the whole-part check is re-evaluated, not skipped by the cache) |
| new: target-type change mid-part | integration | `name` `"Alice"` as `SQL_C_CHAR` buffer 3 → `"Al"`, indicator 5, `01004`; then `SQL_C_WCHAR` buffer 4 → indicator 10, bytes `A\0\0\0`, `01004`; then `SQL_C_WCHAR` buffer 64 → `"lice"`, indicator 8, `SQL_SUCCESS` |
| new: column change mid-part | integration | the 7-column golden query `select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id`; read column 2 (`"Alice"`) partially, column 3 (`"US"`) fully, then column 2 again from offset 0 |
| unit `wchar_part_read_*` | unit | unchanged; the 8/8/8 case exercises the fast path and the 4→6 case the slow path |
| unit read-state resets | unit | unchanged; the reset drops the cache with the state |

Run the whole `statement_get_data` binary and the `flex-odbc` library tests
before and after the change; the new guards are green on both sides.

## Acceptance

From the repository root (PowerShell), after implementation:

```powershell
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test statement_get_data -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
.\scripts\gate.ps1
```

The P5 acceptance run (three consecutive same-session runs on the same tag and
profile — base commit `58d3b436`, profile `debug`):

```powershell
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-after-1.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-after-2.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-after-3.json
```

Pass: median `local.getdata.char_parts` p95 **≤ 640,550 ns** (50 % of the P5
median 1,281,100 ns), spread **≤ 1.3×**, and the phase still asserts 43 calls
and final indicator 6 (`tools/perf/src/local.rs:282-284`). Report the three p95
values; if the bound is missed, also report the three p50 values against the P5
median 641,200 ns and the machine tag, and do not loosen the bound. The P5
before values are p95 1,170,700 / 1,894,800 / 1,281,100 ns and p50 641,200 /
622,300 / 650,100 ns.

## Docs and one-PR scope

- `docs/architecture/code-map.md` is git-ignored (`.gitignore:90`); its
  `SQLGetData` note is a local audit artifact and is not part of the commit.
  No tracked architecture doc changes.
- No `.claude/` change: `.claude/rules/odbc-behavior.md` describes the
  `(column, target type)` read state, which the cache preserves. No
  `docs/archive/agent-changes/` proposal is needed.
- No change to `docs/audits/performance/agreed-findings.md` (the audit ledger records
  outcomes) or `docs/test-specs/phase-2/sql-get-data-c-data-types.md` (it has no
  per-call re-encode wording).
- One PR: `sdk/src/odbc/result_set.rs` (`ReadState`, `get_data`,
  `write_character`, unit tests) and `test-harness/tests/statement_get_data.rs`
  (the new guards). No `convert/`, `proto/`, mock, sample, script, or baseline
  change; the code-map note stays local and uncommitted.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` change, and no `docs/archive/deferred.md` change: there is no captured
  ODBC behavior. `replay`/`portability` classification does not apply.
- The two existing `PENDING_REPLAY` entries (`get_data_read_state_column_switch`,
  `get_data_read_state_character_targets`) stay as they are and must still fail;
  they pin the restart rules the cache must not change.
- Every changed test is host-only tooling and runs green in its own binary. The
  golden, ABI, and cross-implementation tiers are unaffected because no wire
  shape, proto message, or export changes.
