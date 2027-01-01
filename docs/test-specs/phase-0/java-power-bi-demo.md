# Java Power BI demo guide (Phase 0, task `java-power-bi-demo`)

Documentation-only task. The coder writes `docs/developer/java-power-bi-demo.md` and adds
one link to `samples/java-sample/README.md`; that guide and link are the
deliverable. This spec is the fixture: it pins every command, environment
variable, driver-key value, expected result, and troubleshooting entry the
guide must contain. No ODBC behavior changes, so there is no Reference digest
and no SQL Server capture (see "Fixture rules").

Revised 2026-12-16 by `7-launch-mode-guides`: the guide now documents both the
operator-started default and the opt-in host-launched mode (ADR 0021), so the
fixed facts, driver-key values, and troubleshooting below distinguish them.
Revised again 2026-12-16 by `7-launch-owned-material`: the host owns the launch
token and certificate, so launch mode writes no material, imports no store
root, and expands no `{cert}`/`{key}`/`{token}`.

## File ownership

| File | Owner | Change |
|---|---|---|
| `docs/developer/java-power-bi-demo.md` | coder | New demo guide, sections in the order below |
| `samples/java-sample/README.md` | coder | Add one Power BI demo link at the pinned placement |
| `docs/test-specs/phase-0/java-power-bi-demo.md` | tester | This fixture |

Must not change: `sdk/`, `proto/`, `samples/java-sample/` source or tests,
`test-data/` (including `test-data/expected/`), `test-harness/`,
`tools/sqlserver-baseline/`, `scripts/`, `.claude/`, or `.local/queue/`.
The guide is documentation of existing behavior; it does not add a capability
to the sample.

## Sources of truth

| Fact | Source |
|---|---|
| Build commands, jar path, manifest main class, JDK 21 prerequisite | `samples/java-sample/README.md:3-25`, `samples/java-sample/pom.xml:79-80,150-151` |
| Sidecar CLI flags, defaults, required TLS/credential, banner, backend env var | `samples/java-sample/README.md:27-56`, `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcOptions.java:24-29,99-117,121-160,193-216` |
| Backend selection exit 2 | `samples/java-sample/src/main/java/dev/flexconnect/odbc/Main.java:12-23` |
| Host starts the sidecar only in opt-in launch mode; operator-started is the default | `docs/adr/0021-sidecar-launch.md` decisions 1, 3, 8, 9; `docs/developer/grpc-deployment.md` § "Host-launched sidecar"; `BUILD.md:91-104,179-190`, `samples/java-sample/README.md:28-30` |
| Driver-key values, trust from the system store outside launch mode, launch-mode pinning, `IM002`/`IM001` | `BUILD.md:72-112`, `docs/developer/grpc-deployment.md` § "Configuration", "Trust roots and private CAs" |
| Manual registry fallback | `BUILD.md:123-137` |
| `-Register` build, driver key, `ODBC Drivers`, user env, user DSN | `scripts/build-sdk.ps1:27-143,152-243` |
| TLS minting recipe, system-store import, token rules, token RNG | `docs/developer/grpc-deployment.md` § "Provisioning authentication material" |
| Lifecycle and failure SQLSTATE mapping | `docs/developer/grpc-deployment.md` § "Credential lifecycle and rotation", "Failure SQLSTATEs" |
| Fixture rows, columns, catalog/schema, H2 behavior | `test-data/customers.csv`, `test-data/orders.csv`, `samples/java-sample/README.md:76-82`, `docs/test-specs/phase-0/java-catalog-identity.md:483-537` |
| Power BI Import and DirectQuery behavior | `docs/test-specs/phase-4/power-bi-import-trace.md:3-5`, `docs/test-specs/phase-4/power-bi-directquery-trace.md:3-8`, `docs/archive/roadmap.md:573-584` |
| Docs-only gate | `scripts/gate.ps1:1-6,58-70` |

## Fixed facts

### Build

- Prerequisites: 64-bit Windows, JDK 21, Maven, PowerShell, Git for Windows
  (for its `openssl.exe`), and 64-bit Power BI Desktop.
- `mvn -B -f samples\java-sample\pom.xml verify` builds, runs checkstyle and
  the JUnit suite, and writes the shaded jar.
- `mvn -B -q -f samples\java-sample\pom.xml package -DskipTests` builds the jar
  only.
- Jar: `samples\java-sample\target\java-sidecar.jar` (shade `finalName`
  `java-sidecar`); manifest main class `dev.flexconnect.odbc.Main`.

### Sidecar command line and environment

Synopsis (verbatim from the README):

```text
java-sidecar --tls-cert <PEM> --tls-key <PEM>
    [--bind <ADDR>] [--client-ca <PEM>] [--token-file <PATH>]
    [--idle-timeout-ms <N>]
```

| Item | Fact |
|---|---|
| `--tls-cert`, `--tls-key` | Required. PEM server certificate (leaf first) and unencrypted private key. |
| `--client-ca`, `--token-file` | At least one is required; there is no anonymous or plaintext mode. The demo uses `--token-file`, so no client certificate is needed. |
| `--bind` | Default `127.0.0.1:8443`. Must equal the driver key's `TransportEndpoint` host/port. |
| `--idle-timeout-ms` | Default `300000`; `0` disables the idle close. Optional; the guide need not set it. |
| `--principal` | Accepted (`GrpcOptions.java:29,90-92`, default `sidecar`) but absent from the README synopsis. The guide must not present it as required. |
| Usage/config failure | Missing value, unknown flag, unreadable file, invalid config, or bind failure: stderr message and exit 2. |
| Successful bind | Stderr `java-sidecar: grpc listening on <addr>`, e.g. `java-sidecar: grpc listening on 127.0.0.1:8443`; the process stays up. Logs go to stderr only. |
| `FLEX_ODBC_SAMPLE_BACKEND` | Environment variable. Unset, blank, or `h2` selects H2 (the only backend; `GrpcOptions` also trims and lower-cases). Any other value is a stderr usage error and exit 2. |
| `FLEX_ODBC_SAMPLE_DATA` | Directory holding `customers.csv` and `orders.csv`, read when a channel session is created. Unset, missing, or malformed files reject that channel and are reported on stderr; the listener itself stays up. |

The host is always the gRPC client. In the default operator-started deployment
the driver key carries the endpoint and a credential, never a command; the
sidecar must be started first and must stay running for the whole Power BI
session. In opt-in launch mode the driver key instead carries
`SidecarLaunchExecutable`/`SidecarLaunchArgs`, and the host starts the JVM at the first
environment allocation on a host-chosen loopback port. `SidecarCommand` is a
stale pipe-era value in both modes and is ignored.

### Driver key and DSN

Registration helper (run from an elevated PowerShell; `-TokenFile` must already
exist because the script resolves it):

```powershell
.\scripts\build-sdk.ps1 -Register `
  -TransportEndpoint https://127.0.0.1:8443 `
  -TlsServerName localhost `
  -TokenFile "$env:TEMP\flex-odbc-powerbi-demo\sidecar.token" `
  -SampleData <absolute path to test-data> `
  -DsnName flex-odbc-java
```

`-Register` builds the release DLL, setup DLL, Rust sample, and OAuth2 helper;
stages `config\setup-schema.json` beside the DLL; writes the driver key and the
`ODBC Drivers` entry; sets the user `FLEX_ODBC_SAMPLE_DATA`; and creates the
user DSN. The driver key defaults to `flex-odbc` (`-DriverName`), so
`flex-odbc-java` is the DSN name, not the key name. The key is global per
`-DriverName`; a later registration replaces its values.

Launch mode is registered instead with one command (elevated; no `-TokenFile`):

```powershell
$java = (Get-Command java.exe).Source
$jar = (Resolve-Path .\samples\java-sample\target\java-sidecar.jar).Path
$launchArgs = "-jar `"$jar`""
.\scripts\build-sdk.ps1 -Register -SidecarLaunchExecutable $java -SidecarLaunchArgs $launchArgs `
  -SampleData <absolute path to test-data> -DsnName flex-odbc-java
```

`-Register -SidecarLaunchExecutable` mints no material: the host mints the token and an
ephemeral self-signed certificate per spawn, writes them to the child's stdin,
and pins that certificate (ADR 0021 decision 9). The script writes only
`ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`,
and `SidecarIdleTimeoutMs`; it writes no `TransportEndpoint`, no
`TransportTokenFile`, and no `TransportTls*` value, imports nothing into
`Cert:\CurrentUser\Root`, and expands no `{cert}`/`{key}`/`{token}`. The host
appends `--bind 127.0.0.1:<port>` and `--launch-material-stdin`; configured
args must not set `--bind`/`-bind` or contain `{port}`. It rejects
`-TransportEndpoint`, `-Port`, and
`-TokenFile`, and `-NoTrustStore` has no effect in launch mode. It sets the
user `FLEX_ODBC_SAMPLE_DATA`, which the launched JVM inherits from the host
environment.

| Driver-key value | Value |
|---|---|
| `Driver`, `Setup`, `SetupSchema` | Built/staged by `-Register`; the demo needs no setup dialog. |
| `ProtocolType` | `protobuf` (case-insensitive, required) |
| `TransportEndpoint` | `https://127.0.0.1:8443` (operator-started; not read in launch mode) |
| `TransportTlsServerName` | `localhost` (verification/SNI name; overrides only the name, never the connect target; not read in launch mode) |
| `TransportTokenFile` | Absolute path to the token file (for example `$env:TEMP\flex-odbc-powerbi-demo\sidecar.token`); the first ASCII-trimmed line is the bearer token; not read in launch mode |
| `TransportTlsCert`/`TransportTlsKey` | Not used by the token deployment; not read in launch mode |
| `TransportTlsCa` | Removed and ignored; outside launch mode server trust is the Windows system store, and launch mode pins the child's minted certificate |
| `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs` | Absent in the operator-started deployment; written by `-Register -SidecarLaunchExecutable` in launch mode |
| `SidecarCommand`, `TransportType`, `IpcTimeoutMs` | Stale/unknown and ignored |

- The resolved key is `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` (64-bit
  view). There is no `driver.properties` and no `FLEX_ODBC_CONFIG`; the CWD is
  never searched. Paths are absolute or relative to the DLL directory.
- A missing key or a key with no connection values is `IM002` at the connect
  entrypoints; a present-but-unusable key (missing/invalid values, unreadable
  or empty token, invalid endpoint, non-string registry type) is `IM001`. A
  launch-only key is present configuration, so its missing `ProtocolType` is
  `IM001`, never `IM002`.
- In the operator-started registration `scripts/build-sdk.ps1 -Register`
  writes only `TransportTokenFile`, matching the token-only sidecar. Manual
  registry registration (`BUILD.md:123-137`) is the fallback; use its
  `TransportTokenFile` form and the local endpoint, not the sample remote
  endpoint or the certificate pair.

### TLS material

Mint a minimal local PKI and a bearer token with this copy-runnable PowerShell
sequence. It is the PowerShell-safe form of the recipe in
`docs/developer/grpc-deployment.md:206-223,257-263` (the docs recipe's Bash `<(...)`
process substitution cannot run in PowerShell). Mint **outside the clone**: the
CA private key and the bearer token must never enter the public repository, and
`.gitignore` has no rule for them. `$demo` is a per-user temp directory that the
teardown deletes. Git for Windows ships the openssl binary; invoke it by full
path:

```powershell
$demo = Join-Path $env:TEMP 'flex-odbc-powerbi-demo'
$openssl = 'C:\Program Files\Git\usr\bin\openssl.exe'
New-Item -ItemType Directory -Force $demo | Out-Null
Push-Location $demo

& $openssl req -x509 -newkey rsa:2048 -nodes -days 3650 `
  -keyout ca-key.pem -out ca.pem -subj '/CN=flex-odbc local CA'
& $openssl req -newkey rsa:2048 -nodes -keyout server-key.pem -out server.csr `
  -subj '/CN=localhost'
Set-Content -Path server.ext -Value 'subjectAltName=DNS:localhost,IP:127.0.0.1' -Encoding ascii
& $openssl x509 -req -in server.csr -CA ca.pem -CAkey ca-key.pem -CAcreateserial `
  -days 825 -out server.pem -extfile server.ext

$token = [Convert]::ToBase64String([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
Set-Content -Path sidecar.token -Value $token -NoNewline -Encoding ascii
Pop-Location
```

- `-nodes` makes both private keys unencrypted PEM; the driver and the sidecar
  read only unencrypted PEM keys (PKCS#8, PKCS#1, or SEC1) and never accept a
  passphrase.
- `server.ext` gives the server certificate
  `subjectAltName=DNS:localhost,IP:127.0.0.1`; `$demo\server.pem` is the
  leaf-first chain and `$demo\ca.pem` the demo CA root. Keep
  `$demo\ca-key.pem` offline.
- `$demo\sidecar.token` holds the 32-byte base64 token as its first
  ASCII-trimmed line. The sidecar gets `--tls-cert $demo\server.pem --tls-key
  $demo\server-key.pem --token-file $demo\sidecar.token`, and the driver key
  uses `TransportTokenFile=<absolute path to that same $demo\sidecar.token>`;
  do not create two token files.
- Restrict the token file to the account that runs the driver and the sidecar,
  for example `icacls $demo\sidecar.token /inheritance:r
  /grant:r "$($env:USERNAME):R"`.

Import the CA root so the driver's system-store trust accepts the server. Run
from an **elevated** shell; `certutil` accepts the PEM file directly:

```powershell
certutil -addstore -f Root $demo\ca.pem
```

TLS 1.2 or later is required; TLS 1.3 is preferred. There is no skip-verify,
insecure, cipher, ALPN, or minimum-version key. Material is read once at
`SQLAllocHandle(ENV)`; a changed token or certificate needs a new environment
(a reconnect), not a live reload. The minting commands must not modify any
other system-store entry.

### Data and catalog identity

| Fact | Value |
|---|---|
| Catalog | `flex_odbc_test` |
| Schema | `dbo` |
| Tables | `customers`, `orders` (both `TABLE`) |
| `customers` | 6 data rows; columns `customer_id,name,country,created_at,credit_limit,active,rating` |
| `orders` | 7 data rows; columns `order_id,customer_id,revenue,order_ts,discount_rate,quantity,paid` |
| `SQLColumns` over both tables | 14 rows |
| Expected Navigator path | `flex_odbc_test > dbo > customers` and `flex_odbc_test > dbo > orders` |

H2 is a named in-memory database seeded from the two CSVs per channel session;
identifiers are lower-cased and the schema is `dbo`. The `DSN` has no catalog
or database value; the catalog comes from the sidecar's catalog model, so a DSN
with no catalog still works. A three-part quoted name such as
`"flex_odbc_test"."dbo"."customers"` resolves. The H2 database lives only while
the sidecar process and its session live.

### Power BI

- Power BI Desktop is 64-bit, so it loads the 64-bit driver key and DSN.
- Get Data → ODBC → select the `flex-odbc-java` user DSN → choose Import or
  DirectQuery → Navigator → select `customers` and `orders` → Load.
- Import loads the selected tables into the model (6 and 7 rows, the column
  lists above).
- DirectQuery sends the visual's SQL to the sidecar, which executes the
  normalized ANSI text on H2. Simple table visuals return the same rows. A
  visual whose text is not an ANSI form H2 executes fails with `HYC00`; the
  sample does not translate T-SQL, and the host forwards unrecognized text
  unchanged.
- These UI steps are operator-run. The guide must not claim Power BI Desktop
  was exercised by a machine or in CI.

## Required guide outline

`docs/developer/java-power-bi-demo.md` must contain these sections in this order:

1. **Prerequisites** — 64-bit Windows and Power BI Desktop, JDK 21, Maven,
   PowerShell, elevated shell for HKLM/system-store steps, Git for Windows
   `openssl`, repo root.
2. **Build the jar** — both Maven commands and the jar path/manifest; verify
   `target\java-sidecar.jar` exists.
3. **Mint TLS material and the token** — the exact PowerShell-safe command
   block above, minted into `$demo` (`Join-Path $env:TEMP
   'flex-odbc-powerbi-demo'`) outside the clone: full-path `openssl`,
   `server.ext` with `subjectAltName=DNS:localhost,IP:127.0.0.1`, `-nodes`
   unencrypted PEM keys, the `.NET` RNG token written to `$demo\sidecar.token`,
   the token ACL, and the elevated `certutil -addstore -f Root $demo\ca.pem`
   step. State why the CA private key and token must not enter the repository.
4. **Register the driver and DSN** — the exact `build-sdk.ps1 -Register`
   command above with the default `flex-odbc` key and DSN `flex-odbc-java`;
   explain that in the operator-started deployment the key carries the endpoint
   and token, not a sidecar command; point at the manual registry fallback.
5. **Start the H2-backed sidecar** — set the environment in the same shell
   that starts the sidecar and run the exact command:

   ```powershell
   $demo = Join-Path $env:TEMP 'flex-odbc-powerbi-demo'
   $env:FLEX_ODBC_SAMPLE_BACKEND = 'h2'   # optional; unset/blank/h2 all select H2
   $env:FLEX_ODBC_SAMPLE_DATA = (Resolve-Path .\test-data).Path
   java -jar samples\java-sample\target\java-sidecar.jar `
     --tls-cert $demo\server.pem --tls-key $demo\server-key.pem `
     --token-file $demo\sidecar.token --bind 127.0.0.1:8443
   ```

   State that a shell opened before `-Register` may not see the user
   environment variable, so set it explicitly or open a new shell; redefine
   `$demo` in this shell (PowerShell variables do not persist across shells);
   expect the listening banner and leave the process running.
6. **Launch-mode alternative** — the opt-in host-launched path after the jar
   exists: the exact `-Register -SidecarLaunchExecutable` command above (absolute
   `java.exe`, `-jar <absolute jar>`), with no
   `-TransportEndpoint`, `-Port`, or `-TokenFile`. State that the host mints
   the token and an ephemeral self-signed certificate per spawn, writes them to
   the child's stdin, and pins the certificate; that the script writes no
   material, imports nothing into `Cert:\CurrentUser\Root`, and expands no
   `{cert}`/`{key}`/`{token}`; that the host starts the JVM at the first
   environment allocation on a host-chosen loopback port, shares it across
   environments and connections, and stops it after `SidecarIdleTimeoutMs`
   with no connected connection and no request in flight; and that
   `FLEX_ODBC_SAMPLE_DATA` must be set user-wide because the launched JVM
   inherits the host's environment, so Power BI must be restarted if it was
   already running. Do not start the JVM by hand in this mode.
7. **Import walkthrough** — Get Data → ODBC → DSN → Import → Navigator →
   `customers` and `orders` → Load.
8. **DirectQuery walkthrough** — the same path with DirectQuery, a simple table
   visual for each table, and the `HYC00` limitation for unnormalized SQL.
9. **Expected results** — Navigator path, 6 and 7 rows, the column lists,
   catalog/schema identity, and that DirectQuery sends the SQL to the sidecar.
10. **Troubleshooting** — the matrix in this spec, symptom → cause → fix, with
    the mode distinguished where they differ.
11. **Teardown** — operator-started: stop the sidecar. Launch mode: close Power
    BI and let the host stop it; nothing is on disk to remove. Remove the user
    DSN and, if the demo minted it, the demo CA root (operator-started); delete
    the temp `$demo` directory (token and private keys, operator-started). Do
    not remove unrelated roots or driver keys.

### README link placement

In `samples/java-sample/README.md`, add exactly one link line after the
introductory paragraph (after line 9) and before `## Build` (line 16):

```markdown
A step-by-step Power BI Desktop demo is in [docs/developer/java-power-bi-demo.md](../../docs/developer/java-power-bi-demo.md).
```

Do not restructure the README or duplicate the guide's content there.

## Troubleshooting matrix

| Symptom | Cause | Fix |
|---|---|---|
| `08001` on the first connect / Test Connection | The sidecar certificate does not chain to the Windows system store (operator-started) | Import the demo CA root into `Cert:\LocalMachine\Root`; ensure the server presents the leaf-first chain. Launch mode needs no store import: the host pins the minted certificate and fails `08001` only after the attempt cap |
| `08001` | Server SAN/host or `TransportTlsServerName` mismatch | Mint the server cert with `DNS:localhost,IP:127.0.0.1`; use endpoint `https://127.0.0.1:8443` with `TransportTlsServerName=localhost` |
| `08001` | Client certificate rejected, or client identity malformed | The token deployment uses only `TransportTokenFile`; do not mix a client cert pair into the key. A locally mismatched cert/key pair is `IM001` at ENV; a certificate the sidecar does not trust fails establish as `08001` |
| `08001` | The sidecar rejects the token on the first authenticated call | The sidecar's `--token-file` first ASCII-trimmed line and the driver's `TransportTokenFile` must be the same file/value; fix the file, then reconnect |
| `08001` | Unreachable endpoint (operator-started only) | The sidecar is not running, or its `--bind` port differs from `TransportEndpoint`; start it and check the banner. Launch mode has no endpoint: the host starts the process and chooses the port |
| `08S01` on a later call | The sidecar stopped or restarted, or the channel closed mid-operation | Restart the sidecar and reconnect (a new environment); the host does not reopen a channel the server closed or lost. An idle-closed channel reopens transparently on the next call. In launch mode a crashed process is not respawned under the existing environment; allocate a new one |
| `08S01` | Token rotated or revoked under a live environment | Update the token file, restart the sidecar, and allocate a new environment (reconnect) |
| `08S01` after an idle period | The host closed the idle channel and the sidecar is gone when it reopens (operator-started) | The idle close itself is transparent; restart the sidecar and reconnect. Lower/raise `TransportIdleTimeoutMs` only if the idle close is the issue. In launch mode the host relaunches the stopped process on the next call |
| `IM002` at connect | Missing driver key, or a key with no connection values | Re-run registration; ensure the DSN's `Driver=` resolves the `flex-odbc` key |
| `IM001` at connect | Present-but-unusable key: missing `ProtocolType`, missing `TransportEndpoint` outside launch mode, unreadable or empty token, malformed PEM, invalid endpoint syntax, an endpoint with neither token nor client cert, or a non-string registry value | Fix the named value; the environment is allocated host-only, so the error appears on the connect entrypoints |
| `IM001` at connect (launch mode) | `SidecarLaunchExecutable` relative/missing/a directory, `SidecarLaunchArgs` setting `--bind`/`-bind` or containing `{port}`, an unparseable launch timeout, or a launch-material mint/frame/stdin-write defect | Fix the launch values and re-register; the environment is allocated host-only, so the error appears on the connect entrypoints |
| Unknown or removed key values (`TransportTlsCa`, `SidecarCommand`, `TransportType`, `IpcTimeoutMs`) | The host reads only the known values (`sdk/src/config.rs`); an unknown name is ignored and is not configuration | Operator-started: write `ProtocolType`, `TransportEndpoint`, and `TransportTokenFile`. Launch mode: write `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`; no endpoint or material is needed, and a present `TransportTokenFile` or `TransportTls*` value is ignored. If those unknown names are the key's only content, it has no connection values and connect is `IM002`; removing the ignored value alone does not change an `IM001`. Outside launch mode trust comes only from the system store, so import the CA root |
| The DSN connects to another driver, or the key is not found | The DSN's `Driver=` (or the `DRIVER` keyword) names a different key | Set `Driver=flex-odbc` (or the actual `-DriverName`) and ensure one key name is used throughout |
| Navigator shows no tables, or connect fails just after the sidecar starts | `FLEX_ODBC_SAMPLE_DATA` is unset, wrong, or a CSV is missing/malformed; the sidecar rejects the channel and logs it on stderr, and stays up | Operator-started: set the variable to the absolute `test-data` directory in the sidecar shell (or open a new shell after `-Register`), restart the sidecar, reconnect, and read its stderr. Launch mode: set it user-wide (`-Register -SampleData` does) and restart Power BI, because the launched JVM inherits the host environment |
| Port 8443 is already in use (operator-started) | Another sidecar or process owns the port; bind fails with stderr and exit 2 | Stop the other process or pass another `--bind` and set `TransportEndpoint` to match (re-register). Launch mode uses a host-chosen free port, so this cannot happen |
| Sidecar exits 2 with `unknown FLEX_ODBC_SAMPLE_BACKEND value` | The variable is set to a non-`h2` value | Unset it or set it to `h2` |
| Sidecar exits 2 with `could not read <path>`, or the host reports `IM001` | Token file missing, unreadable, or empty | Create a non-empty ASCII token file at the path both sides use; fix permissions |
| Power BI cannot load the driver, or the DSN is absent | 32-bit/64-bit mismatch; the driver and registration are 64-bit | Use 64-bit Power BI Desktop and a 64-bit PowerShell/ODBC view; do not register or select a 32-bit DSN |
| A DirectQuery visual fails with `HYC00` | The visual's SQL is not an ANSI form H2 executes; the sample executes normalized ANSI and does not translate T-SQL | Use the simple table visuals; treat `HYC00` as a backend limitation, not a connection defect |

## Acceptance checklist

### Reviewer, without Power BI Desktop

| # | Check | Expected |
|---|---|---|
| R1 | `mvn -B -q -f samples\java-sample\pom.xml package -DskipTests` | Exit 0; `samples\java-sample\target\java-sidecar.jar` exists; manifest main is `dev.flexconnect.odbc.Main` (source-check `pom.xml` if the manifest cannot be read) |
| R2 | `java -jar samples\java-sample\target\java-sidecar.jar` with no args | Stderr `--tls-cert is required` plus the usage block; exit 2; no listener |
| R3 | Add an unknown flag or omit `--tls-key` | Stderr usage error; exit 2 |
| R4 | Set `FLEX_ODBC_SAMPLE_BACKEND=csv` and start with valid cert/key/token | Stderr `unknown FLEX_ODBC_SAMPLE_BACKEND value: csv`; exit 2 |
| R5 | Start with an unreadable token path | Stderr `could not read <path>`; exit 2 |
| R6 | Mint the CA/server cert/token as the guide says and start the sidecar with the guide's exact flags and `FLEX_ODBC_SAMPLE_DATA` | Stderr `java-sidecar: grpc listening on 127.0.0.1:8443`; the process stays up |
| R7 | Do not import the CA, then connect through the DM or harness | Connect fails `08001`; after importing the root and reconnecting, it succeeds. If not feasible, review `docs/developer/grpc-deployment.md:383-395` |
| R8 | Connect, then stop the sidecar and make another call | `08S01`; a restarted sidecar plus reconnect works. If not feasible, review `docs/developer/grpc-deployment.md:373-395` |
| R9 | Read `HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc` | Values match the table above; the ignored names above are absent. Operator-started: `TransportEndpoint` is present and `TransportTokenFile` points at `$env:TEMP\flex-odbc-powerbi-demo\sidecar.token`. Launch mode: no `TransportEndpoint`, and `SidecarLaunchExecutable` is present with `SidecarLaunchArgs` holding the jar arguments (no `--bind`, no `{port}`) |
| R10 | Read `HKCU:\SOFTWARE\ODBC\ODBC.INI\flex-odbc-java` | `DSN=flex-odbc-java`, `Driver=flex-odbc`, no catalog/database value; present in `ODBC Data Sources` |
| R11 | Compare `docs/developer/java-power-bi-demo.md` and the README | All eleven sections in order (including the launch-mode alternative); the troubleshooting matrix is present and distinguishes the two modes; the README link is exactly one line at the pinned placement; no Power BI machine-run claim |

Elevated HKLM and `Cert:\LocalMachine\Root` steps may be reviewed against the
cited source (`BUILD.md`, `scripts/build-sdk.ps1`,
`docs/developer/grpc-deployment.md`) instead of run in the lane. A reviewer without
`java`/`openssl` permission records those checks as source-verified, not run.

### Operator-run Power BI Desktop checklist

| # | Step | Expected |
|---|---|---|
| O1 | Get Data → ODBC → `flex-odbc-java` → Import → Navigator | `flex_odbc_test > dbo > customers` and `orders` |
| O2 | Select both tables → Load | `customers` has 6 rows and 7 columns; `orders` has 7 rows and 7 columns |
| O3 | Repeat with DirectQuery and a simple table visual per table | The same rows return; the sidecar stays up |
| O4 | Stop the sidecar, then refresh a DirectQuery visual; restart and reconnect | The refresh fails `08S01`; after the restart and reconnect it succeeds |

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. All checks above are reviewer/operator steps,
  so every one is `replay`/`portability` **n/a** (not `flex`, `portable`, `dm`,
  or `server`).
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none; no capture or reference
  conflict exists.
- Assertions: none in the harness; the guide's commands and the measured
  evidence below are the oracle.

## Measured evidence

Run in this lane on 2026-12-14:

```text
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
  exit 0, no output

samples\java-sample\target\java-sidecar.jar
  23,900,039 bytes, LastWriteTime 12/14/2026 7:02:36 PM

mvn -B -q -f samples\java-sample\pom.xml test '-Dtest=GrpcServerTest,BackendSelectionTest'
  exit 0
  GrpcServerTest:       Tests run: 24, Failures: 0, Errors: 0, Skipped: 0
  BackendSelectionTest: Tests run: 5,  Failures: 0, Errors: 0, Skipped: 0
```

The focused suite covers the required TLS/credential flags, token redaction,
TLS loopback and mutual TLS, per-channel sessions, and backend selection.

Not run in this lane: `java -jar ...` (no-arg and live start), `openssl`, and
.NET file APIs were blocked by the lane permission rules, and no system-store
or HKLM change was made. Those checks are **source-verified**:
`GrpcOptions.java:99-160` (required flags, exit 2), `GrpcOptions.java:142-143`
(the banner), `Main.java:12-23` (backend exit 2),
`GrpcServer.java:74-79,126-159` (address format and bind failure),
`pom.xml:150-151` (manifest main), and `docs/developer/grpc-deployment.md:206-223`
(minting recipe) and `:257-263` (token RNG). The jar manifest itself was not
read.

## Fixture rules

- This is a documentation-only fixture: no capture, no
  `test-data/expected/*` change, no SQL Server baseline, no harness scenario,
  no `REQUIRED_SCENARIOS` change, and no `docs/archive/deferred.md` entry.
- The change is docs-only per `scripts/gate.ps1:1-6,58-70`: a diff limited to
  `docs/` and `*.md` outside the tooling directories skips the Rust gate.
- Reviewer D3 case: a documentation-only diff has no coder gate to inherit, so
  the reviewer runs `.\scripts\gate.ps1` once; the three Rust stages should be
  skipped and the command exits green.
- The coder must not edit this spec, the baselines, or the queue state; the
  tester does not edit the guide or the README.

## Notes for the architect

- **JDK version.** The README prerequisite is JDK 21; `pom.xml:13-14` compiles
  to Java 17. The guide states JDK 21 (README) and must not claim 17.
- **`--principal`.** `GrpcOptions` accepts it with default `sidecar`, but the
  README synopsis omits it. The guide omits it; it is not required for the
  demo.
- **DirectQuery wording.** ADR 0015 §7 says the Java sample makes no formal
  DirectQuery capability claim. The task goal requires a DirectQuery demo walk,
  so the guide documents the demo (the visuals' SQL reaching the sidecar) and
  states the `HYC00` limitation; it must not assert a general DirectQuery
  support claim.
- **Driver name.** The registration command relies on the default
  `-DriverName flex-odbc`; if the architect wants a distinct key name, both
  `-DriverName` and the DSN's `Driver=` must agree and this fixture's
  fixed-facts table must be revised.
