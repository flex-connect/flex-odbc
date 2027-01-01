# Setup engine: ODBC.INI registry and ODBCINST.INI driver keys (Phase 6, ADR 0005 phase 1b)

Task: `6-setup-odbcini-config`. Branch: `feat/setup-odbcini-config`.

Scope: `sdk/src/setup/registry.rs` (new), `sdk/src/config.rs`, and the
`platform::registry` helpers they need. Unit tests only. No UI, provider,
engine mode matrix, `ConfigDSN` export, sidecar, FFI, proto, sample, capture, or
baseline change.

Normative sources, in order: ADR 0005 (`docs/adr/0005-dsn-setup-dialog.md`
§§8–9), `docs/archive/setup-dialog-plan.md` phase 1, and this spec. Where this spec
fixes a detail the ADR leaves open, this spec is the frozen fixture for the
slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlwritedsntoini-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlremovedsnfromini-function?view=sql-server-ver17

The registry layout is host-internal per ADR 0005 §8. The reference fixes the
DSN name rules and the ODBC.INI bookkeeping; it does not prescribe our
injectable root.

## Reference digest

Verbatim from the ConfigDSN page above. Do not paraphrase.

> As in **SQLBrowseConnect** and **SQLDriverConnect**, the keywords and their
> values should not contain the **[]{}(),;?\*=!@** characters, and the value of
> the **DSN** keyword cannot consist only of blanks. Because of the registry
> grammar, keywords and data source names cannot contain the backslash (\)
> character.

> **ConfigDSN** should call **SQLValidDSN** to check the length of the data
> source name and to verify that no invalid characters are included in the
> name. If the data source name is longer than SQL\_MAX\_DSN\_LENGTH or
> includes invalid characters, **SQLValidDSN** returns an error and
> **ConfigDSN** returns an error.

Verbatim from the SQLWriteDSNToIni page above. Do not paraphrase.

> **SQLWriteDSNToIni** adds a data source to the system information. If the
> data source name already exists, **SQLWriteDSNToIni** performs the following
> actions:
>
> - Calls **SQLRemoveDSNFromIni** to delete the existing data source from the
>   system information.
> - Adds a new entry in the **[ODBC Data Sources]** section with the data
>   source name and the driver description.
> - Adds a data source specification section for the data source.
> - Adds the **Driver** entry to the data source specification section.

## Design

### A. Injectable root (`FLEX_ODBC_ODBCINI_ROOT`)

`setup::registry` is Windows-only: declare it as
`#[cfg(windows)] pub mod registry;` in `sdk/src/setup/mod.rs` and update that
module's doc comment (it currently says the module never touches the registry).

Production locations (64-bit registry view, via `platform::registry`):

- user scope: `HKCU\SOFTWARE\ODBC\ODBC.INI`
- system scope: `HKLM\SOFTWARE\ODBC\ODBC.INI`

When the process environment variable `FLEX_ODBC_ODBCINI_ROOT` is set and
non-empty, its value is a registry key path relative to `HKCU`, and both scopes
are mapped beneath it:

- user scope: `HKCU\<root>\user`
- system scope: `HKCU\<root>\system`

Trim surrounding backslashes from the value; a value that trims to empty counts
as unset. This keeps unit tests non-elevated and unable to touch a real DSN,
while still exercising the real registry code and distinguishing the scopes.
The override is test-only, like `FLEX_ODBC_CONFIG`; production never sets it.

`OdbcIni::from_env()` is the only public constructor. It reads the variable
once per call and returns the two locations.

### B. `sdk/src/setup/registry.rs`

```rust
pub const ODBCINI_ROOT_ENV: &str = "FLEX_ODBC_ODBCINI_ROOT";
pub const DATA_SOURCES: &str = "ODBC Data Sources";
pub const DRIVER_VALUE: &str = "Driver";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope { User, System }

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DsnEntry { /* ordered name -> value map */ }

impl DsnEntry {
    pub fn get(&self, name: &str) -> Option<&str>; // ASCII case-insensitive
    pub fn driver(&self) -> Option<&str>;          // get("Driver")
    pub fn values(&self) -> impl Iterator<Item = (&str, &str)>;
}

pub struct OdbcIni { /* user + system locations */ }

impl OdbcIni {
    pub fn from_env() -> Self;
    pub fn data_sources(&self, scope: Scope)
        -> Result<BTreeMap<String, String>, RegistryError>;
    pub fn read_dsn_in(&self, scope: Scope, name: &str)
        -> Result<Option<DsnEntry>, RegistryError>;
    pub fn read_dsn(&self, name: &str)
        -> Result<Option<DsnEntry>, RegistryError>; // user, then system
    pub fn write_dsn(&self, scope: Scope, name: &str, driver: &str,
                     values: &BTreeMap<String, String>)
        -> Result<(), RegistryError>;
    pub fn remove_dsn(&self, scope: Scope, name: &str)
        -> Result<bool, RegistryError>; // true when a section existed
}
```

`RegistryError` (thiserror) names the failing key and, for values, the value
name: `Open { key, code }`, `Read { key, value, code }`,
`Type { key, value, kind }`, `Write { key, value, code }`,
`DeleteKey { key, code }`, `DeleteValue { key, value, code }`,
`Enum { key, code }`, `InvalidName(#[from] setup::dsn::DsnError)`, and
`EmptyDriver`. A missing key or value is never an error where the operation is
a read or a delete; it means absent / already gone.

Behavior:

- `data_sources` reads the values of `<scope>\ODBC Data Sources`; a missing key
  yields an empty map. Value names are data source names, values are driver
  descriptions. Preserve the registry's stored order only if the platform
  helper returns it; a `BTreeMap` is the published shape.
- `read_dsn_in` reads `<scope>\<name>` and enumerates its string values. A
  missing section is `Ok(None)`. `Driver` stays in the map (access it through
  `driver()`).
- `read_dsn` tries `User` then `System` and returns the first existing entry
  (ADR 0005 §6 `BOTH` order). It does not merge the two.
- `write_dsn` validates `name` with `setup::dsn::validate_dsn_name`, requires a
  non-empty trimmed `driver` (`EmptyDriver`), and behaves like
  `SQLWriteDSNToIni` (digest above): delete an existing `<scope>\<name>` tree,
  then create the section, write `Driver=driver`, and write every `values`
  entry. A `Driver` key inside `values` is overwritten by the `driver`
  argument. Finally create/update `<scope>\ODBC Data Sources` and set value
  `name` to `driver`; other entries in that section are preserved. Name
  validation happens before any write.
- `remove_dsn` validates `name`, deletes value `name` from
  `<scope>\ODBC Data Sources` (idempotent), deletes the `<scope>\<name>` tree,
  and returns whether the section existed. Removing a missing DSN is
  `Ok(false)` and touches nothing else.
- Secret filtering is the caller's job (engine phase 1d): this module writes
  exactly the values it is given, aside from the `Driver` rule above.
- No value is written with an empty name; an empty DSN name is rejected by
  `validate_dsn_name`.

### C. `sdk/src/platform.rs` registry helpers

Win32 FFI stays in `platform::registry`. Add production-capable helpers and
keep every unsafe call there with a `SAFETY` comment:

- Promote `create`, `write_string`, and `delete` from `#[cfg(test)]` to
  production (their current behavior is unchanged: `create` makes
  intermediates and returns a read/write 64-bit-view key; `delete` removes a
  tree and is idempotent).
- `enum_subkeys(key: &Key) -> Result<Vec<String>, WIN32_ERROR>`
  (`RegEnumKeyExW`).
- `enum_value_names(key: &Key) -> Result<Vec<String>, WIN32_ERROR>`
  (`RegEnumValueW`; skip values whose type is not `REG_SZ`/`REG_EXPAND_SZ` only
  if the read helper reports the type — do not silently truncate names).
- `delete_value(root: Root, path: &str, name: &str) -> Result<(), WIN32_ERROR>`
  opens the key read/write and deletes one value; a missing key or value is
  success.
- Keep the existing non-Windows stubs compiling; the setup registry module
  itself is `#[cfg(windows)]`.

### D. `sdk/src/config.rs` per-driver ODBCINST.INI keys

Constants:

```rust
pub const REGISTRY_SETUP_SCHEMA: &str = "SetupSchema";
pub const REGISTRY_SETUP_PROVIDER: &str = "SetupProvider";
pub const PROPERTY_SETUP_SCHEMA: &str = "setup.schema";
pub const PROPERTY_SETUP_PROVIDER: &str = "setup.provider";
```

`DriverConfig` gains two optional, raw fields (the provider/engine phase
validates absoluteness and parses the command line):

```rust
pub setup_schema: Option<PathBuf>,
pub setup_provider: Option<String>,
```

Driver identifier selection (ADR 0005 §9):

```rust
/// Explicit lpszDriver or `DRIVER=` wins over a resolved DSN's `Driver=`.
pub fn select_driver_identifier<'a>(
    explicit: Option<&'a str>,
    dsn_driver: Option<&'a str>,
) -> Option<&'a str>;
```

Trim each; empty/blank counts as absent; return the first present value.
Implementation detail for later phases: the returned identifier is passed to
`load_for_driver`.

Driver-key resolution. The ODBCINST.INI base is
`HKLM\SOFTWARE\ODBC\ODBCINST.INI` in production (64-bit view, `HKLM` only).
Given an identifier, resolve the subkey:

1. Trim the identifier; empty/absent means step 4.
2. If `base\<identifier>` exists as a subkey (registry lookup is
   case-insensitive), use that name. This covers a driver description or a DLL
   path that is itself registered as a key name.
3. Otherwise, if the identifier contains `\` or `/` or ends with `.dll`
   (ASCII case-insensitive), enumerate the base's subkeys. Read each subkey's
   `Driver` value and compare it with the identifier after replacing `/` with
   `\` and trimming, ASCII case-insensitively. On a match use that subkey
   name. Try subkeys in case-insensitive name order so the result is
   deterministic. A missing or non-string `Driver` value is skipped; a read
   error is `ConfigError::RegistryRead`/`RegistryType` naming the entry.
4. Fall back to `DRIVER_NAME` (`flex-odbc`).

A missing base key resolves to the fallback; an open/enumeration error other
than "not found" is the existing `ConfigError::RegistryOpen` (or a new variant
if enumeration needs one). Resolution failure must not turn a working
`driver.properties` install into an error, except for a genuine registry I/O
error.

Loading:

- `DriverConfig::load()` keeps today's behavior and delegates to
  `load_for_driver(None)`.
- `pub fn load_for_driver(identifier: Option<&str>) -> Result<LoadedConfig, ConfigError>`
  resolves the key and reads that key's `SidecarCommand`, `ProtocolType`,
  `IpcMode`, `SetupSchema`, and `SetupProvider`. Precedence is unchanged:
  `FLEX_ODBC_CONFIG`, then the resolved registry key, then the property files;
  registry wins per value; an empty value is absent.
- `DriverConfig::parse` (property text only) fills `setup_schema` from
  `setup.schema` and `setup_provider` from `setup.provider`.
- `setup.schema`/`setup.provider` are optional; a registry value wins over the
  file value. `SetupSchema`/`SetupProvider` are read from the resolved HKLM
  driver key only, never from HKCU, a DSN, or `FLEX_ODBC_CONFIG` (the last is a
  file, so `setup.schema` there is the file fallback).
- Setup-only values do not satisfy the connection configuration:
  `has_any_value` still considers only `SidecarCommand`, `ProtocolType`, and
  `IpcMode`. A key containing only setup values falls through to the property
  file / `NotFound` exactly as an empty key does.

Update the module docs and the `RegistryLocation` doc: production passes
`HKLM` and the resolved ODBCINST.INI subkey; tests inject `HKCU` and a throwaway
base.

## Required unit tests

Registry (`#[cfg(windows)]`, `--test-threads=1`, a unique
`FLEX_ODBC_ODBCINI_ROOT` per test with an `EnvGuard` and a drop-based tree
delete):

1. default roots are HKCU/HKLM `SOFTWARE\ODBC\ODBC.INI`.
2. override maps user/system under `HKCU\<root>\user` and `...\system`.
3. `write_dsn` creates the section, `Driver=`, and the values.
4. `write_dsn` adds the `[ODBC Data Sources]` name -> description entry.
5. `write_dsn` replaces an existing section (a stale value is gone).
6. `write_dsn` overwrites the `[ODBC Data Sources]` description and preserves
   other entries.
7. `read_dsn` returns values case-insensitively.
8. `read_dsn` prefers the user scope; `read_dsn_in(System)` sees only system.
9. a missing DSN is `Ok(None)`.
10. `remove_dsn` deletes the section and the Data Sources value and returns
    true; other DSNs survive.
11. `remove_dsn` on a missing DSN is `Ok(false)` and idempotent.
12. `write_dsn` rejects empty, blank-only, leading-blank, backslash, and
    over-length names with `InvalidName`, writing nothing.
13. `write_dsn` rejects an empty driver with `EmptyDriver`, writing nothing.
14. `data_sources` on a missing section is empty; it lists written DSNs.

Config (Windows test key under `HKCU\SOFTWARE\FlexOdbcTests\<unique>`; adapt
the existing `TestKey` to create subkeys under an ODBCINST.INI-style base):

15. `select_driver_identifier` prefers the explicit value, falls to the DSN
    value, and treats blank as absent.
16. a driver key resolves by exact description name.
17. a driver key resolves by registered `Driver=` DLL path, case-insensitively
    and with `/` == `\`.
18. an unknown identifier, a missing base, and `None` fall back to
    `flex-odbc`.
19. a non-string `Driver` value during path matching is skipped.
20. `load_for_driver` reads sidecar and setup values from the resolved key.
21. `SetupSchema`/`SetupProvider` come from the registry and win over
    `setup.schema`/`setup.provider`.
22. `setup.schema`/`setup.provider` load from the property file when the
    registry omits them; absent means `None`.
23. a key with only setup values does not satisfy the connection config.
24. the existing config tests still pass after the `RegistryLocation`
    refactor.

Every test that mutates process environment uses `--test-threads=1` and an
`EnvGuard`; every test key is deleted on drop.

## Out of scope

- Merging ODBC.INI values into a connection string (phase 3).
- Filtering schema secrets (engine phase 1d).
- `SQLGetConfigMode`, `FlexOdbcScope`, `ConfigDSN`, overwrite confirmations
  (phase 2).
- Provider discovery/spawn, job objects (phase 1c).
- Any FFI, proto, mock, sample, capture, or baseline change.

## Docs

After implementation, update `DEVELOPMENT.md` (configuration discovery now
reads the resolved ODBCINST.INI key and the optional setup values; the
`ODBC.INI` registry layer and `FLEX_ODBC_ODBCINI_ROOT`; the unit-test count).
Record any deferral in `docs/archive/deferred.md`; do not hand-edit baselines.
