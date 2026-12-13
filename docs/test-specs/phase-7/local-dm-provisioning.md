# `scripts/test-dm.ps1` persistent non-elevated DM provisioning (Phase 7 tooling)

Task: `fix-local-dm-provisioning`. Test-tooling only: no driver, host, wire,
baseline, or CI-tier change. There is no ODBC entrypoint, Microsoft reference
call, or SQL Server capture, so the Reference-digest and capture-oracle sections
are not applicable. The contract is the architect's design for the writes
`scripts/test-dm.ps1` must make; the self-test below is the oracle.

## Purpose and non-goals

Goal: one elevated pass per worktree (`-Persist`) writes the feature-enabled
test DLL registration, the user DSN, and persistent TLS/token material; a
**non-elevated** lane then runs `.\scripts\test-dm.ps1 -RequireRun` against that
worktree's build without `-Provision`, and `-Unpersist` removes it once.

Non-goals: no change to driver, host, wire, mock, `test-data/expected/*`,
`function-baselines.json`, `query-baselines.json`, or `REQUIRED_SCENARIOS`; no
system trust-store write (the persisted self-signed certificate is trusted only
through the ADR 0008 decision 11 seam, exactly as `-Provision`); the lane path
never writes `HKLM` or the `HKCU:\SOFTWARE\ODBC` DSN tree and never removes or
rewrites the healthy registration; the CI `-Provision -RequireRun
-VerifyCleanup [-ClientSimulator]` path and `dm-tier` check name are unchanged;
defaults stay `-DriverName flex-odbc` / `-DsnName "flex-odbc Test"`.

## State directory and `provisioning.json`

Per-user because the elevated shell and the lane are the same Windows user:

`%LOCALAPPDATA%\flex-odbc-dm\<DriverName>\` containing `server-cert.pem`,
`server-key.pem`, `token.txt` (base64 of 32 random bytes, one line), and
`provisioning.json`. `<DriverName>` is validated for path-invalid characters,
path separators, `.`/`..`, and reserved names before any path is built.

`provisioning.json` (`version: 1`, UTF-8 JSON) records exactly:
`version`, `driverName`, `dsnName`, `dll`, `setupDll`, `setupSchema`,
`endpoint`, `port`, `certPath`, `keyPath`, `tokenPath`, `certNotAfter`,
`createdAt` (ISO-8601 UTC), `createdDriverKey`, `createdDriverListValue`,
`createdDriverListKey`, `createdIniRoot`, `createdSourcesValue`,
`createdSourcesKey`, `createdDsnKey`, and `createdParentKeys` (created
`HKCU:\SOFTWARE\ODBC` / `HKCU:\SOFTWARE` keys, deepest-first removal order). A
missing field, wrong `version`, or unparseable file is rejected with the path and
reason, never repaired or guessed. `-Persist` owns creation; `-Unpersist`
removes the directory, state file last; the lane run only reads it.

## Switch contract

| Invocation | Elevation | Contract |
|---|---|---|
| `-Persist` | required | One-time provisioning. Creates only absent state and never modifies a foreign key. Requires `target\test-dll\debug\flex_odbc.dll` (feature-enabled test DLL), the staged setup DLL, the staged `setup-schema.json`, and test infrastructure; fails with build guidance when absent. Picks a free `127.0.0.1` port at provision time and records it; mints a self-signed `localhost`/`127.0.0.1` leaf valid ~365 days, its key, and the token into the state directory. Writes the `HKLM` driver key (`Driver`, `Setup`, `TransportEndpoint https://127.0.0.1:<port>`, `ProtocolType=protobuf`, `TransportTlsServerName=localhost`, `TransportTokenFile`, `SetupSchema`), the `ODBC Drivers` value, the `HKCU` DSN key (`DSN`, `Driver`), and the `ODBC Data Sources` value. Performs no system trust-store write and starts no server. If the state exists and matches the staged paths, reports already provisioned and exits 0. If a driver/DSN key or list value exists but is not the one recorded in our state, or a recorded value differs, it FAILS and changes nothing. Any mid-way failure rolls back everything that invocation created. |
| `-Unpersist` | required | Requires the state file. Verifies the registered driver key still points at the recorded `Driver` path (and the recorded list/DSN set matches) before removing anything; on mismatch it FAILS and changes nothing. Removes exactly what `-Persist` recorded: driver key, `ODBC Drivers` value/key if created, DSN key and `ODBC Data Sources` value/key if created, any created parent key that is now empty, then the state directory, state file last. |
| no switch (auto-detect) | not required | With no state file for `-DriverName`, behavior is unchanged (current skip/registration path). With the state file present: validate it and the recorded files; require the registered `Driver`, `Setup`, `TransportEndpoint`, and `TransportTokenFile` to agree with the record; require the staged paths this worktree computes to equal the record (on mismatch, fail with guidance to `-Unpersist`/`-Persist` in this worktree); fail if `certNotAfter` is within one day. Then remove `FLEX_ODBC_ODBCINST_ROOT`, start the mock sidecar on the **recorded** port with the persisted cert/key/token, inject the persisted cert with `--test-trust-dll <recorded DLL> --test-trust-roots <persisted cert PEM>`, run the harness or client simulator as today, and reap the server in `finally`. Writes no registry key. `-VerifyCleanup` asserts only per-run resources (server stopped, per-run temp logs removed), never the registration or state directory. |
| `-Provision` | required | Ephemeral CI behavior byte-for-byte unchanged. One added guard: with our persistent state present for `-DriverName`, FAIL before any mutation with guidance to run without `-Provision` or run `-Unpersist` first. |
| `-SetupSmoke` | not required | With persisted self-signed material, FAIL before opening `odbcad32.exe` with the existing "odbcad32 cannot trust a self-signed certificate" explanation; it must not rely on `$script:TrustRoots` being set, which only `-Provision` does. |
| `-SelfTest` | not required | Stays unprivileged; gains the six cases below and expects no staged DLLs, no elevation, and no network. |

Parameter interactions and failure messages that matter:

- `-Persist` and `-Unpersist` are mutually exclusive and provisioning-only; either with `-Provision`, `-SelfTest`, `-SetupSmoke`, `-RequireRun`, `-VerifyCleanup`, or `-ClientSimulator` fails with a usage message.
- Non-elevated `-Persist`/`-Unpersist`: "requires an elevated 64-bit PowerShell".
- `-Provision` with state: "persistent provisioning exists at <path>; run without -Provision, or run -Unpersist first".
- Worktree mismatch: "the persisted driver records <dll>; this worktree stages <current>; run -Unpersist and -Persist from this worktree".
- Expiring certificate: "the persisted server certificate expires <date>; run -Unpersist then -Persist to rotate".
- Fixed port still held after the bounded retry: "the recorded port <port> is still in use after N attempts; stop the holder or rotate".
- Foreign key: "the driver key <key> exists but is not the one recorded in <state>; refusing to modify it".

## Invariants

1. The lane run is non-elevated and statically writes no `HKLM` or
   `HKCU:\SOFTWARE\ODBC` key; no `New-Item`/`New-ItemProperty`/`Remove-Item` on
   the registration path executes in that mode. The registration is read-only
   input.
2. `-Persist` and `-Unpersist` write only the resources recorded in
   `provisioning.json`, never a key that existed before the invocation.
3. Each run is hermetic: the server starts on the recorded fixed port and is
   stopped and reaped on every exit path (`try`/`finally`); per-run server logs
   live in a unique temp directory removed at the end and never in the state
   directory.
4. `-RequireRun` turns every skip, harness `SKIP:`, no-`PASS`, and client
   simulator "DM mode skipped" into a failure in both modes.
5. A bounded fixed-port rebind (about 10 attempts over a few seconds) tolerates
   a listener still closing from the prior run, then fails naming the port.
6. The state directory is read-only to the lane run; only `-Unpersist` removes
   it. Certificate rotation is `-Unpersist` then `-Persist`, which also picks a
   new port and token.
7. No `test-data/expected/*`, baseline, `REQUIRED_SCENARIOS`, `sdk/`, `proto/`,
   `samples/`, mock, or `.github/workflows/` file is modified.
8. Concurrent lanes use distinct `-DriverName`/`-DsnName`; the `HKLM` key is
   global per driver name, so two worktrees cannot hold the same default name
   provisioned at once.

## Self-test cases (`-SelfTest`, unprivileged)

One line per case; output is `self-test <case>: pass|skip|fail - <detail>` and a
final count, exit 0 when nothing failed.

| Case | Concrete assertions |
|---|---|
| `persistent-material` | Mint into a temp state dir under `%TEMP%` (never the real `%LOCALAPPDATA%` tree): `server-cert.pem`, `server-key.pem`, `token.txt` exist; the PEM parses to an X509 certificate with SANs `localhost` and `127.0.0.1` and `NotAfter > UtcNow + 300 days`; the token base64-decodes to 32 bytes; removal deletes the directory. |
| `state-roundtrip` | Write a synthetic `provisioning.json` with every field, read it back, and compare each field; deleting one required field is rejected; truncated/corrupt JSON is rejected; an unknown `version` is rejected. All under a temp state dir. |
| `endpoint-parse` | `https://127.0.0.1:54321` yields port 54321 and round-trips to the same string; `http://...`, a missing port, a non-numeric port, and a port outside 1-65535 are rejected without throwing an unhandled error. |
| `persistent-run-context` | A fake driver key under `HKCU:\SOFTWARE\FlexOdbcTests\...` plus a temp state dir resolves to the recorded DLL/endpoint/port/cert/key/token; a recorded `Driver` differing from the key value is rejected; a missing cert, key, or token file is rejected. Uses an injectable key path; never `HKLM` or the real DSN keys. |
| `sidecar-rebind` | With temp material on a fixed free port, start `target\debug\flex-odbc-mock-sidecar.exe` on that exact port, wait for the listening line, connect a TCP client and close, stop the server, start again on the same port within the bounded retry, connect again, stop; assert the port in the listening line is unchanged both times and no process remains. Report `skip` when the mock sidecar binary is absent. |
| `no-collateral` | Snapshot the real `HKCU:\SOFTWARE\ODBC\ODBC.INI` tree and the `HKLM` driver/list keys before and after all cases; assert state-for-state equality (names, kinds, data, absence) and that `HKCU:\SOFTWARE\ODBC` existence is unchanged; every fake key stays under `HKCU:\SOFTWARE\FlexOdbcTests`. |

## Operator acceptance steps

```powershell
# Once per worktree, elevated: build inputs, then provision.
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
cargo build -p flex-odbc-test-harness
.\scripts\build-sdk.ps1
.\scripts\test-dm.ps1 -Persist

# Lane, NON-elevated, from the same worktree.
.\scripts\test-dm.ps1 -RequireRun
.\scripts\test-dm.ps1 -RequireRun -VerifyCleanup
.\scripts\test-dm.ps1 -RequireRun -ClientSimulator
.\scripts\test-dm.ps1 -SelfTest

# Teardown, elevated.
.\scripts\test-dm.ps1 -Unpersist
```

Acceptance: the non-elevated commands exit 0 against the worktree's own DLL;
repeat `-RequireRun` works (fixed-port rebind); the `HKLM` registration and
`HKCU` DSN tree are unchanged by the lane commands; `-VerifyCleanup` lists no
per-run residue; `-Unpersist` restores the pre-`-Persist` state. Rotation is
`-Unpersist` + `-Persist` before `certNotAfter` (the lane run fails inside one
day). With the persisted self-signed setup, `-SetupSmoke` fails with the
self-signed explanation and is not an acceptance step.

## Documentation requirements

- `BUILD.md`: a short subsection under Testing (near the test-DLL feature
  paragraph and the DM `abi`-job paragraph) stating the one-time elevated
  `-Persist`, the non-elevated `-RequireRun` lane command, `-Unpersist`, the
  per-worktree/`-DriverName` scoping, the state directory and ~365-day
  certificate rotation, that no system trust store is written, and that
  `-SetupSmoke` is unavailable with the persisted self-signed material.
- `DEVELOPMENT.md`: extend the `test-dm.ps1` paragraph (~464-501) and the DM
  section (~848-891) with persistent mode (auto-detect, read-only registration,
  fixed port, per-worktree scope, expiry), and add command-list entries near
  ~921-925 for `-Persist`, non-elevated `-RequireRun`, and `-Unpersist`.
- The script header comment block gains the matching usage lines as part of the
  coder's edit.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no capture, no
  `PENDING_REPLAY` entry, no `step_matches`. The six self-test cases are script
  assertions run by `.\scripts\test-dm.ps1 -SelfTest`, not the harness; each is
  `replay: n/a` / `portability: n/a` (tooling, not an ODBC scenario).

## Conflicts / pending

- None against the ODBC reference (no entrypoint). One scope nuance to hold the
  implementation to: the `HKLM` driver key is global per `-DriverName`, so the
  "per-worktree" registration is per worktree only because the recorded DLL
  paths point into that worktree; concurrent worktrees need distinct names.
