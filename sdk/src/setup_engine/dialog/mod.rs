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

#[cfg(test)]
mod tests;

mod win32;

pub use win32::Win32Dialog;
