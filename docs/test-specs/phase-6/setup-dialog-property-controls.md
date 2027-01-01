# Setup dialog: property input controls (Phase 6, tasks `6-setup-dialog-property-controls`, `6-setup-numeric-input`, and `6-setup-secret-enum`)

Scope: the schema-to-control path of the generic Win32 setup dialog. The task
goal is that every property the setup schema declares renders as the correct
input control (text, masked secret, numeric, boolean; plus enum), wired to the
existing model edit, validation, and DSN write. This revision fixes numeric
input: an `int` field no longer uses `ES_NUMBER`, so a leading minus can be
typed, and submit-time `engine::validate_values` remains the sole numeric
authority. This revision also rejects `secret: true` on an `enum` property at
schema validation. This is host-only setup-UI code: there is no ODBC entrypoint
and no SQL Server oracle. This spec adds no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` entry, and touches no baseline or capture.
`tools/sqlserver-baseline` stays untouched.

Normative sources, in order: ADR 0005 §3–§5 and §8, the phase-2 deliverables in
`docs/archive/setup-dialog-plan.md`, the frozen dialog fixture
`docs/test-specs/phase-6/setup-configdsn-dialog.md` §A/§B (which pins the
mapping except for the Int style superseded below), and the Win32
control-style references for the concrete control styles. This spec freezes the
mapping and the shipped-schema requirement; it does not restate the dialog's
mode, confirmation, or provider contract.

## Reference

- `docs/adr/0005-dsn-setup-dialog.md` (local) §3, §4, §5, §8, Security
- `docs/archive/setup-dialog-plan.md` (local) Phase 2 deliverables
- `docs/test-specs/phase-6/setup-configdsn-dialog.md` (local, frozen) §A.2, §B
- https://learn.microsoft.com/en-us/windows/win32/controls/edit-control-styles
- https://learn.microsoft.com/en-us/windows/win32/controls/button-styles
- https://learn.microsoft.com/en-us/windows/win32/controls/combo-box-styles

## Reference digest

Verbatim from ADR 0005 §3 (declarative property schema):

> Connection properties are declared in a versioned JSON schema. Its path comes
> from the HKLM driver key value `SetupSchema`; a `driver.properties` key
> `setup.schema` is the development fallback. Each property has:
>
> `key`, `label`, `type` (`string`, `int`, `bool`, `path`, `password`, `enum`),
> `required`, `default`, `choices`, `secret`, `group`, `help`.
>
> Properties are grouped; each `group` becomes a tab (pagination is by tab, with
> vertical scrolling inside a tab). The schema is read and validated without
> spawning a sidecar, so the dialog works even when the implementation command is
> broken.

Verbatim from ADR 0005 §5 (mode matrix):

> | Mode | Name field | Prefill | Terminal action |
> |---|---|---|---|
> | DSN add | editable, validated when no DSN is supplied; read-only when the request supplies one | schema defaults | Save writes the DSN |
> | DSN configure | read-only | registry values | Save writes changes |
> | DSN remove | read-only | registry values | Confirm, then delete |
> | Connect prompt | read-only when the connection string supplies a DSN; absent otherwise | connection string + resolved DSN + defaults | Connect; never persists |

> Cancel in any mode writes nothing.

Verbatim from ADR 0005 §8 (persistence and scope):

> - Confirm overwrite/remove when a window handle is present.
> - Never write `PWD` or any schema property marked `secret`.

Verbatim from ADR 0005 Security:

> - Properties and secrets travel in stdin JSON, never in argv or the command
>   line; secrets are never logged, and secret fields are masked in the UI.
> - No secret persistence. `PWD` and `secret` properties are not written to the
>   registry.

Verbatim from `docs/archive/setup-dialog-plan.md` Phase 2 deliverables:

> - Generic Win32 dialog: tabs by group, scrolling, validation, masked secrets.

Verbatim from the frozen `setup-configdsn-dialog.md` §A.2 (fields):

> - `secret` is `Property::is_secret()` (declared `secret`, password type) or
>   a key equal to `PWD`, ASCII case-insensitively.
> - `choices` is `Property::choices` for an enum, empty otherwise.
> - `text` is the current value from the plan/edits; for a bool it is empty
>   and `checked` carries it. A bool value parses ASCII case-insensitively
>   as `true`/`false`; an unparseable value is displayed unchecked.

Verbatim from the frozen `setup-configdsn-dialog.md` §B (the Win32 adapter):

> - A tab control (comctl32) with one page per group; one standard control per
>   field: `EDIT` for string/path/int (integer fields use `ES_NUMBER`), `EDIT`
>   with `ES_PASSWORD` for a secret field, `BUTTON` with `BS_AUTOCHECKBOX` for
>   bool, `COMBOBOX` with `CBS_DROPDOWNLIST` for enum. Labels are `STATIC`.
> - A control change writes straight into the model (`set_text`, `set_checked`,
>   `set_choice`, `set_dsn`); the window procedure holds no state of its own
>   beyond the model pointer.

The parenthetical "(integer fields use `ES_NUMBER`)" in that frozen quote is
superseded by the numeric-input decision below; the rest of §B remains
normative.

**Amendment 2026-12-20 — layout and status polish.** Task
`setup-dialog-layout-polish` (frozen contract:
`docs/test-specs/phase-6/setup-dialog-layout-polish.md`) changes the control
mapping/geometry as follows: a bool field carries its label on the
`BS_AUTOCHECKBOX` (no separate `STATIC` label) and sits at the input column;
`EDIT`, `COMBOBOX`, and `LISTBOX` share `WS_BORDER` and no `WS_EX_CLIENTEDGE`;
`EDIT`, closed `COMBOBOX`, push buttons, and checkboxes share `CONTROL_HEIGHT`;
the label column is content-aware; the enum drop-down shows multiple items; the
status areas are multi-line wrapped complete text. The `control_style` contract
(`WS_BORDER | ES_AUTOHSCROLL`, plus `ES_PASSWORD` for Password, no `ES_NUMBER`)
is unchanged.

Verbatim from the edit-control styles page:

> | **ES\_AUTOHSCROLL** | Automatically scrolls text to the right by 10 characters when the user types a character at the end of the line. When the user presses the ENTER key, the control scrolls all text back to position zero. |
> | **ES\_NUMBER** | Allows only digits to be entered into the edit control. Note that, even with this set, it is still possible to paste non-digits into the edit control. To change this style after the control has been created, use SetWindowLong. To translate text that was entered into the edit control to an integer value, use the GetDlgItemInt function. To set the text of the edit control to the string representation of a specified integer, use the SetDlgItemInt function. ... |
> | **ES\_PASSWORD** | Displays an asterisk (\*) for each character typed into the edit control. This style is valid only for single-line edit controls. To change the characters that is displayed, or set or clear this style, use the EM\_SETPASSWORDCHAR message. |

Verbatim from the button-styles page:

> | **BS\_AUTOCHECKBOX** | Creates a button that is the same as a check box, except that the check state automatically toggles between checked and cleared each time the user selects the check box. |

Verbatim from the combo-box styles page:

> | **CBS\_DROPDOWNLIST** | Similar to CBS\_DROPDOWN, except that the edit control is replaced by a static text item that displays the current selection in the list box. |

Verbatim from `sdk/src/setup/schema.rs` (the declared types):

> ```rust
> pub enum PropertyType {
>     String,
>     Int,
>     Bool,
>     Path,
>     Password,
>     Enum,
> }
> ```

Verbatim current content of the shipped `config/setup-schema.json`:

> ```json
> {
>   "version": 1,
>   "groups": [
>     {
>       "name": "Connection",
>       "properties": [
>         { "key": "Server", "label": "Server", "type": "string", "default": "localhost", "help": "Host name or address of the server." },
>         { "key": "Port", "label": "Port", "type": "int", "default": 1433, "min": 1, "max": 65535 },
>         { "key": "Encrypt", "label": "Encrypt", "type": "bool", "default": false },
>         { "key": "UID", "label": "User", "type": "string" },
>         { "key": "PWD", "label": "Password", "type": "password", "help": "Never persisted." }
>       ]
>     }
>   ]
> }
> ```

Verbatim from `scripts/build-sdk.ps1` (how the shipped schema reaches a
registered driver):

> `config\setup-schema.json` ... `Copy-Item -Path $SetupSchemaSource -Destination $StagedSchema -Force`
> ... `"setup.schema=$StagedSchema"` ... `-SetupSchema $StagedSchema`

## Frozen contract

### Control mapping

`DialogModel::tabs()` already emits one `DialogTab` per schema group, in schema
order, with one `DialogField` per property in property order. The adapter's
`rebuild_fields` loops the active tab's fields and creates exactly one input per
field. The control kind is selected from the field, in this precedence:

| Field condition | Win32 control | Style |
|---|---|---|
| `kind == Bool` | `BUTTON` | `BS_AUTOCHECKBOX`; the field label is the button text (no separate `STATIC` label); `BM_SETCHECK(BST_CHECKED)` when `checked`, else cleared |
| `kind == Enum` | `COMBOBOX` | `CBS_DROPDOWNLIST \| CBS_HASSTRINGS \| WS_BORDER`; one `CB_ADDSTRING` per choice; `CB_SETCURSEL` to the choice equal to `text`, else no selection; drop-down shows multiple items (`setup-dialog-layout-polish.md` §4) |
| `kind == Int` | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL` (no `ES_NUMBER`; see "Numeric input") |
| `secret` (password type, `secret: true`, or key `PWD`) | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL \| ES_PASSWORD` |
| `kind` String or Path | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL` |

Every non-bool field gets a `STATIC` label; a bool field carries its label on
the checkbox. Help text is not rendered (per the 2026-12-08 amendment in
`setup-configdsn-dialog.md`), so no help `STATIC` is created. The label column
is content-aware and shared by the name row and field rows
(`setup-dialog-layout-polish.md` §2). `secret` takes precedence over the
plain-text style and never over the Bool/Enum branches; schema validation
rejects `secret` on Int, Bool, and Enum (`SchemaError::SecretNotAllowed`), so no
schema-valid property is both an Enum and secret. A password type is always
secret (`Property::is_secret()`).

The mapping must be pure and window-free in `sdk/src/setup/dialog.rs` (outside
the `win32` submodule) so unit tests pin it without creating a window: a
`ControlKind` value (`Text`, `Password`, `Number`, `Checkbox`, `Dropdown`),
`fn control_kind(field: &DialogField) -> ControlKind`, and a pure style selector
(for example `fn control_style(kind: ControlKind) -> u32`) that returns the
Win32 style bits for the edit kinds. The Win32 adapter must call both to choose
the class and styles. The coder freezes the exact names; this spec freezes the
behavior and the requirement that the adapter consume the tested functions.
`Number` is the semantic kind for an integer field; it is not a digit-only
style.

### Tabs, order, prefill

One tab per schema group in schema order; fields in property order. The dialog
opens on tab 0. Values come from the `DialogPlan` (schema defaults after
`complete`, registry values for configure, connection string for a prompt); a
bool value is checked when it parses as `true` case-insensitively. Switching
tabs syncs the current controls into the model, then rebuilds the new tab's
fields.

### Edit-to-model and persistence

A control change writes through `DialogModel::set_text` / `set_checked` /
`set_choice` / `set_dsn`; an undeclared key is a no-op, so the dialog can never
add an unknown property. Submit syncs every control, then calls
`DialogModel::try_submit`, which runs the shared `engine::validate_values` and
returns `DialogOutcome::Submit { dsn, values }` or stores the problems and
returns `None`. The engine persists `persistable_values(&values)` through
`OdbcIni::write_dsn`; `persistable_values` drops blank values, unknown keys,
`PWD`, and every `secret` property. Rendering the dialog spawns no sidecar.

### Numeric input

An `int` field renders as an unrestricted single-line `EDIT` with the
`WS_BORDER` and `ES_AUTOHSCROLL` styles, deliberately without `ES_NUMBER`.
Win32 `ES_NUMBER` allows only digits to be typed, so it blocks a leading minus
and cannot represent a schema with a negative `min`/`max`; it still permits
pasted non-digits. The control therefore accepts any text, and
`engine::validate_values` remains the sole numeric authority on submit: a value
that does not parse as an integer (for example a pasted `12x`) is `InvalidType`,
and a parsed value below `min` or above `max` (including a negative below a
negative `min`) is `OutOfBounds`. `DialogModel::try_submit` returns `None` with
the stored problems in either case, so `persistable_values` and `write_dsn`
never see the value.

No `EN_CHANGE` handler and no edit-control subclass is added. The reference
already makes the control's keystroke policy unfixable through styles
(`ES_NUMBER` still admits pasted non-digits), and a subclass would duplicate
the parse/bounds rules that `validate_values` owns, risking a UI that accepts a
value the engine persists differently. Submit-time validation is simpler, is
shared with the headless engine path, and is unit-testable without a window.

### Secret enum

Resolved decision: an `enum` property with `"secret": true` is rejected at
schema validation with `SchemaError::SecretNotAllowed`, extending the existing
`PropertyType::Int | PropertyType::Bool` rejection in
`sdk/src/setup/schema.rs` (`validate_property`) to `PropertyType::Enum`.
Rationale: it matches the existing secret-on-Int/Bool precedent; a
`CBS_DROPDOWNLIST` cannot mask its selection, so a masked closed-list control
would have to be invented; and an enum value is a choice from a declared closed
list, not free text. `control_kind` keeps its documented precedence
(Bool/Enum/Int before `secret`): validation now rejects the only schema shape
that made Enum plus secret contradictory, so `control_kind` is only ever called
for schema-valid fields. The schema is flex-odbc-specific and has no ODBC
entrypoint, so the Microsoft ODBC reference is silent and this decision is
local. Schema source: ADR 0005 §3.

### Shipped schema requirement

`config/setup-schema.json` (staged beside the driver by `build-sdk.ps1` and
named by `SetupSchema` on registration) must declare at least one representative
property of each rendered type, so a real registered dialog shows them:

- a text property (`string` or `path`);
- a masked secret property (`password`, or `string`/`path` with
  `"secret": true`; a declared `PWD` also counts as secret);
- a numeric property (`int`);
- a boolean property (`bool`).

All representative properties must be optional (no `required: true`) and, where
the dialog should prefill, carry a `default`, so a headless `ConfigDSN`
add/configure that supplies only `DSN` still passes `complete`/`validate` and
persists. An enum is optional in the shipped schema; when declared it renders as
a dropdown. This is the user-visible fix: before this task the shipped schema
declared only one `string` property, so the dialog had no connection-property
inputs.

The shipped schema declares no `Description` property. The DSN description the
Driver Manager shows in `[ODBC Data Sources]` is registry metadata written by
the setup registry layer, not connection configuration, and a schema property
of that name would persist a second, conflicting description under the DSN key.

## Scenarios

- `shipped_schema_declares_every_representative_type` - the shipped schema declares a text, a masked secret, an int, and a bool property.
- `shipped_schema_stays_headless_safe` - every representative shipped property is optional and a headless add with only `DSN` still completes and writes.
- `shipped_schema_has_no_description_property` - the shipped schema declares no `Description` property, so the dialog cannot persist a second DSN description beside the registry's `[ODBC Data Sources]` entry.
- `tabs_follow_schema_groups_in_order` - one tab per group, named and ordered as the schema declares.
- `every_declared_property_renders_on_its_group_tab` - the adapter creates exactly one input per field of the active tab, in property order.
- `text_and_path_map_to_edit` - string and path fields select the plain `EDIT` kind.
- `password_and_secret_true_map_to_masked_edit` - password type and `secret: true` select the `ES_PASSWORD` kind.
- `pwd_is_secret_but_renders_only_when_declared` - an undeclared `PWD` is in `secret_keys` yet produces no control; a declared `PWD` is masked.
- `int_maps_to_number_edit` - int fields select the `Number` kind, which denotes an integer edit rather than a digit-only style; submit-time validation still rejects non-numeric and out-of-range values.
- `int_edit_style_allows_a_leading_minus` - the window-free style for `Number` is a plain `EDIT` (`WS_BORDER | ES_AUTOHSCROLL`) with no `ES_NUMBER`, so a leading minus can be typed; `Text` still has no `ES_PASSWORD`/`ES_NUMBER` and `Password` keeps `ES_PASSWORD`.
- `validate_accepts_in_range_negative_int` - `validate_values` accepts a negative integer inside a declared range and `try_submit` returns it.
- `validate_rejects_pasted_non_digit_int_as_invalid_type` - a pasted non-numeric value is `InvalidType`; `try_submit` returns `None` and nothing is persisted.
- `validate_rejects_negative_below_min_as_out_of_bounds` - a negative integer below a negative `min` is `OutOfBounds`; `try_submit` returns `None` and nothing is persisted.
- `bool_maps_to_autocheckbox_with_checked_state` - bool fields select the checkbox kind and reflect `checked`.
- `enum_maps_to_dropdownlist_with_selection` - enum fields select the dropdown kind and preselect the matching choice.
- `secret_enum_is_rejected_by_schema_validation` - an enum with `choices` and `"secret": true` fails `Schema::parse` with `SchemaError::SecretNotAllowed`; the shipped `config/setup-schema.json` still parses because it declares no secret enum.
- `secret_enum_never_reaches_control_kind` - since validation rejects it, `control_kind` is only ever called for schema-valid fields; a schema-valid non-secret enum still maps to `Dropdown`.
- `prefill_shows_plan_values` - text/checked/choice display the plan's values and defaults.
- `edit_writes_back_to_model` - `set_text`/`set_checked`/`set_choice`/`set_dsn` update the model; an undeclared key is a no-op.
- `submit_validates_and_returns_edited_values` - `try_submit` returns the edited map after `validate_values`; invalid values return `None` with the stored problems.
- `persistence_excludes_secrets` - `persistable_values` + `write_dsn` write non-secret values and never `PWD` or a `secret` property.
- `empty_property_schema_renders_no_inputs` - a schema with no properties produces no field controls (the pre-fix shipped-schema symptom).

## Expected outcomes

| Scenario | Exercised by | Expected outcome |
|---|---|---|
| `shipped_schema_declares_every_representative_type` | unit test parsing `include_str!("../../../config/setup-schema.json")` | `Schema::parse` succeeds; a property of each required type exists (text, masked secret, int, bool); at least one masked secret is `is_secret()`. |
| `shipped_schema_stays_headless_safe` | same unit test plus the existing headless engine tests | no representative property is `required`; a headless add with only `DSN` still `complete`s and persists. |
| `shipped_schema_has_no_description_property` | same shipped-schema unit test | `property("Description")` is `None`; the schema still declares each representative type. |
| `tabs_follow_schema_groups_in_order` | `DialogModel::tabs` unit test | tab names and order equal the schema groups; each tab's fields equal that group's property order. |
| `every_declared_property_renders_on_its_group_tab` | `control_kind` unit test over every field of a multi-group schema, plus structural review of `rebuild_fields` | every field maps to a defined `ControlKind`; `rebuild_fields` pushes one `Control` per active field and rebuilds on tab change. |
| `text_and_path_map_to_edit` | `control_kind` unit test | `String` and `Path` -> `Text`; adapter creates `EDIT` with `WS_BORDER \| ES_AUTOHSCROLL` and no `ES_PASSWORD`/`ES_NUMBER`. |
| `password_and_secret_true_map_to_masked_edit` | `control_kind` unit test | `Password` type and a `string`/`path` with `secret: true` -> `Password`; adapter adds `ES_PASSWORD`; no plaintext control. |
| `pwd_is_secret_but_renders_only_when_declared` | `DialogModel::tabs` + `secret_keys` unit tests | undeclared `PWD` is absent from `tabs()` but present in `secret_keys`; declared `PWD` has `secret == true` and maps to `Password`. |
| `int_maps_to_number_edit` | `control_kind` + `validate_values` unit tests | `Int` -> `Number`; `Number` is the integer-edit kind, not an `ES_NUMBER` restriction; non-numeric and out-of-range values still fail `validate_values`. |
| `int_edit_style_allows_a_leading_minus` | pure `control_kind` + `control_style` unit test | an `Int` field maps to `Number`; its style is `WS_BORDER \| ES_AUTOHSCROLL` and excludes `ES_NUMBER`, the reference-backed condition for a typed leading minus; `Text` excludes both `ES_PASSWORD` and `ES_NUMBER`; `Password` includes `ES_PASSWORD` and excludes `ES_NUMBER`. |
| `validate_accepts_in_range_negative_int` | `validate_values` + `DialogModel::try_submit` unit test | for an int with `min: -100`, `max: 100`, `-5` yields no problem and `Submit` carries `-5`. |
| `validate_rejects_pasted_non_digit_int_as_invalid_type` | `validate_values` + `try_submit` unit test | `12x` yields `InvalidType` for the field; `try_submit` returns `None`; no `write_dsn` is called. |
| `validate_rejects_negative_below_min_as_out_of_bounds` | `validate_values` + `try_submit` unit test | for an int with `min: -10`, `max: 10`, `-11` yields `OutOfBounds`; `try_submit` returns `None`; no `write_dsn` is called. |
| `bool_maps_to_autocheckbox_with_checked_state` | `control_kind` unit test + prefill test | `Bool` -> `Checkbox`; a `"True"` value sets `checked`, `"false"`/unparseable clears it; adapter uses `BS_AUTOCHECKBOX` and `BM_SETCHECK`. |
| `enum_maps_to_dropdownlist_with_selection` | `control_kind` unit test + prefill test | `Enum` -> `Dropdown`; `choices` are added in order; the value equal to a choice is preselected, an absent value selects nothing and still fails `NotAChoice` on submit. |
| `secret_enum_is_rejected_by_schema_validation` | `sdk/src/setup/schema.rs` `#[cfg(test)]` unit test | an enum with `choices` and `"secret": true` returns `Err(SchemaError::SecretNotAllowed)`; `Schema::parse(include_str!("../../../config/setup-schema.json"))` still succeeds. |
| `secret_enum_never_reaches_control_kind` | `control_kind` unit test in `sdk/src/setup/dialog.rs` plus the schema rejection test | the only schema-valid enum shape (non-secret) maps to `Dropdown`; no secret enum can reach `control_kind`, and no secret-enum branch is added. |
| `prefill_shows_plan_values` | model + mapping tests | `text`, `checked`, and the enum selection mirror the plan; defaults are present after `complete`. |
| `edit_writes_back_to_model` | model unit test | `set_text`/`set_checked`/`set_choice`/`set_dsn` update declared keys; an unknown key changes nothing; `set_checked` stores `"true"`/`"false"`. |
| `submit_validates_and_returns_edited_values` | model unit test | a complete plan returns `Submit` with the edited map; a missing required field, bad int, out-of-range int, bad bool, or non-choice enum returns `None` with the matching `ProblemKind` in `validate_values` order. |
| `persistence_excludes_secrets` | engine unit test + existing conformance test | `persistable_values` drops `PWD` and every `secret` key; `write_dsn` receives only non-secret, non-blank declared values. |
| `empty_property_schema_renders_no_inputs` | `DialogModel::tabs` unit test | a schema whose groups have no properties yields zero fields and zero inputs; this is the pre-fix shipped-schema symptom. |

## Replay plan

- Host-only; there is no `ScenarioDefinition` and no `DriverApi` method. No
  `REQUIRED_SCENARIOS`, baseline, or capture change; `tools/sqlserver-baseline`
  is untouched.
- Replay test location: none. The scenarios are covered by
  `sdk/src/setup/schema.rs` (`#[cfg(test)]`), `sdk/src/setup/dialog.rs`
  (`#[cfg(test)]`, Windows), `sdk/src/setup/engine.rs` unit tests, and the
  shipped-schema unit test. Run
  `cargo test -q -p flex-odbc --lib -- --test-threads=1`.
- Classification: every scenario in this spec is a host-internal unit test. It
  has no `replay`/`portability` value, no `ScenarioDefinition`, no golden entry,
  and no `PENDING_REPLAY` entry. Every scenario listed under Scenarios,
  including the new `int_edit_style_allows_a_leading_minus`, `validate_*`, and
  `secret_enum_*` scenarios, has a green expected outcome once the coder adds
  its unit test; it is not replayed against the mock or SQL Server.
- `PENDING_REPLAY`: none. Every scenario is host-internal and is neither
  `replay == "flex"` nor `portability == "portable"`.
- Assertions: direct Rust assertions on `control_kind`, the pure style
  selector, `validate_values`, `DialogModel::try_submit`, and
  `persistable_values`; no UI automation (ADR 0005 §11). The manual
  `odbcad32.exe` smoke stays manual and is not CI.

## Conflicts / pending / deferred

- **Root cause: (a) the shipped schema content only.** Independently verified:
  `rebuild_fields` iterates `DialogModel::tabs()` and creates one control per
  field for every declared type, and `dialog_plan` carries the loaded schema.
  Before this task, `config/setup-schema.json` declared only `Description`
  (`string`), so a real registered dialog had one text input and no
  connection-property inputs. There
  is no rendering-path bug in the model or the Win32 adapter; the fix is schema
  content plus a testable control-kind seam.
- No reference/capture conflict: the Win32 edit-control reference supports the
  change, and there is no SQL Server capture for setup UI.
- **Resolved decision: numeric input.** The `int` control drops `ES_NUMBER` and
  renders as an unrestricted `EDIT` (`WS_BORDER | ES_AUTOHSCROLL`). This
  supersedes only the parenthetical "(integer fields use `ES_NUMBER`)" in the
  frozen `setup-configdsn-dialog.md` §B; the rest of that fixture is unchanged.
  Rationale: the Win32 reference says `ES_NUMBER` allows only digits to be
  typed, which blocks a leading minus, yet still permits pasting non-digits.
  Dropping it lets a schema with a negative `min`/`max` be entered as a negative
  value, while `engine::validate_values` remains the sole authority: a pasted
  non-numeric value is `InvalidType`, and a value below `min` or above `max`
  (including a negative below a negative `min`) is `OutOfBounds`. No `EN_CHANGE`
  handler or edit subclass is added; submit-time validation is shared with the
  headless engine and is unit-testable without a window. The matching
  `docs/archive/deferred.md` entry (2026-12-07, `ES_NUMBER` ...) is closed by this
  change, which landed in PR #345 (commit `124159e`).
- **Resolved decision: secret enum.** `secret: true` on an `enum` property is
  now rejected at schema validation with `SchemaError::SecretNotAllowed`,
  extending the Int/Bool rule, so a secret enum can never reach `control_kind`
  and render as an unmasked `CBS_DROPDOWNLIST`. Rationale: it matches the
  existing secret-on-Int/Bool precedent, avoids inventing a masked closed-list
  control (a `CBS_DROPDOWNLIST` cannot mask its selection), and the value is a
  choice from a declared closed list, not free text. The schema is
  flex-odbc-specific, so the ODBC reference is silent and this decision is
  local (ADR 0005 §3). The matching `docs/archive/deferred.md` entry (2026-12-07, "A
  schema-valid secret enum renders as an unmasked dropdown" — open) is closed by
  this change; the architect closes that entry.

## What the coder must add

- A pure `ControlKind` enum, `control_kind(&DialogField)`, and a pure style
  selector (for example `control_style(kind)`) in `sdk/src/setup/dialog.rs`
  outside the `win32` submodule, with the adapter selecting the class/styles
  through them. The mapping is currently inline in `create`/`rebuild_fields`
  and cannot be unit-tested without a window.
- Unit tests for every row of the control-mapping table, including precedence
  and `PWD`, and that the `Number` style has no `ES_NUMBER`.
- Extend the secret rejection in `validate_property`
  (`sdk/src/setup/schema.rs`) from `PropertyType::Int | PropertyType::Bool` to
  include `PropertyType::Enum`, keeping `SchemaError::SecretNotAllowed`.
- Unit tests for the secret-enum decision:
  `secret_enum_is_rejected_by_schema_validation` (an enum with `choices` and
  `"secret": true` is rejected; the shipped schema still parses) and
  `secret_enum_never_reaches_control_kind` (a schema-valid non-secret enum still
  maps to `Dropdown`).
- Align the `control_kind` doc comment in `sdk/src/setup/dialog.rs` (it
  currently says "Schema validation already rejects `secret` on Int and Bool")
  to name Int, Bool, and Enum, and update the declarative-schema note in
  `docs/archive/setup-dialog-plan.md` (the Phase 1 `schema.rs` deliverable) to record
  that `secret` is rejected for Int, Bool, and Enum.
- Numeric validation tests: an in-range negative is accepted; a pasted non-digit
  is `InvalidType`; a negative below a negative `min` is `OutOfBounds`;
  `try_submit` returns `None` for both invalid cases and the engine writes
  nothing.
- Representative text, masked-secret, int, and bool properties in
  `config/setup-schema.json`, all optional and defaulted so headless behavior is
  unchanged.
- A unit test that parses the shipped `config/setup-schema.json` and asserts the
  representative types, so the shipped schema cannot regress to the empty-dialog
  state.
- The layout-polish tests named in
  `docs/test-specs/phase-6/setup-dialog-layout-polish.md` (checkbox label
  placement, consistent edge/height, content-aware label column, multi-item
  combo drop-down, and the status display).
