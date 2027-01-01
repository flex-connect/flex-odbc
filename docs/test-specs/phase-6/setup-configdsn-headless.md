# Setup DLL: ConfigDSN/ConfigDSNW headless path (Phase 6, ADR 0005 phase 2a)

Task: `6-setup-configdsn-headless`. Branch: `feat/setup-configdsn-headless`.

Scope: a new workspace member `setup/` (package `flex-odbc-setup`, lib
`flex_odbc_setup`, crate types `cdylib` and `rlib`) exporting `ConfigDSN` and
`ConfigDSNW`; the headless request path for `ODBC_ADD_DSN`,
`ODBC_CONFIG_DSN`, and `ODBC_REMOVE_DSN`; doubly-null-terminated attribute
parsing; `SQLGetConfigMode` scope with the `FlexOdbcScope` fallback;
`SQLValidDSN`-conformant DSN-name validation in the existing phase-1a helper;
installer-error posting; `scripts/build-sdk.ps1` staging and `scripts/test.ps1`
build/export checks; a setup ABI test; `test-harness/tests/setup_config_dsn.rs`;
`DEVELOPMENT.md` / `BUILD.md` updates. No dialog, no `SQLDriverConnect`, no
sidecar, no proto, no sample, no capture, and no baseline change.

This fixture is host-internal: there is no SQL Server oracle for `ConfigDSN`
(the function is called by the installer, not by the driver's data path). It
follows the phase-1a–1d convention: the architect writes the spec from the
reference and the ADR; no capture or `REQUIRED_SCENARIOS` change.

Normative sources, in order: the ConfigDSN, SQLValidDSN, SQLGetConfigMode, and
SQLInstallerError/SQLPostInstallerError reference pages (below), ADR 0005
(`docs/adr/0005-dsn-setup-dialog.md`) §§1, 4, 5, 8, 9, 10, 11, and
`docs/archive/setup-dialog-plan.md` phase 2. Where this spec fixes a detail the ADR
leaves open, this spec is the frozen fixture for the slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlvaliddsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconfigmode-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstallererror-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlpostinstallererror-function?view=sql-server-ver17

## Reference digest

Verbatim from the ConfigDSN page. Do not paraphrase.

> **ConfigDSN** adds, modifies, or deletes data sources from the system
> information. It may prompt the user for connection information. It can be in
> the driver DLL or a separate setup DLL.
>
> ```cpp
> BOOL ConfigDSN(
>      HWND     hwndParent,
>      WORD     fRequest,
>      LPCSTR   lpszDriver,
>      LPCSTR   lpszAttributes);
> ```
>
> *hwndParent* [Input] Parent window handle. The function will not display any
> dialog boxes if the handle is null.
>
> *fRequest* [Input] Type of request. The *fRequest* argument must contain one
> of the following values:
>
> ODBC\_ADD\_DSN: Add a new data source.
>
> ODBC\_CONFIG\_DSN: Configure (modify) an existing data source.
>
> ODBC\_REMOVE\_DSN: Remove an existing data source.
>
> *lpszDriver* [Input] Driver description (usually the name of the associated
> DBMS) presented to users instead of the physical driver name.
>
> *lpszAttributes* [Input] A doubly null-terminated list of attributes in the
> form of keyword-value pairs. For more information, see "Comments."

Verbatim: Returns.

> The function returns TRUE if it is successful, FALSE if it fails.

Verbatim: Diagnostics.

> When **ConfigDSN** returns FALSE, an associated *\*pfErrorCode* value is
> posted to the installer error buffer by a call to **SQLPostInstallerError**
> and can be obtained by calling **SQLInstallerError**. The following table
> lists the *\*pfErrorCode* values that can be returned by
> **SQLInstallerError** and explains each one in the context of this function.
>
> | *\*pfErrorCode* | Error | Description |
> | --- | --- | --- |
> | ODBC\_ERROR\_INVALID\_HWND | Invalid window handle | The *hwndParent* argument was invalid. |
> | ODBC\_ERROR\_INVALID\_KEYWORD\_VALUE | Invalid keyword-value pairs | The *lpszAttributes* argument contained a syntax error. |
> | ODBC\_ERROR\_INVALID\_NAME | Invalid driver or translator name | The *lpszDriver* argument was invalid. It could not be found in the registry. |
> | ODBC\_ERROR\_INVALID\_REQUEST\_TYPE | Invalid type of request | The *fRequest* argument was not one of the following: ODBC\_ADD\_DSN ODBC\_CONFIG\_DSN ODBC\_REMOVE\_DSN |
> | ODBC\_ERROR\_REQUEST\_FAILED | *Request* failed | Could not perform the operation requested by the *fRequest* argument. |
> | ODBC\_ERROR\_DRIVER\_SPECIFIC | Driver- or translator-specific error | A driver-specific error for which there is no defined ODBC installer error. The *SzError* argument in a call to the **SQLPostInstallerError** function should contain the driver-specific error message. |

Verbatim: Comments.

> **ConfigDSN** receives connection information from the installer DLL as a
> list of attributes in the form of keyword-value pairs. Each pair is
> terminated with a null byte, and the entire list is terminated with a null
> byte. (That is, two null bytes mark the end of the list.) Spaces are not
> allowed around the equal sign in the keyword-value pair. **ConfigDSN** can
> accept keywords that are not valid keywords for **SQLBrowseConnect** and
> **SQLDriverConnect**. **ConfigDSN** does not necessarily support all keywords
> that are valid keywords for **SQLBrowseConnect** and **SQLDriverConnect**.
> (**ConfigDSN** does not accept the **DRIVER** keyword.) The keywords used by
> the **ConfigDSN** function must support all the options required to re-create
> the data source using the AUTO setup feature of the installer. When the uses
> of the **ConfigDSN** values and the connection string values are the same,
> the same keywords should be used.
>
> As in **SQLBrowseConnect** and **SQLDriverConnect**, the keywords and their
> values should not contain the **[]{}(),;?\*=!@** characters, and the value of
> the **DSN** keyword cannot consist only of blanks. Because of the registry
> grammar, keywords and data source names cannot contain the backslash (\)
> character.
>
> **ConfigDSN** should call **SQLValidDSN** to check the length of the data
> source name and to verify that no invalid characters are included in the
> name. If the data source name is longer than SQL\_MAX\_DSN\_LENGTH or includes
> invalid characters, **SQLValidDSN** returns an error and **ConfigDSN**
> returns an error. The length of the data source name is also checked by
> **SQLWriteDSNToIni**.

Verbatim: Adding, Modifying, and Deleting.

> If a data source name is passed to **ConfigDSN** in *lpszAttributes*,
> **ConfigDSN** checks that the name is valid. If the data source name matches
> an existing data source name and *hwndParent* is null, **ConfigDSN**
> overwrites the existing name. If it matches an existing name and
> *hwndParent* is not null, **ConfigDSN** prompts the user to overwrite the
> existing name.
>
> If **ConfigDSN** cannot get complete connection information for a data
> source, it returns FALSE.
>
> To modify a data source, a data source name must be passed to **ConfigDSN**
> in *lpszAttributes*. **ConfigDSN** checks that the data source name is in
> the Odbc.ini file (or registry).
>
> To delete a data source, a data source name must be passed to **ConfigDSN**
> in *lpszAttributes*. **ConfigDSN** checks that the data source name is in
> the Odbc.ini file (or registry). It then calls **SQLRemoveDSNFromIni** in the
> installer DLL to remove the data source.

Verbatim: Note.

> If writing a Unicode version of this routine, it must be called
> **ConfigDSNW**, with LPCWSTR arguments instead of LPCSTR.

Verbatim from the SQLValidDSN page: Comments.

> **SQLValidDSN** checks whether any of the following invalid characters are
> included in the data source name:
>
> [ ] { } ( ) , ; ? \* = ! @ \

Verbatim from the SQLGetConfigMode page: Comments.

> This function is used to determine where the Odbc.ini entry listing DSN
> values is in the system information. If *\*pwConfigMode* is ODBC\_USER\_DSN,
> the DSN is a User DSN and the function reads from the Odbc.ini entry in
> HKEY\_CURRENT\_USER. If it is ODBC\_SYSTEM\_DSN, the DSN is a System DSN and
> the function reads from the Odbc.ini entry in HKEY\_LOCAL\_MACHINE. If it is
> ODBC\_BOTH\_DSN, HKEY\_CURRENT\_USER is tried, and if it fails,
> HKEY\_LOCAL\_MACHINE is used.
>
> By default, **SQLGetConfigMode** returns ODBC\_BOTH\_DSN. When a User DSN or
> a System DSN is created by a call to **SQLConfigDataSource**, the function
> sets the configuration mode to ODBC\_USER\_DSN or ODBC\_SYSTEM\_DSN to
> distinguish user and System DSNs while modifying a DSN. Prior to returning,
> **SQLConfigDataSource** resets the configuration mode to ODBC\_BOTH\_DSN.

Verbatim from the SQLPostInstallerError page: Summary.

> **SQLPostInstallerError** provides a mechanism for a driver or translator
> setup library to report errors for the **ConfigDriver**, **ConfigDSN**, and
> **ConfigTranslator** functions to the installer error queue. Applications do
> not use this API; they use **SQLInstallerError** to retrieve the error.

Verbatim from ADR 0005 §8.

> - `SQLGetConfigMode` at `ConfigDSN` entry: `ODBC_USER_DSN` -> `HKCU`,
>   `ODBC_SYSTEM_DSN` -> `HKLM` (fail cleanly when not elevated),
>   `ODBC_BOTH_DSN` -> user by default.
> - A headless/direct caller may pass `FlexOdbcScope=User|System` in
>   `lpszAttributes`; this keyword is accepted by `ConfigDSN` only.
> - Validate the DSN name before writing (non-empty, not blank-only, no
>   backslash, within the ODBC DSN-length limit).
> - Maintain the `[ODBC Data Sources]` list and the section's `Driver=` value;
>   remove both on delete.
> - Confirm overwrite/remove when a window handle is present.
> - Never write `PWD` or any schema property marked `secret`.

Verbatim from ADR 0005 §9.

> The ODBCINST.INI key follows the driver, not a fixed constant:
> `ConfigDSN` uses `lpszDriver`; a connection uses the `DRIVER` keyword or the
> resolved DSN's `Driver=` value. If that value is a DLL path, match the
> ODBCINST.INI entry whose `Driver` value is that path. Fall back to
> `flex-odbc`. `SetupSchema` and `SetupProvider` are read from HKLM only, never
> from a DSN or HKCU.

Verbatim from ADR 0005 §10.

> - New workspace member (for example `setup/`) built as a `cdylib` producing
>   `flex_odbc_setup.dll`; it depends on the SDK rlib and exports `ConfigDSN`
>   and `ConfigDSNW` only.
> - `scripts/build-sdk.ps1` builds and stages it beside `flex_odbc.dll`;
>   `ODBCINST.INI` `Setup=` points at it.
> - The driver DLL continues to export exactly the 55 ODBC entrypoints.

(The driver now exports 82; the number is the ADR's 2026-12-05 count. The
invariant is that this slice adds no driver export.)

Verbatim from ADR 0005 §11, testability bullets.

> - Setup conformance tests use a test-only `FLEX_ODBC_ODBCINI_ROOT` override so
>   they never touch real DSNs.
> - `scripts/test.ps1` stays hermetic and DM-free; the DM/`odbcad32` smoke is an
>   opt-in tier.

Verbatim from `docs/archive/setup-dialog-plan.md`, phase 2 deliverables.

> - New workspace member `setup/` (cdylib) exporting `ConfigDSN` and
>   `ConfigDSNW`; a setup ABI test loads both.
> - `ConfigDSN` request handling: `ODBC_ADD_DSN`, `ODBC_CONFIG_DSN`,
>   `ODBC_REMOVE_DSN`; doubly-null-terminated attributes; `DSN=` required for
>   configure/remove; null `HWND` means no dialogs.
> - Scope: `SQLGetConfigMode` (`ODBC_USER_DSN`/`ODBC_SYSTEM_DSN`/`ODBC_BOTH_DSN`);
>   `FlexOdbcScope=User|System` fallback for headless/direct calls; user default
>   for `BOTH`.
> - Persistence: `[ODBC Data Sources]`, `Driver=`, schema values; no secrets;
>   overwrite/remove confirmations when `HWND` is present.
> - `scripts/build-sdk.ps1` builds and stages `flex_odbc_setup.dll`.

Verbatim from the same file, phase 2 tests and acceptance.

> Tests: direct `ConfigDSN`/`ConfigDSNW` calls with a null `HWND`, an injected
> `FLEX_ODBC_ODBCINI_ROOT`, a scripted scope, and the stub provider. Assert the
> exact registry layout, overwrite behavior, remove behavior, and the absence of
> `PWD`/secret values.
>
> Acceptance: add/configure/remove work for user and system scope; a null-`HWND`
> call with complete attributes writes without a dialog; a missing DSN fails
> cleanly; no secret is written.

## Slice boundary

In scope: the exports, request handling, attribute parsing, scope, headless
persistence, installer errors, staging, ABI/conformance/unit tests, and docs.

Out of scope: the generic Win32 dialog and any non-null-`HWND` confirmation
(`6-setup-configdsn-dialog`); provider-owned UI; `ConfigDriver`; file DSNs;
save-password; connect-time DSN resolution and `SQLDriverConnect` prompting
(phase 3); the Test button (phase 4). A non-null `HWND` is rejected with
`ODBC_ERROR_REQUEST_FAILED` in this slice (below).

## Frozen crate and API surface

Workspace: add `"setup"` to the root `Cargo.toml` members.

`setup/Cargo.toml`: package `flex-odbc-setup`, `version.workspace = true`,
edition 2024, license Apache-2.0, publish `false`; `[lib] name =
"flex_odbc_setup"`, `crate-type = ["cdylib", "rlib"]`; dependencies `flex-odbc =
{ path = "../sdk" }`, `thiserror.workspace = true`; target-windows
`windows-sys.workspace = true` with the `Win32_Foundation` and
`Win32_System_LibraryLoader` features; dev-dependency `tempfile.workspace =
true`.

Modules and items (all `pub` unless noted):

```rust
// setup/src/attributes.rs
pub const MAX_SETUP_STRING_BYTES: usize = 64 * 1024; // 32 * 1024 wide units
pub const DSN_KEY: &str = "DSN";
pub const SCOPE_KEY: &str = "FlexOdbcScope";
pub const DRIVER_KEY: &str = "DRIVER";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attributes { /* ordered (key, value) pairs */ }

impl Attributes {
    /// Decode and parse an ANSI doubly-null-terminated list.
    pub fn parse_ansi(input: &[u8]) -> Result<Self, AttributeError>;
    /// Decode and parse a UTF-16LE doubly-null-terminated list.
    pub fn parse_wide(input: &[u16]) -> Result<Self, AttributeError>;
    /// First value for `key`, ASCII case-insensitive.
    pub fn get(&self, key: &str) -> Option<&str>;
    pub fn contains(&self, key: &str) -> bool;
    /// Every pair in input order, including duplicates.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)>;
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AttributeError {
    #[error("the attribute list is not doubly null-terminated")] Unterminated,
    #[error("attribute `{entry}` is missing `=`")] MissingEquals { entry: String },
    #[error("attribute `{entry}` has an empty key")] EmptyKey { entry: String },
    #[error("attribute `{entry}` has a blank next to `=`")] SpaceAroundEquals { entry: String },
    #[error("attribute text is not valid UTF-16")] Encoding,
}

// setup/src/scope.rs
pub const CONFIG_MODE_ENV: &str = "FLEX_ODBC_CONFIG_MODE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigMode { Both, User, System }

impl ConfigMode {
    /// `user`/`system`/`both`, trimmed and ASCII case-insensitive.
    pub fn parse_env(value: &str) -> Option<Self>;
    /// ODBC_BOTH_DSN/ODBC_USER_DSN/ODBC_SYSTEM_DSN; unknown or `None` -> Both.
    pub fn from_installer(value: Option<u16>) -> Self;
    /// The scripted env value when recognized, else the installer value.
    pub fn current() -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScopeError {
    #[error("FlexOdbcScope must be User or System, not `{value}`")]
    InvalidFlexOdbcScope { value: String },
}

/// `FlexOdbcScope` is validated when present but used only for `Both`.
pub fn resolve(
    attributes: &Attributes,
    mode: ConfigMode,
) -> Result<flex_odbc::setup::registry::Scope, ScopeError>;

// setup/src/installer.rs
pub const ODBC_ERROR_INVALID_HWND: u32;
pub const ODBC_ERROR_INVALID_KEYWORD_VALUE: u32;
pub const ODBC_ERROR_INVALID_DSN: u32;
pub const ODBC_ERROR_INVALID_NAME: u32;
pub const ODBC_ERROR_INVALID_REQUEST_TYPE: u32;
pub const ODBC_ERROR_USER_CANCELED: u32;
pub const ODBC_ERROR_WRITING_SYSINFO_FAILED: u32;
pub const ODBC_ERROR_REMOVE_DSN_FAILED: u32;
pub const ODBC_ERROR_REQUEST_FAILED: u32;
pub const ODBC_ERROR_DRIVER_SPECIFIC: u32;

/// `SQLGetConfigMode` through `odbccp32.dll`; `None` when unavailable.
pub fn get_config_mode() -> Option<u16>;
/// `SQLPostInstallerError`; a no-op when `odbccp32.dll` is unavailable.
pub fn post_installer_error(code: u32, message: &str);

// setup/src/config_dsn.rs
pub const ODBC_ADD_DSN: u16 = 1;
pub const ODBC_CONFIG_DSN: u16 = 2;
pub const ODBC_REMOVE_DSN: u16 = 3;

/// The headless request path. `hwnd` is `Some` for a non-null handle.
pub fn config_dsn(
    hwnd: Option<isize>,
    request: u16,
    driver: Option<&str>,
    attributes: &Attributes,
) -> Result<(), ConfigDsnError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDsnError { /* private code + message */ }

impl ConfigDsnError {
    pub fn installer_code(&self) -> u32;
    pub fn message(&self) -> &str;
}

// setup/src/ffi.rs
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ConfigDSN(
    hwnd_parent: *mut core::ffi::c_void,
    request: u16,
    driver: *const u8,
    attributes: *const u8,
) -> i32;

#[unsafe(no_mangle)]
pub unsafe extern "system" fn ConfigDSNW(
    hwnd_parent: *mut core::ffi::c_void,
    request: u16,
    driver: *const u16,
    attributes: *const u16,
) -> i32;
```

The installer constants take their values from the MSVC Windows SDK
`odbcinst.h`; do not invent numbers. `ODBC_ADD_DSN`/`ODBC_CONFIG_DSN`/
`ODBC_REMOVE_DSN` are 1/2/3 and `ODBC_BOTH_DSN`/`ODBC_USER_DSN`/
`ODBC_SYSTEM_DSN` are 0/1/2, verified against the installed header.
`SQLGetConfigMode` and `SQLPostInstallerError` are resolved dynamically from
`odbccp32.dll` (`LoadLibraryW` + `GetProcAddress`, cached in a `OnceLock`); do
not add a link-time `odbccp32` or `odbc32` import. A missing DLL or symbol is
treated as "installer unavailable": the mode is `Both`, and posting is a no-op.

### Amendment 2026-12-06 — installer code values and posting fallback

Verified against `Windows Kits\10\Include\10.0.26100.0\um\odbcinst.h`:

| Constant | Value |
|---|---|
| `ODBC_ERROR_INVALID_HWND` | 3 |
| `ODBC_ERROR_INVALID_REQUEST_TYPE` | 5 |
| `ODBC_ERROR_INVALID_NAME` | 7 |
| `ODBC_ERROR_INVALID_KEYWORD_VALUE` | 8 |
| `ODBC_ERROR_INVALID_DSN` | 9 |
| `ODBC_ERROR_REQUEST_FAILED` | 11 |
| `ODBC_ERROR_USER_CANCELED` | 16 |
| `ODBC_ERROR_WRITING_SYSINFO_FAILED` | 19 |
| `ODBC_ERROR_REMOVE_DSN_FAILED` | 20 |
| `ODBC_ERROR_MAX` (`ODBC_ERROR_NOTRANINFO`) | 23 |

`ODBC_ERROR_DRIVER_SPECIFIC` is named by the ConfigDSN reference table but is
**not defined** by the SDK header. This slice defines it as
`ODBC_ERROR_MAX + 1` (24), the first code after the installer-defined range,
with a comment saying so; do not pretend the SDK defines it.

The runtime's `SQLPostInstallerError` accepts the SDK-defined codes (1
through 23; 9, 11, 16, 19, and 20 were verified directly) and rejects the
invented `ODBC_ERROR_DRIVER_SPECIFIC` (24), which the SDK does not define. The
installer error queue holds at most 8 records (`SQLInstallerError` `iError` is
1 through 8, record 1 is the oldest); a post when the queue is full returns
`SQL_ERROR`. `post_installer_error(code, message)` must therefore call
`SQLPostInstallerError` with `code`, and when that returns `SQL_ERROR` (the
undefined 24, or a full queue) call it again with `ODBC_ERROR_GENERAL_ERR` (1)
and the same message, so a diagnostic is retrievable when possible. The
`ConfigDsnError::installer_code()` mapping stays the documented code; only the
posted code falls back. Comments must state this queue and undefined-code
behavior rather than implying every mapped code is accepted unconditionally.
Tests that read the queue must read the newest record (the queue is
append-only) or account for earlier posts in the same process.

## Behavior

### A. Attribute list grammar and decoding

`parse_ansi`/`parse_wide` take the complete list, including the final two
terminators, and require them:

1. Split the input at each NUL (byte or 16-bit unit). The list ends at the
   first empty entry, which is the second NUL of the terminator. Bytes/units
   after the terminating empty entry are ignored.
2. If the input contains no empty entry, `Unterminated`. A lone leading NUL
   (`\0` with no second NUL) is `Unterminated`, not an empty list; the empty
   list is exactly `\0\0` (or `0, 0` wide).
3. For each non-empty entry, split at the first `=`. No `=` is
   `MissingEquals`; an empty key is `EmptyKey`.
4. The key must not start or end with a space or tab, and the value must not
   start with a space or tab followed by non-blank text (the reference:
   "Spaces are not allowed around the equal sign"). Either is
   `SpaceAroundEquals`. A value that is entirely spaces/tabs is the blank value
   (`DSN=   `), which the grammar keeps so the blank-DSN check reports
   `ODBC_ERROR_REQUEST_FAILED`; do not reject it as `SpaceAroundEquals`. Keys,
   values, and the DSN value are otherwise used verbatim; no trimming.
5. `parse_ansi` decodes each side with `flex_odbc::platform::decode_ansi`
   (CP_ACP). `parse_wide` decodes UTF-16LE; an unpaired surrogate is
   `Encoding`.
6. Duplicates are kept in `iter()`. Lookup (`get`, `contains`) and the map
   built for the engine use the first occurrence (ASCII case-insensitive).
   Keys are ASCII case-insensitive; values are case-sensitive.
7. A value may contain `=` (`A=b=c` is key `A`, value `b=c`). An empty value
   is allowed and means "present but blank".

The FFI scanners read at most `MAX_SETUP_STRING_BYTES` bytes (ANSI) or
`MAX_SETUP_STRING_BYTES / 2` units (wide) before giving up on a terminator. A
null attribute pointer is `InvalidAttributes`; an unterminated or over-long
list is `InvalidAttributes`. A null driver pointer is `InvalidDriver`; a driver
scan that finds no NUL within the bound is `InvalidDriver`. Scanning stops at
the terminator; nothing past it is read.

### B. Scope

`ConfigMode::current()`:

1. `FLEX_ODBC_CONFIG_MODE` (test seam, also usable for headless scripts) is
   read and trimmed; `user`, `system`, and `both` (ASCII case-insensitive)
   select the mode. Any other non-empty value falls through to step 2.
2. Otherwise `installer::get_config_mode()`: `ODBC_USER_DSN` -> `User`,
   `ODBC_SYSTEM_DSN` -> `System`, `ODBC_BOTH_DSN`, an unknown value, or
   `None` -> `Both`.

`scope::resolve(attributes, mode)`:

1. If `FlexOdbcScope` is present, it must be `User` or `System` (ASCII
   case-insensitive); anything else, including a blank value, is
   `ScopeError::InvalidFlexOdbcScope`.
2. `User` -> `registry::Scope::User`, `System` -> `System`.
3. `Both` -> the `FlexOdbcScope` value when present, else `User`.
4. An explicit `User`/`System` mode wins; a disagreeing `FlexOdbcScope` is
   validated but ignored.

`FlexOdbcScope` is a control key and is never written to ODBC.INI.

### C. DSN-name validation

Extend the phase-1a helper `flex_odbc::setup::dsn::validate_dsn_name` and
`DsnError` so the SQLValidDSN character set is rejected. Add
`DsnError::InvalidCharacter { character: char }` with a message naming the
character. Reject `[`, `]`, `{`, `}`, `(`, `)`, `,`, `;`, `?`, `*`, `=`, `!`,
and `@`; the existing `Backslash` error covers `\`. Check order stays empty,
blank-only, leading blank, backslash, then the invalid-character set, then the
32-character length limit (a name with both faults reports the first check).
This resolves the 2026-12-06 deferred item "DSN names accept characters
`SQLValidDSN` rejects"; the phase-1a fixture is superseded for this rule.

The SQLValidDSN character set applies only to the DSN name (and, per the
registry grammar, the backslash to keys). Other attribute values are
schema-typed: commas and semicolons in values (for example a `Server=host,port`
value) are not rejected. The ConfigDSN page's "should not contain" sentence is
advisory for values; SQLValidDSN is the normative name rule. Record this
reading in `docs/archive/deferred.md` if a reviewer disputes it; do not silently widen
the name rule to values.

### D. Request path and error precedence

`config_dsn` validates in this order and returns the first error:

1. `request` is `ODBC_ADD_DSN` (1) -> `Mode::Add`, `ODBC_CONFIG_DSN` (2) ->
   `Configure`, `ODBC_REMOVE_DSN` (3) -> `Remove`; any other value (including
   the installer's `ODBC_ADD_SYS_DSN`/`ODBC_CONFIG_SYS_DSN`/
   `ODBC_REMOVE_SYS_DSN` values 4/5/6, which `SQLConfigDataSource` maps to
   1/2/3) is `InvalidRequest` -> `ODBC_ERROR_INVALID_REQUEST_TYPE`.
2. `hwnd` is `None`. A non-null handle is `DialogUnavailable` ->
   `ODBC_ERROR_REQUEST_FAILED`; the dialog lands in
   `6-setup-configdsn-dialog`. `ODBC_ERROR_INVALID_HWND` is not used in this
   slice.
3. `attributes.get(DSN_KEY)` is present and not blank-only (space/tab). Absent
   or blank-only is `MissingDsn` -> `ODBC_ERROR_REQUEST_FAILED` for all three
   requests. A present name (leading blanks included) goes to step 4.
4. `flex_odbc::setup::dsn::validate_dsn_name(name)`; a failure is
   `InvalidDsn` -> `ODBC_ERROR_INVALID_DSN`.
5. `attributes.contains(DRIVER_KEY)` (ASCII case-insensitive) is
   `InvalidAttributes` -> `ODBC_ERROR_INVALID_KEYWORD_VALUE`; ConfigDSN does
   not accept `DRIVER`.
6. `scope::resolve(attributes, ConfigMode::current())`; an invalid
   `FlexOdbcScope` is `InvalidAttributes` -> `ODBC_ERROR_INVALID_KEYWORD_VALUE`.
7. `driver` is present and non-blank after trimming; otherwise `InvalidDriver`
   -> `ODBC_ERROR_INVALID_NAME`.
8. `Remove` stops here: it calls
   `flex_odbc::setup::registry::OdbcIni::from_env().remove_dsn(scope, name)`
   with no schema, provider, or ODBCINST.INI read. `Ok` (whether the DSN
   existed or not) is success; a registry error is `RegistryRemove` ->
   `ODBC_ERROR_REMOVE_DSN_FAILED`. A missing DSN is not an error (removal is
   idempotent; the engine's `Outcome::Removed { existed: false }` is the same
   result).
9. `Add`/`Configure`: `flex_odbc::config::DriverConfig::load_for_driver(Some(
   trimmed_driver))`. `ConfigError::NotFound` and `ConfigError::RegistryOpen`
   are `InvalidDriver` -> `ODBC_ERROR_INVALID_NAME`; every other config error
   is `Config` -> `ODBC_ERROR_DRIVER_SPECIFIC`. `FLEX_ODBC_CONFIG`, when set,
   remains the strict override the rest of the host uses.
10. `SetupEngine::from_config(trimmed_driver, &loaded.config)`.
    `EngineError::EmptyDriver` is `InvalidDriver`; every other error
    (`MissingSchema`, `SchemaNotAbsolute`, `SchemaIo`, `Schema`, `Provider`) is
    `Config` -> `ODBC_ERROR_DRIVER_SPECIFIC`.
11. Build the explicit value map from `attributes.iter()` in input order,
    first occurrence per ASCII case-insensitive key: skip `DSN`,
    `FlexOdbcScope`, and `DRIVER`. Skip `PWD` only when
    `engine.schema().property("PWD")` is `None` (PWD is always secret but an
    undeclared PWD must not become `UnknownProperty`); when the schema declares
    PWD it is passed through and the engine drops it from persistence. Every
    other key must name a declared property; an undeclared key is
    `InvalidAttributes` -> `ODBC_ERROR_INVALID_KEYWORD_VALUE` before `run`.
    This check belongs to `ConfigDSN`: the phase-1d `SetupEngine::prefill`
    contract deliberately drops undeclared explicit keys, so do not change the
    shared engine to make this fail later. The provider therefore sees only
    schema-declared values.
12. `RunOptions::new(mode, scope)`, `dsn = Some(name)`, `explicit` as built,
    `hwnd = None`; `engine.run(&OdbcIni::from_env(), &options, None)`.

Map `run`'s result:

| Result | Outcome | Installer code |
|---|---|---|
| `Outcome::Saved` | `Ok` | none |
| `Outcome::Removed` | `Ok` | none |
| `Outcome::Cancelled` (provider cancel) | `Canceled` | `ODBC_ERROR_USER_CANCELED` |
| `Outcome::InvalidDsn` | `InvalidDsn` | `ODBC_ERROR_INVALID_DSN` |
| `Outcome::DsnNotFound` (configure) | `RequestFailed` | `ODBC_ERROR_REQUEST_FAILED` |
| `Outcome::Invalid { problems }` | `InvalidAttributes` | `ODBC_ERROR_INVALID_KEYWORD_VALUE` |
| `EngineError::Provider` / `ProviderInvalid` | `Provider` | `ODBC_ERROR_DRIVER_SPECIFIC` |
| `EngineError::Registry` (add/configure) | `RegistryWrite` | `ODBC_ERROR_WRITING_SYSINFO_FAILED` |
| any other `EngineError` | `Config` | `ODBC_ERROR_DRIVER_SPECIFIC` |

Error message text is human-readable and not contractual; tests assert
`installer_code()`.

### E. Persistence

The engine owns the layout; the setup surface adds no grammar. An add or
configure writes exactly what `registry::OdbcIni::write_dsn` writes: the
`<scope>\<DSN>` section holds `Driver=<trimmed lpszDriver>` plus every
persisted schema value (defaults completed), and `<scope>\ODBC Data Sources`
maps `<DSN>` to the same driver description. The section is replaced whole, so
stale values never survive. `DSN` and `FlexOdbcScope` never appear as values;
`PWD`, schema `password` properties, and `secret: true` properties never
appear. Remove deletes the section and the `[ODBC Data Sources]` entry. Add
with an existing name and a null `HWND` overwrites without a prompt; configure
preserves registry values not overridden by the attributes.

Scope selection is exactly step 6/`scope::resolve`; the system scope is
`HKLM` in production and the injected `FLEX_ODBC_ODBCINI_ROOT\system` in tests.

### F. FFI boundary

`ConfigDSN` and `ConfigDSNW` are `extern "system"`, `#[unsafe(no_mangle)]`,
and panic-guarded with `catch_unwind`; a panic posts
`ODBC_ERROR_DRIVER_SPECIFIC` with a short message and returns FALSE, and must
never unwind into the installer. They return `1` (TRUE) on `Ok(())` and `0`
(FALSE) otherwise, posting exactly one installer error for the first failure
(`Err` from `config_dsn`, a scan/decode failure, or a panic) through
`post_installer_error`, including the `ODBC_ERROR_GENERAL_ERR` fallback when
the runtime rejects the code (the undefined `ODBC_ERROR_DRIVER_SPECIFIC` or a
full 8-record queue). The `fRequest` value is checked before
any pointer scan, so an unsupported request is
`ODBC_ERROR_INVALID_REQUEST_TYPE` even when the attribute or driver pointer is
malformed. The ANSI scanner and decoder use CP_ACP; the wide scanner and
decoder use UTF-16LE. Every raw pointer read carries a `SAFETY` comment; a null
driver/attribute pointer and an unterminated over-long list are handled without
reading past the bound.

## Required unit tests (`setup/src/**`)

Run `cargo test -q -p flex-odbc-setup -- --test-threads=1`.

1. `attributes::parse_ansi` accepts two pairs and `\0\0`; `get` is
   case-insensitive; `iter` preserves order; duplicates resolve to the first.
2. `parse_ansi` rejects a missing `=`, an empty key, a space/tab before `=`,
   a space/tab before non-blank value text, and a list without a double NUL
   (including a lone leading `\0`); a `=` inside the value is kept; an empty
   value and an all-blank value (`A=   `) are kept; bytes after the double NUL
   are ignored.
3. `parse_wide` parses UTF-16LE with a non-ASCII value, rejects an unpaired
   surrogate, and applies the same grammar and terminator rules.
4. `ConfigMode::parse_env` accepts trimmed `user`/`system`/`both` in any ASCII
   case and rejects other values; `from_installer` maps the three
   `ODBC_*_DSN` values and maps unknown/`None` to `Both`.
5. `scope::resolve`: `Both` plus no `FlexOdbcScope` -> User; `Both` plus
   `User`/`System` -> that scope (case-insensitive); explicit `User`/`System`
   wins over a disagreeing keyword; a blank or unknown keyword is
   `InvalidFlexOdbcScope`.
6. `dsn::validate_dsn_name` accepts a normal name and rejects each of
   `[]{}(),;?*=!@` with `InvalidCharacter`, keeps `\` as `Backslash`, and
   preserves the existing empty/blank/leading-blank/length tests.

## Required conformance tests (`test-harness/tests/setup_config_dsn.rs`)

Add `flex-odbc-setup = { path = "../setup" }` under `[dev-dependencies]` in
`test-harness/Cargo.toml`. The tests call
`flex_odbc_setup::config_dsn::config_dsn` (the safe path the exports use), not
the DLL. Use a unique `FLEX_ODBC_ODBCINI_ROOT` per test with a drop cleanup and
`EnvGuard`s for `FLEX_ODBC_CONFIG` and `FLEX_ODBC_CONFIG_MODE` (restore prior
values). Build the driver configuration in a temp directory:
`implementation.cmd`, `protocol.type=protobuf`, `ipc.mode=pipe`,
`setup.schema=<absolute temp schema path>`, and optionally
`setup.provider="<quoted stub>" --mode <m>`. The schema is the setup-engine
test schema plus a `secret: true` `ApiKey` property. Use
`env!("CARGO_BIN_EXE_flex-odbc-stub-provider")` for the provider. Run with
`--test-threads=1`; no test touches a real DSN.

1. `ansi_add_writes_the_headless_layout`: `DSN=Sales\0Server=db\0PWD=secret\0\0`,
   request 1, driver `"Sample Driver"`, `FLEX_ODBC_CONFIG_MODE=user`; `Ok`;
   the user section holds `Driver=Sample Driver`, `Server=db`, and the
   defaults `Port=1433`, `Encrypt=true`, `Authentication=sql`; the
   `[ODBC Data Sources]` value matches; `PWD` is absent; `DSN` is absent.
2. `wide_add_matches_ansi`: the same request through `Attributes::parse_wide`
   with a UTF-16 value containing a non-ASCII character; the persisted value
   round-trips through `read_dsn_in`.
3. `add_overwrites_an_existing_dsn_with_a_null_hwnd`: pre-populate `Sales`,
   then add it again with a changed `Server`; the old section is replaced and
   the old value is gone.
4. `configure_updates_an_existing_dsn`: add, then request 2 with `Port=1444`;
   `Server` and `Driver` are preserved from the registry and `Port` changes.
5. `configure_missing_dsn_fails`: request 2 for an absent name ->
   `ODBC_ERROR_REQUEST_FAILED`; nothing is written.
6. `remove_deletes_section_and_sources` and
   `remove_missing_dsn_succeeds`: request 3 removes both entries; a second
   remove is still `Ok`.
7. `remove_needs_no_schema`: a driver configuration without `setup.schema`
   still removes an existing DSN (removal does not load the schema).
8. `missing_or_blank_dsn_fails_for_every_request`: absent `DSN`, `DSN=`, and
   `DSN=   ` -> `ODBC_ERROR_REQUEST_FAILED` for requests 1, 2, and 3; nothing
   is written.
9. `invalid_dsn_name_is_rejected`: `DSN=Sales;Prod` and a 33-character name ->
   `ODBC_ERROR_INVALID_DSN`; nothing is written.
10. `unsupported_request_values_fail`: 0, 4, 5, 6, and 99 ->
    `ODBC_ERROR_INVALID_REQUEST_TYPE`; nothing is written.
11. `non_null_hwnd_fails_without_a_dialog`: `Some(1)` -> 
    `ODBC_ERROR_REQUEST_FAILED`; nothing is written.
12. `flex_odbc_scope_selects_system`: `FLEX_ODBC_CONFIG_MODE=both` plus
    `FlexOdbcScope=System` writes the system section and leaves user empty.
13. `explicit_config_mode_wins`: `FLEX_ODBC_CONFIG_MODE=user` plus
    `FlexOdbcScope=System` writes user; `FLEX_ODBC_CONFIG_MODE=system` writes
    system.
14. `invalid_flex_odbc_scope_fails`: `FlexOdbcScope=Machine` ->
    `ODBC_ERROR_INVALID_KEYWORD_VALUE`; nothing is written.
15. `unknown_attribute_and_driver_key_fail`: `Bogus=x` and
    `DRIVER=flex-odbc` each ->
    `ODBC_ERROR_INVALID_KEYWORD_VALUE`; nothing is written.
16. `secrets_are_never_persisted`: `PWD` and `ApiKey` (declared secret) are
    absent from the section; a schema without a declared `PWD` accepts an
    explicit `PWD` attribute without `UnknownProperty` and still omits it.
17. `provider_ok_cancel_retry_and_rename`: with `--mode ok`, an add round-trips
    through the provider and writes the registry; `--mode cancel` ->
    `ODBC_ERROR_USER_CANCELED` and no write; `--mode invalid-first` recovers on
    the retry and writes no `__invalid` key; `--mode rename` saves the
    returned `Sales-new` name on add and ignores the returned name on
    configure.
18. `malformed_list_is_an_invalid_keyword_value`: a `DSN=Sales\0Server\0\0`
    list -> `ODBC_ERROR_INVALID_KEYWORD_VALUE`; nothing is written.

## Required ABI test (`sdk/abi-tests/tests/setup_exports.rs`)

Load `flex_odbc_setup.dll`, not the driver DLL. `FLEX_ODBC_SETUP_DLL`
overrides; otherwise search `target/{release,debug}/flex_odbc_setup.dll` and
choose the most recently modified, printing the winner like the driver
`dll_path()`. Add `flex-odbc-setup` to `sdk/abi-tests` `[dev-dependencies]`
for the error constants.

1. `loads_config_dsn_and_config_dsnw`: resolve both symbols with their
   `extern "system"` signatures (BOOL `i32`; `HWND` pointer; `WORD`; the
   `LPCSTR`/`LPCWSTR` pointers).
2. `invalid_request_posts_an_installer_error`: call `ConfigDSN` with a null
   `HWND`, request 99, a NUL-terminated driver, and an empty doubly-null list;
   assert `0`; load `odbccp32.dll` and call `SQLInstallerError` with record 1;
   assert `SQL_SUCCESS` and `ODBC_ERROR_INVALID_REQUEST_TYPE` (the crate
   constant, 5).
3. `high_code_falls_back_to_general`: call `ConfigDSN` with a null `HWND`,
   request 1, a NUL-terminated driver, and `DSN=Sales;Prod\0\0` (an invalid
   name); assert `0`; `SQLInstallerError` record 1 is `SQL_SUCCESS` with a
   non-empty message and a code of either `ODBC_ERROR_INVALID_DSN` (9, on a
   runtime that accepts it) or `ODBC_ERROR_GENERAL_ERR` (1, the fallback).

## Build and gate wiring

- `scripts/build-sdk.ps1`: after the driver and sample builds, run
  `cargo build --release -p flex-odbc-setup`; locate
  `target\release\flex_odbc_setup.dll` (same fallback search as the driver);
  fail if absent; copy it beside the resolved `flex_odbc.dll` when the driver
  came from a different build-script output directory. Print `Built <path>`.
- `scripts/test.ps1`: build `-p flex-odbc-setup` in release next to the driver
  before `cargo test --workspace`, and after the driver export check run
  `dumpbin /nologo /exports` on `flex_odbc_setup.dll`, failing unless
  `ConfigDSN` and `ConfigDSNW` are present. Do not add the setup DLL to the
  driver's expected-export list.
- The D3 gate remains `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, and `.\scripts\test.ps1`.

## Out of scope

- The generic Win32 dialog, overwrite/remove confirmations, masked secrets,
  and any non-null-`HWND` success path (`6-setup-configdsn-dialog`).
- Provider-owned UI and the Test button; `flags.test` stays false.
- `ConfigDriver`, file DSNs (`FILEDSN`/`SAVEFILE`), save-password.
- `SQLConnect`/`SQLDriverConnect` DSN resolution, `OutConnectionString`, and
  prompting diagnostics (phase 3).
- Any change to the driver's export table, the wire protocol, the mock, the
  samples, a capture, or a baseline.

## Docs

After implementation, update `DEVELOPMENT.md`: the repository tree gains
`setup/` (the `ConfigDSN`/`ConfigDSNW` surface and its modules), the build
notes gain the setup DLL command, the test-tier table gains
`setup_config_dsn.rs` and the ABI setup test, and the unit-test counts gain the
setup crate's per-file counts. Update `BUILD.md` with
`cargo build --release -p flex-odbc-setup` and the staged DLL beside
`flex_odbc.dll`. Record in `docs/archive/deferred.md`: the SQLValidDSN character item
is resolved by this slice; the non-null-`HWND` dialog remains
`6-setup-configdsn-dialog`; and the `.claude/rules` staleness item remains.
Never hand-edit a baseline.
