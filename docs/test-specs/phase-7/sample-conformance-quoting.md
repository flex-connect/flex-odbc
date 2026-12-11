# Sample conformance `--sidecar` quoting (Phase 7, CI/tooling)

This is a CI/tooling hotfix, not an ODBC function. There is no SQL Server
capture, no baseline scenario, and no reference digest. The fixture is the
`-SelfTest` below plus its gate wiring.

## Current mechanism

- `.github/actions/sample-conformance/action.yml` forwards `sidecar-prefix` and
  `sidecar-path` to `scripts/sample-conformance.ps1` as environment variables.
- `scripts/sample-conformance.ps1` builds one value,
  `New-SidecarCommandLine`: `'"' + $path + '"'`, or `$prefix + ' "' + $path + '"'`,
  and invokes the harness twice with it (`--dll <dll> --sidecar <value>`, then
  `--dll <dll> --replay --queries --sidecar <value>`).
- The three sample jobs (`samples_rust`, `samples_csharp`, `samples_java`) call
  that action. The required check names and the jobs' dependency shape are
  unchanged.

## Two-parse failure mode

1. **PowerShell native-argument marshalling.** `& $harness ... --sidecar $value`
   turns each PowerShell argument into a token on the child command line. In
   `Standard`/`Windows` mode an embedded double quote is backslash-escaped and
   survives; in `Legacy` mode (Windows PowerShell 5.1, pwsh 7.2 and earlier, or
   an explicit `Legacy`) the already-quoted value is wrapped in another pair of
   quotes without escaping, or appended raw. Either way the inner quotes are
   consumed by the first parse.
2. **The harness's own split.** `test-harness/src/main.rs` stores the `--sidecar`
   argv element verbatim, and `crates/flex-odbc-test-support/src/grpc_fixture.rs`
   re-splits it with `CommandLineToArgvW` (`split_command_line`) before spawning.
   It requires a command line whose program is quoted: `"C:\path with space\mock
   sidecar.exe"` or `dotnet "C:\path with space\sidecar.dll"`.

When only the second parse is handed an unquoted path, the harness receives one
argv element containing spaces, `split_command_line` yields several tokens, and
the spawn targets a truncated program. When the first parse strips the quotes
(Legacy), the same happens one step earlier.

## Empirical evidence (2026-12-11, this worktree)

- Host: pwsh 7.6.11 on Windows 11. The ambient
  `$PSNativeCommandArgumentPassing` value could not be read through this
  session's restricted tool surface; its observed behavior is the Windows
  default (`Windows`).
- Built the harness and mock into a target directory whose path contains
  spaces: `cargo build -q -p flex-odbc-test-harness --target-dir
  "C:\Users\xsgao\AppData\Local\Temp\flex odbc quoting probe\target"`.
- Quoted value (as production builds it):
  `cargo run -q -p flex-odbc-test-harness -- --library --sidecar '"C:\...\flex
  odbc quoting probe\target\debug\flex-odbc-mock-sidecar.exe"'` printed
  `PASS  "<the quoted path>"` and `all 1 sidecar(s) passed` (exit 0). The
  harness echoed the exact quoted command line, so the embedded quotes survived
  the native marshal and Cargo's re-quote into the harness argv.
- Unquoted value: the same invocation without the inner quotes failed with
  `could not start ...: spawn "...": The system cannot find the file specified.
  (os error 2)` (exit 1). This proves the harness's second parse needs the
  quotes.
- A direct `& $harness` run and a forced `Legacy` run could not be executed
  here: this session's tool surface permits only allow-listed build commands.
  `Legacy` is red by construction (the binder adds or drops quotes without
  escaping them), so the self-test below is red until the hardening lands.

Net: the current path is already safe on the Windows-default mode, so the
deferred entry's `Start-Process -ArgumentList` mechanism is stale. The latent
defect is the `Legacy` first parse (Windows PowerShell 5.1 and older pwsh), and
the fix must not depend on the caller's mode.

## Rule the coder must enforce

- The harness must receive exactly one `--sidecar` argv element whose value is
  the quoted command line, for any workspace path, under every host native
  argument-passing mode, including a host where `$PSNativeCommandArgumentPassing`
  does not exist (Windows PowerShell 5.1 legacy).
- Keep `New-SidecarCommandLine` as the single construction site and
  `Invoke-SampleHarness` as the single invocation site.
- Acceptable fix: a mode-independent invocation that passes one pre-built,
  CRT-escaped argument string (for example `Start-Process`/`ProcessStartInfo`
  with the command line assembled by the same helper), or, on hosts that have
  the preference, pinning `$PSNativeCommandArgumentPassing = 'Standard'` inside
  the invocation helper before the native call.
- Unacceptable: a string comparison only; special-casing the local default mode;
  weakening the assertion; any driver, harness, or sample change.

## Self-test

- Location: `scripts/sample-conformance.ps1 -SelfTest`.
- Seam: it calls the same `New-SidecarCommandLine` and `Invoke-SampleHarness`
  that the CI path calls, so the test locks the real construction and native
  invocation.
- Hermetic: stages the mock at
  `%TEMP%\flex odbc quoting <guid>\mock sidecar.exe`, runs
  `--library --sidecar <value>`, and removes the directory in `finally`. No
  network, no artifacts directory, no sample builds.
- Modes: probes `Legacy`, `Standard`, and (on Windows) `Windows` when the host
  has `$PSNativeCommandArgumentPassing`; on a host without it, probes its
  inherent Legacy behavior. It never trusts the machine's current default.
  The mode is pinned inside `Invoke-SampleHarness`, not inherited.
- Assertion per mode: harness exit code 0 **and** captured output contains
  `PASS  <value>` (the harness echoes the exact `--sidecar` value it received).
  A failure prints the mode, exit code, and captured stdout/stderr and exits 1.
- Wiring: `scripts/test.ps1` calls it immediately after
  `cargo build -q -p flex-odbc-test-harness` (which produces both binaries) and
  throws on a non-zero result, so the D3 gate runs it.
- Expected before hardening: `Legacy` fails; `Standard`/`Windows` pass; the
  overall self-test exits 1.

## Expected post-fix behavior

- Every probed mode passes, so the CI `shell: pwsh` path and a Legacy/5.1
  caller both deliver one correctly quoted `--sidecar` value. The self-test
  turns green and stays the regression lock.

## Replay plan

- No ODBC scenarios: no names, no expected-outcomes table, no
  `REQUIRED_SCENARIOS`, no function/query baselines, no `PENDING_REPLAY`, and no
  `replay`/`portability` classification (this is not a driver behavior).
- Fixture commit: the `-SelfTest` and the `scripts/test.ps1` invocation precede
  the hardening commit.
- Assertions: harness exit code plus the `PASS` line match; not `step_matches`.

## Conflicts / pending

- The current default-mode path is already safe, so this deferred entry is
  partly stale: the `Start-Process -ArgumentList` description does not match
  current main (the composite action calls the script, which uses `&`). The
  remaining defect is the `Legacy` first parse.
- `docs/deferred.md` entry `2026-12-06 — Sample-job conformance quoting is not
  workspace-space-safe` is to be resolved by the implementation.
- The CI section of `docs/roadmap.md` should record the rule. The architect owns
  that edit and the `docs/deferred.md` resolution; this spec does not change
  either file.
- Windows PowerShell 5.1 has no `$PSNativeCommandArgumentPassing`, and
  `scripts/test.ps1` already invokes `powershell` for one check, so a 5.1 host
  is a realistic local runner; the fix should therefore be mode-independent
  rather than pwsh-only.
