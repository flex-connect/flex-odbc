# Setup DLL: generic Win32 DSN dialog (Phase 6, ADR 0005 phase 2b)

Task: `6-setup-configdsn-dialog`. Branch: `feat/setup-configdsn-dialog`.

Scope: the generic Win32 dialog behind `ConfigDSN`/`ConfigDSNW` for a non-null
`HWND`, rendered from the declarative setup schema: tabs by schema group,
vertical scrolling inside a tab, host validation, masked secrets, provider
invocation for add/configure, and the overwrite/remove confirmations the
reference and ADR 0005 §8 require. The dialog is host code shared with the
driver (phase 3 wires it into `SQLDriverConnect`; that wiring is out of scope).
No sidecar is spawned merely to render the dialog.

This fixture is host-internal: there is no SQL Server oracle for `ConfigDSN`
or a setup dialog (the installer calls it; it is not on the driver's data
path). It follows the phase-1a–2a convention: the architect writes the spec
from the reference and the ADR; no capture, no scenario, and no
`REQUIRED_SCENARIOS` or baseline change. `tools/sqlserver-baseline` is
untouched.

Normative sources, in order: the ConfigDSN reference page and the ADR 0005 /
`docs/archive/setup-dialog-plan.md` phase 2 design (both digested below), then the
frozen decisions in this spec where the ADR leaves a detail open.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlvaliddsn-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconfigmode-function?view=sql-server-ver17
- Win32 implementation references:
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-messageboxw,
  https://learn.microsoft.com/en-us/windows/win32/controls/tab-controls

## Reference digest

Verbatim from the ConfigDSN page. Do not paraphrase.

> *hwndParent* [Input] Parent window handle. The function will not display any
> dialog boxes if the handle is null.

> The function returns TRUE if it is successful, FALSE if it fails.

> When **ConfigDSN** returns FALSE, an associated *\*pfErrorCode* value is
> posted to the installer error buffer by a call to **SQLPostInstallerError**
> and can be obtained by calling **SQLInstallerError**.

> | *\*pfErrorCode* | Error | Description |
> | --- | --- | --- |
> | ODBC\_ERROR\_INVALID\_HWND | Invalid window handle | The *hwndParent* argument was invalid. |
> | ODBC\_ERROR\_INVALID\_KEYWORD\_VALUE | Invalid keyword-value pairs | The *lpszAttributes* argument contained a syntax error. |
> | ODBC\_ERROR\_INVALID\_NAME | Invalid driver or translator name | The *lpszDriver* argument was invalid. It could not be found in the registry. |
> | ODBC\_ERROR\_INVALID\_REQUEST\_TYPE | Invalid type of request | The *fRequest* argument was not one of the following: ODBC\_ADD\_DSN ODBC\_CONFIG\_DSN ODBC\_REMOVE\_DSN |
> | ODBC\_ERROR\_REQUEST\_FAILED | *Request* failed | Could not perform the operation requested by the *fRequest* argument. |
> | ODBC\_ERROR\_DRIVER\_SPECIFIC | Driver- or translator-specific error | A driver-specific error for which there is no defined ODBC installer error. The *SzError* argument in a call to the **SQLPostInstallerError** function should contain the driver-specific error message. |

> If a data source name is passed to **ConfigDSN** in *lpszAttributes*,
> **ConfigDSN** checks that the name is valid. If the data source name matches
> an existing data source name and *hwndParent* is null, **ConfigDSN**
> overwrites the existing name. If it matches an existing name and
> *hwndParent* is not null, **ConfigDSN** prompts the user to overwrite the
> existing name.

> If **ConfigDSN** displays a dialog box, it must display any connection
> information passed to it in *lpszAttributes*. In particular, if a data
> source name was passed to it, **ConfigDSN** displays that name but does not
> allow the user to change it. **ConfigDSN** can supply default values for
> connection information not passed to it in *lpszAttributes*.

> If **ConfigDSN** cannot get complete connection information for a data
> source, it returns FALSE.

> To delete a data source, a data source name must be passed to **ConfigDSN**
> in *lpszAttributes*. **ConfigDSN** checks that the data source name is in
> the Odbc.ini file (or registry). It then calls **SQLRemoveDSNFromIni** in the
> installer DLL to remove the data source.

Verbatim from the SQLValidDSN page, invalid characters:

> [ ] { } ( ) , ; ? \* = ! @ \

Verbatim from ADR 0005 §4 (generic dialog and provider):

> - One provider process per dialog invocation, launched directly (no shell, no
>   `PATH` lookup), JSON on stdin/stdout, stderr logged.
> - The request and response use the contract id `flex-odbc-setup/1`.
> - Modes are `add`, `configure`, and `connect_prompt`; remove is host-owned.
> - The host validates required fields and persists; the provider validates
>   first. If the host rejects a returned `ok`, it re-invokes once with a retry
>   reason, then fails.
> - The provider owns any live behavior for its own UI. The generic dialog's Test
>   button runs the real environment -> connect (`NOPROMPT`) -> free path against
>   the sidecar, only on an explicit click. Nothing spawns a sidecar merely to
>   render a dialog.

Verbatim from ADR 0005 §5 (mode matrix):

> | Mode | Name field | Prefill | Terminal action |
> |---|---|---|---|
> | DSN add | editable, validated when no DSN is supplied; read-only when the request supplies one | schema defaults | Save writes the DSN |
> | DSN configure | read-only | registry values | Save writes changes |
> | DSN remove | read-only | registry values | Confirm, then delete |
> | Connect prompt | absent | connection string + resolved DSN + defaults | Connect; never persists |

> Cancel in any mode writes nothing.

Verbatim from ADR 0005 §8 (persistence and scope):

> - Confirm overwrite/remove when a window handle is present.
> - Never write `PWD` or any schema property marked `secret`.

Verbatim from ADR 0005 §11 (testability):

> - The generic dialog keeps all logic outside the window procedure; a headless
>   scripted mode covers it in CI. No UI automation; one manual smoke through
>   the 64-bit `odbcad32.exe`.

Verbatim from `docs/archive/setup-dialog-plan.md` phase 2 deliverables:

> - Generic Win32 dialog: tabs by group, scrolling, validation, masked secrets.
> - Provider invocation for add/configure; host-owned remove confirmation.

Remove confirmation is host policy from ADR 0005 §8; the ConfigDSN reference
requires only the overwrite prompt.

### Amendment 2026-12-08 — the Add name is read-only when supplied

Resolves `docs/archive/deferred.md` 2026-12-06. ADR 0005 §5 made the DSN Add name
field "editable, validated" without recording a deliberate deviation from the
reference. The ConfigDSN reference is explicit: a DSN passed in
`lpszAttributes` is displayed but is not changeable by the user. The reference
therefore wins, and ADR 0005 §5 is amended to match.

The resolved rule:

- An **Add** whose request supplies a non-blank `DSN` shows that name
  **read-only**; the user cannot change it.
- An **Add** whose request supplies no `DSN` keeps the name **editable**, so
  the generic dialog can collect it. Only the generic-dialog path can omit the
  name; a headless add and a provider add still require `DSN=`.
- An Add whose request supplies `DSN` with a blank-only value is rejected with
  `ODBC_ERROR_INVALID_DSN` before any dialog opens. A supplied blank-only name
  is never normalized to "no name".
- The engine pins the final Add name to a supplied DSN: a
  `DialogOutcome::Submit.dsn` or a provider `response.dsn` that differs is
  ignored, and the supplied name is persisted.
- `Mode::policy()` keeps its base matrix (`Add` -> `Editable`); the engine's
  `dialog_plan` narrows the plan's `policy.name_field` to `ReadOnly` for an
  Add whose DSN is present and non-empty. Configure and Remove are unchanged.
  `ConnectPrompt` follows the same supplied-name rule: a non-empty supplied
  DSN is read-only, and an absent or empty one keeps the name row absent.

### Amendment 2026-12-08 — dialog rendering and the Test connection string

- The Win32 adapter applies the system message font (`SPI_GETNONCLIENTMETRICS`
  `lfMessageFont`) to every control, with `DEFAULT_GUI_FONT` as the fallback.
  Normal-weight text replaces the bold class-default `SYSTEM_FONT`.
- Schema `help` text is not rendered: the adapter creates no help `STATIC` and
  the layout reserves no help row. `DialogField.help` remains in the headless
  model.
- The Test button's connection string starts with `DRIVER=<driver>;` when the
  plan names a driver, so an Add whose DSN is not yet in the registry still
  sends the driver.
- Read-only controls (the name edit in the modes above) are also disabled, so
  they are grayed rather than looking editable.
- The dialog is keyboard-navigable: Tab/Shift+Tab cycle through the enabled
  inputs and buttons, Enter activates the terminal action, Esc cancels, and a
  control that gains focus is scrolled into view. PgUp/PgDn and the wheel keep
  their scroll behavior.
- A connect prompt shows a supplied DSN in the read-only name row; the row is
  absent when the connection string supplies no DSN. The prompt never offers a
  DSN description field.
- `config/setup-schema.json` declares no `Description` property: the DSN
  description is registry metadata in `[ODBC Data Sources]`, not connection
  configuration.

### Amendment 2026-12-20 — layout and status polish

Task `setup-dialog-layout-polish`. The frozen contract is
`docs/test-specs/phase-6/setup-dialog-layout-polish.md`; this amendment records
the behavior/geometry changes to §A.8 and §B. Exact pixel layout, fonts, and
control ids remain the coder's choice, except the behavioral/geometry rules
frozen in that spec and summarized here:

- **Label backgrounds.** The dialog window class background brush is
  `COLOR_BTNFACE` (the system dialog face color), matching the tab control's
  page background. `dispatch_message` handles `WM_CTLCOLORSTATIC` (and
  `WM_CTLCOLORBTN` for checkboxes) so every `STATIC` label and checkbox paints
  transparently on the `COLOR_BTNFACE` dialog background with no white box,
  including disabled labels; the read-only status `EDIT` controls keep
  `COLOR_WINDOW` (white). Enabled text is `COLOR_WINDOWTEXT`, disabled text is
  `COLOR_GRAYTEXT`.
- **Label column.** The fixed 170 px `LABEL_WIDTH` is replaced by a
  content-aware column: the widest measured label (name label and active-tab
  non-bool field labels, measured with the dialog font) floored at
  `MIN_LABEL_WIDTH = 40`, plus `LABEL_GAP = 8` before the input column. Labels
  are right-aligned (`SS_RIGHT`); the name row and field rows share the same
  input column x; inputs stay aligned.
- **Vertical layout.** The fixed 560 px `WINDOW_HEIGHT` is removed. The field
  page is `min(content, MAX_FIELD_PAGE_HEIGHT)` (the cap is 4–10 rows; tall
  schemas scroll as before); the enumeration band sits directly below the field
  page (`SECTION_GAP = MARGIN`), not pinned to the bottom; the Test status row
  is below the band (or field page); the button row is below the status row;
  the window client height is content-driven and resized on tab switch. The
  model's `DialogModel::layout()` contract is unchanged.
- **Lists and combos.** Each per-scope `LISTBOX` shows 4–6 visible rows
  (`LIST_VISIBLE_ROWS`), uses integral height (no `LBS_NOINTEGRALHEIGHT`), and
  is scrollable (`WS_VSCROLL`); the band reserves the list height. Each enum
  `COMBOBOX` drop-down shows 4–8 items (`COMBO_VISIBLE_ITEMS`); its window
  height is `closed_height + COMBO_VISIBLE_ITEMS * item_height`.
- **Enumeration status.** `DialogModel::enumeration_status_text()` is silent
  (`""`) for `Idle` and `Listed { truncated: false }`; `Listed { truncated:
  true }` is `"<Scope>: more exist."`; `Unsupported` and `Failed` keep their
  inline text. The adapter shows the enumeration status control only when the
  text is non-empty and hides it (reserving no height) when empty. The existing
  `dialog_render_sends_no_enumerate` assertion changes from `"No list
  requested."` to `""`.
- **Status text.** The Test and enumeration status areas are multi-line,
  word-wrapped, read-only displays showing the complete text (including
  validation problems appended by `show_test_status` on their own lines and the
  multi-line launch-failure diagnostics), sized to content up to
  `MAX_STATUS_HEIGHT` (4–8 lines) and vertically scrollable past it; the
  non-modal inline behavior is unchanged.
- **Remaining details.** A bool field carries its label on the checkbox (no
  separate `STATIC` label) at the input column; `EDIT`, `COMBOBOX`, and
  `LISTBOX` share `WS_BORDER` and no `WS_EX_CLIENTEDGE`; `EDIT`, closed
  `COMBOBOX`, push buttons, and checkboxes share `CONTROL_HEIGHT`; labels and
  the status control are vertically centered; the tab control is hidden for a
  single-group schema and encloses the page for a multi-group schema; the list
  button text is `List…` (U+2026).
- **Preserved.** No enumerate probe on render; one probe per `List…` click;
  failed lists inline and retryable; `Unsupported` disables only that scope;
  secrets never appear in status text; scrolling, tab switching, focus/Tab
  navigation, Esc/Enter/Cancel/Test, disabled fields, DSN name modes, and the
  provider loop are unchanged. No schema, proto, wire, installer, or baseline
  change.

## Slice boundary

In scope:

- A reusable, schema-driven dialog model in the SDK with all behavior outside
  the window procedure, and the Win32 adapter that renders it.
- Non-null-`HWND` `ConfigDSN`/`ConfigDSNW` add/configure/remove using the
  dialog, the existing provider path, and the confirmations.
- A test seam that injects a scripted dialog and confirmer through the safe
  setup-crate path, so the non-null-`HWND` behavior is covered without UI
  automation.
- The stub provider observing the `hwnd` request field.
- Unit and conformance tests, and the docs updates below.

Out of scope (later tasks, do not implement here):

- `SQLDriverConnect`/`SQLConnect` consuming the dialog, `DriverCompletion`,
  `COMPLETE_REQUIRED` disabling non-required controls, `OutConnectionString`,
  and connect-time DSN resolution (`6-setup-prompt-modes`,
  `6-setup-dsn-resolution`). The dialog must be reusable by them; this slice
  does not call it from the driver.
- The Test button (phase 4), `ConfigDriver`, file DSNs, save-password,
  database/schema enumeration, `scripts/test-dm.ps1`, and any UI automation.
- Any proto, wire, sidecar, sample, capture, or baseline change. The driver
  still exports exactly its current 82 entrypoints; the setup DLL still
  exports `ConfigDSN` and `ConfigDSNW` only.
- An `HWND` validity check. `ODBC_ERROR_INVALID_HWND` stays defined and
  unused, as in phase 2a.

## Frozen API surface

Add to the SDK rlib. Names are frozen; private layout is the coder's choice.

### Shared validator (`sdk/src/setup/engine.rs`)

```rust
/// Validate declared properties in schema order, then unknown keys.
pub fn validate_values(
    schema: &schema::Schema,
    values: &BTreeMap<String, String>,
) -> Vec<PropertyProblem>;
```

`SetupEngine::validate` becomes a thin delegation to this function; its
behavior and problem order must not change. The dialog model and the engine
must share one validator so a field the dialog accepts is exactly a field the
engine persists.

### Confirmation seam (`sdk/src/setup/engine.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation { Overwrite, Remove }

/// `true` accepts the operation; `false` cancels it.
pub trait SetupConfirm {
    fn confirm(&mut self, what: Confirmation, dsn: &str) -> bool;
}

/// Headless confirmer: pops one answer per call; an empty script declines.
pub struct ScriptedConfirm { /* private */ }

impl ScriptedConfirm {
    pub fn new(answers: impl IntoIterator<Item = bool>) -> Self;
    pub fn observed(&self) -> &[(Confirmation, String)];
}
impl SetupConfirm for ScriptedConfirm { /* ... */ }
```

```rust
impl SetupEngine {
    /// Existing signature, unchanged: no confirmation and no enumeration
    /// service, so a provider `enumerate` action is answered as unsupported.
    pub fn run(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
    ) -> Result<Outcome, EngineError>;

    /// As `run`, with the host service for a provider `enumerate` action.
    pub fn run_with_enumerator(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Outcome, EngineError>;

    /// As `run_with_enumerator`, plus the host-owned overwrite/remove
    /// confirmations.
    pub fn run_with_confirm(
        &self,
        ini: &registry::OdbcIni,
        options: &RunOptions,
        dialog: Option<&mut dyn SetupDialog>,
        confirm: Option<&mut dyn SetupConfirm>,
        enumerator: &mut dyn Enumerator,
    ) -> Result<Outcome, EngineError>;
}
```

`run` delegates to the engine body with an unsupported enumerator, so a
provider that never asks for a list behaves exactly as before. The prompt and
`ConfigDSN` paths pass their host enumerator
(`docs/test-specs/phase-6/schema-enumeration.md`, "Frozen provider exchange"). The engine prompts only on **Add**: after the final
name is known (dialog/provider/request), after `complete`/`validate` succeed,
and before `write_dsn`, if the final name already exists in `options.scope`
(`read_dsn_in`), it calls `confirm(Confirmation::Overwrite, name)`. A `false`
answer returns `Outcome::Cancelled` and writes nothing. **Configure** and
**ConnectPrompt** never confirm. Remove is host-owned and stays in the
request path because it loads no schema; see §D.

An invalid candidate is rejected before any prompt, so the user is never asked
to overwrite something that would then fail validation.

### Dialog model and Win32 adapter (`sdk/src/setup/dialog.rs`)

New `#[cfg(windows)]` module, declared from `sdk/src/setup/mod.rs`. The SDK
crate gains the `windows-sys` features it needs (`Win32_UI_WindowsAndMessaging`,
`Win32_UI_Controls`, `Win32_Graphics_Gdi`; `Win32_Foundation` and
`Win32_System_LibraryLoader` are already present).

```rust
/// One rendered field. `text` is the editable value for string/int/path/
/// password/enum; `checked` is the value for bool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogField {
    pub key: String,
    pub label: String,      // display label, with a required marker
    pub kind: schema::PropertyType,
    pub required: bool,
    pub secret: bool,       // password type, `secret: true`, or PWD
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

/// The headless model: all dialog behavior outside any window procedure.
pub struct DialogModel { /* private */ }

impl DialogModel {
    pub fn new(plan: &DialogPlan) -> Self;
    pub fn tabs(&self) -> Vec<DialogTab>;
    pub fn active_tab(&self) -> usize;
    pub fn select_tab(&mut self, index: usize);
    pub fn dsn(&self) -> &str;
    pub fn set_dsn(&mut self, dsn: &str);
    pub fn name_editable(&self) -> bool;
    pub fn terminal_label(&self) -> &'static str; // "Save" | "Remove" | "Connect"
    pub fn set_text(&mut self, key: &str, text: &str);
    pub fn set_checked(&mut self, key: &str, checked: bool);
    pub fn set_choice(&mut self, key: &str, choice: &str);
    /// Last `try_submit` problems, in `validate_values` order.
    pub fn problems(&self) -> &[PropertyProblem];
    /// `None` when a problem blocks submission (and stores it); otherwise the
    /// `DialogOutcome` to return.
    pub fn try_submit(&mut self) -> Option<DialogOutcome>;
    pub fn cancel(&self) -> DialogOutcome;
    pub fn scroll_offset(&self) -> i32;
    /// Clamp a requested offset to `0..=max(0, content - page)`.
    pub fn set_scroll_offset(&mut self, offset: i32, content: i32, page: i32);
    pub fn scroll_by(&mut self, delta: i32, content: i32, page: i32);
    /// Row geometry for the active tab: (key, y, height), plus content height.
    pub fn layout(&self) -> (Vec<(String, i32, i32)>, i32);
}

/// The Win32 adapter. Construction allocates no window; `run` creates and
/// destroys one dialog window owned by `owner`.
pub struct Win32Dialog { /* private */ }

impl Win32Dialog {
    /// `owner` is the installer-supplied parent `HWND` as an isize.
    pub fn new(owner: isize) -> Self;
}
impl engine::SetupDialog for Win32Dialog { /* fn run(&mut self, plan: &DialogPlan) -> DialogOutcome */ }
```

### Confirmation adapter (`setup/src/confirm.rs`)

```rust
use flex_odbc::setup::engine::SetupConfirm;

/// A Yes/No `MessageBoxW` owned by `owner`; default button is No.
pub struct Win32Confirm { /* private */ }

impl Win32Confirm {
    pub fn new(owner: isize) -> Self;
}
impl SetupConfirm for Win32Confirm { /* ... */ }
```

The setup crate gains `Win32_UI_WindowsAndMessaging` in its `windows-sys`
features.

### Request path (`setup/src/config_dsn.rs`)

```rust
/// The production path. A null `hwnd` is today's headless behavior; a non-null
/// `hwnd` uses `Win32Dialog` and `Win32Confirm`.
pub fn config_dsn(
    hwnd: Option<isize>,
    request: u16,
    driver: Option<&str>,
    attributes: &Attributes,
) -> Result<(), ConfigDsnError>;

/// The injectable seam used by conformance tests. `dialog`/`confirm` are used
/// exactly as supplied; `config_dsn` supplies the Win32 implementations.
pub fn config_dsn_with(
    hwnd: Option<isize>,
    request: u16,
    driver: Option<&str>,
    attributes: &Attributes,
    dialog: Option<&mut dyn SetupDialog>,
    confirm: Option<&mut dyn SetupConfirm>,
) -> Result<(), ConfigDsnError>;
```

`config_dsn` calls `config_dsn_with`. For `hwnd: Some(h)`, it constructs a
`Win32Dialog` and `Win32Confirm` (lazy: neither allocates a window or a
message box until used) and sets `RunOptions::hwnd` to the decimal `h`
(`h.to_string()`). For `hwnd: None`, both are `None` and `RunOptions::hwnd`
stays `None`. `config_dsn_with` uses the supplied `confirm` only when
`hwnd.is_some()`; a null `HWND` never confirms, even if a confirmer is passed
(the confirmation is a `HWND`-present behavior).

## Behavior

### A. The dialog model

`DialogModel::new(plan)` freezes the plan: mode, policy, driver, DSN, scope,
schema, prefill `values`, and `secret_keys`. The model edits only the declared
schema properties; it never adds an unknown key, because the engine rejects
one (`ProblemKind::UnknownProperty`).

1. **Tabs.** One tab per `schema.groups` entry, in schema order, named by the
   group name. `tabs()[i].fields` follows the group's property order.
2. **Fields.** Each field mirrors its `Property`:
   - `label` is `Property::label`; a required property appends ` *` (one
     ASCII space then `*`). `help` is carried through.
   - `secret` is `Property::is_secret()` (declared `secret`, password type) or
     a key equal to `PWD`, ASCII case-insensitively.
   - `choices` is `Property::choices` for an enum, empty otherwise.
   - `text` is the current value from the plan/edits; for a bool it is empty
     and `checked` carries it. A bool value parses ASCII case-insensitively
     as `true`/`false`; an unparseable value is displayed unchecked.
   - An enum value absent from `choices` displays with no selection; it is
     still in `values` and `try_submit` validation reports `NotAChoice`.
3. **Name field.** `name_editable()` is true only for `Mode::Add` with no DSN
   supplied in the request; an `Add` that supplies a DSN is read-only, as are
   `Configure`/`Remove` and a `ConnectPrompt` with a supplied DSN. The name is
   absent (`""`) for a `ConnectPrompt` with no supplied DSN. The model still
   exposes `dsn()` for those modes. The engine narrows the plan's
   `policy.name_field` to `ReadOnly` for an `Add` or `ConnectPrompt` whose
   `DialogPlan.dsn` is `Some` and non-empty; `Mode::policy()` keeps its base
   matrix.
4. **Terminal label.** `Save` for `Add`/`Configure`, `Remove` for `Remove`,
   `Connect` for `ConnectPrompt`.
5. **Editing.** `set_text`/`set_checked`/`set_choice` update the value for a
   declared key, ASCII case-insensitively. A key that is not a declared
   property is a no-op. `set_dsn` replaces the name only when
   `name_editable()`; a read-only or absent name is unchanged. `set_checked`
   stores `"true"`/`"false"`;
   `set_choice` stores the choice verbatim. `set_text` replaces the value,
   including with `""`.
6. **Submit.** `try_submit` first checks the name when
   `name_editable()`: a blank name is `ProblemKind::MissingRequired` keyed
   `DSN`; `dsn::validate_dsn_name` failure is `ProblemKind::InvalidType` keyed
   `DSN`, with the error text in `message`. It then runs
   `validate_values(&plan.schema, &values)`. If any problem exists it stores
   the list in `problems()` and returns `None`; nothing else changes. On
   success it returns `DialogOutcome::Submit { dsn, values }` where `values` is
   the edited map and `dsn` is `Some(dsn)` when the name field is present
   (`Add`/`Configure`, and `ConnectPrompt` with a supplied DSN) and `None`
   when it is absent. A field the user clears
   is submitted as `""`; an optional field absent from the plan and untouched
   stays absent. The engine drops blank values when persisting.
7. **Cancel.** `cancel()` returns `DialogOutcome::Cancel`. Cancel is always
   available and writes nothing.
8. **Scrolling.** `layout()` returns one row per field in the active tab:
   `y` starts at `PADDING = 8`, each row is `ROW_HEIGHT = 28`; help text is
   not rendered, so it adds no row height. `content = padding + sum(rows) +
   padding`. `set_scroll_offset` clamps to `0..=max(0, content - page)`;
   `scroll_by` adds and clamps; `select_tab` clamps the index and resets the
   offset to 0. Negative `page` behaves as 0. The window procedure draws only
   rows whose shifted `y` overlaps the page.
9. **No sidecar.** The module has no sidecar, IPC, or proto dependency. It
   reads only the plan.

### B. The Win32 adapter

`Win32Dialog::run(plan)` renders one modal dialog owned by the installer's
`HWND` and returns the model's outcome:

- A tab control (comctl32) with one page per group; one standard control per
  field: `EDIT` for string/path/int (integer fields use `ES_NUMBER`), `EDIT`
  with `ES_PASSWORD` for a secret field, `BUTTON` with `BS_AUTOCHECKBOX` for
  bool, `COMBOBOX` with `CBS_DROPDOWNLIST` for enum. Labels are `STATIC`.
- A vertical scrollbar for the active tab; `WM_VSCROLL`, the wheel, and
  PgUp/PgDn use the model's clamped offset. Changing tabs resets the offset.
- The name row: `EDIT` for `Add` with no supplied DSN; read-only `EDIT` for
  `Add` with a supplied DSN, for `Configure`, and for a `ConnectPrompt` with a
  supplied DSN; absent for a `ConnectPrompt` with no supplied DSN.
- Buttons: the mode's terminal label (`Save`/`Remove`/`Connect`) and `Cancel`.
  `WM_CLOSE`, Esc, and `Cancel` return `DialogOutcome::Cancel`; the terminal
  button calls `try_submit`. Tab/Shift+Tab move focus through the enabled
  `WS_TABSTOP` controls with `IsDialogMessageW` (or an equivalent focus
  cycle), Enter activates the terminal action, and focusing a control scrolls
  it into view. When `try_submit` returns `None`, the adapter
  shows the stored problems in a message box and keeps the window open; it
  never posts an outcome with problems.
- A control change writes straight into the model (`set_text`, `set_checked`,
  `set_choice`, `set_dsn`); the window procedure holds no state of its own
  beyond the model pointer.
- Secrets are masked in the control, never printed to a message box, and
  never logged.
- `Win32Dialog::new` allocates nothing; with a configured provider the engine
  never calls `run`, so no window appears. The dialog never spawns a sidecar.

Exact pixel layout, fonts, and control ids are the coder's choice, except the
behavioral/geometry rules frozen in the 2026-12-20 amendment above and in
`docs/test-specs/phase-6/setup-dialog-layout-polish.md`.

### C. Confirmations

`Win32Confirm::confirm(what, dsn)` shows one `MessageBoxW` owned by the setup
`HWND` with `MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2` and returns `true`
only for `IDYES`. Text is not contractual. Suggested text: overwrite —
"`A data source named <dsn> already exists. Overwrite it?`"; remove —
"`Remove the data source <dsn>?`". A failed or dismissed box is `false`
(cancel). No confirmation is shown when the caller supplies no confirmer
(null `HWND`, and every direct `run` call).

### D. Request path

`config_dsn` keeps phase 2a's validation order (request type, attribute list,
`DSN`, name validity, `DRIVER` rejection, scope, driver). The only change is
that a non-null `HWND` is accepted and routed to `config_dsn_with`:

- `Add` and `Configure` load the schema, build `RunOptions` with
  `hwnd = Some(decimal)`, and call `run_with_confirm` with the dialog and
  confirmer. The engine chooses the provider when one is configured
  (`SetupProvider`), otherwise the dialog; a provider run never renders the
  generic dialog.
- The engine pins an Add's final name to the DSN supplied in the request. A
  `DialogOutcome::Submit.dsn` or a provider `response.dsn` that differs from
  the supplied name is ignored; only an Add that started with no DSN takes its
  name from the generic dialog.
- `Remove` does not load a schema and keeps phase 2a's direct `remove_dsn`.
  After the scope/name validation, when `hwnd` is present and the DSN exists
  in scope (`read_dsn_in`), `config_dsn_with` calls
  `confirm(Confirmation::Remove, name)` and deletes only on `true`; `false`
  returns `ODBC_ERROR_USER_CANCELED`. A nonexistent DSN is not confirmed and
  keeps the silent success phase 2a froze. `dialog` is unused for remove.
- Outcome mapping is unchanged from phase 2a: `Cancelled` →
  `ODBC_ERROR_USER_CANCELED`, `InvalidDsn` → `ODBC_ERROR_INVALID_DSN`,
  `DsnNotFound` → `ODBC_ERROR_REQUEST_FAILED`, `Invalid` →
  `ODBC_ERROR_INVALID_KEYWORD_VALUE`, provider failures →
  `ODBC_ERROR_DRIVER_SPECIFIC`, registry failures →
  `ODBC_ERROR_WRITING_SYSINFO_FAILED`. A dialog cancel and a declined
  confirmation both use `ODBC_ERROR_USER_CANCELED`.
- A null `HWND` is byte-for-byte the phase 2a behavior: no dialog, no
  confirmer, silent overwrite.

The installer error message for a cancel remains human-readable and not
contractual; it may stop saying "provider" now that a dialog can cancel.

### E. Provider invocation

Unchanged engine contract (`flex-odbc-setup/1`, one process per invocation,
stdin/stdout JSON, host re-validation with one retry). This slice adds only:

- `RunOptions::hwnd` carries the decimal `HWND` for a non-null handle, so the
  provider request's `hwnd` is no longer `null` in the dialog path.
- The `hwnd` handoff is now asserted end to end by the stub provider (test
  fixture change below), resolving the phase-1e deferred item.
- The generic dialog is not constructed into a window when the provider path
  runs; the provider owns UI.

## Required unit tests

`sdk/src/setup/dialog.rs` (`#[cfg(test)]`), using `Schema::parse` and a
hand-built `DialogPlan`:

1. Tabs follow schema group order and names; fields follow property order.
2. Field mapping: string/path (`EDIT` kind), int, bool (`checked`), enum
   (`choices`), password and `secret: true` both `secret`; `PWD` is secret
   even when undeclared.
3. Required label carries the marker; optional does not; `help` is carried.
4. Prefill from `DialogPlan::values`; a bool value `"True"` is checked.
5. Name field: editable for `Add` with no supplied DSN; read-only for `Add`
   with a supplied DSN, for `Configure`, and for `ConnectPrompt` with a
   supplied DSN; absent for `ConnectPrompt` with no supplied DSN; terminal
   labels `Save`/`Save`/`Remove`/`Connect`.
6. `set_text`, `set_checked`, `set_choice` update values; an unknown key is a
   no-op; `set_checked` writes `"true"`/`"false"`; `set_dsn` updates an
   editable Add name and is a no-op for a read-only or absent name.
7. `try_submit` on a complete plan returns `Submit` with the edited values and
   the expected `dsn`; blank optional fields are present as `""`.
8. `try_submit` with a missing required field returns `None`, stores
   `MissingRequired` for that key, and does not mutate values.
9. `try_submit` with a non-numeric int, an out-of-range int, a bad bool, or an
   enum value outside `choices` returns `None` with the matching
   `ProblemKind`, in `validate_values` order.
10. Add with a blank name is `MissingRequired` keyed `DSN`; a name with a
    `SQLValidDSN`-forbidden character is `InvalidType`; neither submits.
11. `cancel()` returns `DialogOutcome::Cancel`.
12. Scroll clamping: zero content, content shorter than the page, content
    taller than the page (max = content - page), negative delta, overshoot;
    `select_tab` resets to 0.
13. Layout: row `y`/height in field order, help text contributing no height,
    and content height equal to padding plus rows plus padding. (The model
    `layout()` contract is unchanged; the adapter geometry/status-display tests
    are named in `docs/test-specs/phase-6/setup-dialog-layout-polish.md`.)

`sdk/src/setup/engine.rs`:

14. `validate_values` matches `SetupEngine::validate` for one schema and
    values map (delegation does not change behavior).

Also in `sdk/src/setup/engine.rs`: `dialog_plan` narrows `Add` to
`NameField::ReadOnly` when its DSN is `Some` and non-empty, and keeps
`NameField::Editable` when it is empty or absent (`Mode::policy()` is
unchanged); it narrows `ConnectPrompt` to `NameField::ReadOnly` when its DSN
is `Some` and non-empty and keeps `NameField::Absent` when it is empty or
absent; and an Add with a supplied DSN ignores a scripted
`DialogOutcome::Submit.dsn` or provider `response.dsn` that differs, saving the
supplied name.

## Required conformance tests

`test-harness/tests/setup_config_dsn.rs`, using `config_dsn_with`, the injected
`ScriptedDialog`/`ScriptedConfirm`, the existing `FLEX_ODBC_ODBCINI_ROOT`
root, and the stub provider. The fixture's `TEST_SCHEMA` gains a second group
so a tab change is exercised:

15. Non-null `HWND` (`Some(1234)`) + `Submit` for an Add with no `DSN`: the
    DSN named in the dialog is written with the dialog's values; the scripted
    dialog observed a plan with `mode: Add`, an editable name, the prefilled
    defaults, and `secret_keys`.
16. Dialog `Cancel`: `ODBC_ERROR_USER_CANCELED`, nothing written, no
    confirmation observed.
17. Add over an existing DSN, confirm `true`: overwritten; the confirmer
    observed `(Overwrite, <dsn>)` exactly once.
18. Add over an existing DSN, confirm `false`: `USER_CANCELED`; the original
    entry is unchanged.
19. Add of a new name: no confirmation observed.
20. Configure an existing DSN with a dialog: saved, no confirmation observed.
21. Remove an existing DSN, confirm `true`: removed, with one
    `(Remove, <dsn>)` observation.
22. Remove an existing DSN, confirm `false`: `USER_CANCELED`, DSN still
    present.
23. Remove a nonexistent DSN: succeeds, no confirmation observed.
24. A secret entered through the dialog (`PWD` and a `secret: true` property)
    is not written to `ODBC.INI`; the non-secret values are.
25. A dialog `Submit` with a missing required field: `INVALID_KEYWORD_VALUE`,
    nothing written (the engine revalidates).
26. Provider configured + non-null `HWND`: the provider is invoked with
    `hwnd` equal to the decimal handle (stub `--expect-hwnd`), the generic
    dialog is not run, and the provider's values are saved.
27. Provider `cancel` + non-null `HWND`: `USER_CANCELED`, nothing written.
28. Null `HWND` over an existing DSN with dialog/confirmer supplied directly
    to `config_dsn_with`: overwrite succeeds and the confirmer observes
    nothing (the `HWND`-present gate; phase 2a parity).
29. Dialog open spawns no sidecar: `implementation.cmd` is a command that
    would create a marker file; after a scripted add the marker does not
    exist.
30. Add with a supplied `DSN` and a scripted `Submit` naming a different DSN:
    the observed plan has `name_field: ReadOnly`, the supplied DSN is written,
    and the different name is not.
31. Provider configured + Add with a supplied `DSN` where the provider returns
    a different DSN: the supplied name is written and the different name is
    not (the stub `rename` provider).
32. Add with a supplied blank-only `DSN` and a non-null `HWND`: the result is
    `ODBC_ERROR_INVALID_DSN`, no dialog is observed, and nothing is written.
    The same attributes through a null `HWND` are also `INVALID_DSN`.

## Fixture change: stub provider

`test-harness/src/bin/stub_setup_provider.rs` gains
`--expect-hwnd <decimal>`: after parsing the request, if
`request.hwnd != Some(<decimal>)` it writes a diagnostic to stderr and exits
nonzero. It does not change the contract or any existing mode. This is the
end-to-end assertion the phase-1e deferred item asks for.

## ABI, build, and gate

- No new DLL exports. `sdk/abi-tests/tests/setup_exports.rs` keeps resolving
  `ConfigDSN`/`ConfigDSNW`; the ABI tier does not call a non-null `HWND`
  (that path needs a real window and is covered at the crate level plus the
  manual smoke).
- `scripts/build-sdk.ps1` and `scripts/test.ps1` need no change.
- No proto, sample, mock sidecar, replay, or query tier change. The replay
  expectation stays at its current passed/pending counts.
- Gate: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`. All tests run with `--test-threads=1`.

## Manual smoke (not CI)

Documented in `DEVELOPMENT.md`: build with `.\scripts\build-sdk.ps1`, register
the setup DLL and a driver/DSN, open 64-bit `odbcad32.exe`, Add a DSN (tabs,
scrolling, masked secret), Save over the existing name and confirm overwrite,
reopen to Configure, and Remove with confirmation. For the 2026-12-20 layout
polish, also confirm in Configure/Test: the dialog and tab page backgrounds
match (`COLOR_BTNFACE`) with no white label/checkbox boxes, the status EDIT
stays white, compact aligned
label column, no dead gap above the Databases/Schemas band, multi-row lists and
combo drop-downs, no idle/"N listed" status noise, complete inline status text,
checkbox label placement, consistent control heights/edges, vertically centered
labels/status, no stray tab header for a single group, and `List…` wording.
Not automated; skip cleanly when the driver is not registered.

## Docs

- This spec; `sdk/src/setup/dialog.rs` module docs state the headless-model
  boundary and the no-sidecar invariant.
- `DEVELOPMENT.md`: the dialog model/adapter, the scripted test seam, the
  stub `--expect-hwnd` flag, and the manual smoke.
- `BUILD.md`: no new build step; note only if the `windows-sys` features
  matter to a builder.
- `docs/archive/deferred.md` (architect, review stage): the non-null-`HWND` dialog
  item and the phase-1e `hwnd` handoff item are resolved; keep the open
  `.claude/rules` staleness item.
- `docs/adr/0005-dsn-setup-dialog.md` (architect, review stage): status notes
  phase 2b implemented; driver prompting still phase 3.
- `docs/archive/roadmap.md` ledger (architect, review stage).
- `.claude/rules/odbc-behavior.md`: no change (the dialog is not an ODBC
  entrypoint); the existing staleness deferral stays.
