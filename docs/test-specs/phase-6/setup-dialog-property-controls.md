# Setup dialog: property input controls (Phase 6, task `6-setup-dialog-property-controls`)

Scope: the schema-to-control path of the generic Win32 setup dialog. The task
goal is that every property the setup schema declares renders as the correct
input control (text, masked secret, numeric, boolean; plus enum), wired to the
existing model edit, validation, and DSN write. This is host-only setup-UI
code: there is no ODBC entrypoint and no SQL Server oracle. This spec adds no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and touches no baseline or
capture. `tools/sqlserver-baseline` stays untouched.

Normative sources, in order: ADR 0005 §3–§5 and §8, the phase-2 deliverables in
`docs/setup-dialog-plan.md`, the frozen dialog fixture
`docs/test-specs/phase-6/setup-configdsn-dialog.md` §A/§B (which already pins
the mapping), and the Win32 control-style references for the concrete control
styles. This spec freezes the mapping and the shipped-schema requirement; it
does not restate the dialog's mode, confirmation, or provider contract.

## Reference

- `docs/adr/0005-dsn-setup-dialog.md` (local) §3, §4, §5, §8, Security
- `docs/setup-dialog-plan.md` (local) Phase 2 deliverables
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

Verbatim from `docs/setup-dialog-plan.md` Phase 2 deliverables:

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

Verbatim from the edit-control styles page:

> | **ES\_AUTOHSCROLL** | Automatically scrolls text to the right by 10 characters when the user types a character at the end of the line. When the user presses the ENTER key, the control scrolls all text back to position zero. |
> | **ES\_NUMBER** | Allows only digits to be entered into the edit control. Note that, even with this set, it is still possible to paste non-digits into the edit control. ... |
> | **ES\_PASSWORD** | Displays an asterisk (\*) for each character typed into the edit control. This style is valid only for single-line edit controls. ... |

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
>         { "key": "User", "label": "User", "type": "string" },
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
| `kind == Bool` | `BUTTON` | `BS_AUTOCHECKBOX`; `BM_SETCHECK(BST_CHECKED)` when `checked`, else cleared |
| `kind == Enum` | `COMBOBOX` | `CBS_DROPDOWNLIST \| CBS_HASSTRINGS`; one `CB_ADDSTRING` per choice; `CB_SETCURSEL` to the choice equal to `text`, else no selection |
| `kind == Int` | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL \| ES_NUMBER` |
| `secret` (password type, `secret: true`, or key `PWD`) | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL \| ES_PASSWORD` |
| `kind` String or Path | `EDIT` | `WS_BORDER \| ES_AUTOHSCROLL` |

Every field also gets a `STATIC` label and, when `help` is present, a `STATIC`
help line. `secret` takes precedence over the plain-text style and never over
the Bool/Enum branches; schema validation already rejects `secret` on Int and
Bool. A password type is always secret (`Property::is_secret()`).

The mapping must be a pure, window-free function in `sdk/src/setup/dialog.rs`
(outside the `win32` submodule) so unit tests pin it without creating a window:
a `ControlKind` value (`Text`, `Password`, `Number`, `Checkbox`, `Dropdown`)
plus `fn control_kind(field: &DialogField) -> ControlKind`, and the Win32
adapter must call it to choose the class and styles. The coder freezes the exact
names; this spec freezes the behavior and the requirement that the adapter
consume the tested function.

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
- `int_maps_to_number_edit` - int fields select the `ES_NUMBER` kind.
- `bool_maps_to_autocheckbox_with_checked_state` - bool fields select the checkbox kind and reflect `checked`.
- `enum_maps_to_dropdownlist_with_selection` - enum fields select the dropdown kind and preselect the matching choice.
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
| `int_maps_to_number_edit` | `control_kind` unit test | `Int` -> `Number`; adapter adds `ES_NUMBER`; non-numeric and out-of-range values still fail `validate_values`. |
| `bool_maps_to_autocheckbox_with_checked_state` | `control_kind` unit test + prefill test | `Bool` -> `Checkbox`; a `"True"` value sets `checked`, `"false"`/unparseable clears it; adapter uses `BS_AUTOCHECKBOX` and `BM_SETCHECK`. |
| `enum_maps_to_dropdownlist_with_selection` | `control_kind` unit test + prefill test | `Enum` -> `Dropdown`; `choices` are added in order; the value equal to a choice is preselected, an absent value selects nothing and still fails `NotAChoice` on submit. |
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
  `sdk/src/setup/dialog.rs` (`#[cfg(test)]`, Windows), `sdk/src/setup/engine.rs`
  unit tests, and the shipped-schema unit test. Run
  `cargo test -q -p flex-odbc --lib -- --test-threads=1`.
- `PENDING_REPLAY`: none. Every scenario is host-internal and is neither
  `replay == "flex"` nor `portability == "portable"`.
- Assertions: direct Rust assertions on `control_kind`, `DialogModel`, and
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
- No reference/capture conflict: there is no SQL Server capture for setup UI.
- Deferred (record in `docs/deferred.md` only if the coder chooses not to
  address): `ES_NUMBER` blocks typed non-digits but Win32 still permits pasting
  non-digits, so `validate_values` remains the authority for numeric input;
  `ES_NUMBER` also blocks a leading minus, so a schema with a negative `min`
  cannot be entered as a negative value; a `secret` enum (schema-valid) renders
  as an unmasked dropdown because the Enum branch precedes `secret`.

## What the coder must add

- A pure `ControlKind` enum and `control_kind(&DialogField)` in
  `sdk/src/setup/dialog.rs` outside the `win32` submodule, with the adapter
  selecting the class/styles through it. The mapping is currently inline in
  `create`/`rebuild_fields` and cannot be unit-tested without a window.
- Unit tests for every row of the control-mapping table, including precedence
  and `PWD`.
- Representative text, masked-secret, int, and bool properties in
  `config/setup-schema.json`, all optional and defaulted so headless behavior is
  unchanged.
- A unit test that parses the shipped `config/setup-schema.json` and asserts the
  representative types, so the shipped schema cannot regress to the empty-dialog
  state.
