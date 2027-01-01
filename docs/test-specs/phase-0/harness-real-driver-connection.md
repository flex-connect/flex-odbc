# Harness real-driver connections and per-user DSN (Phase 0)

This spec covers task `harness-real-driver-connection`: configurable connection
strings for every harness tier (CLI flags and environment variables), a public
per-user DSN fixture, credential keys riding the connection string verbatim,
and the mock-vs-real-driver lifecycle gate in `run_ok_path`. It is harness
tooling, not an ODBC entrypoint. There is no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, and no baseline edit.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, or
`docs/archive/deferred.md` changes.

## Normative sources

- The task's settled contract: the architect owns the connection-string
  configuration, per-user DSN fixture, auth-input, mock-vs-real-driver gating,
  and public test API decisions reproduced below.
- `docs/test-specs/phase-0/harness-one-run.md` and
  `docs/test-specs/phase-0/harness-unsupported.md`: the existing CLI, tier,
  `--case`/`--scenario`, and `SUMMARY` semantics this task extends.
- `test-harness/README.md`: the current harness contract.
- Host DSN-name rules: `sdk/src/setup_engine/dsn.rs` (`validate_dsn_name`,
  `MAX_DSN_LENGTH = 32`). Host connection-string grammar:
  `sdk/src/setup_engine/dsn.rs` (`ConnectionString`, re-exported from
  `sdk/src/connstr.rs`). The tests use the public host types to inspect
  connection strings.
- No Microsoft ODBC reference page applies: this task changes no ODBC
  entrypoint, return code, or SQLSTATE. The Reference digest is therefore not
  applicable (the reference decides ODBC behavior; this is CLI/harness
  behavior). The host-owned lifecycle SQLSTATEs named below (`08002`, `HY010`,
  `08003`, `08001`, `IM002`) are existing, unchanged behavior from the ODBC
  behavior rule.

## Connection-string configuration

### Flags

| Flag | Meaning |
| --- | --- |
| `--connection-string <string>` | Base connection string for every tier (lifecycle, replay, queries, parameters). Overrides the per-tier defaults. |
| `--lifecycle-connection-string <string>` | Per-tier override for the lifecycle (step 0). |
| `--replay-connection-string <string>` | Per-tier override for the function-baseline replay tier. |
| `--queries-connection-string <string>` | Per-tier override for the query tier. |
| `--parameters-connection-string <string>` | Per-tier override for the parameter tier. |
| `--dsn-key KEY=VALUE` | Repeatable. Adds or replaces a key in the base connection string. |
| `--user-dsn <name>` | Build and use a per-user DSN named `<name>` seeded from the base connection string. |

`--lifecycle-connection-string` is valid for every non-DM run: the lifecycle is
step 0 of every run. The other three tier connection-string flags require a
tier-bearing run (see Validation).

### `--dsn-key KEY=VALUE`

- Split at the first `=`: the text before it is the key, the text after it is
  the value (it may be empty or contain further `=` characters). The key is
  matched and replaced ASCII case-insensitively; the value is case-sensitive.
- Applied in argument order: a later duplicate key wins over an earlier one and
  over the base string's matching key. Keys absent from the base are appended.
- If no base connection string is supplied, the pairs alone form the base.
- Applied to the base only, before `--user-dsn` seeding. It never modifies a
  tier-specific override (`--lifecycle-connection-string`,
  `--replay-connection-string`, `--queries-connection-string`, or
  `--parameters-connection-string`), and never modifies an env-selected tier
  value that was not derived from the base.
- A pair without `=`, or with an empty key, is a usage error naming
  `--dsn-key` and the `KEY=VALUE` form. The error never echoes the value (or
  the whole malformed argument).

### Environment variables and precedence

Each variable's empty value counts as unset.

| Variable | Field |
| --- | --- |
| `FLEX_ODBC_HARNESS_CONNECTION_STRING` | base |
| `FLEX_ODBC_HARNESS_LIFECYCLE_CONNECTION_STRING` | lifecycle |
| `FLEX_ODBC_HARNESS_REPLAY_CONNECTION_STRING` | replay |
| `FLEX_ODBC_HARNESS_QUERIES_CONNECTION_STRING` | queries |
| `FLEX_ODBC_HARNESS_PARAMETERS_CONNECTION_STRING` | parameters |

Per-tier precedence, highest first:

1. tier-specific CLI flag,
2. tier-specific environment variable,
3. base CLI `--connection-string`,
4. base environment variable,
5. tier default.

Defaults are unchanged:

| Tier | Default |
| --- | --- |
| lifecycle | `DSN=mock;UID=user;PWD=secret;` |
| replay | `DSN=replay;` |
| queries | `DSN=queries;` |
| parameters | `DSN=parameters;` |

The base connection string and a tier-specific override are passed verbatim to
the tier's `SQLDriverConnect`. Credential keys ride verbatim.

### `--user-dsn <name>`

- Validate `<name>` with the host's DSN-name rules (`validate_dsn_name`:
  non-empty; not all blanks; no leading blank; at most 32 characters; no
  backslash; no `[ ] { } ( ) , ; ? * = ! @`) before any server starts. An
  invalid name is a usage error naming `--user-dsn`.
- Build a per-user DSN named `<name>` under the isolated HKCU root selected by
  `FLEX_ODBC_ODBCINI_ROOT` (see the fixture below), seeded from the base
  connection string after `--dsn-key` has been applied:
  - `DSN` and `DRIVER` keys are excluded from the stored values;
  - `Driver` is the base's `DRIVER` value when present and non-empty, else
    `flex-odbc`;
  - every other base key becomes a stored value.
- Then use `DSN=<name>;` as the base connection string for every tier. A
  tier-specific override still wins over `--user-dsn`.
- With no base connection string and no `--dsn-key`, the seed has an empty
  value map and driver `flex-odbc`; the base becomes `DSN=<name>;`.

### Validation and secrecy

All validation runs before any server starts (no sidecar is spawned, and the
in-process server is not started):

- `--queries-connection-string` requires a query-bearing run (the unified form
  or `--queries`): usage error naming `--queries-connection-string` and stating
  it requires a query-bearing run.
- `--parameters-connection-string` requires a parameter-bearing run (unified
  or `--parameters`): usage error naming `--parameters-connection-string` and
  stating it requires a parameter-bearing run.
- `--replay-connection-string` requires a replay-bearing run (unified or
  `--replay`): usage error naming `--replay-connection-string` and stating it
  requires a replay-bearing run.
- `--lifecycle-connection-string` is valid for every non-DM run.
- `--connection-string`, `--dsn-key`, `--user-dsn`, and all four tier
  connection-string flags are rejected with `--dm`: the error names the flag
  and `--dm`.
- Env tier variables are ignored when their tier is not selected (no error).
- Never print or log configured connection-string values or credentials in
  errors, usage, `--help`, or tier output. Errors name flags and keys, not
  values.

## Per-user DSN fixture

`test-harness` exposes a public `UserDsnFixture`:

- `UserDsnFixture::install(seed: &UserDsnSeed) -> Result<UserDsnFixture, String>`
  saves the previous `FLEX_ODBC_ODBCINI_ROOT`, points it at a throwaway HKCU
  root `SOFTWARE\FlexOdbcTests\harness-dsn-<pid>-<counter>`, and writes the DSN
  with `OdbcIni::from_env().write_dsn(Scope::User, seed.name, seed.driver,
  &seed.values)`.
- `Drop` deletes the root registry tree and restores the previous
  `FLEX_ODBC_ODBCINI_ROOT`, or removes the variable when it was absent.
- It follows the existing private `dsn_fixture` in
  `test-harness/src/function_baseline_replay.rs`: an isolated root, a drop
  guard, and no leftover data source.

The CLI installs the fixture after validation and before the lifecycle/tiers
and holds it for the whole run. Because the test driver-config fixture sets
`FLEX_ODBC_ODBCINI_ROOT` to its own empty root when constructed, the CLI
installs `UserDsnFixture` after that config fixture exists and drops it before
the config fixture restores the environment, so the DSN root is the active one
during the tiers.

The lifecycle `SQLConnect` step uses the configured lifecycle connection
string's `DSN`, `UID`, and `PWD` (parsed with the host's connection-string
grammar). In mock mode with no configured DSN, keep `mock`/`user`/`secret`. In
real-driver mode with no DSN in the configured string, skip the `SQLConnect`
step. When a DSN is present, call `SQLConnect` with it and the configured
`UID`/`PWD` (null when absent).

## Auth inputs

No `--auth` flags are added; every authentication family is expressible in the
connection string. The connection string is passed verbatim to
`SQLDriverConnect`; credential keys ride verbatim. Never log credentials.

Accepted keys and required sidecar capabilities:

| Family | Connection-string keys | Required sidecar capability |
| --- | --- | --- |
| Basic | `UID` + `PWD` | none |
| UID-only | `UID` | none |
| Anonymous | none | none |
| Bearer | `AccessToken` | `supports_auth_material` |
| API key | `ApiKey`, optional `ApiKeyName` | `supports_auth_material` |
| OAuth2 | `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret` | `supports_auth_material`; `OAuth2RefreshToken` stays host-side only; refresh requires `supports_auth_refresh` on both peers; provider configuration is sidecar-owned via `supports_auth_config`/`auth_config` |
| Integrated | `Trusted_Connection` or `Integrated Security` truthy | `supports_auth_material` + `supports_integrated_auth` |
| Certificate | `CertificateStore`, `CertificateThumbprint`, `CertificateFile`, `CertificateKeyFile`, `CertificatePassword` | `supports_auth_material` + `supports_certificate_auth` |

Removed keys are `IM001`: `ApiKeyFile`, `ApiKeyEnv`, `ApiKeyLocation`,
`BearerToken`, `BearerTokenFile`, `BearerTokenEnv`, `OAuth2AccessTokenFile`,
`OAuth2AccessTokenEnv`, `OAuth2RefreshTokenFile`, `OAuth2RefreshTokenEnv`,
`OAuth2CaFile`, `OAuth2CaCert`.

Sidecar-owned OAuth2 provider keys are `IM001`: `OAuth2Preset`, `OAuth2Flow`,
`OAuth2ClientId`, `OAuth2ClientAuth`, `OAuth2DiscoveryUrl`, `OAuth2Issuer`,
`OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`,
`OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`, `OAuth2RedirectUri`,
`OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`.

The coder documents the accepted keys and required capabilities in
`test-harness/README.md`; this fixture does not edit the README.

## Mock-vs-real-driver lifecycle gating

`Expectations` gains `mock: bool`. Mock-shaped assertions are enabled for the
in-process CSV path and for `--sidecar` when the command's executable file stem
is `flex-odbc-mock-sidecar` (ASCII case-insensitive, optional `.exe`, quoted
paths handled); every other command runs in real-driver mode. Repeated
lifecycle calls keep `mock: true`; existing tests set `mock: true` in their
`Expectations` literals.

Mock mode keeps the current assertions:

- exact connection-string echo (first and second connect),
- redacted report line (when `expectations.report`),
- non-ASCII `DSN=café;`,
- connect succeeds with `SQL_SUCCESS`,
- truncated echo of the exact configured string,
- `SQLDescribeParam` reports `SQL_VARCHAR` with column size 10 for parameter 1
  and 20 for parameter 2,
- `SQLConnect` succeeds with `SQL_SUCCESS`.

Real-driver mode:

- first and second connect accept `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO` and
  assert a non-empty completed connection string;
- skips the exact echo, report line, non-ASCII DSN, truncated echo, and
  `SQLDescribeParam` shape checks;
- the `SQLConnect` step accepts `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO`, and
  is skipped when the configured lifecycle string has no DSN (see above).

Unconditional host-owned checks in both modes: reconnect `08002`,
free-environment-with-live-connection `HY010`, second disconnect `08003`, empty
connection string `08001`, empty `SQLConnect` DSN `IM002`.

The report line assertion (when `expectations.report` and `mock`) expects at
least two lines equal to the configured lifecycle connection string with secret
values replaced by `***` (`PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
`OAuth2RefreshToken`, `AccessToken`, `ApiKey`, `CertificatePassword`). For the
default string this is `DSN=mock;UID=user;PWD=***;`.

Phase-10 update (`mock-default-auth-material`): the default mock mode now
advertises `supports_auth_material`, so the host sends structured Basic material
and the wire connection string omits `PWD`; the default report line is
`DSN=mock;UID=user;` (followed by `auth basic`). The phase-10 spec
`docs/test-specs/phase-10/mock-default-auth-material.md` supersedes this line.

Configured strings are threaded through the lifecycle, replay, query, and
parameter tiers on both the in-process CSV and `--sidecar` paths:

- the replay tier's `SQLDriverConnect` uses the configured replay string;
- its `SQLConnect` `provided` step uses the configured replay string's
  `DSN`/`UID`/`PWD` (fallback `replay`/`user`/`secret`);
- its replay DSN fixture registers the configured replay DSN name and keys
  (default `replay`, no keys) unless that DSN is already registered under the
  current root.

## Public API for tests

The harness crate root exposes (public fields unless noted):

```rust
pub const DEFAULT_LIFECYCLE_CONNECTION_STRING: &str;
pub const DEFAULT_REPLAY_CONNECTION_STRING: &str;
pub const DEFAULT_QUERIES_CONNECTION_STRING: &str;
pub const DEFAULT_PARAMETERS_CONNECTION_STRING: &str;

pub struct ConnectionStrings {
    pub lifecycle: String,
    pub replay: String,
    pub queries: String,
    pub parameters: String,
}
impl Default for ConnectionStrings;

pub struct ConnectionInputs {
    pub base: Option<String>,
    pub lifecycle: Option<String>,
    pub replay: Option<String>,
    pub queries: Option<String>,
    pub parameters: Option<String>,
    pub dsn_keys: Vec<(String, String)>,
    pub user_dsn: Option<String>,
}
impl Default for ConnectionInputs;

pub struct UserDsnSeed {
    pub name: String,
    pub driver: String,
    pub values: BTreeMap<String, String>,
}

pub struct ResolvedConnections {
    pub strings: ConnectionStrings,
    pub user_dsn: Option<UserDsnSeed>,
}

pub fn parse_dsn_key(text: &str) -> Result<(String, String), String>;
pub fn resolve_connections(inputs: &ConnectionInputs)
    -> Result<ResolvedConnections, String>;
pub fn connection_inputs_from_env() -> ConnectionInputs;
pub fn is_bundled_mock_sidecar(command: &str) -> bool;

pub struct UserDsnFixture;
impl UserDsnFixture {
    pub fn install(seed: &UserDsnSeed) -> Result<Self, String>;
}
impl Drop for UserDsnFixture;

pub struct Expectations {
    pub report: bool,
    pub pidfile: bool,
    pub mock: bool,
}

pub trait LifecycleConfig {
    fn connection_string(&self) -> &str {
        DEFAULT_LIFECYCLE_CONNECTION_STRING
    }
    // existing methods unchanged
}
impl SidecarConfig {
    pub fn set_connection_string(&mut self, value: &str);
}

pub fn run_query_cases_with(
    driver: &dyn DriverApi,
    cases: &[QueryCase],
    connection_string: &str,
) -> Vec<QueryOutcome>;
pub fn run_parameter_cases_with(
    driver: &dyn DriverApi,
    cases: &[ParameterCase],
    connection_string: &str,
) -> Vec<ParameterOutcome>;
// existing run_query_cases / run_parameter_cases keep the defaults.

pub struct ReplayOptions<'a> {
    pub allow_unsupported: bool,
    pub declared: &'a [String],
    pub connection_string: &'a str,
}
// replay_document keeps the default replay string.

pub struct RunSelection<'a> {
    // existing fields...
    pub connections: &'a ConnectionStrings,
}
// run_cli / run_cli_sidecars use selection.connections.
```

The tests in the acceptance matrix mutate process environment and spawn the
harness binary; they run under `--test-threads=1`. They use `EnvGuard` so a
failed assertion cannot leak environment.

## Acceptance matrix

All cases are in `test-harness/tests/harness_real_driver_connection.rs` and are
fast (no full replay). CLI cases spawn the binary through
`env!("CARGO_BIN_EXE_flex-odbc-test-harness")` and clear ambient
`FLEX_ODBC_CONFORMANCE_SIDECARS`, `FLEX_ODBC_HARNESS_*`, and `MOCK_SIDECAR_*`
variables before applying their own.

| Test id | Assertion |
| --- | --- |
| `parse_dsn_key_requires_key_value_form_without_echoing_values` | `parse_dsn_key` accepts `KEY=VALUE` (including an empty value and a value containing `=`); a pair without `=` and an empty key are rejected with an error naming `--dsn-key` and `KEY=VALUE`, and the error never contains the supplied value. |
| `resolve_connections_defaults_base_and_tier_overrides` | `ConnectionInputs::default()` resolves to the four default constants; `ConnectionStrings::default()` matches the constants; a supplied base applies verbatim to all four tiers; each tier override wins over the base; a lone tier override leaves the other tiers at their defaults. |
| `resolve_connections_applies_dsn_keys_to_the_base_only` | `--dsn-key` pairs replace matching base keys ASCII case-insensitively and append new keys; a later duplicate wins; a tier override is left verbatim; with no base the pairs form the base for every tier; a tier override still wins. |
| `resolve_connections_builds_the_user_dsn_seed_and_overrides` | `--user-dsn` produces a seed excluding `DSN`/`DRIVER`, with `Driver` from the base's non-empty `DRIVER` else `flex-odbc`, values after `--dsn-key`; the base becomes `DSN=<name>;` for every tier; a tier override wins; no base gives an empty value map; a 32-character name is accepted. |
| `resolve_connections_rejects_invalid_user_dsn_names` | Empty, blank, leading-blank, 33-character, backslash, and forbidden-character names are rejected with an error naming `--user-dsn`. |
| `connection_inputs_from_env_reads_five_variables_and_treats_empty_as_unset` | All five environment variables populate the matching `ConnectionInputs` fields; an empty value is `None`; base env resolves to every tier when no tier input overrides it. |
| `is_bundled_mock_sidecar_matches_only_the_mock_stem` | Recognizes bare `flex-odbc-mock-sidecar`, `.exe` in any case, full Windows paths, and quoted paths with arguments; rejects empty, other executables, `java`/`dotnet` commands whose arguments name the mock, and look-alike stems. |
| `cli_connection_flag_validation_precedes_server_start` | Non-zero exit and stderr naming the flag and requirement for `--queries-connection-string` on `--replay` (query-bearing), `--parameters-connection-string` on `--replay` (parameter-bearing), `--replay-connection-string` on `--queries` (replay-bearing), `--connection-string`/`--dsn-key`/`--user-dsn`/all tier flags with `--dm` (names the flag and `--dm`), malformed `--dsn-key` (names `--dsn-key` and `KEY=VALUE`), and invalid `--user-dsn` (names `--user-dsn`); no credential/DSN value appears in stdout or stderr; a nonexistent `--sidecar` is not started. |
| `user_dsn_fixture_installs_under_isolated_root_and_drops_cleanly` | `UserDsnFixture::install` sets `FLEX_ODBC_ODBCINI_ROOT` to `SOFTWARE\FlexOdbcTests\harness-dsn-<pid>-<counter>`, writes the user DSN (driver and values readable with `OdbcIni::from_env().read_dsn` and listed in `ODBC Data Sources`), and `Drop` restores the previous root value, deletes the registry tree, and leaves no DSN. |
| `user_dsn_fixture_removes_env_when_no_previous_root_existed` | With no previous `FLEX_ODBC_ODBCINI_ROOT`, `Drop` removes the variable and deletes the tree. |
| `lifecycle_mock_gate_switches_between_mock_and_real_driver_modes` | `run_ok_path` passes with `mock:true` and the default string; passes with `mock:true`, a custom string, and `report:true` (the redacted custom line appears); passes with `mock:false` and a custom string; passes with `mock:false` and `connect-success-with-info`; passes with `mock:false`, a registered `UserDsnFixture` DSN, and configured UID/PWD; passes with `mock:false` and no DSN (SQLConnect skipped); panics (caught) with `mock:true` and the DSN-resolved string, proving the exact-echo gate. |
| `cli_connection_strings_and_user_dsn_end_to_end` | With `MOCK_SIDECAR_REPORT` set: `--connection-string` and `--queries-connection-string` reach the lifecycle (at least two redacted lines) and query tier; `--connection-string` + `--dsn-key` + `--user-dsn` with a copied mock binary under another name runs real-driver mode, passes, and the report shows the resolved DSN values with `PWD` redacted; the same invocation with the bundled mock command runs mock mode and fails the exact echo (lifecycle failed, non-zero exit); `--replay-connection-string` reaches the replay tier in a selected scenario. No password appears in stdout, stderr, or the report. |
| `cli_connection_precedence_merges_environment_and_flags` | Base and queries env vars are merged with CLI flags: `--connection-string` overrides the base env var, a queries env var overrides the base (lifecycle uses the base CLI string, query uses the env string), and a queries CLI flag overrides the queries env var; `--lifecycle-connection-string` is accepted and used by the lifecycle in a non-DM run. |
| `cli_defaults_unchanged_with_no_new_flags` | A run with no new flags behaves as before on the in-process CSV path and against the bundled mock: lifecycle and query summaries pass, the report carries the default `DSN=mock;UID=user;` lines (phase-10: the wire string omits `PWD`) and `DSN=queries;`, and non-selected tier env vars are ignored without error. |

## Expected outcomes

| Invocation / mode | `Expectations.mock` | Result |
| --- | --- | --- |
| `run_ok_path`, bundled mock, default string | `true` | pass with exact echo, report line, non-ASCII DSN, truncation, `SQLDescribeParam` shape |
| `run_ok_path`, bundled mock, custom string, report asserted | `true` | pass; report has the redacted custom line at least twice |
| `run_ok_path`, bundled mock, custom string | `false` | pass; exact echo skipped, non-empty completed string accepted |
| `run_ok_path`, mock `connect-success-with-info` | `false` | pass; `SQL_SUCCESS_WITH_INFO` accepted on connect/SQLConnect |
| `run_ok_path`, registered DSN fixture + `DSN=<name>;` | `true` | panic on the exact-echo assertion |
| `run_ok_path`, registered DSN fixture + `DSN=<name>;` | `false` | pass; DSN resolves and `SQLConnect` uses the configured DSN/UID/PWD |
| `run_ok_path`, no DSN in configured string | `false` | pass; `SQLConnect` step skipped |
| `--sidecar` copied mock named differently, `--user-dsn` | real mode | pass |
| `--sidecar` bundled mock name, `--user-dsn` | mock mode | lifecycle fails the exact echo; non-zero exit |
| CLI bad flag combination / malformed key / invalid DSN name | n/a | usage error before any server starts; no value echoed |
| CLI with no new flags | mock/in-process | unchanged pass |

## Replay plan

- No `ScenarioDefinition` is added or removed, no `REQUIRED_SCENARIOS` entry
  changes, no baseline is captured or edited, and no `PENDING_REPLAY` entry is
  added or removed: there is no captured ODBC behavior in this task.
- Classification: not applicable to tooling. Every new test is a host-only
  library/CLI fixture (`replay: none`, `portability: host`). Each acceptance
  test is red before implementation (the `Expectations.mock` field and the
  connection API items do not exist, and the binary rejects the new flags) and
  runs green in its own binary after implementation; no scenario is pending.
  Outcome per test: all fourteen acceptance tests are `PENDING_REPLAY` (host
  only) until the coder implements the contract, then replayed green by the
  harness test binary: `parse_dsn_key_requires_key_value_form_without_echoing_values`,
  `resolve_connections_defaults_base_and_tier_overrides`,
  `resolve_connections_applies_dsn_keys_to_the_base_only`,
  `resolve_connections_builds_the_user_dsn_seed_and_overrides`,
  `resolve_connections_rejects_invalid_user_dsn_names`,
  `connection_inputs_from_env_reads_five_variables_and_treats_empty_as_unset`,
  `is_bundled_mock_sidecar_matches_only_the_mock_stem`,
  `cli_connection_flag_validation_precedes_server_start`,
  `user_dsn_fixture_installs_under_isolated_root_and_drops_cleanly`,
  `user_dsn_fixture_removes_env_when_no_previous_root_existed`,
  `lifecycle_mock_gate_switches_between_mock_and_real_driver_modes`,
  `cli_connection_strings_and_user_dsn_end_to_end`,
  `cli_connection_precedence_merges_environment_and_flags`, and
  `cli_defaults_unchanged_with_no_new_flags`.
- Regression is frozen by the existing suite: `test-harness/tests/
  process_lifecycle.rs` and `test-harness/tests/grpc_fixture.rs` gain the
  `mock: true` field in their existing `Expectations` literals and keep their
  assertions; `cargo test -q -p flex-odbc-test-harness -- --test-threads=1`
  must stay green after implementation.

## Acceptance commands

Red before implementation (missing public API items and flags):

```powershell
cargo test -q -p flex-odbc-test-harness --test harness_real_driver_connection -- --test-threads=1
```

After implementation:

```powershell
cargo test -q -p flex-odbc-test-harness --test harness_real_driver_connection -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
```

## Conflicts / pending

- None. The contract is a tooling decision; no capture or ODBC reference
  contradicts it, so no `docs/archive/deferred.md` deviation is recorded.
- The coder implements the harness API, CLI, and README documentation; the spec
  and `test-harness/tests/harness_real_driver_connection.rs` plus the
  `Expectations { mock: true }` literal updates are the fixture.
