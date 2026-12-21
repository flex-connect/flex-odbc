# Sidecar launch failure diagnostics (Phase 7)

A launched sidecar that exits before it becomes ready is currently reported as
`the launched sidecar did not become ready after 3 attempts` with no reason,
and its stderr is inherited, so a GUI host (`odbcad32.exe`, the setup DLL with
`CREATE_NO_WINDOW`) loses the child's message. This task captures the child's
stderr through a drained pipe, bounds and sanitizes a redacted tail, includes
the child's exit code and tail in the launch failure, mirrors the redacted
stderr to the host's stderr, and logs the executable, configured arguments,
exit code, and tail. It changes the host launch path only: no wire, proto,
sidecar, installer, or baseline change, and no new SQLSTATE.

This spec supersedes the inherited-stderr statements of
[`sidecar-launch-idle-stop.md`](sidecar-launch-idle-stop.md) (ADR 0021
decision 3 step 2 and its Consequences bullet); the replacement decision is
ADR 0026. ADR 0021 is not rewritten.

## Reference

This is not an ODBC entrypoint. There is no Microsoft ODBC reference page to
fetch, no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS`
change, and no replay. The normative sources are:

- the task contract below;
- ADR 0021 decisions 3, 4, 5, and 9 (`docs/adr/0021-sidecar-launch.md`);
- `docs/user/grpc-deployment.md`, "Host-launched sidecar" (spawn, readiness,
  failure mapping) and "Failure SQLSTATEs" (`docs/grpc-deployment.md` is a
  moved-page stub pointing there; do not edit it);
- `docs/developer/sidecar-guide.md` launch-mode section and `BUILD.md` launch
  mode;
- the current host code: `sdk/src/launcher.rs`, `sdk/src/error.rs`,
  `sdk/src/platform.rs`, `sdk/src/platform/windows.rs`,
  `sdk/src/platform/fallback.rs`, `sdk/src/odbc/setup_glue.rs`,
  `sdk/src/odbc/ffi/allocation.rs`, `sdk/abi-tests/tests/launch.rs`.

## Reference digest

Verbatim from the sources above. Do not paraphrase.

### Task contract (verbatim)

> Owner-reported manual-test failure (2026-12-20): after installing flex-odbc
> in launch mode (`SidecarLaunchExecutable = java.exe`, `SidecarLaunchArgs =
> -jar "<jar>"`) and clicking Test on the "test" DSN in ODBC Administrator, the
> setup dialog showed "Connection failed: the launched sidecar did not become
> ready after 3 attempts" with no reason. Local diagnosis: the configured jar
> path pointed into a deleted worktree, and the jar itself (both the worktree
> copy and `samples/java-sample/target/java-sidecar.jar`) was built 2026-12-15,
> before #739; the child exited at argument parsing with stderr
> `--launch-material-stdin requires a value` and exit code 2. The host spawns
> the child with inherited stderr (ADR 0021 decision 3), so in a GUI host
> (`odbcad32.exe` / the setup DLL with `CREATE_NO_WINDOW`) the message is lost,
> and `sdk/src/launcher.rs` collapses three early exits into
> `LaunchError::NotReady { attempts: 3 }`. Rebuilding the jar with `mvn package`
> makes launch mode connect, confirming the launcher itself is correct and the
> failure is diagnostic blindness.

Deliverables, verbatim:

> 1. Supersede the stderr-inheritance part of ADR 0021 decision 3 with a new
>    ADR (next free number; 0026 is free; grill required; do not rewrite 0021):
>    the host captures the launched child's stderr through a pipe drained by a
>    dedicated reader thread into a bounded tail buffer (a full pipe must never
>    deadlock the child), and mirrors the captured bytes to the host's stderr
>    so sidecar logs stay visible; stdout stays inherited; material stays
>    stdin-only.
> 2. Include the child's exit code and bounded, sanitized stderr tail (for
>    example the last 4 KiB / last 20 lines, control characters stripped) in
>    `LaunchError::ChildExited` and `LaunchError::NotReady`, and log the
>    executable, configured arguments (no material), exit code, and tail to
>    host stderr. Launch material (certificate, key, token) is stdin-only and
>    must never appear in any diagnostic or log line.
> 3. Regression tests the frozen spec names: a child that writes a marker to
>    stderr and exits non-zero fails environment allocation with a message
>    containing the exit code and the marker; a child that writes more than a
>    pipe buffer to stderr and still becomes ready connects without deadlock;
>    the bounded tail keeps the newest bytes and strips control characters; the
>    host-minted token never appears in a failure diagnostic.
> 4. Update the docs that describe inherited stderr
>    (`docs/developer/sidecar-guide.md`, `docs/user/grpc-deployment.md`,
>    `BUILD.md` as applicable), and note that an older sidecar built before
>    #739 exits with the `--launch-material-stdin` message, which the new
>    diagnostic now surfaces.

### ADR 0021 decision 3, spawn step 2 (verbatim; stderr sentence superseded by ADR 0026)

> 2. Choose a free loopback port (decision 8), append `--bind 127.0.0.1:<port>`
>    to `SidecarLaunchArgs`, and create the child with the executable quoted as
>    the first command-line token, the configured args plus the host's bind and
>    material flags appended verbatim, the host environment inherited, and the
>    child's current directory set to the executable's directory. The host
>    creates one stdin pipe for the launch
>    material (decision 9) and closes its write end after the framed payload;
>    stdout and stderr stay inherited, so sidecar logs remain visible and a full
>    output pipe buffer cannot deadlock it. The child is created with
>    `CREATE_NO_WINDOW` (`0x08000000`), so a GUI host (for example `odbcad32.exe`
>    or ODBC Test) launching a console sidecar such as `java.exe` creates no
>    console window; inherited stdout and stderr handles still work when the
>    parent has them.

### ADR 0021 decision 4, failure mapping (verbatim; unchanged)

> | Condition | Result |
> |---|---|
> | No launch values | Operator-started behavior, unchanged. |
> | Launch values present but unusable (relative/missing executable, args setting `--bind`/`-bind` or containing `{port}`, unparseable timeout) | Host-only environment; `IM001` on the connect entrypoints. |
> | Minting the launch material fails (certificate generation, framing) or writing it to the child's stdin fails | Host-only environment; `IM001` on the connect entrypoints; no secret appears in the diagnostic. |
> | The launched listener presents a certificate whose pinned key does not match the minted one | The host draws a new port, mints fresh material, and respawns within `SidecarLaunchTimeoutMs` and the attempt cap; the failed attempt is invisible. Exhausting the attempts fails the allocation as `08001`, never via the system store. |
> | The chosen port is taken before the child binds | The host chooses another port and retries within the readiness deadline; the failed attempt is invisible to the application. |
> | Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
> | Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |
> | Child exits after the session is established | `08S01`, transport down, as today. |
> | Child exits during `free_env` teardown | Ignored. |
> | Idle stop with no connected connection | Not a failure. The next sidecar-backed call relaunches and reopens; a failed relaunch uses the rows above. |
> | Idle stop while a connection is connected | Cannot occur: the timer requires zero connected connections. |
>
> No new SQLSTATE is introduced. A launch failure is never reported as a data
> error on a statement.

### ADR 0021 decision 5, no-secret bullet (verbatim)

> - No secret is placed on the command line, in the environment, or on disk in
>   launch mode: the host mints the token, certificate, and key per spawn, holds
>   them in redacted, zeroizing buffers, writes the framed payload to the
>   child's inherited stdin pipe, and zeroizes the buffers after the write
>   (decision 9). `SidecarLaunchArgs` is configuration, not a credential
>   channel, and carries no material path.

### ADR 0021 decision 9 (verbatim, relevant paragraphs)

> It appends `--bind 127.0.0.1:<port>` and the bare flag
> `--launch-material-stdin` to `SidecarLaunchArgs`, writes exactly three
> length-prefixed blocks to the child's stdin — the certificate PEM (leaf
> first), the private-key PEM, and the token, each a 4-byte little-endian length
> followed by that many bytes — and then closes the write end. The framing is
> the sidecar contract frozen in
> `docs/test-specs/phase-7/launch-material-channel.md`; the payload is a few
> KiB, below the pipe buffer, so the write does not wait on the child reading.
> The child reads stdin to EOF before it binds.
>
> The material is held in redacted, zeroizing `Secret` buffers and is zeroized
> after the write. No secret is written to disk, placed on the command line, or
> put in the environment. The host keeps only the token it must present as
> `authorization: Bearer` metadata and the leaf's SPKI SHA-256 pin for that
> child, in the launcher's per-child state; the private key is dropped after the
> write.
>
> The child must accept the bare flag. The Rust server SDK and the Rust, C#, and
> Java samples do; the mock sidecar gains it for the ABI tier. A sidecar that
> does not accept the flag exits at argument parsing, which surfaces as an early
> exit and a failed allocation, exactly like any other unusable executable.

### ADR 0021 Consequences bullet (verbatim; superseded by ADR 0026)

> - The child inherits the host's stdout and stderr; stdin is the launch-material
>   pipe. A host that redirects stderr owns the sidecar's log destination; the
>   driver adds no log file.

### `docs/user/grpc-deployment.md`, "Host-launched sidecar" (verbatim)

> - **The host owns the material.** At each spawn the host mints a random
>   32-byte bearer token, an ephemeral self-signed server certificate (SAN
>   `127.0.0.1`) and its key. It appends `--bind 127.0.0.1:<port>` and the bare
>   flag `--launch-material-stdin` to `SidecarLaunchArgs`, writes the three
>   length-prefixed blocks (certificate PEM, key PEM, token) to the child's
>   stdin, and closes the write end. No secret is written to disk, placed on the
>   command line, or put in the environment; the material is held in zeroizing
>   buffers and the private key is dropped after the write. The launcher keeps
>   only the token and the certificate pin for that child. A relaunch mints
>   fresh material.

> - **Spawn and readiness.** The executable is quoted as the first command-line
>   token and the configured args plus the host's bind and material flags are
>   appended; the host environment is
>   inherited, the child's current directory is the executable's directory,
>   stdin is the launch-material pipe (stdout and stderr are inherited), and the
>   child joins the process-wide kill-on-close Job Object so it dies with the
>   host. A nesting refusal is reported on stderr and is not fatal. The host
>   writes the framed payload, closes stdin, and then dials the chosen port,
>   retrying connection-level failures until `SidecarLaunchTimeoutMs`
>   (absent/empty `10000`, `0` disables); it stops retrying if the child exits.
>   A pinned-certificate mismatch is recorded explicitly and is a failed
>   attempt: the host terminates the child, draws a new port, mints fresh
>   material, and respawns, bounded by the deadline and the attempt cap. A
>   bounded 2 s readiness settle covers a listener that has not finished its TLS
>   startup; any other handshake failure is fatal. There is no system-store
>   fallback (the settle is recorded in `docs/deferred.md`).

> - **Failure mapping.** A crash or early exit of a live process is `08S01` and is
>   not respawned under that environment; a new environment may launch a
>   replacement. A child that exits before readiness, a pin mismatch that
>   exhausts the attempt cap, or a missed deadline fails the environment
>   allocation as `08001`, with details on stderr. A local material mint, frame,
>   or stdin-write defect is `IM001`.

> - Troubleshoot from the sidecar's stderr. A TLS or authentication failure is
>   summarized by category; secrets are never logged.

## Behavior rule

**Diagnostic contract (ADR 0026).** The host launches the sidecar with the
executable quoted as the first command-line token, the configured arguments
plus the host-owned `--bind 127.0.0.1:<port>` and `--launch-material-stdin`
appended verbatim, the host environment inherited, the current directory set to
the executable's directory, `CREATE_NO_WINDOW` (`0x08000000`), stdin a pipe
carrying only the framed launch material (closed after the write), **stdout
inherited**, and **stderr a pipe** owned by the host. No shell, no expansion,
and no change to the port choice, the attempt cap (`MAX_LAUNCH_ATTEMPTS = 3`),
the per-child SPKI pin, the Job Object, or the wire protocol.

**Capture and drain.** Immediately after `CreateProcess` returns (before the
stdin write), the launcher starts a dedicated stderr reader thread that owns the
child's stderr read end and a dedicated mirror thread that writes redacted
bytes to the host's stderr (`std::io::stderr()`). The reader thread runs for the
child's whole lifetime, so a chatty child never fills the pipe and blocks; it
must never block on the host's stderr or on the mirror. The reader:

1. reads chunks of at most `STDERR_READ_CHUNK_BYTES` (4096) bytes, retrying
   `Interrupted`, until EOF;
2. feeds each chunk through the streaming redactor (below), so raw material
   bytes never enter the tail ring or the mirror queue;
3. pushes the redacted bytes into the bounded tail ring (newest
   `STDERR_TAIL_MAX_BYTES` = 4096 bytes retained);
4. offers the redacted chunk to the mirror queue with a non-blocking send; the
   queue holds at most `STDERR_MIRROR_QUEUE_CHUNKS` (16) chunks, and when it is
   full the chunk is dropped from the mirror only (the tail still receives it
   and the pipe keeps draining).

The mirror thread drains the queue in order and writes each chunk to the host's
stderr (locking stderr per chunk); write errors are ignored. A blocked or
missing host stderr never stalls the reader thread, the child, or the failure
path. On `finish()` (failure, idle stop, or teardown), the launcher waits up to
`STDERR_DRAIN_TIMEOUT` (2 s) for the reader to reach EOF, waits up to
`STDERR_DRAIN_TIMEOUT` for the mirror thread to drain, then snapshots the tail;
a lingering descendant that holds stderr open cannot wedge the failure path
(the snapshot is still returned). `reap_exited`, idle stop, and crash
replacement take and finish the capture with the child without logging a
launch failure.

**Redaction (before the tail ring and the mirror).** The redactor is a
streaming matcher over the raw stderr bytes:

- Every occurrence of the host-minted token's exact bytes (the 43-character
  unpadded base64url string from `LaunchMaterial`) is replaced with
  `[redacted-token]`. A token split across read chunks is still replaced: the
  matcher holds back at most `token.len() - 1` trailing bytes that are a
  prefix of the token and flushes them unchanged at `finish()` if they do not
  complete a token.
- Every PEM block is replaced with one `[redacted-pem]` marker at the block's
  position: `-----BEGIN ` (with the trailing space) starts a block; all bytes
  through the next `-----END ` plus the following label and the next `-----`
  (inclusive) are suppressed; an unterminated block suppresses through EOF and
  still yields one `[redacted-pem]`. Marker prefixes and terminators split
  across chunks are matched. Text that does not contain `-----BEGIN ` (for
  example `-----BEGINNING`) passes through unchanged. This covers a child that
  echoes its stdin (the framed certificate PEM, key PEM, and token) to stderr.
- The redactor's copy of the token is held in a zeroizing buffer, never
  formatted or logged, and cleared on drop.

**Bounded tail and sanitization.** The tail ring keeps the newest
`STDERR_TAIL_MAX_BYTES` (4096) redacted bytes (bytes older than that are
dropped). `snapshot()` produces the `tail: String`:

1. decode the retained bytes with `String::from_utf8_lossy` (invalid sequences
   become U+FFFD);
2. remove every character for which `char::is_control()` is true except `\n`
   and `\t` (removed, not replaced; this removes NUL, BEL, ESC, BS, CR, DEL,
   and C1 controls; CRLF becomes LF);
3. split on `\n`; a single trailing newline does not count as an extra line;
   keep the newest `STDERR_TAIL_MAX_LINES` (20) lines and join them with `\n`
   (no trailing newline; empty input gives the empty string);
4. if the joined text is longer than `STDERR_TAIL_MAX_BYTES` bytes (possible
   after lossy decoding, where one invalid byte becomes the 3-byte U+FFFD), keep
   the newest whole characters that fit in 4096 bytes.

The snapshot is idempotent and bounded: valid UTF-8, at most 4096 bytes, at
most 20 lines, no control characters other than `\n` and `\t`, no raw token or
PEM bytes.

**Exit code.** `exit_code: Option<i32>`: `Some(code)` when the host observed the
child exit on its own and its status carries an exit code (`Child::try_wait()`
status `.code()`); `None` when the host terminated the child (`terminate_child`
after a pin mismatch, readiness deadline, or fatal error), when the status has
no code (terminated by a signal/exception), or when no status is available. The
host checks `try_wait()` before terminating, so a child that already exited
keeps its code. `NotReady` carries the last failed attempt's exit code and
tail; `ChildExited` carries the exited child's exit code and tail.

**Error shapes and Display (`sdk/src/error.rs`).** No new variant is added:

```rust
pub enum LaunchError {
    ChildExited { exit_code: Option<i32>, tail: String },
    PinMismatch,
    NotReady { attempts: u32, exit_code: Option<i32>, tail: String },
    Timeout { timeout_ms: u128 },
}
```

Exact `Display` (the existing prefixes are preserved):

- `ChildExited`: `the launched sidecar exited before it became ready (exit code {code|unknown})`,
  then, only when `tail` is non-empty, `; stderr:\n{tail}`.
- `NotReady`: `the launched sidecar did not become ready after {attempts} attempts (exit code {code|unknown})`,
  then, only when `tail` is non-empty, `; stderr:\n{tail}`.
- `PinMismatch` and `Timeout` are unchanged.
- `{code|unknown}` is the decimal `i32`, or the literal `unknown` for `None`.
- `SidecarError::Launch` keeps `could not start the sidecar process: {0}`;
  `EstablishFailure::Launch` keeps `{0}` (the `LaunchError` Display).

**Host diagnostic log.** Whenever a launch attempt fails (each spawned attempt
that ends in early exit, pin mismatch, readiness-deadline expiry, or a fatal
error on the spawned child, and an already-running child reported as
`ChildExited`), the launcher emits one diagnostic through `crate::trace::warn`
(host stderr by default; the `FLEX_ODBC_TRACE_FILE` test hook when set):

```text
flex-odbc: launched sidecar failed: executable=<executable> args=<args> exit code=<code|unknown> stderr=<tail|(empty)>
```

- `<executable>` is the configured `SidecarLaunchExecutable` path
  (`spec.executable.display()`), unquoted.
- `<args>` is the configured `SidecarLaunchArgs` verbatim, or `(none)` when
  absent, empty, or whitespace-only. The host-appended `--bind` and
  `--launch-material-stdin` are not part of the configured arguments.
- `<code|unknown>` is the exit code as above.
- `<tail|(empty)>` is the sanitized, redacted snapshot verbatim (embedded
  newlines are kept), or `(empty)` when the tail is empty.
- The line never contains the token, the certificate PEM, the key PEM, the
  framed payload, or any other launch material. `reap_exited` (crash
  replacement) and idle stop do not emit this line.

**Failure mapping (unchanged SQLSTATEs).** ADR 0021 decision 4 stays in force;
no new SQLSTATE is introduced. `SQLAllocHandle(SQL_HANDLE_ENV)` still returns
`SQL_ERROR` with a null handle when the environment allocation fails, and logs
`flex-odbc: SQLAllocHandle(ENV) failed: {error}` (the `LaunchError` Display,
now carrying the exit code and tail). The setup dialog's Test path
(`HostConnectionTester::test`) returns `TestOutcome::Failed { sql_state: None,
message: error.to_string() }`; with the new Display the dialog shows the exit
code and tail (for the owner's case: `the launched sidecar did not become ready
after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a
value`). A connect entrypoint that relaunches after an idle stop keeps `08001`
with the `LaunchError` message; launch values that are present but unusable,
spawn failures, and material mint/frame/stdin-write failures stay host-only
`IM001`. The launcher's diagnostic log line is emitted before the error is
returned, so both the allocation path and the setup dialog Test path produce
it.

**Older sidecar note.** A sidecar built before #739 does not accept
`--launch-material-stdin` and exits at argument parsing with stderr
`--launch-material-stdin requires a value` (exit code 2). The host does not
special-case the message; it captures and surfaces it like any other early
exit.

## API contract

- `sdk/src/error.rs`: `LaunchError` as above; `ChildExited` and `NotReady` carry
  `exit_code: Option<i32>` and `tail: String`; `Display` implemented to the
  exact strings above (a shared helper for the ` (exit code ...)` and
  `; stderr:\n...` suffixes is fine).
- `sdk/src/launcher.rs` constants:
  `STDERR_TAIL_MAX_BYTES: usize = 4096`,
  `STDERR_TAIL_MAX_LINES: usize = 20`,
  `STDERR_READ_CHUNK_BYTES: usize = 4096`,
  `STDERR_MIRROR_QUEUE_CHUNKS: usize = 16`,
  `STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(2)`,
  `REDACTED_TOKEN: &str = "[redacted-token]"`,
  `REDACTED_PEM: &str = "[redacted-pem]"`.
- `sdk/src/launcher.rs` seams (private; used by the unit tests in the same
  module):
  - `struct StderrTail` with `fn new() -> Self`, `fn push(&mut self, bytes: &[u8])`,
    `fn snapshot(&self) -> String` (the bounded sanitized tail of the redacted
    stream).
  - `struct StderrRedactor` with `fn new(token: &[u8]) -> Self`,
    `fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>)`,
    `fn finish(&mut self, out: &mut Vec<u8>)`.
  - `struct StderrCapture` with
    `fn start(stderr: ChildStderr, token: &[u8]) -> Self` (mirror to host
    stderr), `fn start_with_mirror(stderr: ChildStderr, token: &[u8], sink: Box<dyn Write + Send>) -> Self`
    (test seam), `fn snapshot(&self) -> String`,
    `fn snapshot_after_drain(&self) -> String` (bounded wait for EOF, then
    snapshot without consuming the capture), and `fn finish(self) -> String`
    (bounded drain, join/wait, snapshot). An already-running child reported as
    `ChildExited` uses `snapshot_after_drain` and `child_exit_code` without
    removing the entry; `fail_launch` uses `finish`.
  - `struct AttemptFailure { exit_code: Option<i32>, tail: String }`;
    `DialFailure::ChildExited(AttemptFailure)` (or a struct carrying it);
    `EntryState.child` holds the child together with its `StderrCapture`
    (for example `RunningChild { child: Child, stderr: StderrCapture }`);
    `Entry::fail_launch(&self) -> Option<AttemptFailure>` (takes the child and
    capture outside the lock, determines the exit code, terminates/reaps when
    the child is still alive, finishes the capture, logs the diagnostic line,
    records the entry gone); `spawn(spec, port)` returns the child, its
    `StderrCapture`, and the material (a struct or tuple) and starts the
    capture before writing stdin; a stdin-write failure terminates the child and
    finishes/drops the capture; a reader-thread start failure terminates and
    reaps the child, logs `flex-odbc: could not start the launch stderr reader:
    {error}`, and returns `LaunchError::ChildExited { exit_code: None, tail:
    String::new() }` (environment-allocation failure, decision 4; untested
    edge).
  - `fn launch_failure_diagnostic(spec: &LaunchSpec, exit_code: Option<i32>, tail: &str) -> String`
    returning the exact log line above without the trailing newline.
- `sdk/src/platform.rs`:
  `pub struct SpawnedChild { pub child: Child, pub stdin: ChildStdin, pub stderr: ChildStderr }`;
  `pub fn spawn_child(program: &Path, args: Option<&str>) -> Result<SpawnedChild, PlatformError>`
  with stdin piped, stdout inherited, stderr piped; `CREATE_NO_WINDOW`,
  `current_dir(program.parent())`, and `raw_arg` unchanged. Both
  `platform/windows.rs` and `platform/fallback.rs` implement the new signature
  (the fallback also pipes stderr); `platform.rs` re-exports `SpawnedChild` and
  adds a way to read the exit code of an already-exited child without
  terminating it first (for example `pub fn child_exit_code(child: &mut Child) -> Option<i32>`
  calling `try_wait()` and returning `status.code()`, `None` when still running
  or no code).
- `sdk/src/odbc/setup_glue.rs` and `sdk/src/odbc/ffi/allocation.rs` need no
  logic change: they already render the `LaunchError` Display (`error.to_string()`
  and the `SQLAllocHandle(ENV) failed: {error}` trace line). The setup dialog
  Test message is the `LaunchError` Display.

## Scenarios

Required regression tests, one per line. All are native Rust tests (Windows
host); none is a baseline scenario or replay case. Every wait is bounded and
every spawned child has a kill-and-reap drop guard.

### Unit tests (`sdk/src/error.rs`, `sdk/src/sidecar.rs`)

- `launch_error_display_includes_exit_code_and_stderr_tail` — `LaunchError::ChildExited { exit_code: Some(7), tail: "marker".into() }` Display equals `the launched sidecar exited before it became ready (exit code 7); stderr:\nmarker`; `ChildExited { exit_code: None, tail: String::new() }` equals `the launched sidecar exited before it became ready (exit code unknown)` (no `; stderr:` suffix); `NotReady { attempts: 3, exit_code: Some(2), tail: "boom".into() }` equals `the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\nboom`; `NotReady { attempts: 3, exit_code: None, tail: String::new() }` equals `the launched sidecar did not become ready after 3 attempts (exit code unknown)`; `PinMismatch` and `Timeout { timeout_ms: 1500 }` strings are unchanged.
- `establish_failure_launch_renders_the_launch_error_diagnostic` (`sdk/src/sidecar.rs` tests) — `EstablishFailure::Launch(LaunchError::NotReady { attempts: 3, exit_code: Some(2), tail: "--launch-material-stdin requires a value".into() }).to_string()` equals `the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value` (the setup dialog Test message); `SidecarError::Launch(...)` Display starts with `could not start the sidecar process: ` and ends with the same text.

### Platform tests (`sdk/src/platform.rs`)

- `spawn_child_inherits_stdout_and_pipes_stdin_and_stderr` (replaces `spawn_child_inherits_the_standard_handles`) — with ordinary inheritable files installed as the parent's STD_INPUT/STDOUT/STDERR, the probe child records: `stdin_type` is `FILE_TYPE_PIPE`; `stdout_type` is `FILE_TYPE_DISK` and `stdout_id` equals the parent stdout file's identity; `stderr_type` is `FILE_TYPE_PIPE` and `stderr_id` is `none`; the parent drops the returned `ChildStderr` (the probe writes nothing to stderr) and the probe exits successfully within the bounded wait. `spawn_child_quotes_the_program_and_keeps_args_verbatim`, `spawn_child_creates_no_console_window`, and `spawn_child_stdin_write_end_accepts_the_payload_and_closes` keep their existing assertions and are updated only for the `SpawnedChild` return (dropping the stderr read end).

### Launcher unit tests (`sdk/src/launcher.rs`)

- `stderr_tail_keeps_the_newest_bytes` — push `OLD-MARKER-` + 5000 `a`s + `-NEW-MARKER` into `StderrTail`; `snapshot()` has length exactly 4096, starts with `a`, ends with `-NEW-MARKER`, does not contain `OLD-MARKER`; pushing exactly 4096 bytes returns all 4096, and pushing 4097 bytes drops only the first byte.
- `stderr_tail_keeps_the_newest_twenty_lines` — push `line-01\n` through `line-25\n` (200 bytes); `snapshot()` equals `line-06\n...\nline-25` (20 lines, 19 newlines, no trailing newline), contains neither `line-05` nor `line-01`; push `one\ntwo\n` in a fresh tail; snapshot equals `one\ntwo` (a trailing newline is not an extra line); an empty tail snapshots to the empty string.
- `stderr_tail_strips_control_characters` — push `b"a\x00b\x07c\x1bd\x08e\x7ff\r\ng\th\x1b[31m"` then `[0xff, 0xfe]` and the UTF-8 C1 control `"\u{85}"`; `snapshot()` equals `"abcdef\ng\th[31m\u{FFFD}\u{FFFD}"` (NUL, BEL, ESC, BS, CR, DEL and C1 removed; LF and TAB kept; invalid bytes become U+FFFD).
- `stderr_tail_bound_holds_after_lossy_decoding` — push 4096 bytes of `0xff`; `snapshot().len()` is 4095 (1365 U+FFFD characters, the newest whole characters within 4096 bytes), all characters are U+FFFD, and the string is valid UTF-8 (`len() <= 4096`).
- `stderr_redactor_redacts_the_minted_token_across_chunks` — mint a real `LaunchMaterial`; feed a stream containing the token split into three pieces across `push` chunks surrounded by `before ` and ` after`, plus a 10-character prefix of the token followed by `!`; the output equals `before [redacted-token] after` followed by the 10-character prefix and `!` (flushed by `finish()`), contains `[redacted-token]` twice, and contains neither the token nor the token prefix as a full token; feeding the same token in one chunk and again immediately (twice) redacts both occurrences.
- `stderr_redactor_redacts_pem_blocks_across_chunks` — mint a real `LaunchMaterial` and take `frame()`; feed it in 7-byte chunks through `StderrRedactor`, then `finish()`; the output contains exactly two `[redacted-pem]` and one `[redacted-token]`, and contains none of `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY`, the certificate PEM text, the key PEM text, or the token; a stream `"before -----BEGIN PRIVATE KEY-----\nkeybytes"` without an END block yields `"before [redacted-pem]"` after `finish()` and no `keybytes`; `"-----BEGINNING text"` passes through unchanged.
- `stderr_capture_redacts_the_minted_token_in_tail_and_mirror` — copy `cmd.exe` into a temp dir (`launchable_cmd`), spawn it via `platform::spawn_child` with `/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & rem`, mint real `LaunchMaterial`, start `StderrCapture::start_with_mirror(spawned.stderr, material.token().expose().as_bytes(), Box::new(shared_sink))`, write `material.frame()` to `spawned.stdin`, drop stdin, wait for exit bounded (10 s, kill/reap drop guard), call `finish()`; assert the tail contains `[redacted-token]` and exactly two `[redacted-pem]`, and the tail and the sink bytes contain neither the token, `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY`, the certificate PEM, nor the key PEM.
- `failed_attempt_reports_exit_code_and_stderr_tail` — `Entry::new(LaunchSpec { executable: launchable_cmd(...), args: Some("/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem"), launch_timeout: Some(10 s), idle_timeout: None, sha256: None })`; `ensure_running(&[])` returns `Ensured::Spawned`; poll `child_has_exited()` up to 5 s; `fail_launch()` returns `AttemptFailure` with `exit_code == Some(7)` and `tail.contains("UNIT_MARKER")`; the tail does not contain the minted token; the entry is `Gone` with no child.
- `acquire_exhausted_attempts_reports_exit_code_and_marker` — `acquire(&plan(launchable_cmd(...), "acquire_exhausted_attempts_reports_exit_code_and_marker", "/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem", Some(10 s)))` with `test_roots()`; returns `Err(SidecarError::Launch(LaunchError::NotReady { attempts: 3, exit_code: Some(7), tail }))` with `tail.contains("UNIT_MARKER")` and `tail.len() <= 4096`; `error.to_string()` contains `did not become ready after 3 attempts (exit code 7); stderr:` and `UNIT_MARKER`; elapsed < 10 s.
- `launch_failure_diagnostic_names_executable_args_exit_code_and_tail` — `launch_failure_diagnostic(&spec, Some(7), "marker")` equals `flex-odbc: launched sidecar failed: executable=<exe path> args=<args> exit code=7 stderr=marker` for `spec.args = Some("--flag \"a b\"")`; `args: None` (and whitespace-only) renders `args=(none)`; `exit_code: None` renders `exit code=unknown`; an empty tail renders `stderr=(empty)`; the output never contains a token or PEM marker.
- Update `spawn_with_a_matching_sha256_pin_spawns` — destructure the new `spawn` return (child, capture, material), assert the child is running, then terminate the child and finish the capture.

### ABI tests (`sdk/abi-tests/tests/launch.rs`)

- `launch_early_exit_diagnostic_reports_exit_code_and_stderr_marker` — copy `cmd.exe` into a temp dir; fixture `DriverConfigFixture::launch_mode(&cmd, "/c more >nul & echo LAUNCH_STDERR_MARKER 1>&2 & exit /b 7 & rem")`, `set_timeouts(30_000, 0)`; `EnvGuard` sets `FLEX_ODBC_TRACE_FILE` to a temp file; `alloc(&library, SQL_HANDLE_ENV, null)` returns `SQL_ERROR` with a null handle in < 5 s (prompt, not the 30 s deadline); no bound port is reported; the trace file contains three `flex-odbc: launched sidecar failed:` lines (one per attempt), each with `executable=<cmd path>`, `args=/c more >nul & echo LAUNCH_STDERR_MARKER 1>&2 & exit /b 7 & rem`, `exit code=7`, and `stderr=` followed by `LAUNCH_STDERR_MARKER`; the trace contains `flex-odbc: SQLAllocHandle(ENV) failed: the launched sidecar did not become ready after 3 attempts (exit code 7); stderr:` followed by `LAUNCH_STDERR_MARKER`.
- `launch_echoed_launch_material_is_redacted_in_the_diagnostic` — copy `cmd.exe`; fixture args `/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & rem`; `EnvGuard` sets `FLEX_ODBC_TRACE_FILE`; `alloc(ENV)` returns `SQL_ERROR` with a null handle in < 15 s; the trace contains `[redacted-token]`, `[redacted-pem]`, `exit code 7`, and `SQLAllocHandle(ENV) failed:`; the trace contains none of `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY` (exact token absence is proved by `stderr_capture_redacts_the_minted_token_in_tail_and_mirror` with the real minted token).
- `launch_stderr_flood_does_not_deadlock_readiness` — copy `cmd.exe`; fixture args `echo FLOOD_START 1>&2 & (for /L %i in (1,1,1500) do @echo XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX 1>&2) & "<mock>" --bind-port-file "{port_file}" --exit-on-free-env`, `set_timeouts(20_000, 0)`; set `FLEX_ODBC_FLOOD_READY_FILE` to `fixture.dir()/helper.ready`; spawn the same ABI test binary re-exec'd as `--ignored --exact stderr_flood_helper` with stderr redirected to `fixture.dir()/host-stderr.txt`, under a kill-and-reap drop guard; wait for the helper's exit ≤ 20 s; assert exit status success, the ready file exists, the bind-port file reports exactly one port (the mock bound and the helper connected), the host-stderr file is non-empty and contains `FLOOD_START` (the mirror wrote captured bytes), and the helper did not time out. The `#[ignore]` helper `stderr_flood_helper` (returns immediately when `FLEX_ODBC_FLOOD_READY_FILE` is unset) loads the DLL, `alloc_pair`, `sql_connect` expecting `SQL_SUCCESS`, writes the ready file, `free_pair`, and exits 0.
- Existing `launch_early_exit_fails_allocation_promptly`, `launch_readiness_timeout_fails_allocation`, `launch_impostor_listener_is_rejected_without_fallback`, and the other launch ABI tests keep their assertions; they now exercise the captured and mirrored stderr path (the mock's listening line is still mirrored to host stderr).

## Expected outcomes

| Case | Call | Return / Result | Diagnostic | Notes |
|---|---|---|---|---|
| Early exit with marker (ABI, cmd wrapper) | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle, prompt | trace: 3 `launched sidecar failed` lines + `SQLAllocHandle(ENV) failed: ... after 3 attempts (exit code 7); stderr:\nLAUNCH_STDERR_MARKER` | no SQLSTATE (no handle); no bound port |
| Older sidecar pre-#739 (owner case) | setup dialog Test / `SQLAllocHandle(ENV)` | Test fails with message; ENV allocation fails | message `... after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value` | same path as any early exit; no special case |
| Echoed launch material | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | trace has `[redacted-token]` and `[redacted-pem]`, no PEM text | real token absence proved by the capture unit test |
| Stderr flood then ready | helper ENV + DBC + `SQLConnect` | `SQL_SUCCESS`, helper exits 0 | host stderr file non-empty, contains `FLOOD_START` | no deadlock; one port reported |
| Tail newest bytes | unit | snapshot 4096 bytes | newest marker kept, old dropped | exact boundary |
| Tail newest lines | unit | snapshot 20 lines, no trailing newline | oldest line dropped | 25 → lines 6..25 |
| Tail sanitization | unit | control chars removed, LF/TAB kept, invalid → U+FFFD | exact string | 4096-byte bound holds after lossy decode |
| Redactor token across chunks | unit | `[redacted-token]`, no token bytes | partial prefix flushed at finish | real minted token |
| Redactor PEM blocks | unit | two `[redacted-pem]`, one `[redacted-token]` | no BEGIN/END/labels/PEM bytes | unterminated block redacted to EOF |
| Failed attempt | unit | `AttemptFailure { exit_code: Some(7), tail }` | tail contains marker | entry `Gone` |
| Exhausted attempts | unit `acquire` | `NotReady { attempts: 3, exit_code: Some(7), tail }` | Display carries `exit code 7` + marker | prompt |
| Log line format | unit helper | exact line | executable, args (or `(none)`), exit code 7 or unknown, tail (or `(empty)`) | no material |
| Spawn contract | platform probe | child spawned | stdin pipe, stdout inherited file, stderr pipe | `CREATE_NO_WINDOW`, cwd, argv unchanged |
| Pin mismatch exhaustion | ABI existing | `SQL_ERROR`, null handle, no fallback | `NotReady` tail is the last attempt's redacted stderr; `exit code unknown` | attempts still bounded |
| Readiness deadline | ABI existing | `SQL_ERROR`, null handle | `Timeout { timeout_ms }` unchanged; one `launched sidecar failed` line | child terminated/reaped |
| Spawn failure / material defects | existing | host-only `IM001` | unchanged | no child for spawn failure |
| Idle stop / crash replacement | existing | no launch failure log | capture finished silently | no new line |

## Replay plan

- `DriverApi` methods needed: none. This task adds no ODBC behavior, no
  baseline scenario, no query case, and no `REQUIRED_SCENARIOS` entry.
- Replay test location and scenario filter: none. All tests are native Rust
  tests:
  - `cargo test -q -p flex-odbc --lib -- --test-threads=1` (unit tests in
    `sdk/src/error.rs`, `sdk/src/sidecar.rs`, `sdk/src/platform.rs`,
    `sdk/src/launcher.rs`);
  - ABI tier: build the test-trust DLL and the mock, set `FLEX_ODBC_DLL`, then
    `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`:
    ```powershell
    cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll
    cargo build -q -p flex-odbc-test-harness
    $env:FLEX_ODBC_DLL = "$PWD\target\test-dll\debug\flex_odbc.dll"
    cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1
    ```
  - full gate: `.\scripts\gate.ps1`.
- `PENDING_REPLAY` entries this spec adds or removes (with reasons): none.
- Assertions: `step_matches` not applicable (no scenarios).
- Classification and outcome for every test:
  - `launch_error_display_includes_exit_code_and_stderr_tail` — native unit,
    Windows host; expected pass after implementation; no replay.
  - `establish_failure_launch_renders_the_launch_error_diagnostic` — native
    unit; expected pass; no replay.
  - `spawn_child_inherits_stdout_and_pipes_stdin_and_stderr`,
    `spawn_child_quotes_the_program_and_keeps_args_verbatim`,
    `spawn_child_creates_no_console_window`,
    `spawn_child_stdin_write_end_accepts_the_payload_and_closes` — native
    Windows platform tests; expected pass; no replay.
  - `stderr_tail_keeps_the_newest_bytes`,
    `stderr_tail_keeps_the_newest_twenty_lines`,
    `stderr_tail_strips_control_characters`,
    `stderr_tail_bound_holds_after_lossy_decoding`,
    `stderr_redactor_redacts_the_minted_token_across_chunks`,
    `stderr_redactor_redacts_pem_blocks_across_chunks`,
    `stderr_capture_redacts_the_minted_token_in_tail_and_mirror`,
    `failed_attempt_reports_exit_code_and_stderr_tail`,
    `acquire_exhausted_attempts_reports_exit_code_and_marker`,
    `launch_failure_diagnostic_names_executable_args_exit_code_and_tail` —
    native Windows unit tests; expected pass; no replay.
  - `spawn_with_a_matching_sha256_pin_spawns` and the other existing launcher
    tests — native Windows unit tests; expected pass; no replay.
  - `launch_early_exit_diagnostic_reports_exit_code_and_stderr_marker`,
    `launch_echoed_launch_material_is_redacted_in_the_diagnostic`,
    `launch_stderr_flood_does_not_deadlock_readiness` (with
    `stderr_flood_helper`) — ABI tests against the test-trust DLL and the mock
    sidecar; expected pass; no replay.
  - All other existing `sdk/abi-tests/tests/launch.rs` tests — ABI; expected
    pass unchanged; no replay.
  - No test is pending, skipped (other than the `#[ignore]` helpers), or
    `PENDING_REPLAY`.

## Docs and superseded statements

The coder updates (not this tester):

- `docs/adr/0026-sidecar-launch-stderr-diagnostics.md` (new, draft; the
  architect grills and writes the notes): supersedes the stderr-inheritance
  part of ADR 0021 decision 3 step 2 and the Consequences bullet "The child
  inherits the host's stdout and stderr; stdin is the launch-material pipe";
  records the drained, redacted, mirrored stderr pipe, inherited stdout,
  stdin-only material, the bounded sanitized tail and exit code in
  `ChildExited`/`NotReady`, the host diagnostic line, and unchanged failure
  mapping/no new SQLSTATE. ADR 0021 is not edited.
- `docs/user/grpc-deployment.md`: "Host-launched sidecar" (spawn/readiness:
  stdout inherited, stderr captured through a pipe drained by a reader thread
  and mirrored redacted to host stderr; tail/exit code in the diagnostic;
  material redacted before tail/mirror/log), "Failure mapping" and "Failure
  SQLSTATEs" (the allocation failure and setup dialog Test message carry the
  exit code and bounded tail; details on stderr as before), "Troubleshoot from
  the sidecar's stderr" (logs are mirrored; the failure diagnostic carries the
  tail; secrets never logged), and the note that a sidecar built before #739
  exits with `--launch-material-stdin requires a value` (exit code 2), which
  the diagnostic now surfaces.
- `docs/developer/sidecar-guide.md`: launch-mode section and server rules (log
  to stderr only; stderr is now captured, drained, and mirrored; the
  `--launch-material-stdin` older-sidecar exit is surfaced in the diagnostic).
- `BUILD.md`: launch-mode paragraphs (stderr capture/mirror and the
  older-sidecar note).
- `docs/grpc-deployment.md` is a moved-page stub; do not edit it.
- `sdk/src/platform/windows.rs` `spawn_child` doc comment (stdout inherited,
  stderr piped).

Superseded statements in existing phase-7 specs (short notes added by this
task, bodies not rewritten):

- `sidecar-launch-idle-stop.md`: the inherited-stderr statements in the
  grpc-deployment quote, the **Spawn** rule, the `sdk/src/platform.rs` API
  contract (`spawn_child` inherits stdout and stderr), the
  `spawn_child_inherits_the_standard_handles` platform-test line, and the
  "Spawn contract" expected-outcome row are superseded by this spec (ADR
  0026): stdout stays inherited; stderr is a drained, redacted, mirrored pipe.
- `launch-executable-pin.md`: the ADR 0021 decision 3 quote's "stdout and
  stderr stay inherited" and "inherited stdout and stderr handles" sentences
  are superseded by ADR 0026; the rest of the quote and decision 4 stay in
  force.
- `build-sdk-register-launch-mode.md`: the ADR 0021 decision 3 step 2 quote's
  "The host creates no stdin/stdout/stderr pipes; the child inherits the
  host's standard handles" is superseded: the stdin pipe by
  `launch-owned-material.md` (ADR 0021 decision 9), the stderr pipe by this
  spec (ADR 0026); stdout stays inherited.
- `launch-owned-material.md`: its API-contract line
  `platform::spawn_child(program, args)` returning `(Child, ChildStdin)` and
  the stdin-only update of `spawn_child_inherits_the_standard_handles` are
  superseded by this spec's `SpawnedChild { child, stdin, stderr }` and stderr
  pipe; the material framing, minting, pinning, and stdin-only rules stay in
  force.

## Conflicts / pending

- No ODBC reference or capture conflict: this is host process diagnostics,
  not an ODBC entrypoint. No `docs/deferred/open.md` entry is added.
- ADR 0021 decision 4's "details on stderr because no handle exists" stays the
  rule. The implementation surfaces the details in three places: the host
  diagnostic trace line (stderr by default), the `SQLAllocHandle(ENV)` failure
  line (`flex-odbc: SQLAllocHandle(ENV) failed: {error}`), and the setup
  dialog Test message (`error.to_string()`); a connect entrypoint that
  relaunches after an idle stop reports `08001` with the same message. No new
  SQLSTATE.
- The inherited-stderr sentences in ADR 0021 (decision 3 step 2 and the
  Consequences bullet) are superseded by ADR 0026 and are not edited here;
  the existing phase-7 specs get short superseded notes only.
- `stderr_capture_redacts_the_minted_token_in_tail_and_mirror`,
  `failed_attempt_reports_exit_code_and_stderr_tail`, and the ABI tests use
  `cmd.exe` copied into a temp directory (its DACL passes the launch check;
  System32's copy is writable by TrustedInstaller and is rejected). If `more`
  is unavailable on a test host, any command that drains stdin to EOF before
  writing the marker and exiting 7 is equivalent; the assertions are on the
  diagnostic, not on the wrapper.
- The reader-thread start failure mapping (`ChildExited { exit_code: None,
  tail: String::new() }` plus the `could not start the launch stderr reader`
  line) is a defensive edge with no deterministic trigger and no dedicated
  test.
