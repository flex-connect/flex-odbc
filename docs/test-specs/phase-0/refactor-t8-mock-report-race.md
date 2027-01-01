# Mock report append race (Phase 0, tooling)

Plan task: `refactor-t8-mock-report-race`. Finding: accepted concurrency
finding T8 (low) in `docs/audits/concurrency/agreed-findings.md` (`:236-251`, "Mock
`report_line`/`record_connection_string` append race").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, `proto/`,
`samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes
only this spec and `test-harness/tests/mock_report_race.rs`; the coder
implements the fix and unit tests in `test-harness/src/bin/mock_sidecar/mod.rs`
and updates the T8 status in `docs/audits/concurrency/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Serialize report-file appends.** `report_line` (`:1908-1918`) and
   `record_connection_string` (`:1922-1932`) open their target file with
   `OpenOptions::new().create(true).append(true)` and `writeln!` with no
   synchronization. Add a process-global report mutex (or a single writer
   thread) that serializes the append in both functions so concurrent lines are
   whole and never interleaved. A shared append helper that acquires the lock
   before opening and writing is allowed.
2. **Release the bench cache lock before reporting.** `bench_entry`
   (`:3880-3895`) holds the `BENCH_CACHE` mutex guard across
   `report_line(&format!("bench_build ..."))` (`:3892`). Drop that guard before
   calling `report_line`, so no cache lock is held across report-file I/O.
   Keeping the cache guard across `build_bench_entry` and `insert` is allowed;
   only the guard must be released before `report_line`.
3. **Implementation surface.** `test-harness/src/bin/mock_sidecar/mod.rs` only,
   apart from this fixture/spec and the T8 status line in
   `docs/audits/concurrency/agreed-findings.md`. No new dependency and no public API
   change is required.

Out of scope:

- No change to report line formats (`request <name>`,
  `bench_build <query> <page_bound>`, `connection_string <kind> <text>`, etc.)
  or to which calls emit them.
- No change to `BENCH_CACHE` keying, build, insert, clone on repeat,
  `BENCH_BUILDS` counting, or `build_bench_entry` output.
- Other direct `MOCK_SIDECAR_REPORT` appends that do not call `report_line` or
  `record_connection_string` are outside T8's named evidence and stay
  unchanged.
- No wire-protocol, server, mock-response, ODBC behavior, baseline, capture, or
  conformance change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes.

## Target contract

- A process-global report mutex (for example a `static` `Mutex<()>`,
  `OnceLock<Mutex<()>>`, or `LazyLock<Mutex<()>>`), or a single writer thread
  fed by a channel, serializes the report-file append in both `report_line` and
  `record_connection_string`. A shared append helper holding the lock is
  allowed. A per-call local lock does not satisfy the contract.
- The lock guard (or writer-thread handoff) is held before the append and
  through the open/write: the lock is acquired before `OpenOptions`/`writeln!`,
  and the guard is not released before the write.
- `report_line` and `record_connection_string` still write the same lines to
  the same env-configured paths (`MOCK_SIDECAR_REPORT`,
  `MOCK_SIDECAR_RECORD_CONNECTION_STRING`) and still do nothing when the env
  var is unset or empty.
- `bench_entry` still locks `BENCH_CACHE`, returns a clone on a hit without
  rebuilding, builds once per key on a miss (`BENCH_BUILDS` increments once per
  key), inserts the built entry, and emits the same
  `bench_build <query> <page_bound>` report line on a miss. The `BENCH_CACHE`
  lock guard is released (explicit `drop` or end of its enclosing block) before
  `report_line` runs.
- No other observable behavior changes: same single-execution path, same
  responses, same sequence and cancellation behavior.

## Required coder unit tests

The coder writes unit tests in the `mod tests` block of
`test-harness/src/bin/mock_sidecar/mod.rs` covering:

- **Concurrent report_line calls produce whole, non-interleaved lines.** Set
  `MOCK_SIDECAR_REPORT` to a unique temp file with `EnvGuard`, spawn multiple
  threads that each call `report_line` many times with a distinct long sentinel
  line, join them, then assert the file has exactly the expected line count,
  every line is one of the expected whole lines, and no line is fragmented or
  interleaved. Clean up the temp file. (Mixing `record_connection_string` calls
  with its own temp env path is welcome; the structural test covers both
  functions.)
- **Bench cache behavior stays green.** Existing `bench_builds_one_entry_per_key`
  remains green: one build per key, clone on repeat, and `BENCH_BUILDS`
  increments once per key. The structural test
  (`test-harness/tests/mock_report_race.rs`) covers the `BENCH_CACHE` lock drop;
  a behavior test that `bench_entry` does not hold the cache lock across report
  I/O is optional.
- Existing report and bench tests (for example
  `async_hold_dispatch_reports_and_matches_cancel` and
  `bench_builds_one_entry_per_key`) stay green.

The structural test in `test-harness/tests/mock_report_race.rs` is the red
fixture; the coder's tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-test-harness --bin flex-odbc-mock-sidecar -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test mock_report_race -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/mock_report_race.rs` is the executable form of this spec.
It is a red structural assertion fixture: it fails on the current tree and
passes once the report append is serialized and `bench_entry` releases the
cache lock before reporting. It adds no dependencies, reads
`test-harness/src/bin/mock_sidecar/mod.rs` relative to `CARGO_MANIFEST_DIR`'s
parent, normalizes CRLF to LF, strips Rust comments and string-literal
contents, and tokenizes the source. It does not reference mock internals at
compile time, so it compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `report_and_record_appends_are_serialized` | `report_line` and `record_connection_string` each still append via `OpenOptions`/`writeln!` (directly or through a same-file helper), acquire a lock (`.lock(`, `RwLock` `.read(`/`.write(`, or a writer-thread `.send(`) before the append, and reference a file-scope `static` `Mutex`/`RwLock` (not a per-call local mutex) or a spawned writer channel. Red: neither function acquires any lock around its append |
| `bench_entry_releases_cache_lock_before_report_line` | `bench_entry` still references `BENCH_CACHE`, locks it (`.lock(`), builds with `build_bench_entry`, and calls `report_line`; the guard bound by `let` is no longer alive at the `report_line` call either because an explicit `drop(<guard>)` runs first or because the guard's enclosing block closes first. Red: the `entries` guard is alive at `report_line` |

The test does not pin the report mutex or helper name, exact formatting of the
guard release (`drop(guard)` versus a block scope), or the report line text
(stripped with string literals). It pins only that an append happens with a
process-global synchronization guard held before it, and that the
`BENCH_CACHE` guard is released before `report_line`.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing mock sidecar tests and the full
  suite in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `report_and_record_appends_are_serialized` | host-only tooling | red: `report_line`/`record_connection_string` append with no lock | **green** |
| `bench_entry_releases_cache_lock_before_report_line` | host-only tooling | red: `BENCH_CACHE` guard is alive at `report_line` | **green** |

## Conflicts / pending

- None. The T8 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test proves the lock-before-append and lock-drop structure;
  the coder's unit test proves concurrent `report_line` appends stay whole.
