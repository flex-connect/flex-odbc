# Trace writer file I/O off the caller thread (Phase 0, host/tooling)

Plan task: `refactor-t4-trace-writer-io` (tracking item
`docs/tracking/items/2026-12/T4.md`). Finding: accepted concurrency finding T4
(low) in `docs/audits/concurrency/agreed-findings.md` (`:146-162`,
"`trace::WRITER_MUTEX` held across file I/O").

This is a **host/tooling** fixture, not an ODBC function capture. There is no
ODBC reference URL and no Reference digest is needed: this is a
behavior-preserving refactor with no ODBC reference. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing
under `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
`scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes only this
spec and `test-harness/tests/trace_writer_io.rs`; the coder implements the fix
and unit tests in `sdk/src/trace.rs` and updates the T4 status in
`docs/audits/concurrency/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Move all trace-file I/O off traced ODBC call threads.** At the branch
   base, `write_call_line` (`sdk/src/trace.rs:369-397`) locks the process-global
   `WRITER_MUTEX` (`:360`) at `:378` and holds it across
   `std::fs::metadata` (`:380`), `remove_file` (`:383`), `rename` (`:388`),
   `OpenOptions::open` (`:393`), and `write_all` (`:396`). A dedicated
   process-global trace writer thread owns all of that file I/O; `write_call_line`
   enqueues the bounded line non-blocking into a bounded queue and returns.
2. **Implementation surface.** `sdk/src/trace.rs` for the writer thread and
   unit tests; a test-only flush seam (`FlexOdbcTestFlushTrace`) under the
   existing `test-trust-roots` feature in `sdk/src/odbc/ffi/test_trust.rs` and
   its export in `sdk/src/odbc/ffi/mod.rs`; the ABI test seam allowlist in
   `sdk/abi-tests/tests/common/mod.rs`; and flush calls in the ABI trace tests
   (`sdk/abi-tests/tests/call_trace.rs`) and the in-crate trace-reading test
   helpers (`sdk/src/odbc/ffi/trace.rs`, `sdk/src/odbc/handles/env.rs`). Apart
   from this fixture/spec and the T4 status line in
   `docs/audits/concurrency/agreed-findings.md`. No new dependency and no public API
   change is required.

Out of scope:

- No change to the trace line format (`format_call_line`), timestamp, thread
  id, handle formatting, SQLSTATE selection, or redaction.
- No change to `bound_line` (4096-byte and `TraceMaxBytes` caps, UTF-8 boundary
  truncation with `...` before the newline), `MAX_TRACE_LINE_BYTES`,
  `MAX_TRACE_STRING_BYTES`, `DEFAULT_TRACE_MAX_BYTES`, `MIN_TRACE_MAX_BYTES`,
  `MAX_TRACE_MAX_BYTES`, or `parse_trace_max_bytes`.
- No change to trace configuration (`TraceConfig`, `is_enabled`), the per-call
  context, or `begin_call`/`end_call`/`note_text`/`note_connection_string`.
- No change to the trace-file policy: create lazily on the first line, open
  create+append and close per line (not held open between writes), single-backup
  rotation to `<path>.1` when the active file is non-empty and
  `size + line.len() > cap` (removing an existing backup, ignoring a missing
  one), ignore every file error, and drop the line on a rotation/open/write
  failure rather than exceed the cap.
- No change to `warn`: it stays synchronous, independent of the call trace,
  writes to `FLEX_ODBC_TRACE_FILE` when set and non-empty or stderr otherwise,
  and ignores file errors.
- No change to release exports: the flush seam is compiled only under the
  existing `test-trust-roots` feature and is listed in `TEST_SEAM_EXPORTS`; a
  release DLL must not export it.
- No wire-protocol, server, mock, sample, export-list, or conformance change.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

Chosen contract (the finding's smallest proposed fix):

- **`write_call_line` performs no file I/O on the caller thread.** Its
  production body contains no `std::fs::metadata`, `remove_file`, `rename`,
  `OpenOptions`, or `write_all` (and no `std::fs` access). It still returns
  early when `config.is_enabled()` is false (disabled or empty path), still
  bounds the line with `bound_line(line, config.max_bytes)`, and enqueues the
  bounded line non-blocking into a bounded queue. When the queue is full the
  line is dropped; the caller never blocks on the writer thread or on file
  I/O.
- **A dedicated process-global trace writer thread owns all file I/O.** It is
  spawned lazily on the first enqueue (`std::thread`), runs for the process
  lifetime, and performs the metadata size check, single-backup rotation
  (`backup_path`), create+append open (`OpenOptions::new().create(true).append(true)`),
  and `write_all`. It preserves the exact existing trace lines, rotation,
  cap arithmetic (`saturating_add`), and drop-on-failure behavior, and ignores
  every file error without panicking (`unwrap`/`expect`/`panic` absent from the
  writer I/O function). The queue carries the resolved path, the effective
  `max_bytes` cap, and the bounded line (or an equivalent item) so each line is
  written to its own configured file and cap.
- **The queue is bounded with a fixed capacity and non-blocking enqueue.** For
  example `std::sync::mpsc::sync_channel` with `try_send`, or an equivalent
  bounded queue with a capacity check and non-blocking push (`try_push`, or a
  `try_lock` bounded buffer with a `len` capacity check). No unbounded
  `channel()` and no blocking `send`, `recv`, `sleep`, `park`, or spin on the
  caller path. Overflow lines are dropped.
- **No process-global mutex is held across file I/O.** `WRITER_MUTEX` is
  removed (or no longer locked around I/O); no production function that
  performs trace file I/O acquires a `lock`/`lock_recover`/`read_recover`/
  `write_recover`/`WRITER_MUTEX`. The single writer thread serializes writes,
  so concurrent callers never interleave lines or race rotation. A short
  mutex used only to initialize the lazily started queue/sender (with no file
  I/O under it) is allowed.
- **`warn` is unchanged and independent of the call trace.** Its body still
  reads `FLEX_ODBC_TRACE_FILE`, appends via `OpenOptions`/`writeln!`, falls back
  to stderr, and neither calls `write_call_line` nor references the trace queue,
  `bound_line`, `backup_path`, or the writer thread.
- **Test seam for flushing.** A test-visible flush/drain helper (for example
  `#[cfg(test)] pub(crate) fn flush_writer()`, or a function whose name contains
  `flush` or `drain`) waits for all queued lines to be written so unit tests can
  read the file after `write_call_line`. Existing trace unit tests that read the
  file immediately after `write_call_line` (for example
  `writer_creates_the_file_lazily_on_the_first_traced_call`,
  `writer_opens_appends_and_closes_per_line`,
  `rotation_removes_existing_backup_and_renames_active`,
  `rotation_ignores_a_missing_backup`,
  `rotation_failure_drops_the_line_rather_than_exceeding_the_cap`,
  `rotation_does_not_rotate_an_empty_active_file`,
  `rotation_uses_saturating_or_checked_arithmetic`,
  `total_disk_usage_is_at_most_twice_the_cap`,
  `backup_is_not_rotated_further_and_the_next_rotation_replaces_it`,
  `file_error_is_ignored`, `poisoned_writer_mutex_is_recovered`,
  `concurrent_writes_do_not_interleave_lines`,
  `concurrent_rotation_keeps_the_file_bounded`,
  `writer_mutex_is_not_held_across_the_odbc_call`, and
  `warn_is_unchanged_and_independent_of_trace_config`) are updated to call the
  flush helper before reading the file. Bound every wait in the seam (for
  example a reply channel with `recv_timeout`) so a stuck writer cannot wedge
  the suite. Because the ABI tests load the built DLL and read trace files, the
  seam is also exported as `FlexOdbcTestFlushTrace` under the existing
  `test-trust-roots` feature (test-only DLL, listed in `TEST_SEAM_EXPORTS`), and
  the ABI trace tests (`sdk/abi-tests/tests/call_trace.rs`) call it before
  reading the trace file.
- **Obsolete poison test is removed or replaced.** `poisoned_writer_mutex_is_recovered`
  (which locks `WRITER_MUTEX` directly) is removed or replaced with an
  equivalent best-effort test that proves a writer-thread failure or dropped
  receiver never panics callers and drops lines safely.
- **Behavior is preserved otherwise.** Line content, bounding, append order,
  lazy file creation, per-line open/close, single-backup rotation, cap
  enforcement (active and backup each at most the cap), missing-backup handling,
  rotation/open/write failure dropping the line, and file-error tolerance are
  unchanged.

## Required coder unit tests

The coder writes unit tests in the `mod tests` block of `sdk/src/trace.rs`
covering:

- **(a) Caller enqueue is non-blocking and overflow lines are dropped.**
  Deterministically fill the bounded queue while the writer is paused or
  blocked (through a test seam that pauses the writer or a full queue whose
  consumer is not draining) and show `write_call_line` returns immediately for
  more lines than the queue capacity (bounded threads/joins with deadlines; no
  unbounded waits), that the queue capacity is fixed, and that overflow lines
  are dropped rather than blocking the caller. Resume the writer, flush, and
  assert the written file contains only lines that fit, in order, with no torn
  line.
- **(b) Lines are written in order and existing line/rotation/drop-on-failure
  behavior is preserved.** Using the flush helper before each read, the
  existing trace tests stay green: lazy creation, append and close per line
  (the file can be renamed between writes), exact line content and bounding,
  single-backup rotation (existing backup replaced, missing backup ignored,
  empty active file not rotated), cap arithmetic with `saturating_add`,
  total disk usage at most twice the cap, backup not rotated further, and a
  rotation failure (backup path is a directory) or an open failure (path is a
  directory) dropping the line rather than exceeding the cap.
- **(c) Concurrent writers do not interleave lines.** Spawn several threads
  that each enqueue many distinct long lines, join them, flush, and assert the
  recorded line count and that every line is whole (correct prefix/body, no
  torn fragments); repeat for concurrent rotation and assert active and backup
  stay at most the cap with whole lines in both files. Existing
  `concurrent_writes_do_not_interleave_lines` and
  `concurrent_rotation_keeps_the_file_bounded` remain green after adding the
  flush helper.
- **(d) File errors are ignored and callers never panic.** Writing to a
  directory path, an unwritable path, or after the writer receiver is dropped
  never panics `write_call_line` or any caller; lines are dropped safely.
  Replace `poisoned_writer_mutex_is_recovered` with this best-effort test (or
  an equivalent writer-failure test).
- **(e) Disabled or empty configuration writes nothing.** `TraceConfig::disabled()`
  and a `TraceConfig` with `Some(PathBuf::new())` enqueue nothing, start no
  writer behavior for that config, and create no file; existing
  `formatter_runs_only_when_tracing_is_enabled` and
  `trace_config_absent_or_empty_disables_tracing` stay green.
- **(f) `warn` is unchanged.** Existing
  `warn_is_unchanged_and_independent_of_trace_config` (and its stderr child
  helper) stays green: `warn` still writes synchronously to
  `FLEX_ODBC_TRACE_FILE` or stderr, appends with no rotation, and is not
  redirected by `TraceFile`/the call trace.
- **(g) ABI trace tests flush through the test seam.** The ABI trace tests
  (`sdk/abi-tests/tests/call_trace.rs`) call `FlexOdbcTestFlushTrace` before
  reading the trace file, and the test DLL export allowlist
  (`sdk/abi-tests/tests/common/mod.rs`) includes the seam; a release DLL still
  exports none of the test seams.

The structural test in `test-harness/tests/trace_writer_io.rs` is the red
fixture; the coder's tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib trace::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test trace_writer_io -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/trace_writer_io.rs` is the executable form of this spec. It
is a red structural assertion fixture: it fails on the current tree and passes
once `write_call_line` enqueues non-blocking into a bounded queue drained by a
dedicated writer thread that owns all trace file I/O. It adds no dependencies,
reads `sdk/src/trace.rs` relative to `CARGO_MANIFEST_DIR`'s parent, normalizes
CRLF to LF, strips Rust comments and string-literal contents, tokenizes the
source, and ignores the inline `mod tests` block when inspecting production
code (while scanning the whole file for the flush seam and the obsolete poison
test name). It does not reference trace internals at compile time, so it
compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `write_call_line_does_no_file_io_and_enqueues_non_blocking` | The inherent `write_call_line` body contains no `metadata`, `remove_file`, `rename`, `OpenOptions`, `write_all`, or `std::fs`; still checks `is_enabled` and returns early; still calls `bound_line`; contains no blocking `send`, `recv`, `sleep`, `park`, or `yield_now`; production code uses a non-blocking bounded push (`sync_channel` + `try_send`, `try_push`, or a `try_lock` bounded buffer with a `len` capacity check). Red: `write_call_line` performs all of the file I/O and no bounded non-blocking queue exists |
| `writer_thread_owns_file_io_without_a_mutex_across_io` | Exactly one production function contains `write_all`, its name is not `write_call_line` or `warn`, and it owns `metadata`, `remove_file`, `rename`, `OpenOptions`, `backup_path`, `saturating_add`, and `NotFound`; no production function that performs trace file I/O acquires `lock`, `lock_recover`, `read_recover`, `write_recover`, or `WRITER_MUTEX`; production code spawns a `std::thread` writer (`spawn` and `thread`). Red: the I/O is inside `write_call_line` under `WRITER_MUTEX.lock_recover()` and no writer thread is spawned |
| `flush_seam_exists_and_obsolete_poison_mutex_test_is_removed` | A test-visible function whose name contains `flush` or `drain` exists (e.g. `flush_writer`), and the obsolete `poisoned_writer_mutex_is_recovered` test is gone. Red: no flush helper and the poison-mutex test is still present |
| `line_bounding_rotation_and_drop_on_failure_stay_present` | Regression pin (green now and after): `bound_line` keeps `min`, `MAX_TRACE_LINE_BYTES`, `saturating_sub`, and `is_char_boundary`; production keeps `backup_path`, `metadata`, `remove_file`, `rename`, `NotFound`, `saturating_add`, `OpenOptions`, `create`, `append`, `write_all`, `bound_line`, `is_enabled`, `MAX_TRACE_LINE_BYTES`, and `MAX_TRACE_STRING_BYTES`; `write_call_line` keeps `is_enabled` and `bound_line`; `backup_path` keeps `push`; the function containing `write_all` has no `unwrap`, `expect`, or `panic` (file errors ignored, drop on failure) |
| `warn_stays_unchanged_and_independent_of_the_call_trace` | Regression pin (green now and after): `warn` keeps `env`, `var`, `is_empty`, `OpenOptions`, `create`, `append`, `open`, `writeln`, and `stderr`, and contains none of `bound_line`, `backup_path`, `metadata`, `remove_file`, `rename`, `write_call_line`, `WRITER_MUTEX`, `sync_channel`, `try_send`, `try_push`, `flush`, or `drain` |

The test does not pin helper names beyond the existing `write_call_line`,
`bound_line`, and `backup_path`, the queue item type, whether the bounded queue
is `sync_channel` + `try_send` or an equivalent bounded non-blocking queue, the
flush helper's exact name (`flush` or `drain` anywhere in the name), the writer
thread's name, the lazy-start primitive, or error-message text (stripped with
string literals where relevant). It pins only that the file I/O lives in the
single writer thread, `write_call_line` does not perform it or block on it, no
mutex is held across it, and the line/rotation/drop-on-failure/`warn` behavior
remains present.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green in their
  own binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `trace::tests` and the full suite in the
  acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `write_call_line_does_no_file_io_and_enqueues_non_blocking` | host-only tooling (`replay: none`, `portability: host`) | red: `write_call_line` performs the file I/O; no bounded non-blocking queue | **green** |
| `writer_thread_owns_file_io_without_a_mutex_across_io` | host-only tooling (`replay: none`, `portability: host`) | red: I/O under `WRITER_MUTEX` in `write_call_line`; no writer thread | **green** |
| `flush_seam_exists_and_obsolete_poison_mutex_test_is_removed` | host-only tooling (`replay: none`, `portability: host`) | red: no flush helper; poison-mutex test present | **green** |
| `line_bounding_rotation_and_drop_on_failure_stay_present` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |
| `warn_stays_unchanged_and_independent_of_the_call_trace` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T4 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test pins the chosen contract (dedicated writer thread with a
  bounded non-blocking queue and no mutex across file I/O). If the coder
  believes a different equivalent shape is required, the coder raises the
  spec/test defect through the architect and the tester revises the structural
  assertion to accept it while still requiring that `write_call_line` does no
  file I/O, the caller enqueue is bounded and non-blocking (overflow dropped),
  one writer serializes writes without a global mutex across I/O, and `warn`
  stays unchanged.
- The coder's unit tests prove the behavior (non-blocking overflow drop, order,
  rotation, drop-on-failure, no interleaving, file-error tolerance, disabled
  config, `warn` independence); the structural test alone does not execute the
  concurrency.
