//! The schema-driven setup dialog: a headless model plus a thin Win32 adapter.
//!
//! Every rule the dialog applies lives in [`DialogModel`] and nowhere else: the
//! window procedure only moves controls and forwards each edit to the model.
//! The model reads a [`DialogPlan`], edits declared schema properties, and
//! validates through [`engine::validate_values`], so a value the dialog accepts
//! is exactly a value the engine persists.
//!
//! The Test button runs a live connection only on an explicit click. Its
//! behavior lives in [`DialogModel::test_connection`] behind the
//! [`ConnectionTester`] seam: the model validates the current values first and
//! then calls the tester exactly once. The production tester performs one
//! environment allocation -> connect (`SQL_DRIVER_NOPROMPT`) -> free and frees
//! the DBC and then the ENV on every path; rendering a dialog spawns no
//! sidecar. The model itself has no sidecar, IPC, or proto dependency.

use std::collections::{BTreeMap, VecDeque};

use crate::setup_engine::engine::{
    self, DialogOutcome, DialogPlan, Mode, ModePolicy, NameField, ProblemKind, PropertyProblem,
    SetupDialog, TerminalAction,
};
use crate::setup_engine::enumerate::{EnumerateOutcome, EnumerateScope};
use crate::setup_engine::{dsn, schema};

const PADDING: i32 = 8;
const ROW_HEIGHT: i32 = 33;

/// The floor for the content-aware label column width.
pub(crate) const MIN_LABEL_WIDTH: i32 = 40;
/// The gap between the label column and the input column.
pub(crate) const LABEL_GAP: i32 = 8;

/// The content-aware label column width: the widest measured label, floored at
/// [`MIN_LABEL_WIDTH`]. Negative measurements are treated as zero.
pub(crate) fn label_column_width(measured: &[i32]) -> i32 {
    measured
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .max(0)
        .max(MIN_LABEL_WIDTH)
}

/// The inline status shown when the dialog cannot continue after a panic or a
/// message-loop failure.
pub(crate) const INTERNAL_ERROR_STATUS: &str = "Internal error: the dialog could not continue";

/// One rendered field.
///
/// `text` is the editable value for string/int/path/password/enum; `checked`
/// is the value for bool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogField {
    pub key: String,
    pub label: String,
    pub kind: schema::PropertyType,
    pub required: bool,
    /// A non-required control under `SQL_DRIVER_COMPLETE_REQUIRED`.
    pub disabled: bool,
    pub secret: bool,
    pub choices: Vec<String>,
    pub help: Option<String>,
    pub text: String,
    pub checked: bool,
}

/// One tab: one schema group, in schema order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogTab {
    pub name: String,
    pub fields: Vec<DialogField>,
}

/// The input control a field renders as.
///
/// This is window-free so the schema-to-control mapping is unit-testable; the
/// Win32 adapter chooses the class and styles from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// A plain `EDIT`.
    Text,
    /// An `EDIT` with `ES_PASSWORD`.
    Password,
    /// An `EDIT` for an integer value.
    ///
    /// It is a plain edit, not an `ES_NUMBER` digit filter, so a typed leading
    /// minus is accepted; [`engine::validate_values`] is the numeric authority.
    Number,
    /// A `BUTTON` with `BS_AUTOCHECKBOX`.
    Checkbox,
    /// A `COMBOBOX` with `CBS_DROPDOWNLIST`.
    Dropdown,
}

/// The control for a field.
///
/// Bool, Enum, and Int take precedence; then a secret (password type,
/// `secret: true`, or the `PWD` key) renders masked; a plain String or Path is
/// a text edit. Schema validation already rejects `secret` on Int, Bool, and
/// Enum.
pub fn control_kind(field: &DialogField) -> ControlKind {
    match field.kind {
        schema::PropertyType::Bool => ControlKind::Checkbox,
        schema::PropertyType::Enum => ControlKind::Dropdown,
        schema::PropertyType::Int => ControlKind::Number,
        schema::PropertyType::Password => ControlKind::Password,
        schema::PropertyType::String | schema::PropertyType::Path => {
            if field.secret {
                ControlKind::Password
            } else {
                ControlKind::Text
            }
        }
    }
}

// Win32 edit-control style bits (`winuser.h`), pinned so the window-free style
// selector and the Windows adapter share one definition.
const WS_BORDER: u32 = 0x0080_0000;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_PASSWORD: u32 = 0x0020;

/// The Win32 style bits for a field's edit control.
///
/// `Checkbox` and `Dropdown` choose their class in the adapter and have no
/// style bits here. `Number` deliberately carries no digit restriction:
/// `ES_NUMBER` blocks a typed leading minus, so the control accepts any text
/// and [`engine::validate_values`] remains the sole numeric authority.
pub fn control_style(kind: ControlKind) -> u32 {
    match kind {
        ControlKind::Text | ControlKind::Number => WS_BORDER | ES_AUTOHSCROLL,
        ControlKind::Password => WS_BORDER | ES_AUTOHSCROLL | ES_PASSWORD,
        ControlKind::Checkbox | ControlKind::Dropdown => 0,
    }
}

/// The current inline Test state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestStatus {
    /// No Test has run in this dialog.
    Idle,
    /// The last Test click had invalid values; `problems()` carries them.
    Invalid,
    /// The last live test connected.
    Success,
    /// The last live test failed; the driver's details when available.
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

/// One live test request: the dialog's current values, secrets included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRequest {
    pub mode: Mode,
    pub driver: String,
    pub dsn: Option<String>,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
}

/// A live environment -> connect (`NOPROMPT`) -> free.
pub trait ConnectionTester {
    /// Never panics; a discovery/spawn/connect failure is `TestOutcome::Failed`.
    fn test(&mut self, request: &TestRequest) -> TestOutcome;
}

/// The result of one live test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestOutcome {
    Success,
    Failed {
        sql_state: Option<String>,
        message: String,
    },
}

/// Headless tester: one outcome per call; an empty script fails.
pub struct ScriptedConnectionTester {
    outcomes: VecDeque<TestOutcome>,
    observed: Vec<TestRequest>,
}

impl ScriptedConnectionTester {
    pub fn new(outcomes: impl IntoIterator<Item = TestOutcome>) -> Self {
        Self {
            outcomes: outcomes.into_iter().collect(),
            observed: Vec::new(),
        }
    }

    /// The requests passed to `test`, in order.
    pub fn observed(&self) -> &[TestRequest] {
        &self.observed
    }
}

impl ConnectionTester for ScriptedConnectionTester {
    /// Pops the next outcome; an empty script fails.
    fn test(&mut self, request: &TestRequest) -> TestOutcome {
        self.observed.push(request.clone());
        self.outcomes
            .pop_front()
            .unwrap_or_else(|| TestOutcome::Failed {
                sql_state: None,
                message: "the scripted connection tester has no outcome".to_owned(),
            })
    }
}

/// The current inline enumeration state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerationStatus {
    /// Nothing has been listed in this dialog invocation.
    Idle,
    /// The last list action for `scope` succeeded.
    Listed {
        scope: EnumerateScope,
        names: Vec<String>,
        truncated: bool,
    },
    /// The sidecar does not offer `scope`. The control is disabled for the
    /// rest of this dialog invocation; no further probe is sent.
    Unsupported { scope: EnumerateScope },
    /// The last attempt failed; shown inline like a failed Test.
    Failed {
        scope: EnumerateScope,
        sql_state: Option<String>,
        message: String,
    },
}

/// One explicit list request: the dialog's current values, secrets included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumerateRequest {
    pub driver: String,
    pub values: BTreeMap<String, String>,
    pub secret_keys: Vec<String>,
    pub scope: EnumerateScope,
}

/// Runs the host service (production) or a script (tests). Never panics.
pub trait Enumerator {
    fn enumerate(&mut self, request: &EnumerateRequest) -> EnumerateOutcome;
}

/// Headless enumerator: one outcome per call; an empty script fails closed.
pub struct ScriptedEnumerator {
    outcomes: VecDeque<EnumerateOutcome>,
    observed: Vec<EnumerateRequest>,
}

impl ScriptedEnumerator {
    pub fn new(outcomes: impl IntoIterator<Item = EnumerateOutcome>) -> Self {
        Self {
            outcomes: outcomes.into_iter().collect(),
            observed: Vec::new(),
        }
    }

    /// The requests passed to `enumerate`, in order.
    pub fn observed(&self) -> &[EnumerateRequest] {
        &self.observed
    }
}

impl Enumerator for ScriptedEnumerator {
    /// Pops the next outcome; an empty script fails closed.
    fn enumerate(&mut self, request: &EnumerateRequest) -> EnumerateOutcome {
        self.observed.push(request.clone());
        self.outcomes
            .pop_front()
            .unwrap_or_else(|| EnumerateOutcome::Failed {
                sql_state: None,
                message: "the scripted enumerator has no outcome".to_owned(),
            })
    }
}

/// The headless model: all dialog behavior outside any window procedure.
pub struct DialogModel {
    mode: Mode,
    policy: ModePolicy,
    schema: schema::Schema,
    driver: String,
    dsn: String,
    values: BTreeMap<String, String>,
    /// The selected authentication type. It is a dialog-only control: it is
    /// never stored in `values`, tested, or persisted.
    auth_type: String,
    secret_keys: Vec<String>,
    problems: Vec<PropertyProblem>,
    test_status: TestStatus,
    enumeration_status: EnumerationStatus,
    unsupported_scopes: Vec<EnumerateScope>,
    active_tab: usize,
    scroll: i32,
    required_only: bool,
    editable_keys: Vec<String>,
    internal_error: bool,
}

impl DialogModel {
    /// Freeze the plan into an editable model.
    pub fn new(plan: &DialogPlan) -> Self {
        let auth_property = plan
            .schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
            .find(|property| property.ui.as_deref() == Some("auth"));
        let mut values = BTreeMap::new();
        for property in plan
            .schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
        {
            if property.is_ui_only() {
                continue;
            }
            if let Some(value) = lookup(&plan.values, &property.key) {
                let value = if property.key.eq_ignore_ascii_case("Trusted_Connection") {
                    if truthy(value) {
                        "true".to_owned()
                    } else if falsey(value) {
                        "false".to_owned()
                    } else {
                        value.to_owned()
                    }
                } else {
                    value.to_owned()
                };
                values.insert(property.key.clone(), value);
            }
        }
        let auth_type = auth_property
            .and_then(|property| {
                infer_auth_type(&plan.values)
                    .and_then(|kind| choice_for_auth_type(property, kind))
                    .or_else(|| lookup(&plan.values, &property.key).map(str::to_owned))
                    .or_else(|| match &property.default {
                        Some(schema::PropertyValue::String(value)) => Some(value.clone()),
                        _ => None,
                    })
                    .or_else(|| property.choices.first().cloned())
            })
            .unwrap_or_default();
        if auth_type_kind(&auth_type) == Some(AuthType::Kerberos)
            && lookup(&values, "Trusted_Connection").is_none()
        {
            values.insert("Trusted_Connection".to_owned(), "true".to_owned());
        }
        Self {
            mode: plan.mode,
            policy: plan.policy,
            schema: plan.schema.clone(),
            driver: plan.driver.clone(),
            dsn: plan.dsn.clone().unwrap_or_default(),
            values,
            auth_type,
            secret_keys: plan.secret_keys.clone(),
            problems: Vec::new(),
            test_status: TestStatus::Idle,
            enumeration_status: EnumerationStatus::Idle,
            unsupported_scopes: Vec::new(),
            active_tab: 0,
            scroll: 0,
            required_only: plan.required_only,
            editable_keys: plan.editable_keys.clone(),
            internal_error: false,
        }
    }

    /// Replace the inline status with the internal-error message.
    pub fn mark_internal_error(&mut self) {
        self.internal_error = true;
    }

    /// One tab per schema group, in schema order.
    pub fn tabs(&self) -> Vec<DialogTab> {
        self.schema
            .groups
            .iter()
            .map(|group| DialogTab {
                name: group.name.clone(),
                fields: group
                    .properties
                    .iter()
                    .filter(|property| self.field_visible(property))
                    .map(|property| self.field(property))
                    .collect(),
            })
            .collect()
    }

    fn field(&self, property: &schema::Property) -> DialogField {
        let value = if self.is_auth_key(&property.key) {
            Some(self.auth_type.as_str())
        } else {
            lookup(&self.values, &property.key)
        };
        let (text, checked) = match property.kind {
            schema::PropertyType::Bool => (String::new(), value.map(parse_bool).unwrap_or(false)),
            _ => (value.unwrap_or("").to_owned(), false),
        };
        let required = self.field_required(property);
        DialogField {
            key: property.key.clone(),
            label: if property.kind == schema::PropertyType::Bool {
                property.label.clone()
            } else {
                format!("{}:", property.label)
            },
            kind: property.kind,
            required,
            disabled: self.field_disabled(property),
            secret: property.is_secret() || schema::is_password_property(property),
            choices: if property.kind == schema::PropertyType::Enum {
                property.choices.clone()
            } else {
                Vec::new()
            },
            help: property.help.clone(),
            text,
            checked,
        }
    }

    /// The selected authentication type choice, or empty when the schema has
    /// no authentication control.
    pub fn auth_type(&self) -> &str {
        &self.auth_type
    }

    fn auth_property(&self) -> Option<&schema::Property> {
        self.schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
            .find(|property| property.ui.as_deref() == Some("auth"))
    }

    fn is_auth_key(&self, key: &str) -> bool {
        self.auth_property()
            .is_some_and(|property| property.key.eq_ignore_ascii_case(key))
    }

    fn is_ui_only_key(&self, key: &str) -> bool {
        self.schema
            .property(key)
            .is_some_and(|property| property.is_ui_only())
    }

    fn auth_kind(&self) -> AuthType {
        auth_type_kind(&self.auth_type).unwrap_or(AuthType::Anonymous)
    }

    fn field_visible(&self, property: &schema::Property) -> bool {
        if property.is_ui_only() {
            return true;
        }
        if self.auth_property().is_none() {
            return true;
        }
        if is_credential_key(&property.key) {
            return credential_visible(self.auth_kind(), &property.key);
        }
        true
    }

    fn field_required(&self, property: &schema::Property) -> bool {
        property.required || (!property.is_ui_only() && self.credential_required(&property.key))
    }

    fn field_disabled(&self, property: &schema::Property) -> bool {
        if !self.required_only {
            return false;
        }
        if property.is_ui_only() {
            return false;
        }
        if self.auth_property().is_some() && is_credential_key(&property.key) {
            return !self.field_visible(property);
        }
        if property.required
            || self.credential_required(&property.key)
            || self
                .editable_keys
                .iter()
                .any(|key| key.eq_ignore_ascii_case(&property.key))
        {
            return false;
        }
        true
    }

    fn credential_required(&self, key: &str) -> bool {
        if self.auth_property().is_none() {
            return false;
        }
        let matches = |keys: &[&str]| {
            keys.iter()
                .any(|candidate| key.eq_ignore_ascii_case(candidate))
        };
        match self.auth_kind() {
            AuthType::Anonymous => false,
            AuthType::UserPassword => matches(&["UID", "PWD"]),
            AuthType::Kerberos => matches(&["Trusted_Connection"]),
            AuthType::AccessToken => matches(&["AccessToken"]),
            AuthType::OAuth2 => false,
        }
    }

    /// The values the dialog would test or submit: declared, visible, and
    /// without the UI-only authentication selector or hidden credentials.
    fn visible_values(&self) -> BTreeMap<String, String> {
        let mut visible = BTreeMap::new();
        for property in self
            .schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
        {
            if property.is_ui_only() || !self.field_visible(property) {
                continue;
            }
            if let Some(value) = lookup(&self.values, &property.key) {
                visible.insert(property.key.clone(), value.to_owned());
            }
        }
        visible
    }

    pub fn active_tab(&self) -> usize {
        self.active_tab
    }

    /// Clamp the index to the schema's tabs and reset the scroll offset.
    pub fn select_tab(&mut self, index: usize) {
        self.active_tab = if self.schema.groups.is_empty() {
            0
        } else {
            index.min(self.schema.groups.len() - 1)
        };
        self.scroll = 0;
    }

    pub fn dsn(&self) -> &str {
        &self.dsn
    }

    pub fn set_dsn(&mut self, dsn: &str) {
        if self.name_editable() {
            self.dsn = dsn.to_owned();
        }
    }

    pub fn name_editable(&self) -> bool {
        self.policy.name_field == NameField::Editable
    }

    /// Whether the name row is shown (editable or read-only).
    pub fn name_present(&self) -> bool {
        self.policy.name_field != NameField::Absent
    }

    pub fn terminal_label(&self) -> &'static str {
        match self.policy.terminal_action {
            TerminalAction::Save => "Save",
            TerminalAction::Remove => "Remove",
            TerminalAction::Connect => "Connect",
        }
    }

    /// Replace a declared value; an undeclared key is a no-op.
    pub fn set_text(&mut self, key: &str, text: &str) {
        if self.is_auth_key(key) {
            self.set_auth_type(text);
            return;
        }
        if let Some(declared) = self.declared_key(key) {
            if self.is_ui_only_key(&declared) {
                return;
            }
            self.values.insert(declared, text.to_owned());
        }
    }

    /// Store `"true"`/`"false"` for a declared key; an undeclared key is a no-op.
    pub fn set_checked(&mut self, key: &str, checked: bool) {
        if let Some(declared) = self.declared_key(key) {
            if self.is_ui_only_key(&declared) {
                return;
            }
            self.values
                .insert(declared, if checked { "true" } else { "false" }.to_owned());
        }
    }

    /// Store a choice verbatim for a declared key; an undeclared key is a no-op.
    pub fn set_choice(&mut self, key: &str, choice: &str) {
        if self.is_auth_key(key) {
            self.set_auth_type(choice);
            return;
        }
        if let Some(declared) = self.declared_key(key) {
            if self.is_ui_only_key(&declared) {
                return;
            }
            self.values.insert(declared, choice.to_owned());
        }
    }

    fn set_auth_type(&mut self, choice: &str) {
        self.auth_type = choice.to_owned();
        if auth_type_kind(choice) == Some(AuthType::Kerberos)
            && lookup(&self.values, "Trusted_Connection").is_none()
        {
            self.values
                .insert("Trusted_Connection".to_owned(), "true".to_owned());
        }
    }

    /// The problems from the last `try_submit` or `test_connection`, in
    /// `validate_values` order.
    pub fn problems(&self) -> &[PropertyProblem] {
        &self.problems
    }

    /// Whether this mode shows the Test button (`Add`/`Configure`/
    /// `ConnectPrompt`; never `Remove`).
    pub fn test_visible(&self) -> bool {
        self.mode != Mode::Remove
    }

    pub fn test_status(&self) -> &TestStatus {
        &self.test_status
    }

    /// Human-readable status line; never contains a secret value.
    pub fn test_status_text(&self) -> String {
        if self.internal_error {
            return INTERNAL_ERROR_STATUS.to_owned();
        }
        let text = match &self.test_status {
            TestStatus::Idle => "Not tested.".to_owned(),
            TestStatus::Invalid => "The current values are invalid.".to_owned(),
            TestStatus::Success => "Connection succeeded.".to_owned(),
            TestStatus::Failed {
                sql_state: Some(state),
                message,
            } => format!("Connection failed ({state}): {message}"),
            TestStatus::Failed {
                sql_state: None,
                message,
            } => format!("Connection failed: {message}"),
        };
        self.redact_secrets(text)
    }

    /// Validate the model's current values with `try_submit`'s rules and, when
    /// valid, call `tester` exactly once.
    ///
    /// It never returns a `DialogOutcome`, so the dialog stays open regardless
    /// of the outcome.
    pub fn test_connection(&mut self, tester: &mut dyn ConnectionTester) -> &TestStatus {
        let problems = self.validation_problems();
        if !problems.is_empty() {
            self.problems = problems;
            self.test_status = TestStatus::Invalid;
            return &self.test_status;
        }
        self.problems.clear();

        let request = TestRequest {
            mode: self.mode,
            driver: self.driver.clone(),
            dsn: (self.policy.name_field != NameField::Absent).then(|| self.dsn.clone()),
            values: self.visible_values(),
            secret_keys: self.secret_keys.clone(),
        };
        self.test_status = match tester.test(&request) {
            TestOutcome::Success => TestStatus::Success,
            TestOutcome::Failed { sql_state, message } => TestStatus::Failed { sql_state, message },
        };
        &self.test_status
    }

    /// The state of the last list attempt in this dialog invocation.
    pub fn enumeration_status(&self) -> &EnumerationStatus {
        &self.enumeration_status
    }

    /// Human-readable enumeration state; never contains a value or a secret.
    ///
    /// Idle and complete lists are silent; a truncated list notes that more
    /// exist, and Unsupported/Failed keep their inline text.
    pub fn enumeration_status_text(&self) -> String {
        let text = match &self.enumeration_status {
            EnumerationStatus::Idle => String::new(),
            EnumerationStatus::Listed {
                scope: _,
                names: _,
                truncated: false,
            } => String::new(),
            EnumerationStatus::Listed {
                scope,
                names: _,
                truncated: true,
            } => format!("{}: more exist.", scope_label(*scope)),
            EnumerationStatus::Unsupported { scope } => {
                format!("{} list is not available.", scope_label(*scope))
            }
            EnumerationStatus::Failed {
                scope,
                sql_state: Some(state),
                message,
            } => format!("{} list failed ({state}): {message}", scope_label(*scope)),
            EnumerationStatus::Failed {
                scope,
                sql_state: None,
                message,
            } => format!("{} list failed: {message}", scope_label(*scope)),
        };
        self.redact_secrets(text)
    }

    /// Whether the list action is enabled for `scope` in this invocation.
    /// False only after a scope was recorded unsupported.
    pub fn enumeration_available(&self, scope: EnumerateScope) -> bool {
        !self.unsupported_scopes.contains(&scope)
    }

    /// Read the model's current values and call `enumerator` exactly once,
    /// unless the scope is already recorded unsupported (then zero calls).
    ///
    /// It never changes a value, a secret, a validation problem, or the
    /// terminal action; the dialog stays open in every case.
    pub fn enumerate(
        &mut self,
        scope: EnumerateScope,
        enumerator: &mut dyn Enumerator,
    ) -> EnumerationStatus {
        if !self.enumeration_available(scope) {
            self.enumeration_status = EnumerationStatus::Unsupported { scope };
            return self.enumeration_status.clone();
        }
        let request = EnumerateRequest {
            driver: self.driver.clone(),
            values: self.visible_values(),
            secret_keys: self.secret_keys.clone(),
            scope,
        };
        self.enumeration_status = match enumerator.enumerate(&request) {
            EnumerateOutcome::Unsupported => {
                if !self.unsupported_scopes.contains(&scope) {
                    self.unsupported_scopes.push(scope);
                }
                EnumerationStatus::Unsupported { scope }
            }
            EnumerateOutcome::Enumerated { names, truncated } => EnumerationStatus::Listed {
                scope,
                names,
                truncated,
            },
            EnumerateOutcome::Failed { sql_state, message } => EnumerationStatus::Failed {
                scope,
                sql_state,
                message,
            },
        };
        self.enumeration_status.clone()
    }

    /// `None` when a problem blocks submission (and stores it); otherwise the
    /// outcome to return.
    pub fn try_submit(&mut self) -> Option<DialogOutcome> {
        let problems = self.validation_problems();
        if !problems.is_empty() {
            self.problems = problems;
            return None;
        }
        self.problems.clear();
        let dsn = (self.policy.name_field != NameField::Absent).then(|| self.dsn.clone());
        Some(DialogOutcome::Submit {
            dsn,
            values: self.visible_values(),
        })
    }

    /// The DSN-name rule for an editable name, then the schema validation and
    /// the authentication-type requirements.
    fn validation_problems(&self) -> Vec<PropertyProblem> {
        let mut problems = Vec::new();
        if self.name_editable() {
            if is_blank(&self.dsn) {
                problems.push(PropertyProblem::new(
                    "DSN",
                    ProblemKind::MissingRequired,
                    "DSN is required",
                ));
            } else if let Err(error) = dsn::validate_dsn_name(&self.dsn) {
                problems.push(PropertyProblem::new(
                    "DSN",
                    ProblemKind::InvalidType,
                    error.to_string(),
                ));
            }
        }
        let visible = self.visible_values();
        problems.extend(engine::validate_values(&self.schema, &visible));
        problems.extend(self.auth_validation_problems());
        problems
    }

    fn auth_validation_problems(&self) -> Vec<PropertyProblem> {
        let Some(property) = self.auth_property() else {
            return Vec::new();
        };
        let mut problems = Vec::new();
        if !property
            .choices
            .iter()
            .any(|choice| choice == &self.auth_type)
        {
            problems.push(PropertyProblem::new(
                &property.key,
                ProblemKind::NotAChoice,
                format!("{} has an invalid value", property.key),
            ));
            return problems;
        }
        let require = |problems: &mut Vec<PropertyProblem>, key: &str, message: &str| {
            if lookup(&self.values, key).is_none_or(is_blank) {
                problems.push(PropertyProblem::new(
                    key,
                    ProblemKind::MissingRequired,
                    message,
                ));
            }
        };
        match self.auth_kind() {
            AuthType::Anonymous => {}
            AuthType::UserPassword => {
                require(&mut problems, "UID", "User is required");
                require(&mut problems, "PWD", "Password is required");
            }
            AuthType::Kerberos => {
                if !lookup(&self.values, "Trusted_Connection").is_some_and(truthy) {
                    problems.push(PropertyProblem::new(
                        "Trusted_Connection",
                        ProblemKind::MissingRequired,
                        "Integrated security must be enabled for Kerberos",
                    ));
                }
            }
            AuthType::AccessToken => {
                require(&mut problems, "AccessToken", "Access token is required")
            }
            AuthType::OAuth2 => {}
        }
        problems
    }

    /// Replace every secret value in text with a placeholder.
    fn redact_secrets(&self, mut text: String) -> String {
        for key in &self.secret_keys {
            if let Some(value) = lookup(&self.values, key)
                && !value.is_empty()
            {
                text = text.replace(value, "***");
            }
        }
        text
    }

    pub fn cancel(&self) -> DialogOutcome {
        DialogOutcome::Cancel
    }

    pub fn scroll_offset(&self) -> i32 {
        self.scroll
    }

    /// Clamp a requested offset to `0..=max(0, content - page)`.
    pub fn set_scroll_offset(&mut self, offset: i32, content: i32, page: i32) {
        self.scroll = clamp_offset(offset, content, page);
    }

    pub fn scroll_by(&mut self, delta: i32, content: i32, page: i32) {
        self.scroll = clamp_offset(self.scroll.saturating_add(delta), content, page);
    }

    /// Row geometry for the active tab: `(key, y, height)`, plus content height.
    pub fn layout(&self) -> (Vec<(String, i32, i32)>, i32) {
        let mut rows = Vec::new();
        let mut y = PADDING;
        if let Some(group) = self.schema.groups.get(self.active_tab) {
            for property in &group.properties {
                if !self.field_visible(property) {
                    continue;
                }
                rows.push((property.key.clone(), y, ROW_HEIGHT));
                y += ROW_HEIGHT;
            }
        }
        (rows, y + PADDING)
    }

    fn declared_key(&self, key: &str) -> Option<String> {
        self.schema
            .property(key)
            .map(|property| property.key.clone())
    }
}

fn scope_label(scope: EnumerateScope) -> &'static str {
    match scope {
        EnumerateScope::Databases => "Databases",
        EnumerateScope::Schemas => "Schemas",
    }
}

/// The complete inline Test status text: the status line followed by each
/// validation problem on its own line.
fn test_status_display_text(model: &DialogModel) -> String {
    let mut text = model.test_status_text();
    for problem in model.problems() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&problem.message);
    }
    text
}

fn clamp_offset(offset: i32, content: i32, page: i32) -> i32 {
    let page = page.max(0);
    let max = (content.saturating_sub(page)).max(0);
    offset.clamp(0, max)
}

fn lookup<'a>(values: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.as_str())
}

/// The authentication families the dialog's UI-only selector can drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthType {
    Anonymous,
    UserPassword,
    Kerberos,
    AccessToken,
    OAuth2,
}

fn normalize_choice(choice: &str) -> String {
    choice
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn auth_type_kind(choice: &str) -> Option<AuthType> {
    match normalize_choice(choice).as_str() {
        "anonymous" | "none" | "noauth" => Some(AuthType::Anonymous),
        "userpassword" | "usernamepassword" | "basic" | "password" => Some(AuthType::UserPassword),
        "kerberos" | "integrated" | "integratedsecurity" | "windows" => Some(AuthType::Kerberos),
        "accesstoken" | "bearer" | "token" => Some(AuthType::AccessToken),
        "oauth" | "oauth2" => Some(AuthType::OAuth2),
        _ => None,
    }
}

fn choice_for_auth_type(property: &schema::Property, auth: AuthType) -> Option<String> {
    property
        .choices
        .iter()
        .find(|choice| auth_type_kind(choice) == Some(auth))
        .cloned()
}

const CREDENTIAL_KEYS: [&str; 16] = [
    "UID",
    "PWD",
    "Trusted_Connection",
    "Integrated Security",
    "AccessToken",
    "ApiKey",
    "ApiKeyName",
    "OAuth2AccessToken",
    "OAuth2RefreshToken",
    "OAuth2ClientSecret",
    "OAuth2Proxy",
    "CertificateThumbprint",
    "CertificateStore",
    "CertificateFile",
    "CertificateKeyFile",
    "CertificatePassword",
];

fn is_credential_key(key: &str) -> bool {
    CREDENTIAL_KEYS
        .iter()
        .any(|credential| key.eq_ignore_ascii_case(credential))
}

fn credential_visible(auth: AuthType, key: &str) -> bool {
    let matches = |keys: &[&str]| {
        keys.iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate))
    };
    match auth {
        AuthType::Anonymous => false,
        AuthType::UserPassword => matches(&["UID", "PWD"]),
        AuthType::Kerberos => matches(&["Trusted_Connection", "Integrated Security"]),
        AuthType::AccessToken => matches(&["AccessToken"]),
        AuthType::OAuth2 => false,
    }
}

/// Infer the selector from credential values already present in the plan.
/// The selector itself is never stored, so an existing DSN is reopened on the
/// family its stored credentials imply.
fn infer_auth_type(values: &BTreeMap<String, String>) -> Option<AuthType> {
    let non_blank = |key: &str| lookup(values, key).is_some_and(|value| !is_blank(value));
    if lookup(values, "Trusted_Connection").is_some_and(truthy)
        || lookup(values, "Integrated Security").is_some_and(truthy)
    {
        return Some(AuthType::Kerberos);
    }
    if [
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "OAuth2ClientSecret",
        "OAuth2Proxy",
    ]
    .iter()
    .any(|key| non_blank(key))
    {
        return Some(AuthType::OAuth2);
    }
    if non_blank("AccessToken") {
        return Some(AuthType::AccessToken);
    }
    match (non_blank("UID"), non_blank("PWD")) {
        // Username-only is no longer offered; keep a stored UID visible by
        // opening the DSN on the user/password family.
        (true, _) => Some(AuthType::UserPassword),
        _ => None,
    }
}

fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "sspi" | "1"
    )
}

fn falsey(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "false" | "no" | "0" | ""
    )
}

fn parse_bool(value: &str) -> bool {
    truthy(value)
}

fn is_blank(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t'))
}

/// The Win32 adapter. Construction allocates no window; `run` creates and
/// destroys one dialog window owned by `owner`.
pub struct Win32Dialog {
    owner: isize,
    tester: Box<dyn ConnectionTester>,
    enumerator: Box<dyn Enumerator>,
}

impl Win32Dialog {
    /// `owner` is the installer-supplied parent `HWND` as an isize; `tester`
    /// runs each Test click and `enumerator` each List click against the live
    /// host path.
    pub fn new(
        owner: isize,
        tester: Box<dyn ConnectionTester>,
        enumerator: Box<dyn Enumerator>,
    ) -> Self {
        Self {
            owner,
            tester,
            enumerator,
        }
    }

    /// Run the model's Test against this dialog's injected tester. The Win32
    /// handler reaches the same tester through `DialogState::test_connection`.
    #[cfg(test)]
    fn test_model(&mut self, model: &mut DialogModel) -> TestStatus {
        model.test_connection(self.tester.as_mut()).clone()
    }
}

impl SetupDialog for Win32Dialog {
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome {
        win32::run(
            self.owner,
            plan,
            self.tester.as_mut(),
            self.enumerator.as_mut(),
        )
    }
}

#[cfg(windows)]
mod win32 {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use windows_sys::Win32::Foundation::{
        ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, SIZE,
        WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontIndirectW, DEFAULT_GUI_FONT, DT_CALCRECT, DT_NOPREFIX,
        DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, GetMonitorInfoW, GetStockObject,
        GetSysColor, GetSysColorBrush, GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, HGDIOBJ,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SelectObject, SetBkMode,
        SetTextColor, TEXTMETRICW, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleHandleExW,
    };
    use windows_sys::Win32::UI::Controls::{INITCOMMONCONTROLSEX, InitCommonControlsEx};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, GetFocus, IsWindowEnabled, SetFocus,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, IsIconic, IsWindow, MSG,
        MessageBoxW, MoveWindow, NONCLIENTMETRICSW, PostQuitMessage, RegisterClassW, SM_CXSCREEN,
        SM_CYSCREEN, SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SendMessageW, SetWindowLongPtrW,
        SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, TranslateMessage,
        UnregisterClassW, WM_SETFONT, WNDCLASSW,
    };

    use super::{
        ConnectionTester, ControlKind, DialogField, DialogModel, DialogOutcome, DialogPlan,
        ES_AUTOHSCROLL, Enumerator, LABEL_GAP, MIN_LABEL_WIDTH, ROW_HEIGHT, WS_BORDER,
        control_kind, control_style, label_column_width, test_status_display_text,
    };

    // Window styles and messages; pinned so the adapter does not depend on the
    // SDK header spellings.
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
    #[cfg(test)]
    const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

    const WM_SETFONT_REDRAW: usize = 1;

    const ES_READONLY: u32 = 0x0800;
    const ES_MULTILINE: u32 = 0x0004;
    const ES_AUTOVSCROLL: u32 = 0x0040;
    const BS_AUTOCHECKBOX: u32 = 0x0000_0003;
    const BS_PUSHBUTTON: u32 = 0x0000_0000;
    const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
    const BS_TYPEMASK: u32 = 0x0000_000F;
    const BS_CHECKBOX: u32 = 0x0000_0002;
    const BS_3STATE: u32 = 0x0000_0005;
    const BS_AUTO3STATE: u32 = 0x0000_0006;
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    const CBS_HASSTRINGS: u32 = 0x0200;
    const SS_RIGHT: u32 = 0x0002;
    const SS_NOPREFIX: u32 = 0x0080;
    const SS_CENTERIMAGE: u32 = 0x0200;

    const WM_DESTROY: u32 = 0x0002;
    const WM_SIZE: u32 = 0x0005;
    const WM_CLOSE: u32 = 0x0010;
    const WM_COMMAND: u32 = 0x0111;
    #[cfg(test)]
    const WM_QUIT: u32 = 0x0012;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_VSCROLL: u32 = 0x0115;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_NOTIFY: u32 = 0x004E;
    const WM_CTLCOLORBTN: u32 = 0x0135;
    const WM_CTLCOLORSTATIC: u32 = 0x0138;

    const BN_CLICKED: u32 = 0;
    #[cfg(test)]
    const CBN_SELCHANGE: u32 = 1;
    const EN_CHANGE: u32 = 0x0300;

    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;
    const CB_ADDSTRING: u32 = 0x0143;
    const CB_GETCURSEL: u32 = 0x0147;
    const CB_SETCURSEL: u32 = 0x014E;
    #[cfg(test)]
    const CB_GETDROPPEDCONTROLRECT: u32 = 0x0152;
    const CB_GETITEMHEIGHT: u32 = 0x0154;
    const CB_SETITEMHEIGHT: u32 = 0x0153;

    const TCM_FIRST: u32 = 0x1300;
    const TCM_INSERTITEMW: u32 = TCM_FIRST + 62;
    const TCM_GETCURSEL: u32 = TCM_FIRST + 11;
    const TCM_ADJUSTRECT: u32 = TCM_FIRST + 40;
    const TCIF_TEXT: u32 = 0x0001;
    const TCN_SELCHANGE: u32 = 0xFFFF_FDD9;

    const SB_LINEUP: usize = 0;
    const SB_LINEDOWN: usize = 1;
    const SB_PAGEUP: usize = 2;
    const SB_PAGEDOWN: usize = 3;
    const SB_THUMBPOSITION: usize = 4;
    const SB_THUMBTRACK: usize = 5;
    const SB_TOP: usize = 6;
    const SB_BOTTOM: usize = 7;

    const SBS_VERT: u32 = 0x0001;
    const SBM_SETRANGE: u32 = 0x00E2;
    const SBM_SETPOS: u32 = 0x00E0;
    const WS_VSCROLL: u32 = 0x0020_0000;

    const VK_ESCAPE: usize = 0x1B;
    const VK_RETURN: usize = 0x0D;
    const VK_PRIOR: usize = 0x21;
    const VK_NEXT: usize = 0x22;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const GWLP_USERDATA: i32 = -21;
    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    #[cfg(test)]
    const GWLP_HINSTANCE: i32 = -6;
    #[cfg(test)]
    const PM_REMOVE: u32 = 0x0001;
    #[cfg(test)]
    const WM_APP: u32 = 0x8000;
    const COLOR_WINDOW: i32 = 5;
    const COLOR_WINDOWTEXT: i32 = 8;
    const COLOR_BTNFACE: i32 = 15;
    const COLOR_GRAYTEXT: i32 = 17;
    #[cfg(test)]
    const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    const MB_OK: u32 = 0;
    const MB_ICONWARNING: u32 = 0x0030;

    const TERMINAL_ID: i32 = 1;
    const CANCEL_ID: i32 = 2;
    const NAME_ID: i32 = 3;
    const TEST_ID: i32 = 4;
    const STATUS_ID: i32 = 5;
    const FIELD_ID_BASE: i32 = 100;

    const WINDOW_WIDTH: i32 = 500;
    // Fixed client height: with the dialog frame this is ~590 physical px at
    // 150% scaling, the height the eight-field layout needs. Keeping it
    // constant means changing auth type or status text never resizes the
    // window; the field page absorbs the difference.
    const WINDOW_CLIENT_HEIGHT: i32 = 354;
    const MARGIN: i32 = 8;
    const SECTION_GAP: i32 = MARGIN;
    const TAB_HEIGHT: i32 = 38;
    const NAME_HEIGHT: i32 = 34;
    const CONTROL_HEIGHT: i32 = 24;
    // A CBS_DROPDOWNLIST combo's closed window is its selection field plus
    // the frame, which adds 6 logical px at 96 DPI. Size the selection field
    // so the closed combo matches CONTROL_HEIGHT and the edit controls.
    const COMBO_FRAME_HEIGHT: i32 = 6;
    const COMBO_SELECTION_HEIGHT: i32 = CONTROL_HEIGHT - COMBO_FRAME_HEIGHT;
    const COMBO_VISIBLE_ITEMS: i32 = 6;
    const MAX_STATUS_LINES: i32 = 6;
    const SCROLL_WIDTH: i32 = 16;
    // Off-page field controls stay WS_VISIBLE (dialog tab navigation skips
    // hidden windows) but are parked outside the client area.
    const OFFSCREEN_Y: i32 = -10_000;

    #[derive(Clone)]
    struct Control {
        id: i32,
        key: String,
        kind: ControlKind,
        choices: Vec<String>,
        disabled: bool,
        label: HWND,
        input: HWND,
    }

    #[cfg(test)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum TestPanic {
        None,
        InitUi,
        LoopBody,
        WindowProc,
        GetMessageError,
    }

    #[cfg(test)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum TestScript {
        None,
        Close,
        QuitWith(i32),
    }

    #[cfg(test)]
    #[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
    struct UnregisterProbe {
        calls: usize,
        succeeded: bool,
    }

    #[cfg(test)]
    #[derive(Clone, Default)]
    struct RunProbe {
        window: isize,
        window_hinstance: isize,
        hinstance: isize,
        user_data_before_destroy: isize,
        window_alive_after_destroy: bool,
        status_text: String,
        class_name: Vec<u16>,
        class_existed_during_loop: bool,
        state_drops: usize,
    }

    #[cfg(test)]
    type ShowMessageHook = Box<dyn FnOnce(&str)>;

    #[cfg(test)]
    thread_local! {
        static TEST_PANIC: Cell<TestPanic> = const { Cell::new(TestPanic::None) };
        static TEST_SCRIPT: Cell<TestScript> = const { Cell::new(TestScript::None) };
        static HEADLESS: Cell<bool> = const { Cell::new(false) };
        static SHOW_MESSAGE_HOOK: RefCell<Option<ShowMessageHook>> = const { RefCell::new(None) };
        static CLASS_NAME_OVERRIDE: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
        static LAST_RUN_PROBE: RefCell<RunProbe> = RefCell::new(RunProbe::default());
        static DIALOG_STATE_DROPS: Cell<usize> = const { Cell::new(0) };
        static UNREGISTER_FAILURES: Cell<usize> = const { Cell::new(0) };
        static LAST_UNREGISTER_PROBE: Cell<UnregisterProbe> =
            const { Cell::new(UnregisterProbe { calls: 0, succeeded: false }) };
        static FORCE_MODULE_HANDLE_FAILURE: Cell<bool> = const { Cell::new(false) };
    }

    #[cfg(test)]
    fn test_panic() -> TestPanic {
        TEST_PANIC.with(Cell::get)
    }

    #[cfg(test)]
    fn set_test_panic(panic: TestPanic) {
        TEST_PANIC.with(|cell| cell.set(panic));
    }

    #[cfg(test)]
    fn set_test_script(script: TestScript) {
        TEST_SCRIPT.with(|cell| cell.set(script));
    }

    #[cfg(test)]
    fn set_headless(headless: bool) {
        HEADLESS.with(|cell| cell.set(headless));
    }

    fn headless() -> bool {
        #[cfg(test)]
        {
            HEADLESS.with(Cell::get)
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    #[cfg(test)]
    fn set_show_message_hook(hook: impl FnOnce(&str) + 'static) {
        SHOW_MESSAGE_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
    }

    #[cfg(test)]
    fn set_class_name_override(name: Option<Vec<u16>>) {
        CLASS_NAME_OVERRIDE.with(|slot| *slot.borrow_mut() = name);
    }

    #[cfg(test)]
    fn set_unregister_failures(count: usize) {
        UNREGISTER_FAILURES.with(|cell| cell.set(count));
    }

    #[cfg(test)]
    fn last_unregister_probe() -> UnregisterProbe {
        LAST_UNREGISTER_PROBE.with(Cell::get)
    }

    #[cfg(test)]
    fn set_module_handle_failure(fail: bool) {
        FORCE_MODULE_HANDLE_FAILURE.with(|cell| cell.set(fail));
    }

    #[cfg(test)]
    fn last_run_probe() -> RunProbe {
        LAST_RUN_PROBE.with(|probe| {
            let mut probe = probe.borrow().clone();
            probe.state_drops = DIALOG_STATE_DROPS.with(Cell::get);
            probe
        })
    }

    #[cfg(test)]
    fn maybe_panic(which: TestPanic) {
        if test_panic() == which {
            panic!("test-injected panic: {which:?}");
        }
    }

    #[cfg(test)]
    fn reset_run_probe() {
        LAST_RUN_PROBE.with(|probe| *probe.borrow_mut() = RunProbe::default());
    }

    #[cfg(test)]
    fn record_hinstance(hinstance: HINSTANCE) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().hinstance = hinstance as isize);
    }

    #[cfg(test)]
    fn record_window(hwnd: HWND) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window = hwnd as isize);
    }

    #[cfg(test)]
    fn record_window_hinstance(hwnd: HWND) {
        // SAFETY: hwnd is a live window.
        let hinstance = unsafe { GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) };
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window_hinstance = hinstance);
    }

    #[cfg(test)]
    fn record_user_data_before_destroy(user_data: isize) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().user_data_before_destroy = user_data);
    }

    #[cfg(test)]
    fn record_window_alive_after_destroy(alive: bool) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window_alive_after_destroy = alive);
    }

    #[cfg(test)]
    fn record_status_text(text: String) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().status_text = text);
    }

    #[cfg(test)]
    fn record_class_name(name: &[u16]) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().class_name = name.to_vec());
    }

    #[cfg(test)]
    fn record_class_during_loop(existed: bool) {
        LAST_RUN_PROBE.with(|probe| probe.borrow_mut().class_existed_during_loop = existed);
    }

    struct DialogState<'a> {
        model: RefCell<DialogModel>,
        tester: RefCell<&'a mut dyn ConnectionTester>,
        outcome: RefCell<Option<DialogOutcome>>,
        done: Cell<bool>,
        panicked: Cell<bool>,
        tab: Cell<HWND>,
        scroll: Cell<HWND>,
        name_label: Cell<HWND>,
        name_edit: Cell<HWND>,
        terminal: Cell<HWND>,
        cancel: Cell<HWND>,
        test: Cell<HWND>,
        status: Cell<HWND>,
        controls: RefCell<Vec<Control>>,
        field_top: Cell<i32>,
        field_page: Cell<i32>,
        input_width: Cell<i32>,
        input_x: Cell<i32>,
        label_column_width: Cell<i32>,
        page_top: Cell<i32>,
        tab_height: Cell<i32>,
        status_top: Cell<i32>,
        status_height: Cell<i32>,
        button_y: Cell<i32>,
        line_height: Cell<i32>,
        max_status_height: Cell<i32>,
        combo_item_height: Cell<i32>,
        font: Cell<HFONT>,
        font_is_stock: Cell<bool>,
    }

    impl<'a> DialogState<'a> {
        fn new(
            plan: &DialogPlan,
            tester: &'a mut dyn ConnectionTester,
            _enumerator: &'a mut dyn Enumerator,
        ) -> Self {
            Self {
                model: RefCell::new(DialogModel::new(plan)),
                tester: RefCell::new(tester),
                outcome: RefCell::new(None),
                done: Cell::new(false),
                panicked: Cell::new(false),
                tab: Cell::new(ptr::null_mut()),
                scroll: Cell::new(ptr::null_mut()),
                name_label: Cell::new(ptr::null_mut()),
                name_edit: Cell::new(ptr::null_mut()),
                terminal: Cell::new(ptr::null_mut()),
                cancel: Cell::new(ptr::null_mut()),
                test: Cell::new(ptr::null_mut()),
                status: Cell::new(ptr::null_mut()),
                controls: RefCell::new(Vec::new()),
                field_top: Cell::new(MARGIN),
                field_page: Cell::new(0),
                input_width: Cell::new(0),
                input_x: Cell::new(MARGIN),
                label_column_width: Cell::new(MIN_LABEL_WIDTH),
                page_top: Cell::new(MARGIN),
                tab_height: Cell::new(0),
                status_top: Cell::new(MARGIN),
                status_height: Cell::new(0),
                button_y: Cell::new(MARGIN),
                line_height: Cell::new(16),
                max_status_height: Cell::new(16 * MAX_STATUS_LINES),
                combo_item_height: Cell::new(16),
                font: Cell::new(ptr::null_mut()),
                font_is_stock: Cell::new(false),
            }
        }

        /// Run the model's Test against the injected tester; the dialog never
        /// chooses a tester of its own.
        fn test_connection(&self) {
            let mut model = self.model.borrow_mut();
            let mut tester = self.tester.borrow_mut();
            let _ = model.test_connection(&mut **tester);
        }
    }

    #[cfg(test)]
    impl Drop for DialogState<'_> {
        fn drop(&mut self) {
            DIALOG_STATE_DROPS.with(|count| count.set(count.get() + 1));
        }
    }

    /// Owns the single `Box::into_raw` allocation and reclaims it with
    /// `Box::from_raw` exactly once.
    struct StateBox<'a> {
        ptr: *mut DialogState<'a>,
    }

    impl<'a> StateBox<'a> {
        fn new(state: Box<DialogState<'a>>) -> Self {
            Self {
                ptr: Box::into_raw(state),
            }
        }

        fn as_ref(&self) -> &DialogState<'a> {
            // SAFETY: the pointer came from `Box::into_raw` and is non-null until
            // `take` moves it out.
            unsafe { &*self.ptr }
        }

        fn raw(&self) -> *mut DialogState<'a> {
            self.ptr
        }

        fn take(mut self) -> Box<DialogState<'a>> {
            let ptr = std::mem::replace(&mut self.ptr, ptr::null_mut());
            // SAFETY: the pointer came from `Box::into_raw` and is taken once.
            unsafe { Box::from_raw(ptr) }
        }
    }

    impl Drop for StateBox<'_> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                let ptr = std::mem::replace(&mut self.ptr, ptr::null_mut());
                // SAFETY: the pointer came from `Box::into_raw` and is dropped
                // once if `take` did not run.
                unsafe {
                    drop(Box::from_raw(ptr));
                }
            }
        }
    }

    /// One window class registration. `owned` is true only when this call's
    /// `RegisterClassW` created the class.
    struct ClassRegistration {
        name: Vec<u16>,
        hinstance: HINSTANCE,
        owned: bool,
    }

    /// Bounded attempts made to unregister an owned class before recording
    /// the failure.
    const UNREGISTER_ATTEMPTS: usize = 3;

    /// Set when an owned class could not be unregistered within the retry
    /// budget, so the failed outcome is recorded in production too.
    static UNREGISTER_FAILED: AtomicBool = AtomicBool::new(false);

    #[cfg(test)]
    fn unregister_failed() -> bool {
        UNREGISTER_FAILED.load(Ordering::Acquire)
    }

    /// Attempt one `UnregisterClassW` call. A test-only seam can force the
    /// first calls to fail so the retry path is exercised deterministically.
    fn try_unregister_class(name: &[u16], hinstance: HINSTANCE) -> bool {
        #[cfg(test)]
        if UNREGISTER_FAILURES.with(|cell| {
            let remaining = cell.get();
            if remaining > 0 {
                cell.set(remaining - 1);
                true
            } else {
                false
            }
        }) {
            return false;
        }
        // SAFETY: `name` is a NUL-terminated buffer that outlives the call and
        // `hinstance` is the module handle that registered the class.
        unsafe { UnregisterClassW(name.as_ptr(), hinstance) != 0 }
    }

    impl ClassRegistration {
        /// Unregister the class when this registration owns it, retrying a
        /// bounded number of times and recording the outcome. A reused class
        /// is left registered.
        unsafe fn unregister(self) {
            if !self.owned {
                return;
            }
            UNREGISTER_FAILED.store(false, Ordering::Release);
            let mut attempts = 0;
            while attempts < UNREGISTER_ATTEMPTS {
                attempts += 1;
                let removed = try_unregister_class(&self.name, self.hinstance);
                #[cfg(test)]
                if removed || attempts == UNREGISTER_ATTEMPTS {
                    LAST_UNREGISTER_PROBE.with(|probe| {
                        probe.set(UnregisterProbe {
                            calls: attempts,
                            succeeded: removed,
                        });
                    });
                }
                if removed {
                    return;
                }
            }
            // Record the failed outcome in production; a leftover class is
            // repaired by the next registration's reuse path.
            UNREGISTER_FAILED.store(true, Ordering::Release);
        }
    }

    /// The per-module window class name: `FlexOdbcSetupDialog_<hex HINSTANCE>`.
    fn dialog_class_name(hinstance: HINSTANCE) -> Vec<u16> {
        format!("FlexOdbcSetupDialog_{:X}\0", hinstance as usize)
            .encode_utf16()
            .collect()
    }

    /// Monotonic counter that keeps every dialog run's window class unique.
    static RUN_CLASS_SERIAL: AtomicU64 = AtomicU64::new(0);

    fn run_class_name(hinstance: HINSTANCE) -> Vec<u16> {
        #[cfg(test)]
        if let Some(name) = CLASS_NAME_OVERRIDE.with(|slot| slot.borrow().clone()) {
            return name;
        }
        let base = dialog_class_name(hinstance);
        let serial = RUN_CLASS_SERIAL.fetch_add(1, Ordering::Relaxed);
        let stem = String::from_utf16_lossy(&base[..base.len() - 1]);
        format!("{stem}_{serial}\0").encode_utf16().collect()
    }

    /// The module that owns `window_proc`, or `None` when the lookup fails.
    fn dialog_module_handle() -> Option<HINSTANCE> {
        let mut module: HINSTANCE = ptr::null_mut();
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        // SAFETY: `window_proc` is an address inside this module and the
        // unchanged-refcount flag adds no reference to release.
        let ok = unsafe {
            GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut module)
        };
        #[cfg(test)]
        let ok = if FORCE_MODULE_HANDLE_FAILURE.with(Cell::get) {
            0
        } else {
            ok
        };
        if ok == 0 || module.is_null() {
            None
        } else {
            Some(module)
        }
    }

    fn init_common_controls() {
        static INIT: OnceLock<()> = OnceLock::new();
        // SAFETY: zeroed INITCOMMONCONTROLSEX is valid and the call takes it by
        // pointer.
        INIT.get_or_init(|| unsafe {
            let mut init: INITCOMMONCONTROLSEX = std::mem::zeroed();
            init.dwSize = std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32;
            // ICC_TAB_CLASSES
            init.dwICC = 0x0000_0008;
            InitCommonControlsEx(&init);
        });
    }

    fn register_dialog_class(name: &[u16], hinstance: HINSTANCE) -> Result<ClassRegistration, ()> {
        if name.is_empty() || name[0] == 0 || name.last() != Some(&0) {
            return Err(());
        }
        // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and outlives
        // the call, and `window_proc` matches the WNDPROC ABI.
        let atom = unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.style = 0x0001 | 0x0002; // CS_VREDRAW | CS_HREDRAW
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = hinstance;
            class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
            class.lpszClassName = name.as_ptr();
            RegisterClassW(&class)
        };
        if atom != 0 {
            return Ok(ClassRegistration {
                name: name.to_vec(),
                hinstance,
                owned: true,
            });
        }
        // SAFETY: GetLastError has no preconditions.
        let error = unsafe { GetLastError() };
        if error == ERROR_CLASS_ALREADY_EXISTS {
            return Ok(ClassRegistration {
                name: name.to_vec(),
                hinstance,
                owned: false,
            });
        }
        Err(())
    }

    #[cfg(test)]
    fn class_exists(hinstance: HINSTANCE, name: &[u16]) -> bool {
        // SAFETY: zeroed WNDCLASSEXW is valid and name is NUL-terminated.
        unsafe {
            let mut info: windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW =
                std::mem::zeroed();
            info.cbSize = std::mem::size_of_val(&info) as u32;
            windows_sys::Win32::UI::WindowsAndMessaging::GetClassInfoExW(
                hinstance,
                name.as_ptr(),
                &mut info,
            ) != 0
        }
    }

    /// RAII owner of the dialog window and its class registration.
    struct DialogWindowGuard<'state, 'inner> {
        hwnd: HWND,
        class: Option<ClassRegistration>,
        armed: bool,
        state: Option<&'state DialogState<'inner>>,
    }

    impl<'state, 'inner> DialogWindowGuard<'state, 'inner> {
        #[cfg(test)]
        fn new(hwnd: HWND, class: ClassRegistration) -> Self {
            Self {
                hwnd,
                class: Some(class),
                armed: true,
                state: None,
            }
        }

        fn with_state(
            hwnd: HWND,
            class: ClassRegistration,
            state: &'state DialogState<'inner>,
        ) -> Self {
            Self {
                hwnd,
                class: Some(class),
                armed: true,
                state: Some(state),
            }
        }

        fn cleanup(&mut self) {
            if !self.armed {
                return;
            }
            self.armed = false;
            // SAFETY: `hwnd` is null-checked and `IsWindow` validates it.
            let live = !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) } != 0;
            if live {
                // SAFETY: hwnd is a live window; clearing user data first makes
                // a re-entrant WM_DESTROY see a null state.
                unsafe {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(self.hwnd);
                }
            }
            if let Some(class) = self.class.take() {
                // SAFETY: the class is no longer used by a window.
                unsafe {
                    class.unregister();
                }
            }
        }
    }

    impl Drop for DialogWindowGuard<'_, '_> {
        fn drop(&mut self) {
            self.cleanup();
            if let Some(state) = self.state {
                release_font(state);
            }
        }
    }

    // SAFETY: hwnd is null, live, or already destroyed.
    unsafe fn clear_user_data_and_destroy(hwnd: HWND) {
        if hwnd.is_null() {
            return;
        }
        // SAFETY: `hwnd` is non-null; `IsWindow` validates it.
        let live = unsafe { IsWindow(hwnd) } != 0;
        if !live {
            #[cfg(test)]
            record_window_alive_after_destroy(false);
            return;
        }
        // SAFETY: hwnd is a live window; clearing user data before DestroyWindow
        // makes a re-entrant WM_DESTROY see a null state.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        }
        #[cfg(test)]
        record_user_data_before_destroy(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) });
        // SAFETY: hwnd is a live window.
        unsafe {
            DestroyWindow(hwnd);
        }
        #[cfg(test)]
        record_window_alive_after_destroy(unsafe { IsWindow(hwnd) } != 0);
    }

    fn next_get_message_result() -> Option<i32> {
        #[cfg(test)]
        if test_panic() == TestPanic::GetMessageError {
            set_test_panic(TestPanic::None);
            return Some(-1);
        }
        None
    }

    #[cfg(test)]
    unsafe fn run_test_script(hwnd: HWND) {
        match TEST_SCRIPT.with(Cell::get) {
            TestScript::None => {}
            TestScript::Close => {
                // SAFETY: hwnd is a live window on this thread.
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
            TestScript::QuitWith(code) => {
                // SAFETY: PostQuitMessage posts to the calling thread.
                unsafe {
                    PostQuitMessage(code);
                }
            }
        }
    }

    /// Center `width` by `height` on `anchor` (or on `work` when there is no
    /// anchor), then clamp so the whole dialog stays inside the work area.
    fn centered_position(anchor: Option<RECT>, work: RECT, width: i32, height: i32) -> (i32, i32) {
        let (left, top, right, bottom) = match anchor {
            Some(rect) => (rect.left, rect.top, rect.right, rect.bottom),
            None => (work.left, work.top, work.right, work.bottom),
        };
        let x = left + (right - left - width) / 2;
        let y = top + (bottom - top - height) / 2;
        let max_x = (work.right - width).max(work.left);
        let max_y = (work.bottom - height).max(work.top);
        (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
    }

    /// The work area of the monitor nearest to `owner`, falling back to the
    /// primary monitor and finally the full screen.
    fn monitor_work_area(owner: HWND) -> RECT {
        // SAFETY: `MONITORINFO` is plain-old data and zero is valid.
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        // SAFETY: a null handle asks for the primary monitor; a live handle is
        // validated by the system. Both return the nearest monitor.
        let monitor = unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) };
        if !monitor.is_null() {
            // SAFETY: monitor is non-null and info is a valid out-parameter.
            if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                return info.rcWork;
            }
        }
        // SAFETY: `RECT` is plain-old data and zero is valid.
        let mut work: RECT = unsafe { std::mem::zeroed() };
        // SAFETY: work is a valid out-parameter for SPI_GETWORKAREA.
        if unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0)
        } != 0
        {
            return work;
        }
        // SAFETY: both metrics queries take a constant index.
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        // SAFETY: both metrics queries take a constant index.
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        }
    }

    /// Place the dialog centered on its owner window when the installer passed
    /// a live, non-minimized handle; otherwise center it on the monitor work
    /// area. Either way the result is clamped inside that work area.
    fn dialog_position(owner: isize, width: i32, height: i32) -> (i32, i32) {
        let owner_hwnd = owner as HWND;
        let work = monitor_work_area(owner_hwnd);
        let mut anchor = None;
        if !owner_hwnd.is_null() {
            // SAFETY: IsWindow validates the installer-supplied handle.
            let live = unsafe { IsWindow(owner_hwnd) } != 0;
            // SAFETY: owner_hwnd is live when IsIconic is called.
            let iconic = live && unsafe { IsIconic(owner_hwnd) } != 0;
            if live && !iconic {
                // SAFETY: `RECT` is plain-old data and zero is valid.
                let mut rect: RECT = unsafe { std::mem::zeroed() };
                // SAFETY: owner_hwnd is live and rect is a valid out-parameter.
                if unsafe { GetWindowRect(owner_hwnd, &mut rect) } != 0
                    && rect.right > rect.left
                    && rect.bottom > rect.top
                {
                    anchor = Some(rect);
                }
            }
        }
        centered_position(anchor, work, width, height)
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn run(
        owner: isize,
        plan: &DialogPlan,
        tester: &mut dyn ConnectionTester,
        _enumerator: &mut dyn Enumerator,
    ) -> DialogOutcome {
        init_common_controls();
        #[cfg(test)]
        reset_run_probe();
        let state = Box::new(DialogState::new(plan, tester, _enumerator));
        let title = format!("flex-odbc setup: {}", state.model.borrow().terminal_label());
        let Some(hinstance) = dialog_module_handle() else {
            return state.model.borrow().cancel();
        };
        let class_name = run_class_name(hinstance);
        let class = match register_dialog_class(&class_name, hinstance) {
            Ok(class) => class,
            Err(()) => return state.model.borrow().cancel(),
        };
        #[cfg(test)]
        {
            record_hinstance(hinstance);
            record_class_name(&class_name);
        }
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let client_height = initial_client_height();
        // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
        let mut window_rect = RECT {
            left: 0,
            top: 0,
            right: WINDOW_WIDTH,
            bottom: client_height,
        };
        // SAFETY: `window_rect` is a valid in/out rectangle and the style flags
        // match the window created below.
        unsafe {
            AdjustWindowRectEx(&mut window_rect, style, 0, WS_EX_DLGMODALFRAME);
        }
        let window_width = window_rect.right - window_rect.left;
        let window_height = window_rect.bottom - window_rect.top;
        let (window_x, window_y) = dialog_position(owner, window_width, window_height);
        // SAFETY: class_name and title are NUL-terminated buffers alive for the
        // call; owner is the installer-supplied window handle and no Rust
        // reference is passed as the creation parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_DLGMODALFRAME,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                window_x,
                window_y,
                window_width,
                window_height,
                owner as HWND,
                ptr::null_mut(),
                hinstance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            // SAFETY: this call's registration is unused because no window was
            // created.
            unsafe { class.unregister() };
            release_font(&state);
            return state.model.borrow().cancel();
        }
        #[cfg(test)]
        {
            record_window(hwnd);
            record_window_hinstance(hwnd);
        }
        let state_box = StateBox::new(state);
        let state_ref = state_box.as_ref();
        let mut guard = DialogWindowGuard::with_state(hwnd, class, state_ref);
        // SAFETY: hwnd is live and state_box owns the state until teardown.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_box.raw() as isize);
        }

        // SAFETY: `hwnd` is live and `state_ref` stays valid until teardown.
        let init = || unsafe { init_ui(hwnd, state_ref) };
        let mut internal_error = catch_unwind(AssertUnwindSafe(init)).is_err();
        if !internal_error {
            #[cfg(test)]
            unsafe {
                run_test_script(hwnd);
            }
            if !headless() {
                // SAFETY: hwnd is live and init_ui populated its controls.
                unsafe {
                    ShowWindow(hwnd, SW_SHOW);
                    focus_initial(state_ref);
                    reveal_focus(state_ref);
                }
            }
            #[cfg(test)]
            record_class_during_loop(class_exists(hinstance, &class_name));

            // SAFETY: MSG is plain-old data and all-zero is a valid bit pattern.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            loop {
                if state_ref.done.get() {
                    break;
                }
                let result = match next_get_message_result() {
                    Some(result) => result,
                    // SAFETY: message is a valid out-parameter; a null window
                    // filter retrieves this thread's messages.
                    None => unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) },
                };
                if result == 0 {
                    // SAFETY: GetMessageW returned WM_QUIT and its exit code is
                    // in wParam; re-post it so the host sees it.
                    unsafe {
                        PostQuitMessage(message.wParam as i32);
                    }
                    break;
                }
                if result == -1 {
                    internal_error = true;
                    break;
                }
                // SAFETY: `hwnd` and `state_ref` stay live through the loop.
                let step = catch_unwind(AssertUnwindSafe(|| unsafe {
                    dispatch_loop_message(hwnd, state_ref, &message)
                }));
                if step.is_err() {
                    internal_error = true;
                    break;
                }
            }
        }

        if internal_error {
            // SAFETY: hwnd is the dialog window or already destroyed; state and
            // guard outlive the call.
            unsafe {
                finish_internal_error(hwnd, state_ref, &mut guard);
            }
            drop(guard);
            drop(state_box.take());
            return DialogOutcome::Cancel;
        }

        let outcome = state_ref
            .outcome
            .borrow_mut()
            .take()
            .unwrap_or(DialogOutcome::Cancel);
        #[cfg(test)]
        if unsafe { IsWindow(hwnd) } != 0 {
            let status = state_ref.status.get();
            let text = if status.is_null() {
                String::new()
            } else {
                // SAFETY: the status control is a live child of hwnd.
                unsafe { window_text(status) }
            };
            record_status_text(text);
        }
        // SAFETY: hwnd is the dialog window or already destroyed; teardown
        // clears user data before destroying.
        unsafe {
            clear_user_data_and_destroy(hwnd);
        }
        // The window and every child are gone, so the shared font is no longer
        // selected into a live control.
        release_font(state_ref);
        guard.cleanup();
        drop(guard);
        drop(state_box.take());
        outcome
    }

    // SAFETY: hwnd is live or was destroyed by a handled message; state outlives
    // the message loop.
    unsafe fn dispatch_loop_message(hwnd: HWND, state: &DialogState<'_>, message: &MSG) {
        // Key and wheel messages go to the focused or hovered child, so handle
        // them here before dispatch to make them work from a field.
        if message.message == WM_KEYDOWN {
            match message.wParam {
                VK_ESCAPE => {
                    let outcome = state.model.borrow().cancel();
                    // SAFETY: hwnd is live and state outlives the loop.
                    unsafe { finish(hwnd, state, outcome) };
                    return;
                }
                VK_PRIOR => {
                    let page = state.field_page.get();
                    // SAFETY: hwnd is live and state outlives the loop.
                    unsafe { scroll_by(hwnd, state, -page) };
                    return;
                }
                VK_NEXT => {
                    let page = state.field_page.get();
                    // SAFETY: hwnd is live and state outlives the loop.
                    unsafe { scroll_by(hwnd, state, page) };
                    return;
                }
                _ => {}
            }
        }
        if message.message == WM_MOUSEWHEEL {
            let delta = (((message.wParam >> 16) & 0xffff) as i16) as i32;
            let step = -(delta / 120) * ROW_HEIGHT * 3;
            // SAFETY: hwnd is live and state outlives the loop.
            unsafe { scroll_by(hwnd, state, step) };
            return;
        }

        // SAFETY: message was filled by GetMessageW and hwnd is live; the
        // dialog keyboard handling moves focus among the WS_TABSTOP controls and
        // consumes the key it processes.
        if unsafe { IsDialogMessageW(hwnd, message) } != 0 {
            if !headless() {
                // SAFETY: state owns live controls; the focused control was just
                // changed.
                unsafe { reveal_focus(state) };
            }
            return;
        }

        // Enter activates the terminal action when the dialog keyboard handling
        // did not take it, so a focused button or an open dropdown is never
        // submitted twice.
        if message.message == WM_KEYDOWN && message.wParam == VK_RETURN {
            // SAFETY: hwnd is live and state outlives the loop.
            unsafe { submit(hwnd, state) };
            return;
        }

        // SAFETY: message was filled by GetMessageW and the dispatch target is
        // this thread's window whose user data is state.
        unsafe {
            TranslateMessage(message);
            DispatchMessageW(message);
        }

        #[cfg(test)]
        maybe_panic(TestPanic::LoopBody);
    }

    // SAFETY: hwnd is the dialog window or already destroyed; state outlives the
    // call and guard owns the window and class cleanup.
    unsafe fn finish_internal_error(
        hwnd: HWND,
        state: &DialogState<'_>,
        guard: &mut DialogWindowGuard,
    ) {
        state.panicked.set(true);
        state.done.set(true);
        state.model.borrow_mut().mark_internal_error();
        let text = {
            let model = state.model.borrow();
            test_status_display_text(&model)
        };
        let status = state.status.get();
        // SAFETY: a non-null status handle is a child of hwnd; IsWindow
        // validates it after a post-dispatch panic destroyed the window.
        let status_live = !status.is_null() && unsafe { IsWindow(status) } != 0;
        if status_live {
            let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            // SAFETY: status is a live control and wide is NUL-terminated.
            unsafe {
                SetWindowTextW(status, wide.as_ptr());
            }
            #[cfg(test)]
            record_status_text(unsafe { window_text(status) });
        } else {
            #[cfg(test)]
            record_status_text(text);
        }
        // SAFETY: hwnd is live or already destroyed.
        unsafe {
            clear_user_data_and_destroy(hwnd);
        }
        release_font(state);
        guard.cleanup();
    }

    /// The system message font, or `DEFAULT_GUI_FONT` when the system metrics
    /// are unavailable. The boolean marks the stock fallback, which must not
    /// be deleted.
    fn ui_font() -> (HFONT, bool) {
        // SAFETY: `NONCLIENTMETRICSW` is plain-old data and all-zero is valid.
        let mut metrics: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
        metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        // SAFETY: the size field is set and `metrics` is a writable
        // out-parameter for `SPI_GETNONCLIENTMETRICS`.
        let loaded = unsafe {
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                &mut metrics as *mut NONCLIENTMETRICSW as *mut c_void,
                0,
            )
        };
        if loaded != 0 {
            // SAFETY: `lfMessageFont` was filled by the successful call and
            // `CreateFontIndirectW` only reads it.
            let font = unsafe { CreateFontIndirectW(&metrics.lfMessageFont) };
            if !font.is_null() {
                return (font, false);
            }
        }
        // SAFETY: `DEFAULT_GUI_FONT` is a process-owned stock object that
        // `GetStockObject` does not require the caller to delete.
        let stock = unsafe { GetStockObject(DEFAULT_GUI_FONT) };
        (stock, true)
    }

    /// Select the dialog font into one child control.
    ///
    /// SAFETY: `control` is null or a live child window.
    unsafe fn set_control_font(control: HWND, font: HFONT) {
        if !control.is_null() && !font.is_null() {
            // SAFETY: `control` is live and `font` outlives it; wParam carries
            // the handle and the non-zero lParam asks for a redraw.
            unsafe {
                SendMessageW(
                    control,
                    WM_SETFONT,
                    font as usize,
                    WM_SETFONT_REDRAW as isize,
                );
            }
        }
    }

    /// Delete the owned font once; the stock fallback is left to the system.
    fn release_font(state: &DialogState<'_>) {
        let font = state.font.get();
        if !font.is_null() && !state.font_is_stock.get() {
            // SAFETY: the handle came from `CreateFontIndirectW` and is not
            // selected into any live control at this point.
            unsafe {
                DeleteObject(font);
            }
        }
        state.font.set(ptr::null_mut());
        state.font_is_stock.set(false);
    }

    /// Create the dialog font once if the caller has not already done so.
    fn ensure_font(state: &DialogState<'_>) {
        if state.font.get().is_null() {
            let (font, is_stock) = ui_font();
            state.font.set(font);
            state.font_is_stock.set(is_stock);
        }
    }

    /// A memory DC with the dialog font selected, for measuring labels and
    /// wrapped status text.
    struct TextMeasure {
        hdc: HDC,
        old_font: HGDIOBJ,
        line_height: i32,
    }

    impl TextMeasure {
        /// SAFETY: `font` is a live font handle or null.
        unsafe fn new(font: HFONT) -> Self {
            // SAFETY: a null reference DC creates a memory DC compatible with
            // the screen.
            let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            if hdc.is_null() {
                return Self {
                    hdc,
                    old_font: ptr::null_mut(),
                    line_height: 16,
                };
            }
            // SAFETY: `hdc` is a live DC and `font` is a live font or null.
            let old_font = unsafe { SelectObject(hdc, font as HGDIOBJ) };
            // SAFETY: `TEXTMETRICW` is plain-old data and all-zero is valid.
            let mut metrics: TEXTMETRICW = unsafe { std::mem::zeroed() };
            // SAFETY: `hdc` is live and `metrics` is a valid out-parameter.
            let ok = unsafe { GetTextMetricsW(hdc, &mut metrics) };
            let line_height = if ok != 0 { metrics.tmHeight.max(1) } else { 16 };
            Self {
                hdc,
                old_font,
                line_height,
            }
        }

        fn width(&self, text: &str) -> i32 {
            if self.hdc.is_null() {
                return text.chars().count() as i32 * 8;
            }
            let wide: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: `SIZE` is plain-old data and all-zero is valid.
            let mut size: SIZE = unsafe { std::mem::zeroed() };
            // SAFETY: `self.hdc` is live, `wide` outlives the call, and `size`
            // is a valid out-parameter.
            let ok = unsafe {
                GetTextExtentPoint32W(self.hdc, wide.as_ptr(), wide.len() as i32, &mut size)
            };
            if ok != 0 { size.cx } else { 0 }
        }

        fn wrapped_height(&self, text: &str, width: i32) -> i32 {
            if text.is_empty() || width <= 0 {
                return 0;
            }
            if self.hdc.is_null() {
                return self.line_height;
            }
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: 0,
            };
            // SAFETY: `self.hdc` is live, `wide` outlives the call, and `rect`
            // is a valid in/out rectangle for `DT_CALCRECT`.
            unsafe {
                DrawTextW(
                    self.hdc,
                    wide.as_ptr(),
                    wide.len() as i32,
                    &mut rect,
                    DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                );
            }
            (rect.bottom - rect.top).max(0)
        }
    }

    impl Drop for TextMeasure {
        fn drop(&mut self) {
            if !self.hdc.is_null() {
                // SAFETY: `self.hdc` is the memory DC created in `new` and
                // `self.old_font` is the object it replaced.
                unsafe {
                    SelectObject(self.hdc, self.old_font);
                    DeleteDC(self.hdc);
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    struct Layout {
        tabs_len: usize,
        tab_height: i32,
        page_top: i32,
        name_top: i32,
        field_top: i32,
        field_page: i32,
        label_column_width: i32,
        input_x: i32,
        input_width: i32,
        status_top: i32,
        status_height: i32,
        status_needed_height: i32,
        button_y: i32,
        client_height: i32,
        line_height: i32,
        max_status_height: i32,
        combo_item_height: i32,
    }

    fn clamp_status_height(needed: i32, line_height: i32, max_status_height: i32) -> i32 {
        // The status edit has a 1px border on each side; keep at least one
        // full line of client text visible even when the measured line height
        // is smaller than the shared control height.
        let minimum = CONTROL_HEIGHT.max(line_height + 2);
        needed
            .saturating_add(2)
            .max(minimum)
            .min(max_status_height.max(minimum))
    }

    fn compute_layout(
        state: &DialogState<'_>,
        width: i32,
        measure: &TextMeasure,
        combo_item_height: i32,
    ) -> Layout {
        let line_height = measure.line_height;
        let max_status_height = MAX_STATUS_LINES * line_height;
        let (tabs_len, name_present, test_text, labels) = {
            let model = state.model.borrow();
            let tabs = model.tabs();
            let active_fields = tabs
                .get(model.active_tab())
                .map(|tab| tab.fields.clone())
                .unwrap_or_default();
            let mut labels = Vec::new();
            if model.name_present() {
                labels.push("Data source name:".to_owned());
            }
            for field in &active_fields {
                if control_kind(field) != ControlKind::Checkbox {
                    labels.push(field.label.clone());
                }
            }
            (
                tabs.len(),
                model.name_present(),
                test_status_display_text(&model),
                labels,
            )
        };
        let measured: Vec<i32> = labels.iter().map(|label| measure.width(label)).collect();
        let label_width = label_column_width(&measured);
        let input_x = MARGIN + label_width + LABEL_GAP;
        let input_width = (width - 2 * MARGIN - label_width - LABEL_GAP - SCROLL_WIDTH).max(0);
        let tab_height = if tabs_len > 1 { TAB_HEIGHT } else { 0 };
        let page_top = MARGIN + tab_height + if tab_height > 0 { MARGIN } else { 0 };
        let name_top = page_top;
        let field_top = if name_present {
            page_top + NAME_HEIGHT
        } else {
            page_top
        };
        let status_width = (width - 2 * MARGIN).max(0);
        let text_width = (status_width - 4).max(1);
        let status_needed_height = measure.wrapped_height(&test_text, text_width);
        let status_height =
            clamp_status_height(status_needed_height, line_height, max_status_height);
        let client_height = WINDOW_CLIENT_HEIGHT;
        let button_y = client_height - MARGIN - CONTROL_HEIGHT;
        let status_top = button_y - SECTION_GAP - status_height;
        // The field page fills the space between the fixed top rows and the
        // bottom-anchored status/button rows. Content taller than the page
        // scrolls; shorter content leaves the space empty.
        let field_page = (status_top - SECTION_GAP - field_top).max(0);
        Layout {
            tabs_len,
            tab_height,
            page_top,
            name_top,
            field_top,
            field_page,
            label_column_width: label_width,
            input_x,
            input_width,
            status_top,
            status_height,
            status_needed_height,
            button_y,
            client_height,
            line_height,
            max_status_height,
            combo_item_height,
        }
    }

    /// The tab control's display-rectangle insets relative to its window rect.
    ///
    /// SAFETY: `tab` is a live tab control.
    unsafe fn tab_insets(tab: HWND) -> (i32, i32, i32, i32) {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        // SAFETY: `tab` is live and `rect` is a valid in/out rectangle; wParam 0
        // converts a window rectangle to the display rectangle.
        unsafe {
            SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut rect as *mut RECT as LPARAM);
        }
        if rect.left == 0 && rect.top == 0 && rect.right == 100 && rect.bottom == 100 {
            return (2, TAB_HEIGHT, 2, 2);
        }
        (
            rect.left.max(0),
            rect.top.max(0),
            (100 - rect.right).max(0),
            (100 - rect.bottom).max(0),
        )
    }

    /// SAFETY: `hwnd` is null or a live control window.
    unsafe fn set_status_scrollable(hwnd: HWND, scrollable: bool) {
        if hwnd.is_null() {
            return;
        }
        // SAFETY: `hwnd` is a live window.
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        let new_style = if scrollable {
            style | WS_VSCROLL
        } else {
            style & !WS_VSCROLL
        };
        if new_style != style {
            // SAFETY: `hwnd` is a live window; the style change is applied with
            // a frame refresh.
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    fn initial_client_height() -> i32 {
        WINDOW_CLIENT_HEIGHT
    }

    // SAFETY: the caller passes a live window and a `state` that owns the
    // model; every control created here is parented to that window.
    unsafe fn init_ui(hwnd: HWND, state: &DialogState<'_>) {
        ensure_font(state);
        let font = state.font.get();

        let tabs = state.model.borrow().tabs();
        // SAFETY: `hwnd` is a live parent and the class/text are NUL-terminated.
        let tab = unsafe { child(hwnd, "SysTabControl32", "", WS_TABSTOP, TERMINAL_ID + 10) };
        state.tab.set(tab);
        for (index, tab_spec) in tabs.iter().enumerate() {
            let mut text: Vec<u16> = tab_spec.name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `TCITEMW` is plain-old data and all-zero is valid.
            let mut item: windows_sys::Win32::UI::Controls::TCITEMW = unsafe { std::mem::zeroed() };
            item.mask = TCIF_TEXT;
            item.pszText = text.as_mut_ptr();
            item.cchTextMax = text.len() as i32;
            // SAFETY: `tab` is live, `item` points at `text`, and both outlive
            // the call.
            unsafe {
                SendMessageW(tab, TCM_INSERTITEMW, index, &item as *const _ as LPARAM);
            }
        }

        // SAFETY: `hwnd` is a live parent and the class is NUL-terminated.
        state
            .scroll
            .set(unsafe { child(hwnd, "SCROLLBAR", "", SBS_VERT, CANCEL_ID + 10) });

        let (name_present, name_editable, dsn) = {
            let model = state.model.borrow();
            (
                model.name_present(),
                model.name_editable(),
                model.dsn().to_owned(),
            )
        };
        if name_present {
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            state.name_label.set(unsafe {
                child(
                    hwnd,
                    "STATIC",
                    "Data source name:",
                    SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX,
                    NAME_ID - 1,
                )
            });
            let read_only = !name_editable;
            let mut style = WS_BORDER | ES_AUTOHSCROLL | WS_TABSTOP;
            if read_only {
                style |= ES_READONLY;
            }
            // SAFETY: as above; `dsn` outlives the call.
            state
                .name_edit
                .set(unsafe { child(hwnd, "EDIT", &dsn, style, NAME_ID) });
            // SAFETY: the name edit is a live child window; the edit class
            // drops `WS_BORDER` at creation, so restore it explicitly.
            unsafe {
                ensure_style(state.name_edit.get(), WS_BORDER);
            }
            if read_only {
                // SAFETY: the name edit is a live child; disabling it grays it
                // so a read-only name does not look editable and tab navigation
                // skips it.
                unsafe {
                    EnableWindow(state.name_edit.get(), 0);
                }
            }
        }

        let terminal_label = state.model.borrow().terminal_label();
        // SAFETY: `hwnd` is a live parent and the class/text are terminated.
        state.terminal.set(unsafe {
            child(
                hwnd,
                "BUTTON",
                terminal_label,
                BS_DEFPUSHBUTTON | WS_TABSTOP,
                TERMINAL_ID,
            )
        });
        // SAFETY: as above.
        state.cancel.set(unsafe {
            child(
                hwnd,
                "BUTTON",
                "Cancel",
                BS_PUSHBUTTON | WS_TABSTOP,
                CANCEL_ID,
            )
        });
        let test_visible = state.model.borrow().test_visible();
        if test_visible {
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            state
                .test
                .set(unsafe { child(hwnd, "BUTTON", "Test", BS_PUSHBUTTON | WS_TABSTOP, TEST_ID) });
        }
        let status_text = {
            let model = state.model.borrow();
            test_status_display_text(&model)
        };
        // SAFETY: as above; the status area starts with the model's Idle text.
        state.status.set(unsafe {
            child(
                hwnd,
                "EDIT",
                &status_text,
                WS_BORDER | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL,
                STATUS_ID,
            )
        });
        // SAFETY: the status edit is a live child window; the edit class drops
        // `WS_BORDER` at creation, so restore it explicitly.
        unsafe {
            ensure_style(state.status.get(), WS_BORDER);
        }

        // SAFETY: every listed handle is a live child of `hwnd` or null.
        unsafe {
            for control in [
                state.tab.get(),
                state.scroll.get(),
                state.name_label.get(),
                state.name_edit.get(),
                state.terminal.get(),
                state.cancel.get(),
                state.test.get(),
                state.status.get(),
            ] {
                set_control_font(control, font);
            }
        }

        // SAFETY: `hwnd` and `state` are the live pair passed by the caller.
        unsafe {
            rebuild_fields(hwnd, state);
            relayout(hwnd, state);
        }
        #[cfg(test)]
        maybe_panic(TestPanic::InitUi);
    }

    /// Create the input control for one field.
    ///
    /// SAFETY: `hwnd` is a live parent window; the returned handle is a live
    /// child of it.
    unsafe fn create_field_input(
        hwnd: HWND,
        field: &DialogField,
        kind: ControlKind,
        id: i32,
    ) -> HWND {
        match kind {
            ControlKind::Checkbox => {
                // SAFETY: `hwnd` is a live parent and the class/text are
                // terminated; the checkbox carries its own label.
                let input = unsafe {
                    child(
                        hwnd,
                        "BUTTON",
                        &field.label,
                        BS_AUTOCHECKBOX | WS_TABSTOP,
                        id,
                    )
                };
                // SAFETY: `input` is the live button just created.
                unsafe {
                    SendMessageW(
                        input,
                        BM_SETCHECK,
                        if field.checked { BST_CHECKED } else { 0 },
                        0,
                    );
                }
                input
            }
            ControlKind::Dropdown => {
                // SAFETY: `hwnd` is a live parent and the class is terminated.
                let input = unsafe {
                    child(
                        hwnd,
                        "COMBOBOX",
                        "",
                        CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_BORDER | WS_TABSTOP,
                        id,
                    )
                };
                // SAFETY: `input` is a live child window; restore the border if
                // the combo class dropped it at creation.
                unsafe {
                    ensure_style(input, WS_BORDER);
                }
                for choice in &field.choices {
                    let mut text: Vec<u16> = choice.encode_utf16().chain(Some(0)).collect();
                    // SAFETY: `input` is live and `text` outlives the call.
                    unsafe {
                        SendMessageW(input, CB_ADDSTRING, 0, text.as_mut_ptr() as LPARAM);
                    }
                }
                let selected = field
                    .choices
                    .iter()
                    .position(|choice| choice == &field.text)
                    .map(|position| position as isize)
                    .unwrap_or(-1);
                // SAFETY: `input` is the live combo box.
                unsafe {
                    SendMessageW(input, CB_SETCURSEL, selected as usize, 0);
                }
                input
            }
            ControlKind::Number | ControlKind::Password | ControlKind::Text => {
                // SAFETY: `hwnd` is a live parent and the class/text are
                // terminated.
                let input = unsafe {
                    child(
                        hwnd,
                        "EDIT",
                        &field.text,
                        control_style(kind) | WS_TABSTOP,
                        id,
                    )
                };
                // SAFETY: `input` is a live child window; the edit class drops
                // `WS_BORDER` at creation, so restore it explicitly.
                unsafe {
                    ensure_style(input, WS_BORDER);
                }
                input
            }
        }
    }

    // SAFETY: the caller passes a live window and a `state` whose control
    // handles are either live children of it or null.
    unsafe fn rebuild_fields(hwnd: HWND, state: &DialogState<'_>) {
        let old_controls = std::mem::take(&mut *state.controls.borrow_mut());
        for control in old_controls {
            // SAFETY: each handle was created by `child` and is destroyed once.
            unsafe {
                destroy(control.label);
                destroy(control.input);
            }
        }

        let active_fields = {
            let model = state.model.borrow();
            let tabs = model.tabs();
            tabs.get(model.active_tab()).map(|tab| tab.fields.clone())
        };
        let Some(fields) = active_fields else {
            return;
        };
        let font = state.font.get();
        for (index, field) in fields.iter().enumerate() {
            let id = FIELD_ID_BASE + index as i32;
            let kind = control_kind(field);
            let label = if kind == ControlKind::Checkbox {
                ptr::null_mut()
            } else {
                // SAFETY: `hwnd` is a live parent and the class/text are
                // terminated.
                unsafe {
                    child(
                        hwnd,
                        "STATIC",
                        &field.label,
                        SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX,
                        id + 1000,
                    )
                }
            };
            // SAFETY: `hwnd` is a live parent window.
            let input = unsafe { create_field_input(hwnd, field, kind, id) };
            // SAFETY: the label and input are live children of the dialog
            // window, and the font outlives both.
            unsafe {
                set_control_font(label, font);
                set_control_font(input, font);
            }
            if kind == ControlKind::Dropdown {
                // SAFETY: `input` is the live combo box; wParam -1 sets the
                // selection field height after the font is applied.
                unsafe {
                    SendMessageW(
                        input,
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        COMBO_SELECTION_HEIGHT as isize,
                    );
                }
            }
            if field.disabled {
                // SAFETY: the label and input are live children of the dialog
                // window; disabling them grays them and skips them in tab
                // navigation.
                unsafe {
                    EnableWindow(label, 0);
                    EnableWindow(input, 0);
                }
            }
            state.controls.borrow_mut().push(Control {
                id,
                key: field.key.clone(),
                kind,
                choices: field.choices.clone(),
                disabled: field.disabled,
                label,
                input,
            });
        }
        // SAFETY: `hwnd` is live and `state` owns the new controls.
        unsafe {
            relayout(hwnd, state);
        }
    }

    /// Measure the combo item height with the dialog font.
    ///
    /// SAFETY: the controls are live children of the dialog window.
    unsafe fn measure_item_heights(controls: &[Control], fallback: i32) -> i32 {
        controls
            .iter()
            .find(|control| control.kind == ControlKind::Dropdown)
            .map(|control| {
                // SAFETY: the combo box is a live child of the dialog window.
                let height = unsafe { SendMessageW(control.input, CB_GETITEMHEIGHT, 0, 0) } as i32;
                if height > 0 { height } else { fallback }
            })
            .unwrap_or(fallback)
    }

    fn store_layout(state: &DialogState<'_>, layout: &Layout) {
        state.field_top.set(layout.field_top);
        state.field_page.set(layout.field_page);
        state.input_width.set(layout.input_width);
        state.input_x.set(layout.input_x);
        state.label_column_width.set(layout.label_column_width);
        state.page_top.set(layout.page_top);
        state.tab_height.set(layout.tab_height);
        state.status_top.set(layout.status_top);
        state.status_height.set(layout.status_height);
        state.button_y.set(layout.button_y);
        state.line_height.set(layout.line_height);
        state.max_status_height.set(layout.max_status_height);
        state.combo_item_height.set(layout.combo_item_height);
    }

    /// Resize the dialog window so its client area is `width` by `client_height`.
    ///
    /// SAFETY: `hwnd` is a live window.
    unsafe fn resize_to_client_height(hwnd: HWND, width: i32, client_height: i32) {
        // SAFETY: `hwnd` is live; the style queries and rect calls are valid.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut desired = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: client_height,
            };
            AdjustWindowRectEx(&mut desired, style, 0, exstyle);
            let desired_width = desired.right - desired.left;
            let desired_height = desired.bottom - desired.top;
            let mut current: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut current);
            if current.right - current.left != desired_width
                || current.bottom - current.top != desired_height
            {
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    0,
                    0,
                    desired_width,
                    desired_height,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    /// Show and place the tab control: hidden for a single group, enclosing the
    /// page area for multiple groups.
    ///
    /// SAFETY: `tab` is a live child of the dialog window.
    unsafe fn layout_tab(tab: HWND, width: i32, layout: &Layout) {
        if layout.tabs_len > 1 {
            show_window(tab, SW_SHOW);
            // SAFETY: `tab` is a live child of the dialog window.
            let (inset_left, inset_top, inset_right, inset_bottom) = unsafe { tab_insets(tab) };
            let tab_top = MARGIN.min(layout.page_top - inset_top);
            let tab_left = MARGIN - inset_left;
            let tab_right = width - MARGIN + inset_right;
            let tab_bottom = layout.field_top + layout.field_page + inset_bottom;
            // SAFETY: `tab` is a live child of the dialog window.
            unsafe {
                MoveWindow(
                    tab,
                    tab_left,
                    tab_top,
                    (tab_right - tab_left).max(0),
                    (tab_bottom - tab_top).max(0),
                    1,
                );
            }
        } else {
            show_window(tab, SW_HIDE);
        }
    }

    /// Place the Test, terminal, and Cancel buttons in the bottom row.
    ///
    /// SAFETY: the button handles are live children of the dialog window or null.
    unsafe fn layout_buttons(width: i32, button_y: i32, test: HWND, terminal: HWND, cancel: HWND) {
        // SAFETY: the buttons are live children of the dialog window (the test
        // control may be null).
        unsafe {
            if !test.is_null() {
                MoveWindow(test, width - MARGIN - 300, button_y, 90, CONTROL_HEIGHT, 1);
            }
            MoveWindow(
                terminal,
                width - MARGIN - 200,
                button_y,
                90,
                CONTROL_HEIGHT,
                1,
            );
            MoveWindow(
                cancel,
                width - MARGIN - 100,
                button_y,
                90,
                CONTROL_HEIGHT,
                1,
            );
        }
    }

    // SAFETY: the caller passes a live window and a `state` whose child
    // handles are live or null.
    unsafe fn relayout(hwnd: HWND, state: &DialogState<'_>) {
        // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        // SAFETY: `hwnd` is live and `rect` is a valid out-parameter.
        unsafe {
            GetClientRect(hwnd, &mut rect);
        }
        let width = (rect.right - rect.left).max(0);
        let tab = state.tab.get();
        let scroll = state.scroll.get();
        let name_label = state.name_label.get();
        let name_edit = state.name_edit.get();
        let status = state.status.get();
        let test = state.test.get();
        let terminal = state.terminal.get();
        let cancel = state.cancel.get();
        let controls = state.controls.borrow().clone();

        ensure_font(state);
        // SAFETY: the font is live or null.
        let measure = unsafe { TextMeasure::new(state.font.get()) };
        let fallback_item_height = measure.line_height + 2;
        // SAFETY: the controls are live children of the dialog window.
        let combo_item_height = unsafe { measure_item_heights(&controls, fallback_item_height) };
        let layout = compute_layout(state, width, &measure, combo_item_height);
        store_layout(state, &layout);

        // SAFETY: `hwnd` is live.
        unsafe {
            resize_to_client_height(hwnd, width, layout.client_height);
        }

        // SAFETY: `tab` is a live child of `hwnd`.
        unsafe {
            layout_tab(tab, width, &layout);
        }

        // SAFETY: the scrollbar is a live child of `hwnd`.
        unsafe {
            MoveWindow(
                scroll,
                width - MARGIN - SCROLL_WIDTH,
                layout.field_top,
                SCROLL_WIDTH,
                layout.field_page,
                1,
            );
        }

        if !name_edit.is_null() {
            // SAFETY: the name label/edit are live children of `hwnd`.
            unsafe {
                MoveWindow(
                    name_label,
                    MARGIN,
                    layout.name_top,
                    layout.label_column_width,
                    CONTROL_HEIGHT,
                    1,
                );
                MoveWindow(
                    name_edit,
                    layout.input_x,
                    layout.name_top,
                    layout.input_width,
                    CONTROL_HEIGHT,
                    1,
                );
            }
        }

        if !status.is_null() {
            // SAFETY: the status control is a live child of `hwnd`.
            unsafe {
                MoveWindow(
                    status,
                    MARGIN,
                    layout.status_top,
                    (width - 2 * MARGIN).max(0),
                    layout.status_height,
                    1,
                );
                set_status_scrollable(
                    status,
                    layout.status_needed_height > layout.max_status_height,
                );
            }
        }

        // SAFETY: the buttons are live children of `hwnd` (test may be null).
        unsafe {
            layout_buttons(width, layout.button_y, test, terminal, cancel);
        }

        // SAFETY: `controls` are the field controls parented to `hwnd`.
        unsafe {
            layout_controls(state, &controls);
        }
    }

    fn show_window(hwnd: HWND, command: i32) {
        if hwnd.is_null() {
            return;
        }
        // SAFETY: hwnd is a live window.
        unsafe {
            ShowWindow(hwnd, command);
        }
    }

    // SAFETY: `controls` are live control handles parented to the caller's
    // window; no handle is used after destruction.
    unsafe fn layout_controls(state: &DialogState<'_>, controls: &[Control]) {
        let (rows, content) = state.model.borrow().layout();
        let offset = state.model.borrow().scroll_offset();
        let field_top = state.field_top.get();
        let page = state.field_page.get();
        let input_x = state.input_x.get();
        let input_width = state.input_width.get();
        let label_width = state.label_column_width.get();
        let combo_height = CONTROL_HEIGHT + COMBO_VISIBLE_ITEMS * state.combo_item_height.get();

        for (index, control) in controls.iter().enumerate() {
            let Some((_, y, height)) = rows.get(index) else {
                continue;
            };
            let row_top = field_top + y - offset;
            let visible = row_top >= field_top && row_top + height <= field_top + page;
            show_window(control.label, SW_SHOW);
            show_window(control.input, SW_SHOW);
            let control_y = if visible { row_top } else { OFFSCREEN_Y };
            let input_height = if control.kind == ControlKind::Dropdown {
                combo_height
            } else {
                CONTROL_HEIGHT
            };
            // SAFETY: each handle is a live control owned by `state`.
            unsafe {
                MoveWindow(
                    control.input,
                    input_x,
                    control_y,
                    input_width,
                    input_height,
                    1,
                );
                let label_height = if control.kind == ControlKind::Dropdown {
                    // Resizing the combo resets the selection field height to
                    // the font height, so restore the height that makes the
                    // closed combo match CONTROL_HEIGHT.
                    SendMessageW(
                        control.input,
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        COMBO_SELECTION_HEIGHT as isize,
                    );
                    // Read the closed combo height back so the label is
                    // vertically centered against the visible combo even if
                    // the frame differs from COMBO_FRAME_HEIGHT.
                    let mut rect: RECT = std::mem::zeroed();
                    GetWindowRect(control.input, &mut rect);
                    (rect.bottom - rect.top).max(CONTROL_HEIGHT)
                } else {
                    CONTROL_HEIGHT
                };
                if !control.label.is_null() {
                    MoveWindow(
                        control.label,
                        MARGIN,
                        control_y,
                        label_width,
                        label_height,
                        1,
                    );
                }
            }
        }

        let max = (content - page).clamp(0, 0x7fff);
        let scroll = state.scroll.get();
        if !scroll.is_null() {
            // SAFETY: `scroll` is the live scrollbar control; the SBM messages
            // take plain integers and `SBM_SETPOS` positions it.
            unsafe {
                SendMessageW(scroll, SBM_SETRANGE, 0, max as isize);
                SendMessageW(scroll, SBM_SETPOS, offset.clamp(0, max) as usize, 1);
            }
            show_window(scroll, if max > 0 { SW_SHOW } else { SW_HIDE });
        }
    }

    // SAFETY: `parent` is a live window; `class` and `text` are Rust strings
    // converted to NUL-terminated UTF-16 for the call.
    unsafe fn child(parent: HWND, class: &str, text: &str, style: u32, id: i32) -> HWND {
        let Some(hinstance) = dialog_module_handle() else {
            return ptr::null_mut();
        };
        let class: Vec<u16> = class.encode_utf16().chain(Some(0)).collect();
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: both buffers are NUL-terminated and outlive the call; the id
        // is passed as the control's menu handle per the Win32 ABI.
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                10,
                10,
                parent,
                id as usize as *mut c_void,
                hinstance,
                ptr::null(),
            )
        }
    }

    // SAFETY: `hwnd` is a live window; `bits` are window style bits.
    unsafe fn ensure_style(hwnd: HWND, bits: u32) {
        // SAFETY: `hwnd` is live and the style is read and written on the same
        // window.
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            if current & bits != bits {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (current | bits) as isize);
            }
        }
    }

    // SAFETY: `hwnd` is null or a live window owned by the dialog.
    unsafe fn destroy(hwnd: HWND) {
        if !hwnd.is_null() {
            // SAFETY: the non-null handle is a live child window.
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    }

    // SAFETY: Win32 calls this with a live window and the message arguments
    // documented for it; the window's user data is a live `DialogState`.
    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: `hwnd` is the live window Win32 is calling for.
        let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const DialogState<'_>;
        if state_ptr.is_null() {
            // SAFETY: no dialog state is attached, so the default handler owns
            // the message.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        // SAFETY: the user data was set to a live `DialogState` that outlives
        // this window; messages for this window are handled on its thread.
        let state = unsafe { &*state_ptr };
        // SAFETY: `hwnd` is the window being called and `state` outlives it.
        let dispatched = catch_unwind(AssertUnwindSafe(|| unsafe {
            dispatch_message(hwnd, state, message, wparam, lparam)
        }));
        match dispatched {
            Ok(result) => result,
            Err(_) => {
                state.panicked.set(true);
                state.done.set(true);
                // The panic path may not borrow any RefCell: a panic raised
                // while a handler held a borrow must not double-panic.
                // SAFETY: hwnd is the window being called; IsWindow validates it.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    if IsWindow(hwnd) != 0 {
                        DestroyWindow(hwnd);
                    }
                }
                0
            }
        }
    }

    // SAFETY: `hwnd` is live and `state` owns its controls; the message
    // arguments are the documented Win32 ones.
    unsafe fn dispatch_message(
        hwnd: HWND,
        state: &DialogState<'_>,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_COMMAND => {
                // SAFETY: `hwnd` is live and `state` owns its controls.
                unsafe {
                    handle_command(hwnd, state, wparam);
                }
                0
            }
            WM_NOTIFY => {
                let header = lparam as *const windows_sys::Win32::UI::Controls::NMHDR;
                // SAFETY: a `WM_NOTIFY` lParam points at an `NMHDR` owned by the
                // sending control; null is checked first.
                if !header.is_null() && unsafe { (*header).code } == TCN_SELCHANGE {
                    // SAFETY: `state` owns the live controls and model.
                    unsafe {
                        sync_all(state);
                    }
                    let tab = state.tab.get();
                    // SAFETY: the tab control is a live child of `hwnd`.
                    let selected = unsafe { SendMessageW(tab, TCM_GETCURSEL, 0, 0) } as usize;
                    state.model.borrow_mut().select_tab(selected);
                    // SAFETY: `hwnd` is live and `state` owns the child handles.
                    unsafe {
                        rebuild_fields(hwnd, state);
                    }
                }
                0
            }
            WM_VSCROLL => {
                // SAFETY: `hwnd` is live and `state` owns its controls.
                unsafe {
                    handle_vscroll(hwnd, state, wparam);
                }
                0
            }
            WM_SIZE => {
                // SAFETY: `hwnd` is live and `state` owns its controls.
                unsafe {
                    relayout(hwnd, state);
                }
                0
            }
            WM_CTLCOLORSTATIC => {
                // SAFETY: `hwnd` is live, `state` owns the controls, and the
                // message carries a live DC and control handle.
                unsafe { handle_control_color(hwnd, state, wparam, lparam, false) }
            }
            WM_CTLCOLORBTN => {
                // SAFETY: `hwnd` is live, `state` owns the controls, and the
                // message carries a live DC and control handle.
                unsafe { handle_control_color(hwnd, state, wparam, lparam, true) }
            }
            WM_CLOSE => {
                let outcome = {
                    let model = state.model.borrow();
                    #[cfg(test)]
                    maybe_panic(TestPanic::WindowProc);
                    model.cancel()
                };
                // SAFETY: `hwnd` is live and `state` outlives the window.
                unsafe {
                    finish(hwnd, state, outcome);
                }
                0
            }
            WM_DESTROY => {
                state.done.set(true);
                0
            }
            // SAFETY: unhandled messages belong to the default handler.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    /// Paint a static label, status area, or checkbox on the dialog background
    /// with legible enabled/disabled text.
    ///
    /// SAFETY: `hwnd` is live, `state` owns the dialog's controls, `wparam` is
    /// a live device context, and `lparam` is the control handle the message
    /// was sent for.
    unsafe fn handle_control_color(
        hwnd: HWND,
        state: &DialogState<'_>,
        wparam: WPARAM,
        lparam: LPARAM,
        button: bool,
    ) -> LRESULT {
        let control = lparam as HWND;
        if button {
            // SAFETY: `control` is the live button handle from the message.
            let style = unsafe { GetWindowLongPtrW(control, GWL_STYLE) } as u32;
            let kind = style & BS_TYPEMASK;
            if kind != BS_CHECKBOX
                && kind != BS_AUTOCHECKBOX
                && kind != BS_3STATE
                && kind != BS_AUTO3STATE
            {
                // SAFETY: push buttons keep the default button painting.
                return unsafe { DefWindowProcW(hwnd, WM_CTLCOLORBTN, wparam, lparam) };
            }
        }
        let hdc = wparam as HDC;
        // SAFETY: `hdc` is the live device context from the message and
        // `control` is the live control handle.
        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
            let enabled = IsWindowEnabled(control) != 0;
            let color = GetSysColor(if enabled {
                COLOR_WINDOWTEXT
            } else {
                COLOR_GRAYTEXT
            });
            SetTextColor(hdc, color);
            let status_edit = control == state.status.get();
            let background = if status_edit {
                COLOR_WINDOW
            } else {
                COLOR_BTNFACE
            };
            GetSysColorBrush(background) as LRESULT
        }
    }

    // SAFETY: `hwnd` is live and `state` owns the controls the command came
    // from.
    unsafe fn handle_command(hwnd: HWND, state: &DialogState<'_>, wparam: WPARAM) {
        #[cfg(test)]
        {
            let model = state.model.borrow();
            maybe_panic(TestPanic::WindowProc);
            drop(model);
        }
        let id = (wparam & 0xffff) as i32;
        let notification = ((wparam >> 16) & 0xffff) as u32;
        match id {
            TERMINAL_ID => {
                if notification == BN_CLICKED {
                    // SAFETY: `hwnd` is live and `state` owns the controls.
                    unsafe {
                        submit(hwnd, state);
                    }
                }
            }
            CANCEL_ID => {
                if notification == BN_CLICKED {
                    let outcome = state.model.borrow().cancel();
                    // SAFETY: `hwnd` is live and `state` outlives the window.
                    unsafe {
                        finish(hwnd, state, outcome);
                    }
                }
            }
            TEST_ID => {
                if notification == BN_CLICKED {
                    // SAFETY: `hwnd` is live and `state` owns the controls.
                    unsafe {
                        test_connection(hwnd, state);
                    }
                }
            }
            NAME_ID => {
                if notification == EN_CHANGE {
                    let name_edit = state.name_edit.get();
                    // SAFETY: the name edit is a live child of `hwnd`.
                    let text = unsafe { window_text(name_edit) };
                    state.model.borrow_mut().set_dsn(&text);
                }
            }
            _ => {
                let index = state
                    .controls
                    .borrow()
                    .iter()
                    .position(|control| control.id == id);
                if let Some(index) = index {
                    let key = {
                        let controls = state.controls.borrow();
                        controls.get(index).map(|control| control.key.clone())
                    };
                    let Some(key) = key else {
                        return;
                    };
                    let is_auth = state.model.borrow().is_auth_key(&key);
                    let before = state.model.borrow().auth_type().to_owned();
                    // SAFETY: the indexed control is live and owned by `state`.
                    unsafe {
                        sync_control(state, index);
                    }
                    if is_auth {
                        let after = state.model.borrow().auth_type().to_owned();
                        if after != before {
                            // SAFETY: `hwnd` is live and `state` owns the
                            // controls; rebuilding replaces them with the
                            // fields the new authentication type shows.
                            unsafe {
                                rebuild_fields(hwnd, state);
                                focus_auth_control(state);
                            }
                        }
                    }
                }
            }
        }
    }

    // SAFETY: `hwnd` is live and `state` owns its controls and model.
    unsafe fn submit(hwnd: HWND, state: &DialogState<'_>) {
        // SAFETY: the controls are live children of `hwnd`.
        unsafe {
            sync_all(state);
        }
        let outcome = state.model.borrow_mut().try_submit();
        match outcome {
            // SAFETY: `hwnd` is live and `state` outlives the window.
            Some(outcome) => unsafe {
                finish(hwnd, state, outcome);
            },
            None => {
                let text = {
                    let model = state.model.borrow();
                    model
                        .problems()
                        .iter()
                        .map(|problem| problem.message.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                // SAFETY: `hwnd` is the owning window.
                unsafe {
                    show_message(hwnd, &text);
                }
            }
        }
    }

    // SAFETY: `hwnd` is the owning window; no state borrow is held here, so the
    // message box (or a test hook) may re-enter `window_proc`.
    unsafe fn show_message(hwnd: HWND, text: &str) {
        #[cfg(test)]
        {
            let hook = SHOW_MESSAGE_HOOK.with(|slot| slot.borrow_mut().take());
            if let Some(hook) = hook {
                hook(text);
                return;
            }
        }
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let caption: Vec<u16> = "Invalid setup values\0".encode_utf16().collect();
        // SAFETY: both strings are NUL-terminated and outlive the call; `hwnd`
        // is the owning window.
        unsafe {
            MessageBoxW(
                hwnd,
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }

    // SAFETY: `hwnd` is live and `state` owns the live controls and model. The
    // injected tester allocates and frees its own handles; the dialog holds no
    // handle or registry lock across the call.
    unsafe fn test_connection(hwnd: HWND, state: &DialogState<'_>) {
        // SAFETY: the controls are live children of the dialog window.
        unsafe {
            sync_all(state);
        }
        state.test_connection();
        // SAFETY: `hwnd` is live and the status area is a live child of it.
        unsafe {
            show_test_status(hwnd, state);
        }
    }

    /// Render the inline Test status and any validation problems.
    ///
    /// SAFETY: `hwnd` is live and `state.status` is a live control of it.
    unsafe fn show_test_status(hwnd: HWND, state: &DialogState<'_>) {
        let text = {
            let model = state.model.borrow();
            test_status_display_text(&model)
        };
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let status = state.status.get();
        // SAFETY: the buffer is NUL-terminated and outlives the call; the
        // status control is live.
        unsafe {
            SetWindowTextW(status, text.as_ptr());
            relayout(hwnd, state);
        }
    }

    // SAFETY: every control handle in `state` is live and owned by the dialog.
    unsafe fn sync_all(state: &DialogState<'_>) {
        let count = state.controls.borrow().len();
        for index in 0..count {
            // SAFETY: the indexed control is live and owned by `state`.
            unsafe {
                sync_control(state, index);
            }
        }
        let name_edit = state.name_edit.get();
        if !name_edit.is_null() {
            // SAFETY: the name edit is a live child window.
            let text = unsafe { window_text(name_edit) };
            state.model.borrow_mut().set_dsn(&text);
        }
    }

    /// Move focus to the authentication dropdown after a rebuild.
    fn focus_auth_control(state: &DialogState<'_>) {
        let input = {
            let controls = state.controls.borrow();
            let model = state.model.borrow();
            controls
                .iter()
                .find(|control| model.is_auth_key(&control.key))
                .map(|control| control.input)
        };
        if let Some(input) = input {
            // SAFETY: the input is a live child of the dialog window.
            unsafe {
                SetFocus(input);
            }
        }
    }

    // SAFETY: `index` addresses a control owned by `state`, whose handle is
    // live.
    unsafe fn sync_control(state: &DialogState<'_>, index: usize) {
        let (key, kind, choices, input) = {
            let controls = state.controls.borrow();
            let Some(control) = controls.get(index) else {
                return;
            };
            (
                control.key.clone(),
                control.kind,
                control.choices.clone(),
                control.input,
            )
        };
        match kind {
            ControlKind::Checkbox => {
                // SAFETY: `input` is the live checkbox control.
                let checked =
                    unsafe { SendMessageW(input, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize;
                state.model.borrow_mut().set_checked(&key, checked);
            }
            ControlKind::Dropdown => {
                // SAFETY: `input` is the live combo box control.
                let selected = unsafe { SendMessageW(input, CB_GETCURSEL, 0, 0) };
                if selected >= 0
                    && let Some(choice) = choices.get(selected as usize)
                {
                    state.model.borrow_mut().set_choice(&key, choice);
                }
            }
            _ => {
                // SAFETY: `input` is the live edit control.
                let text = unsafe { window_text(input) };
                state.model.borrow_mut().set_text(&key, &text);
            }
        }
    }

    // SAFETY: `hwnd` is live and `state` owns its controls.
    unsafe fn handle_vscroll(hwnd: HWND, state: &DialogState<'_>, wparam: WPARAM) {
        let code = wparam & 0xffff;
        let page = state.field_page.get();
        match code {
            // SAFETY: `hwnd` is live and `state` outlives the call.
            SB_LINEUP => unsafe { scroll_by(hwnd, state, -ROW_HEIGHT) },
            // SAFETY: as above.
            SB_LINEDOWN => unsafe { scroll_by(hwnd, state, ROW_HEIGHT) },
            // SAFETY: as above.
            SB_PAGEUP => unsafe { scroll_by(hwnd, state, -page) },
            // SAFETY: as above.
            SB_PAGEDOWN => unsafe { scroll_by(hwnd, state, page) },
            // SAFETY: as above.
            SB_TOP => unsafe { set_offset(hwnd, state, 0) },
            // SAFETY: as above; the model clamps the maximum.
            SB_BOTTOM => unsafe { set_offset(hwnd, state, i32::MAX) },
            SB_THUMBPOSITION | SB_THUMBTRACK => {
                let position = (((wparam >> 16) & 0xffff) as i16) as i32;
                // SAFETY: `hwnd` is live and `state` outlives the call.
                unsafe { set_offset(hwnd, state, position) };
            }
            _ => {}
        }
    }

    // SAFETY: `state` owns live controls and its model's offset is clamped.
    unsafe fn scroll_by(_hwnd: HWND, state: &DialogState<'_>, delta: i32) {
        let content = state.model.borrow().layout().1;
        let page = state.field_page.get();
        state.model.borrow_mut().scroll_by(delta, content, page);
        let controls = state.controls.borrow().clone();
        // SAFETY: `state` owns live controls, repositioned from the new offset.
        unsafe {
            layout_controls(state, &controls);
            refocus_off_page_field(state);
        }
    }

    // SAFETY: `state` owns live controls and its model's offset is clamped.
    unsafe fn set_offset(_hwnd: HWND, state: &DialogState<'_>, offset: i32) {
        let content = state.model.borrow().layout().1;
        let page = state.field_page.get();
        state
            .model
            .borrow_mut()
            .set_scroll_offset(offset, content, page);
        let controls = state.controls.borrow().clone();
        // SAFETY: `state` owns live controls, repositioned from the new offset.
        unsafe {
            layout_controls(state, &controls);
            refocus_off_page_field(state);
        }
    }

    /// Focus the first enabled field input on the active tab; otherwise the
    /// name edit when it is editable; otherwise the terminal button. Disabled
    /// controls are skipped.
    ///
    /// SAFETY: every handle used is a live control or null, and `state`
    /// outlives the call.
    unsafe fn focus_initial(state: &DialogState<'_>) {
        if headless() {
            return;
        }
        let input = state
            .controls
            .borrow()
            .iter()
            .find(|control| !control.disabled)
            .map(|control| control.input);
        if let Some(input) = input {
            // SAFETY: the input is a live child of the dialog window.
            unsafe { SetFocus(input) };
            return;
        }
        let name_edit = state.name_edit.get();
        if !name_edit.is_null() && state.model.borrow().name_editable() {
            // SAFETY: the name edit is a live child of the dialog window.
            unsafe { SetFocus(name_edit) };
            return;
        }
        let terminal = state.terminal.get();
        // SAFETY: the terminal button is a live child of the dialog window.
        unsafe { SetFocus(terminal) };
    }

    /// Scroll the active tab so the focused field row is inside the viewport.
    /// A button, the name edit, or any other non-field control needs no field
    /// scroll.
    ///
    /// SAFETY: `state` owns live controls, and `GetFocus` returns this thread's
    /// focused window or null.
    unsafe fn reveal_focus(state: &DialogState<'_>) {
        if headless() {
            return;
        }
        // SAFETY: GetFocus returns this thread's focused window or null.
        let focused = unsafe { GetFocus() };
        let index = state
            .controls
            .borrow()
            .iter()
            .position(|control| control.input == focused);
        let Some(index) = index else {
            return;
        };
        let (rows, scroll_offset) = {
            let model = state.model.borrow();
            (model.layout().0, model.scroll_offset())
        };
        let Some((_, y, height)) = rows.get(index) else {
            return;
        };
        let page = state.field_page.get();
        if page <= 0 {
            return;
        }
        let field_top = state.field_top.get();
        let top = field_top + y - scroll_offset;
        let bottom = top + height;
        let delta = if top < field_top {
            top - field_top
        } else if bottom > field_top + page {
            bottom - (field_top + page)
        } else {
            return;
        };
        // SAFETY: `state` owns live controls, repositioned from the new offset.
        unsafe {
            scroll_by(ptr::null_mut(), state, delta);
        }
    }

    /// Move focus to the terminal button when manual scrolling parks the focused
    /// field input outside the viewport, so the keyboard does not drive an
    /// off-page control. `reveal_focus` scrolls the focused row into view first,
    /// so its own scroll leaves the field focused.
    ///
    /// SAFETY: `state` owns live controls, and `GetFocus` returns this thread's
    /// focused window or null.
    unsafe fn refocus_off_page_field(state: &DialogState<'_>) {
        if headless() {
            return;
        }
        // SAFETY: GetFocus returns this thread's focused window or null.
        let focused = unsafe { GetFocus() };
        let index = state
            .controls
            .borrow()
            .iter()
            .position(|control| control.input == focused);
        let Some(index) = index else {
            return;
        };
        let (rows, scroll_offset) = {
            let model = state.model.borrow();
            (model.layout().0, model.scroll_offset())
        };
        let Some((_, y, height)) = rows.get(index) else {
            return;
        };
        let field_top = state.field_top.get();
        let row_top = field_top + y - scroll_offset;
        let visible =
            row_top >= field_top && row_top + height <= field_top + state.field_page.get();
        if !visible {
            let terminal = state.terminal.get();
            // SAFETY: the terminal button is a live child of the dialog window.
            unsafe { SetFocus(terminal) };
        }
    }

    // SAFETY: `hwnd` is the dialog window and `state` outlives it.
    unsafe fn finish(hwnd: HWND, state: &DialogState<'_>, outcome: DialogOutcome) {
        state.outcome.replace(Some(outcome));
        state.done.set(true);
        // SAFETY: clearing user data before DestroyWindow makes a re-entrant
        // WM_DESTROY see a null state.
        unsafe {
            clear_user_data_and_destroy(hwnd);
        }
    }

    // SAFETY: `hwnd` is null or a live control window; the buffer is sized from
    // the returned text length.
    unsafe fn window_text(hwnd: HWND) -> String {
        // SAFETY: `hwnd` is the control whose text is read.
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length as usize + 1];
        // SAFETY: `buffer` has room for the returned length plus a terminator,
        // and `hwnd` is live.
        let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }

    /// Render the dialog headlessly and report the enumerator call count.
    #[cfg(test)]
    pub(super) fn render_probe(plan: &DialogPlan) -> usize {
        let mut tester = super::ScriptedConnectionTester::new(Vec::<super::TestOutcome>::new());
        let mut enumerator =
            super::ScriptedEnumerator::new([super::EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned()],
                truncated: false,
            }]);
        let hinstance = dialog_module_handle().expect("dialog module handle");
        let name: Vec<u16> = format!("FlexOdbcDialogProbe_{:?}\0", std::thread::current().id())
            .encode_utf16()
            .collect();
        // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and outlives
        // the call.
        let atom = unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.style = 0x0001 | 0x0002;
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = hinstance;
            class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
            class.lpszClassName = name.as_ptr();
            RegisterClassW(&class)
        };
        assert_ne!(atom, 0, "probe class registration failed");
        // SAFETY: name is NUL-terminated; no Rust reference is passed as the
        // creation parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                WS_POPUP,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                700,
                150,
                ptr::null_mut(),
                ptr::null_mut(),
                hinstance,
                ptr::null(),
            )
        };
        assert!(!hwnd.is_null(), "probe window creation failed");
        let state = DialogState::new(plan, &mut tester, &mut enumerator);
        // SAFETY: hwnd is live and state outlives the window.
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                &state as *const DialogState<'_> as isize,
            );
            init_ui(hwnd, &state);
        }
        // SAFETY: hwnd is live; clear user data before destroying.
        unsafe {
            clear_user_data_and_destroy(hwnd);
            release_font(&state);
            UnregisterClassW(name.as_ptr(), hinstance);
        }
        drop(state);
        enumerator.observed().len()
    }

    #[cfg(test)]
    mod tests {
        use std::sync::{Arc, Mutex};

        use windows_sys::Win32::Graphics::Gdi::{
            GetBkMode, GetObjectW, GetTextColor, LOGBRUSH, OPAQUE,
        };
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::Controls::NMHDR;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetClassLongPtrW, GetClassNameW, PeekMessageW,
        };

        use super::super::tests::{plan, values};
        use super::super::{
            DialogOutcome, EnumerateOutcome, INTERNAL_ERROR_STATUS, PADDING,
            ScriptedConnectionTester, ScriptedEnumerator, TestOutcome,
        };
        use super::*;
        use crate::setup_engine::engine::Mode;
        use crate::setup_engine::schema;
        use crate::sync::MutexExt;

        const TCM_SETCURSEL: u32 = TCM_FIRST + 12;
        const GCLP_HBRBACKGROUND: i32 = -10;

        thread_local! {
            static RECORDED_DESTROY_USER_DATA: Cell<isize> = const { Cell::new(0) };
        }

        struct SeamReset;

        impl SeamReset {
            fn new() -> Self {
                reset_seams();
                Self
            }
        }

        impl Drop for SeamReset {
            fn drop(&mut self) {
                reset_seams();
                drain_messages();
            }
        }

        fn reset_seams() {
            set_test_panic(TestPanic::None);
            set_test_script(TestScript::None);
            set_headless(false);
            SHOW_MESSAGE_HOOK.with(|slot| *slot.borrow_mut() = None);
            set_class_name_override(None);
            set_unregister_failures(0);
            LAST_UNREGISTER_PROBE.with(|probe| probe.set(UnregisterProbe::default()));
            UNREGISTER_FAILED.store(false, Ordering::Release);
            set_module_handle_failure(false);
            RECORDED_DESTROY_USER_DATA.with(|cell| cell.set(0));
        }

        fn drain_messages() {
            // SAFETY: MSG is plain-old data and PeekMessageW removes this
            // thread's messages.
            unsafe {
                let mut message: MSG = std::mem::zeroed();
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}
            }
        }

        unsafe extern "system" fn recording_window_proc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if message == WM_DESTROY {
                // SAFETY: hwnd is the window being destroyed.
                let user_data = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
                RECORDED_DESTROY_USER_DATA.with(|cell| cell.set(user_data));
            }
            // SAFETY: forwards the message to the dialog window procedure.
            unsafe { window_proc(hwnd, message, wparam, lparam) }
        }

        fn register_test_class(
            name: &[u16],
            hinstance: HINSTANCE,
            proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        ) -> ClassRegistration {
            // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and
            // outlives the call.
            let atom = unsafe {
                let mut class: WNDCLASSW = std::mem::zeroed();
                class.style = 0x0001 | 0x0002;
                class.lpfnWndProc = Some(proc);
                class.hInstance = hinstance;
                class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
                class.lpszClassName = name.as_ptr();
                RegisterClassW(&class)
            };
            assert_ne!(atom, 0, "test class registration failed");
            ClassRegistration {
                name: name.to_vec(),
                hinstance,
                owned: true,
            }
        }

        fn test_class_name(tag: &str) -> Vec<u16> {
            format!("FlexOdbcDialogTest_{tag}\0")
                .encode_utf16()
                .collect()
        }

        fn create_hidden_window(name: &[u16], hinstance: HINSTANCE) -> HWND {
            // SAFETY: name is NUL-terminated; no Rust reference is passed as the
            // creation parameter.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    name.as_ptr(),
                    name.as_ptr(),
                    WS_POPUP,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    200,
                    150,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinstance,
                    ptr::null(),
                )
            };
            assert!(!hwnd.is_null(), "CreateWindowExW failed");
            hwnd
        }

        fn scripted() -> (ScriptedConnectionTester, ScriptedEnumerator) {
            (
                ScriptedConnectionTester::new(Vec::<TestOutcome>::new()),
                ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new()),
            )
        }

        fn state_pointer(state: &DialogState<'_>) -> isize {
            state as *const DialogState<'_> as isize
        }

        fn create_hidden_window_sized(
            name: &[u16],
            hinstance: HINSTANCE,
            width: i32,
            height: i32,
        ) -> HWND {
            // SAFETY: name is NUL-terminated; no Rust reference is passed as the
            // creation parameter.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    name.as_ptr(),
                    name.as_ptr(),
                    WS_POPUP,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    width,
                    height,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinstance,
                    ptr::null(),
                )
            };
            assert!(!hwnd.is_null(), "CreateWindowExW failed");
            hwnd
        }

        fn with_dialog<R>(
            dialog_plan: &DialogPlan,
            tester: &mut dyn ConnectionTester,
            enumerator: &mut dyn Enumerator,
            tag: &str,
            width: i32,
            f: impl FnOnce(HWND, &DialogState<'_>) -> R,
        ) -> R {
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name(tag);
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window_sized(&name, hinstance, width, 150);
            let state = DialogState::new(dialog_plan, tester, enumerator);
            // SAFETY: hwnd is live and state outlives the window.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
                init_ui(hwnd, &state);
            }
            let result = f(hwnd, &state);
            // SAFETY: hwnd is live; clear user data before destroying.
            unsafe {
                clear_user_data_and_destroy(hwnd);
                release_font(&state);
                class.unregister();
            }
            result
        }

        fn window_rect(hwnd: HWND) -> RECT {
            // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: hwnd is live and rect is a valid out-parameter.
            unsafe {
                GetWindowRect(hwnd, &mut rect);
            }
            rect
        }

        fn relative_rect(parent: HWND, child: HWND) -> RECT {
            let parent_rect = window_rect(parent);
            let child_rect = window_rect(child);
            RECT {
                left: child_rect.left - parent_rect.left,
                top: child_rect.top - parent_rect.top,
                right: child_rect.right - parent_rect.left,
                bottom: child_rect.bottom - parent_rect.top,
            }
        }

        fn client_size(hwnd: HWND) -> (i32, i32) {
            // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: hwnd is live and rect is a valid out-parameter.
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }
            (rect.right - rect.left, rect.bottom - rect.top)
        }

        fn style_of(hwnd: HWND) -> u32 {
            // SAFETY: hwnd is live.
            unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
        }

        fn ex_style_of(hwnd: HWND) -> u32 {
            // SAFETY: hwnd is live.
            unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
        }

        fn is_visible(hwnd: HWND) -> bool {
            style_of(hwnd) & WS_VISIBLE != 0
        }

        fn class_name_of(hwnd: HWND) -> String {
            let mut buffer = [0u16; 64];
            // SAFETY: hwnd is live and buffer is a valid out-parameter.
            let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
            String::from_utf16_lossy(&buffer[..length.max(0) as usize])
        }

        fn normalized_text(hwnd: HWND) -> String {
            // SAFETY: hwnd is a live control window.
            unsafe { window_text(hwnd) }.replace("\r\n", "\n")
        }

        fn click(hwnd: HWND, id: i32) {
            // SAFETY: hwnd is live and WM_COMMAND is synchronous.
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_COMMAND,
                    ((BN_CLICKED as usize) << 16) | id as usize,
                    0,
                );
            }
        }

        #[test]
        fn window_proc_contains_a_panic_and_clears_user_data() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("window_proc_panic");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
            }
            set_test_panic(TestPanic::WindowProc);
            // SAFETY: hwnd is live and the message is synchronous.
            let result = unsafe { SendMessageW(hwnd, WM_CLOSE, 0, 0) };
            assert_eq!(result, 0);
            assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
            // SAFETY: IsWindow validates the handle.
            assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            assert!(state.panicked.get());
            assert!(state.done.get());
            // SAFETY: the window is destroyed and the class is owned.
            unsafe {
                class.unregister();
            }
        }

        #[test]
        fn window_proc_normal_dispatch_keeps_user_data() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("window_proc_normal");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            let pointer = state_pointer(&state);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer);
            }
            // SAFETY: hwnd is live and WM_APP is a user-defined message.
            let expected = unsafe { DefWindowProcW(hwnd, WM_APP, 0, 0) };
            // SAFETY: hwnd is live and WM_APP is a user-defined message.
            let result = unsafe { SendMessageW(hwnd, WM_APP, 0, 0) };
            assert_eq!(result, expected);
            // SAFETY: hwnd is live.
            assert_eq!(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }, pointer);
            // SAFETY: IsWindow validates the handle.
            assert_ne!(unsafe { IsWindow(hwnd) }, 0);
            // SAFETY: clear user data before destroying the live window.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DestroyWindow(hwnd);
                class.unregister();
            }
        }

        #[test]
        fn dialog_guard_clears_user_data_and_destroys_on_unwind() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("guard_unwind");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
            }
            let guard = DialogWindowGuard::new(hwnd, class);
            let result = catch_unwind(AssertUnwindSafe(|| {
                let _guard = guard;
                panic!("guard unwind");
            }));
            assert!(result.is_err());
            assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
            // SAFETY: IsWindow validates the handle.
            assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            assert!(!class_exists(hinstance, &name));
        }

        #[test]
        fn dialog_guard_clears_user_data_on_normal_path() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("guard_normal");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
            }
            let guard = DialogWindowGuard::new(hwnd, class);
            drop(guard);
            assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
            // SAFETY: IsWindow validates the handle.
            assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            assert!(!class_exists(hinstance, &name));
        }

        #[test]
        fn dialog_guard_releases_the_font_on_unwind() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("guard_font");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            let (font, is_stock) = ui_font();
            state.font.set(font);
            state.font_is_stock.set(is_stock);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
            }
            let guard = DialogWindowGuard::with_state(hwnd, class, &state);
            let result = catch_unwind(AssertUnwindSafe(|| {
                let _guard = guard;
                panic!("guard font unwind");
            }));
            assert!(result.is_err());
            assert!(state.font.get().is_null());
            // SAFETY: IsWindow validates the handle.
            assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            assert!(!class_exists(hinstance, &name));
        }

        #[test]
        fn dialog_position_centers_on_owner_and_clamps_to_work_area() {
            let work = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            let owner = RECT {
                left: 100,
                top: 50,
                right: 900,
                bottom: 650,
            };
            assert_eq!(centered_position(Some(owner), work, 500, 400), (250, 150));
            let edge = RECT {
                left: -400,
                top: 1000,
                right: 100,
                bottom: 1100,
            };
            assert_eq!(centered_position(Some(edge), work, 500, 400), (0, 640));
            assert_eq!(centered_position(None, work, 500, 400), (710, 320));
        }

        #[test]
        fn dialog_position_uses_live_owner_and_falls_back_without_one() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("position");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let owner = create_hidden_window_sized(&name, hinstance, 400, 300);
            // SAFETY: owner is live and the placement is explicit.
            unsafe {
                MoveWindow(owner, 200, 120, 400, 300, 0);
            }
            let owner_rect = window_rect(owner);
            let owner_work = monitor_work_area(owner);
            assert_eq!(
                dialog_position(owner as isize, 500, 354),
                centered_position(Some(owner_rect), owner_work, 500, 354)
            );
            let no_owner_work = monitor_work_area(ptr::null_mut());
            assert_eq!(
                dialog_position(0, 500, 354),
                centered_position(None, no_owner_work, 500, 354)
            );
            assert_eq!(
                dialog_position(0x1234, 500, 354),
                centered_position(None, no_owner_work, 500, 354)
            );
            // SAFETY: owner is live and has no attached dialog state; the class
            // is no longer referenced by any window.
            unsafe {
                clear_user_data_and_destroy(owner);
                class.unregister();
            }
        }

        #[test]
        fn run_returns_cancel_and_clears_user_data_after_wm_close() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_script(TestScript::Close);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            let probe = last_run_probe();
            assert_eq!(probe.user_data_before_destroy, 0);
            assert!(!probe.window_alive_after_destroy);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(!class_exists(hinstance, &probe.class_name));
        }

        #[test]
        fn init_ui_panic_sets_inline_internal_error_status_and_cancels() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_panic(TestPanic::InitUi);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            let probe = last_run_probe();
            assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
            assert_eq!(probe.user_data_before_destroy, 0);
            assert!(!probe.window_alive_after_destroy);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(!class_exists(hinstance, &probe.class_name));
        }

        #[test]
        fn message_loop_panic_sets_inline_internal_error_status_and_cancels() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_script(TestScript::Close);
            set_test_panic(TestPanic::LoopBody);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            let probe = last_run_probe();
            assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
            assert_eq!(probe.user_data_before_destroy, 0);
            assert!(!probe.window_alive_after_destroy);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(!class_exists(hinstance, &probe.class_name));
        }

        #[test]
        fn message_loop_reposts_wm_quit_with_its_wparam() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_script(TestScript::QuitWith(7));
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            // SAFETY: MSG is plain-old data; PeekMessageW reads this thread's queue.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: message is a valid out-parameter.
            let peeked = unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) };
            assert_ne!(peeked, 0);
            assert_eq!(message.message, WM_QUIT);
            assert_eq!(message.wParam, 7);
            let probe = last_run_probe();
            assert!(!probe.window_alive_after_destroy);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(!class_exists(hinstance, &probe.class_name));
        }

        #[test]
        fn get_message_error_is_a_cancel_not_a_normal_exit() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_panic(TestPanic::GetMessageError);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            let probe = last_run_probe();
            assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
            assert_eq!(probe.user_data_before_destroy, 0);
            assert!(!probe.window_alive_after_destroy);
            // SAFETY: MSG is plain-old data; PeekMessageW reads this thread's queue.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: message is a valid out-parameter.
            let peeked = unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) };
            assert_eq!(peeked, 0);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(!class_exists(hinstance, &probe.class_name));
        }

        #[test]
        fn finish_destroys_the_window_without_holding_a_state_borrow() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("finish");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
                finish(hwnd, &state, DialogOutcome::Cancel);
            }
            assert!(state.done.get());
            // SAFETY: IsWindow validates the handle.
            assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            assert!(matches!(
                state.outcome.borrow().as_ref(),
                Some(DialogOutcome::Cancel)
            ));
            // SAFETY: the window is destroyed and the class is owned.
            unsafe {
                class.unregister();
            }
        }

        #[test]
        fn submit_error_shows_message_box_without_holding_a_state_borrow() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = test_class_name("submit");
            let class = register_test_class(&name, hinstance, recording_window_proc);
            let hwnd = create_hidden_window(&name, hinstance);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
            let pointer = state_pointer(&state);
            // SAFETY: hwnd is live.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer);
            }
            let shown = Arc::new(Mutex::new(Vec::new()));
            let shown_clone = Arc::clone(&shown);
            set_show_message_hook(move |text| {
                // SAFETY: state and hwnd outlive the synchronous submit call.
                let state = unsafe { &*(pointer as *const DialogState<'_>) };
                let _problems = state.model.borrow().problems().len();
                // SAFETY: hwnd is live; WM_SIZE re-enters window_proc.
                unsafe {
                    SendMessageW(hwnd, WM_SIZE, 0, 0);
                }
                shown_clone.lock_recover().push(text.to_owned());
            });
            // SAFETY: hwnd is live and the hook returns without blocking.
            unsafe {
                submit(hwnd, &state);
            }
            let messages = shown.lock_recover().clone();
            assert_eq!(messages.len(), 1);
            assert!(
                messages[0].contains("Server is required"),
                "unexpected message: {:?}",
                messages[0]
            );
            // SAFETY: hwnd is live; clear user data before destroying.
            unsafe {
                clear_user_data_and_destroy(hwnd);
                class.unregister();
            }
        }

        #[test]
        fn dialog_state_drops_exactly_once_after_the_loop() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_script(TestScript::Close);
            let before = DIALOG_STATE_DROPS.with(Cell::get);
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            for _ in 0..2 {
                let (mut tester, mut enumerator) = scripted();
                let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
                assert_eq!(outcome, DialogOutcome::Cancel);
            }
            let after = DIALOG_STATE_DROPS.with(Cell::get);
            assert_eq!(after - before, 2);
        }

        #[test]
        fn dialog_class_registers_and_unregisters_twice() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = dialog_class_name(hinstance);
            for _ in 0..2 {
                let registration = register_dialog_class(&name, hinstance).expect("register");
                assert!(registration.owned);
                assert!(class_exists(hinstance, &name));
                // SAFETY: the registration owns the class.
                unsafe {
                    registration.unregister();
                }
                assert!(!class_exists(hinstance, &name));
            }
        }

        #[test]
        fn dialog_class_reuses_an_already_registered_class() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = dialog_class_name(hinstance);
            let first = register_dialog_class(&name, hinstance).expect("first register");
            assert!(first.owned);
            let second = register_dialog_class(&name, hinstance).expect("second register");
            assert!(!second.owned);
            // SAFETY: a not-owned registration leaves the class registered.
            unsafe {
                second.unregister();
            }
            assert!(class_exists(hinstance, &name));
            // SAFETY: the first registration owns the class.
            unsafe {
                first.unregister();
            }
            assert!(!class_exists(hinstance, &name));
        }

        #[test]
        fn dialog_class_registration_reports_a_non_exists_failure() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            assert!(register_dialog_class(&[], hinstance).is_err());
            set_headless(true);
            set_test_script(TestScript::Close);
            set_class_name_override(Some(Vec::new()));
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            assert_eq!(last_run_probe().window, 0);
        }

        #[test]
        fn dialog_class_registration_reports_a_register_class_error() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let long_name: Vec<u16> = format!("FlexOdbcDialogTest_{}\0", "A".repeat(300))
                .encode_utf16()
                .collect();
            match register_dialog_class(&long_name, hinstance) {
                Err(()) => {}
                Ok(registration) => {
                    // SAFETY: the registration reports it owns the class.
                    unsafe {
                        registration.unregister();
                    }
                    panic!("RegisterClassW unexpectedly accepted an over-long class name");
                }
            }
        }

        #[test]
        fn dialog_class_names_are_per_module_handle() {
            let _reset = SeamReset::new();
            let first_handle = dialog_module_handle().expect("dialog module handle");
            let kernel32: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
            // SAFETY: the module name is NUL-terminated.
            let second_handle = unsafe { GetModuleHandleW(kernel32.as_ptr()) };
            assert!(!second_handle.is_null());
            assert_ne!(first_handle, second_handle);
            let first_name = dialog_class_name(first_handle);
            let second_name = dialog_class_name(second_handle);
            assert_ne!(first_name, second_name);
            let first = register_dialog_class(&first_name, first_handle).expect("first class");
            let second = register_dialog_class(&second_name, second_handle).expect("second class");
            assert!(first.owned && second.owned);
            assert!(class_exists(first_handle, &first_name));
            assert!(class_exists(second_handle, &second_name));
            // SAFETY: both registrations own their classes.
            unsafe {
                first.unregister();
                second.unregister();
            }
            assert!(!class_exists(first_handle, &first_name));
            assert!(!class_exists(second_handle, &second_name));
        }

        #[test]
        fn dialog_class_uses_the_module_handle_of_window_proc() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let mut direct: HINSTANCE = ptr::null_mut();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            // SAFETY: window_proc is an address in this module.
            unsafe {
                GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut direct);
            }
            assert_eq!(hinstance, direct);
            let name = dialog_class_name(hinstance);
            let registration = register_dialog_class(&name, hinstance).expect("register");
            assert!(class_exists(hinstance, &name));
            // SAFETY: the registration owns the class.
            unsafe {
                registration.unregister();
            }
        }

        #[test]
        fn dialog_class_unregister_retries_and_records_its_outcome() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name = dialog_class_name(hinstance);

            let registration = register_dialog_class(&name, hinstance).expect("register");
            set_unregister_failures(2);
            // SAFETY: the registration owns the class.
            unsafe {
                registration.unregister();
            }
            let probe = last_unregister_probe();
            assert_eq!(probe.calls, 3);
            assert!(probe.succeeded);
            assert!(!unregister_failed());
            assert!(!class_exists(hinstance, &name));

            let registration = register_dialog_class(&name, hinstance).expect("register again");
            set_unregister_failures(UNREGISTER_ATTEMPTS);
            // SAFETY: the registration owns the class.
            unsafe {
                registration.unregister();
            }
            let probe = last_unregister_probe();
            assert_eq!(probe.calls, UNREGISTER_ATTEMPTS);
            assert!(!probe.succeeded);
            assert!(unregister_failed());
            assert!(class_exists(hinstance, &name));
            set_unregister_failures(0);
            // SAFETY: the name buffer outlives the call.
            let removed = unsafe { UnregisterClassW(name.as_ptr(), hinstance) };
            assert_ne!(removed, 0);
            assert!(!class_exists(hinstance, &name));
        }

        #[test]
        fn run_cancels_when_the_module_handle_is_unavailable() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let name: Vec<u16> = "FlexOdbcModuleFailureTest\0".encode_utf16().collect();
            assert!(!class_exists(hinstance, &name));
            set_class_name_override(Some(name.clone()));
            set_headless(true);
            set_test_script(TestScript::Close);
            set_module_handle_failure(true);
            assert!(dialog_module_handle().is_none());
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
            assert_eq!(outcome, DialogOutcome::Cancel);
            assert_eq!(last_run_probe().window, 0);
            assert!(!class_exists(hinstance, &name));
            set_module_handle_failure(false);
            assert!(dialog_module_handle().is_some());
        }

        #[test]
        fn child_returns_null_when_the_module_handle_is_unavailable() {
            let _reset = SeamReset::new();
            set_module_handle_failure(true);
            // SAFETY: the seam fails before the parent window is touched.
            let hwnd = unsafe { child(ptr::null_mut(), "STATIC", "", 0, 1) };
            assert!(hwnd.is_null());
        }

        #[test]
        fn run_registers_and_unregisters_the_class_around_the_loop() {
            let _reset = SeamReset::new();
            set_headless(true);
            set_test_script(TestScript::Close);
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let mut names: Vec<Vec<u16>> = Vec::new();
            for _ in 0..2 {
                let (mut tester, mut enumerator) = scripted();
                let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
                assert_eq!(outcome, DialogOutcome::Cancel);
                let probe = last_run_probe();
                assert_eq!(probe.window_hinstance, hinstance as isize);
                assert!(probe.class_existed_during_loop);
                assert!(!probe.class_name.is_empty());
                assert!(!class_exists(hinstance, &probe.class_name));
                names.push(probe.class_name);
            }
            assert_ne!(names[0], names[1]);
        }

        #[test]
        fn overlapping_dialog_runs_use_distinct_classes_and_unregister_independently() {
            let _reset = SeamReset::new();
            let hinstance = dialog_module_handle().expect("dialog module handle");
            let first_name = run_class_name(hinstance);
            let second_name = run_class_name(hinstance);
            assert_ne!(first_name, second_name);
            let first_class = register_dialog_class(&first_name, hinstance).expect("first class");
            let second_class =
                register_dialog_class(&second_name, hinstance).expect("second class");
            assert!(first_class.owned && second_class.owned);
            assert!(class_exists(hinstance, &first_name));
            assert!(class_exists(hinstance, &second_name));
            let first_hwnd = create_hidden_window(&first_name, hinstance);
            let second_hwnd = create_hidden_window(&second_name, hinstance);
            // SAFETY: first_hwnd is a live window.
            unsafe {
                DestroyWindow(first_hwnd);
            }
            // SAFETY: the first window is destroyed and first_class owns its class.
            unsafe {
                first_class.unregister();
            }
            assert!(!class_exists(hinstance, &first_name));
            assert!(class_exists(hinstance, &second_name));
            // SAFETY: second_hwnd is a live window.
            unsafe {
                DestroyWindow(second_hwnd);
            }
            // SAFETY: the second window is destroyed and second_class owns its class.
            unsafe {
                second_class.unregister();
            }
            assert!(!class_exists(hinstance, &first_name));
            assert!(!class_exists(hinstance, &second_name));
        }

        #[test]
        fn static_labels_paint_on_the_dialog_background() {
            let _reset = SeamReset::new();
            let mut dialog_plan = plan(Mode::Add, Some("Sales"));
            dialog_plan.required_only = true;
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "static_bg",
                700,
                |hwnd, state| {
                    // SAFETY: hwnd is live.
                    let class_brush = unsafe { GetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND) };
                    assert_eq!(class_brush, COLOR_BTNFACE as usize + 1);
                    // SAFETY: GetSysColorBrush has no preconditions.
                    let background = unsafe { GetSysColorBrush(COLOR_BTNFACE) };
                    assert!(!background.is_null());
                    // SAFETY: GetSysColorBrush has no preconditions.
                    let window_brush = unsafe { GetSysColorBrush(COLOR_WINDOW) };
                    assert!(!window_brush.is_null());
                    // SAFETY: a null reference DC creates a memory DC.
                    let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
                    assert!(!hdc.is_null());

                    let name_label = state.name_label.get();
                    assert!(!name_label.is_null());
                    // SAFETY: hwnd, hdc, and name_label are live.
                    let result = unsafe {
                        SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, name_label as LPARAM)
                    };
                    assert_eq!(result, background as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                        GetSysColor(COLOR_WINDOWTEXT)
                    });

                    let controls = state.controls.borrow().clone();
                    let disabled = controls
                        .iter()
                        .find(|control| control.disabled && !control.label.is_null())
                        .expect("disabled field label");
                    // SAFETY: hwnd, hdc, and the label are live.
                    let result = unsafe {
                        SendMessageW(
                            hwnd,
                            WM_CTLCOLORSTATIC,
                            hdc as WPARAM,
                            disabled.label as LPARAM,
                        )
                    };
                    assert_eq!(result, background as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                        GetSysColor(COLOR_GRAYTEXT)
                    });

                    let checkbox = controls
                        .iter()
                        .find(|control| control.kind == ControlKind::Checkbox)
                        .expect("checkbox");
                    // SAFETY: hwnd, hdc, and the checkbox are live.
                    let result = unsafe {
                        SendMessageW(
                            hwnd,
                            WM_CTLCOLORBTN,
                            hdc as WPARAM,
                            checkbox.input as LPARAM,
                        )
                    };
                    assert_eq!(result, background as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                        GetSysColor(COLOR_GRAYTEXT)
                    });

                    let status = state.status.get();
                    assert!(!status.is_null());
                    // SAFETY: hwnd, hdc, and status are live.
                    let result = unsafe {
                        SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, status as LPARAM)
                    };
                    assert_eq!(result, window_brush as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                        GetSysColor(COLOR_WINDOWTEXT)
                    });

                    // SAFETY: `LOGBRUSH` is plain-old data and zero is valid.
                    let mut logbrush: LOGBRUSH = unsafe { std::mem::zeroed() };
                    // SAFETY: background is a live brush and logbrush is a valid
                    // out-parameter.
                    let got = unsafe {
                        GetObjectW(
                            background as HGDIOBJ,
                            std::mem::size_of::<LOGBRUSH>() as i32,
                            &mut logbrush as *mut LOGBRUSH as *mut c_void,
                        )
                    };
                    assert_ne!(got, 0);
                    // SAFETY: GetSysColor has no preconditions.
                    assert_eq!(logbrush.lbColor, unsafe { GetSysColor(COLOR_BTNFACE) });

                    // SAFETY: `LOGBRUSH` is plain-old data and zero is valid.
                    let mut window_logbrush: LOGBRUSH = unsafe { std::mem::zeroed() };
                    // SAFETY: window_brush is a live brush and window_logbrush is
                    // a valid out-parameter.
                    let got = unsafe {
                        GetObjectW(
                            window_brush as HGDIOBJ,
                            std::mem::size_of::<LOGBRUSH>() as i32,
                            &mut window_logbrush as *mut LOGBRUSH as *mut c_void,
                        )
                    };
                    assert_ne!(got, 0);
                    // SAFETY: GetSysColor has no preconditions.
                    assert_eq!(window_logbrush.lbColor, unsafe {
                        GetSysColor(COLOR_WINDOW)
                    });

                    // SAFETY: hdc is the memory DC created above.
                    unsafe {
                        DeleteDC(hdc);
                    }
                },
            );
        }

        #[test]
        fn push_button_keeps_default_painting_on_wm_ctlcolorbtn() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "push_button_btn_color",
                700,
                |hwnd, state| {
                    // SAFETY: a null reference DC creates a memory DC.
                    let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
                    assert!(!hdc.is_null());
                    let terminal = state.terminal.get();
                    assert!(!terminal.is_null());
                    let style = style_of(terminal);
                    let kind = style & BS_TYPEMASK;
                    assert!(kind == BS_PUSHBUTTON || kind == BS_DEFPUSHBUTTON);
                    // SAFETY: hdc is live.
                    unsafe {
                        SetBkMode(hdc, OPAQUE as i32);
                    }
                    // SAFETY: hwnd, hdc, and terminal are live.
                    let result = unsafe {
                        SendMessageW(hwnd, WM_CTLCOLORBTN, hdc as WPARAM, terminal as LPARAM)
                    };
                    // SAFETY: hdc is live.
                    assert_eq!(
                        unsafe { GetBkMode(hdc) },
                        OPAQUE as i32,
                        "a push button keeps default painting, not the transparent checkbox path"
                    );
                    // SAFETY: hwnd, hdc, and terminal are live.
                    let default = unsafe {
                        DefWindowProcW(hwnd, WM_CTLCOLORBTN, hdc as WPARAM, terminal as LPARAM)
                    };
                    assert_eq!(result, default, "a push button keeps default painting");
                    // SAFETY: hdc is the memory DC created above.
                    unsafe {
                        DeleteDC(hdc);
                    }
                },
            );
        }

        #[test]
        fn tab_page_background_matches_the_dialog_background() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "tab_page_bg",
                700,
                |hwnd, state| {
                    let tab = state.tab.get();
                    assert!(is_visible(tab), "multi-group schema shows the tab control");
                    assert_eq!(class_name_of(tab), "SysTabControl32");
                    // The SysTabControl32 page area paints with COLOR_BTNFACE, so
                    // the dialog class brush must be the same system color.
                    // SAFETY: hwnd is live.
                    let class_brush = unsafe { GetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND) };
                    assert_eq!(class_brush, COLOR_BTNFACE as usize + 1);
                    // SAFETY: GetSysColorBrush has no preconditions.
                    let background = unsafe { GetSysColorBrush(COLOR_BTNFACE) };
                    assert!(!background.is_null());
                    // SAFETY: GetSysColorBrush has no preconditions.
                    let window_brush = unsafe { GetSysColorBrush(COLOR_WINDOW) };
                    assert!(!window_brush.is_null());
                    // SAFETY: a null reference DC creates a memory DC.
                    let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
                    assert!(!hdc.is_null());

                    let tab_rect = relative_rect(hwnd, tab);
                    let mut display = RECT {
                        left: tab_rect.left,
                        top: tab_rect.top,
                        right: tab_rect.right,
                        bottom: tab_rect.bottom,
                    };
                    // SAFETY: tab is live and display is a valid in/out rect.
                    unsafe {
                        SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut display as *mut RECT as LPARAM);
                    }

                    let controls = state.controls.borrow().clone();
                    let label = controls
                        .iter()
                        .find(|control| !control.label.is_null())
                        .expect("field label on the tab page");
                    let label_rect = relative_rect(hwnd, label.label);
                    assert!(
                        label_rect.left >= display.left
                            && label_rect.right <= display.right
                            && label_rect.top >= display.top
                            && label_rect.bottom <= display.bottom,
                        "label lies on the tab page"
                    );
                    // SAFETY: hwnd, hdc, and the label are live.
                    let result = unsafe {
                        SendMessageW(
                            hwnd,
                            WM_CTLCOLORSTATIC,
                            hdc as WPARAM,
                            label.label as LPARAM,
                        )
                    };
                    assert_eq!(result, background as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);

                    let checkbox = controls
                        .iter()
                        .find(|control| control.kind == ControlKind::Checkbox)
                        .expect("checkbox on the tab page");
                    let checkbox_rect = relative_rect(hwnd, checkbox.input);
                    assert!(
                        checkbox_rect.left >= display.left
                            && checkbox_rect.right <= display.right
                            && checkbox_rect.top >= display.top
                            && checkbox_rect.bottom <= display.bottom,
                        "checkbox lies on the tab page"
                    );
                    // SAFETY: hwnd, hdc, and the checkbox are live.
                    let result = unsafe {
                        SendMessageW(
                            hwnd,
                            WM_CTLCOLORBTN,
                            hdc as WPARAM,
                            checkbox.input as LPARAM,
                        )
                    };
                    assert_eq!(result, background as LRESULT);
                    // SAFETY: hdc is live.
                    assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);

                    let status = state.status.get();
                    assert!(!status.is_null());
                    // SAFETY: hwnd, hdc, and status are live.
                    let result = unsafe {
                        SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, status as LPARAM)
                    };
                    assert_eq!(result, window_brush as LRESULT);

                    // SAFETY: hdc is the memory DC created above.
                    unsafe {
                        DeleteDC(hdc);
                    }
                },
            );
        }

        #[test]
        fn label_column_width_is_content_aware() {
            let _reset = SeamReset::new();
            assert_eq!(label_column_width(&[]), MIN_LABEL_WIDTH);
            assert_eq!(label_column_width(&[0, 0]), MIN_LABEL_WIDTH);
            assert_eq!(label_column_width(&[-5, 10]), MIN_LABEL_WIDTH);
            assert_eq!(label_column_width(&[60, 120, 80]), 120);
            assert_eq!(label_column_width(&[10, 20]), MIN_LABEL_WIDTH);

            let shipped = schema::Schema::parse(include_str!("../../../config/setup-schema.json"))
                .expect("shipped schema");
            let mut shipped_plan = plan(Mode::Add, Some("Sales"));
            shipped_plan.schema = shipped;
            let model = DialogModel::new(&shipped_plan);
            let tabs = model.tabs();
            let mut labels = vec!["Data source name:".to_owned()];
            for field in &tabs[0].fields {
                if control_kind(field) != ControlKind::Checkbox {
                    labels.push(field.label.clone());
                }
            }
            let (font, is_stock) = ui_font();
            // SAFETY: font is a live font or null.
            let measure = unsafe { TextMeasure::new(font) };
            let measured: Vec<i32> = labels.iter().map(|label| measure.width(label)).collect();
            let width = label_column_width(&measured);
            assert!(width >= MIN_LABEL_WIDTH);
            assert!(
                width < 170,
                "shipped label column {width} is narrower than the old 170 px"
            );
            drop(measure);
            if !is_stock && !font.is_null() {
                // SAFETY: the font was created by ui_font and is no longer
                // selected into a DC.
                unsafe {
                    DeleteObject(font);
                }
            }
        }

        #[test]
        fn label_column_is_shared_by_name_and_field_rows() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "label_column",
                700,
                |hwnd, state| {
                    let input_x = state.input_x.get();
                    assert_eq!(input_x, MARGIN + state.label_column_width.get() + LABEL_GAP);
                    let name_edit = state.name_edit.get();
                    let name_label = state.name_label.get();
                    let name_rect = relative_rect(hwnd, name_edit);
                    assert_eq!(name_rect.left, input_x);
                    let name_label_rect = relative_rect(hwnd, name_label);
                    assert_eq!(name_label_rect.right, input_x - LABEL_GAP);
                    assert_ne!(style_of(name_label) & SS_RIGHT, 0);

                    let controls = state.controls.borrow().clone();
                    for control in &controls {
                        let input_rect = relative_rect(hwnd, control.input);
                        assert_eq!(input_rect.left, input_x, "input column shared");
                        if !control.label.is_null() {
                            let label_rect = relative_rect(hwnd, control.label);
                            assert_eq!(label_rect.right, input_x - LABEL_GAP);
                            assert_ne!(style_of(control.label) & SS_RIGHT, 0);
                        }
                    }
                },
            );

            let two_group = r#"{
              "version": 1,
              "groups": [
                {"name": "Long", "properties": [
                  {"key": "A", "label": "A very long label name", "type": "string"}
                ]},
                {"name": "Short", "properties": [
                  {"key": "B", "label": "X", "type": "string"}
                ]}
              ]
            }"#;
            let mut switch_plan = plan(Mode::ConnectPrompt, None);
            switch_plan.schema = schema::Schema::parse(two_group).expect("schema");
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &switch_plan,
                &mut tester,
                &mut enumerator,
                "label_column_switch",
                700,
                |hwnd, state| {
                    let first_x = state.input_x.get();
                    let first_width = state.label_column_width.get();
                    assert!(first_width > MIN_LABEL_WIDTH);
                    let tab = state.tab.get();
                    // SAFETY: tab and hwnd are live; the header outlives the
                    // synchronous message.
                    unsafe {
                        SendMessageW(tab, TCM_SETCURSEL, 1, 0);
                        let mut header: NMHDR = std::mem::zeroed();
                        header.code = TCN_SELCHANGE;
                        SendMessageW(hwnd, WM_NOTIFY, 0, &header as *const NMHDR as LPARAM);
                    }
                    let second_x = state.input_x.get();
                    let second_width = state.label_column_width.get();
                    assert_eq!(second_width, MIN_LABEL_WIDTH);
                    assert_ne!(first_x, second_x, "input column recomputed on tab switch");
                    assert_eq!(second_x, MARGIN + second_width + LABEL_GAP);
                    let controls = state.controls.borrow().clone();
                    for control in &controls {
                        let input_rect = relative_rect(hwnd, control.input);
                        assert_eq!(input_rect.left, second_x);
                    }
                },
            );
        }

        #[test]
        fn layout_has_no_gap_between_fields_and_status_area() {
            let _reset = SeamReset::new();
            let shipped = schema::Schema::parse(include_str!("../../../config/setup-schema.json"))
                .expect("shipped schema");
            let mut shipped_plan = plan(Mode::Add, Some("Sales"));
            shipped_plan.schema = shipped;
            let (mut tester, mut enumerator) = scripted();
            let shipped_height = with_dialog(
                &shipped_plan,
                &mut tester,
                &mut enumerator,
                "layout_shipped",
                700,
                |hwnd, state| {
                    assert_eq!(
                        state.status_top.get(),
                        state.field_top.get() + state.field_page.get() + SECTION_GAP
                    );
                    let (_, client_height) = client_size(hwnd);
                    assert_eq!(
                        client_height,
                        state.button_y.get() + CONTROL_HEIGHT + MARGIN
                    );
                    assert_eq!(client_height, WINDOW_CLIENT_HEIGHT);
                    assert!(
                        !is_visible(state.scroll.get()),
                        "scrollbar hidden when content fits"
                    );
                    client_height
                },
            );

            let one_field = r#"{
              "version": 1,
              "groups": [{"name": "Connection", "properties": [
                {"key": "Server", "label": "Server", "type": "string"}
              ]}]
            }"#;
            let mut short_plan = plan(Mode::Add, Some("Sales"));
            short_plan.schema = schema::Schema::parse(one_field).expect("schema");
            let (mut tester, mut enumerator) = scripted();
            let short_height = with_dialog(
                &short_plan,
                &mut tester,
                &mut enumerator,
                "layout_short",
                700,
                |hwnd, _state| client_size(hwnd).1,
            );
            assert_eq!(
                short_height, shipped_height,
                "fewer fields keep the fixed window height"
            );
        }

        #[test]
        fn tall_schema_scrolls_in_fixed_height_layout() {
            let _reset = SeamReset::new();
            let mut properties = Vec::new();
            for index in 0..20 {
                properties.push(format!(
                    r#"{{"key": "F{index}", "label": "Field {index}", "type": "string"}}"#
                ));
            }
            let tall = format!(
                r#"{{"version": 1, "groups": [{{"name": "Connection", "properties": [{}]}}]}}"#,
                properties.join(",")
            );
            let mut tall_plan = plan(Mode::Add, Some("Sales"));
            tall_plan.schema = schema::Schema::parse(&tall).expect("schema");
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &tall_plan,
                &mut tester,
                &mut enumerator,
                "tall_schema",
                700,
                |hwnd, state| {
                    let (_, content) = state.model.borrow().layout();
                    let expected_page = WINDOW_CLIENT_HEIGHT
                        - MARGIN
                        - CONTROL_HEIGHT
                        - SECTION_GAP
                        - state.status_height.get()
                        - SECTION_GAP
                        - state.field_top.get();
                    assert_eq!(client_size(hwnd).1, WINDOW_CLIENT_HEIGHT);
                    assert!(content > expected_page);
                    assert_eq!(state.field_page.get(), expected_page);
                    assert!(
                        is_visible(state.scroll.get()),
                        "scrollbar visible for tall content"
                    );
                    assert_eq!(
                        state.status_top.get(),
                        state.field_top.get() + state.field_page.get() + SECTION_GAP
                    );
                    assert!(
                        state.button_y.get() >= state.status_top.get() + state.status_height.get()
                    );

                    // SAFETY: hwnd is live and state owns its controls.
                    unsafe {
                        scroll_by(hwnd, state, 100_000);
                    }
                    let offset = state.model.borrow().scroll_offset();
                    assert_eq!(offset, content - state.field_page.get());
                    // SAFETY: hwnd is live and state owns its controls.
                    unsafe {
                        scroll_by(hwnd, state, -100_000);
                    }
                    assert_eq!(state.model.borrow().scroll_offset(), 0);
                },
            );
        }

        #[test]
        fn combo_dropdown_shows_multiple_items() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "combo_items",
                700,
                |hwnd, state| {
                    let controls = state.controls.borrow().clone();
                    let combo = controls
                        .iter()
                        .find(|control| control.kind == ControlKind::Dropdown)
                        .expect("enum field combo");
                    // SAFETY: the combo is a live child of hwnd.
                    let item_height =
                        unsafe { SendMessageW(combo.input, CB_GETITEMHEIGHT, 0, 0) } as i32;
                    assert!(item_height > 0);
                    // SAFETY: the combo is a live child of hwnd.
                    let closed_height =
                        unsafe { SendMessageW(combo.input, CB_GETITEMHEIGHT, usize::MAX, 0) }
                            as i32;
                    assert_eq!(closed_height, COMBO_SELECTION_HEIGHT);
                    let input_rect = relative_rect(hwnd, combo.input);
                    assert_eq!(
                        input_rect.bottom - input_rect.top,
                        CONTROL_HEIGHT,
                        "closed combo matches the edit control height"
                    );
                    // A CBS_DROPDOWNLIST combo's window rect is its closed
                    // height; the drop-down list height is reported separately
                    // by CB_GETDROPPEDCONTROLRECT.
                    let mut drop_rect: RECT = unsafe { std::mem::zeroed() };
                    // SAFETY: the combo is a live child of hwnd and drop_rect is
                    // a valid out-parameter for CB_GETDROPPEDCONTROLRECT.
                    let ok = unsafe {
                        SendMessageW(
                            combo.input,
                            CB_GETDROPPEDCONTROLRECT,
                            0,
                            &mut drop_rect as *mut RECT as LPARAM,
                        )
                    };
                    assert_ne!(ok, 0, "CB_GETDROPPEDCONTROLRECT succeeds");
                    let drop_height = drop_rect.bottom - drop_rect.top;
                    assert!(
                        drop_height >= 4 * item_height,
                        "drop-down height {drop_height} shows multiple items (item {item_height})"
                    );
                    assert!(
                        drop_height <= 8 * item_height + 4,
                        "drop-down height {drop_height} stays within 8 items"
                    );
                    let style = style_of(combo.input);
                    assert_ne!(style & WS_BORDER, 0);
                    assert_eq!(style & CBS_DROPDOWNLIST, CBS_DROPDOWNLIST);
                    assert_ne!(style & CBS_HASSTRINGS, 0);
                    assert_ne!(style & WS_TABSTOP, 0);
                },
            );
        }

        #[test]
        fn status_area_shows_the_complete_long_failure_text() {
            let _reset = SeamReset::new();
            let mut dialog_plan = plan(Mode::Add, Some("Sales"));
            dialog_plan.values = values(&[("Server", "db")]);
            let launch_failure = "the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value".to_owned();
            let long_failure = (0..30)
                .map(|index| format!("line {index}"))
                .collect::<Vec<_>>()
                .join("\n");
            let mut tester = ScriptedConnectionTester::new([
                TestOutcome::Failed {
                    sql_state: None,
                    message: launch_failure.clone(),
                },
                TestOutcome::Failed {
                    sql_state: None,
                    message: long_failure.clone(),
                },
            ]);
            let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
            let message_shown = Arc::new(Mutex::new(false));
            let message_shown_clone = Arc::clone(&message_shown);
            set_show_message_hook(move |_| {
                *message_shown_clone.lock_recover() = true;
            });
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "status_long_failure",
                700,
                |hwnd, state| {
                    let status = state.status.get();
                    let test_button = state.test.get();

                    click(hwnd, TEST_ID);
                    let expected = format!("Connection failed: {launch_failure}");
                    assert_eq!(normalized_text(status), expected);
                    assert!(normalized_text(status).contains('\n'));
                    assert!(
                        normalized_text(status)
                            .contains("--launch-material-stdin requires a value")
                    );
                    let style = style_of(status);
                    assert_ne!(style & ES_MULTILINE, 0);
                    assert_ne!(style & ES_READONLY, 0);
                    let (_, client_height) = client_size(hwnd);
                    let status_height = state.status_height.get();
                    let line_height = state.line_height.get();
                    assert!(status_height >= line_height);
                    assert!(status_height <= MAX_STATUS_LINES * line_height);
                    assert!(
                        status_height > line_height,
                        "multi-line text grows the status row"
                    );
                    assert_eq!(
                        client_height,
                        state.button_y.get() + CONTROL_HEIGHT + MARGIN
                    );
                    assert!(!state.done.get());
                    // SAFETY: hwnd is live.
                    assert_ne!(unsafe { IsWindow(hwnd) }, 0);
                    // SAFETY: the test button is a live child of hwnd.
                    assert_ne!(unsafe { IsWindowEnabled(test_button) }, 0);
                    assert!(!*message_shown.lock_recover(), "no message box for Test");

                    click(hwnd, TEST_ID);
                    let expected_long = format!("Connection failed: {long_failure}");
                    assert_eq!(normalized_text(status), expected_long);
                    assert_eq!(state.status_height.get(), MAX_STATUS_LINES * line_height);
                    assert_ne!(
                        style_of(status) & WS_VSCROLL,
                        0,
                        "long status is scrollable"
                    );
                    assert!(!*message_shown.lock_recover());
                },
            );
        }

        #[test]
        fn status_area_shows_validation_problems_inline() {
            let _reset = SeamReset::new();
            let mut dialog_plan = plan(Mode::Add, Some("Sales"));
            dialog_plan.values = values(&[
                ("Server", "db"),
                ("Port", "abc"),
                ("Encrypt", "maybe"),
                ("Authentication", "other"),
            ]);
            let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);
            let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
            let message_shown = Arc::new(Mutex::new(false));
            let message_shown_clone = Arc::clone(&message_shown);
            set_show_message_hook(move |_| {
                *message_shown_clone.lock_recover() = true;
            });
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "status_validation",
                700,
                |hwnd, state| {
                    let status = state.status.get();
                    let test_button = state.test.get();
                    click(hwnd, TEST_ID);
                    let problems: Vec<String> = {
                        let model = state.model.borrow();
                        model
                            .problems()
                            .iter()
                            .map(|problem| problem.message.clone())
                            .collect()
                    };
                    assert!(problems.len() >= 2, "multiple validation problems");
                    let expected =
                        format!("The current values are invalid.\n{}", problems.join("\n"));
                    let text = normalized_text(status);
                    assert_eq!(text, expected);
                    let lines: Vec<&str> = text.split('\n').collect();
                    assert_eq!(lines[0], "The current values are invalid.");
                    assert_eq!(lines.len(), problems.len() + 1);
                    for (line, problem) in lines[1..].iter().zip(problems.iter()) {
                        assert_eq!(line, problem);
                    }
                    assert!(
                        !*message_shown.lock_recover(),
                        "no message box for validation"
                    );
                    assert!(!state.done.get());
                    // SAFETY: hwnd is live.
                    assert_ne!(unsafe { IsWindow(hwnd) }, 0);
                    // SAFETY: the test button is a live child of hwnd.
                    assert_ne!(unsafe { IsWindowEnabled(test_button) }, 0);
                },
            );
        }

        #[test]
        fn status_area_grows_for_long_text_and_scrolls_past_the_max() {
            let _reset = SeamReset::new();
            let mut dialog_plan = plan(Mode::Add, Some("Sales"));
            dialog_plan.values = values(&[("Server", "db")]);
            let long_message = (0..30)
                .map(|index| format!("line {index}"))
                .collect::<Vec<_>>()
                .join("\n");
            let mut tester = ScriptedConnectionTester::new([
                TestOutcome::Success,
                TestOutcome::Failed {
                    sql_state: None,
                    message: long_message.clone(),
                },
            ]);
            let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "status_grow",
                700,
                |hwnd, state| {
                    let status = state.status.get();
                    click(hwnd, TEST_ID);
                    let line_height = state.line_height.get();
                    let short_height = state.status_height.get();
                    assert_eq!(
                        short_height, CONTROL_HEIGHT,
                        "short status keeps the control height"
                    );
                    let short_client = client_size(hwnd).1;
                    let short_page = state.field_page.get();
                    assert_eq!(short_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
                    assert_eq!(short_client, WINDOW_CLIENT_HEIGHT);
                    let status_rect = relative_rect(hwnd, status);
                    assert_eq!(status_rect.top, state.status_top.get());
                    assert_eq!(status_rect.bottom, state.status_top.get() + short_height);
                    assert!(state.status_top.get() + short_height <= state.button_y.get());
                    let button_rect = relative_rect(hwnd, state.terminal.get());
                    assert!(status_rect.bottom <= button_rect.top);

                    click(hwnd, TEST_ID);
                    let long_height = state.status_height.get();
                    assert_eq!(long_height, MAX_STATUS_LINES * line_height);
                    assert!(long_height > short_height);
                    let long_client = client_size(hwnd).1;
                    assert_eq!(long_client, short_client, "window height stays fixed");
                    assert_eq!(long_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
                    assert!(
                        state.field_page.get() < short_page,
                        "growing status takes space from the field page"
                    );
                    assert_ne!(style_of(status) & WS_VSCROLL, 0, "scrollable past the max");
                    let expected = format!("Connection failed: {long_message}");
                    assert_eq!(normalized_text(status), expected);
                    let status_rect = relative_rect(hwnd, status);
                    assert_eq!(status_rect.top, state.status_top.get());
                    assert_eq!(status_rect.bottom, state.status_top.get() + long_height);
                    assert!(state.status_top.get() + long_height <= state.button_y.get());
                    let button_rect = relative_rect(hwnd, state.terminal.get());
                    assert!(status_rect.bottom <= button_rect.top);
                },
            );
        }

        #[test]
        fn status_scrollbar_clears_when_a_long_status_shrinks_back() {
            let _reset = SeamReset::new();
            let mut dialog_plan = plan(Mode::Add, Some("Sales"));
            dialog_plan.values = values(&[("Server", "db")]);
            let long_message = (0..30)
                .map(|index| format!("line {index}"))
                .collect::<Vec<_>>()
                .join("\n");
            let mut tester = ScriptedConnectionTester::new([
                TestOutcome::Failed {
                    sql_state: None,
                    message: long_message,
                },
                TestOutcome::Success,
            ]);
            let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "status_scrollbar_clears",
                700,
                |hwnd, state| {
                    let status = state.status.get();
                    let line_height = state.line_height.get();
                    click(hwnd, TEST_ID);
                    let long_height = MAX_STATUS_LINES * line_height;
                    assert_eq!(state.status_height.get(), long_height);
                    assert_ne!(style_of(status) & WS_VSCROLL, 0, "long status scrollable");
                    let long_rect = relative_rect(hwnd, status);
                    assert_eq!(long_rect.bottom - long_rect.top, long_height);
                    let long_client = client_size(hwnd).1;
                    let long_page = state.field_page.get();

                    click(hwnd, TEST_ID);
                    assert_eq!(normalized_text(status), "Connection succeeded.");
                    assert_eq!(
                        state.status_height.get(),
                        CONTROL_HEIGHT,
                        "short status row shrinks back"
                    );
                    assert_eq!(
                        style_of(status) & WS_VSCROLL,
                        0,
                        "short status clears WS_VSCROLL"
                    );
                    let short_rect = relative_rect(hwnd, status);
                    assert_eq!(short_rect.top, state.status_top.get());
                    assert_eq!(short_rect.bottom - short_rect.top, CONTROL_HEIGHT);
                    let short_client = client_size(hwnd).1;
                    assert_eq!(short_client, long_client, "window height stays fixed");
                    assert_eq!(short_client, WINDOW_CLIENT_HEIGHT);
                    assert!(
                        state.field_page.get() > long_page,
                        "shrinking status returns space to the field page"
                    );
                    assert_eq!(short_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
                },
            );
        }

        #[test]
        fn controls_share_height_and_edge_treatment() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "control_heights",
                700,
                |hwnd, state| {
                    let controls = state.controls.borrow().clone();
                    for control in &controls {
                        let input_rect = relative_rect(hwnd, control.input);
                        let input_height = input_rect.bottom - input_rect.top;
                        let style = style_of(control.input);
                        let exstyle = ex_style_of(control.input);
                        match control.kind {
                            ControlKind::Checkbox => {
                                assert_eq!(input_height, CONTROL_HEIGHT);
                            }
                            ControlKind::Dropdown => {
                                assert_eq!(
                                    input_height, CONTROL_HEIGHT,
                                    "closed combo matches the edit control height"
                                );
                                // SAFETY: the combo is a live child of hwnd.
                                let closed = unsafe {
                                    SendMessageW(control.input, CB_GETITEMHEIGHT, usize::MAX, 0)
                                } as i32;
                                assert_eq!(closed, COMBO_SELECTION_HEIGHT);
                                assert_ne!(style & WS_BORDER, 0);
                                assert_eq!(exstyle & WS_EX_CLIENTEDGE, 0);
                            }
                            _ => {
                                assert_eq!(input_height, CONTROL_HEIGHT);
                                assert_ne!(style & WS_BORDER, 0);
                                assert_eq!(exstyle & WS_EX_CLIENTEDGE, 0);
                            }
                        }
                        if !control.label.is_null() {
                            let label_rect = relative_rect(hwnd, control.label);
                            assert_eq!(label_rect.top, input_rect.top);
                            assert_eq!(label_rect.bottom, input_rect.bottom);
                            assert_eq!(
                                label_rect.top + label_rect.bottom,
                                input_rect.top + input_rect.bottom,
                                "label vertically centered against input"
                            );
                        }
                    }
                    let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
                    let name_label_rect = relative_rect(hwnd, state.name_label.get());
                    assert_eq!(name_edit_rect.bottom - name_edit_rect.top, CONTROL_HEIGHT);
                    assert_eq!(name_label_rect.top, name_edit_rect.top);
                    assert_eq!(name_label_rect.bottom, name_edit_rect.bottom);

                    for button in [state.terminal.get(), state.cancel.get(), state.test.get()] {
                        let rect = relative_rect(hwnd, button);
                        assert_eq!(rect.bottom - rect.top, CONTROL_HEIGHT);
                    }
                },
            );
        }

        #[test]
        fn checkbox_carries_its_label_next_to_the_input_column() {
            let _reset = SeamReset::new();
            let dialog_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &dialog_plan,
                &mut tester,
                &mut enumerator,
                "checkbox_label",
                700,
                |hwnd, state| {
                    let controls = state.controls.borrow().clone();
                    let checkbox = controls
                        .iter()
                        .find(|control| control.kind == ControlKind::Checkbox)
                        .expect("bool field");
                    assert!(checkbox.label.is_null(), "no separate STATIC label");
                    assert_eq!(class_name_of(checkbox.input), "Button");
                    let style = style_of(checkbox.input);
                    assert_eq!(style & BS_TYPEMASK, BS_AUTOCHECKBOX);
                    assert_ne!(style & WS_TABSTOP, 0);
                    assert_eq!(normalized_text(checkbox.input), "Encrypt");
                    let rect = relative_rect(hwnd, checkbox.input);
                    assert_eq!(rect.left, state.input_x.get());
                    assert_eq!(
                        rect.left,
                        MARGIN + state.label_column_width.get() + LABEL_GAP
                    );
                    assert_eq!(rect.bottom - rect.top, CONTROL_HEIGHT);
                    // SAFETY: the checkbox is a live child of hwnd.
                    assert_ne!(unsafe { IsWindowEnabled(checkbox.input) }, 0);
                },
            );

            let mut disabled_plan = plan(Mode::Add, Some("Sales"));
            disabled_plan.required_only = true;
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &disabled_plan,
                &mut tester,
                &mut enumerator,
                "checkbox_disabled",
                700,
                |_hwnd, state| {
                    let controls = state.controls.borrow().clone();
                    let checkbox = controls
                        .iter()
                        .find(|control| control.kind == ControlKind::Checkbox)
                        .expect("bool field");
                    // SAFETY: the checkbox is a live child of the dialog.
                    assert_eq!(unsafe { IsWindowEnabled(checkbox.input) }, 0);
                },
            );
        }

        #[test]
        fn single_group_hides_the_tab_control_and_multi_group_shows_a_page() {
            let _reset = SeamReset::new();
            let shipped = schema::Schema::parse(include_str!("../../../config/setup-schema.json"))
                .expect("shipped schema");
            let mut single_plan = plan(Mode::Add, Some("Sales"));
            single_plan.schema = shipped;
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &single_plan,
                &mut tester,
                &mut enumerator,
                "single_group",
                700,
                |hwnd, state| {
                    let tab = state.tab.get();
                    assert!(!is_visible(tab), "single group hides the tab control");
                    assert_eq!(state.tab_height.get(), 0);
                    assert_eq!(state.page_top.get(), MARGIN);
                    let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
                    assert_eq!(name_edit_rect.top, MARGIN);
                    let controls = state.controls.borrow().clone();
                    let first_input = relative_rect(hwnd, controls[0].input);
                    assert_eq!(first_input.top, MARGIN + NAME_HEIGHT + PADDING);
                },
            );

            let multi_plan = plan(Mode::Add, Some("Sales"));
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &multi_plan,
                &mut tester,
                &mut enumerator,
                "multi_group",
                700,
                |hwnd, state| {
                    let tab = state.tab.get();
                    assert!(is_visible(tab), "multi group shows the tab control");
                    assert_eq!(state.tab_height.get(), TAB_HEIGHT);
                    assert_eq!(state.page_top.get(), MARGIN + TAB_HEIGHT + MARGIN);
                    let tab_rect = relative_rect(hwnd, tab);
                    let mut display = RECT {
                        left: tab_rect.left,
                        top: tab_rect.top,
                        right: tab_rect.right,
                        bottom: tab_rect.bottom,
                    };
                    // SAFETY: tab is live and display is a valid in/out rect.
                    unsafe {
                        SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut display as *mut RECT as LPARAM);
                    }
                    let width = client_size(hwnd).0;
                    assert!(display.left <= MARGIN, "display left encloses page");
                    assert!(
                        display.right >= width - MARGIN,
                        "display right encloses page"
                    );
                    assert!(
                        display.top <= state.page_top.get(),
                        "display top encloses page"
                    );
                    assert!(
                        display.bottom >= state.field_top.get() + state.field_page.get(),
                        "display bottom encloses field page"
                    );
                    let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
                    assert!(
                        name_edit_rect.left >= display.left
                            && name_edit_rect.right <= display.right
                    );
                    assert!(
                        name_edit_rect.top >= display.top
                            && name_edit_rect.bottom <= display.bottom
                    );
                    let controls = state.controls.borrow().clone();
                    for control in &controls {
                        let rect = relative_rect(hwnd, control.input);
                        assert!(rect.left >= display.left && rect.right <= display.right);
                        if rect.top < 0 {
                            continue;
                        }
                        assert!(rect.top >= display.top);
                        let bottom = if control.kind == ControlKind::Dropdown {
                            rect.top + CONTROL_HEIGHT
                        } else {
                            rect.bottom
                        };
                        assert!(bottom <= display.bottom);
                    }

                    let first_client = client_size(hwnd).1;
                    let first_page = state.field_page.get();
                    // SAFETY: tab and hwnd are live; the header outlives the
                    // synchronous message.
                    unsafe {
                        SendMessageW(tab, TCM_SETCURSEL, 1, 0);
                        let mut header: NMHDR = std::mem::zeroed();
                        header.code = TCN_SELCHANGE;
                        SendMessageW(hwnd, WM_NOTIFY, 0, &header as *const NMHDR as LPARAM);
                    }
                    let second_client = client_size(hwnd).1;
                    let second_page = state.field_page.get();
                    assert_eq!(state.model.borrow().active_tab(), 1);
                    assert_eq!(
                        second_page, first_page,
                        "field page fills the fixed window height"
                    );
                    assert_eq!(
                        second_client, first_client,
                        "window height stays fixed across tabs"
                    );
                    assert_eq!(second_client, WINDOW_CLIENT_HEIGHT);
                    assert_eq!(
                        second_client,
                        state.button_y.get() + CONTROL_HEIGHT + MARGIN
                    );
                },
            );
        }

        #[test]
        fn auth_dropdown_rebuilds_credential_fields() {
            let _reset = SeamReset::new();
            let mut auth_plan = plan(Mode::Add, Some("Sales"));
            auth_plan.schema =
                schema::Schema::parse(super::super::tests::AUTH_SCHEMA).expect("schema");
            let (mut tester, mut enumerator) = scripted();
            with_dialog(
                &auth_plan,
                &mut tester,
                &mut enumerator,
                "auth_rebuild",
                700,
                |hwnd, state| {
                    let before_height = client_size(hwnd).1;
                    let controls = state.controls.borrow().clone();
                    let keys: Vec<String> =
                        controls.iter().map(|control| control.key.clone()).collect();
                    assert_eq!(keys, vec!["Server", "Port", "AuthType"]);
                    let auth = controls
                        .iter()
                        .find(|control| control.key == "AuthType")
                        .expect("auth combo");
                    // SAFETY: the combo and hwnd are live; WM_COMMAND is
                    // synchronous.
                    unsafe {
                        SendMessageW(auth.input, CB_SETCURSEL, 1, 0);
                        SendMessageW(
                            hwnd,
                            WM_COMMAND,
                            ((CBN_SELCHANGE as usize) << 16) | auth.id as usize,
                            auth.input as LPARAM,
                        );
                    }
                    let controls = state.controls.borrow().clone();
                    let keys: Vec<String> =
                        controls.iter().map(|control| control.key.clone()).collect();
                    assert_eq!(keys, vec!["Server", "Port", "AuthType", "UID", "PWD"]);
                    let auth = controls
                        .iter()
                        .find(|control| control.key == "AuthType")
                        .expect("rebuilt auth combo");
                    // SAFETY: the rebuilt combo is a live child of hwnd.
                    let selected = unsafe { SendMessageW(auth.input, CB_GETCURSEL, 0, 0) };
                    assert_eq!(selected, 1);
                    assert_eq!(state.model.borrow().auth_type(), "User/Password");
                    let after_height = client_size(hwnd).1;
                    assert_eq!(after_height, before_height, "window height stays fixed");
                    assert_eq!(after_height, WINDOW_CLIENT_HEIGHT);
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup_engine::engine::{DialogPlan, Mode};
    use crate::setup_engine::enumerate::{EnumerateOutcome, EnumerateScope};
    use crate::setup_engine::provider;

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
            {"key": "ApiKey", "label": "API key", "type": "string", "secret": true},
            {"key": "PWD", "label": "Password", "type": "password"}
          ]
        },
        {
          "name": "Advanced",
          "properties": [
            {"key": "Timeout", "label": "Timeout", "type": "int", "default": 30},
            {"key": "Note", "label": "Note", "type": "string", "help": "Any note"}
          ]
        }
      ]
    }"#;

    pub(super) fn schema() -> schema::Schema {
        schema::Schema::parse(SCHEMA).expect("schema")
    }

    pub(super) fn plan(mode: Mode, dsn: Option<&str>) -> DialogPlan {
        let schema = schema();
        let values = BTreeMap::new();
        let mut policy = mode.policy();
        if matches!(mode, Mode::Add | Mode::ConnectPrompt)
            && dsn.is_some_and(|name| !name.is_empty())
        {
            policy.name_field = NameField::ReadOnly;
        }
        DialogPlan {
            mode,
            policy,
            driver: "Sample Driver".to_owned(),
            dsn: dsn.map(str::to_owned),
            scope: provider::SetupScope::User,
            schema,
            values,
            secret_keys: vec!["ApiKey".to_owned(), "PWD".to_owned()],
            required_only: false,
            editable_keys: Vec::new(),
        }
    }

    pub(super) fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn model_with(mode: Mode, dsn: Option<&str>, pairs: &[(&str, &str)]) -> DialogModel {
        let mut plan = plan(mode, dsn);
        plan.values = values(pairs);
        DialogModel::new(&plan)
    }

    const NEGATIVE_RANGE_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "Connection",
        "properties": [
          {"key": "Offset", "label": "Offset", "type": "int", "min": -100, "max": 100}
        ]
      }]
    }"#;

    const NEGATIVE_MIN_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "Connection",
        "properties": [
          {"key": "Offset", "label": "Offset", "type": "int", "min": -10, "max": 10}
        ]
      }]
    }"#;

    fn model_for_schema(schema_json: &str, pairs: &[(&str, &str)]) -> DialogModel {
        let mut plan = plan(Mode::Add, Some("Sales"));
        plan.schema = schema::Schema::parse(schema_json).expect("schema");
        plan.values = values(pairs);
        DialogModel::new(&plan)
    }

    #[test]
    fn tabs_follow_schema_group_and_property_order() {
        let model = model_with(Mode::Add, Some("Sales"), &[]);
        let tabs = model.tabs();

        assert_eq!(
            tabs.iter().map(|tab| tab.name.as_str()).collect::<Vec<_>>(),
            vec!["Connection", "Advanced"]
        );
        assert_eq!(
            tabs[0]
                .fields
                .iter()
                .map(|field| field.key.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Server",
                "Port",
                "Encrypt",
                "Authentication",
                "ApiKey",
                "PWD"
            ]
        );
        assert_eq!(
            tabs[1]
                .fields
                .iter()
                .map(|field| field.key.as_str())
                .collect::<Vec<_>>(),
            vec!["Timeout", "Note"]
        );
    }

    #[test]
    fn fields_mirror_types_secrets_and_choices() {
        let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let fields = &model.tabs()[0].fields;

        assert_eq!(fields[0].kind, schema::PropertyType::String);
        assert_eq!(fields[0].text, "db");
        assert_eq!(fields[1].kind, schema::PropertyType::Int);
        assert_eq!(fields[1].text, "");
        assert!(!fields[2].checked);
        assert!(fields[3].choices == vec!["sql", "windows"]);
        assert!(fields[4].secret);
        assert!(fields[5].secret);
        assert!(!fields[0].secret);

        let typed: schema::Schema = schema::Schema::parse(
            r#"{
              "version": 1,
              "groups": [{
                "name": "G",
                "properties": [
                  {"key": "Trace", "label": "Trace", "type": "path"},
                  {"key": "PWD", "label": "PWD", "type": "string"},
                  {"key": "Token", "label": "Token", "type": "string", "secret": true}
                ]
              }]
            }"#,
        )
        .expect("typed schema");
        let mut typed_plan = plan(Mode::Add, Some("Sales"));
        typed_plan.schema = typed;
        typed_plan.values = BTreeMap::new();
        let typed_model = DialogModel::new(&typed_plan);
        let typed_fields = &typed_model.tabs()[0].fields;
        assert_eq!(typed_fields[0].kind, schema::PropertyType::Path);
        assert!(typed_fields[1].secret, "PWD is secret as a plain string");
        assert!(typed_fields[2].secret);
    }

    #[test]
    fn required_labels_help_and_pwd_secrecy() {
        let mut plan = plan(Mode::Add, Some("Sales"));
        plan.values = values(&[("Server", "db")]);
        let model = DialogModel::new(&plan);
        let tabs = model.tabs();

        assert_eq!(tabs[0].fields[0].label, "Server:");
        assert_eq!(tabs[0].fields[1].label, "Port:");
        assert_eq!(tabs[1].fields[1].help.as_deref(), Some("Any note"));
        assert!(tabs[0].fields[5].secret);
    }

    #[test]
    fn prefill_marks_a_true_bool_checked() {
        let model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("Encrypt", "True")],
        );
        assert!(model.tabs()[0].fields[2].checked);
    }

    #[test]
    fn name_field_and_terminal_label_follow_the_mode() {
        for (mode, editable, label) in [
            (Mode::Add, false, "Save"),
            (Mode::Configure, false, "Save"),
            (Mode::Remove, false, "Remove"),
            (Mode::ConnectPrompt, false, "Connect"),
        ] {
            let model = model_with(mode, Some("Sales"), &[]);
            assert_eq!(model.name_editable(), editable, "{mode:?}");
            assert_eq!(model.terminal_label(), label, "{mode:?}");
            assert_eq!(model.dsn(), "Sales", "{mode:?}");
        }

        for dsn in [None, Some("")] {
            let add = model_with(Mode::Add, dsn, &[]);
            assert!(
                add.name_editable(),
                "an add without a supplied name is editable"
            );
        }

        let prompt = model_with(Mode::ConnectPrompt, None, &[]);
        assert_eq!(prompt.dsn(), "");
    }

    #[test]
    fn a_supplied_add_name_is_read_only_and_stays_pinned() {
        let mut model = model_with(Mode::Add, Some("Supplied"), &[("Server", "db")]);
        assert!(!model.name_editable());
        model.set_dsn("Renamed");
        assert_eq!(model.dsn(), "Supplied");
        let Some(DialogOutcome::Submit { dsn, .. }) = model.try_submit() else {
            panic!("expected Submit");
        };
        assert_eq!(dsn.as_deref(), Some("Supplied"));

        let mut editable = model_with(Mode::Add, None, &[("Server", "db")]);
        assert!(editable.name_editable());
        editable.set_dsn("Dialog Named");
        assert_eq!(editable.dsn(), "Dialog Named");
    }

    #[test]
    fn connect_prompt_shows_a_supplied_name_read_only() {
        let mut supplied = model_with(Mode::ConnectPrompt, Some("Sales"), &[("Server", "db")]);
        assert!(supplied.name_present());
        assert!(!supplied.name_editable());
        supplied.set_dsn("Renamed");
        assert_eq!(supplied.dsn(), "Sales");
        let Some(DialogOutcome::Submit { dsn, .. }) = supplied.try_submit() else {
            panic!("expected Submit");
        };
        assert_eq!(dsn.as_deref(), Some("Sales"));

        let mut absent = model_with(Mode::ConnectPrompt, None, &[("Server", "db")]);
        assert!(!absent.name_present());
        assert!(!absent.name_editable());
        let Some(DialogOutcome::Submit { dsn, .. }) = absent.try_submit() else {
            panic!("expected Submit");
        };
        assert_eq!(dsn, None);
    }

    #[test]
    fn editing_updates_declared_values_case_insensitively() {
        let mut model = model_with(Mode::Add, None, &[("Server", "db")]);

        model.set_text("server", "other");
        model.set_checked("ENCRYPT", true);
        model.set_choice("authentication", "windows");
        model.set_dsn("Renamed");
        model.set_text("Bogus", "ignored");
        model.set_checked("Bogus", true);
        model.set_choice("Bogus", "ignored");

        let fields = &model.tabs()[0].fields;
        assert_eq!(fields[0].text, "other");
        assert!(fields[2].checked);
        assert_eq!(fields[3].text, "windows");
        assert_eq!(model.dsn(), "Renamed");
        assert!(
            model.tabs()[0]
                .fields
                .iter()
                .all(|field| field.key != "Bogus")
        );

        model.set_checked("Encrypt", false);
        assert!(
            !model.tabs()[0].fields[2].checked,
            "set_checked writes false"
        );
    }

    #[test]
    fn submit_returns_the_edited_values_and_dsn() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);

        let outcome = model.try_submit().expect("complete");
        assert_eq!(
            outcome,
            DialogOutcome::Submit {
                dsn: Some("Sales".to_owned()),
                values: values(&[("Server", "db")]),
            }
        );
        assert!(model.problems().is_empty());

        let mut cleared = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        cleared.set_text("Port", "");
        let outcome = cleared.try_submit().expect("complete");
        let DialogOutcome::Submit {
            values: submitted, ..
        } = outcome
        else {
            panic!("expected Submit");
        };
        assert_eq!(submitted.get("Port").map(String::as_str), Some(""));
        assert_eq!(submitted.get("Timeout"), None, "untouched stays absent");

        let mut prompt = model_with(Mode::ConnectPrompt, None, &[("Server", "db")]);
        assert_eq!(
            prompt.try_submit().expect("complete"),
            DialogOutcome::Submit {
                dsn: None,
                values: values(&[("Server", "db")]),
            }
        );
    }

    #[test]
    fn submit_reports_a_missing_required_field_without_mutation() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[]);

        assert!(model.try_submit().is_none());
        assert_eq!(model.problems().len(), 1);
        assert_eq!(model.problems()[0].key, "Server");
        assert_eq!(model.problems()[0].kind, ProblemKind::MissingRequired);
        assert!(model.tabs()[0].fields[0].text.is_empty());
    }

    #[test]
    fn submit_reports_invalid_values_in_validation_order() {
        let model = model_with(
            Mode::Add,
            Some("Sales"),
            &[
                ("Server", "db"),
                ("Port", "abc"),
                ("Encrypt", "maybe"),
                ("Authentication", "other"),
            ],
        );
        let mut model = model;
        assert!(model.try_submit().is_none());
        let kinds: Vec<_> = model
            .problems()
            .iter()
            .map(|problem| (problem.key.as_str(), problem.kind))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("Port", ProblemKind::InvalidType),
                ("Encrypt", ProblemKind::InvalidType),
                ("Authentication", ProblemKind::NotAChoice),
            ]
        );

        let mut out_of_bounds = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("Port", "70000")],
        );
        assert!(out_of_bounds.try_submit().is_none());
        assert_eq!(out_of_bounds.problems()[0].kind, ProblemKind::OutOfBounds);
    }

    #[test]
    fn validate_accepts_in_range_negative_int() {
        let schema = schema::Schema::parse(NEGATIVE_RANGE_SCHEMA).expect("schema");
        assert!(
            engine::validate_values(&schema, &values(&[("Offset", "-5")])).is_empty(),
            "an in-range negative is valid"
        );

        let mut model = model_for_schema(NEGATIVE_RANGE_SCHEMA, &[("Offset", "-5")]);
        let Some(DialogOutcome::Submit {
            values: submitted, ..
        }) = model.try_submit()
        else {
            panic!("an in-range negative submits");
        };
        assert_eq!(submitted.get("Offset").map(String::as_str), Some("-5"));
        assert!(model.problems().is_empty());
    }

    #[test]
    fn validate_rejects_pasted_non_digit_int_as_invalid_type() {
        let schema = schema::Schema::parse(NEGATIVE_RANGE_SCHEMA).expect("schema");
        let problems = engine::validate_values(&schema, &values(&[("Offset", "12x")]));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].kind, ProblemKind::InvalidType);

        let mut model = model_for_schema(NEGATIVE_RANGE_SCHEMA, &[("Offset", "12x")]);
        // `try_submit` returning `None` is the dialog's only gate to the write
        // path, so the pasted value never reaches `persistable_values` or
        // `write_dsn`.
        assert!(model.try_submit().is_none());
        assert_eq!(model.problems()[0].kind, ProblemKind::InvalidType);
    }

    #[test]
    fn validate_rejects_negative_below_min_as_out_of_bounds() {
        let schema = schema::Schema::parse(NEGATIVE_MIN_SCHEMA).expect("schema");
        let problems = engine::validate_values(&schema, &values(&[("Offset", "-11")]));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].kind, ProblemKind::OutOfBounds);

        let mut model = model_for_schema(NEGATIVE_MIN_SCHEMA, &[("Offset", "-11")]);
        // No outcome means the engine's persistence branch is never reached.
        assert!(model.try_submit().is_none());
        assert_eq!(model.problems()[0].kind, ProblemKind::OutOfBounds);
    }

    #[test]
    fn add_validates_an_editable_name_field() {
        let mut blank = model_with(Mode::Add, None, &[("Server", "db")]);
        assert!(blank.try_submit().is_none());
        assert_eq!(blank.problems()[0].key, "DSN");
        assert_eq!(blank.problems()[0].kind, ProblemKind::MissingRequired);

        let mut invalid = model_with(Mode::Add, None, &[("Server", "db")]);
        invalid.set_dsn("Sales;Prod");
        assert!(invalid.try_submit().is_none());
        assert_eq!(invalid.problems()[0].key, "DSN");
        assert_eq!(invalid.problems()[0].kind, ProblemKind::InvalidType);
    }

    #[test]
    fn cancel_is_always_available() {
        let model = model_with(Mode::Add, Some("Sales"), &[]);
        assert_eq!(model.cancel(), DialogOutcome::Cancel);
    }

    #[test]
    fn scroll_clamps_to_the_content_and_resets_on_tab_change() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[]);

        model.set_scroll_offset(10, 0, 100);
        assert_eq!(model.scroll_offset(), 0, "zero content");

        model.set_scroll_offset(10, 50, 100);
        assert_eq!(model.scroll_offset(), 0, "content shorter than the page");

        model.set_scroll_offset(10, 300, 100);
        assert_eq!(model.scroll_offset(), 10);
        model.set_scroll_offset(500, 300, 100);
        assert_eq!(model.scroll_offset(), 200, "clamped to content - page");

        model.scroll_by(-50, 300, 100);
        assert_eq!(model.scroll_offset(), 150, "negative delta");
        model.scroll_by(500, 300, 100);
        assert_eq!(model.scroll_offset(), 200, "overshoot");

        model.set_scroll_offset(10, 300, -5);
        assert_eq!(model.scroll_offset(), 10, "negative page acts as zero");

        model.scroll_by(10, 300, 100);
        model.select_tab(1);
        assert_eq!(model.active_tab(), 1);
        assert_eq!(model.scroll_offset(), 0, "a tab change resets the scroll");
    }

    #[test]
    fn layout_uses_padding_row_and_content_heights() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[]);
        let (rows, content) = model.layout();

        assert_eq!(rows[0], ("Server".to_owned(), PADDING, ROW_HEIGHT));
        assert_eq!(
            rows[1],
            ("Port".to_owned(), PADDING + ROW_HEIGHT, ROW_HEIGHT)
        );
        assert_eq!(
            rows[2],
            ("Encrypt".to_owned(), PADDING + 2 * ROW_HEIGHT, ROW_HEIGHT)
        );
        assert_eq!(
            rows[3],
            (
                "Authentication".to_owned(),
                PADDING + 3 * ROW_HEIGHT,
                ROW_HEIGHT
            )
        );
        assert_eq!(
            rows[4],
            ("ApiKey".to_owned(), PADDING + 4 * ROW_HEIGHT, ROW_HEIGHT)
        );
        assert_eq!(
            rows[5],
            ("PWD".to_owned(), PADDING + 5 * ROW_HEIGHT, ROW_HEIGHT)
        );
        assert_eq!(content, PADDING + 6 * ROW_HEIGHT + PADDING);

        model.select_tab(1);
        let (rows, content) = model.layout();
        assert_eq!(rows[0], ("Timeout".to_owned(), PADDING, ROW_HEIGHT));
        assert_eq!(
            rows[1],
            ("Note".to_owned(), PADDING + ROW_HEIGHT, ROW_HEIGHT)
        );
        assert_eq!(content, PADDING + ROW_HEIGHT + ROW_HEIGHT + PADDING);
    }

    #[test]
    fn an_enum_value_outside_choices_still_fails_validation() {
        let mut model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("Authentication", "other")],
        );
        assert!(model.try_submit().is_none());
        assert_eq!(model.problems()[0].key, "Authentication");
        assert_eq!(model.problems()[0].kind, ProblemKind::NotAChoice);
    }

    #[test]
    fn a_new_model_is_idle_and_never_calls_a_tester() {
        let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        assert_eq!(model.test_status(), &TestStatus::Idle);
        assert!(tester.observed().is_empty());
    }

    #[test]
    fn the_test_button_is_visible_for_every_dialog_mode_but_remove() {
        for (mode, visible) in [
            (Mode::Add, true),
            (Mode::Configure, true),
            (Mode::ConnectPrompt, true),
            (Mode::Remove, false),
        ] {
            let model = model_with(mode, Some("Sales"), &[]);
            assert_eq!(model.test_visible(), visible, "{mode:?}");
        }
    }

    #[test]
    fn a_valid_click_calls_the_tester_once_and_succeeds() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
        assert_eq!(tester.observed().len(), 1);
        assert_eq!(model.test_status(), &TestStatus::Success);
        assert!(model.problems().is_empty());
    }

    #[test]
    fn invalid_values_store_the_submit_problems_and_never_call_the_tester() {
        let invalid = &[
            ("Port", "abc"),
            ("Encrypt", "maybe"),
            ("Authentication", "other"),
        ];
        let mut tested = model_with(Mode::Add, Some("Sales"), invalid);
        let mut submitted = model_with(Mode::Add, Some("Sales"), invalid);
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        assert_eq!(tested.test_connection(&mut tester), &TestStatus::Invalid);
        assert!(tester.observed().is_empty());

        assert!(submitted.try_submit().is_none());
        assert_eq!(tested.problems(), submitted.problems());
    }

    #[test]
    fn add_validates_the_dsn_name_before_testing() {
        for name in ["  ", "Sales;Prod"] {
            let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
            model.set_dsn(name);
            let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

            assert_eq!(
                model.test_connection(&mut tester),
                &TestStatus::Invalid,
                "{name:?}"
            );
            assert_eq!(model.problems()[0].key, "DSN");
            assert!(tester.observed().is_empty(), "{name:?}");
        }
    }

    #[test]
    fn the_current_values_and_secrets_reach_the_tester_unchanged() {
        let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
        model.set_text("Port", "1433");
        model.set_checked("Encrypt", true);
        model.set_choice("Authentication", "windows");
        model.set_text("ApiKey", "key-1");
        model.set_text("PWD", "hunter2");
        model.set_dsn("Renamed");
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
        let request = &tester.observed()[0];
        assert_eq!(request.mode, Mode::Add);
        assert_eq!(request.driver, "Sample Driver");
        assert_eq!(request.dsn.as_deref(), Some("Renamed"));
        assert_eq!(request.values.get("Port").map(String::as_str), Some("1433"));
        assert_eq!(
            request.values.get("Encrypt").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            request.values.get("Authentication").map(String::as_str),
            Some("windows")
        );
        assert_eq!(
            request.values.get("ApiKey").map(String::as_str),
            Some("key-1")
        );
        assert_eq!(
            request.values.get("PWD").map(String::as_str),
            Some("hunter2")
        );
        assert_eq!(request.secret_keys, vec!["ApiKey", "PWD"]);
    }

    #[test]
    fn a_failed_outcome_stays_inline_and_never_echoes_a_secret() {
        let mut model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("PWD", "hunter2")],
        );
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Failed {
            sql_state: Some("08001".to_owned()),
            message: "mock connection failure".to_owned(),
        }]);

        let status = model.test_connection(&mut tester).clone();
        assert_eq!(
            status,
            TestStatus::Failed {
                sql_state: Some("08001".to_owned()),
                message: "mock connection failure".to_owned(),
            }
        );
        assert_eq!(model.test_status(), &status);
        assert!(model.problems().is_empty());

        let text = model.test_status_text();
        assert!(text.contains("08001"), "{text}");
        assert!(text.contains("mock connection failure"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
    }

    #[test]
    fn every_click_runs_again_and_replaces_the_status() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut tester = ScriptedConnectionTester::new([
            TestOutcome::Success,
            TestOutcome::Failed {
                sql_state: None,
                message: "second try".to_owned(),
            },
        ]);

        assert_eq!(model.test_connection(&mut tester), &TestStatus::Success);
        assert_eq!(
            model.test_connection(&mut tester),
            &TestStatus::Failed {
                sql_state: None,
                message: "second try".to_owned(),
            }
        );
        assert_eq!(tester.observed().len(), 2);
    }

    #[test]
    fn a_spawn_failure_is_an_inline_failure_not_a_panic() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Failed {
            sql_state: None,
            message: "Cannot spawn the sidecar: the system cannot find the file".to_owned(),
        }]);

        let status = model.test_connection(&mut tester).clone();
        assert_eq!(
            status,
            TestStatus::Failed {
                sql_state: None,
                message: "Cannot spawn the sidecar: the system cannot find the file".to_owned(),
            }
        );
        assert!(
            model
                .test_status_text()
                .contains("Cannot spawn the sidecar")
        );
    }

    #[test]
    fn success_text_is_non_empty_and_never_echoes_a_secret() {
        let mut model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("PWD", "hunter2")],
        );
        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);

        model.test_connection(&mut tester);
        let text = model.test_status_text();
        assert!(!text.is_empty());
        assert!(!text.contains("hunter2"), "{text}");
    }

    #[test]
    fn the_win32_dialog_uses_the_tester_injected_at_construction() {
        use std::cell::RefCell;
        use std::rc::Rc;

        struct SharedTester(Rc<RefCell<ScriptedConnectionTester>>);

        impl ConnectionTester for SharedTester {
            fn test(&mut self, request: &TestRequest) -> TestOutcome {
                self.0.borrow_mut().test(request)
            }
        }

        let scripted = Rc::new(RefCell::new(ScriptedConnectionTester::new([
            TestOutcome::Success,
        ])));
        let mut dialog = Win32Dialog::new(
            0,
            Box::new(SharedTester(scripted.clone())),
            Box::new(ScriptedEnumerator::new([EnumerateOutcome::Unsupported])),
        );
        let mut model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("PWD", "hunter2")],
        );

        assert_eq!(dialog.test_model(&mut model), TestStatus::Success);
        let observed = scripted.borrow();
        assert_eq!(observed.observed().len(), 1);
        assert_eq!(
            observed.observed()[0].values.get("Server"),
            Some(&"db".to_owned())
        );
        assert_eq!(
            observed.observed()[0].values.get("PWD"),
            Some(&"hunter2".to_owned())
        );
    }

    fn field_of(kind: schema::PropertyType, secret: bool) -> DialogField {
        DialogField {
            key: "K".to_owned(),
            label: "L".to_owned(),
            kind,
            required: false,
            disabled: false,
            secret,
            choices: Vec::new(),
            help: None,
            text: String::new(),
            checked: false,
        }
    }

    #[test]
    fn control_kinds_follow_the_mapping_table() {
        use schema::PropertyType;

        assert_eq!(
            control_kind(&field_of(PropertyType::String, false)),
            ControlKind::Text
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Path, false)),
            ControlKind::Text
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Int, false)),
            ControlKind::Number
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Bool, false)),
            ControlKind::Checkbox
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Password, false)),
            ControlKind::Password,
            "a password type is always masked"
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Enum, false)),
            ControlKind::Dropdown
        );
    }

    #[test]
    fn secret_enum_never_reaches_control_kind() {
        let typed = schema::Schema::parse(
            r#"{
              "version": 1,
              "groups": [{
                "name": "G",
                "properties": [
                  {"key": "Auth", "label": "Auth", "type": "enum",
                   "choices": ["sql", "windows"]}
                ]
              }]
            }"#,
        )
        .expect("a non-secret enum is schema-valid");
        let mut typed_plan = plan(Mode::Add, Some("Sales"));
        typed_plan.schema = typed;
        let model = DialogModel::new(&typed_plan);
        let tabs = model.tabs();
        assert_eq!(control_kind(&tabs[0].fields[0]), ControlKind::Dropdown);
    }

    #[test]
    fn int_edit_style_allows_a_leading_minus() {
        use schema::PropertyType;

        // `ES_NUMBER` from winuser.h; the selector must not emit it because it
        // blocks a typed leading minus.
        const ES_NUMBER: u32 = 0x2000;

        assert_eq!(
            control_kind(&field_of(PropertyType::Int, false)),
            ControlKind::Number
        );
        let number = control_style(control_kind(&field_of(PropertyType::Int, false)));
        assert_eq!(number, WS_BORDER | ES_AUTOHSCROLL);
        assert_eq!(number & ES_NUMBER, 0, "a typed leading minus is allowed");

        let text = control_style(ControlKind::Text);
        assert_eq!(text, WS_BORDER | ES_AUTOHSCROLL);
        assert_eq!(text & ES_NUMBER, 0);
        assert_eq!(text & ES_PASSWORD, 0);

        let password = control_style(ControlKind::Password);
        assert_ne!(password & ES_PASSWORD, 0, "a secret stays masked");
        assert_eq!(password & ES_NUMBER, 0);
    }

    #[test]
    fn secret_masks_text_but_never_overrides_bool_enum_or_int() {
        use schema::PropertyType;

        assert_eq!(
            control_kind(&field_of(PropertyType::String, true)),
            ControlKind::Password
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Path, true)),
            ControlKind::Password
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Bool, true)),
            ControlKind::Checkbox
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Int, true)),
            ControlKind::Number
        );
        assert_eq!(
            control_kind(&field_of(PropertyType::Enum, true)),
            ControlKind::Dropdown,
            "the enum branch precedes secret"
        );
    }

    #[test]
    fn pwd_is_masked_only_when_declared() {
        let typed: schema::Schema = schema::Schema::parse(
            r#"{
              "version": 1,
              "groups": [{
                "name": "G",
                "properties": [
                  {"key": "PWD", "label": "PWD", "type": "string"},
                  {"key": "Token", "label": "Token", "type": "string", "secret": true}
                ]
              }]
            }"#,
        )
        .expect("typed schema");
        let mut typed_plan = plan(Mode::Add, Some("Sales"));
        typed_plan.schema = typed;
        let typed_model = DialogModel::new(&typed_plan);
        let fields = &typed_model.tabs()[0].fields;
        assert!(fields[0].secret);
        assert_eq!(control_kind(&fields[0]), ControlKind::Password);
        assert_eq!(control_kind(&fields[1]), ControlKind::Password);

        let undeclared: schema::Schema = schema::Schema::parse(
            r#"{"version":1,"groups":[{"name":"G","properties":[
              {"key":"Server","label":"Server","type":"string"}]}]}"#,
        )
        .expect("schema");
        let mut undeclared_plan = plan(Mode::Add, Some("Sales"));
        undeclared_plan.schema = undeclared;
        let undeclared_model = DialogModel::new(&undeclared_plan);
        assert!(
            undeclared_model
                .tabs()
                .iter()
                .flat_map(|tab| &tab.fields)
                .all(|field| !field.key.eq_ignore_ascii_case("PWD")),
            "an undeclared PWD produces no control"
        );
    }

    #[test]
    fn every_declared_property_maps_to_a_control_kind() {
        let model = model_with(Mode::Add, Some("Sales"), &[]);
        let kinds: Vec<ControlKind> = model
            .tabs()
            .iter()
            .flat_map(|tab| &tab.fields)
            .map(control_kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                ControlKind::Text,
                ControlKind::Number,
                ControlKind::Checkbox,
                ControlKind::Dropdown,
                ControlKind::Password,
                ControlKind::Password,
                ControlKind::Number,
                ControlKind::Text,
            ]
        );
    }

    #[test]
    fn prefill_shows_text_checked_and_choice_values() {
        let model = model_with(
            Mode::Add,
            Some("Sales"),
            &[
                ("Server", "db"),
                ("Port", "1234"),
                ("Encrypt", "false"),
                ("Authentication", "windows"),
            ],
        );
        let fields = &model.tabs()[0].fields;
        assert_eq!(fields[0].text, "db");
        assert_eq!(fields[1].text, "1234");
        assert!(!fields[2].checked);
        assert_eq!(fields[3].text, "windows");
        assert_eq!(
            fields[3].choices,
            vec!["sql".to_owned(), "windows".to_owned()]
        );

        let unparseable = model_with(Mode::Add, Some("Sales"), &[("Encrypt", "maybe")]);
        assert!(
            !unparseable.tabs()[0].fields[2].checked,
            "an unparseable bool is unchecked"
        );
    }

    #[test]
    fn an_empty_property_schema_renders_no_fields() {
        let empty = schema::Schema::parse(r#"{"version":1,"groups":[]}"#).expect("schema");
        let mut empty_plan = plan(Mode::Add, Some("Sales"));
        empty_plan.schema = empty;
        assert!(DialogModel::new(&empty_plan).tabs().is_empty());

        let group =
            schema::Schema::parse(r#"{"version":1,"groups":[{"name":"G","properties":[]}]}"#)
                .expect("schema");
        let mut group_plan = plan(Mode::Add, Some("Sales"));
        group_plan.schema = group;
        let tabs = DialogModel::new(&group_plan).tabs();
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].fields.is_empty());
    }

    #[test]
    fn shipped_schema_declares_every_representative_type() {
        const SHIPPED: &str = include_str!("../../../config/setup-schema.json");
        let shipped = schema::Schema::parse(SHIPPED).expect("the shipped setup schema parses");
        let properties: Vec<&schema::Property> = shipped
            .groups
            .iter()
            .flat_map(|group| &group.properties)
            .collect();

        assert!(
            properties.iter().any(|property| matches!(
                property.kind,
                schema::PropertyType::String | schema::PropertyType::Path
            )),
            "a text property"
        );
        assert!(
            properties.iter().any(|property| property.is_secret()),
            "a masked secret property"
        );
        assert!(
            properties
                .iter()
                .any(|property| property.kind == schema::PropertyType::Int),
            "an int property"
        );
        assert!(
            properties.iter().all(|property| !property.required),
            "every shipped property is optional"
        );
        assert!(
            properties
                .iter()
                .all(|property| !property.key.eq_ignore_ascii_case("Description")),
            "the shipped schema declares no Description property"
        );
        assert!(
            properties
                .iter()
                .all(|property| !property.key.eq_ignore_ascii_case("Encrypt")),
            "the shipped schema declares no Encrypt property"
        );
        assert!(
            properties
                .iter()
                .any(|property| property.key == "UID" && property.label == "User"),
            "the shipped schema keys the basic credential as UID"
        );

        let mut shipped_plan = plan(Mode::Add, Some("Sales"));
        shipped_plan.schema = shipped;
        let mut shipped_model = DialogModel::new(&shipped_plan);
        shipped_model.set_choice("AuthType", "User/Password");
        let kinds: Vec<ControlKind> = shipped_model
            .tabs()
            .iter()
            .flat_map(|tab| &tab.fields)
            .map(control_kind)
            .collect();
        for expected in [
            ControlKind::Text,
            ControlKind::Password,
            ControlKind::Number,
        ] {
            assert!(
                kinds.contains(&expected),
                "{expected:?} from the shipped schema"
            );
        }
    }

    #[test]
    fn dialog_render_sends_no_enumerate() {
        let model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: false,
        }]);

        assert_eq!(model.enumeration_status(), &EnumerationStatus::Idle);
        assert!(enumerator.observed().is_empty());
        assert!(model.enumeration_available(EnumerateScope::Databases));
        assert!(model.enumeration_available(EnumerateScope::Schemas));
        assert_eq!(model.enumeration_status_text(), "");

        let mut plan = plan(Mode::Add, Some("Sales"));
        plan.values = values(&[("Server", "db")]);
        let calls = super::win32::render_probe(&plan);
        assert_eq!(calls, 0, "render sends no enumerate probe");
    }

    #[test]
    fn enumeration_status_text_is_silent_for_idle_and_complete_lists() {
        let idle = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        assert_eq!(idle.enumeration_status_text(), "");

        let mut complete = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: false,
        }]);
        complete.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(complete.enumeration_status_text(), "");

        let mut truncated = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: true,
        }]);
        truncated.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            truncated.enumeration_status_text(),
            "Databases: more exist."
        );

        let mut unsupported = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Unsupported]);
        unsupported.enumerate(EnumerateScope::Schemas, &mut enumerator);
        assert_eq!(
            unsupported.enumeration_status_text(),
            "Schemas list is not available."
        );

        let mut failed_state = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
            sql_state: Some("IM002".to_owned()),
            message: "missing configuration".to_owned(),
        }]);
        failed_state.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            failed_state.enumeration_status_text(),
            "Databases list failed (IM002): missing configuration"
        );

        let mut failed_plain = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
            sql_state: None,
            message: "missing configuration".to_owned(),
        }]);
        failed_plain.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            failed_plain.enumeration_status_text(),
            "Databases list failed: missing configuration"
        );

        let mut redacted = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("PWD", "hunter2")],
        );
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
            sql_state: None,
            message: "the value hunter2 was rejected".to_owned(),
        }]);
        redacted.enumerate(EnumerateScope::Databases, &mut enumerator);
        let text = redacted.enumeration_status_text();
        assert_eq!(text, "Databases list failed: the value *** was rejected");
        assert!(!text.contains("hunter2"), "{text}");
    }

    #[test]
    fn list_action_passes_current_values_and_scope() {
        let mut model = model_with(Mode::Add, None, &[("Server", "db")]);
        model.set_text("Port", "1433");
        model.set_text("PWD", "hunter2");
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: false,
        }]);

        model.enumerate(EnumerateScope::Databases, &mut enumerator);

        assert_eq!(enumerator.observed().len(), 1);
        let request = &enumerator.observed()[0];
        assert_eq!(request.driver, "Sample Driver");
        assert_eq!(request.scope, EnumerateScope::Databases);
        assert_eq!(request.values.get("Server").map(String::as_str), Some("db"));
        assert_eq!(request.values.get("Port").map(String::as_str), Some("1433"));
        assert_eq!(
            request.values.get("PWD").map(String::as_str),
            Some("hunter2")
        );
        assert_eq!(request.secret_keys, vec!["ApiKey", "PWD"]);
    }

    #[test]
    fn enumerated_names_populate_without_touching_validation() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        model.set_text("Port", "abc");
        assert!(model.try_submit().is_none());
        let problems = model.problems().to_vec();
        let fields_before: Vec<String> = model.tabs()[0]
            .fields
            .iter()
            .map(|field| field.text.clone())
            .collect();
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
            truncated: false,
        }]);

        let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);

        assert_eq!(
            status,
            EnumerationStatus::Listed {
                scope: EnumerateScope::Databases,
                names: vec!["Sales".to_owned(), "Warehouse".to_owned()],
                truncated: false,
            }
        );
        assert_eq!(model.enumeration_status(), &status);
        assert_eq!(model.problems(), problems.as_slice());
        let fields_after: Vec<String> = model.tabs()[0]
            .fields
            .iter()
            .map(|field| field.text.clone())
            .collect();
        assert_eq!(fields_before, fields_after);
        assert_eq!(enumerator.observed().len(), 1);
    }

    #[test]
    fn unsupported_disables_the_list_control() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([
            EnumerateOutcome::Unsupported,
            EnumerateOutcome::Enumerated {
                names: vec!["Sales".to_owned()],
                truncated: false,
            },
        ]);

        let first = model.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            first,
            EnumerationStatus::Unsupported {
                scope: EnumerateScope::Databases,
            }
        );
        assert!(!model.enumeration_available(EnumerateScope::Databases));
        assert!(
            model.enumeration_available(EnumerateScope::Schemas),
            "the other scope stays available"
        );

        let second = model.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            second,
            EnumerationStatus::Unsupported {
                scope: EnumerateScope::Databases,
            }
        );
        assert_eq!(enumerator.observed().len(), 1, "one probe only");
    }

    #[test]
    fn failed_enumeration_is_inline_and_keeps_values() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
            sql_state: Some("IM002".to_owned()),
            message: "missing configuration".to_owned(),
        }]);

        let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            status,
            EnumerationStatus::Failed {
                scope: EnumerateScope::Databases,
                sql_state: Some("IM002".to_owned()),
                message: "missing configuration".to_owned(),
            }
        );
        assert!(
            model.enumeration_available(EnumerateScope::Databases),
            "a failed list stays available to retry"
        );
        assert!(model.problems().is_empty());
        let text = model.enumeration_status_text();
        assert!(text.contains("IM002"), "{text}");

        let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
            panic!("expected Submit");
        };
        assert_eq!(values.get("Server").map(String::as_str), Some("db"));
    }

    #[test]
    fn truncated_list_notes_more_exist() {
        let mut model = model_with(Mode::Add, Some("Sales"), &[("Server", "db")]);
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: true,
        }]);

        let status = model.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert_eq!(
            status,
            EnumerationStatus::Listed {
                scope: EnumerateScope::Databases,
                names: vec!["Sales".to_owned()],
                truncated: true,
            }
        );
        let text = model.enumeration_status_text();
        assert!(text.contains("more exist"), "{text}");
    }

    #[test]
    fn status_text_never_contains_a_value_or_secret() {
        let mut model = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "prod-server"), ("PWD", "hunter2")],
        );
        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Failed {
            sql_state: None,
            message: "the value hunter2 was rejected".to_owned(),
        }]);

        model.enumerate(EnumerateScope::Databases, &mut enumerator);
        let text = model.enumeration_status_text();
        assert!(!text.contains("hunter2"), "{text}");
        assert!(!text.contains("prod-server"), "{text}");
    }

    #[test]
    fn save_after_enumeration_is_unchanged() {
        let mut before = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("Port", "1433")],
        );
        let mut after = model_with(
            Mode::Add,
            Some("Sales"),
            &[("Server", "db"), ("Port", "1433")],
        );
        let Some(DialogOutcome::Submit {
            dsn: dsn_before,
            values: values_before,
        }) = before.try_submit()
        else {
            panic!("expected Submit");
        };

        let mut enumerator = ScriptedEnumerator::new([EnumerateOutcome::Enumerated {
            names: vec!["Sales".to_owned()],
            truncated: false,
        }]);
        after.enumerate(EnumerateScope::Databases, &mut enumerator);
        assert!(after.enumeration_available(EnumerateScope::Databases));

        let Some(DialogOutcome::Submit {
            dsn: dsn_after,
            values: values_after,
        }) = after.try_submit()
        else {
            panic!("expected Submit");
        };
        assert_eq!(dsn_before, dsn_after);
        assert_eq!(values_before, values_after);
    }

    pub(super) const AUTH_SCHEMA: &str = r#"{
      "version": 1,
      "groups": [{
        "name": "Connection",
        "properties": [
          {"key": "Server", "label": "Server", "type": "string", "required": true},
          {"key": "Port", "label": "Port", "type": "int", "default": 1433},
          {"key": "AuthType", "label": "Authentication", "type": "enum", "choices": ["Anonymous", "User/Password", "Kerberos", "Access Token", "OAuth2"], "default": "Anonymous", "ui": "auth"},
          {"key": "UID", "label": "User", "type": "string"},
          {"key": "PWD", "label": "Password", "type": "password"},
          {"key": "Trusted_Connection", "label": "Integrated security", "type": "bool"},
          {"key": "AccessToken", "label": "Access token", "type": "string", "secret": true}
        ]
      }]
    }"#;

    #[test]
    fn auth_type_dropdown_follows_port_and_defaults_to_anonymous() {
        let model = model_for_schema(AUTH_SCHEMA, &[]);
        let fields = &model.tabs()[0].fields;
        let keys: Vec<&str> = fields.iter().map(|field| field.key.as_str()).collect();
        assert_eq!(keys, vec!["Server", "Port", "AuthType"]);
        assert_eq!(fields[2].kind, schema::PropertyType::Enum);
        assert_eq!(control_kind(&fields[2]), ControlKind::Dropdown);
        assert_eq!(fields[2].text, "Anonymous");
        assert_eq!(
            fields[2].choices,
            vec![
                "Anonymous",
                "User/Password",
                "Kerberos",
                "Access Token",
                "OAuth2",
            ]
        );
        assert_eq!(fields[2].label, "Authentication:");
        assert_eq!(model.auth_type(), "Anonymous");
        let (rows, _) = model.layout();
        assert_eq!(
            rows.iter()
                .map(|(key, _, _)| key.as_str())
                .collect::<Vec<_>>(),
            vec!["Server", "Port", "AuthType"]
        );
    }

    #[test]
    fn auth_type_drives_visible_credential_fields() {
        let cases: &[(&str, &[&str])] = &[
            ("Anonymous", &[]),
            ("User/Password", &["UID", "PWD"]),
            ("Kerberos", &["Trusted_Connection"]),
            ("Access Token", &["AccessToken"]),
            ("OAuth2", &[]),
        ];
        for (auth, expected) in cases {
            let mut model = model_for_schema(AUTH_SCHEMA, &[]);
            model.set_choice("AuthType", auth);
            let keys: Vec<String> = model.tabs()[0]
                .fields
                .iter()
                .map(|field| field.key.clone())
                .collect();
            let mut expected_keys = vec![
                "Server".to_owned(),
                "Port".to_owned(),
                "AuthType".to_owned(),
            ];
            expected_keys.extend(expected.iter().map(|key| (*key).to_owned()));
            assert_eq!(keys, expected_keys, "{auth}");
            let (rows, _) = model.layout();
            assert_eq!(
                rows.iter()
                    .map(|(key, _, _)| key.clone())
                    .collect::<Vec<_>>(),
                expected_keys,
                "{auth}"
            );
        }
    }

    #[test]
    fn auth_type_is_ui_only_and_hidden_credentials_are_not_submitted() {
        let mut model = model_for_schema(
            AUTH_SCHEMA,
            &[
                ("Server", "db"),
                ("AuthType", "User/Password"),
                ("UID", "alice"),
                ("PWD", "secret"),
            ],
        );
        assert_eq!(model.auth_type(), "User/Password");
        model.set_text("AccessToken", "hidden-token");
        let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
            panic!("expected Submit");
        };
        assert_eq!(values.get("Server").map(String::as_str), Some("db"));
        assert_eq!(values.get("UID").map(String::as_str), Some("alice"));
        assert_eq!(values.get("PWD").map(String::as_str), Some("secret"));
        assert!(!values.contains_key("AuthType"));
        assert!(!values.contains_key("AccessToken"));

        let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);
        model.test_connection(&mut tester);
        let request = &tester.observed()[0];
        assert!(!request.values.contains_key("AuthType"));
        assert!(!request.values.contains_key("AccessToken"));
    }

    #[test]
    fn auth_type_inferred_from_existing_credentials() {
        let cases: &[(&[(&str, &str)], &str)] = &[
            (&[("Trusted_Connection", "yes")], "Kerberos"),
            (&[("OAuth2Proxy", "http://proxy")], "OAuth2"),
            (&[("AccessToken", "tok")], "Access Token"),
            (&[("UID", "u"), ("PWD", "p")], "User/Password"),
            (&[("UID", "u")], "User/Password"),
            (&[], "Anonymous"),
        ];
        for (pairs, expected) in cases {
            let model = model_for_schema(AUTH_SCHEMA, pairs);
            assert_eq!(model.auth_type(), *expected, "{pairs:?}");
        }
    }

    #[test]
    fn auth_type_validation_requires_the_selected_credentials() {
        let mut model = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
        model.set_choice("AuthType", "User/Password");
        assert!(model.try_submit().is_none());
        assert!(
            model
                .problems()
                .iter()
                .any(|problem| problem.message.contains("User is required"))
        );
        assert!(
            model
                .problems()
                .iter()
                .any(|problem| problem.message.contains("Password is required"))
        );
        model.set_text("UID", "alice");
        model.set_text("PWD", "secret");
        assert!(model.try_submit().is_some());

        let mut token = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
        token.set_choice("AuthType", "Access Token");
        assert!(token.try_submit().is_none());
        assert!(
            token
                .problems()
                .iter()
                .any(|problem| problem.message.contains("Access token is required"))
        );
        token.set_text("AccessToken", "tok");
        assert!(token.try_submit().is_some());

        let mut oauth2 = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
        oauth2.set_choice("AuthType", "OAuth2");
        assert!(
            oauth2.try_submit().is_some(),
            "OAuth2 uses sidecar configuration and needs no extra inputs"
        );

        let mut kerberos = model_for_schema(AUTH_SCHEMA, &[("Server", "db")]);
        kerberos.set_choice("AuthType", "Kerberos");
        assert!(
            kerberos.try_submit().is_some(),
            "Kerberos enables integrated security"
        );
        kerberos.set_checked("Trusted_Connection", false);
        assert!(kerberos.try_submit().is_none());
        assert!(kerberos.problems().iter().any(|problem| {
            problem
                .message
                .contains("Integrated security must be enabled")
        }));
    }

    #[test]
    fn auth_type_switch_keeps_hidden_values_out_of_submit() {
        let mut model = model_for_schema(
            AUTH_SCHEMA,
            &[("Server", "db"), ("UID", "alice"), ("PWD", "secret")],
        );
        assert_eq!(model.auth_type(), "User/Password");
        model.set_choice("AuthType", "Anonymous");
        let Some(DialogOutcome::Submit { values, .. }) = model.try_submit() else {
            panic!("expected Submit");
        };
        assert!(!values.contains_key("UID"));
        assert!(!values.contains_key("PWD"));
        assert!(!values.contains_key("AuthType"));
    }

    #[test]
    fn required_only_keeps_auth_selector_and_visible_credentials_enabled() {
        let mut required_plan = plan(Mode::Add, Some("Sales"));
        required_plan.schema = schema::Schema::parse(AUTH_SCHEMA).expect("schema");
        required_plan.required_only = true;
        let mut model = DialogModel::new(&required_plan);
        model.set_choice("AuthType", "User/Password");
        let fields = &model.tabs()[0].fields;
        let auth = fields
            .iter()
            .find(|field| field.key == "AuthType")
            .expect("auth field");
        assert!(!auth.disabled);
        let uid = fields
            .iter()
            .find(|field| field.key == "UID")
            .expect("UID field");
        assert!(!uid.disabled);
        assert!(uid.required);
        let port = fields
            .iter()
            .find(|field| field.key == "Port")
            .expect("Port field");
        assert!(port.disabled);
    }
}
