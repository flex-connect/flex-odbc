# Flaky `cancel_during_exec_direct` report wait (Phase 0, flaky-tests)

Tracking item: `FL3` (`docs/tracking/items/2026-12/FL3.md`). This is a
test-harness fix, not an ODBC function implementation.

There is no ODBC reference URL, no Reference digest, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and
no `docs/archive/deferred/open.md` change. The tester changes only this spec,
`test-harness/tests/cancel.rs`, `test-harness/tests/mock_report_race.rs`, and
the `mod tests` block of `test-harness/src/bin/mock_sidecar/mod.rs`; the coder
implements the production fix and commits.

## Diagnosis

- **Mock report write (defect).** `handlers/dispatch.rs:43-51` appends
  `request <name>` with an unlocked `OpenOptions::new().create(true).append(true)`
  plus `writeln!(file, "request {}", name)`. `writeln!` emits multiple
  `WriteFile` chunks (`request `, the name, `\n`), and it bypasses the
  process-global `REPORT_LOCK` that `report_line`/`append_report_line` hold
  (`mod.rs:1847-1897`). The other direct report appends bypass it too:
  `dispatch.rs:385-395` (connect), `:600-609` (`browse_connect`),
  `:1827-1843` (`prepare`), `:2185-2199` (`free_stmt`), `:2214-2228`
  (`free_cursor`), and `handlers/auth.rs:338-428` (`record_auth`). Any
  concurrent report writer can interleave its chunks with the `request` line;
  the file is append-only and never rewritten, so a merged or fragmented line
  permanently fails `wait_for_report`'s line equality for the whole `WAIT`
  window. Each append also drops its `io::Error` silently, so a transient open
  or write failure loses the line permanently. This is the only demonstrated
  path that can lose the `request exec_direct` line.
- **Report read path (secondary race).** `wait_for_report` matched
  `config.reported().lines().any(|entry| entry == line)`, which accepts an
  unterminated final line: a partial multi-chunk write (for example
  `request exec_direct` before its `\n`) is matched early. `reported()` uses
  `read_to_string(...).unwrap_or_default()`, hiding a transient read error; the
  next 10 ms poll retries, so the read path cannot permanently lose a completed
  line. FL2 (`scripts/dm-provisioning.ps1` `Get-GrpcListeningEndpoint`)
  precedent: match only newline-terminated lines.
- **Host send path.** `request_with_refresh_on` sends on the channel already
  opened and handshaken by `driver_connect` (`hello`/`alloc_env`/
  `alloc_connect`/`connect` are in the CI report). `acquire_on` waits only on
  an idle-close reopen or process-stop claim; a reopen would append a new
  `request hello`/`request alloc_env`/connection-restore sequence, which the CI
  report did not contain. No host path was found that delays `exec_direct` for
  10 s with an unchanged report.

## Scenarios / tests

- `dispatch_request_report_is_serialized_by_report_lock` - mock sidecar unit
  test: while another thread holds `REPORT_LOCK`, a `dispatch` must not append
  `request hello`; after the lock drops the complete line appears. **Red on the
  current tree** (dispatch appends without the lock).
- `cancel_exec_direct_reports_request_before_cancel_hold` - mock sidecar unit
  test: `cancel-exec-direct` emits `request exec_direct` before the cancel hold
  and before `hold released exec_direct`. Green today; guards the ordering.
- `mock_handler_report_appends_use_the_shared_report_helpers` - structural
  test in `test-harness/tests/mock_report_race.rs`: no file under
  `mock_sidecar/handlers/` references `MOCK_SIDECAR_REPORT` or `OpenOptions`;
  report appends go through the locked `mod.rs` helpers. **Red on the current
  tree** (auth.rs and dispatch.rs direct appends).
- `wait_for_report_matches_only_newline_terminated_lines` - `cancel.rs` helper
  test: unterminated or partial last lines never match; complete `\n`/`\r\n`
  lines match.
- `cancel_during_exec_direct` and the other `cancel.rs` tests keep their
  existing HY008 / session-survives assertions unchanged; `wait_for_report` now
  requires a newline-terminated line.

## Target contract

- Every mock report append — `request <name>`, connection-string lines,
  `auth ...` lines (`record_auth`), `prepare`, `free_stmt`, `free_cursor`, and
  the existing `report_line`/`record_connection_string` lines — goes through
  the process-global `REPORT_LOCK` and writes the whole line (line plus
  newline) while holding the guard. No handler reads `MOCK_SIDECAR_REPORT` or
  opens the report file itself; `mod.rs` exposes the locked helpers (for
  example `report_line`, plus a multi-line helper for `record_auth`), or
  `handlers` calls `append_report_line(path, line)` with the env path supplied
  from `mod.rs`.
- Report line formats and which calls emit them are unchanged.
- `dispatch` writes the `request <name>` line before it enters any hold,
  including the `cancel-exec-direct` hold.
- `wait_for_report` in `test-harness/tests/cancel.rs` matches only complete,
  newline-terminated lines.
- No ODBC behavior, wire protocol, baseline, capture, or conformance change.

## Replay plan

- No `ScenarioDefinition`, `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry is
  added or removed: there is no captured ODBC behavior in this task.
- Classification: host-only tooling (`replay: none`, `portability: host`).
  No SQL Server capture, no baseline JSON, no deviation entry.
- Per-scenario outcome: the two red tests above go green after the coder's
  fix; the ordering and newline-helper tests stay green; the existing mock,
  `mock_report_race`, `cancel`, and full suite stay green.

## Conflicts / pending

- None. The fix is confined to the mock sidecar report helpers and the
  `cancel.rs` wait predicate; no reference or capture conflict.
