# 0020 — ConfigDriver install/uninstall contract for the setup DLL

- **Status:** Proposed (2026-12-14, task architect). The open decisions are
  addressed across §1–§6 as the architect's recommended resolution for
  project-owner sign-off. No export, setup-engine implementation, or wire change
  lands with this ADR; `docs/deferred.md` (2026-12-05) stays open as the
  implementation tracker.
- **Implementation:** no code — `ConfigDriver` was declined; the setup DLL exports only `ConfigDSN` and `ConfigDSNW`
- **Date:** 2026-12-14
- **Deciders:** project owner (sign-off), task architect (design)
- **Related:** ADR 0005 (DSN setup dialog and v1 scope), ADR 0014 decision 7
  (`ConfigDriver` not decided there), ADR 0007 (gRPC transport and
  registry-only discovery), `docs/archive/setup-dialog-plan.md`, `docs/roadmap.md`
  Phase 6, `docs/deferred.md` (2026-12-05),
  `docs/test-specs/phase-6/config-driver.md`
- **Amends:** none. If accepted, this ADR resolves the `ConfigDriver`
  deferral recorded in ADR 0005 §2, §5, §12 and ADR 0014 decision 7.
- **Wire impact:** none. No proto field, no capability bit, no
  `PROTOCOL_VERSION` change, no sidecar request, and no new configuration
  source the host reads.

## Context

v1 of the setup surface is `ConfigDSN`/`ConfigDSNW` add/configure/remove for
user and system DSNs plus all four `SQLDriverConnect` completion modes (ADR
0005). Driver installation and uninstallation were deferred, and ADR 0014
decision 7 deliberately left `ConfigDriver` undecided so it would get its own
ADR and its own queue entry.

The reference splits the surface cleanly:

- The **installer DLL** (`odbccp32`) registers and unregisters drivers.
  `SQLInstallDriverEx` writes the `[ODBC Drivers]` entry and the driver key,
  increments the component usage count, and copies no files. `SQLRemoveDriver`
  decrements the usage count and, at zero, removes the driver entry.
- `SQLConfigDriver` loads the driver's setup DLL and calls its `ConfigDriver`
  function for `ODBC_INSTALL_DRIVER` and `ODBC_REMOVE_DRIVER`. For
  `ODBC_CONFIG_DRIVER` (connection-pooling timeout) "all processing is
  performed in the ODBC installer, so that the driver setup DLL does not have
  to be loaded."
- `ConfigDriver` exists so "a setup program [can] perform install and uninstall
  functions without requiring the program to call `ConfigDSN`" — driver-specific
  system information creation and DSN conversions during installation, and their
  cleanup during uninstallation. It is not the DSN add/configure/remove API.

Three project facts constrain the decision:

1. **Discovery is one registry key.** The resolved
   `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key is the only source (ADR
   0007). There is no `driver.properties`, no `FLEX_ODBC_CONFIG`, and no
   process-CWD search. The setup DLL must not invent a second configuration
   surface.
2. **The setup DLL exports exactly `ConfigDSN` and `ConfigDSNW`.**
   `setup/src/lib.rs` documents that, `scripts/test.ps1` asserts it, and
   `sdk/abi-tests/tests/setup_exports.rs` loads both symbols. Any new export is
   a permanent ABI commitment and a gate change.
3. **flex-odbc has no driver-specific install content.** It performs no DSN
   conversion, creates no driver-specific system information, copies no files,
   and owns no connection-pooling configuration. The driver key's values
   (`ProtocolType`, `TransportEndpoint`, `TransportTls*`,
   `TransportTokenFile`, `SetupSchema`, `SetupProvider`) are supplied by the
   installer or a provisioning step and read by discovery; they are not
   derived at install time.

The reference explicitly tolerates a setup DLL that does not implement
`ConfigDriver`: "The calling program should be aware that this function might
not be available for all drivers. In such a case, the calling program should
continue without error." (`SQLConfigDriver`, Comments.)

## Reference digest

Verbatim from the Microsoft ODBC Programmer's Reference (SQL Server 2025
surface, `?view=sql-server-ver17`), retained as the oracle for every SQLSTATE
and installer code below.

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
> *lpszDriver* [Input] The name of the driver as registered in the
> Odbcinst.ini key of the system information.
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

## Decisions

### 1. Do not export `ConfigDriver` in v1 (open decision)

**Recommended: no export.** `flex_odbc_setup.dll` keeps exactly `ConfigDSN`
and `ConfigDSNW`.

Reasons:

- **Everything the function is for is absent.** There is no driver-specific
  system information to create, no DSN conversion to perform, no file to copy,
  and no pooling configuration the setup DLL owns. `SQLConfigDriver` with
  `ODBC_CONFIG_DRIVER` never loads the setup DLL at all.
- **The installer already owns every registry effect.** `SQLInstallDriverEx`
  writes the `[ODBC Drivers]` value and the driver key and maintains the usage
  count; `SQLRemoveDriver` decrements it and removes the key at zero. A
  `ConfigDriver` that wrote those entries would race the installer and create
  a second owner for the same key.
- **Absence is explicitly supported.** The reference tells setup programs that
  the function "might not be available for all drivers" and that they "should
  continue without error", so a driver without the export is conforming.
- **An export is a permanent cost.** It adds a public ABI symbol, a gate
  assertion in `scripts/test.ps1`, an ABI test, and a maintenance surface with
  no behavior behind it. flex-odbc's public exports are deliberate and
  documented; a no-op export is not worth that.
- **ConfigDSN is unaffected.** DSN add/configure/remove continues through
  `ConfigDSN`/`ConfigDSNW` (ADR 0005); nothing in this surface asks the driver
  setup DLL to install itself.

If the owner prefers an explicit success answer over absence, decisions 2–6
define the exact contract, and a separate implementation task adds it. The ADR
records that contract now so the choice is fully specified either way.

### 2. Request surface, if the owner chooses to export (open decision)

One ANSI entrypoint, matching the reference exactly:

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

- **No wide form.** The reference defines no `ConfigDriverW`, and
  `SQLConfigDriver` is ANSI. The setup DLL gains exactly one export, not two.
- **`fRequest`.** `ODBC_INSTALL_DRIVER` (1) and `ODBC_REMOVE_DRIVER` (2) are
  accepted and are no-ops returning TRUE. `ODBC_CONFIG_DRIVER` (3) is never
  delivered by a conforming installer (it is handled entirely in `odbccp32`);
  if it arrives it is rejected. Driver-specific requests above
  `ODBC_CONFIG_DRIVER_MAX` (101 and up) are rejected with
  `ODBC_ERROR_DRIVER_SPECIFIC` until the driver documents one, with its own
  number and its own `lpszArgs` grammar. The numeric overlap with
  `ConfigDSN`'s `ODBC_ADD_DSN` (1) and
  `ODBC_CONFIG_DSN` (2) is accidental: the two functions have separate request
  namespaces, and the implementation must not dispatch a `ConfigDriver`
  request through `ConfigDSN`'s `request_mode`.
- **`hwndParent`.** Null is the documented headless call and is accepted. A
  non-null value is validated with `IsWindow` (user32, already linked by the
  setup DLL) only to produce the reference's `ODBC_ERROR_INVALID_HWND`; it is
  never used to show UI, and `ConfigDriver` never displays a dialog.
- **`lpszDriver`.** Required, NUL-terminated ANSI, scanned within the existing
  `MAX_SETUP_STRING_BYTES` (64 KiB) cap and decoded with
  `flex_odbc::platform::decode_ansi`. It must name an existing
  `ODBCINST.INI` key under the resolved root: `SQLInstallDriverEx` writes the
  entry before the install call and `SQLRemoveDriver` calls
  `ODBC_REMOVE_DRIVER` before removing it, so the name is present on both
  conforming paths. A null, unterminated, empty, or unregistered name is
  `ODBC_ERROR_INVALID_NAME` (the reference: "It could not be found in the
  registry"). Validation reads only; see §4.
- **`lpszArgs`.** Defined by the reference only for driver-specific requests.
  Because every driver-specific request is rejected, it is never parsed. A
  non-null value accompanying an install or remove request is ignored.
- **`lpszMsg` / `cbMsgMax` / `pcbMsgOut`.** `lpszMsg` is an ANSI output buffer
  of `cbMsgMax` bytes. When `cbMsgMax >= 1`, the buffer is always
  NUL-terminated at the message end; if the full message does not fit, it is
  truncated to `cbMsgMax - 1` bytes and the call still returns TRUE/FALSE (the
  reference has no truncation failure for `ConfigDriver`). `pcbMsgOut`, when
  non-null, receives the full untruncated message byte count excluding the
  terminator; it is 0 when there is no message. A null `lpszMsg` or a
  `cbMsgMax` of 0 writes nothing but still sets `pcbMsgOut` when non-null. A
  success with no message writes `lpszMsg[0] = 0` when `cbMsgMax >= 1`.
- **Entry mechanics.** `extern "system"`, `#[unsafe(no_mangle)]`, wrapped in
  `catch_unwind`; a panic becomes FALSE with one posted installer error and
  must never unwind into `odbccp32`. Pointer reads are bounded before any
  allocation, exactly like the `ConfigDSN` adapters.

Validation order: request type first (an unsupported request is rejected
before any pointer is read, matching `ConfigDSN`), then `hwndParent`, then
`lpszDriver`, then the message buffer.

### 3. `SQLPostInstallerError` mapping (open decision)

The implementation posts exactly one installer error per FALSE return through
the existing `setup/src/installer.rs` layer (dynamically resolved
`odbccp32.dll`, no link-time import):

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

- `ODBC_ERROR_DRIVER_SPECIFIC` is used only for a driver-specific request that
  this version does not implement and for the panic fallback; every other
  defined failure uses a header-defined code. The existing posting layer
  retries a rejected 24 once with `ODBC_ERROR_GENERAL_ERR`, so the documented
  fallback is reachable on those two branches only.
- The message text is secret-free and names no registry value: for example
  "the driver is not registered in ODBCINST.INI", "unsupported ConfigDriver
  request <n>", "driver-specific ConfigDriver request <n> is not implemented",
  "the parent window handle is invalid", "the driver registration could not be
  read", "ConfigDriver panicked".
- No success path posts. No path logs, prompts, or spawns a sidecar.
- The installer's own codes (`ODBC_ERROR_LOAD_LIBRARY_FAILED`, for example)
  are posted by `odbccp32` around this call and are outside the driver's
  mapping.

### 4. Registry effects: none (open decision)

`ConfigDriver` performs **no registry mutation** and no filesystem change:

| May read | May not write |
|---|---|
| The resolved `ODBCINST.INI` driver key and its presence (read-only), through the setup engine's existing root resolution and the `FLEX_ODBC_ODBCINST_ROOT` test override | The driver key, `[ODBC Drivers]`, `UsageCount`, any DSN key, `ODBC.INI`, any file, any environment variable, any setup value (`SetupSchema`, `SetupProvider`, transport/TLS values) |

- **Install** assumes `SQLInstallDriverEx` has written the driver entry before
  `SQLConfigDriver(ODBC_INSTALL_DRIVER)` reaches the setup DLL. The driver has
  nothing to add to that entry; writing defaults would duplicate installer
  ownership and make install order-dependent.
- **Remove** assumes `SQLRemoveDriver` has already decremented the usage count
  and will remove the key after the call. `ConfigDriver` must not delete the
  key, a DSN, or any value: a repeated uninstall is an idempotent TRUE, and a
  missing key is `ODBC_ERROR_INVALID_NAME`, never a delete.
- **No value validation.** The driver key's `ProtocolType`,
  `TransportEndpoint`, TLS material, and token path may be supplied after
  install by a provisioning step. Validating them here would fail an install
  that is recoverable, and connect-time discovery already reports `IM002` /
  `IM001` on a host-only environment (ADR 0007). `ConfigDriver` checks the key
  name exists, not its contents.
- **One configuration surface.** Because the driver key is the only discovery
  source, `ConfigDriver` cannot create, relocate, or supplement it. A future
  driver-specific option that needs configuration must extend the documented
  key values through ADR 0007, not add a parallel store here.

### 5. `ConfigDSN` remains the add/configure/remove path (open decision)

The reference defines `ConfigDriver` as the install/uninstall hook, not the
DSN API. Even if exported, it does not accept, translate, or forward DSN
requests:

- DSN add, configure, and remove stay on `ConfigDSN`/`ConfigDSNW` with
  `ODBC_ADD_DSN`, `ODBC_CONFIG_DSN`, and `ODBC_REMOVE_DSN` (ADR 0005 §5 and
  §8). The mode matrix and the dialog behavior do not change.
- `ConfigDriver` does not call `ConfigDSN`, and `ConfigDSN` does not call
  `ConfigDriver`. A DSN removal requested by `SQLRemoveDriver(fRemoveDSN =
  TRUE)` is performed by the installer calling `ConfigDSN`, exactly as the
  reference describes.
- Driver installation is the installer's job (`SQLInstallDriverEx`,
  `SQLRemoveDriver`, `SQLConfigDriver`); adding a second install mode to
  `ConfigDSN` would duplicate it and misstate the reference.

### 6. Gate and file impact if the owner approves the export

The implementation task would touch, at minimum:

- `setup/src/config_driver.rs` (new request path) and `setup/src/ffi.rs` (the
  one export, the shared `finish` panic/posting pattern).
- `setup/src/lib.rs` (the "exports only `ConfigDSN` and `ConfigDSNW`" doc
  comment), `scripts/test.ps1`'s `setupExpected` list, and
  `sdk/abi-tests/tests/setup_exports.rs` (resolve the new symbol and assert
  the request and error mapping at the ABI boundary).
- The phase-6 test spec `docs/test-specs/phase-6/config-driver.md`, promoted
  from skeleton to implementation coverage.

No `proto/`, sidecar, mock, sample, baseline, export of `flex_odbc.dll`, or
`.claude/` change is involved either way.

## Consequences

- **Recommended (no export).** The setup DLL export table, `scripts/test.ps1`,
  and the ABI tests stay unchanged. Driver install and uninstall work through
  `odbccp32` with the driver key exactly as discovery expects, and a setup
  program that calls `SQLConfigDriver` continues without error when the
  function is absent, as the reference allows.
- **If exported.** Install and uninstall get an explicit TRUE with no side
  effects, at the cost of one public symbol, the gate/ABI updates above, and
  an implementation test surface. The behavior remains a no-op, so the risk is
  confined to the ABI boundary.
- Either way there is no second configuration surface, no usage-count
  ownership conflict, and no DSN path change.
- The 2026-12-05 `docs/deferred.md` entry stays open until the owner accepts
  this ADR or the follow-up implementation task lands; lane 1 owns that file
  while its current tasks are pending.

## Alternatives considered

- **Export a no-op `ConfigDriver` now.** Reasonable if the owner wants an
  explicit success, and fully defined by §2–§4, but it adds a permanent ABI
  commitment for behavior that already has a conforming absence. Rejected for
  v1.
- **Use `ODBC_INSTALL_DRIVER` to validate the driver key and write defaults.**
  Rejected: the installer wrote the key and owns it, provisioning may fill
  values later, and connect-time discovery already produces `IM002`/`IM001`.
- **Use `ODBC_REMOVE_DRIVER` to delete the key or DSNs.** Rejected:
  `SQLRemoveDriver` owns usage counting and removal; the driver would race it
  and break idempotent uninstall.
- **Add a driver-specific request (for example, a version or health probe).**
  Rejected for v1: there is no named consumer, and the reference warns that
  driver-specific options reduce interoperability and must be documented.
- **Add `ConfigDriverW`.** Rejected: the reference defines no wide form and
  `SQLConfigDriver` is ANSI.
- **Implement `ODBC_CONFIG_DRIVER` (connection-pooling timeout).** Rejected:
  the reference performs it entirely in the installer and does not load the
  setup DLL.
- **Route DSN CRUD through `ConfigDriver` to avoid the `ConfigDSN` surface.**
  Rejected: it contradicts the reference split and ADR 0005.

## Follow-ups

- Project-owner sign-off on §1 (export or not) and, if exporting, on §2–§4.
- If no export (recommended): close the 2026-12-05 `docs/deferred.md` entry
  when the owner accepts this ADR; no code task is needed.
- If export approved: implement `setup/src/config_driver.rs` and the FFI
  export, reuse the installer-error layer, update `setup/src/lib.rs`,
  `scripts/test.ps1`, and `sdk/abi-tests/tests/setup_exports.rs`, and promote
  `docs/test-specs/phase-6/config-driver.md` to implementation coverage.
- No proto, capability, mock, sample, baseline, `REQUIRED_SCENARIOS`,
  `PENDING_REPLAY`, or capture work.

## References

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
- ADR 0005 — DSN and setup dialog, §2 (scope), §5 (mode matrix), §12
  (deferrals), Follow-ups.
- ADR 0014 decision 7 — `ConfigDriver` is not decided there.
- ADR 0007 — gRPC transport and registry-only discovery.
