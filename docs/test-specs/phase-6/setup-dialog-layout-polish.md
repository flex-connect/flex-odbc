# Setup dialog layout and status polish (Phase 6, task `setup-dialog-layout-polish`)

Task: `setup-dialog-layout-polish`. Branch: `feat/setup-dialog-layout-polish`.

Scope: a visual/layout and status-display pass on the generic Win32 setup dialog
in `sdk/src/setup_engine/dialog.rs`. It changes host UI only: label backgrounds,
the label column, vertical layout, list/combo heights, enumeration status noise,
clipped status text, and the remaining visual details. It does not change
`config/setup-schema.json`, the provider exchange, the enumeration service, the
installer WiX UI, or any baseline. No schema, proto, wire, or installer change.

This fixture is host-internal: there is no ODBC entrypoint and no SQL Server
oracle. It follows the phase-6 setup convention: no capture, no scenario, no
`REQUIRED_SCENARIOS`, no baseline, no `PENDING_REPLAY`, and no
`tools/sqlserver-baseline` or `test-data/expected` change.

Normative sources, in order: the owner feedback (2026-12-20, digested below),
ADR 0005 and `docs/archive/setup-dialog-plan.md`, the frozen phase-6 specs
(`setup-configdsn-dialog.md`, `setup-dialog-property-controls.md`,
`schema-enumeration.md`, `setup-test-button.md`), and the Win32 control
references. The Microsoft ODBC Programmer's Reference is silent on dialog
layout; the setup dialog is driver-defined, so no ODBC function reference page
applies and none is fetched.

## Reference

- No ODBC function reference page applies. The setup dialog is driver-defined
  (ADR 0005, `docs/archive/setup-dialog-plan.md`); the Microsoft ODBC Programmer's
  Reference is silent on dialog layout, control styling, and status display.
- Owner feedback (2026-12-20), verbatim below.
- ADR 0005 §11 (testability), verbatim below.
- Win32 references (context only; no behavior is captured):
  - https://learn.microsoft.com/en-us/windows/win32/controls/wm-ctlcolorstatic
  - https://learn.microsoft.com/en-us/windows/win32/controls/list-box-styles
  - https://learn.microsoft.com/en-us/windows/win32/controls/combo-box-styles
  - https://learn.microsoft.com/en-us/windows/win32/controls/static-control-styles
  - https://learn.microsoft.com/en-us/windows/win32/controls/tab-controls

## Reference digest

### No ODBC entrypoint

There is no ODBC function, no Returns table, no SQLSTATE table, and no argument
rules for this task. The setup dialog is driver-defined; the owner feedback and
the frozen phase-6 specs govern.

### Owner feedback (2026-12-20), verbatim

> Owner-reported UI feedback (2026-12-20) after installing flex-odbc and opening the test DSN in ODBC Administrator: the setup dialog (sdk/src/setup_engine/dialog.rs, Win32 adapter) looks unpolished. Confirmed causes in current main:
>
> 1. Gray label backgrounds: the dialog window class uses COLOR_WINDOW (white) as its background brush (dialog.rs:1246) and dispatch_message has no WM_CTLCOLORSTATIC handling, so every STATIC label (Server, Port, Data source name, Databases/Schemas labels, status lines) paints with the default COLOR_BTNFACE gray box.
> 2. Large label-to-input gap: LABEL_WIDTH is a fixed 170 px (dialog.rs:871) for every label; short labels (Server, Port, User, Encrypt) leave ~120+ px of blank space before the input, and the DSN name row uses the same 170 px column.
> 3. Dead space between the last field (Password) and the Databases/Schemas band: WINDOW_HEIGHT is fixed at 560 (dialog.rs:866) while five fields occupy only ~156 px; layout_enumeration pins the band to the bottom above the button row (top = button_y - MARGIN - ENUM_BAND_HEIGHT, dialog.rs:2143), leaving ~150-180 px of empty gap.
> 4. One-line list/dropdown height: the per-scope LISTBOX is moved with height ENUM_ROW_HEIGHT - 2 = 22 px (dialog.rs:876, 2156-2162), so the Databases/Schemas list shows only one row; ENUM_BAND_HEIGHT = 2 * ENUM_ROW_HEIGHT + 20 reserves only two single-line rows. Also COMBOBOX (CBS_DROPDOWNLIST) controls for schema Enum properties are moved with height 22 (dialog.rs:2209-2216); a combo box window height includes its dropped list, so the drop-down also shows only one line.
> 5. Extra enumeration status messages: enum_status STATIC is always visible (dialog.rs:1895-1902, 2144-2148) and enumeration_status_text() (dialog.rs:501-527) shows "No list requested." when idle and "Databases: N listed." / "Schemas: N listed." after each List click. The owner called these "Catalog: 0 listed"/"Schema: 3 listed" (current scope labels are Databases/Schemas).
> 6. Other visual inconsistencies in the same adapter: checkbox inputs sit at the input column (x = MARGIN + LABEL_WIDTH), ~170 px away from their labels; EDIT controls get both WS_EX_CLIENTEDGE and WS_BORDER while COMBOBOX has neither and LISTBOX has only WS_BORDER; control heights differ (inputs 22, enum buttons 20, bottom buttons 26) and labels (18) are top-aligned against 22 px inputs; the tab control is only a 38 px header strip (TAB_HEIGHT) floating above the DSN name row and fields rather than enclosing a page (with the shipped single Connection group it reads as a stray bar); the bottom status line is top-aligned 4 px below the button row instead of centered; "List..." uses three ASCII dots.

### Owner deliverables (2026-12-20), verbatim

> Deliver:
> 1. A visual/layout pass on the Win32 dialog in sdk/src/setup_engine/dialog.rs:
>    - Handle WM_CTLCOLORSTATIC (and any needed brush handling) so labels and status text render transparently on the dialog background with no gray boxes, including disabled labels; keep text legible in normal and disabled states.
>    - Replace the fixed 170 px label column with a content-aware/compact label column (measure labels with the dialog font plus a small gap, or right-align labels against the input column) applied consistently to the name row and field rows; keep inputs aligned across rows.
>    - Make the vertical layout content-driven so the enumeration band sits directly below the field content (or size the window to its content) with no large empty gap between the last field and the Databases/Schemas band; keep scrolling for tall schemas.
>    - Give the Databases/Schemas list boxes a multi-row height (for example 4-6 visible rows, integral height, scrollable) and size COMBOBOX drop-downs so the dropped list shows multiple items; reserve band height accordingly.
>    - Stop showing the idle/success "N listed" status line. Keep inline feedback for enumeration failures (SQLSTATE/message), the truncation "more exist" note, and the Unsupported state (disabled control/note). Update DialogModel::enumeration_status_text() and/or the adapter display rule while keeping the frozen seam tests meaningful; amend the phase-6 spec text that says the adapter shows enumeration_status_text() inline and update the test asserting "No list requested." if the model string changes.
>    - Fix the clipped status text: the Test/enumeration status is a single-line 18 px STATIC (dialog.rs:1820-1824, 2098-2105) only ~384 px wide when Test is visible, so long messages such as "Connection failed: the launched sidecar did not become ready after 3 attempts: ..." are cut off mid-sentence. Replace it with a display that shows the complete text inline (multi-line wrapped STATIC sized to its content, or a scrollable read-only multiline area / expandable details), including validation problems appended by show_test_status (dialog.rs:2563-2582) and the longer multi-line launch-failure diagnostics from the launch-failure-diagnostics task; keep the non-modal inline behavior required by docs/test-specs/phase-6/setup-test-button.md.
>    - Normalize the remaining visual details: checkbox next to its label (or label carried on the checkbox), consistent border/edge treatment and heights across EDIT/COMBOBOX/LISTBOX/buttons, vertically centered labels and status, tab control presenting a proper page (or hidden/omitted for a single group), and "List…" wording.
> 2. Preserve every existing behavior and seam: no enumerate probe on render; one probe per List click; failed lists inline and retryable; Unsupported disables only that scope; secrets never appear in status text; scrolling, tab switching, focus/tab navigation, Esc/Enter/Cancel/Test, disabled fields, DSN name modes, and the provider loop unchanged; no schema/proto/wire/installer change.
> 3. Tests: keep all existing dialog tests passing; add focused tests for the new geometry and status-display rules (prefer window-free helpers; if the headless Win32 seam can assert a control rect or visibility, use it). The tester owns docs/test-specs/phase-6/setup-dialog-layout-polish.md (fixture commit first) and amends the phase-6 specs where behavior text changes.
> 4. Visual verification: build the setup DLL and check the dialog in ODBC Administrator (Configure/Test on a DSN) to confirm the gray boxes, spacing, multi-row lists, status noise, and alignment are fixed; record the manual check in the PR.

### ADR 0005 §11 (testability), verbatim

> - The generic dialog keeps all logic outside the window procedure; a headless scripted mode covers it in CI. No UI automation; one manual smoke through the 64-bit `odbcad32.exe`.

### Existing frozen contracts this spec amends

Verbatim from `docs/test-specs/phase-6/schema-enumeration.md` (current text):

> - The Win32 adapter renders one `List…` control per offered scope, disables it when `!enumeration_available(scope)`, and shows `enumeration_status_text()` inline. Exact placement, labels, and which property a chosen name fills are the implementation slice's UI decision; only the model seam above is frozen.

Verbatim from `docs/test-specs/phase-6/setup-test-button.md` (current text):

> - Render `test_status_text()` and any `problems()` in a `STATIC` status area inline. No `MessageBoxW` for Test success, failure, or validation problems. The window stays open and the same button remains enabled.

Verbatim from `docs/test-specs/phase-6/setup-configdsn-dialog.md` (current text):

> Exact pixel layout, fonts, and control ids are the coder's choice.

Verbatim from `docs/test-specs/phase-6/setup-dialog-property-controls.md` (current text):

> Every field also gets a `STATIC` label and, when `help` is present, a `STATIC` help line.

The last sentence is reconciled below with the 2026-12-08 amendment in
`setup-configdsn-dialog.md` (help text is not rendered).

## Frozen contract

### 1. Gray label backgrounds

- The dialog window class uses `COLOR_BTNFACE` as its background brush (the
  system dialog face color), matching the tab control's page background (§7).
- `dispatch_message` handles `WM_CTLCOLORSTATIC` for every `STATIC` control
  (field labels, the name label, the enumeration scope labels, and the
  enumeration status area when it is a `STATIC`) and for the read-only status
  `EDIT` controls (the Test status area `STATUS_ID` and the enumeration status
  area `ENUM_STATUS_ID` when it is a read-only multiline `EDIT`, per §6):
  - For a `STATIC` control it returns a brush for the dialog background color
    (`GetSysColorBrush(COLOR_BTNFACE)` or an equivalent solid brush) so the
    control paints no white box on the gray dialog or tab page.
  - For a read-only status `EDIT` control it returns a brush for the system
    window color (`GetSysColorBrush(COLOR_WINDOW)` or an equivalent solid
    brush), so the status text sits on a white field.
  - It sets the device context's background mode to `TRANSPARENT`
    (`SetBkMode(hdc, TRANSPARENT)`).
  - It sets the text color to `GetSysColor(COLOR_WINDOWTEXT)` for an enabled
    control and `GetSysColor(COLOR_GRAYTEXT)` for a disabled control, so text
    stays legible in both states.
- `dispatch_message` handles `WM_CTLCOLORBTN` for checkbox buttons the same way
  as a `STATIC` control (`COLOR_BTNFACE` dialog background brush, transparent
  background, legible text color), so a checkbox that carries its label paints
  on the dialog background. Push buttons keep the default button painting
  (`DefWindowProcW`).
- The returned brush is non-null and matches the control's background color: the
  dialog background and the `STATIC`/checkbox brush are the same `COLOR_BTNFACE`,
  so no white box appears around any label or checkbox on the dialog or the tab
  page, including disabled labels; the read-only status `EDIT` brush is
  `COLOR_WINDOW` (white).
- If the enumeration status area is implemented as a `STATIC` instead of a
  read-only `EDIT` (per §6's choice), it is a `STATIC` control and returns the
  `COLOR_BTNFACE` dialog background brush; the `COLOR_WINDOW` rule applies to
  the read-only status `EDIT` controls.

### 2. Label column

- The fixed `LABEL_WIDTH = 170` is removed. The label column is content-aware:
  - A window-free helper computes the label column width from the measured pixel
    widths of the labels: `label_column_width(measured: &[i32]) -> i32` returns
    `max(measured).max(0).max(MIN_LABEL_WIDTH)`, where `MIN_LABEL_WIDTH = 40`
    (the coder may choose a different floor only if it is at least 24 px; the
    frozen value is 40).
  - The measured labels are the name label (`"Data source name"`) when the name
    row is present and the active tab's non-bool field labels. Bool fields carry
    their label on the checkbox (see §7) and do not contribute to the label
    column.
  - Labels are measured with the dialog font (the same `ui_font()` font applied
    to the controls) using `GetTextExtentPoint32W` or `DrawTextW` with
    `DT_CALCRECT | DT_SINGLELINE`.
  - `LABEL_GAP = 8` is the gap between the label column and the input column.
  - The input column x is `MARGIN + label_column_width + LABEL_GAP` for the name
    row and every field row. The input width is
    `width - 2 * MARGIN - label_column_width - LABEL_GAP - SCROLL_WIDTH` (the
    scrollbar width is reserved as today).
  - Labels are right-aligned (`SS_RIGHT`) within the label column, so every
    label's text ends `LABEL_GAP` pixels left of the input column and the input
    column is identical across the name row and all field rows.
  - The label column is recomputed when the active tab changes (the active tab's
    labels change).
- The name row and field rows use the same label column width and input column
  x; inputs stay aligned across rows.

### 3. Vertical layout

- The layout is content-driven; the fixed `WINDOW_HEIGHT = 560` is removed.
- The model's `DialogModel::layout()` contract is unchanged (`PADDING = 8`,
  `ROW_HEIGHT = 28`, `content = padding + rows + padding`; existing tests keep
  passing). The adapter uses `layout().1` as the active tab's field content
  height.
- The field page height is `min(content_height, MAX_FIELD_PAGE_HEIGHT)`, where
  `MAX_FIELD_PAGE_HEIGHT` is a constant between `4 * ROW_HEIGHT` and
  `10 * ROW_HEIGHT` inclusive (the coder chooses the exact value; for example
  240 px). When `content_height > MAX_FIELD_PAGE_HEIGHT`, the field area scrolls
  (the vertical scrollbar is visible and `set_scroll_offset`/`scroll_by` clamp
  to `content - page`); otherwise the scrollbar is hidden and the field page
  equals the content height.
- The tab control reserves height only when the schema has more than one group
  (see §7): `tab_height = if tabs.len() > 1 { TAB_HEIGHT } else { 0 }`. The page
  content top is `MARGIN + tab_height + if tab_height > 0 { MARGIN } else { 0 }`.
- The name row (when present) is at the page content top with height
  `NAME_HEIGHT`; the field page starts below it.
- The enumeration band (when the dialog has enumeration controls, i.e.
  `test_visible()`) is placed directly below the field page:
  `enum_top = field_top + field_page + SECTION_GAP`, where `SECTION_GAP = MARGIN`.
  There is no fixed bottom pinning and no large empty gap between the last field
  and the enumeration band; the gap between the field content and the band is at
  most `SECTION_GAP` plus the field content's bottom padding.
- The enumeration band height is computed from its content: the enumeration
  status area (only when its text is non-empty; see §5) plus one row per scope
  (`ENUMERATE_SCOPES.len()`) at the multi-row list height (§4), plus
  `SECTION_GAP` between rows. The band reserves the list height, not a
  single-line row.
- The Test status area is a full-width row below the enumeration band (or below
  the field page when there is no enumeration band):
  `status_top = (if enum present { enum_top + enum_band_height + SECTION_GAP }
  else { field_top + field_page + SECTION_GAP })`. Its height is the wrapped
  height of its complete text (§6), clamped to
  `[one_line_height, MAX_STATUS_HEIGHT]`.
- The button row is below the status area:
  `button_y = status_top + status_height + SECTION_GAP`. The window client
  height is `button_y + CONTROL_HEIGHT + MARGIN` (content-driven). The window is
  created with this client height (using `AdjustWindowRectEx` or equivalent to
  convert to the window rect) and resized to the new content height when the
  active tab changes.
- The window is not a fixed 560 px: for the shipped schema (five fields, one
  group) the client height is the sum of the sections above, and a schema with
  fewer fields produces a shorter window; a schema with more fields grows up to
  the field-page cap and then scrolls.
- Scrolling is preserved: the scrollbar range is `0..=max(0, content - page)`,
  the wheel/PgUp/PgDn/scrollbar messages use the model's clamped offset, and
  off-page controls are parked offscreen without being hidden (existing
  behavior).

### 4. Lists and combos

- Each per-scope `LISTBOX`:
  - Shows multiple rows: `LIST_VISIBLE_ROWS` is between 4 and 6 inclusive (the
    coder chooses; for example 5). The list height is
    `LIST_VISIBLE_ROWS * item_height + 2 * border` (integral height; the coder
    may let the list control compute the integral height from the requested
    rows).
  - Does not set `LBS_NOINTEGRALHEIGHT` (integral height is enabled).
  - Sets `WS_VSCROLL` and `WS_BORDER` (consistent edge treatment, §7), and is
    scrollable when it has more items than visible rows.
  - The enumeration band height reserves the list height for every scope.
- Each enum `COMBOBOX` (`CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_BORDER |
  WS_TABSTOP`):
  - The drop-down shows multiple items: `COMBO_VISIBLE_ITEMS` is between 4 and 8
    inclusive (the coder chooses; for example 6). The combo window height is
    `closed_height + COMBO_VISIBLE_ITEMS * item_height`, where `closed_height`
    is the closed combo height (`CONTROL_HEIGHT`, §7) and `item_height` is the
    combo item height (`CB_GETITEMHEIGHT` with index 0). The closed combo height
    is `CONTROL_HEIGHT`.
  - The drop-down is scrollable when it has more items than visible items.
- The list and combo heights are computed with the dialog font; the tests use
  `LB_GETITEMHEIGHT` / `CB_GETITEMHEIGHT` to assert the visible-row counts.

### 5. Enumeration status contract

`DialogModel::enumeration_status_text()` is frozen exactly as follows (all
results pass through `redact_secrets`, replacing every secret value with `***`;
`scope_label(Databases) = "Databases"`, `scope_label(Schemas) = "Schemas"`):

| `EnumerationStatus` | `enumeration_status_text()` |
|---|---|
| `Idle` | `""` (empty string) |
| `Listed { scope, names, truncated: false }` | `""` (empty string; no count and no "listed" text) |
| `Listed { scope, names, truncated: true }` | `format!("{}: more exist.", scope_label(scope))` (for example `"Databases: more exist."`) |
| `Unsupported { scope }` | `format!("{} list is not available.", scope_label(scope))` (for example `"Databases list is not available."`) |
| `Failed { scope, sql_state: Some(state), message }` | `format!("{} list failed ({state}): {message}", scope_label(scope))` |
| `Failed { scope, sql_state: None, message }` | `format!("{} list failed: {message}", scope_label(scope))` |

- The idle and complete-list states are silent: no "No list requested." and no
  "N listed" status line.
- The truncation note, the Unsupported note, and the Failed text (SQLSTATE and
  message) remain inline.
- Adapter display rule: the enumeration status control is visible if and only
  if `enumeration_status_text()` is non-empty. When the text is empty, the
  control is hidden (`ShowWindow(SW_HIDE)`) and reserves no vertical space in
  the enumeration band. When the text is non-empty, the control is shown inline
  with the complete text using the multi-line display rule in §6, and the band
  reserves its height.
- The existing test `dialog_render_sends_no_enumerate` currently asserts
  `model.enumeration_status_text() == "No list requested."`; its new expectation
  is `""` (empty), and it additionally asserts that the adapter hides the
  enumeration status control on render. The test name stays
  `dialog_render_sends_no_enumerate`.
- The existing tests `truncated_list_notes_more_exist` (asserts the text
  contains `"more exist"`), `failed_enumeration_is_inline_and_keeps_values`
  (asserts the text contains the SQLSTATE), and
  `status_text_never_contains_a_value_or_secret` (asserts no secret or value
  appears) remain valid with the exact strings above.

### 6. Status text display (complete inline text)

- Both the Test status area (`STATUS_ID`) and the enumeration status area
  (`ENUM_STATUS_ID`) are multi-line, word-wrapped, read-only displays. The coder
  may implement each as a `STATIC` with `SS_LEFT | SS_NOREPREFIX` (word-wrapped
  when the rect is tall enough) or a read-only multiline `EDIT`
  (`ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL`); the exact control class is
  the coder's choice, but the observable rules below are frozen. A read-only
  status `EDIT` keeps the `COLOR_WINDOW` (white) background (§1); a status
  `STATIC` uses the `COLOR_BTNFACE` dialog background (§1).
- Complete text:
  - The Test status area's text is `test_status_text()` followed by each
    `problems()` message on its own line: if the status text is non-empty, append
    `\n` before each problem message; if it is empty, the first problem starts
    the text. The complete text is in the control (no truncation).
  - The enumeration status area's text is `enumeration_status_text()` (complete).
  - The launch-failure-diagnostics multi-line text (for example
    `"Connection failed: the launched sidecar did not become ready after 3
    attempts (exit code 2); stderr:\n--launch-material-stdin requires a value"`)
    is shown completely, including the newline and the stderr tail.
- Wrapping and sizing:
  - The control is word-wrapped to its width using the dialog font. The layout
    computes the wrapped height (for example with `DrawTextW` and
    `DT_CALCRECT | DT_WORDBREAK`, or an equivalent measurement) and sizes the
    control to `min(needed_height, MAX_STATUS_HEIGHT)`, with a minimum of one
    line height.
  - `MAX_STATUS_HEIGHT` is between 4 and 8 lines of the dialog font inclusive
    (the coder chooses the exact value). When `needed_height > MAX_STATUS_HEIGHT`,
    the control is vertically scrollable (for example a read-only multiline
    `EDIT` with `WS_VSCROLL`/`ES_AUTOVSCROLL`; a `STATIC` that cannot scroll must
    use a scrollable read-only multiline control instead) and the full text
    remains in the control and is reachable by scrolling.
  - The status area is a full-width row above the button row (not beside the
    buttons), so long text has the full dialog width to wrap. The window height
    grows to fit the status area up to `MAX_STATUS_HEIGHT`; the status area does
    not overlap the enumeration band or the button row.
- Non-modal inline behavior is preserved: no `MessageBoxW` for Test success,
  failure, or validation problems; the dialog stays open; the Test button
  remains enabled; the terminal/Cancel behavior is unchanged.
- Vertical centering: the status control is vertically centered within its
  reserved status row (the control's vertical center equals the row's vertical
  center); the status row is above the button row.

### 7. Remaining visual details

- **Checkbox label.** A bool field renders as a `BUTTON` with
  `BS_AUTOCHECKBOX | WS_TABSTOP` whose button text is the field label (including
  the required ` *` marker when required). No separate `STATIC` label is created
  for a bool field; the checkbox is placed at the input column x
  (`MARGIN + label_column_width + LABEL_GAP`) with height `CONTROL_HEIGHT`. A
  disabled bool field disables the checkbox. The checkbox paints on the
  `COLOR_BTNFACE` dialog background via `WM_CTLCOLORBTN` (§1).
- **Consistent edge treatment and heights.**
  - `CONTROL_HEIGHT` is one height shared by `EDIT` inputs, the closed
    `COMBOBOX`, push buttons (terminal, Cancel, Test, and each `List…` button),
    and checkboxes (the coder chooses the value; for example 24 px).
  - `EDIT`, `COMBOBOX`, and `LISTBOX` all use `WS_BORDER` and do not use
    `WS_EX_CLIENTEDGE` (the `child()` helper no longer adds `WS_EX_CLIENTEDGE`
    to `EDIT`). Buttons use the standard push-button edge. The existing
    `control_style` contract (`WS_BORDER | ES_AUTOHSCROLL`, plus `ES_PASSWORD`
    for Password, no `ES_NUMBER`) is unchanged, so
    `int_edit_style_allows_a_leading_minus` keeps passing.
  - The `List…` buttons and the bottom buttons share `CONTROL_HEIGHT`.
- **Vertical centering.** Each field label is vertically centered against its
  input control (the label's vertical center equals the input's vertical center;
  for example the label rect has the input's height with `SS_CENTERIMAGE`, or the
  label is positioned at the vertical center of the row). The status control is
  vertically centered in its status row (§6).
- **Tab control.** When the schema has exactly one group (including the shipped
  schema), the tab control is hidden (`ShowWindow(tab, SW_HIDE)`) and reserves
  no height; the name row and fields start at the top margin with no stray
  header bar. When the schema has more than one group, the tab control is
  visible and presents a proper page: its rect encloses the page area (the name
  row and the field page are laid out inside the tab control's display
  rectangle, below the tab header), and switching tabs rebuilds the fields and
  resizes the window to the new content height. The tab control's page
  background matches the dialog background (`COLOR_BTNFACE`): the dialog window
  class background brush is `COLOR_BTNFACE` (§1), the same color the
  `SysTabControl32` paints its page area, and the `STATIC` labels and checkboxes
  on the tab page return the same `COLOR_BTNFACE` brush via
  `WM_CTLCOLORSTATIC`/`WM_CTLCOLORBTN`, so no white label/checkbox boxes appear
  on the tab page. The read-only status `EDIT`s keep `COLOR_WINDOW` (white)
  (§1).
- **"List…" wording.** The per-scope list button text is `"List\u{2026}"`
  (`List…`, U+2026 HORIZONTAL ELLIPSIS), not `"List..."` (three ASCII dots).

### 8. Preserved behavior and seams

All existing behavior and seams are unchanged; the existing dialog tests keep
passing (except the `dialog_render_sends_no_enumerate` status-text assertion,
updated per §5):

- No enumerate probe on render; one probe per `List…` click; zero probes after
  `Unsupported` for that scope.
- Failed lists are inline and retryable; `Unsupported` disables only that scope;
  the other scope stays available.
- Secrets never appear in status text (Test or enumeration); `redact_secrets`
  still applies.
- Scrolling, tab switching, focus/Tab navigation, Esc/Enter/Cancel/Test,
  disabled fields, DSN name modes (editable/read-only/absent), and the provider
  loop are unchanged.
- No schema, proto, wire, installer, or baseline change;
  `config/setup-schema.json`, the provider exchange, the enumeration service,
  and the installer WiX UI are untouched.
- No sidecar is spawned on render; Test still spawns one environment per click
  and frees it; the injected tester/enumerator seams are unchanged.

## Test contract

The coder adds the following focused tests in `sdk/src/setup_engine/dialog.rs`
(`#[cfg(test)]`). Window-free helpers are preferred; where a control rect,
style, visibility, or text is asserted, the test uses the headless Win32 seam
(the existing `set_headless(true)` path, or a test-only inspection hook invoked
after `init_ui`/`relayout` with the live `HWND` and `DialogState`; no visible
window and no UI automation). All existing dialog tests keep passing, with the
one updated assertion named in §5.

| Test | Proves |
|---|---|
| `static_labels_paint_on_the_dialog_background` | Headless seam: the dialog class background brush is `COLOR_BTNFACE`; `WM_CTLCOLORSTATIC` for an enabled and a disabled `STATIC` returns a non-null brush matching the dialog background color (`COLOR_BTNFACE`), sets the DC background mode to `TRANSPARENT`, and sets the text color to `COLOR_WINDOWTEXT` (enabled) or `COLOR_GRAYTEXT` (disabled); `WM_CTLCOLORBTN` for a checkbox returns the same `COLOR_BTNFACE` brush; `WM_CTLCOLORSTATIC` for the read-only status `EDIT` returns a non-null `COLOR_WINDOW` brush (white) with the same text-color and background-mode rules; push buttons keep default painting. |
| `tab_page_background_matches_the_dialog_background` | Headless seam: for a multi-group schema the dialog class background brush color equals the tab control's page color (`COLOR_BTNFACE`); `WM_CTLCOLORSTATIC` for a label on the tab page and `WM_CTLCOLORBTN` for a checkbox on the tab page return the same `COLOR_BTNFACE` brush, so the tab page has no white label/checkbox boxes; the read-only status `EDIT` still returns `COLOR_WINDOW`. |
| `label_column_width_is_content_aware` | Window-free helper: `label_column_width` returns the widest measured label (floored at `MIN_LABEL_WIDTH`), not the fixed 170 px; empty/all-zero input returns the floor; the shipped schema's labels produce a column narrower than the old 170 px. |
| `label_column_is_shared_by_name_and_field_rows` | Headless seam: the name edit and every field input have the same left x = `MARGIN + label_column_width + LABEL_GAP`; labels are right-aligned (`SS_RIGHT`) and their right edge is `LABEL_GAP` left of the input column; the input column is recomputed on tab switch. |
| `layout_has_no_gap_between_fields_and_enumeration_band` | Headless seam: for the shipped schema the enumeration band top is `field_top + field_page + SECTION_GAP` (no large empty gap); the window client height is content-driven (not the fixed 560 px) and a schema with fewer fields produces a shorter window; the scrollbar is hidden when the content fits. |
| `tall_schema_scrolls_with_content_driven_layout` | Headless seam: a schema with many fields (for example 20) caps the field page at `MAX_FIELD_PAGE_HEIGHT` (between 4 and 10 rows), shows the vertical scrollbar, clamps scrolling to `content - page`, and places the enumeration band directly below the field page without overlap. |
| `list_boxes_show_multiple_rows_and_scroll` | Headless seam: each per-scope `LISTBOX` has height for 4-6 visible rows (`LB_GETITEMHEIGHT`), does not set `LBS_NOINTEGRALHEIGHT`, sets `WS_VSCROLL` and `WS_BORDER`, and the enumeration band reserves the list height; the lists do not overlap the status area or the buttons. |
| `combo_dropdown_shows_multiple_items` | Headless seam: an enum field's `COMBOBOX` drop-down list height (`CB_GETDROPPEDCONTROLRECT`; `GetWindowRect` on a `CBS_DROPDOWNLIST` combo reports only the closed height) is at least `closed_height + 4 * item_height`, so the drop-down shows multiple items; the closed height is `CONTROL_HEIGHT` (`CB_GETITEMHEIGHT` with `wParam = -1`). |
| `enumeration_status_text_is_silent_for_idle_and_complete_lists` | Window-free model test: exact strings for `Idle` (`""`), `Listed { truncated: false }` (`""`), `Listed { truncated: true }` (`"<Scope>: more exist."`), `Unsupported` (`"<Scope> list is not available."`), and `Failed` with and without SQLSTATE; secrets are redacted. |
| `enumeration_status_control_hides_when_text_is_empty` | Headless seam: on render (`Idle`) and after a complete list (`Listed { truncated: false }`) the enumeration status control is hidden and reserves no height; after a truncated list, a failure, or `Unsupported` it is visible with the complete text. |
| `dialog_render_sends_no_enumerate` (updated) | Existing test: no enumerator call on render; both scopes available; `enumeration_status_text()` is `""` (was `"No list requested."`); the adapter hides the enumeration status control. |
| `status_area_shows_the_complete_long_failure_text` | Headless seam: a scripted `TestOutcome::Failed` with the multi-line launch-failure text (including `\n` and the stderr tail) puts the complete text in the Test status control; the control is multi-line/wrapped, its height is at least the wrapped height up to `MAX_STATUS_HEIGHT`, and it is scrollable when the text exceeds the maximum; no `MessageBoxW` is shown and the dialog stays open. |
| `status_area_shows_validation_problems_inline` | Headless seam: invalid values on Test put `test_status_text()` and each problem message on its own line in the Test status control (complete text); no `MessageBoxW`; the dialog stays open and the Test button remains enabled. |
| `status_area_grows_for_long_text_and_scrolls_past_the_max` | Headless seam: a short status keeps the status row at one line; a long multi-line status grows the status row and the window height up to `MAX_STATUS_HEIGHT`, then the control is vertically scrollable with the full text present; the status row is above the button row and does not overlap the enumeration band or the buttons; the status control is vertically centered in its row. |
| `controls_share_height_and_edge_treatment` | Headless seam: `EDIT`, closed `COMBOBOX`, and push buttons have the same height (`CONTROL_HEIGHT`); `EDIT`, `COMBOBOX`, and `LISTBOX` have `WS_BORDER` and no `WS_EX_CLIENTEDGE`; field labels are vertically centered against their inputs. |
| `checkbox_carries_its_label_next_to_the_input_column` | Headless seam: a bool field renders as a `BS_AUTOCHECKBOX` whose text is the field label, placed at the input column x, with no separate `STATIC` label; a disabled bool field disables the checkbox. |
| `single_group_hides_the_tab_control_and_multi_group_shows_a_page` | Headless seam: for the shipped single-group schema the tab control is hidden and the name row/fields start at the top margin; for a two-group schema the tab control is visible and its rect encloses the page area (name row and fields inside its display rectangle); switching tabs resizes the window to the new content height. |
| `list_button_uses_the_ellipsis_character` | Headless seam: each `List…` button's text is `"List\u{2026}"` (U+2026), not `"List..."`. |

The existing tests `list_action_passes_current_values_and_scope`,
`enumerated_names_populate_without_touching_validation`,
`unsupported_disables_the_list_control`,
`failed_enumeration_is_inline_and_keeps_values`,
`truncated_list_notes_more_exist`,
`status_text_never_contains_a_value_or_secret`,
`save_after_enumeration_is_unchanged`, and the Test-button, control-mapping,
layout, scrolling, and headless seam tests remain and keep passing.

## Scenarios

- `static_labels_paint_on_the_dialog_background` - STATIC labels and checkboxes render transparently on the `COLOR_BTNFACE` dialog background with no white boxes, including disabled labels; the read-only status EDIT stays `COLOR_WINDOW` (white); text stays legible.
- `tab_page_background_matches_the_dialog_background` - the dialog background and the multi-group tab page share `COLOR_BTNFACE`; labels and checkboxes on the tab page paint with the same brush (no white boxes); the status EDIT stays white.
- `label_column_width_is_content_aware` - the label column is the widest measured label (floored) plus a small gap, not the fixed 170 px.
- `label_column_is_shared_by_name_and_field_rows` - the name row and field rows share the same input column; labels are right-aligned; inputs stay aligned.
- `layout_has_no_gap_between_fields_and_enumeration_band` - the enumeration band sits directly below the field content; the window is content-driven; no dead gap.
- `tall_schema_scrolls_with_content_driven_layout` - tall schemas cap the field page and scroll; the scrollbar and clamping are preserved.
- `list_boxes_show_multiple_rows_and_scroll` - each per-scope LISTBOX shows 4-6 rows, integral height, scrollable; the band reserves the height.
- `combo_dropdown_shows_multiple_items` - enum COMBOBOX drop-downs show multiple items.
- `enumeration_status_text_is_silent_for_idle_and_complete_lists` - exact status text contract for Idle, Listed false, Listed true, Unsupported, and Failed.
- `enumeration_status_control_hides_when_text_is_empty` - the adapter hides the enumeration status control when the text is empty and shows it with the complete text otherwise.
- `dialog_render_sends_no_enumerate` (updated) - no probe on render; Idle status text is empty; the enumeration status control is hidden.
- `status_area_shows_the_complete_long_failure_text` - the Test status area shows the complete multi-line launch-failure text inline, wrapped, sized to content, scrollable past the max.
- `status_area_shows_validation_problems_inline` - validation problems are appended inline on their own lines; no message box; dialog stays open.
- `status_area_grows_for_long_text_and_scrolls_past_the_max` - the status area grows with the text up to the max, then scrolls; the window height is content-driven; no overlap with the buttons.
- `controls_share_height_and_edge_treatment` - EDIT/COMBOBOX/LISTBOX/buttons share height and edge treatment; labels and status are vertically centered.
- `checkbox_carries_its_label_next_to_the_input_column` - bool fields carry their label on the checkbox at the input column; no separate STATIC label.
- `single_group_hides_the_tab_control_and_multi_group_shows_a_page` - single-group hides the tab control; multi-group shows a proper page enclosing the content.
- `list_button_uses_the_ellipsis_character` - the List button text is `List…` (U+2026).

## Expected outcomes

| Scenario | Exercised by | Expected outcome |
|---|---|---|
| `static_labels_paint_on_the_dialog_background` | headless Win32 seam (`WM_CTLCOLORSTATIC`/`WM_CTLCOLORBTN`) | dialog class brush is `COLOR_BTNFACE`; STATIC and checkbox brush is `COLOR_BTNFACE`; read-only status EDIT brush is `COLOR_WINDOW`; DC background mode is `TRANSPARENT`; enabled text is `COLOR_WINDOWTEXT`, disabled text is `COLOR_GRAYTEXT`; no white box. |
| `tab_page_background_matches_the_dialog_background` | headless seam | dialog class brush color equals the tab control's page color (`COLOR_BTNFACE`); tab-page label and checkbox brushes are `COLOR_BTNFACE` (no white boxes); status EDIT brush is `COLOR_WINDOW`. |
| `label_column_width_is_content_aware` | window-free helper | width = max measured label (floored at `MIN_LABEL_WIDTH`); empty input returns the floor; shipped labels are narrower than 170 px. |
| `label_column_is_shared_by_name_and_field_rows` | headless seam | name edit and field inputs share `x = MARGIN + label_column_width + LABEL_GAP`; labels are `SS_RIGHT`; gap is `LABEL_GAP`. |
| `layout_has_no_gap_between_fields_and_enumeration_band` | headless seam | `enum_top = field_top + field_page + SECTION_GAP`; window client height is content-driven; scrollbar hidden when content fits. |
| `tall_schema_scrolls_with_content_driven_layout` | headless seam | field page capped at `MAX_FIELD_PAGE_HEIGHT` (4-10 rows); scrollbar visible; scroll clamps to `content - page`; band below the field page. |
| `list_boxes_show_multiple_rows_and_scroll` | headless seam | list height is 4-6 item heights; no `LBS_NOINTEGRALHEIGHT`; `WS_VSCROLL` and `WS_BORDER`; band reserves the height. |
| `combo_dropdown_shows_multiple_items` | headless seam | drop-down list height (`CB_GETDROPPEDCONTROLRECT`) >= closed height + 4 item heights; closed height is `CONTROL_HEIGHT` (`CB_GETITEMHEIGHT(-1)`). |
| `enumeration_status_text_is_silent_for_idle_and_complete_lists` | model unit test | exact strings per §5; secrets redacted. |
| `enumeration_status_control_hides_when_text_is_empty` | headless seam | hidden for Idle and complete lists; visible with complete text for truncated/failed/unsupported. |
| `dialog_render_sends_no_enumerate` (updated) | model + headless seam | zero enumerator calls; status text `""`; enumeration status control hidden. |
| `status_area_shows_the_complete_long_failure_text` | headless seam | complete multi-line text in the control; wrapped; height up to `MAX_STATUS_HEIGHT`; scrollable past the max; no message box; dialog open. |
| `status_area_shows_validation_problems_inline` | headless seam | status text plus each problem on its own line; no message box; dialog open; Test enabled. |
| `status_area_grows_for_long_text_and_scrolls_past_the_max` | headless seam | status row grows up to `MAX_STATUS_HEIGHT`, then scrolls; window height content-driven; no overlap; vertically centered. |
| `controls_share_height_and_edge_treatment` | headless seam | EDIT/COMBOBOX/buttons share `CONTROL_HEIGHT`; EDIT/COMBOBOX/LISTBOX use `WS_BORDER` and no `WS_EX_CLIENTEDGE`; labels vertically centered. |
| `checkbox_carries_its_label_next_to_the_input_column` | headless seam | checkbox text is the field label; left x is the input column; no separate STATIC label; disabled state propagates. |
| `single_group_hides_the_tab_control_and_multi_group_shows_a_page` | headless seam | single group: tab hidden, content starts at the top margin; multi-group: tab visible, rect encloses the page; tab switch resizes. |
| `list_button_uses_the_ellipsis_character` | headless seam | button text is `"List\u{2026}"`. |

## Replay plan

- Not applicable. There is no capture and no ODBC entrypoint; no SQL Server
  scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`, no baseline, no
  `PENDING_REPLAY`, and no `tools/sqlserver-baseline` or `test-data/expected`
  change.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: every scenario is a host-internal unit test or headless Win32
  seam test; none is `replay == "flex"` or `portability == "portable"`.
- Assertions: direct Rust assertions on the model and window-free helpers, and
  headless Win32 seam assertions on control rects, styles, visibility, and text;
  no UI automation (ADR 0005 §11).

## Manual visual verification (not CI)

Build the setup DLL and check the dialog in 64-bit ODBC Administrator:

1. Run `.\scripts\build-sdk.ps1` and register the driver/setup DLL and a DSN
   (or use the existing registration).
2. Open 64-bit `%SystemRoot%\System32\odbcad32.exe`, select the DSN, and click
   **Configure**.
3. Confirm: the dialog background and the tab page background match (both the
   system dialog face color, `COLOR_BTNFACE`), with no white boxes behind any
   label or checkbox on the dialog or the tab page (including disabled labels);
   the read-only status EDIT stays white (`COLOR_WINDOW`); the label column is
   compact and the inputs are aligned across the name row and field rows; there
   is no large empty gap between the last field and the Databases/Schemas band;
   the Databases/Schemas lists show multiple rows and scroll; the enum drop-down
   (if the schema declares one) shows multiple items; no "No list requested." or
   "N listed" status line appears; the Test status area shows the complete text
   (including a long launch-failure message) without clipping; the checkbox sits
   next to its label; control heights and edges are consistent; labels and
   status are vertically centered; the single-group schema shows no stray tab
   header; the List button reads `List…`.
4. Click **Test** on the DSN and confirm the complete inline result (success or
   failure) is readable and the dialog stays open.
5. Record the manual check in the PR. No UI automation.

## Conflicts / pending

- No reference/capture conflict: the Microsoft ODBC Programmer's Reference is
  silent on dialog layout; the setup dialog is driver-defined (ADR 0005,
  `docs/archive/setup-dialog-plan.md`), and the owner feedback (2026-12-20) and the
  frozen phase-6 specs govern. No `docs/archive/deferred.md` entry is needed.
- Spec reconciliation: `setup-dialog-property-controls.md` said "Every field
  also gets a `STATIC` label and, when `help` is present, a `STATIC` help line."
  This is reconciled with the 2026-12-08 amendment in
  `setup-configdsn-dialog.md` (help text is not rendered) and with the bool
  checkbox carrying its label; the amended text is in that spec.
- Spec reconciliation: `setup-configdsn-dialog.md` Amendment 2026-12-20
  ("Label backgrounds") froze `COLOR_WINDOW` as the dialog background; it is
  reconciled to `COLOR_BTNFACE` with the read-only status `EDIT` keeping
  `COLOR_WINDOW`, matching §1 and §7 of this spec.
- The existing `dialog_render_sends_no_enumerate` assertion changes from
  `"No list requested."` to `""` per §5; the test name is unchanged.
