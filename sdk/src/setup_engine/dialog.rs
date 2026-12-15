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
    self, DialogOutcome, DialogPlan, Mode, ModePolicy, NameField, PWD_KEY, ProblemKind,
    PropertyProblem, SetupDialog, TerminalAction,
};
use crate::setup_engine::enumerate::{EnumerateOutcome, EnumerateScope};
use crate::setup_engine::{dsn, schema};

const PADDING: i32 = 8;
const ROW_HEIGHT: i32 = 28;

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
    secret_keys: Vec<String>,
    problems: Vec<PropertyProblem>,
    test_status: TestStatus,
    enumeration_status: EnumerationStatus,
    unsupported_scopes: Vec<EnumerateScope>,
    active_tab: usize,
    scroll: i32,
    required_only: bool,
}

impl DialogModel {
    /// Freeze the plan into an editable model.
    pub fn new(plan: &DialogPlan) -> Self {
        let mut values = BTreeMap::new();
        for property in plan
            .schema
            .groups
            .iter()
            .flat_map(|group| &group.properties)
        {
            if let Some(value) = lookup(&plan.values, &property.key) {
                values.insert(property.key.clone(), value.to_owned());
            }
        }
        Self {
            mode: plan.mode,
            policy: plan.policy,
            schema: plan.schema.clone(),
            driver: plan.driver.clone(),
            dsn: plan.dsn.clone().unwrap_or_default(),
            values,
            secret_keys: plan.secret_keys.clone(),
            problems: Vec::new(),
            test_status: TestStatus::Idle,
            enumeration_status: EnumerationStatus::Idle,
            unsupported_scopes: Vec::new(),
            active_tab: 0,
            scroll: 0,
            required_only: plan.required_only,
        }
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
                    .map(|property| self.field(property))
                    .collect(),
            })
            .collect()
    }

    fn field(&self, property: &schema::Property) -> DialogField {
        let value = lookup(&self.values, &property.key);
        let (text, checked) = match property.kind {
            schema::PropertyType::Bool => (String::new(), value.map(parse_bool).unwrap_or(false)),
            _ => (value.unwrap_or("").to_owned(), false),
        };
        DialogField {
            key: property.key.clone(),
            label: if property.required {
                format!("{} *", property.label)
            } else {
                property.label.clone()
            },
            kind: property.kind,
            required: property.required,
            disabled: self.required_only && !property.required,
            secret: property.is_secret() || property.key.eq_ignore_ascii_case(PWD_KEY),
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
        if let Some(declared) = self.declared_key(key) {
            self.values.insert(declared, text.to_owned());
        }
    }

    /// Store `"true"`/`"false"` for a declared key; an undeclared key is a no-op.
    pub fn set_checked(&mut self, key: &str, checked: bool) {
        if let Some(declared) = self.declared_key(key) {
            self.values
                .insert(declared, if checked { "true" } else { "false" }.to_owned());
        }
    }

    /// Store a choice verbatim for a declared key; an undeclared key is a no-op.
    pub fn set_choice(&mut self, key: &str, choice: &str) {
        if let Some(declared) = self.declared_key(key) {
            self.values.insert(declared, choice.to_owned());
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
            values: self.values.clone(),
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
    pub fn enumeration_status_text(&self) -> String {
        let text = match &self.enumeration_status {
            EnumerationStatus::Idle => "No list requested.".to_owned(),
            EnumerationStatus::Listed {
                scope,
                names,
                truncated,
            } => {
                let note = if *truncated { "; more exist" } else { "" };
                format!("{}: {} listed{note}.", scope_label(*scope), names.len())
            }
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
            values: self.values.clone(),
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
            values: self.values.clone(),
        })
    }

    /// The DSN-name rule for an editable name, then the schema validation.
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
        problems.extend(engine::validate_values(&self.schema, &self.values));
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

fn parse_bool(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true")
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
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontIndirectW, DEFAULT_GUI_FONT, DeleteObject, GetStockObject, HFONT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{INITCOMMONCONTROLSEX, InitCommonControlsEx};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetMessageW, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW,
        IsWindow, MSG, MessageBoxW, MoveWindow, NONCLIENTMETRICSW, RegisterClassW,
        SPI_GETNONCLIENTMETRICS, SendMessageW, SetWindowLongPtrW, SetWindowTextW, ShowWindow,
        SystemParametersInfoW, TranslateMessage, WM_SETFONT, WNDCLASSW,
    };

    use super::{
        ConnectionTester, ControlKind, DialogModel, DialogOutcome, DialogPlan, ES_AUTOHSCROLL,
        EnumerateScope, EnumerationStatus, Enumerator, ROW_HEIGHT, TestStatus, WS_BORDER,
        control_kind, control_style, scope_label,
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
    const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

    const WM_SETFONT_REDRAW: usize = 1;

    const ES_READONLY: u32 = 0x0800;
    const BS_AUTOCHECKBOX: u32 = 0x0000_0003;
    const BS_PUSHBUTTON: u32 = 0x0000_0000;
    const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
    const CBS_DROPDOWNLIST: u32 = 0x0003;
    const CBS_HASSTRINGS: u32 = 0x0200;

    const WM_DESTROY: u32 = 0x0002;
    const WM_SIZE: u32 = 0x0005;
    const WM_CLOSE: u32 = 0x0010;
    const WM_COMMAND: u32 = 0x0111;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_VSCROLL: u32 = 0x0115;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_NOTIFY: u32 = 0x004E;

    const BN_CLICKED: u32 = 0;
    const EN_CHANGE: u32 = 0x0300;

    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;
    const CB_ADDSTRING: u32 = 0x0143;
    const CB_GETCURSEL: u32 = 0x0147;
    const CB_SETCURSEL: u32 = 0x014E;

    const TCM_FIRST: u32 = 0x1300;
    const TCM_INSERTITEMW: u32 = TCM_FIRST + 62;
    const TCM_GETCURSEL: u32 = TCM_FIRST + 11;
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
    const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
    const LB_RESETCONTENT: u32 = 0x0184;
    const LB_ADDSTRING: u32 = 0x0180;

    const VK_ESCAPE: usize = 0x1B;
    const VK_RETURN: usize = 0x0D;
    const VK_PRIOR: usize = 0x21;
    const VK_NEXT: usize = 0x22;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const GWLP_USERDATA: i32 = -21;
    const COLOR_WINDOW: u32 = 5;
    const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

    const MB_OK: u32 = 0;
    const MB_ICONWARNING: u32 = 0x0030;

    const TERMINAL_ID: i32 = 1;
    const CANCEL_ID: i32 = 2;
    const NAME_ID: i32 = 3;
    const TEST_ID: i32 = 4;
    const STATUS_ID: i32 = 5;
    const ENUM_LIST_ID_BASE: i32 = 20;
    const ENUM_BUTTON_ID_BASE: i32 = 22;
    const ENUM_STATUS_ID: i32 = 24;
    const FIELD_ID_BASE: i32 = 100;

    const WINDOW_WIDTH: i32 = 700;
    const WINDOW_HEIGHT: i32 = 560;
    const MARGIN: i32 = 8;
    const TAB_HEIGHT: i32 = 38;
    const NAME_HEIGHT: i32 = 34;
    const BUTTON_HEIGHT: i32 = 26;
    const LABEL_WIDTH: i32 = 170;
    const INPUT_WIDTH: i32 = 400;
    const SCROLL_WIDTH: i32 = 16;
    const ENUM_LABEL_WIDTH: i32 = 90;
    const ENUM_BUTTON_WIDTH: i32 = 90;
    const ENUM_ROW_HEIGHT: i32 = 24;
    const ENUM_BAND_HEIGHT: i32 = 2 * ENUM_ROW_HEIGHT + 20;
    const ENUMERATE_SCOPES: [EnumerateScope; 2] =
        [EnumerateScope::Databases, EnumerateScope::Schemas];
    // Off-page field controls stay WS_VISIBLE (dialog tab navigation skips
    // hidden windows) but are parked outside the client area.
    const OFFSCREEN_Y: i32 = -10_000;

    struct Control {
        id: i32,
        key: String,
        kind: ControlKind,
        choices: Vec<String>,
        disabled: bool,
        label: HWND,
        input: HWND,
    }

    /// One scope's display list, its label, and its `List…` button.
    struct EnumerationControl {
        scope: EnumerateScope,
        id: i32,
        label: HWND,
        list: HWND,
        button: HWND,
    }

    struct DialogState<'a> {
        model: DialogModel,
        tester: &'a mut dyn ConnectionTester,
        enumerator: &'a mut dyn Enumerator,
        outcome: Option<DialogOutcome>,
        done: bool,
        tab: HWND,
        scroll: HWND,
        name_label: HWND,
        name_edit: HWND,
        terminal: HWND,
        cancel: HWND,
        test: HWND,
        status: HWND,
        enum_status: HWND,
        enum_controls: Vec<EnumerationControl>,
        controls: Vec<Control>,
        field_top: i32,
        field_page: i32,
        input_width: i32,
        font: HFONT,
        font_is_stock: bool,
    }

    impl<'a> DialogState<'a> {
        /// Run the model's Test against the injected tester; the dialog never
        /// chooses a tester of its own.
        fn test_connection(&mut self) -> &TestStatus {
            self.model.test_connection(self.tester)
        }

        /// Run the model's List for `scope` against the injected enumerator.
        fn enumerate(&mut self, scope: EnumerateScope) {
            let _ = self.model.enumerate(scope, self.enumerator);
        }
    }

    pub fn run(
        owner: isize,
        plan: &DialogPlan,
        tester: &mut dyn ConnectionTester,
        enumerator: &mut dyn Enumerator,
    ) -> DialogOutcome {
        register_windows();
        let mut state = Box::new(DialogState {
            model: DialogModel::new(plan),
            tester,
            enumerator,
            outcome: None,
            done: false,
            tab: ptr::null_mut(),
            scroll: ptr::null_mut(),
            name_label: ptr::null_mut(),
            name_edit: ptr::null_mut(),
            terminal: ptr::null_mut(),
            cancel: ptr::null_mut(),
            test: ptr::null_mut(),
            status: ptr::null_mut(),
            enum_status: ptr::null_mut(),
            enum_controls: Vec::new(),
            controls: Vec::new(),
            field_top: MARGIN,
            field_page: 0,
            input_width: INPUT_WIDTH,
            font: ptr::null_mut(),
            font_is_stock: false,
        });

        let title = format!("flex-odbc setup: {}", state.model.terminal_label());
        let class_name = class_name();
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        // SAFETY: the class and title are NUL-terminated buffers alive for the
        // call; `owner` is the installer-supplied window handle and no Rust
        // reference is passed as the creation parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_DLGMODALFRAME,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                WINDOW_WIDTH,
                WINDOW_HEIGHT,
                owner as HWND,
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return state.model.cancel();
        }

        // SAFETY: `hwnd` is a live window from `CreateWindowExW`; `state` owns
        // the model and outlives the message loop, and init/show run on this
        // window's thread.
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                &mut *state as *mut DialogState<'_> as isize,
            );
            init_ui(hwnd, &mut state);
            ShowWindow(hwnd, SW_SHOW);
            focus_initial(&state);
            reveal_focus(&mut state);
        }

        // SAFETY: `MSG` is plain-old data and all-zero is a valid bit pattern.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        loop {
            if state.done {
                break;
            }
            // SAFETY: `message` is a valid out-parameter; a null window filter
            // retrieves this thread's messages.
            let result = unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) };
            if result <= 0 {
                break;
            }

            // Key and wheel messages go to the focused or hovered child, so
            // handle them here before dispatch to make them work from a field.
            if message.message == WM_KEYDOWN {
                match message.wParam {
                    VK_ESCAPE => {
                        let outcome = state.model.cancel();
                        // SAFETY: `hwnd` is live and `state` outlives the loop.
                        unsafe { finish(hwnd, &mut state, outcome) };
                        continue;
                    }
                    VK_PRIOR => {
                        let page = state.field_page;
                        // SAFETY: `hwnd` is live and `state` outlives the loop.
                        unsafe { scroll_by(hwnd, &mut state, -page) };
                        continue;
                    }
                    VK_NEXT => {
                        let page = state.field_page;
                        // SAFETY: `hwnd` is live and `state` outlives the loop.
                        unsafe { scroll_by(hwnd, &mut state, page) };
                        continue;
                    }
                    _ => {}
                }
            }
            if message.message == WM_MOUSEWHEEL {
                let delta = (((message.wParam >> 16) & 0xffff) as i16) as i32;
                let step = -(delta / 120) * ROW_HEIGHT * 3;
                // SAFETY: `hwnd` is live and `state` outlives the loop.
                unsafe { scroll_by(hwnd, &mut state, step) };
                continue;
            }

            // SAFETY: `message` was filled by `GetMessageW` and `hwnd` is live;
            // the dialog keyboard handling moves focus among the WS_TABSTOP
            // controls and consumes the key it processes.
            if unsafe { IsDialogMessageW(hwnd, &message) } != 0 {
                // SAFETY: `state` owns live controls; the focused control was
                // just changed.
                unsafe { reveal_focus(&mut state) };
                continue;
            }

            // Enter activates the terminal action when the dialog keyboard
            // handling did not take it, so a focused button or an open dropdown
            // is never submitted twice.
            if message.message == WM_KEYDOWN && message.wParam == VK_RETURN {
                // SAFETY: `hwnd` is live and `state` outlives the loop.
                unsafe { submit(hwnd, &mut state) };
                continue;
            }

            // SAFETY: `message` was filled by `GetMessageW` and the dispatch
            // target is this thread's window whose user data is `state`.
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        let outcome = state.outcome.take().unwrap_or_else(|| state.model.cancel());
        // SAFETY: `IsWindow` validates the handle; destroying a live window is
        // the documented teardown and no Rust reference escapes the call.
        unsafe {
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
        // The window and every child are gone, so the shared font is no longer
        // selected into a live control.
        release_font(&mut state);
        outcome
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
    fn release_font(state: &mut DialogState<'_>) {
        if !state.font.is_null() && !state.font_is_stock {
            // SAFETY: the handle came from `CreateFontIndirectW` and is not
            // selected into any live control at this point.
            unsafe {
                DeleteObject(state.font);
            }
        }
        state.font = ptr::null_mut();
        state.font_is_stock = false;
    }

    fn class_name() -> &'static [u16] {
        static NAME: OnceLock<Vec<u16>> = OnceLock::new();
        NAME.get_or_init(|| "FlexOdbcSetupDialog\0".encode_utf16().collect())
    }

    fn register_windows() {
        static REGISTERED: OnceLock<()> = OnceLock::new();
        // SAFETY: zeroed control/class structs are valid, the class name is a
        // process-lifetime NUL-terminated string, and `window_proc` matches the
        // `WNDPROC` ABI.
        REGISTERED.get_or_init(|| unsafe {
            let mut init: INITCOMMONCONTROLSEX = std::mem::zeroed();
            init.dwSize = std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32;
            // ICC_TAB_CLASSES
            init.dwICC = 0x0000_0008;
            InitCommonControlsEx(&init);

            let mut class: WNDCLASSW = std::mem::zeroed();
            class.style = 0x0001 | 0x0002; // CS_VREDRAW | CS_HREDRAW
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = GetModuleHandleW(ptr::null());
            class.hbrBackground = (COLOR_WINDOW as usize + 1) as *mut c_void;
            class.lpszClassName = class_name().as_ptr();
            RegisterClassW(&class);
        });
    }

    // SAFETY: the caller passes a live window and a `state` that owns the
    // model; every control created here is parented to that window.
    unsafe fn init_ui(hwnd: HWND, state: &mut DialogState<'_>) {
        let (font, font_is_stock) = ui_font();
        state.font = font;
        state.font_is_stock = font_is_stock;

        let tabs = state.model.tabs();
        // SAFETY: `hwnd` is a live parent and the class/text are NUL-terminated.
        let tab = unsafe { child(hwnd, "SysTabControl32", "", WS_TABSTOP, TERMINAL_ID + 10) };
        state.tab = tab;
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
        state.scroll = unsafe { child(hwnd, "SCROLLBAR", "", SBS_VERT, CANCEL_ID + 10) };

        if state.model.name_present() {
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            state.name_label = unsafe { child(hwnd, "STATIC", "Data source name", 0, NAME_ID - 1) };
            let read_only = !state.model.name_editable();
            let mut style = WS_BORDER | ES_AUTOHSCROLL | WS_TABSTOP;
            if read_only {
                style |= ES_READONLY;
            }
            // SAFETY: as above; the text borrows `state.model` for the call.
            state.name_edit = unsafe { child(hwnd, "EDIT", state.model.dsn(), style, NAME_ID) };
            if read_only {
                // SAFETY: the name edit is a live child; disabling it grays it
                // so a read-only name does not look editable and tab navigation
                // skips it.
                unsafe {
                    EnableWindow(state.name_edit, 0);
                }
            }
        }

        let terminal_label = state.model.terminal_label();
        // SAFETY: `hwnd` is a live parent and the class/text are terminated.
        state.terminal = unsafe {
            child(
                hwnd,
                "BUTTON",
                terminal_label,
                BS_DEFPUSHBUTTON | WS_TABSTOP,
                TERMINAL_ID,
            )
        };
        // SAFETY: as above.
        state.cancel = unsafe {
            child(
                hwnd,
                "BUTTON",
                "Cancel",
                BS_PUSHBUTTON | WS_TABSTOP,
                CANCEL_ID,
            )
        };
        if state.model.test_visible() {
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            state.test =
                unsafe { child(hwnd, "BUTTON", "Test", BS_PUSHBUTTON | WS_TABSTOP, TEST_ID) };
            // SAFETY: `hwnd` is a live parent; each scope gets a display list
            // and a List button.
            unsafe {
                init_enumeration(hwnd, state);
            }
        }
        // SAFETY: as above; the status area starts with the model's Idle text.
        state.status = unsafe {
            child(
                hwnd,
                "STATIC",
                &state.model.test_status_text(),
                0,
                STATUS_ID,
            )
        };

        // SAFETY: every listed handle is a live child of `hwnd` or null.
        unsafe {
            for control in [
                state.tab,
                state.scroll,
                state.name_label,
                state.name_edit,
                state.terminal,
                state.cancel,
                state.test,
                state.status,
            ] {
                set_control_font(control, state.font);
            }
        }

        // SAFETY: `hwnd` and `state` are the live pair passed by the caller.
        unsafe {
            rebuild_fields(hwnd, state);
            relayout(hwnd, state);
        }
    }

    /// Create one display list, label, and `List…` button per offered scope,
    /// plus the inline enumeration status line.
    ///
    /// SAFETY: `hwnd` is a live parent window and `state` owns the new controls.
    unsafe fn init_enumeration(hwnd: HWND, state: &mut DialogState<'_>) {
        for (index, scope) in ENUMERATE_SCOPES.iter().enumerate() {
            let id = ENUM_LIST_ID_BASE + index as i32;
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            let label = unsafe { child(hwnd, "STATIC", scope_label(*scope), 0, id + 100) };
            // SAFETY: as above; the list is a read-only display control.
            let list = unsafe {
                child(
                    hwnd,
                    "LISTBOX",
                    "",
                    WS_BORDER | LBS_NOINTEGRALHEIGHT | WS_VSCROLL,
                    id,
                )
            };
            // SAFETY: as above.
            let button = unsafe {
                child(
                    hwnd,
                    "BUTTON",
                    "List...",
                    BS_PUSHBUTTON | WS_TABSTOP,
                    ENUM_BUTTON_ID_BASE + index as i32,
                )
            };
            // SAFETY: the three handles are live children of `hwnd`, and the
            // font outlives them.
            unsafe {
                set_control_font(label, state.font);
                set_control_font(list, state.font);
                set_control_font(button, state.font);
            }
            state.enum_controls.push(EnumerationControl {
                scope: *scope,
                id: ENUM_BUTTON_ID_BASE + index as i32,
                label,
                list,
                button,
            });
        }
        let status_text = state.model.enumeration_status_text();
        // SAFETY: `hwnd` is a live parent and the class/text are terminated.
        state.enum_status = unsafe { child(hwnd, "STATIC", &status_text, 0, ENUM_STATUS_ID) };
        // SAFETY: the status control is a live child of `hwnd`.
        unsafe {
            set_control_font(state.enum_status, state.font);
        }
    }

    // SAFETY: the caller passes a live window and a `state` whose control
    // handles are either live children of it or null.
    unsafe fn rebuild_fields(hwnd: HWND, state: &mut DialogState<'_>) {
        for control in state.controls.drain(..) {
            // SAFETY: each handle was created by `child` and is destroyed once.
            unsafe {
                destroy(control.label);
                destroy(control.input);
            }
        }

        let tabs = state.model.tabs();
        let Some(active) = tabs.get(state.model.active_tab()) else {
            return;
        };
        for (index, field) in active.fields.iter().enumerate() {
            let id = FIELD_ID_BASE + index as i32;
            // SAFETY: `hwnd` is a live parent and the class/text are terminated.
            let label = unsafe { child(hwnd, "STATIC", &field.label, 0, id + 1000) };
            let kind = control_kind(field);
            let input = match kind {
                ControlKind::Checkbox => {
                    // SAFETY: `hwnd` is a live parent and the class is terminated.
                    let input =
                        unsafe { child(hwnd, "BUTTON", "", BS_AUTOCHECKBOX | WS_TABSTOP, id) };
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
                            CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_TABSTOP,
                            id,
                        )
                    };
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
                    unsafe {
                        child(
                            hwnd,
                            "EDIT",
                            &field.text,
                            control_style(kind) | WS_TABSTOP,
                            id,
                        )
                    }
                }
            };
            // SAFETY: the label and input are live children of the dialog
            // window, and the font outlives both.
            unsafe {
                set_control_font(label, state.font);
                set_control_font(input, state.font);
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
            state.controls.push(Control {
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

    // SAFETY: the caller passes a live window and a `state` whose child
    // handles are live or null.
    unsafe fn relayout(hwnd: HWND, state: &mut DialogState<'_>) {
        // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        // SAFETY: `hwnd` is live and `rect` is a valid out-parameter.
        unsafe {
            GetClientRect(hwnd, &mut rect);
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        // SAFETY: `state.tab` is a live child of `hwnd`.
        unsafe {
            MoveWindow(
                state.tab,
                MARGIN,
                MARGIN,
                (width - 2 * MARGIN).max(0),
                TAB_HEIGHT,
                1,
            );
        }
        let mut top = MARGIN + TAB_HEIGHT + MARGIN;
        if !state.name_edit.is_null() {
            // SAFETY: the name label/edit are live children of `hwnd`.
            unsafe {
                MoveWindow(state.name_label, MARGIN, top, LABEL_WIDTH, 18, 1);
                MoveWindow(
                    state.name_edit,
                    MARGIN + LABEL_WIDTH,
                    top,
                    (width - 2 * MARGIN - LABEL_WIDTH - SCROLL_WIDTH).max(0),
                    22,
                    1,
                );
            }
            top += NAME_HEIGHT;
        }
        state.field_top = top;
        let enum_band = if state.enum_controls.is_empty() {
            0
        } else {
            ENUM_BAND_HEIGHT + MARGIN
        };
        state.field_page = (height - top - BUTTON_HEIGHT - 2 * MARGIN - enum_band).max(0);
        state.input_width = (width - 2 * MARGIN - LABEL_WIDTH - SCROLL_WIDTH).max(0);
        // SAFETY: the scrollbar is a live child of `hwnd`.
        unsafe {
            MoveWindow(
                state.scroll,
                width - MARGIN - SCROLL_WIDTH,
                top,
                SCROLL_WIDTH,
                state.field_page,
                1,
            );
        }

        let button_y = height - MARGIN - BUTTON_HEIGHT;
        let buttons_width = if state.test.is_null() { 200 } else { 300 };
        // SAFETY: the status, test, terminal, and cancel controls are live
        // children of `hwnd` (the test control may be null).
        unsafe {
            MoveWindow(
                state.status,
                MARGIN,
                button_y + 4,
                (width - 2 * MARGIN - buttons_width).max(0),
                18,
                1,
            );
            if !state.test.is_null() {
                MoveWindow(
                    state.test,
                    width - MARGIN - 300,
                    button_y,
                    90,
                    BUTTON_HEIGHT,
                    1,
                );
            }
            MoveWindow(
                state.terminal,
                width - MARGIN - 200,
                button_y,
                90,
                BUTTON_HEIGHT,
                1,
            );
            MoveWindow(
                state.cancel,
                width - MARGIN - 100,
                button_y,
                90,
                BUTTON_HEIGHT,
                1,
            );
        }
        // SAFETY: `state` owns the enumeration controls parented to `hwnd`.
        unsafe {
            layout_enumeration(state, width, button_y);
        }
        // SAFETY: `state` owns the controls and `hwnd` is their parent.
        unsafe {
            layout_controls(state);
        }
    }

    /// Place the inline enumeration status line and the per-scope label, list,
    /// and `List…` button in the band above the button row.
    ///
    /// SAFETY: `state` owns live enumeration controls parented to the dialog.
    unsafe fn layout_enumeration(state: &mut DialogState<'_>, width: i32, button_y: i32) {
        if state.enum_controls.is_empty() {
            return;
        }
        let top = button_y - MARGIN - ENUM_BAND_HEIGHT;
        // SAFETY: the status control is a live child of the dialog window.
        unsafe {
            MoveWindow(
                state.enum_status,
                MARGIN,
                top,
                (width - 2 * MARGIN).max(0),
                18,
                1,
            );
        }
        let list_width = (width - 3 * MARGIN - ENUM_LABEL_WIDTH - ENUM_BUTTON_WIDTH).max(0);
        for (index, control) in state.enum_controls.iter().enumerate() {
            let row_top = top + 20 + index as i32 * ENUM_ROW_HEIGHT;
            // SAFETY: each handle is a live control owned by `state`.
            unsafe {
                MoveWindow(control.label, MARGIN, row_top, ENUM_LABEL_WIDTH, 18, 1);
                MoveWindow(
                    control.list,
                    MARGIN + ENUM_LABEL_WIDTH,
                    row_top,
                    list_width,
                    ENUM_ROW_HEIGHT - 2,
                    1,
                );
                MoveWindow(
                    control.button,
                    MARGIN + ENUM_LABEL_WIDTH + list_width + MARGIN,
                    row_top,
                    ENUM_BUTTON_WIDTH,
                    ENUM_ROW_HEIGHT - 4,
                    1,
                );
            }
        }
    }

    // SAFETY: `state` owns live control handles parented to the caller's
    // window; no handle is used after destruction.
    unsafe fn layout_controls(state: &mut DialogState<'_>) {
        let (rows, content) = state.model.layout();
        let offset = state.model.scroll_offset();
        let field_top = state.field_top;
        let page = state.field_page;
        let input_width = state.input_width;

        for (index, control) in state.controls.iter().enumerate() {
            let Some((_, y, height)) = rows.get(index) else {
                continue;
            };
            let row_top = field_top + y - offset;
            let visible = row_top + height > field_top && row_top < field_top + page;
            // SAFETY: each handle is a live control owned by `state`.
            unsafe {
                ShowWindow(control.label, SW_SHOW);
                ShowWindow(control.input, SW_SHOW);
            }
            if visible {
                // SAFETY: each handle is a live control owned by `state`.
                unsafe {
                    MoveWindow(control.label, MARGIN, row_top, LABEL_WIDTH, 18, 1);
                    if control.kind == ControlKind::Checkbox {
                        MoveWindow(control.input, MARGIN + LABEL_WIDTH, row_top, 20, 22, 1);
                    } else {
                        MoveWindow(
                            control.input,
                            MARGIN + LABEL_WIDTH,
                            row_top,
                            input_width,
                            22,
                            1,
                        );
                    }
                }
            } else {
                // Park an off-page control outside the client area without
                // hiding it, so tab navigation can still focus it and reveal it.
                // SAFETY: each handle is a live control owned by `state`.
                unsafe {
                    MoveWindow(control.label, MARGIN, OFFSCREEN_Y, LABEL_WIDTH, 18, 1);
                    if control.kind == ControlKind::Checkbox {
                        MoveWindow(control.input, MARGIN + LABEL_WIDTH, OFFSCREEN_Y, 20, 22, 1);
                    } else {
                        MoveWindow(
                            control.input,
                            MARGIN + LABEL_WIDTH,
                            OFFSCREEN_Y,
                            input_width,
                            22,
                            1,
                        );
                    }
                }
            }
        }

        let max = (content - page).clamp(0, 0x7fff);
        let scroll = state.scroll;
        if !scroll.is_null() {
            // SAFETY: `scroll` is the live scrollbar control; the SBM messages
            // take plain integers and `SBM_SETPOS` positions it.
            unsafe {
                SendMessageW(scroll, SBM_SETRANGE, 0, max as isize);
                SendMessageW(scroll, SBM_SETPOS, offset.clamp(0, max) as usize, 1);
                ShowWindow(scroll, if max > 0 { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    // SAFETY: `parent` is a live window; `class` and `text` are Rust strings
    // converted to NUL-terminated UTF-16 for the call.
    unsafe fn child(parent: HWND, class: &str, text: &str, style: u32, id: i32) -> HWND {
        let class: Vec<u16> = class.encode_utf16().chain(Some(0)).collect();
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: both buffers are NUL-terminated and outlive the call; the id
        // is passed as the control's menu handle per the Win32 ABI.
        unsafe {
            CreateWindowExW(
                if class_is_edit(&class) {
                    WS_EX_CLIENTEDGE
                } else {
                    0
                },
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                10,
                10,
                parent,
                id as usize as *mut c_void,
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        }
    }

    fn class_is_edit(class: &[u16]) -> bool {
        class.first() == Some(&(b'E' as u16))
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
        let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut DialogState<'_>;
        if state_ptr.is_null() {
            // SAFETY: no dialog state is attached, so the default handler owns
            // the message.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        // SAFETY: the user data was set to a live `DialogState` that outlives
        // this window; messages for this window are handled on its thread.
        let state = unsafe { &mut *state_ptr };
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
                    // SAFETY: the tab control is a live child of `hwnd`.
                    let selected = unsafe { SendMessageW(state.tab, TCM_GETCURSEL, 0, 0) } as usize;
                    state.model.select_tab(selected);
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
            WM_CLOSE => {
                let outcome = state.model.cancel();
                // SAFETY: `hwnd` is live and `state` outlives the window.
                unsafe {
                    finish(hwnd, state, outcome);
                }
                0
            }
            WM_DESTROY => {
                state.done = true;
                0
            }
            // SAFETY: unhandled messages belong to the default handler.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    // SAFETY: `hwnd` is live and `state` owns the controls the command came
    // from.
    unsafe fn handle_command(hwnd: HWND, state: &mut DialogState<'_>, wparam: WPARAM) {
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
                    let outcome = state.model.cancel();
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
                        test_connection(state);
                    }
                }
            }
            NAME_ID => {
                if notification == EN_CHANGE {
                    // SAFETY: the name edit is a live child of `hwnd`.
                    let text = unsafe { window_text(state.name_edit) };
                    state.model.set_dsn(&text);
                }
            }
            _ => {
                let scope = state
                    .enum_controls
                    .iter()
                    .find(|control| control.id == id)
                    .map(|control| control.scope);
                if let Some(scope) = scope {
                    if notification == BN_CLICKED {
                        // One probe per click, except after Unsupported (the
                        // model returns without calling the enumerator).
                        state.enumerate(scope);
                        // SAFETY: `state` owns the live enumeration controls.
                        unsafe {
                            show_enumeration(state);
                        }
                    }
                } else if let Some(index) =
                    state.controls.iter().position(|control| control.id == id)
                {
                    // SAFETY: the indexed control is live and owned by `state`.
                    unsafe {
                        sync_control(state, index);
                    }
                }
            }
        }
    }

    // SAFETY: `hwnd` is live and `state` owns its controls and model.
    unsafe fn submit(hwnd: HWND, state: &mut DialogState<'_>) {
        // SAFETY: the controls are live children of `hwnd`.
        unsafe {
            sync_all(state);
        }
        match state.model.try_submit() {
            // SAFETY: `hwnd` is live and `state` outlives the window.
            Some(outcome) => unsafe {
                finish(hwnd, state, outcome);
            },
            None => {
                let text = state
                    .model
                    .problems()
                    .iter()
                    .map(|problem| problem.message.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                let caption: Vec<u16> = "Invalid setup values\0".encode_utf16().collect();
                // SAFETY: both strings are NUL-terminated and outlive the call;
                // `hwnd` is the owning window.
                unsafe {
                    MessageBoxW(
                        hwnd,
                        text.as_ptr(),
                        caption.as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
        }
    }

    // SAFETY: `state` owns the live controls and model. The injected tester
    // allocates and frees its own handles; the dialog holds no handle or
    // registry lock across the call.
    unsafe fn test_connection(state: &mut DialogState<'_>) {
        // SAFETY: the controls are live children of the dialog window.
        unsafe {
            sync_all(state);
        }
        let _ = state.test_connection();
        // SAFETY: the status area is a live child of the dialog window.
        unsafe {
            show_test_status(state);
        }
    }

    /// Render the inline Test status and any validation problems.
    ///
    /// SAFETY: `state.status` is a live control of the dialog window.
    unsafe fn show_test_status(state: &DialogState<'_>) {
        let mut text = state.model.test_status_text();
        for problem in state.model.problems() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&problem.message);
        }
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the buffer is NUL-terminated and outlives the call; the
        // status control is live.
        unsafe {
            SetWindowTextW(state.status, text.as_ptr());
        }
    }

    /// Refresh the inline enumeration status, the per-scope enabled state, and
    /// the display list of the scope that last listed successfully.
    ///
    /// SAFETY: `state` owns its live enumeration controls.
    unsafe fn show_enumeration(state: &mut DialogState<'_>) {
        if state.enum_status.is_null() {
            return;
        }
        let status = state.model.enumeration_status().clone();
        for control in &state.enum_controls {
            let available = state.model.enumeration_available(control.scope);
            // SAFETY: each handle is a live control owned by `state`.
            unsafe {
                EnableWindow(control.button, available as i32);
                EnableWindow(control.list, available as i32);
            }
            if let EnumerationStatus::Listed { scope, names, .. } = &status
                && *scope == control.scope
            {
                // SAFETY: the list is a live control and every text buffer
                // outlives its call.
                unsafe {
                    SendMessageW(control.list, LB_RESETCONTENT, 0, 0);
                    for name in names {
                        let mut text: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                        SendMessageW(control.list, LB_ADDSTRING, 0, text.as_mut_ptr() as LPARAM);
                    }
                }
            }
        }
        let text = state.model.enumeration_status_text();
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the buffer is NUL-terminated and outlives the call; the
        // status control is live.
        unsafe {
            SetWindowTextW(state.enum_status, text.as_ptr());
        }
    }

    // SAFETY: every control handle in `state` is live and owned by the dialog.
    unsafe fn sync_all(state: &mut DialogState<'_>) {
        for index in 0..state.controls.len() {
            // SAFETY: the indexed control is live and owned by `state`.
            unsafe {
                sync_control(state, index);
            }
        }
        if !state.name_edit.is_null() {
            // SAFETY: the name edit is a live child window.
            let text = unsafe { window_text(state.name_edit) };
            state.model.set_dsn(&text);
        }
    }

    // SAFETY: `index` addresses a control owned by `state`, whose handle is
    // live.
    unsafe fn sync_control(state: &mut DialogState<'_>, index: usize) {
        let (key, kind, choices, input) = {
            let control = &state.controls[index];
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
                state.model.set_checked(&key, checked);
            }
            ControlKind::Dropdown => {
                // SAFETY: `input` is the live combo box control.
                let selected = unsafe { SendMessageW(input, CB_GETCURSEL, 0, 0) };
                if selected >= 0
                    && let Some(choice) = choices.get(selected as usize)
                {
                    state.model.set_choice(&key, choice);
                }
            }
            _ => {
                // SAFETY: `input` is the live edit control.
                let text = unsafe { window_text(input) };
                state.model.set_text(&key, &text);
            }
        }
    }

    // SAFETY: `hwnd` is live and `state` owns its controls.
    unsafe fn handle_vscroll(hwnd: HWND, state: &mut DialogState<'_>, wparam: WPARAM) {
        let code = wparam & 0xffff;
        let page = state.field_page;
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
    unsafe fn scroll_by(_hwnd: HWND, state: &mut DialogState<'_>, delta: i32) {
        let content = state.model.layout().1;
        let page = state.field_page;
        state.model.scroll_by(delta, content, page);
        // SAFETY: `state` owns live controls, repositioned from the new offset.
        unsafe {
            layout_controls(state);
            refocus_off_page_field(state);
        }
    }

    // SAFETY: `state` owns live controls and its model's offset is clamped.
    unsafe fn set_offset(_hwnd: HWND, state: &mut DialogState<'_>, offset: i32) {
        let content = state.model.layout().1;
        let page = state.field_page;
        state.model.set_scroll_offset(offset, content, page);
        // SAFETY: `state` owns live controls, repositioned from the new offset.
        unsafe {
            layout_controls(state);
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
        if let Some(control) = state.controls.iter().find(|control| !control.disabled) {
            // SAFETY: the input is a live child of the dialog window.
            unsafe { SetFocus(control.input) };
            return;
        }
        if !state.name_edit.is_null() && state.model.name_editable() {
            // SAFETY: the name edit is a live child of the dialog window.
            unsafe { SetFocus(state.name_edit) };
            return;
        }
        // SAFETY: the terminal button is a live child of the dialog window.
        unsafe { SetFocus(state.terminal) };
    }

    /// Scroll the active tab so the focused field row is inside the viewport.
    /// A button, the name edit, or any other non-field control needs no field
    /// scroll.
    ///
    /// SAFETY: `state` owns live controls, and `GetFocus` returns this thread's
    /// focused window or null.
    unsafe fn reveal_focus(state: &mut DialogState<'_>) {
        // SAFETY: GetFocus returns this thread's focused window or null.
        let focused = unsafe { GetFocus() };
        let Some(index) = state
            .controls
            .iter()
            .position(|control| control.input == focused)
        else {
            return;
        };
        let (rows, _) = state.model.layout();
        let Some((_, y, height)) = rows.get(index) else {
            return;
        };
        let page = state.field_page;
        if page <= 0 {
            return;
        }
        let top = state.field_top + y - state.model.scroll_offset();
        let bottom = top + height;
        let delta = if top < state.field_top {
            top - state.field_top
        } else if bottom > state.field_top + page {
            bottom - (state.field_top + page)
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
        // SAFETY: GetFocus returns this thread's focused window or null.
        let focused = unsafe { GetFocus() };
        let Some(index) = state
            .controls
            .iter()
            .position(|control| control.input == focused)
        else {
            return;
        };
        let (rows, _) = state.model.layout();
        let Some((_, y, height)) = rows.get(index) else {
            return;
        };
        let row_top = state.field_top + y - state.model.scroll_offset();
        let visible =
            row_top + height > state.field_top && row_top < state.field_top + state.field_page;
        if !visible {
            // SAFETY: the terminal button is a live child of the dialog window.
            unsafe { SetFocus(state.terminal) };
        }
    }

    // SAFETY: `hwnd` is a live dialog window and `state` outlives it.
    unsafe fn finish(hwnd: HWND, state: &mut DialogState<'_>, outcome: DialogOutcome) {
        state.outcome = Some(outcome);
        state.done = true;
        // SAFETY: `hwnd` is the live dialog window; `WM_DESTROY` sets `done`.
        unsafe {
            DestroyWindow(hwnd);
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

    fn schema() -> schema::Schema {
        schema::Schema::parse(SCHEMA).expect("schema")
    }

    fn plan(mode: Mode, dsn: Option<&str>) -> DialogPlan {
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
        }
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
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

        assert_eq!(tabs[0].fields[0].label, "Server *");
        assert_eq!(tabs[0].fields[1].label, "Port");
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
            properties
                .iter()
                .any(|property| property.kind == schema::PropertyType::Bool),
            "a bool property"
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
                .any(|property| property.key == "UID" && property.label == "User"),
            "the shipped schema keys the basic credential as UID"
        );

        let mut shipped_plan = plan(Mode::Add, Some("Sales"));
        shipped_plan.schema = shipped;
        let kinds: Vec<ControlKind> = DialogModel::new(&shipped_plan)
            .tabs()
            .iter()
            .flat_map(|tab| &tab.fields)
            .map(control_kind)
            .collect();
        for expected in [
            ControlKind::Text,
            ControlKind::Password,
            ControlKind::Number,
            ControlKind::Checkbox,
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
        assert_eq!(model.enumeration_status_text(), "No list requested.");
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
}
