# 0032 — Sidecar launch stderr diagnostics

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/launcher.rs`, `sdk/src/error.rs`
- **Date:** 2026-12-20
- **Deciders:** project owner (direction), task architect (design)
- **Related:** ADR 0021 (sidecar launch), ADR 0008 (TLS, token delivery, secret
  redaction, no inherited-handle bootstrap), ADR 0007 (gRPC-only transport,
  failure mapping), `docs/test-specs/phase-7/launch-failure-diagnostics.md`,
  `docs/user/grpc-deployment.md`, `docs/developer/sidecar-guide.md`,
  `sdk/src/launcher.rs`, `sdk/src/error.rs`, `sdk/src/platform.rs`,
  `sdk/src/trace.rs`
- **Supersedes:** the stderr-inheritance clauses of ADR 0021 decision 3 step 2
  ("stdout and stderr stay inherited, so sidecar logs remain visible and a full
  output pipe buffer cannot deadlock it" and "inherited stdout and stderr
  handles still work when the parent has them"), the Consequences bullet "The
  child inherits the host's stdout and stderr" (the rest of that bullet — stdin
  is the launch-material pipe, the host redirect owns the destination, the
  driver adds no log file — stays true), and the stderr rationale in ADR 0021's
  port-0 alternative ("the host does not read the child's stderr (no pipes)");
  the endpoint remains the only readiness signal, so that alternative's
  decision still stands. Everything else in ADR 0021 stays in force; ADR 0021
  is not rewritten in place.
- **Wire impact:** none. No proto field, capability bit, or `PROTOCOL_VERSION`
  change; no sidecar, installer, or test-data change.
- **Grill:** required — [notes](grill-notes/0032-sidecar-launch-stderr-diagnostics-grill-notes.md)

## Context

On 2026-12-20 the project owner installed flex-odbc in launch mode
(`SidecarLaunchExecutable = java.exe`, `SidecarLaunchArgs = -jar "<jar>"`) and
clicked Test on the `test` DSN in ODBC Administrator. The setup dialog showed
only:

```text
Connection failed: the launched sidecar did not become ready after 3 attempts
```

Local diagnosis found the configured jar path pointed into a deleted worktree,
and the jar was built before #739. The child exited at argument parsing with
stderr `--launch-material-stdin requires a value` and exit code 2. Rebuilding
the jar made launch mode connect, so the launcher was correct; the failure was
diagnostic blindness.

Two properties caused it:

- ADR 0021 decision 3 spawns the child with stdin the launch-material pipe and
  stdout and stderr inherited (`sdk/src/platform/windows.rs:441-445`). In a GUI
  host (`odbcad32.exe` or the setup DLL, which spawn with `CREATE_NO_WINDOW`)
  the inherited stderr has no console or redirect to land in, so the child's
  explanation is lost.
- The launcher never sees the child's stderr. `acquire` retries an early exit
  up to `MAX_LAUNCH_ATTEMPTS = 3` (`sdk/src/launcher.rs:424-433`) and returns
  `LaunchError::NotReady { attempts }` (`sdk/src/error.rs:385-386`); an
  already-running child that exits maps to `LaunchError::ChildExited`
  (`sdk/src/error.rs:379-380`). `fail_launch` (`sdk/src/launcher.rs:649-664`)
  terminates and reaps without reading any output. The setup dialog's Test path
  returns the `LaunchError` Display through `HostConnectionTester::test`
  (`sdk/src/odbc/setup_glue.rs:339-361`, error branch at `:345-347`), and
  `SQLAllocHandle(ENV)` logs `flex-odbc: SQLAllocHandle(ENV) failed: {error}`
  (`sdk/src/odbc/ffi/allocation.rs:91`), so both surfaces carry only the generic
  text.

Inheritance was chosen so sidecar logs stay visible and no output pipe can fill
and deadlock the child. The cost is that the driver cannot report why a child
exited. Capturing stderr reintroduces the pipe-buffer deadlock risk unless the
host drains the pipe continuously; and once the host re-emits child output, the
host must keep its own minted material out of the diagnostic and the mirror.

## Decisions

### 1. Capture stderr through a drained pipe; stdout stays inherited

At each spawn the host creates the child with stdin the launch-material pipe
(unchanged, ADR 0021 decision 9), **stdout inherited** (unchanged), and **stderr
a pipe** owned by the host. Port choice, the attempt cap, the per-child SPKI
pin, `CREATE_NO_WINDOW`, the working directory, the verbatim arguments, and the
Job Object are unchanged.

- Immediately after the spawn (before the stdin write), a dedicated reader
  thread takes the child's stderr read end and drains it for the child's whole
  lifetime: it reads chunks of at most 4096 bytes, retries `Interrupted`, and
  runs until EOF. A child that writes more than the pipe buffer therefore cannot
  block on stderr.
- The reader never blocks on the host's stderr. It offers redacted chunks to a
  bounded mirror queue (16 chunks); a dedicated mirror thread drains the queue
  to the host's stderr. When the queue is full the chunk is dropped from the
  mirror only: the tail still receives it and the pipe keeps draining.
- The mirror writes each chunk through its own duplicated host-stderr handle,
  not through the process-wide Rust `stderr()` lock that `crate::trace::warn`
  takes (`sdk/src/trace.rs:22-23`), so a slow or blocked mirror write does not
  serialize the failure diagnostic behind it. A host whose stderr write itself
  blocks still blocks any stderr write, including the diagnostic line, exactly
  as any other host stderr diagnostic does; the reader, the child, and the pipe
  drain never wait on it.
- Captured bytes are mirrored to the host's stderr, so sidecar logs remain
  visible to an operator or a redirected host log — the property ADR 0021
  wanted from inheritance.
- On finish (a failed attempt, idle stop, or teardown) the launcher has one
  shared 2-second drain budget: it waits for the reader to reach EOF until the
  deadline, then waits for the mirror to drain until the same deadline, then
  snapshots the tail. At the bound a still-blocked reader or mirror is detached
  rather than joined past the bound; the residual thread and read end live until
  the descendant closes stderr or the host exits, and the thread's token copy
  clears when it exits. `pin_module(PinSite::Launcher)` runs before the reader
  and mirror threads start on every spawn, so a detached thread never runs
  unmapped host code.
- The launch material stays stdin-only: no material is placed on the command
  line, in the environment, or on disk. Stdout stays inherited because stdout
  carries no protocol traffic and no logs, and the endpoint remains the only
  readiness signal (ADR 0008 decision 10; no inherited-handle bootstrap is
  introduced).

### 2. Redact host material before the tail and the mirror

Because the host captures and re-emits child output, the host owns the guarantee
that its own minted material never appears in a diagnostic or log line, even if
a child echoes its stdin (which carries the certificate PEM, key PEM, and
token). A streaming redactor runs on the raw stderr bytes before either the tail
ring or the mirror queue:

- every occurrence of the host-minted token's exact bytes (the 43-character
  unpadded base64url string from `LaunchMaterial`) becomes `[redacted-token]`,
  including an occurrence split across read chunks. The matcher holds back at
  most `token.len() - 1` trailing bytes that are a token prefix; when the held
  prefix terminates (a mismatch or EOF) and is at least 16 characters long it is
  replaced with `[redacted-token]`, and a shorter prefix is flushed unchanged.
  A near-complete token therefore never leaks into the tail or the mirror.
- every PEM block becomes one `[redacted-pem]` at the block's position:
  `-----BEGIN ` starts a block, and all bytes through the matching `-----END `,
  its label, and the closing `-----` are suppressed; an unterminated block
  suppresses through EOF and still yields one marker; text that does not start
  a block (for example `-----BEGINNING`) passes through unchanged;
- the redactor holds its copy of the token in a zeroizing buffer that is never
  formatted or logged and is cleared on drop.

The guarantee is precise: exact contiguous token bytes and literal PEM blocks
are redacted. A child that transforms the material (line-wraps or encodes the
token, or prints the certificate or key body without its PEM markers) is out of
scope; sidecars log stderr text and startup errors, not their stdin bytes. The
host's own diagnostic fields (executable, configured arguments, exit code) never
contain material.

### 3. Exit code and a bounded, sanitized tail in `LaunchError`

`LaunchError::ChildExited` and `LaunchError::NotReady` carry the child's exit
code and the captured stderr tail; `PinMismatch` and `Timeout` are unchanged and
no variant is added:

```rust
pub enum LaunchError {
    ChildExited { exit_code: Option<i32>, tail: String },
    PinMismatch,
    NotReady { attempts: u32, exit_code: Option<i32>, tail: String },
    Timeout { timeout_ms: u128 },
}
```

- `exit_code` is `Some(code)` when the host observed the child exit on its own
  and the status carries an exit code; it is `None` when the host terminated the
  child (pin mismatch, readiness deadline, or fatal error) or when no status is
  available. On Windows `ExitStatus::code()` is always `Some`; an exception
  termination surfaces as a negative `i32` (for example `0xC0000005` as
  `-1073741819`) and is displayed in decimal. The host checks `try_wait()`
  before terminating, so a child that already exited keeps its code. `NotReady`
  carries the last failed attempt's exit code and tail; `ChildExited` carries
  the exited child's.
- A stdin write failure does not discard the diagnosis: the host checks
  `try_wait()` first. If the child has already exited (a fast argument-parse
  exit that closed its stdin before the write), the host keeps the child and its
  capture so the normal early-exit retry path reports the exit code and tail and
  emits the diagnostic line. Only when the child is still alive is the failure a
  local material write defect (`IM001`). A reader- or mirror-thread start failure
  is also a local host defect: the host terminates and reaps the child and
  returns a host-only `IM001` configuration error with a dedicated message, not
  a fabricated early exit.
- The tail ring keeps the newest 4096 redacted bytes. The snapshot decodes them
  with lossy UTF-8, removes every character for which `char::is_control()` is
  true except `\n` and `\t` (removed, not replaced, so CRLF becomes LF), keeps
  the newest 20 lines joined with `\n` without a trailing newline, and then
  keeps the newest whole characters that fit in 4096 bytes. The snapshot is
  idempotent and bounded: valid UTF-8, at most 4096 bytes, at most 20 lines, no
  control characters other than `\n` and `\t`, no raw token or PEM bytes.
- The Display prefixes are preserved and gain the exit code and optional tail:
  - `ChildExited`: `the launched sidecar exited before it became ready (exit code {code|unknown})`,
    then, only when the tail is non-empty, `; stderr:\n{tail}`.
  - `NotReady`: `the launched sidecar did not become ready after {attempts} attempts (exit code {code|unknown})`,
    then, only when the tail is non-empty, `; stderr:\n{tail}`.
  - `{code|unknown}` is the decimal `i32`, or `unknown` for `None`.
- The setup dialog Test path and `SQLAllocHandle(ENV)` need no logic change:
  they already render `error.to_string()`. For the owner's case the message
  becomes `the launched sidecar did not become ready after 3 attempts (exit
  code 2); stderr:\n--launch-material-stdin requires a value`.

### 4. One host diagnostic line per failed attempt

Whenever a launch attempt fails (each spawned attempt ending in early exit, pin
mismatch, readiness-deadline expiry, or a fatal error, and an already-running
child reported as `ChildExited`), the launcher emits one line through
`crate::trace::warn` (the host's stderr by default; the `FLEX_ODBC_TRACE_FILE`
host-warning file channel when set, an operator-settable override):

```text
flex-odbc: launched sidecar failed: executable=<executable> args=<args> exit code=<code|unknown> stderr=<tail|(empty)>
```

`<executable>` is the configured `SidecarLaunchExecutable` path, `<args>` is the
configured `SidecarLaunchArgs` verbatim or `(none)` when absent, empty, or
whitespace-only (the host-appended `--bind` and `--launch-material-stdin` are
not part of the configured arguments), `<code|unknown>` is the exit code as
above, and `<tail|(empty)>` is the sanitized, redacted snapshot verbatim or
`(empty)`. The line never contains the token, the certificate PEM, the key PEM,
the framed payload, or any other launch material. It is emitted before the
error is returned, so both the allocation path and the setup dialog Test path
produce it. A shared `log_launch_failure(spec, exit_code, tail)` emitter serves
both `fail_launch` and the already-running `ChildExited` path (which uses a
non-consuming drain snapshot and the exited child's code). Idle stop and crash
replacement (`reap_exited`) finish the capture without emitting this line.

`fail_launch` is bound to the attempt that spawned the child (its minted
material or a spawn generation). A concurrent acquire that already replaced an
exited child is left untouched; the stale attempt reports no exit code and an
empty tail rather than killing or attributing the replacement's output.

### 5. Failure mapping is unchanged

ADR 0021 decision 4 stays in force; no new SQLSTATE is introduced. An early
exit or an exhausted attempt cap still fails the environment allocation, and a
connect entrypoint that relaunches after an idle stop still reports `08001`;
spawn failures, present-but-unusable launch values, and material mint, frame, or
stdin-write defects stay host-only `IM001`. ADR 0021's "the failed attempt is
invisible" means invisible to the application (no error, no SQLSTATE): each
failed attempt is now recorded on the host diagnostic line. Early exit and
pin-mismatch exhaustion carry the exit code and tail in the `LaunchError`
Display; a readiness-deadline expiry keeps `LaunchError::Timeout { timeout_ms }`
and its captured tail appears only on the host diagnostic line.

An older sidecar built before #739 rejects `--launch-material-stdin` at argument
parsing with a non-zero exit: the Java and Rust samples print
`--launch-material-stdin requires a value`, the C# sample prints
`unknown flag: --launch-material-stdin`. The host does not special-case the
message; it captures and surfaces it like any other early exit. The fix for that
case remains rebuilding the sidecar; the diagnostic now names the cause.

### 6. Implementation boundaries and tests

- `sdk/src/error.rs`: the two diagnostic-carrying variants and their Display;
  a host-only `IM001` configuration variant or reason for a stderr-capture
  start failure.
- `sdk/src/platform.rs`, `platform/windows.rs`, `platform/fallback.rs`:
  `spawn_child` returns the child, its stdin write end, and its stderr read end
  (`SpawnedChild { child, stdin, stderr }`) with stdin piped, stdout inherited,
  and stderr piped; `CREATE_NO_WINDOW`, the working directory, and `raw_arg`
  are unchanged; a helper reads an exited child's exit code without terminating
  it first; a duplicated stderr-handle writer for the mirror on Windows.
- `sdk/src/launcher.rs`: the reader and mirror threads, the streaming redactor,
  the bounded tail ring, a fallible capture start, `AttemptFailure`, a
  `fail_launch` bound to its attempt that returns the failed attempt's exit code
  and tail and logs the diagnostic line, the shared `log_launch_failure`
  emitter for the already-running path, the stdin-write early-exit rule, and
  entry state that holds the child with its capture. `pin_module` runs before
  any thread starts. Port choice, the attempt cap, the pin, the Job Object, and
  the idle rules are unchanged.
- `sdk/src/odbc/` and `sdk/src/setup_engine/`: no logic change; the Display
  flows through `error.to_string()` and the existing trace lines.
- Docs: `docs/user/grpc-deployment.md` (`docs/grpc-deployment.md` is a
  moved-page stub), `docs/developer/sidecar-guide.md`, `BUILD.md`, the
  `spawn_child` platform doc comment, and short superseded notes in the
  affected phase-7 specs.
- Tests: the unit and ABI tests frozen in
  `docs/test-specs/phase-7/launch-failure-diagnostics.md`, including a child
  that writes a marker to stderr and exits non-zero, a child that writes more
  than a pipe buffer to stderr and still becomes ready, the bounded tail's
  newest-bytes/line and control-character rules, redaction of the host-minted
  token and PEM blocks in the tail, the mirror, and the diagnostic (including a
  near-complete token prefix terminated by a newline or EOF), the shared drain
  budget, the attempt-bound `fail_launch` under a concurrent acquire, the
  fast-exit stdin-write path, and the module pin for a spawn with no idle
  timeout. No baseline scenario, capture, `REQUIRED_SCENARIOS`, or replay
  change.
- Out of scope: the wire protocol, `proto/`, sidecars, `installer/`, test-data
  baselines, and any setup-dialog behavior change.

## Consequences

**Positive.** A failed launch now explains itself: the exit code and the tail
of the child's stderr reach the `LaunchError` Display, the host diagnostic line,
and the setup dialog Test message. Sidecar logs remain visible through the
mirror, a full stderr pipe cannot deadlock the child, the host-minted token and
PEM blocks are redacted before they reach the tail, the mirror, or a log line,
and the launch material stays stdin-only. No wire, SQLSTATE, configuration, or
sidecar change.

**Negative and risks.**

- The host now owns a pipe and two short-lived threads (reader and mirror) per
  launched child for its lifetime. Each finish has one shared 2-second drain
  budget (up to 6 seconds across three attempts, under the default 10-second
  readiness deadline); a lingering descendant that holds stderr open leaves the
  detached reader thread and read end alive until it closes stderr or the host
  exits.
- The mirror queue is bounded: a host that cannot drain stderr quickly loses
  mirror chunks, though the tail still keeps the newest 4096 bytes. A host whose
  stderr write itself blocks blocks the diagnostic line as any stderr write
  does.
- The tail is a diagnostic aid, not a log: truncation to 4096 bytes and 20 lines
  and control-character stripping can drop context (ANSI sequences, progress
  bars, and non-UTF-8 bytes, which become U+FFFD).
- The streaming redactor adds bounded per-chunk work on the stderr path, and a
  child that echoes its material to stderr gets a redacted mirror rather than
  its raw bytes (intended). Only exact contiguous token bytes and literal PEM
  blocks are redacted; transformed encodings (line-wrapped or encoded tokens,
  bare certificate or key bodies) are out of scope.
- Pre-#739 sidecars still fail; the cause is now visible, not repaired.
- Windows-only, like the host.

## Alternatives considered

- **Keep stderr inherited (status quo).** Rejected: a GUI host or the setup DLL
  loses the child's only explanation, which is the reported failure.
- **Capture both stdout and stderr.** Rejected: stdout carries no protocol
  traffic and no logs; keeping it inherited avoids a second pipe and preserves
  any host redirect a sidecar might use.
- **Redirect stderr to a log file.** Rejected: ADR 0021 keeps the driver free
  of log files, and a file does not reach the setup dialog message or the
  `LaunchError` Display.
- **Buffer stderr without a bound.** Rejected: a chatty sidecar could grow the
  host process without limit.
- **Read stderr only after the child exits.** Rejected: a child that fills the
  pipe before exiting or becoming ready deadlocks before the host reads it.
- **Mirror raw child bytes without redaction.** Rejected: a child that echoes
  its stdin would leak the host-minted token and PEM into the host's own log.
- **Keep the generic `NotReady { attempts }` and rely on inherited stderr.**
  Rejected: that is the failure this ADR fixes.
- **Use stderr as a readiness bootstrap.** Rejected: the endpoint is the only
  readiness signal (ADR 0008 decision 10); a log line is not a protocol.

## References

- ADR 0021 — optional host-side sidecar launch; this ADR supersedes only its
  stderr-inheritance clauses and the port-0 stderr rationale.
- ADR 0008 — TLS, token delivery, secret redaction, and the no-inherited-handle
  bootstrap decision.
- ADR 0007 — gRPC-only transport and the launch failure mapping.
- `docs/test-specs/phase-7/launch-failure-diagnostics.md` — the frozen
  diagnostic contract and required regression tests.
- `sdk/src/launcher.rs`, `sdk/src/error.rs`, `sdk/src/platform.rs`,
  `sdk/src/platform/windows.rs`, `sdk/src/trace.rs` — the host launch path.
- `docs/user/grpc-deployment.md` and `docs/developer/sidecar-guide.md` —
  operator and sidecar documentation.
