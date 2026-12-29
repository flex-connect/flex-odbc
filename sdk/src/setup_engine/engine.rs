//! The shared setup engine: mode matrix, prefill and completion, host
//! validation, provider invocation with one retry, and a headless scripted
//! dialog (ADR 0005 §§1, 4, 5, 8, 11).
//!
//! The engine owns all setup logic outside any window procedure. It reads the
//! declarative schema, prefills and completes values, validates them against
//! the schema, and persists through [`registry::OdbcIni`]. Whether a value is
//! accepted is always the host's decision; a provider is consulted first and
//! re-invoked once when the host rejects its answer. It never spawns a sidecar
//! and never crosses the FFI boundary.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(any(test, feature = "test-seams"))]
use std::sync::Mutex;

#[cfg(any(test, feature = "test-seams"))]
use crate::sync::MutexExt;

use thiserror::Error;

use crate::config;
use crate::setup_engine::dialog::{EnumerateRequest, Enumerator};
use crate::setup_engine::enumerate::{EnumerateOutcome, EnumerateScope};
use crate::setup_engine::{dsn, provider, registry, schema};

/// The password key; always secret and never persisted, declared or not.
pub const PWD_KEY: &str = schema::PASSWORD_KEY;

/// The most `enumerate` actions the engine services for one invocation. The
/// action past the limit is a provider failure.
const ENUMERATE_ROUND_TRIP_LIMIT: usize = 8;

/// The dialog mode the engine runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Add,
    Configure,
    Remove,
    ConnectPrompt,
}

/// Whether the name field is shown and editable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameField {
    Editable,
    ReadOnly,
    Absent,
}

/// What the dialog's terminal button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalAction {
    Save,
    Remove,
    Connect,
}

/// The chrome a mode toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModePolicy {
    pub name_field: NameField,
    pub terminal_action: TerminalAction,
    pub dialog: bool,
    pub writes_registry: bool,
}

impl Mode {
    /// The frozen mode matrix.
    pub fn policy(self) -> ModePolicy {
        match self {
            Self::Add => ModePolicy {
                name_field: NameField::Editable,
                terminal_action: TerminalAction::Save,
                dialog: true,
                writes_registry: true,
            },
            Self::Configure => ModePolicy {
                name_field: NameField::ReadOnly,
                terminal_action: TerminalAction::Save,
                dialog: true,
                writes_registry: true,
            },
            Self::Remove => ModePolicy {
                name_field: NameField::ReadOnly,
                terminal_action: TerminalAction::Remove,
                dialog: false,
                writes_registry: true,
            },
            Self::ConnectPrompt => ModePolicy {
                name_field: NameField::Absent,
                terminal_action: TerminalAction::Connect,
                dialog: true,
                writes_registry: false,
            },
        }
    }

    /// The provider mode, or `None` for remove, which is host-owned and never
    /// sent.
    pub fn provider_mode(self) -> Option<provider::SetupMode> {
        match self {
            Self::Add => Some(provider::SetupMode::Add),
            Self::Configure => Some(provider::SetupMode::Configure),
            Self::ConnectPrompt => Some(provider::SetupMode::ConnectPrompt),
            Self::Remove => None,
        }
    }
}

/// The kind of host validation problem for one property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    MissingRequired,
    InvalidType,
    OutOfBounds,
    NotAChoice,
    UnknownProperty,
}

/// One validation problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyProblem {
    pub key: String,
    pub kind: ProblemKind,
    /// Human-readable, not contractual; tests assert `key`/`kind`.
    pub message: String,
}

impl PropertyProblem {
    pub fn new(key: impl Into<String>, kind: ProblemKind, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind,
            message: message.into(),
        }
    }
}

/// The completed values and the required keys still unset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub values: BTreeMap<String, String>,
    pub missing_required: Vec<String>,
}

impl Completion {
    pub fn is_complete(&self) -> bool {
        self.missing_required.is_empty()
    }
}

/// What a dialog returns for one invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogOutcome {
    Submit {
        dsn: Option<String>,
        values: BTreeMap<String, String>,
    },
    Cancel,
}

/// Everything a dialog needs to render one invocation.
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
    /// `SQL_DRIVER_COMPLETE_REQUIRED`: non-required controls are disabled.
    pub required_only: bool,
    /// Schema property keys that stay editable under `required_only`.
    pub editable_keys: Vec<String>,
}

/// The only UI seam; the generic dialog and the headless script implement it.
pub trait SetupDialog {
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome;
}

/// A headless dialog driven by a fixed list of responses.
pub struct ScriptedDialog {
    responses: VecDeque<DialogOutcome>,
    observed: Vec<DialogPlan>,
}

impl ScriptedDialog {
    pub fn new(responses: impl IntoIterator<Item = DialogOutcome>) -> Self {
        Self {
            responses: responses.into_iter().collect(),
            observed: Vec::new(),
        }
    }

    /// The plans passed to `run`, in order.
    pub fn observed(&self) -> &[DialogPlan] {
        &self.observed
    }

    pub fn remaining(&self) -> usize {
        self.responses.len()
    }
}

impl SetupDialog for ScriptedDialog {
    /// Pops the next response; an empty script cancels.
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome {
        self.observed.push(plan.clone());
        self.responses.pop_front().unwrap_or(DialogOutcome::Cancel)
    }
}

/// Test seam: the headless dialog the connect-prompt path uses instead of the
/// built-in Win32 dialog. Production never installs one.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_DIALOG: Mutex<Option<ScriptedDialog>> = Mutex::new(None);

/// Install the scripted dialog for the next connect prompt.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_dialog(dialog: ScriptedDialog) {
    *SCRIPTED_DIALOG.lock_recover() = Some(dialog);
}

/// Remove and return the installed scripted dialog, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_dialog() -> Option<ScriptedDialog> {
    SCRIPTED_DIALOG.lock_recover().take()
}

/// The host-owned operation a confirmation guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Overwrite,
    Remove,
}

/// The confirmation seam; the Win32 message box and the headless script
/// implement it. `true` accepts the operation, `false` cancels it.
pub trait SetupConfirm {
    fn confirm(&mut self, what: Confirmation, dsn: &str) -> bool;
}

/// A headless confirmer driven by a fixed list of answers.
pub struct ScriptedConfirm {
    answers: VecDeque<bool>,
    observed: Vec<(Confirmation, String)>,
}

impl ScriptedConfirm {
    pub fn new(answers: impl IntoIterator<Item = bool>) -> Self {
        Self {
            answers: answers.into_iter().collect(),
            observed: Vec::new(),
        }
    }

    /// The confirmations requested, in order.
    pub fn observed(&self) -> &[(Confirmation, String)] {
        &self.observed
    }
}

impl SetupConfirm for ScriptedConfirm {
    /// Pops the next answer; an empty script declines.
    fn confirm(&mut self, what: Confirmation, dsn: &str) -> bool {
        self.observed.push((what, dsn.to_owned()));
        self.answers.pop_front().unwrap_or(false)
    }
}

/// Options for one [`SetupEngine::run`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOptions {
    pub mode: Mode,
    pub scope: registry::Scope,
    pub dsn: Option<String>,
    pub explicit: BTreeMap<String, String>,
    pub hwnd: Option<String>,
    /// `SQL_DRIVER_COMPLETE_REQUIRED`: only required controls are editable.
    pub required_only: bool,
    /// Schema property keys that stay editable under `required_only`.
    pub editable_keys: Vec<String>,
    /// Values removed from the prefill before the dialog opens.
    pub clear_keys: Vec<String>,
}

impl RunOptions {
    pub fn new(mode: Mode, scope: registry::Scope) -> Self {
        Self {
            mode,
            scope,
            dsn: None,
            explicit: BTreeMap::new(),
            hwnd: None,
            required_only: false,
            editable_keys: Vec::new(),
            clear_keys: Vec::new(),
        }
    }
}

/// The result of a successful [`SetupEngine::run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Saved {
        dsn: String,
        /// Persisted, secrets/blank/unknown dropped.
        values: BTreeMap<String, String>,
        diagnostics: Vec<provider::SetupDiagnostic>,
    },
    Removed {
        dsn: String,
        existed: bool,
    },
    Connected {
        /// Includes secrets; never persisted.
        values: BTreeMap<String, String>,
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

/// A setup engine failure that is not a user-visible outcome.
#[derive(Debug, Error)]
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

/// A schema, its raw JSON, the driver description, and an optional provider.
pub struct SetupEngine {
    schema: schema::Schema,
    schema_json: serde_json::Value,
    driver: String,
    provider: Option<provider::SetupProvider>,
}

/// A validated provider answer: an optional add name, the completed values,
/// and the provider diagnostics.
struct ProviderAnswer {
    dsn: Option<String>,
    values: BTreeMap<String, String>,
    diagnostics: Vec<provider::SetupDiagnostic>,
}

impl SetupEngine {
    /// Load the schema and provider from `config`.
    pub fn from_config(
        driver: impl Into<String>,
        config: &config::DriverConfig,
    ) -> Result<Self, EngineError> {
        let driver = driver.into();
        let driver = driver.trim();
        if driver.is_empty() {
            return Err(EngineError::EmptyDriver);
        }

        let path = match &config.setup_schema {
            Some(path) if !path.as_os_str().is_empty() => path.clone(),
            _ => return Err(EngineError::MissingSchema),
        };
        if !path.is_absolute() {
            return Err(EngineError::SchemaNotAbsolute { path });
        }

        let bytes = read_bounded(&path)?;
        let schema = schema::Schema::parse_bytes(&bytes)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|error| EngineError::Schema(schema::SchemaError::Encoding(error)))?;
        let schema_json = serde_json::from_str(text)
            .map_err(|error| EngineError::Schema(schema::SchemaError::Json(error)))?;

        let provider = provider::SetupProvider::from_config(config)?;
        Ok(Self {
            schema,
            schema_json,
            driver: driver.to_owned(),
            provider,
        })
    }

    /// Parse and validate `text`, retaining the raw JSON for provider requests.
    pub fn from_schema_text(
        driver: impl Into<String>,
        text: &str,
        provider: Option<provider::SetupProvider>,
    ) -> Result<Self, EngineError> {
        let driver = driver.into();
        let driver = driver.trim();
        if driver.is_empty() {
            return Err(EngineError::EmptyDriver);
        }

        let schema = schema::Schema::parse(text)?;
        let schema_json = serde_json::from_str(text)
            .map_err(|error| EngineError::Schema(schema::SchemaError::Json(error)))?;
        Ok(Self {
            schema,
            schema_json,
            driver: driver.to_owned(),
            provider,
        })
    }

    pub fn schema(&self) -> &schema::Schema {
        &self.schema
    }

    pub fn schema_json(&self) -> &serde_json::Value {
        &self.schema_json
    }

    pub fn driver(&self) -> &str {
        &self.driver
    }

    pub fn provider(&self) -> Option<&provider::SetupProvider> {
        self.provider.as_ref()
    }

    /// Defaults, then registry values except in `Add`, then explicit values.
    pub fn prefill(
        &self,
        mode: Mode,
        registry_values: &BTreeMap<String, String>,
        explicit: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut values = self.defaults();
        if mode != Mode::Add {
            self.overlay(&mut values, registry_values);
        }
        self.overlay(&mut values, explicit);
        values
    }

    /// Insert every missing default and report required keys still unset.
    pub fn complete(&self, values: &BTreeMap<String, String>) -> Completion {
        self.complete_with_cleared(values, &[])
    }

    /// As [`Self::complete`], but defaults for `clear_keys` are never restored.
    fn complete_with_cleared(
        &self,
        values: &BTreeMap<String, String>,
        clear_keys: &[String],
    ) -> Completion {
        let mut completed = values.clone();
        self.remove_ui_only(&mut completed);
        for property in self.properties() {
            if property.is_ui_only()
                || clear_keys
                    .iter()
                    .any(|key| key.eq_ignore_ascii_case(&property.key))
            {
                continue;
            }
            if lookup(&completed, &property.key).is_none()
                && let Some(default) = &property.default
            {
                completed.insert(property.key.clone(), render(default));
            }
        }

        let mut missing_required = Vec::new();
        for property in self.properties() {
            if property.is_ui_only() || !property.required {
                continue;
            }
            match lookup(&completed, &property.key) {
                Some(value) if !is_blank(value) => {}
                _ => missing_required.push(property.key.clone()),
            }
        }

        Completion {
            values: completed,
            missing_required,
        }
    }

    /// Validate declared properties in document order, then unknown keys.
    pub fn validate(&self, values: &BTreeMap<String, String>) -> Vec<PropertyProblem> {
        validate_values(&self.schema, values)
    }

    /// Secret keys in document order, then `PWD` when not already declared.
    pub fn secret_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .properties()
            .filter(|property| property.is_secret())
            .map(|property| property.key.clone())
            .collect();
        if !keys.iter().any(|key| schema::is_password_key(key)) {
            keys.push(PWD_KEY.to_owned());
        }
        keys
    }

    /// Non-secret, non-blank declared values keyed by the schema's spelling.
    pub fn persistable_values(
        &self,
        values: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut persisted = BTreeMap::new();
        for property in self.properties() {
            if property.is_ui_only()
                || property.is_secret()
                || schema::is_password_property(property)
            {
                continue;
            }
            if let Some(value) = lookup(values, &property.key)
                && !is_blank(value)
            {
                persisted.insert(property.key.clone(), value.to_owned());
            }
        }
        persisted
    }

    /// The provider request for a dialog mode, or `None` for remove.
    #[allow(clippy::too_many_arguments)]
    pub fn provider_request(
        &self,
        mode: Mode,
        dsn: Option<&str>,
        scope: registry::Scope,
        hwnd: Option<&str>,
        values: &BTreeMap<String, String>,
        retry: Option<provider::SetupRetry>,
        required_only: bool,
        editable_keys: &[String],
    ) -> Option<provider::SetupRequest> {
        let provider_mode = mode.provider_mode()?;
        let mut request = provider::SetupRequest::new(
            provider_mode,
            self.driver.clone(),
            self.schema_json.clone(),
        );
        request.dsn = dsn.map(str::to_owned);
        request.scope = provider_scope(scope);
        request.hwnd = hwnd.map(str::to_owned);
        request.values = self.without_ui_only(values);
        request.secret_keys = self.secret_keys();
        // The provider owns the live test in its own UI; the flag tells it the
        // host would offer Test in the generic dialog.
        request.flags.test = true;
        request.flags.required_only = required_only;
        request.flags.editable_keys = editable_keys.to_vec();
        request.retry = retry;
        Some(request)
    }

    /// The dialog plan for a dialog mode, or `None` for remove.
    ///
    /// `values` is the already-prefilled value set; the engine returns it
    /// unchanged for the dialog to edit.
    pub fn dialog_plan(
        &self,
        mode: Mode,
        dsn: Option<&str>,
        scope: registry::Scope,
        values: &BTreeMap<String, String>,
        required_only: bool,
        editable_keys: &[String],
    ) -> Option<DialogPlan> {
        let mut policy = mode.policy();
        if !policy.dialog {
            return None;
        }
        // A supplied non-empty DSN is displayed read-only for an Add and a
        // Connect prompt. An Add without one keeps the editable field so the
        // generic dialog can collect the name; a Connect prompt without one
        // keeps the name row absent.
        if matches!(mode, Mode::Add | Mode::ConnectPrompt)
            && dsn.is_some_and(|name| !name.is_empty())
        {
            policy.name_field = NameField::ReadOnly;
        }
        Some(DialogPlan {
            mode,
            policy,
            driver: self.driver.clone(),
            dsn: dsn.map(str::to_owned),
            scope: provider_scope(scope),
            schema: self.schema.clone(),
            values: values.clone(),
            secret_keys: self.secret_keys(),
            required_only,
            editable_keys: editable_keys.to_vec(),
        })
    }

    /// The mutating entrypoint with no confirmation and no enumeration
    /// service: a provider `enumerate` action is answered as unsupported.
    pub fn run(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
    ) -> Result<Outcome, EngineError> {
        self.run_with_enumerator(ini, options, dialog, &mut UnsupportedEnumerator)
    }

    /// As `run`, with the host's enumeration service for a provider
    /// `enumerate` action.
    pub fn run_with_enumerator(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Outcome, EngineError> {
        self.run_inner(ini, options, dialog, None, enumerator)
    }

    /// As `run`, plus the host-owned overwrite confirmation for add and the
    /// host's enumeration service.
    ///
    /// Configure and connect-prompt never confirm, and remove is host-owned and
    /// stays in the request path. An add confirms only after the final name is
    /// known and the candidate passes validation, so the user is never asked to
    /// overwrite a name that would then fail.
    pub fn run_with_confirm(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
        confirm: Option<&mut dyn SetupConfirm>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Outcome, EngineError> {
        self.run_inner(ini, options, dialog, confirm, enumerator)
    }

    fn run_inner(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        mut dialog: Option<&mut dyn SetupDialog>,
        confirm: Option<&mut dyn SetupConfirm>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Outcome, EngineError> {
        let mode = options.mode;
        let requested = options.dsn.as_deref().unwrap_or("");

        // The generic dialog is the only UI that can collect a missing add name;
        // a provider request, a headless run, and every other mode require it.
        let generic_dialog = dialog.is_some() && self.provider.is_none();
        let name_required = match mode {
            Mode::Add => !generic_dialog,
            Mode::Configure | Mode::Remove => true,
            Mode::ConnectPrompt => false,
        };
        if (name_required || !requested.is_empty())
            && let Err(source) = dsn::validate_dsn_name(requested)
        {
            return Ok(Outcome::InvalidDsn {
                name: requested.to_owned(),
                source,
            });
        }

        if mode == Mode::Remove {
            let existed = ini.remove_dsn(options.scope, requested)?;
            return Ok(Outcome::Removed {
                dsn: requested.to_owned(),
                existed,
            });
        }

        let Some(prefilled) = self.resolve_prefill(ini, options, mode, requested)? else {
            return Ok(Outcome::DsnNotFound {
                dsn: requested.to_owned(),
            });
        };

        let mut final_name = requested.to_owned();
        let candidate;
        let diagnostics;

        if let Some(provider) = self.provider.as_ref() {
            let Some(answer) =
                self.run_provider(provider, mode, options, requested, prefilled, enumerator)?
            else {
                return Ok(Outcome::Cancelled);
            };
            if let Some(dsn) = answer.dsn {
                final_name = dsn;
            }
            candidate = answer.values;
            diagnostics = answer.diagnostics;
        } else if let Some(dialog) = dialog.as_mut() {
            let Some(plan) = self.dialog_plan(
                mode,
                options.dsn.as_deref(),
                options.scope,
                &prefilled,
                options.required_only,
                &options.editable_keys,
            ) else {
                unreachable!("a dialog mode always builds a dialog plan");
            };
            match dialog.run(&plan) {
                DialogOutcome::Cancel => return Ok(Outcome::Cancelled),
                DialogOutcome::Submit {
                    dsn: submitted,
                    values,
                } => {
                    if mode == Mode::Add
                        && requested.is_empty()
                        && let Some(dsn) = submitted
                    {
                        final_name = dsn;
                    }
                    candidate = values;
                    diagnostics = Vec::new();
                }
            }
        } else {
            candidate = prefilled;
            diagnostics = Vec::new();
        }

        self.finish(ini, options, final_name, &candidate, diagnostics, confirm)
    }

    /// Validate the final name and candidate, run the add overwrite
    /// confirmation, and persist or report the terminal outcome.
    fn finish(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        final_name: String,
        candidate: &BTreeMap<String, String>,
        diagnostics: Vec<provider::SetupDiagnostic>,
        confirm: Option<&mut dyn SetupConfirm>,
    ) -> Result<Outcome, EngineError> {
        let mode = options.mode;
        if mode == Mode::Add
            && let Err(source) = dsn::validate_dsn_name(&final_name)
        {
            return Ok(Outcome::InvalidDsn {
                name: final_name,
                source,
            });
        }

        let completed = self.complete_with_cleared(candidate, &options.clear_keys);
        let problems = self.validate(&completed.values);
        if !problems.is_empty() {
            return Ok(Outcome::Invalid { problems });
        }
        let candidate = completed.values;

        if mode == Mode::Add
            && let Some(confirmer) = confirm
            && ini.read_dsn_in(options.scope, &final_name)?.is_some()
            && !confirmer.confirm(Confirmation::Overwrite, &final_name)
        {
            return Ok(Outcome::Cancelled);
        }

        match mode {
            Mode::ConnectPrompt => Ok(Outcome::Connected {
                values: candidate,
                diagnostics,
            }),
            Mode::Add | Mode::Configure => {
                let persisted = self.persistable_values(&candidate);
                ini.write_dsn(options.scope, &final_name, self.driver(), &persisted)?;
                Ok(Outcome::Saved {
                    dsn: final_name,
                    values: persisted,
                    diagnostics,
                })
            }
            Mode::Remove => unreachable!("remove returns before the terminal action"),
        }
    }

    /// The registry prefill for a non-remove mode, or `None` when a configure
    /// request names a DSN the registry does not hold.
    fn resolve_prefill(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        mode: Mode,
        requested: &str,
    ) -> Result<Option<BTreeMap<String, String>>, EngineError> {
        let registry_values = clear_values(
            match mode {
                Mode::Add => BTreeMap::new(),
                Mode::Configure => {
                    let Some(entry) = ini.read_dsn_in(options.scope, requested)? else {
                        return Ok(None);
                    };
                    entry_values(&entry)
                }
                Mode::ConnectPrompt => {
                    if requested.is_empty() {
                        BTreeMap::new()
                    } else {
                        ini.read_dsn(requested)?
                            .map(|entry| entry_values(&entry))
                            .unwrap_or_default()
                    }
                }
                Mode::Remove => unreachable!("remove returns before the registry prefill"),
            },
            &options.clear_keys,
        );
        let explicit = clear_values(options.explicit.clone(), &options.clear_keys);

        let mut prefilled = self.prefill(mode, &registry_values, &explicit);
        for key in &options.clear_keys {
            if let Some(property) = self.schema.property(key) {
                prefilled.insert(property.key.clone(), String::new());
            }
        }
        Ok(Some(prefilled))
    }

    /// The provider round-trip loop with one retry on a rejected answer, or
    /// `None` when the provider cancels.
    fn run_provider(
        &self,
        provider: &provider::SetupProvider,
        mode: Mode,
        options: &RunOptions,
        requested: &str,
        mut values: BTreeMap<String, String>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Option<ProviderAnswer>, EngineError> {
        let mut dsn = None;
        let mut retry: Option<provider::SetupRetry> = None;
        let mut enumeration: Option<provider::EnumerationResult> = None;
        let mut round_trips = 0usize;
        loop {
            let Some(mut request) = self.provider_request(
                mode,
                options.dsn.as_deref(),
                options.scope,
                options.hwnd.as_deref(),
                &values,
                retry.clone(),
                options.required_only,
                &options.editable_keys,
            ) else {
                unreachable!("a dialog mode always builds a provider request");
            };
            request.enumeration = enumeration.clone();
            let response = provider.invoke(&request)?;

            match response.action {
                provider::SetupAction::Cancel => return Ok(None),
                provider::SetupAction::Enumerate => {
                    let action = response.enumeration.ok_or(EngineError::Provider(
                        provider::ProviderError::EnumerateAction,
                    ))?;
                    let scope = enumerate_scope(&action.scope).ok_or(EngineError::Provider(
                        provider::ProviderError::EnumerateAction,
                    ))?;
                    if round_trips >= ENUMERATE_ROUND_TRIP_LIMIT {
                        return Err(EngineError::Provider(
                            provider::ProviderError::EnumerateLimit,
                        ));
                    }
                    let request = EnumerateRequest {
                        driver: self.driver.clone(),
                        values: self.without_ui_only(&values),
                        secret_keys: self.secret_keys(),
                        scope,
                    };
                    let outcome = enumerator.enumerate(&request);
                    enumeration = Some(enumeration_result(&action.scope, outcome));
                    round_trips += 1;
                    // An enumerate action is not a rejected answer, so the
                    // retry budget and values are untouched.
                    continue;
                }
                provider::SetupAction::Ok => enumeration = None,
            }

            let completed = self.complete_with_cleared(&response.values, &options.clear_keys);
            let problems = self.validate(&completed.values);
            if problems.is_empty() {
                if mode == Mode::Add
                    && requested.is_empty()
                    && let Some(response_dsn) = response.dsn
                {
                    dsn = Some(response_dsn);
                }
                return Ok(Some(ProviderAnswer {
                    dsn,
                    values: completed.values,
                    diagnostics: response.diagnostics,
                }));
            }
            if retry.is_some() {
                return Err(EngineError::ProviderInvalid { problems });
            }
            values = completed.values;
            retry = Some(provider_retry(&problems));
        }
    }

    fn properties(&self) -> impl Iterator<Item = &schema::Property> {
        self.schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
    }

    fn without_ui_only(&self, values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut filtered = values.clone();
        self.remove_ui_only(&mut filtered);
        filtered
    }

    fn remove_ui_only(&self, values: &mut BTreeMap<String, String>) {
        let keys: Vec<String> = self
            .properties()
            .filter(|property| property.is_ui_only())
            .map(|property| property.key.clone())
            .collect();
        values.retain(|key, _| !keys.iter().any(|ui_key| key.eq_ignore_ascii_case(ui_key)));
    }

    fn defaults(&self) -> BTreeMap<String, String> {
        let mut values = BTreeMap::new();
        for property in self.properties() {
            if let Some(default) = &property.default {
                values.insert(property.key.clone(), render(default));
            }
        }
        values
    }

    fn overlay(&self, values: &mut BTreeMap<String, String>, source: &BTreeMap<String, String>) {
        for property in self.properties() {
            if let Some(value) = lookup(source, &property.key) {
                values.insert(property.key.clone(), value.to_owned());
            }
        }
    }
}

/// The enumerator behind `run` and `run_with_confirm`: no host service is
/// supplied, so every scope is unsupported and no probe runs.
struct UnsupportedEnumerator;

impl Enumerator for UnsupportedEnumerator {
    fn enumerate(&mut self, _request: &EnumerateRequest) -> EnumerateOutcome {
        EnumerateOutcome::Unsupported
    }
}

/// The scope a provider's `enumerate` action names, or `None` for an unknown
/// string (a malformed action).
fn enumerate_scope(scope: &str) -> Option<EnumerateScope> {
    match scope {
        "databases" => Some(EnumerateScope::Databases),
        "schemas" => Some(EnumerateScope::Schemas),
        _ => None,
    }
}

/// The result the provider sees on the re-invocation request.
fn enumeration_result(scope: &str, outcome: EnumerateOutcome) -> provider::EnumerationResult {
    match outcome {
        EnumerateOutcome::Unsupported => provider::EnumerationResult {
            supported: false,
            scope: scope.to_owned(),
            names: Vec::new(),
            truncated: false,
            diagnostics: Vec::new(),
        },
        EnumerateOutcome::Enumerated { names, truncated } => provider::EnumerationResult {
            supported: true,
            scope: scope.to_owned(),
            names,
            truncated,
            diagnostics: Vec::new(),
        },
        EnumerateOutcome::Failed { sql_state, message } => provider::EnumerationResult {
            supported: true,
            scope: scope.to_owned(),
            names: Vec::new(),
            truncated: false,
            diagnostics: vec![provider::SetupDiagnostic {
                severity: "error".to_owned(),
                message: match sql_state {
                    Some(state) => format!("{state}: {message}"),
                    None => message,
                },
            }],
        },
    }
}

/// Validate declared properties in schema order, then unknown keys. The dialog
/// model and the engine share this function, so a value the dialog accepts is
/// exactly a value the engine persists.
pub fn validate_values(
    schema: &schema::Schema,
    values: &BTreeMap<String, String>,
) -> Vec<PropertyProblem> {
    let mut problems = Vec::new();
    let properties = schema.groups.iter().flat_map(|group| &group.properties);
    for property in properties {
        if property.is_ui_only() {
            continue;
        }
        let Some(value) = lookup(values, &property.key) else {
            if property.required {
                problems.push(PropertyProblem::new(
                    &property.key,
                    ProblemKind::MissingRequired,
                    format!("{} is required", property.key),
                ));
            }
            continue;
        };

        if is_blank(value) {
            if property.required {
                problems.push(PropertyProblem::new(
                    &property.key,
                    ProblemKind::MissingRequired,
                    format!("{} is required", property.key),
                ));
            }
            continue;
        }

        let kind = match property.kind {
            schema::PropertyType::Int => match value.trim().parse::<i64>() {
                Err(_) => Some(ProblemKind::InvalidType),
                Ok(parsed)
                    if property.min.is_some_and(|min| parsed < min)
                        || property.max.is_some_and(|max| parsed > max) =>
                {
                    Some(ProblemKind::OutOfBounds)
                }
                Ok(_) => None,
            },
            schema::PropertyType::Bool => {
                let trimmed = value.trim();
                if trimmed.eq_ignore_ascii_case("true") || trimmed.eq_ignore_ascii_case("false") {
                    None
                } else {
                    Some(ProblemKind::InvalidType)
                }
            }
            schema::PropertyType::Enum => {
                if property.choices.iter().any(|choice| choice == value) {
                    None
                } else {
                    Some(ProblemKind::NotAChoice)
                }
            }
            schema::PropertyType::String
            | schema::PropertyType::Path
            | schema::PropertyType::Password => None,
        };
        if let Some(kind) = kind {
            problems.push(PropertyProblem::new(
                &property.key,
                kind,
                format!("{} has an invalid value", property.key),
            ));
        }
    }

    for key in values.keys() {
        if schema.property(key).is_none() {
            problems.push(PropertyProblem::new(
                key,
                ProblemKind::UnknownProperty,
                format!("{key} is not a declared property"),
            ));
        }
    }

    problems
}

/// The one retry descriptor for a rejected provider answer.
pub fn provider_retry(problems: &[PropertyProblem]) -> provider::SetupRetry {
    let reason = if problems
        .iter()
        .all(|problem| problem.kind == ProblemKind::MissingRequired)
    {
        "missing_required"
    } else {
        "invalid_values"
    };

    let mut keys: Vec<String> = Vec::new();
    for problem in problems {
        if !keys
            .iter()
            .any(|key| key.eq_ignore_ascii_case(&problem.key))
        {
            keys.push(problem.key.clone());
        }
    }

    provider::SetupRetry {
        reason: reason.to_owned(),
        keys,
    }
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, EngineError> {
    let file = std::fs::File::open(path).map_err(|source| EngineError::SchemaIo {
        path: path.to_owned(),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take(schema::MAX_SCHEMA_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| EngineError::SchemaIo {
            path: path.to_owned(),
            source,
        })?;
    Ok(bytes)
}

fn provider_scope(scope: registry::Scope) -> provider::SetupScope {
    match scope {
        registry::Scope::User => provider::SetupScope::User,
        registry::Scope::System => provider::SetupScope::System,
    }
}

fn entry_values(entry: &registry::DsnEntry) -> BTreeMap<String, String> {
    entry
        .values()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn clear_values(
    mut values: BTreeMap<String, String>,
    clear_keys: &[String],
) -> BTreeMap<String, String> {
    values.retain(|key, _| {
        !clear_keys
            .iter()
            .any(|cleared| cleared.eq_ignore_ascii_case(key))
    });
    values
}

fn lookup<'a>(values: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.as_str())
}

fn render(value: &schema::PropertyValue) -> String {
    match value {
        schema::PropertyValue::String(value) => value.clone(),
        schema::PropertyValue::Int(value) => value.to_string(),
        schema::PropertyValue::Bool(value) => value.to_string(),
    }
}

fn is_blank(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t'))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::error::PlatformError;
    use crate::platform::registry as platform_registry;
    use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};

    const SCHEMA: &str = r#"{
      "version": 1,
      "groups": [
        {
          "name": "Connection",
          "properties": [
            {"key": "Server", "label": "Server", "type": "string", "required": true},
            {"key": "Port", "label": "Port", "type": "int", "default": 1433, "min": 1, "max": 65535},
            {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
            {"key": "Authentication", "label": "Authentication", "type": "enum", "choices": ["sql", "windows"], "default": "sql"},
            {"key": "Token", "label": "Token", "type": "string", "secret": true},
            {"key": "PWD", "label": "Password", "type": "password"}
          ]
        }
      ]
    }"#;

    const COMPLETE_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "G",
        "properties": [
          {"key": "Alpha", "label": "Alpha", "type": "string", "required": true},
          {"key": "Port", "label": "Port", "type": "int", "default": 1433},
          {"key": "Encrypt", "label": "Encrypt", "type": "bool", "default": true},
          {"key": "Beta", "label": "Beta", "type": "string", "required": true}
        ]
      }]
    }"#;

    const SECRET_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "G",
        "properties": [
          {"key": "Password", "label": "Password", "type": "password"},
          {"key": "Token", "label": "Token", "type": "string", "secret": true}
        ]
      }]
    }"#;

    const DECLARED_PWD_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "G",
        "properties": [{"key": "pwd", "label": "Password", "type": "password"}]
      }]
    }"#;

    const PERSIST_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "G",
        "properties": [
          {"key": "Server", "label": "Server", "type": "string"},
          {"key": "Password", "label": "Password", "type": "password"},
          {"key": "Token", "label": "Token", "type": "string", "secret": true},
          {"key": "PWD", "label": "PWD", "type": "string"},
          {"key": "Note", "label": "Note", "type": "string"}
        ]
      }]
    }"#;

    const UI_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "G",
        "properties": [
          {"key": "Server", "label": "Server", "type": "string", "required": true},
          {"key": "AuthType", "label": "Authentication", "type": "enum", "choices": ["Anonymous", "OAuth"], "default": "Anonymous", "ui": "auth"},
          {"key": "UID", "label": "User", "type": "string"}
        ]
      }]
    }"#;

    /// Clears or sets [`ODBCINI_ROOT_ENV`] and restores the previous value.
    struct EnvGuard {
        previous: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(value: &str) -> Self {
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: setup tests run serially (--test-threads=1).
            unsafe { std::env::set_var(ODBCINI_ROOT_ENV, value) };
            Self { previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
        }
    }

    /// A unique `HKCU\SOFTWARE\FlexOdbcTests\setup-engine-...` tree.
    struct TestRoot(String);

    impl TestRoot {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            Self(format!(
                r"SOFTWARE\FlexOdbcTests\setup-engine-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            platform_registry::delete(platform_registry::Root::CurrentUser, &self.0).unwrap_or(());
        }
    }

    fn fixture() -> (OdbcIni, TestRoot, EnvGuard) {
        let root = TestRoot::new();
        let env = EnvGuard::set(&root.0);
        let ini = OdbcIni::from_env();
        (ini, root, env)
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn engine() -> SetupEngine {
        SetupEngine::from_schema_text("Sample Driver", SCHEMA, None).expect("schema")
    }

    fn engine_with(text: &str) -> SetupEngine {
        SetupEngine::from_schema_text("Sample Driver", text, None).expect("schema")
    }

    fn config_with(
        schema_path: Option<PathBuf>,
        provider_command: Option<&str>,
    ) -> config::DriverConfig {
        config::DriverConfig {
            protocol_type: "protobuf".to_owned(),
            transport_endpoint: Some(
                crate::transport::TransportEndpoint::parse("https://127.0.0.1:443")
                    .expect("valid endpoint"),
            ),
            transport_idle_timeout: None,
            transport_max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            grpc_auth: Default::default(),
            setup_schema: schema_path,
            setup_provider: provider_command.map(str::to_owned),
            setup_provider_sha256: None,
            info_overrides: Vec::new(),
            sidecar_launch_executable: None,
            sidecar_launch_args: None,
            sidecar_launch_timeout: None,
            sidecar_idle_timeout: None,
            sidecar_launch_sha256: None,
            sql_dialect: crate::odbc::sql_normalize::SqlDialect::Tsql,
            trace_file: None,
            trace_max_bytes: crate::trace::DEFAULT_TRACE_MAX_BYTES,
            driver_key: String::new(),
        }
    }

    fn problems(engine: &SetupEngine, pairs: &[(&str, &str)]) -> Vec<PropertyProblem> {
        engine.validate(&values(pairs))
    }

    fn assert_problem(problems: &[PropertyProblem], key: &str, kind: ProblemKind) {
        let found = problems
            .iter()
            .find(|problem| problem.key.eq_ignore_ascii_case(key))
            .unwrap_or_else(|| panic!("no problem for {key}: {problems:?}"));
        assert_eq!(found.kind, kind, "{key}: {found:?}");
    }

    #[test]
    fn mode_policy_is_frozen_and_provider_modes_map() {
        assert_eq!(
            Mode::Add.policy(),
            ModePolicy {
                name_field: NameField::Editable,
                terminal_action: TerminalAction::Save,
                dialog: true,
                writes_registry: true,
            }
        );
        assert_eq!(
            Mode::Configure.policy(),
            ModePolicy {
                name_field: NameField::ReadOnly,
                terminal_action: TerminalAction::Save,
                dialog: true,
                writes_registry: true,
            }
        );
        assert_eq!(
            Mode::Remove.policy(),
            ModePolicy {
                name_field: NameField::ReadOnly,
                terminal_action: TerminalAction::Remove,
                dialog: false,
                writes_registry: true,
            }
        );
        assert_eq!(
            Mode::ConnectPrompt.policy(),
            ModePolicy {
                name_field: NameField::Absent,
                terminal_action: TerminalAction::Connect,
                dialog: true,
                writes_registry: false,
            }
        );

        assert_eq!(Mode::Remove.provider_mode(), None);
        assert_eq!(Mode::Add.provider_mode(), Some(provider::SetupMode::Add));
        assert_eq!(
            Mode::Configure.provider_mode(),
            Some(provider::SetupMode::Configure)
        );
        assert_eq!(
            Mode::ConnectPrompt.provider_mode(),
            Some(provider::SetupMode::ConnectPrompt)
        );
    }

    #[test]
    fn from_schema_text_trims_the_driver_and_keeps_raw_json() {
        let engine =
            SetupEngine::from_schema_text("  Sample Driver  ", SCHEMA, None).expect("schema");
        assert_eq!(engine.driver(), "Sample Driver");
        assert_eq!(
            engine.schema_json(),
            &serde_json::from_str::<serde_json::Value>(SCHEMA).expect("json")
        );
        assert_eq!(engine.schema().version, 1);
        assert!(engine.provider().is_none());

        for driver in ["", "   "] {
            assert!(matches!(
                SetupEngine::from_schema_text(driver, SCHEMA, None),
                Err(EngineError::EmptyDriver)
            ));
        }
    }

    #[test]
    fn from_config_reports_missing_and_relative_schema_paths() {
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(None, None)),
            Err(EngineError::MissingSchema)
        ));
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(Some(PathBuf::new()), None)),
            Err(EngineError::MissingSchema)
        ));
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(Some(PathBuf::from("schema.json")), None)),
            Err(EngineError::SchemaNotAbsolute { .. })
        ));
        assert!(matches!(
            SetupEngine::from_config(
                "D",
                &config_with(Some(PathBuf::from("C:schema.json")), None)
            ),
            Err(EngineError::SchemaNotAbsolute { .. })
        ));

        let directory = tempfile::tempdir().expect("tempdir");
        let absent = directory.path().join("absent.json");
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(Some(absent), None)),
            Err(EngineError::SchemaIo { .. })
        ));
    }

    #[test]
    fn from_config_loads_a_bounded_schema_and_provider() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("schema.json");
        std::fs::write(&path, SCHEMA).expect("write schema");

        let engine =
            SetupEngine::from_config(" Sample Driver ", &config_with(Some(path.clone()), None))
                .expect("load");
        assert_eq!(engine.driver(), "Sample Driver");
        assert_eq!(engine.schema().groups.len(), 1);
        assert!(engine.provider().is_none());

        let too_large = directory.path().join("too-large.json");
        std::fs::write(&too_large, " ".repeat(schema::MAX_SCHEMA_BYTES + 1)).expect("write");
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(Some(too_large), None)),
            Err(EngineError::Schema(schema::SchemaError::TooLarge { .. }))
        ));

        let not_utf8 = directory.path().join("not-utf8.json");
        std::fs::write(&not_utf8, [0xffu8, 0xfe]).expect("write");
        assert!(matches!(
            SetupEngine::from_config("D", &config_with(Some(not_utf8), None)),
            Err(EngineError::Schema(schema::SchemaError::Encoding(_)))
        ));

        assert!(matches!(
            SetupEngine::from_config(
                "D",
                &config_with(Some(path), Some(r"relative\provider.exe"))
            ),
            Err(EngineError::Provider(provider::ProviderError::Command(
                PlatformError::ProgramNotAbsolute { .. }
            )))
        ));
    }

    #[test]
    fn complete_inserts_defaults_and_reports_required() {
        let engine = engine_with(COMPLETE_SCHEMA);

        let completion = engine.complete(&BTreeMap::new());
        assert_eq!(
            completion.values.get("Port").map(String::as_str),
            Some("1433")
        );
        assert_eq!(
            completion.values.get("Encrypt").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            completion.missing_required,
            vec!["Alpha".to_owned(), "Beta".to_owned()]
        );
        assert!(!completion.is_complete());

        let existing = values(&[("port", "9999"), ("Alpha", "a"), ("Beta", "b")]);
        let completion = engine.complete(&existing);
        assert_eq!(
            completion.values.get("port").map(String::as_str),
            Some("9999")
        );
        assert!(!completion.values.contains_key("Port"));
        assert!(completion.is_complete());

        let blank = engine.complete(&values(&[("Alpha", " \t"), ("Beta", "b")]));
        assert_eq!(blank.missing_required, vec!["Alpha".to_owned()]);
    }

    #[test]
    fn validate_reports_each_problem_kind() {
        let engine = engine();

        let unknown = problems(&engine, &[("Server", "db"), ("Extra", "x")]);
        assert_eq!(unknown.len(), 1);
        assert_problem(&unknown, "Extra", ProblemKind::UnknownProperty);

        let missing = problems(&engine, &[]);
        assert_eq!(missing.len(), 1);
        assert_problem(&missing, "Server", ProblemKind::MissingRequired);

        let invalid_int = problems(&engine, &[("Server", "db"), ("Port", "abc")]);
        assert_problem(&invalid_int, "Port", ProblemKind::InvalidType);

        let invalid_bool = problems(&engine, &[("Server", "db"), ("Encrypt", "maybe")]);
        assert_problem(&invalid_bool, "Encrypt", ProblemKind::InvalidType);

        let out_of_bounds = problems(&engine, &[("Server", "db"), ("Port", "70000")]);
        assert_problem(&out_of_bounds, "Port", ProblemKind::OutOfBounds);

        let not_a_choice = problems(&engine, &[("Server", "db"), ("Authentication", "SQL")]);
        assert_problem(&not_a_choice, "Authentication", ProblemKind::NotAChoice);

        assert!(problems(&engine, &[("Server", "db"), ("Encrypt", "  ")]).is_empty());
        assert!(problems(&engine, &[("SERVER", "db"), ("port", "1433")]).is_empty());
    }

    #[test]
    fn validate_values_matches_the_engine_and_keeps_problem_order() {
        let engine = engine();
        let cases = [
            values(&[]),
            values(&[("Server", "db")]),
            values(&[("Extra", "x"), ("Server", "")]),
            values(&[
                ("Server", "db"),
                ("Port", "99999"),
                ("Encrypt", "maybe"),
                ("Authentication", "other"),
                ("Unused", "x"),
            ]),
        ];

        for case in cases {
            let expected = engine.validate(&case);
            assert_eq!(validate_values(engine.schema(), &case), expected);
        }
    }

    #[test]
    fn secret_keys_lists_secrets_and_appends_pwd() {
        assert_eq!(
            engine_with(SECRET_SCHEMA).secret_keys(),
            vec!["Password".to_owned(), "Token".to_owned(), "PWD".to_owned()]
        );
        assert_eq!(
            engine_with(DECLARED_PWD_SCHEMA).secret_keys(),
            vec!["pwd".to_owned()]
        );
    }

    #[test]
    fn persistable_values_drops_secrets_pwd_blank_and_unknown() {
        let engine = engine_with(PERSIST_SCHEMA);
        let persisted = engine.persistable_values(&values(&[
            ("server", "db"),
            ("Password", "secret"),
            ("Token", "token-value"),
            ("PWD", "password"),
            ("Note", "  "),
            ("Extra", "x"),
        ]));
        assert_eq!(persisted, values(&[("Server", "db")]));
    }

    #[test]
    fn ui_only_properties_are_never_completed_validated_or_persisted() {
        let engine = engine_with(UI_SCHEMA);
        let input = values(&[("Server", "db"), ("AuthType", "OAuth"), ("UID", "alice")]);

        let completion = engine.complete(&input);
        assert!(!completion.values.contains_key("AuthType"));
        assert_eq!(
            completion.values.get("UID").map(String::as_str),
            Some("alice")
        );
        assert!(completion.missing_required.is_empty());

        let persisted = engine.persistable_values(&input);
        assert_eq!(persisted, values(&[("Server", "db"), ("UID", "alice")]));

        let request = engine
            .provider_request(
                Mode::Add,
                Some("Sales"),
                Scope::User,
                None,
                &input,
                None,
                false,
                &[],
            )
            .expect("provider request");
        assert!(!request.values.contains_key("AuthType"));
        assert_eq!(request.values.get("Server").map(String::as_str), Some("db"));

        assert!(
            engine
                .validate(&values(&[("Server", "db"), ("AuthType", "OAuth")]))
                .is_empty()
        );
        assert!(
            engine
                .validate(&values(&[("Server", "db"), ("AuthType", "bogus")]))
                .is_empty(),
            "ui-only values are ignored"
        );
    }

    #[test]
    fn prefill_precedence_and_sources() {
        let engine = engine();
        let registry = values(&[("Server", "reg"), ("Port", "1234"), ("Extra", "x")]);
        let explicit = values(&[("Server", "exp"), ("Authentication", "")]);

        let add = engine.prefill(Mode::Add, &registry, &explicit);
        assert_eq!(add.get("Server").map(String::as_str), Some("exp"));
        assert_eq!(add.get("Port").map(String::as_str), Some("1433"));
        assert_eq!(add.get("Authentication").map(String::as_str), Some(""));
        assert_eq!(add.get("Encrypt").map(String::as_str), Some("true"));
        assert!(!add.contains_key("Extra"));

        let configure = engine.prefill(Mode::Configure, &registry, &explicit);
        assert_eq!(configure.get("Server").map(String::as_str), Some("exp"));
        assert_eq!(configure.get("Port").map(String::as_str), Some("1234"));
        assert_eq!(
            configure.get("Authentication").map(String::as_str),
            Some("")
        );
        assert_eq!(configure.get("Encrypt").map(String::as_str), Some("true"));

        let prompt = engine.prefill(Mode::ConnectPrompt, &registry, &BTreeMap::new());
        assert_eq!(prompt.get("Server").map(String::as_str), Some("reg"));
        assert_eq!(prompt.get("Port").map(String::as_str), Some("1234"));
    }

    #[test]
    fn provider_request_fills_the_contract() {
        let engine = engine();
        let retry = provider::SetupRetry {
            reason: "invalid_values".to_owned(),
            keys: vec!["Server".to_owned()],
        };
        let request = engine
            .provider_request(
                Mode::Add,
                Some("Sales"),
                Scope::System,
                Some("0x1234"),
                &values(&[("Server", "db")]),
                Some(retry.clone()),
                false,
                &[],
            )
            .expect("request");

        assert_eq!(request.contract, provider::SETUP_CONTRACT);
        assert_eq!(request.mode, provider::SetupMode::Add);
        assert_eq!(request.driver, "Sample Driver");
        assert_eq!(request.dsn.as_deref(), Some("Sales"));
        assert_eq!(request.scope, provider::SetupScope::System);
        assert_eq!(request.hwnd.as_deref(), Some("0x1234"));
        assert_eq!(request.schema, *engine.schema_json());
        assert_eq!(request.values, values(&[("Server", "db")]));
        assert_eq!(request.secret_keys, engine.secret_keys());
        assert_eq!(
            request.flags,
            provider::SetupFlags {
                test: true,
                required_only: false,
                editable_keys: Vec::new(),
            }
        );
        assert_eq!(request.retry, Some(retry));

        assert!(
            engine
                .provider_request(
                    Mode::Remove,
                    Some("Sales"),
                    Scope::User,
                    None,
                    &BTreeMap::new(),
                    None,
                    false,
                    &[],
                )
                .is_none()
        );
    }

    #[test]
    fn provider_retry_reasons_and_deduplicates() {
        let missing = vec![
            PropertyProblem::new("Server", ProblemKind::MissingRequired, ""),
            PropertyProblem::new("server", ProblemKind::MissingRequired, ""),
        ];
        let retry = provider_retry(&missing);
        assert_eq!(retry.reason, "missing_required");
        assert_eq!(retry.keys, vec!["Server".to_owned()]);

        let mixed = vec![
            PropertyProblem::new("Server", ProblemKind::MissingRequired, ""),
            PropertyProblem::new("Extra", ProblemKind::UnknownProperty, ""),
            PropertyProblem::new("SERVER", ProblemKind::MissingRequired, ""),
        ];
        let retry = provider_retry(&mixed);
        assert_eq!(retry.reason, "invalid_values");
        assert_eq!(retry.keys, vec!["Server".to_owned(), "Extra".to_owned()]);
    }

    #[test]
    fn enumerate_scope_maps_only_the_two_known_strings() {
        assert_eq!(
            enumerate_scope("databases"),
            Some(EnumerateScope::Databases)
        );
        assert_eq!(enumerate_scope("schemas"), Some(EnumerateScope::Schemas));
        for unknown in ["", "tables", "Databases", "catalogs"] {
            assert_eq!(enumerate_scope(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn enumeration_outcomes_map_to_the_provider_result() {
        let unsupported = enumeration_result("databases", EnumerateOutcome::Unsupported);
        assert!(!unsupported.supported);
        assert_eq!(unsupported.scope, "databases");
        assert!(unsupported.names.is_empty());
        assert!(!unsupported.truncated);
        assert!(unsupported.diagnostics.is_empty());

        let enumerated = enumeration_result(
            "schemas",
            EnumerateOutcome::Enumerated {
                names: vec!["dbo".to_owned()],
                truncated: true,
            },
        );
        assert!(enumerated.supported);
        assert_eq!(enumerated.scope, "schemas");
        assert_eq!(enumerated.names, vec!["dbo".to_owned()]);
        assert!(enumerated.truncated);
        assert!(enumerated.diagnostics.is_empty());

        let failed = enumeration_result(
            "databases",
            EnumerateOutcome::Failed {
                sql_state: Some("08001".to_owned()),
                message: "connection refused".to_owned(),
            },
        );
        assert!(failed.supported);
        assert!(failed.names.is_empty());
        assert!(!failed.truncated);
        assert_eq!(failed.diagnostics.len(), 1);
        assert_eq!(failed.diagnostics[0].severity, "error");
        assert!(failed.diagnostics[0].message.contains("08001"));
        assert!(failed.diagnostics[0].message.contains("connection refused"));

        let statefree = enumeration_result(
            "databases",
            EnumerateOutcome::Failed {
                sql_state: None,
                message: "the enumeration connection failed".to_owned(),
            },
        );
        assert_eq!(statefree.diagnostics.len(), 1);
        assert_eq!(
            statefree.diagnostics[0].message,
            "the enumeration connection failed"
        );
    }

    #[test]
    fn dialog_plan_carries_the_plan_and_rejects_remove() {
        let engine = engine();
        let prefilled = values(&[("Server", "db")]);
        let plan = engine
            .dialog_plan(
                Mode::Configure,
                Some("Sales"),
                Scope::User,
                &prefilled,
                false,
                &[],
            )
            .expect("plan");

        assert_eq!(plan.mode, Mode::Configure);
        assert_eq!(plan.policy, Mode::Configure.policy());
        assert_eq!(plan.driver, "Sample Driver");
        assert_eq!(plan.dsn.as_deref(), Some("Sales"));
        assert_eq!(plan.scope, provider::SetupScope::User);
        assert_eq!(plan.schema, *engine.schema());
        assert_eq!(plan.values, prefilled);
        assert_eq!(plan.secret_keys, engine.secret_keys());

        assert!(
            engine
                .dialog_plan(
                    Mode::Remove,
                    Some("Sales"),
                    Scope::User,
                    &prefilled,
                    false,
                    &[]
                )
                .is_none()
        );
    }

    #[test]
    fn dialog_plan_makes_a_supplied_name_read_only() {
        let engine = engine();
        let prefilled = values(&[("Server", "db")]);

        let supplied = engine
            .dialog_plan(
                Mode::Add,
                Some("Sales"),
                Scope::User,
                &prefilled,
                false,
                &[],
            )
            .expect("plan");
        assert_eq!(supplied.policy.name_field, NameField::ReadOnly);

        for dsn in [Some(""), None] {
            let editable = engine
                .dialog_plan(Mode::Add, dsn, Scope::User, &prefilled, false, &[])
                .expect("plan");
            assert_eq!(editable.policy.name_field, NameField::Editable);
        }

        let configured = engine
            .dialog_plan(
                Mode::Configure,
                Some("Sales"),
                Scope::User,
                &prefilled,
                false,
                &[],
            )
            .expect("plan");
        assert_eq!(configured.policy, Mode::Configure.policy());
        assert_eq!(configured.policy.name_field, NameField::ReadOnly);

        let prompted = engine
            .dialog_plan(
                Mode::ConnectPrompt,
                Some("Sales"),
                Scope::User,
                &prefilled,
                false,
                &[],
            )
            .expect("plan");
        assert_eq!(prompted.policy.name_field, NameField::ReadOnly);

        for dsn in [Some(""), None] {
            let absent = engine
                .dialog_plan(
                    Mode::ConnectPrompt,
                    dsn,
                    Scope::User,
                    &prefilled,
                    false,
                    &[],
                )
                .expect("plan");
            assert_eq!(absent.policy.name_field, NameField::Absent);
        }
    }

    #[test]
    fn scripted_dialog_records_plans_and_cancels_when_exhausted() {
        let engine = engine();
        let plan = engine
            .dialog_plan(
                Mode::Add,
                Some("Sales"),
                Scope::User,
                &values(&[("Server", "db")]),
                false,
                &[],
            )
            .expect("plan");
        let submit = DialogOutcome::Submit {
            dsn: Some("Renamed".to_owned()),
            values: values(&[("Server", "db")]),
        };

        let mut dialog = ScriptedDialog::new([submit.clone(), DialogOutcome::Cancel]);
        assert_eq!(dialog.remaining(), 2);
        assert_eq!(dialog.run(&plan), submit);
        assert_eq!(dialog.run(&plan), DialogOutcome::Cancel);
        assert_eq!(dialog.remaining(), 0);
        assert_eq!(dialog.run(&plan), DialogOutcome::Cancel);
        assert_eq!(
            dialog.observed(),
            &[plan.clone(), plan.clone(), plan.clone()]
        );
    }

    #[test]
    fn run_add_headless_persists_the_dsn() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let mut options = RunOptions::new(Mode::Add, Scope::User);
        options.dsn = Some("Sales".to_owned());
        options.explicit = values(&[("Server", "db.example")]);

        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Saved {
            dsn,
            values: saved,
            diagnostics,
        } = outcome
        else {
            panic!("expected Saved");
        };
        assert_eq!(dsn, "Sales");
        assert!(diagnostics.is_empty());

        let expected = values(&[
            ("Server", "db.example"),
            ("Port", "1433"),
            ("Encrypt", "true"),
            ("Authentication", "sql"),
        ]);
        assert_eq!(saved, expected);

        let entry = ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .expect("present");
        assert_eq!(entry.driver(), Some("Sample Driver"));
        for (key, value) in &expected {
            assert_eq!(entry.get(key), Some(value.as_str()), "{key}");
        }
        assert_eq!(
            ini.data_sources(Scope::User)
                .expect("sources")
                .get("Sales")
                .map(String::as_str),
            Some("Sample Driver")
        );
    }

    #[test]
    fn run_add_drops_pwd_and_schema_secrets() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let mut options = RunOptions::new(Mode::Add, Scope::User);
        options.dsn = Some("Sales".to_owned());
        options.explicit = values(&[("Server", "db"), ("PWD", "secret"), ("Token", "token")]);

        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Saved { values: saved, .. } = outcome else {
            panic!("expected Saved");
        };
        assert!(!saved.contains_key("PWD"));
        assert!(!saved.contains_key("Token"));
        assert_eq!(saved.get("Server").map(String::as_str), Some("db"));

        let entry = ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .expect("present");
        assert_eq!(entry.get("PWD"), None);
        assert_eq!(entry.get("Token"), None);
    }

    #[test]
    fn run_add_invalid_required_leaves_registry_untouched() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let mut options = RunOptions::new(Mode::Add, Scope::User);
        options.dsn = Some("Sales".to_owned());

        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Invalid { problems } = outcome else {
            panic!("expected Invalid");
        };
        assert_problem(&problems, "Server", ProblemKind::MissingRequired);
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());

        options.explicit = values(&[("Server", "   ")]);
        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Invalid { problems } = outcome else {
            panic!("expected Invalid");
        };
        assert_problem(&problems, "Server", ProblemKind::MissingRequired);
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
    }

    #[test]
    fn run_add_scripted_dialog_pins_a_supplied_name_or_cancels() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let mut options = RunOptions::new(Mode::Add, Scope::User);
        options.dsn = Some("Requested".to_owned());

        let submitted = values(&[
            ("Server", "db"),
            ("Port", "1234"),
            ("Encrypt", "false"),
            ("Authentication", "windows"),
        ]);
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Renamed".to_owned()),
            values: submitted.clone(),
        }]);
        let outcome = engine.run(&ini, &options, Some(&mut dialog)).expect("run");
        assert_eq!(
            dialog.observed()[0].policy.name_field,
            NameField::ReadOnly,
            "a supplied add name is displayed read-only"
        );
        let Outcome::Saved {
            dsn, values: saved, ..
        } = outcome
        else {
            panic!("expected Saved");
        };
        assert_eq!(dsn, "Requested");
        assert_eq!(saved, submitted);
        assert!(
            ini.read_dsn_in(Scope::User, "Renamed")
                .expect("read")
                .is_none()
        );
        let entry = ini
            .read_dsn_in(Scope::User, "Requested")
            .expect("read")
            .expect("present");
        for (key, value) in &submitted {
            assert_eq!(entry.get(key), Some(value.as_str()), "{key}");
        }

        let mut cancel_options = RunOptions::new(Mode::Add, Scope::User);
        cancel_options.dsn = Some("Cancelled".to_owned());
        let mut cancel = ScriptedDialog::new([DialogOutcome::Cancel]);
        assert_eq!(
            engine
                .run(&ini, &cancel_options, Some(&mut cancel))
                .expect("run"),
            Outcome::Cancelled
        );
        assert!(
            ini.read_dsn_in(Scope::User, "Cancelled")
                .expect("read")
                .is_none()
        );
    }

    #[test]
    fn run_add_scripted_dialog_collects_a_missing_dsn() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let options = RunOptions::new(Mode::Add, Scope::User);

        let submitted = values(&[
            ("Server", "db"),
            ("Port", "1234"),
            ("Encrypt", "false"),
            ("Authentication", "windows"),
        ]);
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Dialog Named DSN".to_owned()),
            values: submitted.clone(),
        }]);
        let outcome = engine.run(&ini, &options, Some(&mut dialog)).expect("run");
        let Outcome::Saved {
            dsn, values: saved, ..
        } = outcome
        else {
            panic!("expected Saved");
        };
        assert_eq!(dsn, "Dialog Named DSN");
        assert_eq!(saved, submitted);
        let entry = ini
            .read_dsn_in(Scope::User, "Dialog Named DSN")
            .expect("read")
            .expect("present");
        for (key, value) in &submitted {
            assert_eq!(entry.get(key), Some(value.as_str()), "{key}");
        }
    }

    #[test]
    fn run_add_without_a_dialog_requires_a_name() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let options = RunOptions::new(Mode::Add, Scope::User);

        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::InvalidDsn { name, .. } = outcome else {
            panic!("expected InvalidDsn");
        };
        assert_eq!(name, "");
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
    }

    #[test]
    fn run_configure_prefills_overrides_and_ignores_submitted_name() {
        let (ini, _root, _env) = fixture();
        let engine = engine();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[
                ("Server", "old"),
                ("Port", "1433"),
                ("Encrypt", "true"),
                ("Authentication", "sql"),
            ]),
        )
        .expect("seed");

        let mut options = RunOptions::new(Mode::Configure, Scope::User);
        options.dsn = Some("Sales".to_owned());
        options.explicit = values(&[("Server", "new")]);

        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Saved {
            dsn, values: saved, ..
        } = outcome
        else {
            panic!("expected Saved");
        };
        assert_eq!(dsn, "Sales");
        assert_eq!(saved.get("Server").map(String::as_str), Some("new"));
        assert_eq!(saved.get("Port").map(String::as_str), Some("1433"));
        assert_eq!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .expect("present")
                .get("Server"),
            Some("new")
        );

        let submitted = values(&[
            ("Server", "script"),
            ("Port", "1433"),
            ("Encrypt", "true"),
            ("Authentication", "sql"),
        ]);
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Ignored".to_owned()),
            values: submitted,
        }]);
        let outcome = engine.run(&ini, &options, Some(&mut dialog)).expect("run");
        let Outcome::Saved { dsn, .. } = outcome else {
            panic!("expected Saved");
        };
        assert_eq!(dsn, "Sales");
        assert!(
            ini.read_dsn_in(Scope::User, "Ignored")
                .expect("read")
                .is_none()
        );
        assert_eq!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .expect("present")
                .get("Server"),
            Some("script")
        );
        assert_eq!(
            dialog.observed()[0]
                .values
                .get("Server")
                .map(String::as_str),
            Some("new")
        );

        let mut cancel = ScriptedDialog::new([DialogOutcome::Cancel]);
        assert_eq!(
            engine.run(&ini, &options, Some(&mut cancel)).expect("run"),
            Outcome::Cancelled
        );
        assert_eq!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .expect("present")
                .get("Server"),
            Some("script")
        );
    }

    #[test]
    fn run_reports_missing_dsn_invalid_name_and_removes() {
        let (ini, _root, _env) = fixture();
        let engine = engine();

        let mut missing = RunOptions::new(Mode::Configure, Scope::User);
        missing.dsn = Some("Missing".to_owned());
        assert_eq!(
            engine.run(&ini, &missing, None).expect("run"),
            Outcome::DsnNotFound {
                dsn: "Missing".to_owned()
            }
        );

        let mut invalid = RunOptions::new(Mode::Configure, Scope::User);
        invalid.dsn = Some(String::new());
        match engine.run(&ini, &invalid, None).expect("run") {
            Outcome::InvalidDsn { name, source } => {
                assert_eq!(name, "");
                assert_eq!(source, dsn::DsnError::EmptyName);
            }
            other => panic!("expected InvalidDsn, got {other:?}"),
        }

        let mut remove_missing = RunOptions::new(Mode::Remove, Scope::User);
        remove_missing.dsn = Some("Missing".to_owned());
        assert_eq!(
            engine.run(&ini, &remove_missing, None).expect("run"),
            Outcome::Removed {
                dsn: "Missing".to_owned(),
                existed: false,
            }
        );

        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[("Server", "db")]),
        )
        .expect("seed");
        let mut remove = RunOptions::new(Mode::Remove, Scope::User);
        remove.dsn = Some("Sales".to_owned());
        assert_eq!(
            engine.run(&ini, &remove, None).expect("run"),
            Outcome::Removed {
                dsn: "Sales".to_owned(),
                existed: true,
            }
        );
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
        assert!(
            !ini.data_sources(Scope::User)
                .expect("sources")
                .contains_key("Sales")
        );
    }

    #[test]
    fn run_connect_prompt_returns_values_and_never_writes() {
        let (ini, _root, _env) = fixture();
        let engine = engine();

        let mut options = RunOptions::new(Mode::ConnectPrompt, Scope::User);
        options.dsn = Some("Prompt".to_owned());
        options.explicit = values(&[("Server", "db"), ("PWD", "secret")]);
        let outcome = engine.run(&ini, &options, None).expect("run");
        let Outcome::Connected {
            values: connected,
            diagnostics,
        } = outcome
        else {
            panic!("expected Connected");
        };
        assert_eq!(connected.get("Server").map(String::as_str), Some("db"));
        assert_eq!(connected.get("PWD").map(String::as_str), Some("secret"));
        assert_eq!(connected.get("Port").map(String::as_str), Some("1433"));
        assert!(diagnostics.is_empty());
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());

        let mut missing = RunOptions::new(Mode::ConnectPrompt, Scope::User);
        missing.dsn = Some("Prompt".to_owned());
        let outcome = engine.run(&ini, &missing, None).expect("run");
        let Outcome::Invalid { problems } = outcome else {
            panic!("expected Invalid");
        };
        assert_problem(&problems, "Server", ProblemKind::MissingRequired);

        let mut cancel = RunOptions::new(Mode::ConnectPrompt, Scope::User);
        cancel.dsn = Some("Prompt".to_owned());
        let mut dialog = ScriptedDialog::new([DialogOutcome::Cancel]);
        assert_eq!(
            engine.run(&ini, &cancel, Some(&mut dialog)).expect("run"),
            Outcome::Cancelled
        );
    }

    #[test]
    fn run_options_defaults_and_hwnd_through_run() {
        let options = RunOptions::new(Mode::Add, Scope::System);
        assert_eq!(options.mode, Mode::Add);
        assert_eq!(options.scope, Scope::System);
        assert!(options.dsn.is_none());
        assert!(options.explicit.is_empty());
        assert!(options.hwnd.is_none());

        // The field flows into the provider request built by `run`; the
        // headless path accepts it and completes normally.
        let (ini, _root, _env) = fixture();
        let engine = engine();
        let mut options = RunOptions::new(Mode::Add, Scope::System);
        options.dsn = Some("Sales".to_owned());
        options.hwnd = Some("0x1234".to_owned());
        options.explicit = values(&[("Server", "db")]);
        let outcome = engine.run(&ini, &options, None).expect("run");
        assert!(matches!(outcome, Outcome::Saved { .. }));
        assert!(
            ini.read_dsn_in(Scope::System, "Sales")
                .expect("read")
                .is_some()
        );
    }
}
