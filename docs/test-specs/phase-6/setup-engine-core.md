# Setup engine: mode matrix, completion, validation, and provider retry (Phase 6, ADR 0005 phase 1d)

Task: `6-setup-engine-core`. Branch: `feat/setup-engine-core`.

Scope: `sdk/src/setup/engine.rs` (new), the `#[cfg(windows)] pub mod engine;`
declaration and doc comment in `sdk/src/setup/mod.rs`, the new stub-provider
modes in `test-harness/src/bin/stub_setup_provider.rs`, and the new contract
tests in `test-harness/tests/setup_engine.rs` (new). `DEVELOPMENT.md` gains the
engine description, the harness test row, and refreshed unit counts. Unit and
stub-provider tests only. No `ConfigDSN`/`ConfigDSNW`, setup DLL, Win32 dialog,
`SQLDriverConnect`, sidecar, FFI, proto, sample, capture, or baseline change.

Normative sources, in order: ADR 0005 (`docs/adr/0005-dsn-setup-dialog.md`
§§1, 4, 5, 8, 11), `docs/archive/setup-dialog-plan.md` phase 1 and "Provider contract
(`flex-odbc-setup/1`)", and this spec. Where this spec fixes a detail the ADR
leaves open, this spec is the frozen fixture for the slice.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17

The mode matrix, completion, host validation, and one-retry rule are
host-internal (ADR 0005 §1); the ConfigDSN page has no page for the engine. The
reference is cited because this engine is the shared half of
`ConfigDSN`/`SQLDriverConnect` prompting; it governs the add/configure/remove
contract the engine will serve, and it does not prescribe the internal API.

## Reference digest

Verbatim from ADR 0005 §4. Do not paraphrase.

> - One provider process per dialog invocation, launched directly (no shell, no
>   `PATH` lookup), JSON on stdin/stdout, stderr logged.
> - The request and response use the contract id `flex-odbc-setup/1`.
> - Modes are `add`, `configure`, and `connect_prompt`; remove is host-owned.
> - The host validates required fields and persists; the provider validates
>   first. If the host rejects a returned `ok`, it re-invokes once with a retry
>   reason, then fails.

Verbatim from ADR 0005 §5. Do not paraphrase.

> The same pages and code run in every mode; the mode toggles chrome only:
>
> | Mode | Name field | Prefill | Terminal action |
> |---|---|---|---|
> | DSN add | editable, validated when no DSN is supplied; read-only when the request supplies one | schema defaults | Save writes the DSN |
> | DSN configure | read-only | registry values | Save writes changes |
> | DSN remove | read-only | registry values | Confirm, then delete |
> | Connect prompt | absent | connection string + resolved DSN + defaults | Connect; never persists |
> | Driver install (`ConfigDriver`) | out of v1 | | |
>
> Cancel in any mode writes nothing. In a connect prompt, cancel returns
> `SQL_NO_DATA`.
>
> The Add rule follows the `ConfigDSN` reference: if a DSN is passed in
> `lpszAttributes`, the dialog displays it but does not let the user change it.
> An add that starts without a DSN (only the generic-dialog path) collects the
> name in the dialog. The host pins the final name to a supplied DSN, so neither
> the dialog nor an out-of-process provider can rename it.

Verbatim from ADR 0005 §8. Do not paraphrase.

> - Validate the DSN name before writing (non-empty, not blank-only, no
>   backslash, within the ODBC DSN-length limit).
> - Maintain the `[ODBC Data Sources]` list and the section's `Driver=` value;
>   remove both on delete.
> - Never write `PWD` or any schema property marked `secret`.

Verbatim from `docs/archive/setup-dialog-plan.md`, phase 1 deliverable. Do not
paraphrase.

> - `sdk/src/setup/engine.rs`: mode matrix, completion logic, host validation,
>   one retry on an invalid provider `ok`.
> - A headless scripted driver for the generic dialog.

Verbatim from `docs/archive/setup-dialog-plan.md`, "Provider contract", re-invocation
rule. Do not paraphrase.

> - The provider validates first; the host re-validates and may re-invoke once
>   with `retry`, then fails.

Verbatim from ADR 0005 §11. Do not paraphrase.

> - The generic dialog keeps all logic outside the window procedure; a headless
>   scripted mode covers it in CI.

## Module declaration

`engine.rs` uses `setup::registry`, which is Windows-only, so it is declared
`#[cfg(windows)] pub mod engine;`. Update the `sdk/src/setup/mod.rs` doc comment
to say the module also holds the shared setup engine (mode matrix, completion,
host validation, provider retry, headless scripted dialog); it still never
spawns a sidecar and never crosses the FFI boundary.

## API surface (frozen)

All items are `pub` under `crate::setup::engine`, with `#[cfg(windows)]` from
the module declaration.

```rust
pub const PWD_KEY: &str = "PWD";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { Add, Configure, Remove, ConnectPrompt }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameField { Editable, ReadOnly, Absent }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalAction { Save, Remove, Connect }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModePolicy {
    pub name_field: NameField,
    pub terminal_action: TerminalAction,
    pub dialog: bool,
    pub writes_registry: bool,
}

impl Mode {
    pub fn policy(self) -> ModePolicy;
    /// `None` for remove, which is host-owned and never sent.
    pub fn provider_mode(self) -> Option<provider::SetupMode>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    MissingRequired,
    InvalidType,
    OutOfBounds,
    NotAChoice,
    UnknownProperty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyProblem {
    pub key: String,
    pub kind: ProblemKind,
    /// Human-readable; not part of the contract. Tests assert `key`/`kind`.
    pub message: String,
}

impl PropertyProblem {
    pub fn new(key: impl Into<String>, kind: ProblemKind, message: impl Into<String>) -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub values: BTreeMap<String, String>,
    pub missing_required: Vec<String>,
}

impl Completion {
    pub fn is_complete(&self) -> bool; // `missing_required.is_empty()`
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogOutcome {
    Submit { dsn: Option<String>, values: BTreeMap<String, String> },
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogPlan {
    pub mode: Mode,
    pub policy: ModePolicy,
    pub driver: String,
    pub dsn: Option<String>,
    pub scope: provider::SetupScope,
    pub schema: schema::Schema,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
}

pub trait SetupDialog {
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome;
}

pub struct ScriptedDialog { /* VecDeque<DialogOutcome> + Vec<DialogPlan> */ }

impl ScriptedDialog {
    pub fn new(responses: impl IntoIterator<Item = DialogOutcome>) -> Self;
    /// The plans passed to `run`, in order.
    pub fn observed(&self) -> &[DialogPlan];
    pub fn remaining(&self) -> usize;
}

impl SetupDialog for ScriptedDialog {
    /// Pops the next response; an empty script cancels.
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOptions {
    pub mode: Mode,
    pub scope: registry::Scope,
    pub dsn: Option<String>,
    pub explicit: BTreeMap<String, String>,
    pub hwnd: Option<String>,
}

impl RunOptions {
    pub fn new(mode: Mode, scope: registry::Scope) -> Self; // dsn/hwnd None, explicit empty
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Saved {
        dsn: String,
        values: BTreeMap<String, String>, // persisted, secrets/blank/unknown dropped
        diagnostics: Vec<provider::SetupDiagnostic>,
    },
    Removed {
        dsn: String,
        existed: bool,
    },
    Connected {
        values: BTreeMap<String, String>, // includes secrets; never persisted
        diagnostics: Vec<provider::SetupDiagnostic>,
    },
    Cancelled,
    InvalidDsn {
        name: String,
        source: dsn::DsnError,
    },
    DsnNotFound {
        dsn: String,
    },
    Invalid {
        problems: Vec<PropertyProblem>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("the driver configuration has no setup schema")]
    MissingSchema,
    #[error("the setup schema path is not absolute: {path}")]
    SchemaNotAbsolute { path: PathBuf },
    #[error("failed to read the setup schema {path}: {source}")]
    SchemaIo {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid setup schema: {0}")]
    Schema(#[from] schema::SchemaError),
    #[error("the driver identifier is empty")]
    EmptyDriver,
    #[error("setup provider failure: {0}")]
    Provider(#[from] provider::ProviderError),
    #[error("the setup provider returned values that still fail host validation")]
    ProviderInvalid { problems: Vec<PropertyProblem> },
    #[error("ODBC.INI registry failure: {0}")]
    Registry(#[from] registry::RegistryError),
}

pub struct SetupEngine { /* schema, schema_json, driver, provider */ }

impl SetupEngine {
    /// `driver` is the ODBCINST.INI key/driver description; it is trimmed.
    pub fn from_config(
        driver: impl Into<String>,
        config: &config::DriverConfig,
    ) -> Result<Self, EngineError>;

    /// Parse and validate `text`, retain the raw JSON for provider requests.
    pub fn from_schema_text(
        driver: impl Into<String>,
        text: &str,
        provider: Option<provider::SetupProvider>,
    ) -> Result<Self, EngineError>;

    pub fn schema(&self) -> &schema::Schema;
    pub fn schema_json(&self) -> &serde_json::Value;
    pub fn driver(&self) -> &str;
    pub fn provider(&self) -> Option<&provider::SetupProvider>;

    pub fn prefill(
        &self,
        mode: Mode,
        registry_values: &BTreeMap<String, String>,
        explicit: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String>;

    pub fn complete(&self, values: &BTreeMap<String, String>) -> Completion;
    pub fn validate(&self, values: &BTreeMap<String, String>) -> Vec<PropertyProblem>;

    /// Schema secret keys in document order, then `PWD` when not already
    /// present case-insensitively.
    pub fn secret_keys(&self) -> Vec<String>;

    /// Non-secret, non-blank values for declared properties, keyed by the
    /// schema's spelling.
    pub fn persistable_values(
        &self,
        values: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String>;

    /// `None` for `Mode::Remove`.
    pub fn provider_request(
        &self,
        mode: Mode,
        dsn: Option<&str>,
        scope: registry::Scope,
        hwnd: Option<&str>,
        values: &BTreeMap<String, String>,
        retry: Option<provider::SetupRetry>,
    ) -> Option<provider::SetupRequest>;

    /// `None` for `Mode::Remove`.
    pub fn dialog_plan(
        &self,
        mode: Mode,
        dsn: Option<&str>,
        scope: registry::Scope,
        values: &BTreeMap<String, String>,
    ) -> Option<DialogPlan>;

    pub fn run(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
    ) -> Result<Outcome, EngineError>;
}

/// The one retry descriptor for a rejected provider answer.
pub fn provider_retry(problems: &[PropertyProblem]) -> provider::SetupRetry;
```

## Behavior

### A. Construction and schema loading

`from_schema_text(driver, text, provider)`:

1. Trim `driver`; empty or blank is `EngineError::EmptyDriver`.
2. `Schema::parse(text)` for validation; retain the same text parsed as
   `serde_json::Value` for provider requests. A parse error is
   `EngineError::Schema`.
3. Store the trimmed driver, parsed schema, raw JSON, and `provider`.

`from_config(driver, config)` checks, in this order:

1. The trimmed driver (`EmptyDriver`).
2. `config.setup_schema`: `None` or an empty `OsStr` is
   `EngineError::MissingSchema`; a non-absolute path (including `schema.json`
   and a drive-relative `C:schema.json`) is `SchemaNotAbsolute`.
3. Read the file, bounded: at most `schema::MAX_SCHEMA_BYTES + 1` bytes are
   read; the bytes go through the same parse path as `from_schema_text`. Open
   or read failure is `SchemaIo`; an over-size body is
   `EngineError::Schema(schema::SchemaError::TooLarge { .. })`; invalid UTF-8
   is `EngineError::Schema(schema::SchemaError::Encoding(..))`.
4. `provider::SetupProvider::from_config(config)?` (`EngineError::Provider` on
   a bad configured command).

The file is never read whole without the bound.

### B. Mode matrix

`Mode::policy()` is frozen:

| Mode | `name_field` | `terminal_action` | `dialog` | `writes_registry` |
|---|---|---|---|---|
| `Add` | `Editable` | `Save` | true | true |
| `Configure` | `ReadOnly` | `Save` | true | true |
| `Remove` | `ReadOnly` | `Remove` | false | true |
| `ConnectPrompt` | `Absent` | `Connect` | true | false |

`Mode::provider_mode()`: `Add -> provider::SetupMode::Add`,
`Configure -> Configure`, `ConnectPrompt -> ConnectPrompt`, `Remove -> None`.

### C. Prefill

`prefill(mode, registry_values, explicit)` returns schema-typed values in this
precedence, low to high:

1. Every declared property's rendered default (`complete` on an empty map).
2. Registry values, except in `Add` (add prefills from defaults only).
3. Explicit values.

Only keys declared by the schema are taken from either source; an undeclared
source key is ignored (the caller may pass a whole connection-string or
attribute map). Matching is ASCII case-insensitive and the output key uses the
schema's spelling. An explicit blank overrides a default with blank; completion
does not refill a present key.

Defaults render as: `String`/`Path`/`Password`/`Enum` text unchanged, `Int` in
decimal (`1433`), `Bool` as `true`/`false`.

### D. Completion

`complete(values)` copies the input, then for each declared property absent
from the copy (ASCII case-insensitive) inserts its default when one exists,
in schema document order. It returns:

- `values`: the input plus inserted defaults;
- `missing_required`: declared required properties whose value is absent or
  blank-only (space/tab), in schema document order, computed after defaults.

A required property with a default is therefore complete. `is_complete()` is
`missing_required.is_empty()`.

### E. Host validation

`validate(values)` reports, in this order:

1. For each declared property in schema document order:
   - absent and `required` -> `MissingRequired`;
   - present but blank-only -> `MissingRequired` when `required`, otherwise no
     problem (blank optional means unset);
   - otherwise convert and check the type:
     - `Int`: trimmed `i64` parse failure -> `InvalidType`; a value outside
       `min`/`max` -> `OutOfBounds`;
     - `Bool`: trimmed ASCII case-insensitive `true`/`false`, any other ->
       `InvalidType`;
     - `Enum`: a value not in `choices` (case-sensitive) -> `NotAChoice`;
     - `String`/`Path`/`Password`: accepted.
2. For each input key with no declared property, in `BTreeMap` key order ->
   `UnknownProperty`.

One problem per key at most. Messages are human-readable and not contractual;
tests assert `key` and `kind`. A value's declared type is the schema's, not the
input key's spelling.

### F. Secrets and persistence

`secret_keys()` is the declared keys where `Property::is_secret()` is true, in
schema document order, followed by `PWD_KEY` when no declared key matches it
case-insensitively. The literal `PWD` is always secret even when the schema does
not declare it.

`persistable_values(values)` iterates the schema's properties in document
order and keeps a value when all hold: the value is present
(case-insensitively), the property is not secret, the key is not `PWD`
(case-insensitive), and the value is not blank-only. Output keys use the
schema's spelling; undeclared keys are dropped. The engine never writes a
secret, and it never writes `PWD`.

### G. Provider request and the one retry

`provider_request` returns `None` when `mode.provider_mode()` is `None`.
Otherwise it builds `provider::SetupRequest::new(provider_mode, driver,
schema_json.clone())` and fills `dsn`, `scope` (the registry `User`/`System`
maps to the provider enum), `hwnd`, `values` (cloned), `secret_keys()`, and
`retry`. `flags` stays the default (`test: false`). No value travels in argv.

`provider_retry(problems)`:

- `reason` is `"missing_required"` when every problem is `MissingRequired`,
  otherwise `"invalid_values"`;
- `keys` is the problem keys in problem order, deduplicated ASCII
  case-insensitively, preserving the first spelling.

Provider invocation inside `run` (for `Add`, `Configure`, `ConnectPrompt`):

1. Invoke once with `retry: None` and the prefilled values.
2. A provider error is `EngineError::Provider`. `action: cancel` is
   `Outcome::Cancelled`; nothing is written.
3. On `action: ok`, complete the response values and validate them.
4. If there are no problems, that answer is accepted.
5. If there are problems, invoke one more time with `values` set to the
   completed candidate and `retry: Some(provider_retry(&problems))`.
   - second `cancel` -> `Outcome::Cancelled`;
   - second provider error -> `EngineError::Provider`;
   - second `ok` with no problems -> accepted;
   - second `ok` with problems -> `EngineError::ProviderInvalid { problems }`.
6. At most two invocations per `run`. The accepted response's `diagnostics`
   are returned; the first response's diagnostics are discarded on retry.

The provider's returned `dsn` is honored in `Add` only: `Some` replaces the
requested name (validated in `run`; an invalid value is `Outcome::InvalidDsn`),
`None` keeps the requested name. `Configure` and `ConnectPrompt` ignore it. An
invalid returned name does not consume the value retry.

### H. Dialog plan and scripted driver

`dialog_plan(mode, dsn, scope, values)` returns `None` when the policy has no
dialog (remove). Otherwise it returns the mode, its policy, the driver, the
DSN name, the provider scope, a clone of the parsed schema, the prefilled
values, and `secret_keys()`. The policy is `Mode::policy()` narrowed for
`Add`: when `dsn` is present and non-empty the name field is `ReadOnly`, per
the ConfigDSN reference (see `setup-configdsn-dialog.md`, Amendment
2026-12-08).

`SetupDialog::run` is the only UI seam. The generic Win32 dialog (phase 2b)
implements it; the engine keeps all logic outside the window procedure.

`ScriptedDialog` is the headless driver: each `run` records the plan in
`observed()` and pops the next `DialogOutcome`; `Submit` carries an optional
name (used by `Add` when the name field is editable) and the edited values;
`Cancel` and an exhausted script cancel. It spawns nothing and touches no
window.

### I. `run`

`run` is the only mutating entrypoint. `options.explicit` may carry keys the
schema does not declare; `prefill` drops them.

1. **Name.** `name = options.dsn.as_deref().unwrap_or("")`. `Add`,
   `Configure`, and `Remove` require a valid name, except that an `Add` with
   the generic dialog may start without one (phase 2b). `ConnectPrompt`
   validates a present non-empty name. Any failure is `Outcome::InvalidDsn {
   name, source }` from `dsn::validate_dsn_name`.
2. **Remove.** `ini.remove_dsn(scope, name)?` -> `Outcome::Removed { dsn,
   existed }`. No provider, no dialog, no value validation.
3. **Registry prefill.**
   - `Add`: none.
   - `Configure`: `ini.read_dsn_in(scope, name)?`; `None` is
     `Outcome::DsnNotFound`. A registry error is `EngineError::Registry`.
   - `ConnectPrompt`: a non-empty name reads `ini.read_dsn(name)?` (user then
     system); a missing DSN is not an error and contributes no values.
4. **Prefill.** `values = prefill(mode, &registry_values, &explicit)`.
5. **Candidate.** If a provider is configured, it wins over any dialog (a
   provider replaces the built-in dialog). Else, when a dialog is supplied,
   build `dialog_plan(..)` and call it:
   - `Cancel` -> `Outcome::Cancelled`;
   - `Submit { dsn, values }` -> candidate `values`; in `Add`, a `Some` name
     replaces the requested name only when the request supplied none
     (otherwise the supplied name is pinned), in every other mode it is
     ignored.
   Else (headless) the prefilled values are the candidate.
6. **Final name.** In `Add`, validate the final name again (the dialog may
   supply it when the request had none); failure is `Outcome::InvalidDsn`.
   Other modes keep the name validated in step 1.
7. **Complete and validate.** Complete the candidate, then validate it. Any
   problem is `Outcome::Invalid { problems }`; nothing is written.
8. **Terminal action.**
   - `ConnectPrompt` -> `Outcome::Connected { values: candidate,
     diagnostics }`; nothing is persisted, secrets included.
   - `Add`/`Configure` -> `persisted = persistable_values(&candidate)`;
     `ini.write_dsn(scope, final_name, self.driver(), &persisted)?`;
     `Outcome::Saved { dsn: final_name, values: persisted, diagnostics }`.
     This replaces an existing DSN; overwrite confirmation is phase 2's job.

`Outcome::Cancelled`, `Outcome::Invalid`, and `Outcome::DsnNotFound` write
nothing.

### J. Persistence layout

The engine adds no registry grammar of its own; it calls `registry::write_dsn`
with the persisted map. The resulting layout is the phase-1b one:
`<scope>\<name>` holds `Driver=<engine driver>` plus each persisted value, and
`<scope>\ODBC Data Sources` maps `<name>` to the engine driver. No `PWD` and no
schema secret appears. Remove deletes both through `registry::remove_dsn`.

## Stub provider additions

Extend `test-harness/src/bin/stub_setup_provider.rs` with three modes; they are
test fixtures selected by `--mode` in argv, never by request values:

| Mode | Behavior |
|---|---|
| `invalid-first` | With `retry: null`, return `ok` with the request values plus `"__invalid": "x"`. With `retry` present, return `ok` with the request values with `__invalid` removed. Echo `dsn`. |
| `always-invalid` | Return `ok` with the request values plus `"__invalid": "x"` on every call. Echo `dsn`. |
| `rename` | Return `ok` with the request values and `dsn` = the request `dsn` with `-new` appended (`null` stays `null`). |

All three parse and validate the request exactly like `ok` and never write
anything outside stdout. They exist so the engine tests can observe retry
recovery, retry exhaustion, and the add-only returned name without inserting a
value the schema declares.

## Required unit tests (`sdk/src/setup/engine.rs`)

Run `cargo test -q -p flex-odbc --lib -- --test-threads=1`. Use the phase-1b
registry fixture pattern: a unique `FLEX_ODBC_ODBCINI_ROOT` per test with an
`EnvGuard`, an `OdbcIni::from_env()`, and a `TestRoot` deleted on drop. Do not
touch a real DSN.

1. `Mode::policy` is the frozen table, and `provider_mode` maps remove to
   `None` and the other three to the provider enum.
2. `from_schema_text` trims the driver and stores the raw JSON; an empty or
   blank driver is `EmptyDriver`.
3. `from_config` with no schema, an empty path (both `MissingSchema`), a
   relative path and a drive-relative path (`SchemaNotAbsolute`), and a missing
   file (`SchemaIo`).
4. `from_config` loads a valid temp schema and rejects a body of
   `MAX_SCHEMA_BYTES + 1` bytes with `SchemaError::TooLarge`; a valid schema
   plus a relative provider command is `EngineError::Provider(Command(..))`.
5. `complete` inserts every default, keeps an existing value (including a
   different-case key), renders int/bool defaults, reports absent required
   keys in document order, and reports a blank required value.
6. `validate` reports `UnknownProperty`, `MissingRequired`, `InvalidType`,
   `OutOfBounds`, and `NotAChoice` for the matching inputs; a blank optional
   value is not a problem; a value keyed in different case validates.
7. `secret_keys` lists password and `secret: true` keys in document order and
   appends `PWD` only when the schema's spelling does not already match.
8. `persistable_values` drops secrets, `PWD`, blank values, and undeclared
   keys, and returns schema-spelling keys.
9. `prefill` in `Add` ignores registry values; in `Configure` and
   `ConnectPrompt` registry overrides defaults and explicit overrides
   registry; undeclared source keys are ignored; an explicit blank wins over a
   registry value.
10. `provider_request` fills the contract, provider mode, trimmed driver, DSN,
    scope mapping, HWND, schema JSON, values, secret keys, default flags, and
    retry; remove returns `None`.
11. `provider_retry` uses `missing_required` for an all-missing list and
    `invalid_values` otherwise, deduplicates keys case-insensitively, and keeps
    problem order.
12. `dialog_plan` returns the mode, policy, driver, DSN, scope, schema, values,
    and secret keys, and `None` for remove.
13. `ScriptedDialog` records each plan, returns the scripted responses in
    order, and cancels when the script is exhausted.
14. `run` add headless writes the DSN through `write_dsn`: `[ODBC Data
    Sources]`, `Driver=<engine driver>`, explicit values, and every default;
    `Outcome::Saved.values` matches the persisted map. Read it back with
    `read_dsn_in` and assert the values.
15. `run` add drops an explicit `PWD` and a schema secret from both the write
    and `Outcome::Saved.values`.
16. `run` add with a blank required value, or with no value for a required
    property without a default, is `Outcome::Invalid` with `MissingRequired`;
    the registry is untouched.
17. `run` add with a scripted `Submit` persists the submitted values; a
    submitted `Some` name is used when the request supplied none (a supplied
    name is pinned); `Cancel` is `Outcome::Cancelled` and writes nothing.
18. `run` configure reads the selected scope's values, applies explicit
    overrides, and writes the changes; a scripted submitted name is ignored;
    `Cancel` writes nothing.
19. `run` configure with a missing DSN is `Outcome::DsnNotFound`; an invalid
    name is `Outcome::InvalidDsn`; remove of a missing DSN is
    `Outcome::Removed { existed: false }` and of an existing one removes both
    the section and the `[ODBC Data Sources]` entry.
20. `run` connect prompt returns `Outcome::Connected` with validated values
    (including a declared secret passed explicitly) and never writes the
    registry; missing required is `Outcome::Invalid`; `Cancel` is
    `Outcome::Cancelled`.
21. `RunOptions::new` defaults are `dsn: None`, empty `explicit`, `hwnd:
    None`; a non-empty `hwnd` reaches the provider request through `run` (unit
    coverage of the field).

## Required stub-provider tests (`test-harness/tests/setup_engine.rs`)

Use `env!("CARGO_BIN_EXE_flex-odbc-stub-provider")`, quote the program path,
and build the engine with `from_schema_text(driver, TEST_SCHEMA, Some(provider))`
where the provider is `SetupProvider::from_command("<quoted stub> --mode <m>")`.
Use a unique `FLEX_ODBC_ODBCINI_ROOT` per test and the same drop cleanup as the
unit tests. The test schema declares required `Server` (no default), `Port`
(default 1433), `Encrypt` (default true), `Authentication` (enum `sql`/
`windows`, default `sql`), and password `PWD`.

1. `ok` add: values round-trip; `Outcome::Saved` holds them plus defaults,
   `PWD` absent, and the registry read-back matches; diagnostics empty.
2. `ok` add with a configured provider and a `ScriptedDialog`: the dialog is
   not run (`observed()` is empty) because the provider replaces it.
3. `cancel` add/configure: `Outcome::Cancelled`; the registry is untouched.
4. `invalid-first` add: the first answer is rejected, the retry is accepted,
   `Outcome::Saved` holds the retried values and no `__invalid` key, and the
   registry read-back matches.
5. `always-invalid` add: `EngineError::ProviderInvalid` with an
   `UnknownProperty` problem for `__invalid`; the registry is untouched.
6. `rename` add: the returned name is ignored and the requested (supplied) name
   is saved in `Outcome::Saved` and in the registry (the ConfigDSN reference
   pins a supplied Add name; see `setup-configdsn-dialog.md`, Amendment
   2026-12-08). `rename` configure: the submitted name is ignored and the
   original DSN is updated.
7. `malformed` and `empty` add: `EngineError::Provider(Malformed)`; the
   registry is untouched.
8. `slow` add with a provider timed out through `SetupProvider::with_timeout`
   (the engine's provider field is private; build the engine with the
   short-timeout provider): `EngineError::Provider(Timeout)`; the registry is
   untouched.
9. connect prompt with `ok`: `Outcome::Connected`, an explicit `PWD` is
   returned and never persisted.
10. The provider request carries the engine's DSN, scope, HWND, and secret
    keys end to end: assert through behavior (the persisted `Driver=` and the
    `[ODBC Data Sources]` name) and cover the request shape in the unit test
    above; do not add request echo fields to the stub.

## Out of scope

- `ConfigDSN`/`ConfigDSNW`, the setup DLL, `SQLGetConfigMode`, `FlexOdbcScope`,
  attribute-list parsing, overwrite/remove confirmations, and the Win32 dialog
  (phase 2).
- `SQLDriverConnect` `DriverCompletion`, prompting diagnostics (`08001`,
  `IM008`, `SQL_NO_DATA`), connect-time DSN resolution, and
  `OutConnectionString` (phase 3).
- The Test button and `flags.test` (phase 4).
- Any sidecar spawn, FFI, proto, mock-sidecar, sample, export-table, capture,
  or baseline change. The driver's export table does not move.

## Docs

After implementation, update `DEVELOPMENT.md`: the `src/setup/` description
(mode matrix, completion, host validation, provider retry, headless scripted
dialog), the `test-harness/tests/setup_engine.rs` SDK-conformance row, and the
`setup/` unit-test count (per-file counts included). Record any deferral in
`docs/archive/deferred.md`; never hand-edit a baseline.
