# Setup engine: provider contract and process spawn (Phase 6, ADR 0005 phase 1c)

Task: `6-setup-provider`. Branch: `feat/setup-provider`.

Scope: `sdk/src/setup/provider.rs` (new), the `CommandSpec::parse_absolute`
helper it needs in `sdk/src/platform.rs`, the `pub mod provider;` declaration
and doc comment in `sdk/src/setup/mod.rs`, and the stub provider binary
`test-harness/src/bin/stub_setup_provider.rs` with its contract test
`test-harness/tests/setup_provider.rs`. No dialog, no engine mode matrix, no
`ConfigDSN`, no sidecar, FFI, proto, sample, capture, or baseline change.

Normative sources, in order: ADR 0005 (`docs/adr/0005-dsn-setup-dialog.md`
§§4, 9, Security), `docs/archive/setup-dialog-plan.md` phase 1 and "Provider contract
(`flex-odbc-setup/1`)", and this spec. Where this spec fixes a detail the ADR
leaves open, this spec is the frozen fixture for the slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17

The out-of-process provider is host-internal (ADR 0005 §4); the ConfigDSN page
has no provider page. The reference is cited because this layer is the setup
half of `ConfigDSN`/`SQLDriverConnect` prompting, and because the provider is
discovered from the driver's ODBCINST.INI key, which the ConfigDSN page
describes. It does not prescribe the provider IPC.

## Reference digest

Verbatim from ADR 0005 §4. Do not paraphrase.

> The built-in dialog renders the schema. An implementer may replace it with an
> out-of-process provider, discovered from the HKLM driver key value
> `SetupProvider` (an absolute command line).
>
> - One provider process per dialog invocation, launched directly (no shell, no
>   `PATH` lookup), JSON on stdin/stdout, stderr logged.
> - The request and response use the contract id `flex-odbc-setup/1`.
> - Modes are `add`, `configure`, and `connect_prompt`; remove is host-owned.
> - The host validates required fields and persists; the provider validates
>   first. If the host rejects a returned `ok`, it re-invokes once with a retry
>   reason, then fails.
> - The provider owns any live behavior for its own UI. The generic dialog's Test
>   button runs the real environment -> connect (`NOPROMPT`) -> free path against
>   the sidecar, only on an explicit click. Nothing spawns a sidecar merely to
>   render a dialog.

Verbatim from ADR 0005, "Security". Do not paraphrase.

> - Provider command and schema path are HKLM-only (administrator-controlled),
>   absolute, with no shell or `PATH` lookup. They are never read from a DSN or
>   HKCU, so a user-writable DSN cannot redirect the dialog to an executable.
> - Properties and secrets travel in stdin JSON, never in argv or the command
>   line; secrets are never logged, and secret fields are masked in the UI.
> - Bound the schema and provider response sizes, set a job object on the
>   provider process so it cannot outlive the host, and treat malformed output as
>   a dialog failure.

Verbatim from `docs/archive/setup-dialog-plan.md`, "Provider contract". Do not
paraphrase.

> Rules:
>
> - One process per invocation; stdin is the request; stdout is the response and
>   nothing else; stderr is logged; exit 0 means a response was written.
> - Nonzero exit, malformed JSON, a wrong contract id, or a timeout is a dialog
>   failure (`IM008` for prompt, installer error for `ConfigDSN`).
> - `action` is `ok` or `cancel`; remove is host-owned and never sent.
> - The provider validates first; the host re-validates and may re-invoke once
>   with `retry`, then fails.
> - Properties and secrets never appear in argv or the command line.

## Design

### A. `sdk/src/platform.rs`: absolute command lines

`SetupProvider` must never resolve a program against `PATH` or the current
directory. The existing `CommandSpec::parse` does exactly that resolution and
must keep its sidecar behavior. Add a sibling:

```rust
impl CommandSpec {
    /// Parse a command line whose program must be an absolute path.
    ///
    /// No shell, no `PATH` lookup, and no current-directory fallback.
    pub fn parse_absolute(raw: &str) -> Result<Self, PlatformError>;
}
```

Behavior:

- Split with the existing `split_command_line` (the same C-runtime rules).
- A blank raw line is `PlatformError::CommandLine("the command line is empty")`;
  an empty first token is `CommandLine("the command line has no program")`.
- The first token, exactly as written, must satisfy `Path::is_absolute()`.
  Otherwise return the new variant
  `PlatformError::ProgramNotAbsolute { program: String }` with message
  `command program must be an absolute path: {program}`. A bare name such as
  `provider.exe` and a drive-relative path such as `C:provider.exe` are not
  absolute.
- An absolute program that is not a file is `PlatformError::ProgramNotFound
  { tried: vec![path] }`.
- Arguments are the remaining tokens, unchanged.

`CommandSpec::parse` is not modified. `PlatformError::ProgramNotAbsolute` is a
new variant of the existing enum.

### B. `sdk/src/setup/provider.rs` (frozen API)

Declare `pub mod provider;` in `sdk/src/setup/mod.rs` and update that module's
doc comment: this module now spawns the optional out-of-process setup UI; it
still never spawns a sidecar or crosses the FFI boundary.

Constants:

```rust
pub const SETUP_CONTRACT: &str = "flex-odbc-setup/1";
/// Per-invocation deadline when the caller does not override it.
pub const DEFAULT_PROVIDER_TIMEOUT: Duration = Duration::from_secs(30);
/// Upper bound on the bytes read from provider stdout.
pub const MAX_PROVIDER_RESPONSE_BYTES: usize = 1024 * 1024;
```

Request and response types (serde, `BTreeMap` for deterministic order):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupMode { Add, Configure, ConnectPrompt }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupScope { User, System }

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupFlags {
    #[serde(default)]
    pub test: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupRetry {
    pub reason: String,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupRequest {
    pub contract: String,
    pub mode: SetupMode,
    pub driver: String,
    pub dsn: Option<String>,
    pub scope: SetupScope,
    pub hwnd: Option<String>,
    pub schema: serde_json::Value,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
    pub flags: SetupFlags,
    pub retry: Option<SetupRetry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupAction { Ok, Cancel }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupDiagnostic {
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupResponse {
    pub contract: String,
    pub action: SetupAction,
    #[serde(default)]
    pub dsn: Option<String>,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    #[serde(default)]
    pub diagnostics: Vec<SetupDiagnostic>,
}
```

- `SetupRequest::new(mode: SetupMode, driver: impl Into<String>, schema:
  serde_json::Value) -> SetupRequest` sets `contract` to `SETUP_CONTRACT`,
  `dsn`/`hwnd`/`retry` to `None`, `scope` to `SetupScope::User`,
  `values`/`secret_keys` empty, and `flags` default. All fields stay public so
  the engine can fill them.
- Serialization always writes every request key. Optional members
  (`dsn`, `hwnd`, `retry`) are written as JSON `null` when `None`; `values` is
  always an object (possibly empty) and `secret_keys` always an array.
- Response members other than `contract` and `action` default when absent.
  `action` is the lowercase strings `ok` and `cancel`; an unknown action fails
  to deserialize (see error precedence). `severity` uses the provider's own
  strings (`error`, `warning`, ...) and is not validated by the host.

Provider error type (`thiserror`):

```rust
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("invalid setup provider command: {0}")]
    Command(#[from] PlatformError),
    #[error("failed to serialize the setup provider request: {0}")]
    RequestEncoding(#[source] serde_json::Error),
    #[error("the setup provider did not expose stdin/stdout pipes")]
    MissingStdio,
    #[error("failed to spawn the setup provider: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("failed to write the setup provider request: {0}")]
    Write(#[source] std::io::Error),
    #[error("failed to read the setup provider response: {0}")]
    Read(#[source] std::io::Error),
    #[error("the setup provider exited with {code:?}")]
    Exit { code: Option<i32> },
    #[error("the setup provider timed out")]
    Timeout,
    #[error("the setup provider response exceeded {limit} bytes")]
    ResponseTooLarge { limit: usize },
    #[error("the setup provider response is not valid UTF-8")]
    Encoding,
    #[error("the setup provider response is not valid JSON: {0}")]
    Malformed(#[source] serde_json::Error),
    #[error("unexpected setup provider contract {found:?}")]
    Contract { found: String },
    #[error("setup request contract {found:?}, expected {expected:?}")]
    RequestContract {
        found: String,
        expected: &'static str,
    },
}
```

Provider handle:

```rust
pub struct SetupProvider { /* CommandSpec + Duration */ }

impl SetupProvider {
    /// `None` when the driver config has no non-empty `setup_provider`.
    pub fn from_config(config: &DriverConfig) -> Result<Option<Self>, ProviderError>;
    /// Uses `DEFAULT_PROVIDER_TIMEOUT`.
    pub fn from_command(raw: &str) -> Result<Self, ProviderError>;
    /// Replaces the timeout (tests use short deadlines).
    pub fn with_timeout(self, timeout: Duration) -> Self;
    pub fn command(&self) -> &CommandSpec;
    pub fn timeout(&self) -> Duration;
    /// One process per call.
    pub fn invoke(&self, request: &SetupRequest) -> Result<SetupResponse, ProviderError>;
}
```

### C. Discovery

`SetupProvider::from_config` reads only `DriverConfig::setup_provider`. That
field is already resolved from the HKLM ODBCINST.INI driver key (or the
`setup.provider` `driver.properties` fallback) by `config::load` /
`config::load_for_driver`; `provider.rs` does not read the registry itself and
does not accept a command from a DSN, HKCU, `argv`, or the environment.

- `None` and a blank/whitespace-only value yield `Ok(None)`.
- A present value is parsed with `CommandSpec::parse_absolute`; a relative or
  non-existent program is `ProviderError::Command(...)`, not `None`.
- The timeout is `DEFAULT_PROVIDER_TIMEOUT`.

### D. Invocation

`invoke` serializes the request with `serde_json::to_vec`, then:

1. Spawn `Command::new(&command.program).args(&command.args)` with
   `.stdin(piped()).stdout(piped()).stderr(inherit())`. Nothing goes in argv
   except the configured command line; values and secrets travel only on
   stdin. No shell.
2. After spawn, call `platform::keep_child_on_host_exit(&child)`. Failure is
   non-fatal (the host may already be in a job that refuses nesting): write a
   one-line warning to stderr and continue, matching the sidecar. On Windows
   this assigns the child to the process-wide kill-on-close job so it cannot
   outlive the host.
3. Write the request to stdin and drop stdin to signal EOF.
4. Read stdout to EOF, bounded by `MAX_PROVIDER_RESPONSE_BYTES`. Reading must
   not defeat the deadline: a provider that writes nothing and stays alive is
   still killed at the deadline, so the read runs on its own thread (or
   equivalently under a deadline-aware wait), never as an unbounded blocking
   read on the caller.
5. Create a per-invocation `platform::Job` with
   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and assign the provider to it. This
   job supervises the provider tree for this call; the process-wide host-exit
   job from step 2 remains the outer safety net. If creating or assigning the
   per-invocation job fails, write a one-line warning to stderr and fall back
   to reaping the direct child and detaching any thread still blocked on the
   pipe, so the deadline still holds.
6. Wait for the child while the pipe threads report. On deadline expiry or
   when the response exceeds `MAX_PROVIDER_RESPONSE_BYTES`: terminate the
   per-invocation job, reap the direct child, then join the writer and reader
   threads, and return `Timeout` / `ResponseTooLarge` per the precedence
   below. The terminated tree closes the inherited stdout pipe, so the joins
   return. Every path reaps the child; no zombie survives, no process in the
   provider tree stays alive, and no pipe thread is leaked. The deadline
   covers the whole invocation, including the post-exit pipe reads: a helper
   the provider leaves holding stdin or stdout open must not extend the call
   past the deadline, and the host must not join a thread that is still
   blocked on such a pipe.

On timeout or oversize the host terminates the per-invocation job (killing
the provider and any inherited-stdout helper), then joins the writer and
reader; no live child and no leaked reader remains. The host-exit job remains
as the outer safety net for a provider that outlives a host crash.

Failure precedence is fixed, first match wins:

1. spawn failure -> `Spawn`;
2. deadline expiry -> `Timeout` (even if the child later exits);
3. response over `MAX_PROVIDER_RESPONSE_BYTES` -> `ResponseTooLarge`;
4. exit status with a nonzero code -> `Exit { code }` (exit 0 is the only
   success path, whether or not the response is usable);
5. stdin write failure -> `Write`;
6. stdout not UTF-8 -> `Encoding`;
7. stdout not one JSON `SetupResponse` -> `Malformed`;
8. `SetupResponse.contract != SETUP_CONTRACT` -> `Contract { found }`;
9. otherwise the typed response is returned, including `action: cancel`,
   non-empty `diagnostics`, and extra members (ignored by serde).

The request contract is checked before spawning: `request.contract !=
SETUP_CONTRACT` is `RequestContract`. Response stdout is the only protocol
channel; stderr is never parsed. An empty stdout from an exit-0 provider is
`Malformed`.

### E. Stub provider (`test-harness/src/bin/stub_setup_provider.rs`)

Add to `test-harness/Cargo.toml`:

```toml
[[bin]]
name = "flex-odbc-stub-provider"
path = "src/bin/stub_setup_provider.rs"
```

The stub is a test fixture, not a real provider. It is selected by
`--mode <name>` in its own argv; request values never appear in argv. With no
mode it behaves as `ok`. Every mode reads stdin to EOF first. Modes:

| Mode | Behavior |
|---|---|
| `ok` | Deserialize stdin into `SetupRequest` (exit 64 on failure), require `contract == SETUP_CONTRACT`, write `{"contract":"flex-odbc-setup/1","action":"ok","dsn":<request dsn>,"values":<request values>,"diagnostics":[]}`. |
| `cancel` | Same request validation, response `action: "cancel"`. |
| `malformed` | Write `{not json` and exit 0. |
| `wrong-contract` | Write a valid `ok` response whose `contract` is `flex-odbc-setup/2`, exit 0. |
| `unknown-action` | Write a valid-contract response with `action: "explode"`, exit 0. |
| `exit-3` | Write a valid `ok` response, then exit 3. |
| `slow` | Sleep 5000 ms, then write a valid `ok` response. |
| `oversize` | Stream 64 KiB chunks of `x` indefinitely, flushing each, so the host must stop at the cap and kill the process; a reader that waited for EOF would never return. |
| `empty` | Exit 0 with no stdout. |
| `stderr` | Write one line to stderr, then a valid `ok` response to stdout, exit 0. |
| `helper-hold` | After stdin EOF, spawn a helper (this binary in `--mode helper-sleep`) whose stdout is inherited, write the provider and helper pids to `--pid-file`, then sleep without writing a response. A direct-child kill leaves the helper holding the pipe open. |
| `helper-oversize` | Same helper spawn and pid-file write, then stream past `MAX_PROVIDER_RESPONSE_BYTES`; the helper holds stdout open after the provider stops writing. |
| `helper-sleep` | Internal helper mode: read stdin to EOF (null stdin), then sleep without writing stdout. Spawned only with inherited stdout by the helper-holding modes. |

The helper-holding modes require `--pid-file <path>` and write the provider pid
and the helper pid to it, one decimal per line, provider first. Other modes
ignore `--pid-file`. The helper survives `TerminateProcess` on the provider; only
terminating the per-invocation Job Object kills both.

The binary never writes to stdout outside the response. The `ok` and `cancel`
modes echo `dsn` and `values` so the test observes the round trip; they never
echo `secret_keys` values into argv.

### F. Tests

Unit tests in `sdk/src/setup/provider.rs` (`#[cfg(test)]`): request serde
shape and constants. Contract and process behavior in
`test-harness/tests/setup_provider.rs` against the stub, using
`env!("CARGO_BIN_EXE_flex-odbc-stub-provider")` and quoting the program path
in the command line (paths may contain spaces). No environment mutation, so
the test file needs no `EnvGuard`.

## Required unit tests

1. `SetupRequest::new` sets the contract, mode, driver, schema, `scope: user`,
   empty `values`/`secret_keys`, and default `flags`/`retry`.
2. A serialized request carries `"contract":"flex-odbc-setup/1"`, `mode` as
   `add`/`configure`/`connect_prompt`, `scope` as `user`/`system`, all keys,
   and JSON `null` for absent `dsn`/`hwnd`/`retry`.
3. A minimal response parses: contract, action, defaulted empty values and
   diagnostics, `dsn: None`; a full response keeps values, dsn, and
   diagnostics.
4. An unknown `action` string fails to deserialize (`Malformed` at invoke, a
   serde error at parse); a `contract` mismatch parses and is rejected by
   `invoke` as `Contract`.

## Required stub-provider tests (`test-harness/tests/setup_provider.rs`)

1. `from_command` on the quoted absolute stub path yields a provider whose
   `command().program` is the stub and whose default timeout is
   `DEFAULT_PROVIDER_TIMEOUT`; a request contract other than
   `SETUP_CONTRACT` is `RequestContract` before any spawn.
2. `from_command` rejects a relative program and a bare name with
   `ProviderError::Command`; a nonexistent absolute path is `Command`.
3. `from_config` maps `setup_provider: None` and a blank value to `None`, and
   a configured absolute command to `Some` with the same program.
4. `ok` round trip: dsn and values come back unchanged; action is `Ok`.
5. `cancel` returns `SetupAction::Cancel`.
6. `malformed` is `Malformed`; `empty` is `Malformed`; `wrong-contract` is
   `Contract { found }`; `unknown-action` is `Malformed`.
7. `exit-3` is `Exit { code: Some(3) }`.
8. `oversize` is `ResponseTooLarge`: the stub streams without end, so the
   test returning at all proves the reader stopped at the cap and the host
   killed the process rather than buffering or waiting for EOF.
9. `slow` with `.with_timeout(Duration::from_millis(200))` is `Timeout`, and
   the call returns without waiting 5 s.
10. `stderr` succeeds: stderr is not parsed and does not corrupt stdout.
11. `helper-hold` with a short deadline is `Timeout`. `invoke` runs on a
    helper thread and must arrive over `recv_timeout`, so a regression fails
    instead of hanging the suite. Both pids in `--pid-file` have exited
    (`process_exited`) and the process's thread count returns to its
    pre-invocation value, proving the per-invocation job killed the
    inherited-stdout helper and the reader thread was not leaked.
12. `helper-oversize` is `ResponseTooLarge { limit }` and passes the same
    bounded-return, both-pids-exited, and thread-count checks.

The reader-thread check counts this process's threads with the Windows
Toolhelp snapshot (`CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` filtered by
`GetCurrentProcessId`) before and after the invocation; it is an OS-level
check, not a timing assertion. It needs no SDK test seam. Run these two tests
with `--test-threads=1`, like the rest of the conformance suite, so another
test's transient pipe threads cannot perturb the count.

## Out of scope

- `engine.rs`, the add/configure/remove mode matrix, completion, retry, and
  the headless scripted dialog (phase 1d).
- Reading `SetupSchema`, merging DSN values, secret filtering, persistence,
  `SQLGetConfigMode`, and the `flex-odbc` driver-key fallback for setup.
- `ConfigDSN`/`ConfigDSNW`, the setup DLL, Win32 dialogs, and the Test button.
- Any FFI, proto, mock-sidecar, sample, capture, or baseline change. The
  driver's export table does not move.

## Docs

Update `DEVELOPMENT.md` after implementation: the setup module description
(provider contract and process supervision), the harness tree
(`src/bin/stub_setup_provider.rs`), a `test-harness/tests/setup_provider.rs`
test-tier row, and the unit-test count. Record any deferral in
`docs/archive/deferred.md`; do not hand-edit baselines.
