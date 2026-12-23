# flex-odbc-dm-proxy

Dev-only forwarding proxy for the Windows ODBC Driver Manager (`odbc32.dll`).
Use it to see exactly which ODBC calls the DM makes on the driver and what
the driver returns — `SQL.log` only shows DM-level entries.

This crate is a standalone workspace (like `fuzz/`): it is not built by
`scripts/gate.ps1` or the MSI. The developer bundle ships the release build as
`flex_odbc_dm_proxy.dll`.

It forwards every exported call to the real driver DLL and appends one line
per call to a log:

```
SQLDriverConnectW args=[2, 0, ..., fffffffd, ..., 800, 0, ...] -> -1
SQLGetDiagRecW args=[2, 2, 1, ..., 0, 0, 0, ...] -> 0
SQLGetDiagFieldW args=[2, 2, 1, 9, ..., ...] -> -1
```

Arguments are logged as raw hex values only; pointers are never dereferenced,
so connection strings and passwords never reach the log.

## Build

```powershell
cargo build --release --manifest-path tools/dm-proxy/Cargo.toml
# tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll
```

## Use

In the developer bundle, `flex_odbc_dm_proxy.dll` is at the extracted root.
From the repository, it is at `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll`.
Set `FLEX_ODBC_DM_PROXY_TARGET_DLL` to the bundle's `flex_odbc_debug.dll`
(or a locally built or installed release `flex_odbc.dll`); the default target
is the MSI-installed driver.

1. Register a scratch driver key and DSN in an isolated HKCU root (never
   modify the installed HKLM driver or the real DSN). Point
   `FLEX_ODBC_ODBCINST_ROOT` at an isolated HKCU driver root so the host
   reads its configuration there instead of `HKLM\SOFTWARE\ODBC\ODBCINST.INI`:

   ```powershell
   $proxy = (Resolve-Path .\flex_odbc_dm_proxy.dll).Path
   $root = 'SOFTWARE\FlexOdbcProxy'
   New-Item "HKCU:\$root\flex-odbc" -Force | Out-Null
   Set-ItemProperty "HKCU:\$root\flex-odbc" ProtocolType 'protobuf'
   Set-ItemProperty "HKCU:\$root\flex-odbc" SidecarLaunchExecutable 'C:\path\to\your-sidecar.exe'
   $env:FLEX_ODBC_ODBCINST_ROOT = $root

   New-Item 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc-proxy' -Force | Out-Null
   Set-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc-proxy' Driver $proxy
   Set-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc-proxy' Setup $proxy
   New-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers' -Name 'flex-odbc-proxy' -Value 'Installed' -Force | Out-Null

   New-Item 'HKCU:\SOFTWARE\ODBC\ODBC.INI\testproxy' -Force | Out-Null
   Set-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBC.INI\testproxy' DSN 'testproxy'
   Set-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBC.INI\testproxy' Driver $proxy
   New-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources' -Name 'testproxy' -Value 'flex-odbc-proxy' -Force | Out-Null
   ```

   The DM loads the driver from the DSN's `Driver` value, so it must be the
   full proxy DLL path. (Registering the driver name alone is not enough:
   the DM resolves the name to the HKLM `Driver` path.) An unregistered
   driver identifier falls back to the `flex-odbc` key under
   `FLEX_ODBC_ODBCINST_ROOT`.

2. Run the app (ODBC Test, ODBC Data Sources, your own harness) against
   `testproxy` and read `%TEMP%\flex_odbc_dm_proxy.log`.

3. Clean up when done:

   ```powershell
   Remove-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers' 'flex-odbc-proxy'
   Remove-Item 'HKCU:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc-proxy' -Recurse
   Remove-ItemProperty 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources' 'testproxy'
   Remove-Item 'HKCU:\SOFTWARE\ODBC\ODBC.INI\testproxy' -Recurse
   Remove-Item "HKCU:\$root" -Recurse
   Remove-Item Env:FLEX_ODBC_ODBCINST_ROOT
   ```

## Environment variables

- `FLEX_ODBC_DM_PROXY_TARGET_DLL` — real driver DLL (default:
  `C:\Program Files\flex-odbc\flex_odbc.dll`). Point it at the bundle's
  `flex_odbc_debug.dll` or a locally built `flex_odbc.dll` to test a fix
  without installing.
- `FLEX_ODBC_DM_PROXY_LOG` — log path (default:
  `%TEMP%\flex_odbc_dm_proxy.log`).
- `FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS=1` — experiment only: answer
  `SQL_DIAG_SUBCLASS_ORIGIN` (9) with the class origin and
  `SQL_DIAG_CONNECTION_NAME`/`SQL_DIAG_SERVER_NAME` (10/11) with an empty
  string. Off by default; otherwise the proxy is a pure forwarder.
