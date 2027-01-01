# `scripts/build-sdk.ps1` launch-mode registration (Phase 7)

This spec pins the `-Register`/`-RegisterOnly` launch-mode surface of
`scripts/build-sdk.ps1`: new parameters, mode selection, launch-mode
provisioning and placeholder substitution, the registry value map, validation
order and messages, the pure helper seams, and the unprivileged self-test
matrix. It adds no ODBC entrypoint and changes no host behavior.

## Reference

This is PowerShell tooling, not an ODBC entrypoint. There is no Microsoft ODBC
reference page to fetch, no SQL Server scenario, no baseline capture, no
`REQUIRED_SCENARIOS` change, and no replay. The normative sources are:

- ADR 0021 decisions 1-3 and 8 (`docs/adr/0021-sidecar-launch.md`) - the
  launch values, the shared process, the lifecycle, and the host-chosen port.
- `sdk/src/config.rs` `validate_launch_path`, `validate_launch_args`, and
  `parse_launch_timeout` - the host rules the script mirrors.
- `BUILD.md`, the driver-value table and "To enable **launch mode**" - the
  operator-facing contract the script must produce.
- `docs/developer/grpc-deployment.md`, "Host-launched sidecar" - the value semantics.

## Reference digest

### ADR 0021 decision 1, launch values (verbatim)

| Value | Meaning |
|---|---|
| `SidecarLaunchExecutable` | Absolute path to the sidecar executable. Present and non-empty enables launch mode. |
| `SidecarLaunchArgs` | Argument text appended after the executable. Must contain `{port}` in launch mode; the host substitutes the decimal port it chose. Otherwise passed verbatim; no shell, no variable expansion, no split by the host. |
| `SidecarLaunchTimeoutMs` | Optional readiness deadline in milliseconds. Absent or empty is `10000`; `0` disables the deadline; a negative or non-numeric value is unusable. |
| `SidecarIdleTimeoutMs` | Optional idle-stop grace in milliseconds. Absent or empty is `300000`; `0` disables the idle stop; a negative or non-numeric value is unusable. It does not enable launch mode by itself. |

> `TransportEndpoint` is required only when launch mode is off. In launch mode
> the host derives the endpoint: it chooses a free loopback port and dials
> `https://127.0.0.1:<port>`, so a configured `TransportEndpoint` is not read
> (decision 8).

A key with `SidecarLaunchExecutable` present must satisfy all of the following or it is
present-but-unusable (`IM001` on the connect entrypoints, host-only
environment):

- `SidecarLaunchExecutable` is absolute, exists, and is a file;
- `SidecarLaunchArgs` is present and contains `{port}`;
- `SidecarLaunchTimeoutMs` parses if present;
- `SidecarIdleTimeoutMs` parses if present;
- the TLS/token material satisfies the loopback credential rule (a token file
  or a client certificate pair; a loopback endpoint with neither is `IM001`).

### ADR 0021 decision 3, lifecycle (verbatim, spawn steps 1-2)

> At the first `SQLAllocHandle(SQL_HANDLE_ENV)` that needs the launched server:
>
> 1. Validate the launch values (decision 1) before spawning.
> 2. Choose a free loopback port (decision 8), substitute it for every `{port}`
>    in `SidecarLaunchArgs`, and create the child with the executable quoted as
>    the first command-line token, the substituted args appended verbatim, the
>    host environment inherited, and the child's current directory set to the
>    executable's directory. The host creates no stdin/stdout/stderr pipes; the
>    child inherits the host's standard handles, so sidecar stderr stays visible
>    and a full pipe buffer cannot deadlock it.

Note (2026-12-20, `launch-failure-diagnostics`): the "no stdin/stdout/stderr
pipes" sentence above is superseded: stdin is the launch-material pipe
(`launch-owned-material.md`, ADR 0021 decision 9) and stderr is a drained,
redacted, mirrored pipe (ADR 0032,
`docs/test-specs/phase-7/launch-failure-diagnostics.md`); stdout stays
inherited.

### ADR 0021 decision 8, the host chooses a random loopback port (verbatim)

> `SidecarLaunchArgs` must contain `{port}`; without it the sidecar cannot learn
> the address, so the key is present-but-unusable (`IM001`). The substitution is
> a literal replacement of the token, not shell or `%VAR%` expansion.

### `sdk/src/config.rs` host rules (verbatim)

```rust
/// Validate a `SidecarLaunchExecutable` executable: absolute, existing, and a file.
fn validate_launch_path(raw: &str) -> Result<PathBuf, ConfigError> {
    let path = PathBuf::from(raw);
    let invalid = |reason: &'static str| ConfigError::InvalidLaunchPath {
        value: raw.to_owned(),
        reason,
    };
    if !path.is_absolute() {
        return Err(invalid("the path must be absolute"));
    }
    if !path.exists() {
        return Err(invalid("the file does not exist"));
    }
    if !path.is_file() {
        return Err(invalid("the path is not a file"));
    }
    Ok(path)
}

/// Validate `SidecarLaunchArgs` in launch mode: required, non-blank, and must
/// contain the literal `{port}` token the host replaces. The text is kept
/// verbatim; the only transformation is that substitution.
fn validate_launch_args(raw: Option<&str>) -> Result<String, ConfigError> {
    let Some(args) = raw.filter(|args| !args.trim().is_empty()) else {
        return Err(ConfigError::InvalidLaunchArgs {
            value: raw.unwrap_or_default().to_owned(),
            reason: "SidecarLaunchArgs is required in launch mode",
        });
    };
    if !args.contains("{port}") {
        return Err(ConfigError::InvalidLaunchArgs {
            value: args.to_owned(),
            reason: "SidecarLaunchArgs must contain the {port} token",
        });
    }
    Ok(args.to_owned())
}

/// Parse a launch timeout: decimal milliseconds, absent or empty is `default`,
/// and `0` disables it (`None`).
fn parse_launch_timeout(
    property: &'static str,
    raw: Option<&str>,
    default: Duration,
) -> Result<Option<Duration>, ConfigError> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(Some(default));
    };
    let millis: u64 = text
        .parse()
        .map_err(|_| ConfigError::InvalidLaunchTimeout {
            property,
            value: text.to_owned(),
        })?;
    Ok((millis != 0).then(|| Duration::from_millis(millis)))
}
```

## Parameters (the coder adds these to the `param` block)

| Parameter | Type | Default | Rule |
|---|---|---|---|
| `-SidecarLaunchExecutable` | `[string]` | `''` | Absolute path to an existing executable file. Trimmed; present and non-empty selects launch mode. |
| `-SidecarLaunchArgs` | `[string]` | `''` | One verbatim argument string. Required in launch mode and must contain the literal token `{port}`. |
| `-SidecarLaunchTimeoutMs` | `[string]` | `'10000'` | Decimal milliseconds, digits only. Empty or whitespace is `10000`; `0` is accepted. |
| `-SidecarIdleTimeoutMs` | `[string]` | `'300000'` | Decimal milliseconds, digits only. Empty or whitespace is `300000`; `0` is accepted. |

The two timeout parameters are `[string]`, not `[int]`/`[long]`, deliberately:
a numeric parameter type makes PowerShell reject `-SidecarLaunchTimeoutMs abc`
at parameter binding, before the script's fail-fast block, with a binding
message instead of the script's own message; and the host rule "absent or
empty is the default" has no numeric spelling. The script parses the text with
`[uint64]::TryParse` after `Trim()`, which accepts exactly `u64` decimal and
rejects a sign, a thousands separator, a fraction, a hex prefix, and overflow.

`-SidecarLaunch*` is only read when `-Register` or `-RegisterOnly` is present;
without either, the parameters are inert and unvalidated, like
`-TransportEndpoint` today. `-SelfTest` still short-circuits before all of it.

## Mode selection

`$launchMode` is `-not [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)`; the value
is trimmed before every check and before it is written.

| `-SidecarLaunchExecutable` (trimmed) | `-TransportEndpoint` | Mode |
|---|---|---|
| empty | empty | local (existing behavior) |
| empty | non-empty | explicit remote (existing behavior) |
| non-empty | empty | launch |
| non-empty | non-empty | error |

Launch mode is a third mode beside local and explicit remote. It rejects:

- `-TransportEndpoint` when non-empty: `-SidecarLaunchExecutable and -TransportEndpoint
  are mutually exclusive; launch mode derives the endpoint from a host-chosen
  loopback port.`
- `-Port` when the caller supplied it (test `$PSBoundParameters`, as the
  explicit path already does): `-Port is not used in launch mode; the host
  chooses a free loopback port.`
- `-TokenFile` when non-empty: `-TokenFile is not accepted in launch mode; the
  token is minted under %LOCALAPPDATA%\flex-odbc\local\<DriverName>.`

The local-mode `-TokenFile` rejection and the explicit-mode rules
(`Assert-ExplicitEndpoint`, `-TokenFile` required and existing) are unchanged.

## Launch-mode provisioning

Launch mode provisions the same per-user material local mode provisions, with
the same helper (`Initialize-LocalMaterial`) and therefore the same
mint-or-reuse rules:

- directory `%LOCALAPPDATA%\flex-odbc\local\<DriverName>\`
  (`Get-LocalStateDirectory`);
- `server-cert.pem` (self-signed, CN=localhost, SAN DNS:localhost and
  IP:127.0.0.1, minted when absent, unreadable, or expiring within a day),
  `server-key.pem` (PKCS#8, ACL-restricted), and `token.txt` (32 random bytes,
  base64, ACL-restricted);
- the public certificate imported into `Cert:\CurrentUser\Root` exactly as
  local mode does (`Add-LocalTrustedCertificate`); `-NoTrustStore` skips the
  import and prints the manual command and warning instead.

Launch mode writes `TransportTlsServerName = -TlsServerName` (default
`localhost`), which is the name the minted certificate presents; it writes no
`TransportEndpoint` and no client certificate pair.

The elevated `-RegisterOnly` half does not provision: it receives the resolved
executable, the caller's expanded `-SidecarLaunchArgs`, the normalized
timeouts, and the caller's token path (`-LaunchTokenFile`), and writes them
unchanged. This matches local mode's "parent provisions, elevated half writes"
pattern and keeps one token source even when UAC elevates to a different
administrator account; in that cross-user case the elevated half fails its
token-file existence check, as local mode already does, instead of writing a
key the caller's host cannot use.

### Placeholder substitution

`-SidecarLaunchArgs` is written after a literal substitution of four tokens:

| Token | Replaced with |
|---|---|
| `{token}` | the minted/reused absolute `token.txt` path |
| `{cert}` | the minted/reused absolute `server-cert.pem` path |
| `{key}` | the minted/reused absolute `server-key.pem` path |
| `{port}` | **not substituted by the script**; written literally for the host to replace per spawn |

Rules: ordinal and case-sensitive; every occurrence of each of the three
material tokens is replaced; no other text is changed; the script adds no
quoting (the operator's template carries its own quotes, e.g. `--tls-cert
"{cert}"`); and an argument string that contains none of `{token}`, `{cert}`,
`{key}` is written unchanged (its `{port}` still present because that was
validated). The written value is exactly `Expand-LaunchArguments` of the
template against the material the same run resolved.

## Registry value map

`Register-Driver` builds the values through `New-DriverValueMap` and removes
the names from `Get-DriverValueRemovals` instead of writing a literal
`[ordered]` table. Both helpers are pure: no registry, file, or store access.

Launch mode writes (in addition to the unchanged `Driver`, `Setup`,
`APILevel=1`, `ConnectFunctions=YYN`, `DriverODBCVer=03.50`, `FileUsage=0`,
`SQLLevel=0`, `SetupSchema`):

| Value | Written from |
|---|---|
| `ProtocolType` | `protobuf` (unchanged) |
| `TransportTlsServerName` | `-TlsServerName` (default `localhost`) |
| `TransportTokenFile` | the minted/reused absolute `token.txt` path |
| `SidecarLaunchExecutable` | the resolved absolute executable path |
| `SidecarLaunchArgs` | the substituted template |
| `SidecarLaunchTimeoutMs` | the normalized decimal text |
| `SidecarIdleTimeoutMs` | the normalized decimal text |

Launch mode writes **no** `TransportEndpoint`.

Removals:

- launch mode: `SidecarCommand`, `TransportType`, `IpcTimeoutMs`,
  `TransportTlsCa` (unchanged), plus a stale `TransportEndpoint`, so the key
  states exactly one mode and a leftover local endpoint cannot mislead an
  operator (the host ignores it in launch mode);
- local and explicit modes (unchanged set): `SidecarCommand`, `TransportType`,
  `IpcTimeoutMs`, `TransportTlsCa`, plus `SidecarLaunchExecutable`, `SidecarLaunchArgs`,
  `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs`.

`TransportTlsCert`/`TransportTlsKey` stay untouched in every mode, as today.

## Validation order and messages

All launch validation runs in the existing fail-fast block (before elevation
and before any build output) and again on the elevated `-RegisterOnly` half:

1. `Assert-DriverName` (unchanged, first).
2. `Resolve-RegistrationMode` - the mode table and the conflict messages above,
   plus the unchanged local `-TokenFile` rejection.
3. Launch mode, in this order:
   1. `Assert-LaunchExecutable`:
      - not rooted: `-SidecarLaunchExecutable must be an absolute path; got '<value>'.`
      - missing: `-SidecarLaunchExecutable was not found: <value>`
      - directory: `-SidecarLaunchExecutable must be a file, not a directory: <value>`
   2. `Test-LaunchArguments`; a reason throws
      `-SidecarLaunchArgs is unusable: <reason>.` with the reasons
      `the arguments are empty` and
      `the arguments must contain the literal {port} token`.
   3. `ConvertTo-LaunchTimeoutMilliseconds -Property 'SidecarLaunchTimeoutMs'`.
   4. `ConvertTo-LaunchTimeoutMilliseconds -Property 'SidecarIdleTimeoutMs'`.
      Both throw
      `-<Property> '<text>' is not a decimal millisecond count (0 disables it).`
4. Local mode: `Assert-LocalPort` (unchanged).
5. Explicit mode: `Assert-ExplicitEndpoint`, `-TokenFile` required and existing
   (unchanged).
6. `-SampleData` existence (unchanged, shared).

`-Register` (non-only) runs this block before the build; `-RegisterOnly` runs
it before the elevated registry write. The elevated re-launch passes the
resolved `-SidecarLaunchExecutable`, the expanded `-SidecarLaunchArgs`, the normalized
decimal timeouts, and the caller's token path (`-LaunchTokenFile`); it
re-validates them and writes the supplied values without minting or importing
the trust root. The already-elevated `-Register` path writes the same expanded
value, so both paths produce one result.

## Helper seams

All helpers are pure or write only under the caller's directory; none touches
`HKLM`/`HKCU`, the trust store, or the network, so `Invoke-BuildSdkSelfTest`
can call them.

| Helper | Inputs | Output | Throws |
|---|---|---|---|
| `Resolve-RegistrationMode` | `[string]$SidecarLaunchExecutable, [string]$TransportEndpoint, [string]$TokenFile, [switch]$PortSupplied` | `[pscustomobject]@{ Mode = 'launch'\|'local'\|'explicit' }` | the four conflict messages |
| `Assert-LaunchExecutable` | `[string]$Path` | the resolved absolute path (`(Resolve-Path -LiteralPath).Path`) | relative, missing, directory |
| `Test-LaunchArguments` | `[string]$Arguments` | `$null` when usable, else a reason string | never |
| `ConvertTo-LaunchTimeoutMilliseconds` | `[string]$Text, [string]$Property, [uint64]$Default` | `[uint64]` milliseconds (`0` allowed) | non-numeric, negative, overflow |
| `Expand-LaunchArguments` | `[string]$Arguments, [string]$TokenPath, [string]$CertPath, [string]$KeyPath` | `[string]` with the three material tokens substituted, `{port}` literal | never |
| `Assert-LaunchConfiguration` | `[string]$SidecarLaunchExecutable, [string]$SidecarLaunchArgs, [string]$SidecarLaunchTimeoutMs, [string]$SidecarIdleTimeoutMs` | `[pscustomobject]@{ Executable; Args; LaunchTimeoutMs; IdleTimeoutMs }` | composes the three assertions above, in order |
| `Initialize-LaunchDeployment` | `[string]$DriverName, [string]$SidecarLaunchArgs, [switch]$NoTrustStore` | `[pscustomobject]@{ StateDirectory; CertPath; KeyPath; TokenPath; Args; TlsServerName }` | `LOCALAPPDATA` absent |
| `New-DriverValueMap` | `[string]$DriverDll, [string]$SetupDll, [string]$SetupSchema, [string]$TlsServerName, [string]$TokenFile, [string]$TransportEndpoint, [string]$SidecarLaunchExecutable, [string]$SidecarLaunchArgs, [uint64]$SidecarLaunchTimeoutMs, [uint64]$SidecarIdleTimeoutMs` | `[ordered]` dictionary, name → string | never |
| `Get-DriverValueRemovals` | `[switch]$LaunchMode` | `[string[]]` | never |

`New-DriverValueMap` selects launch mode by `-not
[string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)`; in launch mode it omits
`TransportEndpoint` and writes the four `Sidecar*` values, in non-launch mode
it does the reverse. `Resolve-Registration` gains `[switch]$LaunchMode`, the
four launch values, and `[string]$LaunchTokenFile` (internal: the elevated
half's caller-provisioned token, which suppresses provisioning) and returns the
launch fields alongside the existing
`TransportEndpoint`/`TlsServerName`/`TokenFile`/`SampleData`; `Register-Driver`
gains `-SidecarLaunchExecutable`, `-SidecarLaunchArgs`, `-SidecarLaunchTimeoutMs`,
`-SidecarIdleTimeoutMs`, uses the two helpers, and prints the launch summary
(the state directory, minted/reused status, the expanded arguments, and a line
saying the host starts the sidecar at the first environment allocation) in
place of the manual "Run the sample sidecar" block. `BUILD.md` documents the
new switches (the coder edits it).

## Self-test matrix

`Invoke-BuildSdkSelfTest` gains five cases, in this order, after
`drivername-validation`. Every case calls the helpers above and writes only
under the existing `$tempRoot`, which the function already deletes.

| Case name | Assertions |
|---|---|
| `launch-inputs` | `Test-LaunchArguments` rejects `''`, `'   '`, and `'--bind 127.0.0.1:8443'`; accepts `'--bind 127.0.0.1:{port}'` and `'--a {port} --b {port}'`. `Assert-LaunchExecutable` returns the resolved path for a file created under `$tempRoot`, and throws for `'relative\sidecar.exe'`, a missing absolute path, and `$tempRoot` itself (a directory). |
| `launch-mode-conflicts` | `Resolve-RegistrationMode` throws for `-SidecarLaunchExecutable` + `-TransportEndpoint`, `-SidecarLaunchExecutable` + `-PortSupplied`, `-SidecarLaunchExecutable` + `-TokenFile`, and local + `-TokenFile`; returns `launch` for `-SidecarLaunchExecutable` alone, `local` for neither, `explicit` for `-TransportEndpoint` + `-TokenFile`. |
| `launch-timeout-parse` | `'10000'` → 10000, `'0'` → 0, `''` → the default, `' 250 '` → 250, `'300000'` → 300000; `'abc'`, `'-1'`, `'1.5'`, `'0x10'`, and `'18446744073709551616'` (u64 overflow) all throw; the thrown message names the `-Property` passed. |
| `launch-arg-substitution` | For material minted under `$tempRoot\launch`, `Expand-LaunchArguments` on `--tls-cert "{cert}" --tls-key "{key}" --token-file "{token}" --bind 127.0.0.1:{port}` equals the literal expected string with the three absolute paths, still contains `{port}`, and contains none of `{cert}`, `{key}`, `{token}`; `--bind 127.0.0.1:{port}` (no material token) is unchanged; `{CERT}` is unchanged (case-sensitive). |
| `launch-value-map` | Non-launch `New-DriverValueMap` has `TransportEndpoint` and none of the four `Sidecar*` names, and `Get-DriverValueRemovals` (non-launch) contains all four; launch `New-DriverValueMap` has the four `Sidecar*` names and `ProtocolType=protobuf`, no `TransportEndpoint`, and decimal timeout text (`'0'`, `'300000'`), and `Get-DriverValueRemovals -LaunchMode` contains `TransportEndpoint` and none of the four. |

The cases are expected to FAIL (red) with the helper functions absent; that is
the intended test-first state. Each case reports one `Detail` naming the first
failed assertion.

## Expected outcomes

| Case | Red now (helpers absent) | Green after implementation |
|---|---|---|
| `launch-inputs` | fail: command not found | pass |
| `launch-mode-conflicts` | fail: command not found | pass |
| `launch-timeout-parse` | fail: command not found | pass |
| `launch-arg-substitution` | fail: command not found | pass |
| `launch-value-map` | fail: command not found | pass |
| `material-mint`, `material-reuse`, `material-expiry`, `token-reuse`, `endpoint-parse`, `drivername-validation`, `no-collateral` | pass (unchanged) | pass |
| `selftest-residue` | reports only when a residue directory survives (absent from a clean run) | same |

`.\scripts\build-sdk.ps1 -SelfTest` exits 1 while any case fails and prints
one `self-test <name>: pass|fail - <detail>` line per case.

## Replay plan (none)

- Not an ODBC entrypoint: no `DriverApi` method, no scenario filter, no
  `PENDING_REPLAY` entry, no `step_matches`, no `REQUIRED_SCENARIOS` change, no
  `tools/sqlserver-baseline` scenario, and no baseline capture. Nothing under
  `test-data/` changes.
- Test location: the in-file `Invoke-BuildSdkSelfTest` in
  `scripts/build-sdk.ps1`, run with
  `.\scripts\build-sdk.ps1 -SelfTest` (PowerShell). It is unprivileged by
  construction: the existing `no-collateral` case asserts
  `Cert:\CurrentUser\Root` and `HKCU:\SOFTWARE\ODBC` are unchanged.
- Observation: the case result lines only. The elevated registry write, the
  trust import, and `Initialize-LaunchDeployment` are not self-tested; they are
  verified by a manual `-Register` run (documented in `BUILD.md`) and by the
  existing `no-collateral` guard.

## Conflicts / pending

- **Timeout parameters are `[string]`.** A numeric parameter type would reject
  a non-numeric value with a PowerShell binding message before the script's own
  validation, and could not express "empty means the default". The self-test
  asserts the helper contract, not the parameter type; a coder that uses
  `[uint64]` breaks `launch-timeout-parse` and the "before any build output"
  ordering.
- **Launch mode removes a stale `TransportEndpoint`.** The host never reads it
  in launch mode (ADR 0021 decision 8), so leaving it is harmless but says the
  key is in two modes. The spec pins removal; the self-test's
  `launch-value-map` is the contract. Challenge only with a concrete reason to
  preserve the value.
- **Launch mode rejects `-TokenFile`.** The script mints or reuses the token
  under `%LOCALAPPDATA%`, exactly as local mode does; a supplied token file
  would leave two token sources. `launch-mode-conflicts` pins the rejection.
- **The elevated half does not provision.** `-RegisterOnly` receives the
  resolved executable, the expanded arguments, the normalized timeouts, and the
  caller's token path (`-LaunchTokenFile`), so the already-elevated and elevated
  paths write the same value and one token source exists. A UAC elevation to a
  different administrator account cannot read the caller's profile, so the
  elevated half fails its token-file existence check exactly as local mode
  does. The existing
  `Start-Process -ArgumentList` quoting is unchanged and is not self-tested;
  `SidecarLaunchArgs` therefore must not end in an odd number of backslashes
  (a PowerShell/CRT quoting limitation of the current hop, not of launch mode).
- **`SidecarLaunchTimeoutMs=0`** disables the readiness deadline in the host
  (ADR 0021 decision 1); the script accepts and writes `0` and does not warn.
- **`docs/archive/deferred.md`**: no entry. There is no capture, reference, or replay
  conflict; `BUILD.md` and `docs/developer/grpc-deployment.md` are the coder's
  documentation updates.
