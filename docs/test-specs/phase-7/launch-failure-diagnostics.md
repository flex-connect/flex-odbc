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
ADR 0032, committed at `1255f5df`
(`docs/adr/0032-sidecar-launch-stderr-diagnostics.md` and its grill notes).
ADR 0021 is not rewritten.

## Reference

This is not an ODBC entrypoint. There is no Microsoft ODBC reference page to
fetch, no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS`
change, and no replay. The normative sources are:

- the task contract below;
- ADR 0032 (`docs/adr/0032-sidecar-launch-stderr-diagnostics.md`) and
  `docs/adr/0032-sidecar-launch-stderr-diagnostics-grill-notes.md`;
- ADR 0021 decisions 3, 4, 5, and 9 (`docs/adr/0021-sidecar-launch.md`);
- `docs/user/grpc-deployment.md`, "Host-launched sidecar" (spawn, readiness,
  failure mapping) and "Failure SQLSTATEs" (`docs/grpc-deployment.md` is a
  moved-page stub pointing there; do not edit it);
- `docs/developer/sidecar-guide.md` launch-mode section and `BUILD.md` launch
  mode;
- the current host code: `sdk/src/launcher.rs`, `sdk/src/error.rs`,
  `sdk/src/platform.rs`, `sdk/src/platform/windows.rs`,
  `sdk/src/platform/fallback.rs`, `sdk/src/odbc/setup_glue.rs`,
  `sdk/src/odbc/ffi/allocation.rs`, `sdk/src/trace.rs`,
  `sdk/abi-tests/tests/launch.rs`.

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

### ADR 0032 decision 1 (verbatim, capture, mirror, drain budget, pinning)

> - Immediately after the spawn (before the stdin write), a dedicated reader
>   thread takes the child's stderr read end and drains it for the child's whole
>   lifetime: it reads chunks of at most 4096 bytes, retries `Interrupted`, and
>   runs until EOF. A child that writes more than the pipe buffer therefore cannot
>   block on stderr.
> - The reader never blocks on the host's stderr. It offers redacted chunks to a
>   bounded mirror queue (16 chunks); a dedicated mirror thread drains the queue
>   to the host's stderr. When the queue is full the chunk is dropped from the
>   mirror only: the tail still receives it and the pipe keeps draining.
> - The mirror writes each chunk through its own duplicated host-stderr handle,
>   not through the process-wide Rust `stderr()` lock that `crate::trace::warn`
>   takes (`sdk/src/trace.rs:22-23`), so a slow or blocked mirror write does not
>   serialize the failure diagnostic behind it. A host whose stderr write itself
>   blocks still blocks any stderr write, including the diagnostic line, exactly
>   as any other host stderr diagnostic does; the reader, the child, and the pipe
>   drain never wait on it.
> - On finish (a failed attempt, idle stop, or teardown) the launcher has one
>   shared 2-second drain budget: it waits for the reader to reach EOF until the
>   deadline, then waits for the mirror to drain until the same deadline, then
>   snapshots the tail. At the bound a still-blocked reader or mirror is detached
>   rather than joined past the bound; the residual thread and read end live until
>   the descendant closes stderr or the host exits, and the thread's token copy
>   clears when it exits. `pin_module(PinSite::Launcher)` runs before the reader
>   and mirror threads start on every spawn, so a detached thread never runs
>   unmapped host code.

### ADR 0032 decision 2 (verbatim, redaction and scope)

> - every occurrence of the host-minted token's exact bytes (the 43-character
>   unpadded base64url string from `LaunchMaterial`) becomes `[redacted-token]`,
>   including an occurrence split across read chunks. The matcher holds back at
>   most `token.len() - 1` trailing bytes that are a token prefix; when the held
>   prefix terminates (a mismatch or EOF) and is at least 16 characters long it is
>   replaced with `[redacted-token]`, and a shorter prefix is flushed unchanged.
>   A near-complete token therefore never leaks into the tail or the mirror.
> - every PEM block becomes one `[redacted-pem]` at the block's position:
>   `-----BEGIN ` starts a block, and all bytes through the matching `-----END `,
>   its label, and the closing `-----` are suppressed; an unterminated block
>   suppresses through EOF and still yields one marker; text that does not start
>   a block (for example `-----BEGINNING`) passes through unchanged;
> - the redactor holds its copy of the token in a zeroizing buffer that is never
>   formatted or logged and is cleared on drop.
>
> The guarantee is precise: exact contiguous token bytes and literal PEM blocks
> are redacted. A child that transforms the material (line-wraps or encodes the
> token, or prints the certificate or key body without its PEM markers) is out of
> scope; sidecars log stderr text and startup errors, not their stdin bytes. The
> host's own diagnostic fields (executable, configured arguments, exit code) never
> contain material.

### ADR 0032 decision 3 (verbatim, exit code, stdin write, capture start, tail, Display)

> - `exit_code` is `Some(code)` when the host observed the child exit on its own
>   and the status carries an exit code; it is `None` when the host terminated the
>   child (pin mismatch, readiness deadline, or fatal error) or when no status is
>   available. On Windows `ExitStatus::code()` is always `Some`; an exception
>   termination surfaces as a negative `i32` (for example `0xC0000005` as
>   `-1073741819`) and is displayed in decimal. The host checks `try_wait()`
>   before terminating, so a child that already exited keeps its code. `NotReady`
>   carries the last failed attempt's exit code and tail; `ChildExited` carries
>   the exited child's.
> - A stdin write failure does not discard the diagnosis: the host checks
>   `try_wait()` first. If the child has already exited (a fast argument-parse
>   exit that closed its stdin before the write), the host keeps the child and its
>   capture so the normal early-exit retry path reports the exit code and tail and
>   emits the diagnostic line. Only when the child is still alive is the failure a
>   local material write defect (`IM001`). A reader- or mirror-thread start failure
>   is also a local host defect: the host terminates and reaps the child and
>   returns a host-only `IM001` configuration error with a dedicated message, not
>   a fabricated early exit.
> - The tail ring keeps the newest 4096 redacted bytes. The snapshot decodes them
>   with lossy UTF-8, removes every character for which `char::is_control()` is
>   true except `\n` and `\t` (removed, not replaced, so CRLF becomes LF), keeps
>   the newest 20 lines joined with `\n` without a trailing newline, and then
>   keeps the newest whole characters that fit in 4096 bytes. The snapshot is
>   idempotent and bounded: valid UTF-8, at most 4096 bytes, at most 20 lines, no
>   control characters other than `\n` and `\t`, no raw token or PEM bytes.
> - The Display prefixes are preserved and gain the exit code and optional tail:
>   - `ChildExited`: `the launched sidecar exited before it became ready (exit code {code|unknown})`,
>     then, only when the tail is non-empty, `; stderr:\n{tail}`.
>   - `NotReady`: `the launched sidecar did not become ready after {attempts} attempts (exit code {code|unknown})`,
>     then, only when the tail is non-empty, `; stderr:\n{tail}`.
>   - `{code|unknown}` is the decimal `i32`, or `unknown` for `None`.

### ADR 0032 decision 4 (verbatim, emitter and attempt-bound fail_launch)

> `flex-odbc: launched sidecar failed: executable=<executable> args=<args> exit code=<code|unknown> stderr=<tail|(empty)>`
>
> `<executable>` is the configured `SidecarLaunchExecutable` path, `<args>` is the
> configured `SidecarLaunchArgs` verbatim or `(none)` when absent, empty, or
> whitespace-only (the host-appended `--bind` and `--launch-material-stdin` are
> not part of the configured arguments), `<code|unknown>` is the exit code as
> above, and `<tail|(empty)>` is the sanitized, redacted snapshot verbatim or
> `(empty)`. The line never contains the token, the certificate PEM, the key PEM,
> the framed payload, or any other launch material. It is emitted before the
> error is returned, so both the allocation path and the setup dialog Test path
> produce it. A shared `log_launch_failure(spec, exit_code, tail)` emitter serves
> both `fail_launch` and the already-running `ChildExited` path (which uses a
> non-consuming drain snapshot and the exited child's code). Idle stop and crash
> replacement (`reap_exited`) finish the capture without emitting this line.
>
> `fail_launch` is bound to the attempt that spawned the child (its minted
> material or a spawn generation). A concurrent acquire that already replaced an
> exited child is left untouched; the stale attempt reports no exit code and an
> empty tail rather than killing or attributing the replacement's output.

### ADR 0032 decision 5 (verbatim, failure mapping and older sidecar)

> ADR 0021 decision 4 stays in force; no new SQLSTATE is introduced. An early
> exit or an exhausted attempt cap still fails the environment allocation, and a
> connect entrypoint that relaunches after an idle stop still reports `08001`;
> spawn failures, present-but-unusable launch values, and material mint, frame, or
> stdin-write defects stay host-only `IM001`. ADR 0021's "the failed attempt is
> invisible" means invisible to the application (no error, no SQLSTATE): each
> failed attempt is now recorded on the host diagnostic line. Early exit and
> pin-mismatch exhaustion carry the exit code and tail in the `LaunchError`
> Display; a readiness-deadline expiry keeps `LaunchError::Timeout { timeout_ms }`
> and its captured tail appears only on the host diagnostic line.
>
> An older sidecar built before #739 rejects `--launch-material-stdin` at argument
> parsing with a non-zero exit: the Java and Rust samples print
> `--launch-material-stdin requires a value`, the C# sample prints
> `unknown flag: --launch-material-stdin`. The host does not special-case the
> message; it captures and surfaces it like any other early exit. The fix for that
> case remains rebuilding the sidecar; the diagnostic now names the cause.

### ADR 0021 decision 3, spawn step 2 (historical verbatim; stderr sentences superseded by ADR 0032)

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

### ADR 0021 decision 9 (historical verbatim, relevant paragraphs)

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

### ADR 0021 Consequences bullet (historical verbatim; stderr clause superseded by ADR 0032)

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

**Diagnostic contract (ADR 0032).** The host launches the sidecar with the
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
bytes to the host's stderr. The reader thread runs for the child's whole
lifetime, so a chatty child never fills the pipe and blocks; it must never block
on the host's stderr or on the mirror. The reader:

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

**Mirror.** The mirror thread writes each chunk through its **own duplicated
host-stderr handle** (`platform::host_stderr_mirror()`), not through the
process-wide Rust `stderr()` lock that `crate::trace::warn` takes, so a slow or
blocked mirror write does not serialize the diagnostic line behind it. Write
errors are ignored. The guarantee is narrowed: the reader, the child, and the
pipe drain never wait on the mirror; a host whose stderr write itself blocks
blocks the diagnostic line (`trace::warn` to stderr) as any stderr write would.
When there is no valid host stderr handle or duplicating it fails, the mirror
sink discards its chunks. The tail still receives every redacted chunk
regardless of the mirror.

**Drain budget and finish.** `finish` has **one shared** `STDERR_DRAIN_TIMEOUT`
(2 s) budget: it records a single deadline, waits for the reader to reach EOF
until that deadline, then waits for the mirror thread to drain until the same
deadline, then snapshots the tail. At the bound a still-blocked reader or
mirror is **detached**, not joined past the bound: the residual thread and the
stderr read end live until the descendant closes stderr or the host exits, and
the thread's zeroizing token copy clears when the thread exits. `finish` is
called on failure, idle stop, and teardown; `reap_exited`, idle stop, and crash
replacement finish the capture with the child without logging a launch
failure. `snapshot_after_drain` (the already-running `ChildExited` path) uses
the same one shared budget to wait for reader EOF and snapshot without
consuming the capture. The worst case across three attempts is 3 × 2 s = 6 s,
under the default 10 s readiness deadline (`SidecarLaunchTimeoutMs` default
10000); a prompt early exit is unaffected because EOF and mirror drain are
immediate when no descendant holds stderr open.

**Module pinning.** `pin_module(PinSite::Launcher)` runs before the reader and
mirror threads start on **every** spawn, independent of `idle_timeout` (the
idle-thread pin is not relied on). If pinning fails, the launcher terminates
and reaps the child and returns the host-only `IM001` configuration defect
below; it does not start threads in an unpinned module. A detached residual
thread therefore never runs unmapped host code.

**Redaction (before the tail ring and the mirror).** The redactor is a
streaming matcher over the raw stderr bytes:

- Every occurrence of the host-minted token's exact bytes (the 43-character
  unpadded base64url string from `LaunchMaterial`) is replaced with
  `[redacted-token]`. A token split across read chunks is still replaced: the
  matcher holds back at most `token.len() - 1` trailing bytes that are a prefix
  of the token. When a held prefix terminates by a mismatch (the next byte
  cannot extend it) or by EOF (`finish`), a prefix of at least
  `REDACTED_TOKEN_PREFIX_MIN` (16) characters is replaced with
  `[redacted-token]` and the mismatching byte is emitted normally; a shorter
  prefix is flushed unchanged. A near-complete token (for example 42 of 43
  characters) therefore never leaks into the tail or the mirror.
- Every PEM block is replaced with one `[redacted-pem]` marker at the block's
  position: `-----BEGIN ` (with the trailing space) starts a block; all bytes
  through the matching `-----END `, its label, and the closing `-----`
  (inclusive) are suppressed; an unterminated block suppresses through EOF and
  still yields one `[redacted-pem]`. Marker prefixes and terminators split
  across chunks are matched. Text that does not contain `-----BEGIN ` (for
  example `-----BEGINNING`) passes through unchanged. This covers a child that
  echoes its stdin (the framed certificate PEM, key PEM, and token) to stderr.
- The redactor's copy of the token is held in a zeroizing buffer, never
  formatted or logged, and cleared on drop.
- **Scope.** The guarantee covers exact contiguous token bytes and literal PEM
  blocks. A child that transforms the material (line-wraps or encodes the
  token, or prints the certificate or key body without its PEM markers) is out
  of scope; this residual risk is recorded in ADR 0032 and the docs. The host's
  own diagnostic fields (executable, configured arguments, exit code) never
  contain material.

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
child exit on its own (`Child::try_wait()` status `.code()`); on Windows
`ExitStatus::code()` is always `Some`, and an exception termination surfaces as
a negative `i32` displayed in decimal (for example `0xC0000005` as
`-1073741819`). `None` only when the host terminated the child (pin mismatch,
readiness deadline, fatal error, or the stale-attempt replacement case) or when
no status is available. The host checks `try_wait()` before terminating, so a
child that already exited keeps its code. `NotReady` carries the last failed
attempt's exit code and tail; `ChildExited` carries the exited child's.

**Stdin write early exit.** On a `write_all` error to the child's stdin, the
host checks `try_wait()` first (through `classify_stdin_write_failure`):

- if the child has already exited (for example a fast argument-parse exit that
  closed its stdin before the write), the host keeps the child and its capture
  and returns the spawned attempt to the normal dial path; the early-exit retry
  path (`ChildExited`, `fail_launch`, the diagnostic line, up to 3 attempts)
  reports the exit code and tail. The write error is not surfaced and not
  `IM001`.
- only when the child is still alive is it a local material write defect:
  terminate and reap the child, finish the capture, and return the existing
  `ConfigError::LaunchMaterial` (`IM001`).

**Fallible capture start.** Starting the mirror or reader thread can fail. On
failure the launcher terminates and reaps the child (closing stdin), starts no
further thread, and returns `SidecarError::Config(ConfigError::StderrCapture {
reason })`, a host-only `IM001` configuration defect with the dedicated message
`could not start the launch stderr capture: {reason}` (reasons: `the stderr
mirror thread could not be started: {error}` or `the stderr reader thread could
not be started: {error}`; a module-pin failure uses `the host module could not
be pinned: {error}`). It is not a fabricated `ChildExited`, and it emits no
`launched sidecar failed` line.

**Error shapes and Display (`sdk/src/error.rs`).** No new `LaunchError`
variant is added:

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
- `PinMismatch` and `Timeout { timeout_ms }` are unchanged. A readiness-deadline
  expiry keeps `Timeout { timeout_ms }` with no exit code or tail in its
  Display; its captured tail appears only on the host diagnostic line.
- `{code|unknown}` is the decimal `i32` (negative values included), or the
  literal `unknown` for `None`.
- `SidecarError::Launch` keeps `could not start the sidecar process: {0}`;
  `EstablishFailure::Launch` keeps `{0}` (the `LaunchError` Display).

**Host diagnostic log.** Whenever a launch attempt fails (each spawned attempt
that ends in early exit, pin mismatch, readiness-deadline expiry, or a fatal
error on the spawned child, and an already-running child reported as
`ChildExited`), the launcher emits one diagnostic through
`crate::trace::warn` (the host's stderr by default; the `FLEX_ODBC_TRACE_FILE`
host-warning file channel when set, an operator-settable override):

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
- A shared `log_launch_failure(spec, exit_code, tail)` emitter serves both
  `fail_launch` and the already-running `ChildExited` path (which uses
  `snapshot_after_drain` and `child_exit_code` without consuming the capture).
- `fail_launch` is bound to the attempt that spawned the child (its minted
  material via `Arc::ptr_eq` or a spawn generation). If a concurrent acquire
  already replaced the exited child, `fail_launch` leaves the replacement
  untouched (it does not take or kill it) and returns `None`; the stale attempt
  reports no `AttemptFailure` (exit code `None`, empty tail) and emits no line.

**Failure mapping (unchanged SQLSTATEs).** ADR 0021 decision 4 stays in force;
no new SQLSTATE is introduced. `SQLAllocHandle(SQL_HANDLE_ENV)` still returns
`SQL_ERROR` with a null handle when the environment allocation fails, and logs
`flex-odbc: SQLAllocHandle(ENV) failed: {error}` (the `LaunchError` Display).
The setup dialog's Test path (`HostConnectionTester::test`) returns
`TestOutcome::Failed { sql_state: None, message: error.to_string() }`. For an
early exit or pin-mismatch exhaustion the Display carries the exit code and
tail, so the details reach the host diagnostic line, the allocation failure
line, and the setup dialog Test message (for the owner's case:
`the launched sidecar did not become ready after 3 attempts (exit code 2);
stderr:\n--launch-material-stdin requires a value`). For a readiness-deadline
expiry the Display stays `Timeout { timeout_ms }`, so the captured tail appears
only on the host diagnostic line. A connect entrypoint that relaunches after an
idle stop keeps `08001` with the `LaunchError` message; launch values that are
present but unusable, spawn failures, capture-start failures, and material
mint/frame/stdin-write (child alive) defects stay host-only `IM001`. The
launcher's diagnostic line is emitted before the error is returned, so both the
allocation path and the setup dialog Test path produce it.

**Older sidecar note.** A sidecar built before #739 rejects
`--launch-material-stdin` at argument parsing with a non-zero exit: the Java
and Rust samples print `--launch-material-stdin requires a value` (the owner's
Java case exits 2); the C# sample prints `unknown flag:
--launch-material-stdin`. The host does not special-case the message; it
captures and surfaces it like any other early exit. The fix remains rebuilding
the sidecar.

## API contract

- `sdk/src/error.rs`:
  - `LaunchError` as above; `ChildExited` and `NotReady` carry
    `exit_code: Option<i32>` and `tail: String`; `Display` implemented to the
    exact strings above.
  - `ConfigError::StderrCapture { reason: String }` with
    `#[error("could not start the launch stderr capture: {reason}")]`, `IM001`
    in `ConfigError::sql_state()`, and a non-secret `Debug` (reason only).
  - `ConfigError::LaunchMaterial { reason }` stays the stdin-write defect
    (child alive) and mint/frame failure.
- `sdk/src/launcher.rs` constants:
  `STDERR_TAIL_MAX_BYTES: usize = 4096`,
  `STDERR_TAIL_MAX_LINES: usize = 20`,
  `STDERR_READ_CHUNK_BYTES: usize = 4096`,
  `STDERR_MIRROR_QUEUE_CHUNKS: usize = 16`,
  `STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(2)` (one shared budget
  per finish/snapshot_after_drain),
  `REDACTED_TOKEN_PREFIX_MIN: usize = 16`,
  `REDACTED_TOKEN: &str = "[redacted-token]"`,
  `REDACTED_PEM: &str = "[redacted-pem]"`.
- `sdk/src/launcher.rs` seams (private; used by the unit tests in the same
  module):
  - `struct StderrTail` with `fn new() -> Self`, `fn push(&mut self, bytes: &[u8])`,
    `fn snapshot(&self) -> String`.
  - `struct StderrRedactor` with `fn new(token: &[u8]) -> Self`,
    `fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>)`,
    `fn finish(&mut self, out: &mut Vec<u8>)` (near-complete prefix rule above).
  - `struct StderrCapture` with
    `fn start(stderr: ChildStderr, token: &[u8]) -> Result<Self, SidecarError>`
    (mirror through `platform::host_stderr_mirror()`),
    `fn start_with_mirror(stderr: ChildStderr, token: &[u8], sink: Box<dyn Write + Send>) -> Result<Self, SidecarError>`
    (test seam), `fn snapshot(&self) -> String`,
    `fn snapshot_after_drain(&self) -> String` (one shared budget, wait for
    reader EOF, snapshot without consuming), `fn finish(self) -> String` (one
    shared budget: reader EOF then mirror drain until the same deadline; detach
    a still-blocked thread at the bound; snapshot). A thread-start failure
    returns `SidecarError::Config(ConfigError::StderrCapture { reason })`; the
    mirror thread starts before the reader thread (or a failed reader start
    closes the mirror channel) so no thread is left behind on failure.
  - `enum StdinWriteFailure { ChildExited { exit_code: Option<i32> }, MaterialDefect }`
    and `fn classify_stdin_write_failure(child: &mut Child) -> StdinWriteFailure`
    (`try_wait()` `Ok(Some(status))` → `ChildExited { exit_code: status.code() }`;
    `Ok(None)` or `Err` → `MaterialDefect`).
  - `struct AttemptFailure { exit_code: Option<i32>, tail: String }`;
    `DialFailure::ChildExited(AttemptFailure)`; `EntryState.child` holds the
    child together with its `StderrCapture` (for example
    `RunningChild { child: Child, stderr: StderrCapture }`).
  - `Entry::fail_launch(&self, material: &Arc<LaunchMaterial>) -> Option<AttemptFailure>`:
    under the lock, if `state.material` is not `Arc::ptr_eq` to `material`,
    return `None` without taking or terminating anything; otherwise take the
    child, capture, and material, record `last_port`, set `Gone`, notify, and
    outside the lock read the exit code (`try_wait` first; terminate/reap only
    when still alive), finish the capture, call `log_launch_failure`, and
    return `Some(AttemptFailure)`. `Entry::dial` receives the attempt's
    `&Arc<LaunchMaterial>` so its fatal/deadline `fail_launch` calls are bound
    to the attempt. On a `None` return, `acquire` uses exit code `None` and an
    empty tail for that attempt and does not emit a line; if it exhausts the
    cap it returns `NotReady { attempts, exit_code: None, tail: String::new() }`.
  - `fn launch_failure_diagnostic(spec: &LaunchSpec, exit_code: Option<i32>, tail: &str) -> String`
    (pure formatter for the exact log line, without the trailing newline) and
    `fn log_launch_failure(spec: &LaunchSpec, exit_code: Option<i32>, tail: &str)`
    (calls `crate::trace::warn`); called by `fail_launch` and the already-running
    `ChildExited` path.
  - `spawn(spec, port)` returns the child, its `StderrCapture`, and the
    material (a struct or tuple). Order: `pin_module(PinSite::Launcher)` (on
    failure terminate/reap the child and return `ConfigError::StderrCapture`);
    start the capture (fallible as above); write the framed payload; on a write
    error classify with `classify_stdin_write_failure`: `ChildExited` keeps the
    child and capture and returns the spawned attempt (normal dial/retry path),
    `MaterialDefect` terminates/reaps the child, finishes the capture, and
    returns `ConfigError::LaunchMaterial`; then discard the key and assign the
    job as today.
- `sdk/src/platform.rs`:
  `pub struct SpawnedChild { pub child: Child, pub stdin: ChildStdin, pub stderr: ChildStderr }`;
  `pub fn spawn_child(program: &Path, args: Option<&str>) -> Result<SpawnedChild, PlatformError>`
  with stdin piped, stdout inherited, stderr piped; `CREATE_NO_WINDOW`,
  `current_dir(program.parent())`, and `raw_arg` unchanged. Both
  `platform/windows.rs` and `platform/fallback.rs` implement the new signature
  (the fallback also pipes stderr); `platform.rs` re-exports `SpawnedChild`.
  `pub fn child_exit_code(child: &mut Child) -> Option<i32>` calls `try_wait()`
  and returns the status `.code()` (`None` when still running; on Windows the
  exited status always has `Some(code)`, negative for an exception). Windows
  `pub fn host_stderr_mirror() -> Box<dyn Write + Send>` returns a writer over
  a `DuplicateHandle` copy of `GetStdHandle(STD_ERROR_HANDLE)` taken at capture
  start (never `std::io::stderr()` and never the process stderr lock), or a
  discarding sink when there is no valid stderr handle or duplication fails;
  the fallback returns a discarding sink. A duplicated handle is closed when
  the writer drops.
- `sdk/src/odbc/setup_glue.rs` and `sdk/src/odbc/ffi/allocation.rs` need no
  logic change: they already render the `LaunchError` Display (`error.to_string()`
  and the `SQLAllocHandle(ENV) failed: {error}` trace line).

## Scenarios

Required regression tests, one per line. All are native Rust tests (Windows
host); none is a baseline scenario or replay case. Every wait is bounded and
every spawned child has a kill-and-reap drop guard.

### Unit tests (`sdk/src/error.rs`, `sdk/src/sidecar.rs`)

- `launch_error_display_includes_exit_code_and_stderr_tail` — `LaunchError::ChildExited { exit_code: Some(7), tail: "marker".into() }` Display equals `the launched sidecar exited before it became ready (exit code 7); stderr:\nmarker`; `ChildExited { exit_code: Some(-1073741819), tail: String::new() }` equals `the launched sidecar exited before it became ready (exit code -1073741819)` (negative code in decimal); `ChildExited { exit_code: None, tail: String::new() }` equals `the launched sidecar exited before it became ready (exit code unknown)` (no `; stderr:` suffix); `NotReady { attempts: 3, exit_code: Some(2), tail: "boom".into() }` equals `the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\nboom`; `NotReady { attempts: 3, exit_code: None, tail: String::new() }` equals `the launched sidecar did not become ready after 3 attempts (exit code unknown)`; `PinMismatch` and `Timeout { timeout_ms: 1500 }` strings are unchanged and carry no exit code or tail.
- `establish_failure_launch_renders_the_launch_error_diagnostic` (`sdk/src/sidecar.rs` tests) — `EstablishFailure::Launch(LaunchError::NotReady { attempts: 3, exit_code: Some(2), tail: "--launch-material-stdin requires a value".into() }).to_string()` equals `the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value` (the setup dialog Test message); `SidecarError::Launch(...)` Display starts with `could not start the sidecar process: ` and ends with the same text.
- `stderr_capture_start_failure_is_host_only_im001` (`sdk/src/error.rs` tests) — `ConfigError::StderrCapture { reason: "the stderr reader thread could not be started: boom".into() }` has `sql_state() == "IM001"`, Display `could not start the launch stderr capture: the stderr reader thread could not be started: boom`; `classify(SidecarError::Config(...))` is `EstablishOutcome::ConfigDefect(_)`; `SidecarError::Config(...)` Display contains `invalid gRPC client configuration: could not start the launch stderr capture: ...`.

### Platform tests (`sdk/src/platform.rs`)

- `spawn_child_inherits_stdout_and_pipes_stdin_and_stderr` (replaces `spawn_child_inherits_the_standard_handles`) — with ordinary inheritable files installed as the parent's STD_INPUT/STDOUT/STDERR, the probe child records: `stdin_type` is `FILE_TYPE_PIPE`; `stdout_type` is `FILE_TYPE_DISK` and `stdout_id` equals the parent stdout file's identity; `stderr_type` is `FILE_TYPE_PIPE` and `stderr_id` is `none`; the parent drops the returned `ChildStderr` (the probe writes nothing to stderr) and the probe exits successfully within the bounded wait. `spawn_child_quotes_the_program_and_keeps_args_verbatim`, `spawn_child_creates_no_console_window`, and `spawn_child_stdin_write_end_accepts_the_payload_and_closes` keep their existing assertions and are updated only for the `SpawnedChild` return (dropping the stderr read end).
- `host_stderr_mirror_writes_to_the_host_stderr_handle` — with `SetStdHandle(STD_ERROR_HANDLE)` set to an inheritable temp file for the test (restored in a guard), `platform::host_stderr_mirror()` written with `b"MIRROR\n"` and dropped leaves `MIRROR\n` in the file; with STD_ERROR_HANDLE set to null, the writer accepts writes and discards them without error.

### Launcher unit tests (`sdk/src/launcher.rs`)

- `spawning_a_child_pins_the_module_without_an_idle_timeout` — `Entry::new(LaunchSpec { executable: launchable_cmd(...), args: Some("/c \"ping -n 30 127.0.0.1 >nul & rem\""), launch_timeout: Some(10 s), idle_timeout: None, sha256: None })`; `ensure_running(&[])` returns `Ensured::Spawned`; assert `crate::platform::pinned_sites() & (1 << crate::platform::PinSite::Launcher as u32) != 0`; terminate/reap via `fail_launch(&material)`. (`pinned_sites()` is the existing monotonic process-wide test bitmask; the assertion is meaningful when the test runs in isolation.)
- `stderr_tail_keeps_the_newest_bytes` — push `OLD-MARKER-` + 5000 `a`s + `-NEW-MARKER` into `StderrTail`; `snapshot()` has length exactly 4096, starts with `a`, ends with `-NEW-MARKER`, does not contain `OLD-MARKER`; pushing exactly 4096 bytes returns all 4096, and pushing 4097 bytes drops only the first byte.
- `stderr_tail_keeps_the_newest_twenty_lines` — push `line-01\n` through `line-25\n` (200 bytes); `snapshot()` equals `line-06\n...\nline-25` (20 lines, 19 newlines, no trailing newline), contains neither `line-05` nor `line-01`; push `one\ntwo\n` in a fresh tail; snapshot equals `one\ntwo` (a trailing newline is not an extra line); an empty tail snapshots to the empty string.
- `stderr_tail_strips_control_characters` — push `b"a\x00b\x07c\x1bd\x08e\x7ff\r\ng\th\x1b[31m"` then `[0xff, 0xfe]` and the UTF-8 C1 control `"\u{85}"`; `snapshot()` equals `"abcdef\ng\th[31m\u{FFFD}\u{FFFD}"` (NUL, BEL, ESC, BS, CR, DEL and C1 removed; LF and TAB kept; invalid bytes become U+FFFD).
- `stderr_tail_bound_holds_after_lossy_decoding` — push 4096 bytes of `0xff`; `snapshot().len()` is 4095 (1365 U+FFFD characters, the newest whole characters within 4096 bytes), all characters are U+FFFD, and the string is valid UTF-8 (`len() <= 4096`).
- `stderr_redactor_redacts_the_minted_token_across_chunks` — mint a real `LaunchMaterial`; feed a stream containing the token split into three pieces across `push` chunks surrounded by `before ` and ` after`, plus a 10-character prefix of the token followed by `!`; the output equals `before [redacted-token] after ` followed by the 10-character prefix and `!` (shorter than `REDACTED_TOKEN_PREFIX_MIN`, flushed unchanged by `finish()`), contains `[redacted-token]` once, and contains no full token; feeding the same token in one chunk twice redacts both occurrences.
- `stderr_redactor_redacts_a_near_complete_token_prefix` — mint a real `LaunchMaterial`; with `p = token[..42]`, `p16 = token[..16]`, `p15 = token[..15]`: feed `p` followed by `\n` → output `[redacted-token]\n`; feed `p` then `finish()` → output `[redacted-token]`; feed `p16` followed by `X` → output `[redacted-token]X`; feed `p15` followed by `X` → output `p15` + `X` unchanged; assert no output contains the 42-character prefix.
- `stderr_redactor_redacts_pem_blocks_across_chunks` — mint a real `LaunchMaterial` and take `frame()`; feed it in 7-byte chunks through `StderrRedactor`, then `finish()`; the output contains exactly two `[redacted-pem]` and one `[redacted-token]`, and contains none of `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY`, the certificate PEM text, the key PEM text, or the token; a stream `"before -----BEGIN PRIVATE KEY-----\nkeybytes"` without an END block yields `"before [redacted-pem]"` after `finish()` and no `keybytes`; `"-----BEGINNING text"` passes through unchanged.
- `stderr_capture_redacts_the_minted_token_in_tail_and_mirror` — copy `cmd.exe` into a temp dir (`launchable_cmd`), spawn it via `platform::spawn_child` with `/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & exit /b 7`, mint real `LaunchMaterial`, start `StderrCapture::start_with_mirror(spawned.stderr, material.token().expose().as_bytes(), Box::new(shared_sink)).expect("capture starts")`, write `material.frame()` to `spawned.stdin`, drop stdin, wait for exit bounded (10 s, kill/reap drop guard), call `finish()`; assert the tail contains `[redacted-token]` and exactly two `[redacted-pem]`, and the tail and the sink bytes contain neither the token, `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY`, the certificate PEM, nor the key PEM.
- `failed_attempt_reports_exit_code_and_stderr_tail` — `Entry::new(LaunchSpec { executable: launchable_cmd(...), args: Some("/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem"), launch_timeout: Some(10 s), idle_timeout: None, sha256: None })`; `ensure_running(&[])` returns `(Ensured::Spawned, port, material)`; poll `child_has_exited()` up to 5 s; `fail_launch(&material)` returns `Some(AttemptFailure)` with `exit_code == Some(7)` and `tail.contains("UNIT_MARKER")`; the tail does not contain the minted token; the entry is `Gone` with no child.
- `stale_fail_launch_leaves_a_replacement_child_running` — `Entry::new` with a long-lived `cmd` (`/c "ping -n 30 127.0.0.1 >nul & rem"`), `idle_timeout: None`; `ensure_running(&[])` returns attempt A's `material_a`; take A's `RunningChild` out of state and finish its capture, then install replacement B by calling `spawn(&spec, port_b)` and storing B's child, capture, `material_b`, port, and `RunState::Running` (the state a concurrent acquire leaves after replacing an exited child); `fail_launch(&material_a)` returns `None`; assert B's child is still in state and still running (`try_wait()` `Ok(None)`), `Arc::ptr_eq(state.material.as_ref().unwrap(), &material_b)`, and `run == Running`; then `fail_launch(&material_b)` returns `Some(AttemptFailure { exit_code: None, tail })` (B was host-terminated) and the entry is `Gone`.
- `stdin_write_failure_classifies_an_exited_child_as_early_exit` — (a) spawn a copied `cmd.exe` with `/c exit /b 7` via `platform::spawn_child`, wait for exit bounded, call `classify_stdin_write_failure(&mut child)` → `StdinWriteFailure::ChildExited { exit_code: Some(7) }`, and `platform::child_exit_code(&mut child)` is still `Some(7)`; (b) spawn a copied `cmd.exe` with `/c "ping -n 30 127.0.0.1 >nul & rem"` via `platform::spawn_child`, call `classify_stdin_write_failure(&mut child)` → `StdinWriteFailure::MaterialDefect`, then terminate/reap (drop guard).
- `acquire_exhausted_attempts_reports_exit_code_and_marker` — `acquire(&plan(launchable_cmd(...), "acquire_exhausted_attempts_reports_exit_code_and_marker", "/c more >nul & echo UNIT_MARKER 1>&2 & exit /b 7 & rem", Some(10 s)))` with `test_roots()`; returns `Err(SidecarError::Launch(LaunchError::NotReady { attempts: 3, exit_code: Some(7), tail }))` with `tail.contains("UNIT_MARKER")` and `tail.len() <= 4096`; `error.to_string()` contains `did not become ready after 3 attempts (exit code 7); stderr:` and `UNIT_MARKER`; elapsed < 10 s.
- `launch_failure_diagnostic_names_executable_args_exit_code_and_tail` — `launch_failure_diagnostic(&spec, Some(7), "marker")` equals `flex-odbc: launched sidecar failed: executable=<exe path> args=<args> exit code=7 stderr=marker` for `spec.args = Some("--flag \"a b\"")`; `args: None` (and whitespace-only) renders `args=(none)`; `exit_code: None` renders `exit code=unknown`; a negative code renders in decimal; an empty tail renders `stderr=(empty)`; the output never contains a token or PEM marker.
- Update `spawn_with_a_matching_sha256_pin_spawns` — destructure the new `spawn` return (child, capture, material), assert the child is running, then terminate the child and finish the capture.
- Update the existing `start_idle_thread` pin test and any existing launcher test that calls `spawn`/`fail_launch` for the new signatures (capture + material-bound `fail_launch`).

### ABI tests (`sdk/abi-tests/tests/launch.rs`)

- `launch_early_exit_diagnostic_reports_exit_code_and_stderr_marker` — copy `cmd.exe` into a temp dir; fixture `DriverConfigFixture::launch_mode(&cmd, "/c more >nul & echo LAUNCH_STDERR_MARKER 1>&2 & exit /b 7 & rem")`, `set_timeouts(30_000, 0)`; `EnvGuard` sets `FLEX_ODBC_TRACE_FILE` to a temp file; `alloc(&library, SQL_HANDLE_ENV, null)` returns `SQL_ERROR` with a null handle in < 5 s (prompt; the 2 s drain budget is not hit because the child closes stderr immediately); no bound port is reported; the trace file contains three `flex-odbc: launched sidecar failed:` lines (one per attempt), each with `executable=<cmd path>`, `args=/c more >nul & echo LAUNCH_STDERR_MARKER 1>&2 & exit /b 7 & rem`, `exit code=7`, and `stderr=` followed by `LAUNCH_STDERR_MARKER`; the trace contains `flex-odbc: SQLAllocHandle(ENV) failed: the launched sidecar did not become ready after 3 attempts (exit code 7); stderr:` followed by `LAUNCH_STDERR_MARKER`.
- `launch_echoed_launch_material_is_redacted_in_the_diagnostic` — copy `cmd.exe`; fixture args `/c powershell -NoProfile -NonInteractive -Command "$s=[Console]::OpenStandardInput();$e=[Console]::OpenStandardError();$s.CopyTo($e);exit 7" & exit /b 7`; `EnvGuard` sets `FLEX_ODBC_TRACE_FILE`; `alloc(ENV)` returns `SQL_ERROR` with a null handle in < 15 s; the trace contains `[redacted-token]`, `[redacted-pem]`, `exit code 7`, and `SQLAllocHandle(ENV) failed:`; the trace contains none of `-----BEGIN`, `-----END`, `CERTIFICATE`, `PRIVATE KEY` (exact token absence is proved by `stderr_capture_redacts_the_minted_token_in_tail_and_mirror` with the real minted token).
- `launch_stderr_flood_does_not_deadlock_readiness` — copy `cmd.exe`; fixture args `/c echo FLOOD_START 1>&2 & (for /L %i in (1,1,1500) do @echo XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX 1>&2) & "<mock>" --bind-port-file "{port_file}" --exit-on-free-env`, `set_timeouts(20_000, 0)`; set `FLEX_ODBC_FLOOD_READY_FILE` to `fixture.dir()/helper.ready`; spawn the same ABI test binary re-exec'd as `--ignored --exact stderr_flood_helper` with stderr redirected to `fixture.dir()/host-stderr.txt`, under a kill-and-reap drop guard; wait for the helper's exit ≤ 20 s; assert exit status success, the ready file exists, the bind-port file reports exactly one port (the mock bound and the helper connected), the host-stderr file is non-empty and contains `FLOOD_START` (the mirror wrote captured bytes through its duplicated handle), and the helper did not time out. The `#[ignore]` helper `stderr_flood_helper` (returns immediately when `FLEX_ODBC_FLOOD_READY_FILE` is unset) loads the DLL, `alloc_pair`, `sql_connect` expecting `SQL_SUCCESS`, writes the ready file, `free_pair`, and exits 0.
- Existing `launch_early_exit_fails_allocation_promptly`, `launch_readiness_timeout_fails_allocation`, `launch_impostor_listener_is_rejected_without_fallback`, and the other launch ABI tests keep their assertions; they now exercise the captured and mirrored stderr path (the mock's listening line is still mirrored to host stderr). `launch_readiness_timeout_fails_allocation` now also emits one `launched sidecar failed` line with the captured tail, while the allocation error stays `Timeout`.

## Expected outcomes

| Case | Call | Return / Result | Diagnostic | Notes |
|---|---|---|---|---|
| Early exit with marker (ABI, cmd wrapper) | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle, prompt | trace: 3 `launched sidecar failed` lines + `SQLAllocHandle(ENV) failed: ... after 3 attempts (exit code 7); stderr:\nLAUNCH_STDERR_MARKER` | no SQLSTATE (no handle); no bound port |
| Older sidecar pre-#739 (owner case) | setup dialog Test / `SQLAllocHandle(ENV)` | Test fails with message; ENV allocation fails | Java/Rust: `... (exit code 2); stderr:\n--launch-material-stdin requires a value`; C#: `... stderr:\nunknown flag: --launch-material-stdin` | same path as any early exit; no special case |
| Echoed launch material | `SQLAllocHandle(ENV)` | `SQL_ERROR`, null handle | trace has `[redacted-token]` and `[redacted-pem]`, no PEM text | real token absence proved by the capture unit test |
| Near-complete token prefix | unit redactor | `[redacted-token]` | 42-char prefix + `\n` or EOF redacted; 10- and 15-char prefixes unchanged | 16-char threshold |
| Stderr flood then ready | helper ENV + DBC + `SQLConnect` | `SQL_SUCCESS`, helper exits 0 | host stderr file non-empty, contains `FLOOD_START` | no deadlock; one port reported |
| Shared drain budget | unit / design | one 2 s budget per finish | reader EOF then mirror drain to the same deadline; detach at bound | worst 6 s for 3 attempts; prompt early exit immediate |
| Tail newest bytes | unit | snapshot 4096 bytes | newest marker kept, old dropped | exact boundary |
| Tail newest lines | unit | snapshot 20 lines, no trailing newline | oldest line dropped | 25 → lines 6..25 |
| Tail sanitization | unit | control chars removed, LF/TAB kept, invalid → U+FFFD | exact string | 4096-byte bound holds after lossy decode |
| Redactor token across chunks | unit | `[redacted-token]`, no token bytes | 10-char prefix flushed unchanged | real minted token |
| Redactor PEM blocks | unit | two `[redacted-pem]`, one `[redacted-token]` | no BEGIN/END/labels/PEM bytes | unterminated block redacted to EOF |
| Module pin without idle timeout | unit spawn | child spawned | `pinned_sites()` has `PinSite::Launcher` | `idle_timeout: None` |
| Failed attempt | unit | `fail_launch(&material)` → `Some(AttemptFailure { exit_code: Some(7), tail })` | tail contains marker | entry `Gone` |
| Stale `fail_launch` | unit | `fail_launch(&material_a)` → `None` | replacement child and material untouched | stale attempt has no exit code/tail |
| Stdin write classification | unit seam | exited → `ChildExited { Some(7) }`; live → `MaterialDefect` | live child → `IM001` material defect; exited → early-exit retry path | deterministic seam test |
| Capture start failure | unit mapping | `ConfigError::StderrCapture` → host-only `IM001` | `could not start the launch stderr capture: ...` | no fabricated `ChildExited` |
| Exhausted attempts | unit `acquire` | `NotReady { attempts: 3, exit_code: Some(7), tail }` | Display carries `exit code 7` + marker | prompt |
| Log line format | unit helper | exact line | executable, args (or `(none)`), exit code 7 or unknown, tail (or `(empty)`) | no material |
| Spawn contract | platform probe | child spawned | stdin pipe, stdout inherited file, stderr pipe | `CREATE_NO_WINDOW`, cwd, argv unchanged |
| Mirror handle | platform | duplicated host-stderr writer | writes to the host stderr file; null handle discards | not the process stderr lock |
| Pin mismatch exhaustion | ABI existing | `SQL_ERROR`, null handle, no fallback | `NotReady` tail is the last attempt's redacted stderr; `exit code unknown` | attempts still bounded |
| Readiness deadline | ABI existing | `SQL_ERROR`, null handle | Display `Timeout { timeout_ms }` unchanged; tail only on the `launched sidecar failed` line | child terminated/reaped |
| Spawn failure / material defects | existing | host-only `IM001` | unchanged | no child for spawn failure; child alive for stdin-write defect |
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
  - `launch_error_display_includes_exit_code_and_stderr_tail`,
    `stderr_capture_start_failure_is_host_only_im001` — native unit (Windows
    host); expected pass after implementation; no replay.
  - `establish_failure_launch_renders_the_launch_error_diagnostic` — native
    unit; expected pass; no replay.
  - `spawn_child_inherits_stdout_and_pipes_stdin_and_stderr`,
    `host_stderr_mirror_writes_to_the_host_stderr_handle`,
    `spawn_child_quotes_the_program_and_keeps_args_verbatim`,
    `spawn_child_creates_no_console_window`,
    `spawn_child_stdin_write_end_accepts_the_payload_and_closes` — native
    Windows platform tests; expected pass; no replay.
  - `spawning_a_child_pins_the_module_without_an_idle_timeout`,
    `stderr_tail_keeps_the_newest_bytes`,
    `stderr_tail_keeps_the_newest_twenty_lines`,
    `stderr_tail_strips_control_characters`,
    `stderr_tail_bound_holds_after_lossy_decoding`,
    `stderr_redactor_redacts_the_minted_token_across_chunks`,
    `stderr_redactor_redacts_a_near_complete_token_prefix`,
    `stderr_redactor_redacts_pem_blocks_across_chunks`,
    `stderr_capture_redacts_the_minted_token_in_tail_and_mirror`,
    `failed_attempt_reports_exit_code_and_stderr_tail`,
    `stale_fail_launch_leaves_a_replacement_child_running`,
    `stdin_write_failure_classifies_an_exited_child_as_early_exit`,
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

- `docs/adr/0032-sidecar-launch-stderr-diagnostics.md` is committed at
  `1255f5df` (with its grill notes); do not edit it. ADR 0021 is not edited.
- `docs/user/grpc-deployment.md`: "Host-launched sidecar" (spawn/readiness:
  stdout inherited, stderr captured through a pipe drained by a reader thread,
  one shared 2 s drain budget per finish with detach-at-bound and residual
  thread/read-end lifetime, `pin_module` before the threads on every spawn;
  mirror through a duplicated host-stderr handle and no process stderr lock;
  redaction before tail/mirror with the exact-token/literal-PEM scope and
  residual risk; material stays stdin-only), "Failure mapping" and "Failure
  SQLSTATEs" (early exit and pin-mismatch exhaustion carry the exit code and
  bounded tail in the allocation failure and setup dialog Test message; a
  readiness-deadline expiry keeps `Timeout` and its tail appears only on the
  host diagnostic line; capture-start failure is host-only `IM001`; details on
  stderr as before), "Troubleshoot from the sidecar's stderr" (logs are
  mirrored; the failure diagnostic carries the tail; secrets never logged),
  and the older-sidecar note qualified per sidecar parser (Java and Rust print
  `--launch-material-stdin requires a value`; C# prints
  `unknown flag: --launch-material-stdin`; all reject the flag at argument
  parsing with a non-zero exit).
- `docs/developer/sidecar-guide.md`: launch-mode section and server rules (log
  to stderr only; stderr is now captured, drained, and mirrored; the
  `--launch-material-stdin` older-sidecar rejection per sample parser is
  surfaced in the diagnostic).
- `BUILD.md`: launch-mode paragraphs (stderr capture/mirror and the
  older-sidecar note).
- `docs/grpc-deployment.md` is a moved-page stub; do not edit it.
- `sdk/src/platform/windows.rs` `spawn_child` doc comment (stdout inherited,
  stderr piped) and the new `host_stderr_mirror`/`child_exit_code` docs.

Superseded statements in existing phase-7 specs (short notes added by this
task, bodies not rewritten):

- `sidecar-launch-idle-stop.md`: the inherited-stderr statements in the
  grpc-deployment quote, the **Spawn** rule, the `sdk/src/platform.rs` API
  contract (`spawn_child` inherits stdout and stderr), the
  `spawn_child_inherits_the_standard_handles` platform-test line, and the
  "Spawn contract" expected-outcome row are superseded by this spec (ADR
  0032): stdout stays inherited; stderr is a drained, redacted, mirrored pipe.
- `launch-executable-pin.md`: the ADR 0021 decision 3 quote's "stdout and
  stderr stay inherited" and "inherited stdout and stderr handles" sentences
  are superseded by ADR 0032; the rest of the quote and decision 4 stay in
  force.
- `build-sdk-register-launch-mode.md`: the ADR 0021 decision 3 step 2 quote's
  "The host creates no stdin/stdout/stderr pipes; the child inherits the
  host's standard handles" is superseded: the stdin pipe by
  `launch-owned-material.md` (ADR 0021 decision 9), the stderr pipe by this
  spec (ADR 0032); stdout stays inherited.
- `launch-owned-material.md`: its API-contract line
  `platform::spawn_child(program, args)` returning `(Child, ChildStdin)` and
  the stdin-only update of `spawn_child_inherits_the_standard_handles` are
  superseded by this spec's `SpawnedChild { child, stdin, stderr }` and stderr
  pipe; the material framing, minting, pinning, and stdin-only rules stay in
  force.

## Conflicts / pending

- No ODBC reference or capture conflict: this is host process diagnostics,
  not an ODBC entrypoint. No `docs/deferred/open.md` entry is added.
- ADR 0032 is committed (`1255f5df`); the ADR 0021 quotes above are historical
  verbatim text. The inherited-stderr clauses of ADR 0021 are superseded by
  ADR 0032 and are not edited.
- Failure-mapping surfaces are narrowed: an early exit or pin-mismatch
  exhaustion carries the exit code and tail in the `LaunchError` Display, so
  the host diagnostic line, the `SQLAllocHandle(ENV)` failure line, and the
  setup dialog Test message all carry them; a readiness-deadline expiry keeps
  `LaunchError::Timeout { timeout_ms }` with no exit code or tail in its
  Display, and its captured tail appears only on the host diagnostic line. No
  new SQLSTATE; a connect entrypoint relaunching after an idle stop keeps
  `08001`.
- Redaction scope is exact contiguous token bytes and literal PEM blocks only;
  transformed encodings (line-wrapped or encoded token, bare certificate or
  key bodies without PEM markers) are out of scope and recorded as residual
  risk in ADR 0032 and the docs.
- The reader- or mirror-thread start failure is a host-only `IM001`
  `ConfigError::StderrCapture` (not a fabricated early exit); the thread-start
  failure itself is not deterministically triggerable, so
  `stderr_capture_start_failure_is_host_only_im001` tests the error's
  `sql_state`, `classify`, and Display mapping directly.
- The stdin-write early-exit rule is tested deterministically through the
  `classify_stdin_write_failure` seam (an exited child vs a live child); a
  full-path race where the child closes stdin before `write_all` is
  intentionally not forced in an ABI test because it is timing-dependent. The
  normal early-exit retry path is covered by
  `acquire_exhausted_attempts_reports_exit_code_and_marker` and the ABI
  early-exit test.
- `fail_launch` is attempt-bound by material identity (`Arc::ptr_eq`); a stale
  attempt leaves a concurrent acquire's replacement child untouched and reports
  no `AttemptFailure` (exit code `None`, empty tail), tested by
  `stale_fail_launch_leaves_a_replacement_child_running`.
- `pinned_sites()` is a monotonic process-wide test bitmask;
  `spawning_a_child_pins_the_module_without_an_idle_timeout` is meaningful when
  run in isolation, and the no-idle-timeout spawn path is what it covers.
- `stderr_capture_redacts_the_minted_token_in_tail_and_mirror`,
  `failed_attempt_reports_exit_code_and_stderr_tail`,
  `stale_fail_launch_leaves_a_replacement_child_running`, and the ABI tests use
  `cmd.exe` copied into a temp directory (its DACL passes the launch check;
  System32's copy is writable by TrustedInstaller and is rejected). The cmd
  wrappers must preserve the exit code: the PowerShell echo wrapper ends with
  `& exit /b 7` (not `& rem`, which after a non-exiting command resets cmd's
  ERRORLEVEL to 0), and the flood wrapper starts with `/c ` (without it cmd.exe
  runs interactively and reads the stdin launch material as commands). If
  `more` is unavailable on a test host, any command that drains stdin to EOF
  before writing the marker and exiting 7 is equivalent; the assertions are on
  the diagnostic, not on the wrapper.
