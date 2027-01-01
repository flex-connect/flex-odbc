# Setup engine: the `Default` data source (Phase 6, ADR 0005 phase 1b follow-up)

Task: `6-setup-dsn-ini-overrides`. Branch: `feat/setup-dsn-ini-overrides`.

Scope: `sdk/src/setup/registry.rs` only — the `SQLWriteDSNToIni` special case
for a data source named `Default`, plus unit tests and the docs/deferral
updates. The DSN-level `ODBC.INI` override precedence this task also names is
already implemented at connect (`docs/test-specs/phase-6/connect-dsn-resolution.md`)
and in the engine prefill (`6-setup-engine-core`); this slice adds no behavior
there and only records the deferred item resolved. No capture, no baseline, no
`REQUIRED_SCENARIOS`, no replay change, no proto/FFI/sample change.

Normative sources, in order: the Microsoft ODBC reference (digest below), ADR
0005 (`docs/adr/0005-dsn-setup-dialog.md` §8), and this spec. Where this spec
freezes a detail the reference leaves open, this spec is the frozen fixture for
the slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlwritedsntoini-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/install/default-subkey?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17

## Reference digest

Verbatim from the SQLWriteDSNToIni page above. Do not paraphrase.

> **SQLWriteDSNToIni** adds a data source to the system information.

> *lpszDSN* [Input] Name of the data source to add.
>
> *lpszDriver* [Input] Driver description (usually the name of the associated
> DBMS) presented to users instead of the physical driver name.

> The function returns TRUE if it is successful, FALSE if it fails.

> **SQLWriteDSNToIni** adds the data source to the [ODBC Data Sources] section
> of the system information. It then creates a specification section for the
> data source and adds a single keyword (**Driver**) with the name of the driver
> DLL as its value. If the data source specification section already exists,
> **SQLWriteDSNToIni** removes the old section before creating the new one.
>
> The caller of this function must add any driver-specific keywords and values
> to the data source specification section of the system information.
>
> If the name of the data source is Default, **SQLWriteDSNToIni** also creates
> the default driver specification section in the system information.
>
> This function should be called only from a setup DLL.

The error table (`ODBC_ERROR_GENERAL_ERR`, `ODBC_ERROR_INVALID_DSN`,
`ODBC_ERROR_INVALID_NAME`, `ODBC_ERROR_REQUEST_FAILED`, `ODBC_ERROR_OUT_OF_MEM`)
names installer errors, not SQLSTATEs; the host's `RegistryError` mapping is
unchanged and is not re-derived here.

Verbatim from the Default Subkey page above. Do not paraphrase.

> The registry may specify a default data source with the Default subkey. This
> subkey is a special case of a data source specification subkey and has the
> same values as any other data source specification subkey. The only
> difference is that it is not listed as a value under the ODBC Data Sources
> subkey.

Verbatim from the SQLDriverConnect Driver Guidelines. Do not paraphrase.

> 1. If the connection string contains the **DSN** keyword, the driver
>    retrieves the information for the specified data source.
> 2. If the connection string does not contain the **DSN** keyword, the
>    specified data source is not found, or the **DSN** keyword is set to
>    "DEFAULT", the driver retrieves the information for the Default data
>    source.

Verbatim from the ConfigDSN page above. Do not paraphrase.

> **ConfigDSN** should call **SQLValidDSN** to check the length of the data
> source name and to verify that no invalid characters are included in the
> name.

## Reading the two pages together

`SQLWriteDSNToIni` says the `Default` data source "also creates the default
driver specification section". The Default Subkey page identifies that section:
the `Default` subkey is a data source specification subkey with the same values
as any other, whose only difference is that it is not listed under
`ODBC Data Sources`. The host therefore keeps today's section write and drops
the `[ODBC Data Sources]` entry for `Default`; no second section and no
`ODBCINST.INI` write are implied. A stale `[ODBC Data Sources]` value named
`Default` is removed, because `SQLWriteDSNToIni` removes the old data source
before recreating it.

Name matching is ASCII case-insensitive. The reference spells the name
`Default`; the Driver Manager rewrites the keyword value to `DEFAULT`, and
registry key/value names are case-insensitive, so `Default`, `DEFAULT`, and
`default` all name the same section.

The driver-side `DSN=DEFAULT` lookup (Driver Guidelines step 2) is already the
ordinary `OdbcIni::resolve` path: the resolver reads the `Default` section like
any registered DSN. This slice pins that with a unit test. An absent or
unregistered `DSN` still gets no driver-side fallback to `Default`: that
fallback is the Driver Manager's (connect-dsn-resolution §C.4), unchanged.

## Behavior (frozen)

`OdbcIni::write_dsn` keeps its signature and its validation (DSN name, non-empty
driver). For a name that is ASCII case-insensitive `Default`:

1. Replace `<scope>\Default` exactly as today: delete the old tree, create the
   section, write `Driver=<driver>`, then write every `values` entry (a
   `Driver` key in `values` stays overridden by the argument).
2. Do not create or update the `[ODBC Data Sources]` value named `Default`.
   Delete any existing value named `Default` there (idempotent; a missing key
   or value is success). If `<scope>\ODBC Data Sources` does not exist, leave
   it absent — do not create it for a `Default` write.
3. Preserve every other `[ODBC Data Sources]` value.

For every other name, `write_dsn` is unchanged.

`read_dsn_in`, `read_dsn`, `data_sources`, `resolve`, and `remove_dsn` are
unchanged. `remove_dsn` already deletes the section and the list value
idempotently, so removing `Default` needs no special case.

Both scopes (`Scope::User`, `Scope::System`) follow the same rule.

No public API changes. A private helper may decide the case-insensitive match;
do not add a new exported constant or method for it.

## Required unit tests

All tests are `#[cfg(test)]` in `sdk/src/setup/registry.rs`, using the existing
`fixture()`, `values()`, and `TestRoot` helpers. Run
`cargo test -q -p flex-odbc --lib -- --test-threads=1`.

1. `write_default_dsn_creates_the_section_and_driver` — after
   `write_dsn(User, "Default", "Sample Driver", {"Server": "localhost"})`,
   `read_dsn_in(User, "Default")` is present with `driver() == Some("Sample
   Driver")` and the value.
2. `write_default_dsn_is_not_listed_in_data_sources` — `data_sources(User)` is
   empty, and the `ODBC Data Sources` key does not exist (`registry::open`
   returns `None`).
3. `write_default_dsn_matches_case_insensitively` — `Default`, `DEFAULT`, and
   `default` each write the section and leave `data_sources` empty; the section
   is readable under any case.
4. `write_default_dsn_removes_a_stale_data_sources_entry` — seed
   `[ODBC Data Sources]\Default` directly with `registry::write_string`, write
   the Default DSN, and assert the value is gone.
5. `write_default_dsn_preserves_other_data_sources` — a seeded `Sales` entry
   survives a `Default` write.
6. `write_default_dsn_replaces_stale_values` — a second `Default` write drops
   values absent from the new map.
7. `write_non_default_dsn_still_registers_in_data_sources` — a `Sales` write
   still adds its `[ODBC Data Sources]` entry (regression guard for the
   special case).
8. `resolve_reads_the_default_dsn_section` — after a `Default` write, both
   `resolve("DSN=Default;")` and `resolve("DSN=DEFAULT;")` return a completed
   string carrying `DRIVER=<driver>` and the stored values, in the same
   canonical form as any DSN.
9. `remove_default_dsn_deletes_the_section` — `remove_dsn(User, "Default")`
   returns `true`, the section is gone, and a second call returns `false`.

Tests 1, 3, 4, 5, and 7 are the frozen expectations for this slice; 2, 6, 8,
and 9 pin behavior the reference already fixes.

## Docs and deferrals

- `DEVELOPMENT.md`: the setup-registry paragraph names the `Default` special
  case (section written, no `[ODBC Data Sources]` entry) and the unit-test count
  is refreshed.
- `docs/archive/deferred.md`: mark the 2026-12-06 `SQLWriteDSNToIni` `Default` item
  resolved by this task, and the 2026-12-04 DSN-level `ODBC.INI` override item
  resolved by `6-setup-dsn-resolution` (connect-time resolution), naming the
  landed implementation and spec.
- Do not hand-edit `test-data/expected/*`, `function-baselines.json`, or
  `query-baselines.json`; this slice changes none of them.

## Out of scope

- A driver-side fallback to the `Default` data source when `DSN` is absent,
  unregistered, or blank (Driver Manager owns it; connect-dsn-resolution §C.4).
- `SQLDataSources`/`SQLDrivers` filtering (Driver Manager entrypoints).
- Exporting `SQLWriteDSNToIni` or any installer API; file DSNs.
- Any change to the connect-time resolver, the engine prefill, `proto/`, the
  mock, samples, or the wire.
