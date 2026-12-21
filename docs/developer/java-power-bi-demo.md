# Java sidecar Power BI Desktop demo

This walkthrough connects 64-bit Power BI Desktop to the Rust host
(`flex_odbc.dll`) over TLS to the H2-backed Java sidecar, then loads the
checked-in `customers` and `orders` fixture with both Import and DirectQuery.

Every command below is copy-runnable PowerShell run from the repository root
(`C:\Users\<you>\repos\flex-odbc`). Steps 3 and 4 need an elevated shell (the
launch-mode registration in step 6 does too); the rest do not. The host is
always the gRPC client: it reads the registered driver
key. In the default operator-started deployment it never starts the sidecar, so
the sidecar is started first and kept running for the whole Power BI session.
The opt-in host-launched path in [Launch-mode alternative](#launch-mode-alternative)
starts it for you instead.

The commands were checked against the sources in this repository. The Power BI
Desktop UI steps are operator-run: they are not exercised by a machine or in CI,
and this guide makes no claim that they were.

## Prerequisites

- 64-bit Windows and 64-bit Power BI Desktop. The driver, the registration, and
  Power BI must all be 64-bit.
- JDK 21 (the Java sample's documented prerequisite) and Maven.
- PowerShell, and an elevated PowerShell for the `HKLM` driver key and the
  system-store CA import.
- Git for Windows, for its `openssl.exe` at
  `C:\Program Files\Git\usr\bin\openssl.exe`.
- The repository checked out and the shell in its root; this walkthrough uses
  the repository's `test-data` fixture.

## Build the jar

`verify` builds the shaded jar and also runs checkstyle and the JUnit suite:

```powershell
mvn -B -f samples\java-sample\pom.xml verify
```

To build the jar only, skip the tests:

```powershell
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
```

Either command writes `samples\java-sample\target\java-sidecar.jar`. The shade
`finalName` is `java-sidecar` and the jar's manifest main class is
`dev.flexconnect.odbc.Main`. Confirm the jar exists before continuing:

```powershell
Get-Item samples\java-sample\target\java-sidecar.jar
```

## Mint TLS material and the token

Mint a minimal local PKI and a bearer token. The sidecar presents
`$demo\server.pem`; the driver trusts the demo CA root through the Windows
system store. Mint outside the clone: the CA private key and the bearer token
must never enter the public repository, and `.gitignore` has no rule for them.
`$demo` is a per-user temp directory that the teardown deletes. Run this from
the repository root:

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

- `-nodes` makes both private keys unencrypted PEM. The driver and the sidecar
  read only unencrypted PEM keys (PKCS#8, PKCS#1, or SEC1) and never accept a
  passphrase.
- `server.ext` gives `$demo\server.pem` the subject alternative names
  `DNS:localhost` and `IP:127.0.0.1`, so the endpoint `https://127.0.0.1:8443`
  verifies against the endpoint host (`127.0.0.1`). `$demo\server.pem` is the
  leaf-first chain; `$demo\ca.pem` is the demo CA root. Keep `$demo\ca-key.pem`
  offline and do not distribute it.
- `$demo\sidecar.token` holds the 32-byte base64 token as its first
  ASCII-trimmed line. The sidecar's `--token-file` and the driver key's
  `TransportTokenFile` must name this same file; do not create two token files.
- Restrict the token file to the account that runs the driver and the sidecar:

  ```powershell
  icacls $demo\sidecar.token /inheritance:r /grant:r "$($env:USERNAME):R"
  ```

Import the demo CA root so the driver's system-store trust accepts the sidecar
certificate. Run this from an **elevated** shell and redefine `$demo` there
(variables do not cross shells); `certutil` accepts the PEM file directly:

```powershell
$demo = Join-Path $env:TEMP 'flex-odbc-powerbi-demo'
certutil -addstore -f Root $demo\ca.pem
```

TLS 1.2 or later is required (TLS 1.3 is preferred). There is no skip-verify,
insecure, cipher, ALPN, or minimum-version key. The host reads this material
once at `SQLAllocHandle(SQL_HANDLE_ENV)`; a changed token or certificate needs a
new environment (reconnect), not a live reload. This step must not modify any
other system-store entry.

## Register the driver and DSN

Run this from an **elevated** PowerShell in the repository root. `-TokenFile`
must already exist because the script resolves it, so complete step 3 first.
`-TokenFile` is the token minted under `$env:TEMP`; `-SampleData` is the
absolute `test-data` directory:

```powershell
$sampleData = (Resolve-Path .\test-data).Path
.\scripts\build-sdk.ps1 -Register `
  -TransportEndpoint https://127.0.0.1:8443 `
  -TlsServerName localhost `
  -TokenFile "$env:TEMP\flex-odbc-powerbi-demo\sidecar.token" `
  -SampleData $sampleData `
  -DsnName flex-odbc-java
```

`-Register` builds the release DLL, setup DLL, Rust sample, and OAuth2 callback
helper; stages `config\setup-schema.json` beside the DLL; writes the driver key
and the `ODBC Drivers` entry; sets the user `FLEX_ODBC_SAMPLE_DATA`; and creates
the user DSN. The driver key defaults to `flex-odbc` (`-DriverName`), so
`flex-odbc-java` is the user DSN name, not the key name. The key is global per
`-DriverName`; a later registration replaces its values.

In this operator-started deployment the driver key carries the endpoint and a
credential, never a sidecar command. `SidecarCommand`, `TransportType`, and
`IpcTimeoutMs` are stale/unknown and ignored. Launch mode replaces the endpoint
with `SidecarLaunchExecutable`/`SidecarLaunchArgs` (see
[Launch-mode alternative](#launch-mode-alternative)).

| Driver-key value | Value |
|---|---|
| `ProtocolType` | `protobuf` (case-insensitive, required) |
| `TransportEndpoint` | `https://127.0.0.1:8443` (operator-started; ignored in launch mode) |
| `TransportTlsServerName` | Optional override for the verification/SNI name; absent uses the endpoint host (`127.0.0.1`). It never changes the connect target. |
| `TransportTokenFile` | Absolute path to the token file (for example `$env:TEMP\flex-odbc-powerbi-demo\sidecar.token`); the first ASCII-trimmed line is the bearer token; not read in launch mode |
| `TransportTlsCert` / `TransportTlsKey` | Not used by the token deployment; not read in launch mode |
| `TransportTlsCa` | Removed and ignored; outside launch mode server trust is the Windows system store, and launch mode pins the child's minted certificate |
| `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs` | Absent in the operator-started deployment; written by `-Register -SidecarLaunchExecutable` in launch mode |
| `SidecarCommand`, `TransportType`, `IpcTimeoutMs` | Stale/unknown and ignored |

The resolved key is `HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc` (64-bit view).
There is no `driver.properties`, no `FLEX_ODBC_CONFIG`, and the process current
directory is never searched. A missing key or a key with no connection values
is `IM002` at the connect entrypoints; a present-but-unusable key is `IM001`.
`-Register` writes only `TransportTokenFile` in this operator-started
registration, matching the token-only sidecar.

Manual registration is the fallback (`BUILD.md`, "Configuration"): use its
`TransportTokenFile` form and the local endpoint
`https://127.0.0.1:8443`, not the sample remote endpoint or the client
certificate pair.

## Start the H2-backed sidecar (operator-started)

Start the sidecar in its own shell and leave it running. Set the environment in
the same shell that starts the process, and redefine `$demo` because PowerShell
variables do not persist across shells:

```powershell
$demo = Join-Path $env:TEMP 'flex-odbc-powerbi-demo'
$env:FLEX_ODBC_SAMPLE_BACKEND = 'h2'   # optional; unset/blank/h2 all select H2
$env:FLEX_ODBC_SAMPLE_DATA = (Resolve-Path .\test-data).Path
java -jar samples\java-sample\target\java-sidecar.jar `
  --tls-cert $demo\server.pem --tls-key $demo\server-key.pem `
  --token-file $demo\sidecar.token --bind 127.0.0.1:8443
```

- `FLEX_ODBC_SAMPLE_BACKEND` unset, blank, or `h2` selects H2, the sample's only
  backend. Any other value is a stderr usage error and exit 2.
- `FLEX_ODBC_SAMPLE_DATA` must be the absolute `test-data` directory holding
  `customers.csv` and `orders.csv`. The sidecar reads it when it creates a
  channel session; a missing or malformed file rejects that channel and is
  reported on stderr while the listener stays up.
- `--bind` defaults to `127.0.0.1:8443` and must equal the driver key's
  `TransportEndpoint` host and port. `--idle-timeout-ms` is optional (default
  `300000`; `0` disables the idle close) and need not be set.
- A shell opened before `-Register` ran may not see the user
  `FLEX_ODBC_SAMPLE_DATA`; set it explicitly in the sidecar shell, as above, or
  open a new shell.

On a successful bind the sidecar writes this to stderr:

```text
java-sidecar: grpc listening on 127.0.0.1:8443
```

From the repository root, `.\scripts\start-sidecar.ps1` starts the same process
from the registered driver key instead of the paths above. It reads
`TransportEndpoint` and `TransportTokenFile`, finds the certificate and key
beside the token (`server.pem` and `server-key.pem` here), sets
`FLEX_ODBC_SAMPLE_DATA` to `test-data`, and binds the endpoint's loopback port.
`-DryRun` resolves everything and prints the command without starting the
sidecar; `-Build` builds the jar first.

The process then stays up and logs to stderr only. A missing value, unknown
flag, unreadable file, invalid configuration, or bind failure is a stderr
message and exit 2.

## Launch-mode alternative

Launch mode is the opt-in deployment in which the host starts the sidecar
(ADR 0021). Instead of the three manual steps above (mint the material,
register the endpoint, start the sidecar), one `-Register` command writes the
driver key and the host starts the JVM at the first environment allocation, on
a host-chosen loopback port. One process is shared by every environment of the
driver key in this host process, and the host stops it after
`SidecarIdleTimeoutMs` (default 300000) with no connected connection and no
request in flight; a connected Power BI session holds it.

Run this from an **elevated** PowerShell after the jar exists. `SidecarLaunchExecutable`
must be an absolute path to a file, and `SidecarLaunchArgs` is one optional
verbatim argument string; it must not set `--bind`/`-bind` or contain `{port}`:

```powershell
$sampleData = (Resolve-Path .\test-data).Path
$java = (Get-Command java.exe).Source
$jar = (Resolve-Path .\samples\java-sample\target\java-sidecar.jar).Path
$launchArgs = "-jar `"$jar`""
.\scripts\build-sdk.ps1 -Register `
  -SidecarLaunchExecutable $java `
  -SidecarLaunchArgs $launchArgs `
  -SampleData $sampleData `
  -DsnName flex-odbc-java
```

- Launch mode takes no `-TransportEndpoint`, `-Port`, or `-TokenFile`; the
  script rejects them. The host mints a random bearer token and an ephemeral
  self-signed server certificate (SAN `IP:127.0.0.1`) with its key at each
  spawn, writes them to the JVM's stdin, and pins that certificate for the
  child. Nothing is written to disk, the command line, or the environment, and
  nothing is imported into the certificate store.
- The script writes `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`,
  `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`. It writes no
  `TransportEndpoint`, no `TransportTokenFile`, and no `TransportTls*` value,
  and removes a stale `TransportEndpoint`.
- The host appends `--bind 127.0.0.1:<port>` and the bare
  `--launch-material-stdin` flag to the arguments; the Java sample accepts them
  and reads the three-block payload from stdin before it binds. The script
  expands no `{cert}`, `{key}`, or `{token}`. There is no shell and no `%VAR%`
  expansion, so keep the quotes around a path that may contain spaces.
- `FLEX_ODBC_SAMPLE_DATA` must be set user-wide, which
  `-Register -SampleData` does: the launched JVM inherits the host's
  environment, not the shell that starts Power BI. Restart Power BI if it was
  already running when you registered.
- Do not start the JVM by hand. The host starts it when Power BI allocates an
  environment, and the Import and DirectQuery walkthroughs are unchanged.
  After the last connection closes, the host stops the JVM once
  `SidecarIdleTimeoutMs` elapses.

To return to the operator-started deployment, re-run the registration command
from [Register the driver and DSN](#register-the-driver-and-dsn) and start the
sidecar shell again.

## Import walkthrough

With the sidecar running (operator-started) or the launch-mode registration in
place:

1. In Power BI Desktop, choose **Get Data** → **ODBC**.
2. Select the `flex-odbc-java` user DSN.
3. Choose **Import** and connect.
4. In **Navigator**, open `flex_odbc_test` → `dbo` and select `customers` and
   `orders`.
5. Choose **Load**.

Import loads both selected tables into the model.

## DirectQuery walkthrough

Repeat the same path and choose **DirectQuery** instead of Import:

1. **Get Data** → **ODBC** → `flex-odbc-java` → **DirectQuery**.
2. In **Navigator**, select `customers` and `orders` and confirm.
3. Add a simple table visual for each table (the columns of your choice) and
   let it render.

DirectQuery sends the visual's SQL to the sidecar, which executes the normalized
ANSI text on H2. Simple table visuals return the same rows as Import.

This is a demonstration of the demo's visuals, not a general DirectQuery
capability claim. The sample does not translate T-SQL: the host forwards text it
does not recognize unchanged, and a visual whose SQL is not an ANSI form H2 can
execute fails with `HYC00`. Treat `HYC00` as a backend limitation, not a
connection defect; keep to simple table visuals.

## Expected results

- Navigator shows the catalog path `flex_odbc_test > dbo > customers` and
  `flex_odbc_test > dbo > orders`; both are tables.
- `customers` returns 6 data rows and 7 columns:
  `customer_id`, `name`, `country`, `created_at`, `credit_limit`, `active`,
  `rating`.
- `orders` returns 7 data rows and 7 columns:
  `order_id`, `customer_id`, `revenue`, `order_ts`, `discount_rate`,
  `quantity`, `paid`.
- `SQLColumns` over both tables returns 14 rows (the 7 columns of each).
- The catalog is `flex_odbc_test` and the schema is `dbo`. The DSN has no
  catalog or database value; the catalog comes from the sidecar's catalog model,
  so a DSN with no catalog still works. A three-part quoted name such as
  `"flex_odbc_test"."dbo"."customers"` resolves.
- H2 is a named in-memory database seeded from the two CSVs per channel session;
  identifiers are lower-cased. The database lives only while the sidecar process
  and its session live.
- Import loads the selected rows into the model. DirectQuery sends the visual's
  SQL to the sidecar and returns the same rows for simple table visuals.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `08001` on the first connect / Test Connection | The sidecar certificate does not chain to the Windows system store | Operator-started: import the demo CA root into `Cert:\LocalMachine\Root` (step 3); ensure the server presents its leaf-first chain. Launch mode needs no store import: the host pins the certificate it minted for the child, retries a mismatch with fresh material, and fails `08001` after the attempt cap |
| `08001` | Server SAN/host mismatch | Mint the server cert with `DNS:localhost,IP:127.0.0.1`; use endpoint `https://127.0.0.1:8443` (the host verifies against the endpoint host), or set `TransportTlsServerName` to the certificate's DNS name |
| `08001` | Client certificate rejected, or client identity malformed | The token deployment uses only `TransportTokenFile`; do not mix a client cert pair into the key. A locally mismatched cert/key pair is `IM001` at ENV; a certificate the sidecar does not trust fails establish as `08001` |
| `08001` | The sidecar rejects the token on the first authenticated call | The sidecar's `--token-file` first ASCII-trimmed line and the driver's `TransportTokenFile` must be the same file/value; fix the file, then reconnect |
| `08001` | Unreachable endpoint (operator-started only) | The sidecar is not running, or its `--bind` port differs from `TransportEndpoint`; start it and check the listening banner. Launch mode has no endpoint: the host starts the process and chooses the port |
| `08S01` on a later call | The sidecar stopped or restarted, or the channel closed mid-operation | Restart the sidecar and reconnect (a new environment); the host does not reopen a channel the server closed or lost. An idle-closed channel reopens transparently on the next call. In launch mode a crashed process is not respawned under the existing environment; allocate a new one |
| `08S01` | Token rotated or revoked under a live environment | Update the token file, restart the sidecar, and allocate a new environment (reconnect) |
| `08S01` after an idle period | The host closed the idle channel and the sidecar is gone when it reopens (operator-started) | The idle close itself is transparent; restart the sidecar and reconnect. Lower/raise `TransportIdleTimeoutMs` only if the idle close is the issue. In launch mode the host relaunches the stopped process on the next call |
| `IM002` at connect | Missing driver key, or a key with no connection values | Re-run registration; ensure the DSN's `Driver=` resolves the `flex-odbc` key |
| `IM001` at connect | Present-but-unusable key: missing `ProtocolType`, missing `TransportEndpoint` outside launch mode, unreadable or empty token, malformed PEM, invalid endpoint syntax, an endpoint with neither a token nor a client certificate, a launch-material mint or stdin-write defect, or a non-string registry value | Fix the named value; the environment is host-only, so the error appears on the connect entrypoints |
| `IM001` at connect (launch mode) | `SidecarLaunchExecutable` is relative, missing, or a directory; `SidecarLaunchArgs` sets `--bind`/`-bind` or contains `{port}`; a launch timeout is negative or non-numeric; a launch-material mint, frame, or stdin-write defect | Fix the launch values and re-register; the environment is host-only, so the error appears on the connect entrypoints |
| Unknown or removed key values (`TransportTlsCa`, `SidecarCommand`, `TransportType`, `IpcTimeoutMs`) | The host reads only the known values (`sdk/src/config.rs`); an unknown name is ignored and is not configuration | Operator-started: write `ProtocolType`, `TransportEndpoint`, and `TransportTokenFile`. Launch mode: write `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`; no endpoint or material is needed, and a present `TransportTokenFile` or `TransportTls*` value is ignored. If those unknown names are the key's only content, it has no connection values and connect is `IM002`; removing the ignored value alone does not change an `IM001`. Outside launch mode trust comes only from the system store, so import the CA root |
| The DSN connects to another driver, or the key is not found | The DSN's `Driver=` (or the `DRIVER` keyword) names a different key | Set `Driver=flex-odbc` (or the actual `-DriverName`) and use one key name throughout |
| Navigator shows no tables, or connect fails just after the sidecar starts | `FLEX_ODBC_SAMPLE_DATA` is unset, wrong, or a CSV is missing/malformed; the sidecar rejects the channel and logs it on stderr while staying up | Operator-started: set the variable to the absolute `test-data` directory in the sidecar shell (or open a new shell after `-Register`), restart the sidecar, reconnect, and read its stderr. Launch mode: set it user-wide (`-Register -SampleData` does) and restart Power BI, because the launched JVM inherits the host's environment |
| Port 8443 is already in use (operator-started) | Another sidecar or process owns the port; bind fails with a stderr message and exit 2 | Stop the other process, or pass another `--bind` and set `TransportEndpoint` to match (re-register). Launch mode uses a host-chosen free port, so this cannot happen |
| Sidecar exits 2 with `unknown FLEX_ODBC_SAMPLE_BACKEND value` | The variable is set to a non-`h2` value | Unset it or set it to `h2` |
| Sidecar exits 2 with `could not read <path>`, or the host reports `IM001` | Token file missing, unreadable, or empty | Create a non-empty ASCII token file at the path both sides use; fix permissions |
| Power BI cannot load the driver, or the DSN is absent | 32-bit/64-bit mismatch; the driver and registration are 64-bit | Use 64-bit Power BI Desktop and a 64-bit PowerShell/ODBC view; do not register or select a 32-bit DSN |
| A DirectQuery visual fails with `HYC00` | The visual's SQL is not an ANSI form H2 executes; the sample executes normalized ANSI and does not translate T-SQL | Use the simple table visuals; treat `HYC00` as a backend limitation, not a connection defect |

## Teardown

1. Stop the sidecar. Operator-started: Ctrl+C in its shell; the H2 database
   and its session end with the process. Launch mode: close Power BI; the host
   stops the launched JVM after `SidecarIdleTimeoutMs` or when the host exits.
2. Remove the `flex-odbc-java` user DSN from a 64-bit ODBC view (or delete
   `HKCU:\SOFTWARE\ODBC\ODBC.INI\flex-odbc-java` and its `ODBC Data Sources`
   entry).
3. If this demo minted it, remove the demo CA root from the machine store, for
   example `certutil -delstore Root "<the demo CA thumbprint>"`. Do not remove
   the `flex-odbc` driver key or any root, driver key, or DSN you did not create
   for this demo.
4. Delete the temp `$demo` directory, which holds the bearer token and the CA
   and server private keys:
   `Remove-Item -Recurse -Force (Join-Path $env:TEMP 'flex-odbc-powerbi-demo')`.
5. Launch mode only: `-Register -SidecarLaunchExecutable` mints no material and
   imports no certificate; the host mints the token and certificate per spawn
   in memory. Nothing to clean up beyond the driver key and DSN.
