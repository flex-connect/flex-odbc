# ConfigDriver install/uninstall contract (Phase 6, ADR 0020)

Task: `6-config-driver-spec`. Branch: `feat/config-driver-spec`.
Status: **frozen contract**. ADR 0020 decision 1 declines the setup-DLL export:
`flex_odbc_setup.dll` exports exactly `ConfigDSN` and `ConfigDSNW`, and no
`ConfigDriver`/`ConfigDriverW` symbol exists. This file freezes that decision,
its export-table guard, the reference-supported absence semantics, and — for
completeness, not implementation — the exact request, pointer, installer-error,
and registry contract ADR 0020 §§2–4 defines if the owner reverses decision 1.
ADR 0020 §1's owner sign-off is still pending per the ADR follow-ups; this spec
freezes the declined resolution so the guard has a contract either way.

Documentation only: no export, setup-engine request path, FFI, wire, proto,
gate, or baseline change lands with this slice. The 2026-12-05
`docs/archive/deferred.md` entry stays open as the ADR tracker.

Scope: whether `flex_odbc_setup.dll` exports `ConfigDriver`, and if so its
request surface (`ODBC_INSTALL_DRIVER`, `ODBC_REMOVE_DRIVER`, the
driver-specific range above `ODBC_CONFIG_DRIVER_MAX`), the
`hwndParent`/`lpszDriver`/`lpszArgs`/`lpszMsg`/`cbMsgMax`/`pcbMsgOut` contract,
the `SQLPostInstallerError`/`SQLInstallerError` mapping, and the registry
effects it may and may not perform when discovery is `ODBCINST.INI`-only.
ADR 0020 is the design contract; the Microsoft ODBC Programmer's Reference is
the behavioral oracle. `ConfigDriver` is not an application ODBC entrypoint and
does not change `ConfigDSN`.

This fixture is host-internal: there is no SQL Server oracle for a driver
setup entrypoint, so this spec follows the phase-1a–2a/phase-4 and phase-6
`schema-enumeration.md` conventions — no capture, no scenario, no
`REQUIRED_SCENARIOS`, no baseline, no `PENDING_REPLAY`, no mock mode, no
`tools/sqlserver-baseline` change.

Normative sources, in order: the `ConfigDriver`, `SQLConfigDriver`,
`SQLPostInstallerError`, `SQLInstallerError`, `SQLInstallDriverEx`, and
`SQLRemoveDriver` reference pages (quoted verbatim in the digest below), ADR
0020 decisions 1–6, and ADR 0005 (the `ConfigDSN` DSN path). The reference
decides every return value and installer error code; ADR 0020 records the
project decision where the reference leaves the driver free (whether to export
at all, and what the driver-specific range does).

## Reference

- ConfigDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdriver-function?view=sql-server-ver17
- SQLConfigDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconfigdriver-function?view=sql-server-ver17
- SQLPostInstallerError:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlpostinstallererror-function?view=sql-server-ver17
- SQLInstallerError:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstallererror-function?view=sql-server-ver17
- SQLInstallDriverEx:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstalldriverex-function?view=sql-server-ver17
- SQLRemoveDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlremovedriver-function?view=sql-server-ver17

## Reference digest

Verbatim from the Microsoft ODBC Programmer's Reference, retained through
ADR 0020 §Reference digest. Do not paraphrase; this digest is the oracle for
every return value, request constant, and installer code below.

**`ConfigDriver`** —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdriver-function?view=sql-server-ver17

> **Summary** **ConfigDriver** allows a setup program to perform install and
> uninstall functions without requiring the program to call **ConfigDSN**. This
> function will perform driver-specific functions such as creating
> driver-specific system information and performing DSN conversions during
> installation, as well as cleaning up system information modifications during
> uninstall. This function is exposed by the driver setup DLL or a separate
> setup DLL.
>
> ```cpp
> BOOL ConfigDriver(
>       HWND    hwndParent,
>       WORD    fRequest,
>       LPCSTR  lpszDriver,
>       LPCSTR  lpszArgs,
>       LPSTR   lpszMsg,
>       WORD    cbMsgMax,
>       WORD *  pcbMsgOut);
> ```
>
> *hwndParent* [Input] Parent window handle. The function will not display any
> dialog boxes if the handle is null.
>
> *fRequest* [Input] Type of request. The *fRequest* argument must contain one
> of the following values:
> ODBC\_INSTALL\_DRIVER: Install a new driver.
> ODBC\_REMOVE\_DRIVER: Remove a driver.
> This option can also be driver-specific, in which case the *fRequest*
> argument for the first option must start from ODBC\_CONFIG\_DRIVER\_MAX+1.
> The *fRequest* argument for any additional option must also start from a
> value greater than ODBC\_CONFIG\_DRIVER\_MAX+1.
>
> *lpszDriver* [Input] The name of the driver as registered in the Odbcinst.ini
> key of the system information.
>
> *lpszArgs* [Input] A null-terminated string containing arguments for a
> driver-specific *fRequest*.
>
> *lpszMsg* [Output] A null-terminated string containing an output message
> from the driver setup.
>
> *cbMsgMax* [Input] Length of *lpszMsg*.
>
> *pcbMsgOut* [Output] Total number of bytes available to return in *lpszMsg*.
> If the number of bytes available to return is greater than or equal to
> *cbMsgMax*, the output message in *lpszMsg* is truncated to *cbMsgMax* minus
> the null-termination character. The *pcbMsgOut* argument can be a null
> pointer.
>
> **Returns** The function returns TRUE if it is successful, FALSE if it
> fails.
>
> When **ConfigDriver** returns FALSE, an associated *\*pfErrorCode* value is
> posted to the installer error buffer by a call to **SQLPostInstallerError**
> and can be obtained by calling **SQLInstallerError**. The following table
> lists the *\*pfErrorCode* values that can be returned by **SQLInstallerError**
> and explains each one in the context of this function.
>
> | *\*pfErrorCode* | Error | Description |
> | --- | --- | --- |
> | ODBC\_ERROR\_INVALID\_HWND | Invalid window handle | The *hwndParent* argument was invalid. |
> | ODBC\_ERROR\_INVALID\_REQUEST\_TYPE | Invalid type of request | The *fRequest* argument was not one of the following: ODBC\_INSTALL\_DRIVER ODBC\_REMOVE\_DRIVER The driver-specific option was less than or equal to ODBC\_CONFIG\_DRIVER\_MAX. |
> | ODBC\_ERROR\_INVALID\_NAME | Invalid driver or translator name | The *lpszDriver* argument was invalid. It could not be found in the registry. |
> | ODBC\_ERROR\_REQUEST\_FAILED | *Request* failed | Could not perform the operation requested by the *fRequest* argument. |
> | ODBC\_ERROR\_DRIVER\_SPECIFIC | Driver- or translator-specific error | A driver-specific error for which there is no defined ODBC installer error. The *SzError* argument in a call to the **SQLPostInstallerError** function should contain the driver-specific error message. |
>
> ### Driver-Specific Options
> An application can request driver-specific features exposed by the driver
> by using the *fRequest* argument. The *fRequest* for the first option will be
> ODBC\_CONFIG\_DRIVER\_MAX plus 1, and additional options will be incremented
> by 1 from that value. Any arguments required by the driver for that function
> should be provided in a null-terminated string passed in the *lpszArgs*
> argument. Drivers providing such functionality should maintain a table of
> driver-specific options. The options should be fully documented in driver
> documentation. Application writers who use driver-specific options should be
> aware that this will make the application less interoperable.
>
> ### Messages
> A driver setup routine can send a text message to an application as a
> null-terminated string in the *lpszMsg* buffer. The message will be truncated
> to *cbMsgMax* minus the null-termination character by the **ConfigDriver**
> function if it is greater than or equal to *cbMsgMax* characters.

**`SQLConfigDriver`** (the installer-side caller) —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconfigdriver-function?view=sql-server-ver17

> **Summary** **SQLConfigDriver** loads the appropriate driver setup DLL and
> calls the **ConfigDriver** function.
>
> When **SQLConfigDriver** is called with *fRequest* set to
> ODBC\_INSTALL\_DRIVER or ODBC\_REMOVE\_DRIVER, the Driver Manager loads the
> appropriate driver setup DLL and calls the **ConfigDriver** function. When
> **SQLConfigDriver** is called with an *fRequest* of ODBC\_CONFIG\_DRIVER, all
> processing is performed in the ODBC installer, so that the driver setup DLL
> does not have to be loaded.
>
> **Comments** **SQLConfigDriver** allows an application to call a driver's
> **ConfigDriver** routine without having to know the name and load the
> driver-specific setup DLL. A Setup program calls this function after the
> driver setup DLL has been installed. The calling program should be aware that
> this function might not be available for all drivers. In such a case, the
> calling program should continue without error.

**`SQLPostInstallerError`** —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlpostinstallererror-function?view=sql-server-ver17

> **Summary** **SQLPostInstallerError** provides a mechanism for a driver or
> translator setup library to report errors for the **ConfigDriver**,
> **ConfigDSN**, and **ConfigTranslator** functions to the installer error
> queue. Applications do not use this API; they use **SQLInstallerError** to
> retrieve the error.
>
> **Returns** SQL\_SUCCESS or SQL\_ERROR.
>
> **Diagnostics** **SQLPostInstallerError** does not post error values for
> itself. If the error was successfully posted to the installer error queue
> (retrievable using **SQLInstallerError**), SQL\_SUCCESS is returned.
> SQL\_ERROR will be returned if the value in the *dwErrorCode* argument is not
> one of the specified installer error codes.

**`SQLInstallerError`** (the retrieval side) —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstallererror-function?view=sql-server-ver17

> **Summary** **SQLInstallerError** returns error or status information for the
> ODBC installer functions.
>
> *iError* [Input] Error record number. Valid numbers are from 1 through 8.
>
> **Returns** SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, or
> SQL\_ERROR.
>
> **Comments** An application calls **SQLInstallerError** when a previous call
> to the ODBC installer function returns FALSE. ODBC installer and driver or
> translator setup functions post zero or more errors only when the function
> fails (returns FALSE); therefore, an application calls **SQLInstallerError**
> only after an ODBC installer function fails.
>
> The ODBC installer error queue is flushed each time a new installer function
> is called. Therefore, an application cannot expect to retrieve errors for
> functions other than from the last installer function call.
>
> To retrieve multiple errors for a function call, an application calls
> **SQLInstallerError** multiple times.
>
> When there is no additional information, **SQLInstallerError** returns
> SQL\_NO\_DATA, the *pfErrorCode* argument is undefined, the *pcbErrorMsg*
> argument equals 0, and the *lpszErrorMsg* argument contains a single
> null-termination character (unless the *cbErrorMsgMax* argument is equal to
> 0).

**`SQLRemoveDriver`** (uninstall order) —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlremovedriver-function?view=sql-server-ver17

> **SQLRemoveDriver** will decrement the component usage count value by 1. If
> the component usage count goes to 0, the following will occur:
> 1. The **SQLConfigDriver** function with the ODBC\_REMOVE\_DRIVER option will
>    be called. If the *fRemoveDSN* option is set to TRUE, the **ConfigDSN**
>    function calls **SQLRemoveDSNFromIni** to remove all the data sources
>    associated with the driver specified in *lpszDriver.* ...
> 2. The driver entry in the system information will be removed.

**`SQLInstallDriverEx`** (install order) —
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstalldriverex-function?view=sql-server-ver17

> **Summary** **SQLInstallDriverEx** adds information about the driver to the
> Odbcinst.ini entry in the system information and increments the driver's
> *UsageCount* by 1. ... This function does not actually copy any files. It is
> the responsibility of the calling program to copy the driver's files to the
> target directory properly.
>
> After **SQLInstallDriverEx** retrieves information about the driver from the
> *lpszDriver* argument, it adds the driver description to the [ODBC Drivers]
> section of the Odbcinst.ini entry in the system information. It then creates
> a section titled with the driver's description and adds the full paths of the
> driver DLL and the setup DLL.

`odbcinst.h` defines the request constants used above (the reference names
them without numbers): `ODBC_INSTALL_DRIVER` = 1, `ODBC_REMOVE_DRIVER` = 2,
`ODBC_CONFIG_DRIVER` = 3, and `ODBC_CONFIG_DRIVER_MAX` = 100. The header's
installer error codes run from `ODBC_ERROR_GENERAL_ERR` = 1 through
`ODBC_ERROR_MAX` = 23; `ODBC_ERROR_DRIVER_SPECIFIC` is documented but not
header-defined, which is why `setup/src/installer.rs` posts it as
`ODBC_ERROR_MAX + 1` and retries a rejected post once with
`ODBC_ERROR_GENERAL_ERR`.

## Frozen decision: no `ConfigDriver` export (ADR 0020 §1)

`flex_odbc_setup.dll` keeps exactly two exports:

| Symbol | Form | Status |
|---|---|---|
| `ConfigDSN` | ANSI, `(HWND, WORD, LPCSTR, LPCSTR) -> BOOL` | exported (ADR 0005) |
| `ConfigDSNW` | wide, `(HWND, WORD, LPCWSTR, LPCWSTR) -> BOOL` | exported (ADR 0005) |
| `ConfigDriver` | ANSI, `(HWND, WORD, LPCSTR, LPCSTR, LPSTR, WORD, WORD*) -> BOOL` | **not exported** |
| `ConfigDriverW` | — | **not exported; the reference defines no wide form** |

This is ADR 0020 decision 1's recommended resolution; owner sign-off is
pending (ADR 0020 Follow-ups). The reasons are the ADR's:

- Everything the function exists for is absent: no driver-specific system
  information to create, no DSN conversion, no file copy, and no pooling
  configuration the setup DLL owns. `SQLConfigDriver(ODBC_CONFIG_DRIVER)` never
  loads the setup DLL.
- The installer already owns every registry effect. `SQLInstallDriverEx`
  writes `[ODBC Drivers]` and the driver key and maintains the usage count;
  `SQLRemoveDriver` decrements it and removes the key at zero. A `ConfigDriver`
  that wrote those entries would race the installer and create a second owner
  for the same key.
- Absence is explicitly conforming: the reference tells setup programs the
  function "might not be available for all drivers" and that they "should
  continue without error."
- An export is a permanent ABI cost with no behavior behind it.

### Absence semantics (what an installer observes)

- `SQLConfigDriver(ODBC_INSTALL_DRIVER)` / `SQLConfigDriver(ODBC_REMOVE_DRIVER)`
  may load `flex_odbc_setup.dll` and find no `ConfigDriver`; the reference
  recommends that the calling program continue without error. This spec freezes
  no driver-observed return for that call: `odbccp32` owns it, and the driver
  posts nothing.
- `SQLConfigDriver(ODBC_CONFIG_DRIVER)` is handled entirely in `odbccp32` and
  never loads the setup DLL.
- Direct-FFI callers must not call `ConfigDriver` on this DLL: the symbol does
  not resolve. There is no fallback entrypoint and no stub.
- Install and uninstall remain `SQLInstallDriverEx` → (optional
  `SQLConfigDriver`) → `SQLRemoveDriver` through `odbccp32`, with the resolved
  `ODBCINST.INI` driver key written by the installer and read only by
  discovery (ADR 0007).

## Frozen export-table guard

The guard must enforce the exact export surface, not merely the presence of
the two expected names.

### `scripts/test.ps1` — export-check

Frozen requirement: the setup export check enumerates the setup DLL's full
`Config*` surface and compares it as a set for equality with
`@('ConfigDSN', 'ConfigDSNW')`; a missing name and any extra name both fail.

```powershell
$setupExpected = @('ConfigDSN', 'ConfigDSNW')
$setupActual = @(Get-DumpbinExports $Dumpbin $SetupDll | Where-Object { $_ -like 'Config*' })
$setupMissing = @($setupExpected | Where-Object { $setupActual -notcontains $_ })
$setupUnexpected = @($setupActual | Where-Object { $setupExpected -notcontains $_ })
```

The current check filters `ConfigDSN*`, so an added `ConfigDriver` export would
not be reported as unexpected. Widening the filter to `Config*` is the frozen
guard; applying it is a separate one-line tooling change, not this
documentation slice. The guard is only satisfied once that filter matches.

### `sdk/abi-tests/tests/setup_exports.rs` — named ABI tests

Load `flex_odbc_setup.dll` through the existing most-recently-modified
`dll_path()` selection; `FLEX_ODBC_SETUP_DLL` still overrides.

| Test | Proves |
|---|---|
| `loads_config_dsn_and_config_dsnw` | both expected symbols resolve with the documented signatures (exists today) |
| `config_driver_is_not_exported` | `library.get::<ConfigDriver>(b"ConfigDriver\0")` and `b"ConfigDriverW\0"` both fail to resolve; `ConfigDSN`/`ConfigDSNW` still do |

`config_driver_is_not_exported` declares the reference `ConfigDriver` type alias
(BOOL `i32`; `HWND` pointer; `WORD`; `LPCSTR`/`LPSTR` pointers; `WORD*`) so the
resolution attempt is typed, and it never calls the symbol. The test lands with
the guard change above, not in this documentation slice.

## Frozen declined surface: every argument and request value

Because no `ConfigDriver` export exists, the driver reads none of these
arguments and none of these request values. The table fixes that mapping so no
future edit can claim partial coverage.

| Argument / request | Frozen behavior today |
|---|---|
| `hwndParent` | never read; the setup DLL shows no UI for driver install/uninstall |
| `fRequest` | never read; no request value is accepted, rejected, or dispatched |
| `lpszDriver` | never read; the setup DLL performs no registry lookup for install/uninstall |
| `lpszArgs` | never read; no driver-specific option is defined |
| `lpszMsg` / `cbMsgMax` / `pcbMsgOut` | never read or written; the DLL posts no message |
| `ODBC_INSTALL_DRIVER` (1) | not delivered to the driver; `SQLInstallDriverEx` owns the registry effect |
| `ODBC_REMOVE_DRIVER` (2) | not delivered to the driver; `SQLRemoveDriver` owns decrement and removal |
| `ODBC_CONFIG_DRIVER` (3) | never delivered; `odbccp32` handles it without loading the setup DLL |
| driver-specific requests (101+) | not delivered; no driver-specific option exists |
| registry / filesystem | the driver makes no install/uninstall write and performs no read |

No FALSE return, no `SQLPostInstallerError` call, and no `SQLInstallerError`
record originates from `flex_odbc_setup.dll` for driver install/uninstall,
because the only entrypoints remain `ConfigDSN`/`ConfigDSNW`.

## Not adopted: the conditional export contract (ADR 0020 §§2–4)

This section freezes the full contract ADR 0020 defines **if the owner reverses
decision 1**. It is inactive: nothing below is implemented or tested today.
A reversal needs its own implementation task (see "Implementation surface if
the decision is reversed") and must not treat this section as authorization.

### Request surface (ADR 0020 §2)

One ANSI entrypoint, matching the reference exactly; no wide form.

```c
BOOL ConfigDriver(
    HWND    hwndParent,
    WORD    fRequest,
    LPCSTR  lpszDriver,
    LPCSTR  lpszArgs,
    LPSTR   lpszMsg,
    WORD    cbMsgMax,
    WORD *  pcbMsgOut);
```

- **`fRequest`.** `ODBC_INSTALL_DRIVER` (1) and `ODBC_REMOVE_DRIVER` (2) are
  accepted no-ops returning TRUE. `ODBC_CONFIG_DRIVER` (3) is rejected because
  a conforming installer never delivers it to the setup DLL. Any other request
  at or below `ODBC_CONFIG_DRIVER_MAX` (100) is rejected. Driver-specific
  requests above `ODBC_CONFIG_DRIVER_MAX` (101+) are rejected with
  `ODBC_ERROR_DRIVER_SPECIFIC` until the driver documents one with its own
  number and `lpszArgs` grammar. The request namespace is separate from
  `ConfigDSN`'s: `ODBC_ADD_DSN` (1) and `ODBC_CONFIG_DSN` (2) numerically
  overlap and must never be dispatched through this path.
- **`hwndParent`.** Null is the documented headless call and is accepted. A
  non-null value is validated with `IsWindow` only to produce
  `ODBC_ERROR_INVALID_HWND`; it is never used to show UI, and `ConfigDriver`
  never displays a dialog.
- **`lpszDriver`.** Required, NUL-terminated ANSI, scanned within the existing
  `MAX_SETUP_STRING_BYTES` (64 KiB) cap and decoded with
  `flex_odbc::platform::decode_ansi`. It must name an existing `ODBCINST.INI`
  key under the resolved root: `SQLInstallDriverEx` writes the entry before
  the install call and `SQLRemoveDriver` calls `ODBC_REMOVE_DRIVER` before
  removing it, so the name is present on both conforming paths. A null,
  unterminated, empty, or unregistered name is `ODBC_ERROR_INVALID_NAME`
  ("It could not be found in the registry"). The check reads only.
- **`lpszArgs`.** Defined by the reference only for driver-specific requests.
  Every driver-specific request is rejected, so it is never parsed. A non-null
  value accompanying an install or remove request is ignored.
- **`lpszMsg` / `cbMsgMax` / `pcbMsgOut`.** `lpszMsg` is an ANSI output buffer
  of `cbMsgMax` bytes. When `cbMsgMax >= 1`, the buffer is always
  NUL-terminated at the message end; if the full message does not fit, it is
  truncated to `cbMsgMax - 1` bytes and the BOOL result is unchanged (the
  reference defines no truncation failure). `pcbMsgOut`, when non-null,
  receives the full untruncated message byte count excluding the terminator;
  it is 0 when there is no message. A null `lpszMsg` or a `cbMsgMax` of 0
  writes nothing but still sets `pcbMsgOut` when non-null. A success with no
  message writes `lpszMsg[0] = 0` when `cbMsgMax >= 1`.
- **Entry mechanics.** `extern "system"`, `#[unsafe(no_mangle)]`, wrapped in
  `catch_unwind`; a panic becomes FALSE with one posted installer error and
  must never unwind into `odbccp32`. Pointer reads are bounded before any
  allocation, exactly like the `ConfigDSN` adapters.

Validation order: request type first (an unsupported request is rejected
before any pointer is read, matching `ConfigDSN`), then `hwndParent`, then
`lpszDriver`, then the message buffer.

### `SQLPostInstallerError` / `SQLInstallerError` mapping (ADR 0020 §3)

The implementation posts exactly one installer error per FALSE return through
the existing `setup/src/installer.rs` layer (dynamically resolved
`odbccp32.dll`, no link-time import). No success path posts.

Retrieval follows the reference: `SQLInstallerError` addresses records 1
through 8 and returns `SQL_NO_DATA` when there is no further record; the
installer error queue is flushed each time a new installer function is called,
so an application cannot retrieve errors from anything except the last
installer-function call. In the direct setup-DLL ABI test the calls are the
DLL, the post, and the read, and the existing `latest_installer_error` helper
records that record 1 can hold an earlier test's error; each test therefore
reads immediately after the call it asserts, reads until `SQL_NO_DATA`, keeps
the last record, and never relies on a record from an earlier installer
operation.

| Condition | Return | Posted code |
|---|---|---|
| `ODBC_INSTALL_DRIVER` accepted | TRUE | none |
| `ODBC_REMOVE_DRIVER` accepted | TRUE | none |
| `lpszDriver` null, unterminated, empty, or not registered in `ODBCINST.INI` | FALSE | `ODBC_ERROR_INVALID_NAME` (7) |
| non-null `hwndParent` is not a valid window | FALSE | `ODBC_ERROR_INVALID_HWND` (3) |
| `fRequest` is neither accepted value and is at or below `ODBC_CONFIG_DRIVER_MAX` (0, 3, 99) | FALSE | `ODBC_ERROR_INVALID_REQUEST_TYPE` (5) |
| `fRequest` is a driver-specific request above `ODBC_CONFIG_DRIVER_MAX` (101+, none defined) | FALSE | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once with `ODBC_ERROR_GENERAL_ERR` (1) if rejected |
| the driver key exists but cannot be read (for example, access denied) | FALSE | `ODBC_ERROR_REQUEST_FAILED` (11) |
| panic | FALSE | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once with `ODBC_ERROR_GENERAL_ERR` (1) |

- `ODBC_ERROR_DRIVER_SPECIFIC` is used only for an unimplemented
  driver-specific request and for the panic fallback; every other defined
  failure uses a header-defined code. The existing posting layer retries a
  rejected 24 once with `ODBC_ERROR_GENERAL_ERR`, so the documented fallback is
  reachable on those two branches only.
- The message text is ANSI, secret-free, and names no registry value: for
  example "the driver is not registered in ODBCINST.INI", "unsupported
  ConfigDriver request <n>", "driver-specific ConfigDriver request <n> is not
  implemented", "the parent window handle is invalid", "the driver
  registration could not be read", "ConfigDriver panicked".
- No path logs, prompts, or spawns a sidecar.
- The installer's own codes (`ODBC_ERROR_LOAD_LIBRARY_FAILED`, for example) are
  posted by `odbccp32` around this call and are outside the driver's mapping.

### Registry effects: none (ADR 0020 §4)

`ConfigDriver` would perform no registry mutation and no filesystem change:

| May read | May not write |
|---|---|
| The resolved `ODBCINST.INI` driver key and its presence (read-only), through the setup engine's existing root resolution and the `FLEX_ODBC_ODBCINST_ROOT` test override | The driver key, `[ODBC Drivers]`, `UsageCount`, any DSN key, `ODBC.INI`, any file, any environment variable, any setup value (`SetupSchema`, `SetupProvider`, transport/TLS values) |

- **Install** assumes `SQLInstallDriverEx` has written the driver entry before
  `SQLConfigDriver(ODBC_INSTALL_DRIVER)` reaches the setup DLL. The driver has
  nothing to add; writing defaults would duplicate installer ownership and make
  install order-dependent.
- **Remove** assumes `SQLRemoveDriver` has already decremented the usage count
  and will remove the key after the call. `ConfigDriver` must not delete the
  key, a DSN, or any value: a repeated uninstall is an idempotent TRUE, and a
  missing key is `ODBC_ERROR_INVALID_NAME`, never a delete.
- **No value validation.** `ProtocolType`, `TransportEndpoint`, TLS material,
  and the token path may be supplied after install by a provisioning step.
  Validating them here would fail a recoverable install; connect-time discovery
  already reports `IM002`/`IM001` on a host-only environment (ADR 0007).
  `ConfigDriver` checks that the key name exists, not its contents.
- **One configuration surface.** The driver key is the only discovery source,
  so `ConfigDriver` cannot create, relocate, or supplement it. A future
  driver-specific option that needs configuration must extend the documented
  key values through ADR 0007, not add a parallel store here.

### `ConfigDSN` remains the add/configure/remove path (ADR 0020 §5)

Even if exported, `ConfigDriver` does not accept, translate, or forward DSN
requests:

- DSN add, configure, and remove stay on `ConfigDSN`/`ConfigDSNW` with
  `ODBC_ADD_DSN`, `ODBC_CONFIG_DSN`, and `ODBC_REMOVE_DSN` (ADR 0005 §5 and
  §8). The mode matrix and dialog behavior do not change.
- `ConfigDriver` does not call `ConfigDSN`, and `ConfigDSN` does not call
  `ConfigDriver`. A DSN removal requested by
  `SQLRemoveDriver(fRemoveDSN = TRUE)` is performed by the installer calling
  `ConfigDSN`, exactly as the reference describes.
- Driver installation is the installer's job; adding a second install mode to
  `ConfigDSN` would duplicate it and misstate the reference.

### Conditional scenario table (only if the owner reverses decision 1)

| Id | Scenario | Proves |
|---|---|---|
| C1 | `ODBC_INSTALL_DRIVER` accepted | `TRUE`, no message, no installer error |
| C2 | `ODBC_REMOVE_DRIVER` accepted | `TRUE`, no message, no installer error; repeated call is idempotent |
| C3 | Driver not registered | null/unterminated/empty/unregistered `lpszDriver` → `FALSE` + `ODBC_ERROR_INVALID_NAME` |
| C4 | Invalid request type | 0, 3, and 99 → `FALSE` + `ODBC_ERROR_INVALID_REQUEST_TYPE`; 101+ → `FALSE` + `ODBC_ERROR_DRIVER_SPECIFIC` (retried once as general if rejected) |
| C5 | Invalid parent handle | non-null non-window `hwndParent` → `FALSE` + `ODBC_ERROR_INVALID_HWND`; null is accepted |
| C6 | Message buffer | exact fit, truncation to `cbMsgMax - 1`, null `pcbMsgOut`, null `lpszMsg`, `cbMsgMax = 0` |
| C7 | Driver-key read failure | key exists but cannot be read → `FALSE` + `ODBC_ERROR_REQUEST_FAILED`; no write attempted |
| C8 | Panic containment | a panic returns `FALSE`, posts one error (driver-specific, retried once as general), never unwinds |
| C9 | No registry mutation | full `ODBCINST.INI` and `ODBC.INI` snapshot unchanged across install, remove, and failure paths |
| C10 | `ConfigDSN` unchanged | add/configure/remove still work; `ConfigDriver` is not a DSN path and does not call `ConfigDSN` |
| C11 | Installer flow (opt-in DM tier) | `SQLInstallDriverEx` → `SQLConfigDriver(ODBC_INSTALL_DRIVER)` → `SQLRemoveDriver` drives the setup DLL through `odbccp32` |

Conditional expected outcomes:

| Call | Return | Installer error | Registry |
|---|---|---|---|
| `ConfigDriver(null, ODBC_INSTALL_DRIVER, registered, ...)` | `TRUE` | none | unchanged |
| `ConfigDriver(null, ODBC_REMOVE_DRIVER, registered, ...)` | `TRUE` | none | unchanged |
| `ConfigDriver(null, ODBC_REMOVE_DRIVER, registered, ...)` again | `TRUE` | none | unchanged |
| `ConfigDriver(null, <0/3/99>, ...)` | `FALSE` | `ODBC_ERROR_INVALID_REQUEST_TYPE` (5) | unchanged |
| `ConfigDriver(null, <101+>, ...)` | `FALSE` | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once as `ODBC_ERROR_GENERAL_ERR` (1) if rejected | unchanged |
| `ConfigDriver(null, install/remove, null)` | `FALSE` | `ODBC_ERROR_INVALID_NAME` (7) | unchanged |
| `ConfigDriver(null, install/remove, "Not Registered")` | `FALSE` | `ODBC_ERROR_INVALID_NAME` (7) | unchanged |
| `ConfigDriver((HWND)0x1, install, registered, ...)` on a non-window | `FALSE` | `ODBC_ERROR_INVALID_HWND` (3) | unchanged |
| key present but unreadable | `FALSE` | `ODBC_ERROR_REQUEST_FAILED` (11) | unchanged |
| panic in the request path | `FALSE` | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once as `ODBC_ERROR_GENERAL_ERR` (1) | unchanged |
| message longer than `cbMsgMax - 1` | `TRUE`/`FALSE` unchanged | per the failure row | text truncated, `pcbMsgOut` full count |

### Conditional named tests

Only if the owner reverses decision 1. Names are frozen; a test may be split
further, but the named test must exist and pass. Tests use
`FLEX_ODBC_ODBCINST_ROOT` (like the existing setup conformance suite) and run
with `--test-threads=1`.

Setup unit tests — `setup/src/config_driver.rs` (`#[cfg(test)]`):

| Test | Proves |
|---|---|
| `install_and_remove_are_no_ops_that_return_true` | C1, C2: TRUE, no post, idempotent remove |
| `unregistered_driver_is_invalid_name` | C3: null, unterminated, empty, and absent key → 7 |
| `requests_at_or_below_max_are_invalid_request_type` | C4: 0, 3, 99 → 5 |
| `driver_specific_request_is_driver_specific_error` | C4: 101+ → 24, retried once as 1 |
| `non_window_parent_is_invalid_hwnd_and_null_is_accepted` | C5 |
| `message_buffer_truncates_without_changing_the_result` | C6: exact fit, truncation, null `pcbMsgOut`, null `lpszMsg`, `cbMsgMax = 0`, success writes `lpszMsg[0] = 0` |
| `unreadable_driver_key_is_request_failed` | C7: 11, no write |
| `panic_posts_once_and_never_unwinds` | C8: FALSE, 24 with the general retry |
| `install_remove_and_failure_paths_write_nothing` | C9: full `ODBCINST.INI`/`ODBC.INI` snapshot unchanged |
| `configdsn_path_is_unchanged` | C10: the DSN mode matrix still works and is never dispatched here |

ABI tests — `sdk/abi-tests/tests/setup_exports.rs`:

| Test | Proves |
|---|---|
| `config_driver_resolves_and_returns_true_for_install` | C1 at the C ABI, with the null `HWND` |
| `config_driver_invalid_request_posts_invalid_request_type` | C4 at the C ABI, read through `SQLInstallerError` |
| `config_driver_panic_is_contained` | C8 (via a test-only panic hook, as the setup crate already does) |

Installer tier — `scripts/test-dm.ps1` (opt-in, `odbccp32`):

| Test | Proves |
|---|---|
| `install_configure_and_remove_driver_through_odbccp32` | C11: the installer flow loads the setup DLL and returns cleanly |

## Replay plan

- Not applicable. There is no capture and no application ODBC entrypoint.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the declined decision is covered by the export-table guard above
  (`scripts/test.ps1` and the setup ABI test). The conditional contract's tests
  are reference-based, not baseline-based, and exist only after a reversal.

## Implementation surface if the decision is reversed (deferred)

From ADR 0020 §6; nothing here is authorized by this slice:

- `setup/src/config_driver.rs` (new request path) and `setup/src/ffi.rs` (the
  one export, the shared `finish` panic/posting pattern).
- `setup/src/lib.rs` (the "exports only `ConfigDSN` and `ConfigDSNW`" doc
  comment), `scripts/test.ps1`'s `setupExpected` list and `Config*` filter, and
  `sdk/abi-tests/tests/setup_exports.rs`.
- `scripts/test-dm.ps1` for the opt-in `odbccp32` install/remove flow.
- This spec is already the implementation coverage; a reversal promotes it from
  "not adopted" to active without a new spec.

No `proto/`, sidecar, mock, sample, baseline, `flex_odbc.dll` export, or
`.claude/` change is involved either way.

## Out of scope / no-change list (this slice)

- No export and no setup-engine/FFI implementation; the declined decision
  stands and the conditional contract is not built.
- No `scripts/test.ps1` or `sdk/abi-tests` change; the guard requirement is
  frozen here, and applying it (widen `ConfigDSN*` to `Config*`, add
  `config_driver_is_not_exported`) is a separate tooling/ABI change.
- No `proto/` change; no mock-sidecar, sample, `flex_odbc.dll` export-table, or
  wire change.
- No `function-baselines.json`, `query-baselines.json`, `test-data/expected/*`,
  `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or `tools/sqlserver-baseline` change.
- No `.claude/` edit and no `docs/archive/deferred.md` edit; the 2026-12-05 entry stays
  open as the ADR tracker and lane 1 owns that file while its tasks are
  pending.

## Conflicts / pending

- ADR 0020 §1 (export or not) is an owner decision whose recommended
  resolution is no export. This spec freezes that resolution; if the owner
  reverses it, the "Not adopted" contract above activates through a separate
  implementation task, not by editing this file's decision.
- The existing `scripts/test.ps1` filter is `ConfigDSN*`, which does not catch
  an added `ConfigDriver`; the frozen guard is the `Config*` filter in this
  spec. Until that filter and `config_driver_is_not_exported` land, the
  no-export decision is asserted only by code review, not by the gate.
- The conditional register-name check depends on the resolved `ODBCINST.INI`
  root, so those tests use `FLEX_ODBC_ODBCINST_ROOT` like the existing setup
  conformance suite.
- No reference/capture conflict: the reference defines the returns and the
  installer codes; ADR 0020 only chooses the conforming absence.
