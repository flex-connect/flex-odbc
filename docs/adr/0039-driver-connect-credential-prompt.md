# 0039 — SQLDriverConnect COMPLETE/COMPLETE_REQUIRED credential prompting

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/setup_glue.rs`, `sdk/src/odbc/connect.rs`
- **Date:** 2026-12-22
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0005 (setup dialog and `SQLDriverConnect` prompting;
  decision 7 superseded), ADR 0009 (data-source authentication families),
  ADR 0011 (integrated and certificate authentication), ADR 0013
  (save-password), ADR 0014 (file DSNs and `SAVEFILE`), ADR 0019/0020 (setup
  engine and provider contract), `docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md`,
  `docs/developer/conformance-matrix.md`, `docs/archive/setup-dialog-plan.md`,
  `sdk/src/odbc/setup_glue.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/setup_engine/`,
  `config/setup-schema.json`, `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/connection_driver_connect_prompt.rs`,
  `test-harness/tests/setup_connection_tester.rs`,
  `sdk/abi-tests/tests/connect.rs`; Microsoft ODBC 3.5 Programmer's Reference:
  [SQLDriverConnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17)
- **Supersedes:** ADR 0005 decision 7 (the `DriverCompletion` semantics table
  and the "Incorrect means schema-invalid, not sidecar-rejected" bullet). Every
  other ADR 0005 decision stands, including the null-`WindowHandle` `IM008`
  rule and the `OutConnectionString` rules.
- **Wire impact:** none. No proto change, no capability bit, no
  `PROTOCOL_VERSION` bump, no sidecar auth-protocol change, and no shipped
  sample change. The setup provider's JSON request gains one additive,
  defaulted `flags.editable_keys` string array; the contract id
  `flex-odbc-setup/1` and the schema version 1 are unchanged.
- **Grill:** required — [notes](grill-notes/0039-driver-connect-credential-prompt-grill-notes.md)

## Context

The owner reported on 2026-12-20 from ODBC Test (`odbct32w`) Conn → Full
Connect on a DSN with `UID=user` and no stored `PWD`: `SQLDriverConnectW` with
`DriverCompletion = SQL_DRIVER_COMPLETE` and a non-null `HWND` never shows the
credential dialog. It either connects with an empty password (when ODBC Test
supplies `PWD=`) or forwards `UID` without `PWD` and the sidecar rejects it
with `28000`.

The reference's Driver Guidelines for `SQLDriverConnect` say:

> SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection
> string contains enough information, and that information is correct, the
> driver connects to the data source and copies \**InConnectionString* to
> \**OutConnectionString*. If any information is missing or incorrect, the
> driver takes the same actions as it does when *DriverCompletion* is
> SQL\_DRIVER\_PROMPT, except that if *DriverCompletion* is
> SQL\_DRIVER\_COMPLETE\_REQUIRED, the driver disables the controls for any
> information not required to connect to the data source.

and:

> If the user cancels a dialog box presented by the Driver Manager or the
> driver, **SQLDriverConnect** returns SQL\_NO\_DATA.

ADR 0005 decision 7 froze a narrower reading: COMPLETE and COMPLETE_REQUIRED
prompt only when schema-required values are missing, and "Incorrect means
schema-invalid, not sidecar-rejected. A sidecar rejection returns its error
(`08001` or mapped) and does not re-open the dialog." The shipped
`config/setup-schema.json` marks no property required (`Server`, `Port`,
`UID`, and `PWD` are all optional), so COMPLETE and COMPLETE_REQUIRED never
prompt with the shipped schema. The reference decides behavior; this ADR
supersedes decision 7.

## Decisions

### 1. Missing-password prompt condition for COMPLETE and COMPLETE_REQUIRED

Keep the existing schema-required-value prompt condition. Add a
missing-password condition: in `SQL_DRIVER_COMPLETE` and
`SQL_DRIVER_COMPLETE_REQUIRED`, prompt when the merged values supply a
non-empty user ID, the schema's password property is missing or blank, and the
connection does not select an alternative authentication family.

- **Merged values.** The raw resolved DSN values + explicit application
  keywords + schema defaults, not only the schema-declared properties, so an
  undeclared `UID` keyword is still seen. With an explicit `DRIVER` the DSN
  term is absent (`connect-dsn-resolution.md` §G).
- **Password property.** The schema property whose key is `PWD` (ASCII
  case-insensitive). A schema without a `PWD` property does not trigger the
  missing-password prompt or the `28000` retry: the sidecar's credential
  contract recognizes `PWD`, and the prompt has no password control to
  collect. A blank or empty password value (including `PWD=;`) counts as
  missing.
- **User ID supplied.** A non-blank value for the schema's user property (the
  property keyed `UID`, ASCII case-insensitive) or the `UID` keyword in the
  merged values. The shipped schema declares `UID`.
- **Alternative authentication selector.** The merged connection string the
  connect path forwards (resolved DSN + explicit, or explicit-only when an
  explicit `DRIVER` suppresses the DSN; not schema defaults) infers a
  credential family other than `Basic`, `UidOnly`, or `Anonymous` under the
  existing ADR 0009/0011 inference: integrated (`Trusted_Connection` /
  `Integrated Security`), certificate keys, OAuth2 keys, `ApiKey`/`ApiKeyName`,
  or `AccessToken`. An inference error (a removed credential key, a
  contradictory selector, or `PWD` without `UID`) is not a prompt trigger; the
  connect path reports its existing error. Anonymous (no `UID`/`PWD`) and
  non-password families never prompt from this rule.
- **Modes.** `SQL_DRIVER_NOPROMPT` never prompts (unchanged);
  `SQL_DRIVER_PROMPT` always prompts (unchanged). The missing-password rule
  applies only to COMPLETE and COMPLETE_REQUIRED.
- **Prompt.** The existing `Mode::ConnectPrompt` setup-engine dialog parented
  to the caller's `HWND`, prefilled with the resolved DSN + explicit values +
  schema defaults (the password is blank when missing or empty).
- **Null HWND.** A null `WindowHandle` in any mode other than `NOPROMPT` is
  `SQL_ERROR`/`IM008` per ADR 0005 §7, including the new prompt triggers.

### 2. Sidecar `28000` retry-once in COMPLETE and COMPLETE_REQUIRED

When the initial connect attempt in `SQL_DRIVER_COMPLETE` or
`SQL_DRIVER_COMPLETE_REQUIRED` fails with SQLSTATE `28000` from the `connect`
operation reply, no prompt has been shown yet, the attempt used a
password-capable family, and the configured setup schema has a `PWD` property,
the driver opens the prompt and retries the connect once after the user
confirms.

- **Trigger scope.** Only a `28000` from the `connect` operation reply (a
  credential rejection) triggers the retry; a `28000` from `auth_config` or an
  OAuth2 token acquisition does not. The attempt is password-capable when the
  host-inferred family is `Basic`, `UidOnly`, or `Anonymous` and the sidecar
  did not select a non-password family through `auth_config`. Without a
  configured schema or a `PWD` property, the driver returns the sidecar's
  `28000` without prompting (no `IM008` on the retry path).
- **Prefill.** Resolved DSN values + explicit application keywords + schema
  defaults, with `PWD` removed from the DSN and explicit maps (absent, not
  empty) and the schema's password property blank, so a wrong supplied or
  stored password is not shown or echoed into the dialog. The engine gains a
  `clear_keys` option (or equivalent) to remove a stored DSN password from the
  prefill.
- **Retry.** The retry forwards the completed prompted string under the same
  merge, quoting, and `OutConnectionString` rules as the pre-connect prompt.
  It forces a fresh sidecar connection binding (releasing the failed one) so
  `bind_connection` and `replay_pre_connect_attributes` run again and the
  autocommit mirror is replayed; the retry re-runs the full connect path,
  including `auth_config` when the sidecar advertises it. The sidecar accepts
  a second `connect` on a fresh connection.
- **Diagnostics.** Clear the failed attempt's diagnostic records before
  opening the retry prompt, so a cancel returns `SQL_NO_DATA` with no
  diagnostic and an untouched output buffer and length pointer; the connection
  is not open.
- **No second prompt.** A failure after the prompted attempt maps through the
  existing operation reply and must not re-open the dialog or re-invoke the
  provider. A `28000` on an initial connect that already followed a
  pre-connect prompt (decision 1) does not prompt again.
- **Other modes.** `SQL_DRIVER_NOPROMPT` returns the sidecar's `28000` without
  prompting; `SQL_DRIVER_PROMPT` already prompted and does not prompt again.
- **Shared plumbing.** A shared helper (or new `ConnectPlan` variant) returns
  the resolved selection/password-capability and owns the retry prompt,
  `update_server_name`, and echo for both the ANSI and wide entrypoints.

### 3. COMPLETE_REQUIRED editable controls

In `SQL_DRIVER_COMPLETE_REQUIRED`, non-required unrelated controls stay
disabled, but the controls needed to connect stay editable. Add an additive,
defaulted `editable_keys: Vec<String>` (schema property keys that stay editable
under `required_only`, default empty) to the engine's `RunOptions` and
`DialogPlan` and to the provider request's `SetupFlags` (JSON array of
strings, `#[serde(default)]`; the schema version stays 1 and the contract id
`flex-odbc-setup/1` is unchanged). Document the unknown-field compatibility
rule in `docs/archive/setup-dialog-plan.md`: a provider ignores unknown flag fields and
an absent `editable_keys` defaults to empty.

- The missing-password prompt sets `editable_keys = ["PWD"]` (the user ID is
  already supplied).
- The `28000` retry prompt sets `editable_keys = ["PWD", "UID"]` (the schema's
  user property key when declared; the user ID may be wrong).
- The dialog model enables a property when `!required_only ||
  property.required || editable_keys contains property.key`; every other
  non-required control stays disabled.
- `RunOptions::new` and `dialog_plan` initialize the field empty; the
  `provider_request`/`dialog_plan` signatures gain the parameter and the
  struct-literal test callers (for example
  `test-harness/tests/setup_connection_tester.rs`) are updated.
- One shared password-property helper (key `PWD`, ASCII case-insensitive) is
  used by `plan_connect` and `DialogModel`.

### 4. NOPROMPT, PROMPT, and the output string

- `SQL_DRIVER_NOPROMPT` never prompts and reports missing schema-required
  values as `08001`; a `UID`-without-`PWD` NOPROMPT connect is forwarded and
  the sidecar's `28000` is returned without prompting when the schema does not
  mark `PWD` required (when `PWD` is schema-required, the existing `08001`
  applies).
- `SQL_DRIVER_PROMPT` always prompts, prefilled even when complete; its
  behavior is unchanged.
- `OutConnectionString` keeps the existing rules: include `PWD` only when
  supplied or entered; a blank password is omitted; omit secret keywords when
  `SAVEFILE` is present; never persist or log secrets. A failed connect writes
  no output string.

### 5. No wire or sidecar change

No proto message, field, capability bit, or `PROTOCOL_VERSION` change; no
sidecar authentication-protocol change; no shipped sidecar sample change. The
setup provider JSON's additive `flags.editable_keys` field is the only
provider-contract change, documented in `docs/archive/setup-dialog-plan.md`.

## Consequences

- `SQLDriverConnect` and `SQLDriverConnectW` prompt for a missing password in
  COMPLETE/COMPLETE_REQUIRED and retry once after a `28000` from the `connect`
  reply. The reference's missing-or-incorrect rule is honored for the
  password-capable families on the credential-rejection (`28000`) path; other
  failures (`08001`, inference errors) keep their existing behavior and do not
  prompt.
- Anonymous connections do not prompt from the missing-password rule and a
  successful anonymous connect does not prompt; a `28000` on an anonymous
  connection in COMPLETE/COMPLETE_REQUIRED prompts and retries once.
  Integrated, OAuth2, certificate, API-key, and bearer connections keep their
  existing non-prompting behavior.
- `docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md` and
  `docs/developer/conformance-matrix.md` are updated to the new matrix.
- No SQL Server capture is added: a driver-owned prompt cannot be captured
  headlessly, and the existing phase-3a/phase-6 captures stay byte-identical.
- The setup provider contract remains backward compatible: the new flag is
  optional and defaulted, and the schema version is unchanged.
- The `PWD`-without-`UID` non-prompt (the existing inference error `IM001`) is
  recorded as a documented deviation in `docs/deferred/open.md`; prompting to
  collect a missing `UID` is out of scope for this task.

## Test matrix

Host tests in `test-harness/tests/connection_driver_connect_prompt.rs` (linked
SDK with the `test-seams` scripted dialog and the mock sidecar):

- `driver_connect_complete_dsn_uid_without_pwd_prompts` — COMPLETE with a DSN
  `UID` and no `PWD` prompts; a password entered in the prompt connects and
  appears in the echo.
- `driver_connect_complete_empty_pwd_prompts` — COMPLETE with `PWD=` empty
  prompts.
- `driver_connect_complete_prompt_password_entered_echo` — the entered password
  connects and appears in `OutConnectionString`.
- `driver_connect_complete_prompt_cancel_no_data` — cancel returns
  `SQL_NO_DATA` with no diagnostic and an untouched output buffer and length.
- `driver_connect_complete_28000_prompts_and_retries_once` — a sidecar `28000`
  on the initial connect in COMPLETE prompts and retries once; the retry
  succeeds.
- `driver_connect_complete_28000_retry_rejection_no_reprompt` — a rejection
  after the prompted retry returns the sidecar error without re-prompting
  (dialog/provider invocation count stays 1).
- `driver_connect_complete_28000_retry_cancel_no_data` — cancel of the retry
  prompt returns `SQL_NO_DATA` with no diagnostic and an untouched output.
- `driver_connect_complete_required_password_editable` — COMPLETE_REQUIRED
  keeps the password field editable and unrelated controls disabled; the
  `28000` retry also keeps the user property editable.
- `driver_connect_noprompt_uid_without_pwd_28000_no_prompt` — NOPROMPT still
  returns `28000` without prompting.
- `driver_connect_prompt_unchanged` — PROMPT unchanged (always prompts,
  prefilled even when complete).
- `driver_connect_complete_anonymous_no_prompt` — an anonymous connection that
  connects does not prompt.
- `driver_connect_complete_integrated_oauth2_certificate_no_prompt` —
  integrated, OAuth2, and certificate connections do not prompt (missing
  password rule and `28000` retry).
- `driver_connect_complete_28000_no_schema_or_no_pwd_property_returns_28000` —
  no schema or a schema without `PWD` returns `28000` without prompting.
- `driver_connect_complete_28000_retry_prefill_blanks_password` — the retry
  prefill has `PWD` absent/blank; a wrong supplied password is not shown or
  echoed; a blank password is omitted from the completed string.
- `driver_connect_complete_28000_retry_replays_pre_connect_attributes` — a
  pre-connect `SQL_ATTR_AUTOCOMMIT=OFF` is replayed on the retry.
- `driver_connect_complete_28000_retry_wide_mirrors_ansi` — the wide form
  mirrors ANSI.
- `driver_connect_complete_28000_retry_savefile_omits_secrets` — `SAVEFILE`
  omits secret keywords.
- `driver_connect_complete_28000_retry_does_not_persist` — no registry write.
- `driver_connect_complete_28000_retry_provider_request_editable_keys` — the
  provider request carries `flags.editable_keys`.
- `driver_connect_complete_28000_retry_auth_config_28000_no_prompt` — a
  `28000` from `auth_config` does not prompt.
- `driver_connect_complete_28000_retry_sidecar_selected_oauth2_no_prompt` — a
  sidecar-selected non-password family does not prompt.
- `driver_connect_complete_28000_retry_anonymous_prompts` — an anonymous
  connection that fails `28000` prompts and retries once.
- `driver_connect_complete_28000_retry_second_28000_returns_error` — a second
  `28000` after the prompted retry returns the sidecar error without
  re-prompting.

Headless ABI tests in `sdk/abi-tests/tests/connect.rs` (production DLL, no
scripted dialog; no prompt is triggered):

- `driver_connect_noprompt_uid_without_pwd_28000_no_prompt` — NOPROMPT returns
  `28000` without prompting.
- `driver_connect_complete_complete_string_connects_no_dialog` — COMPLETE with
  a complete string connects without a dialog.
- `driver_connect_complete_null_window_im008` — COMPLETE with a null HWND is
  `IM008`.
- `driver_connect_complete_28000_no_schema_returns_28000` — COMPLETE with no
  schema and a `28000` returns `28000` without prompting.

The mock sidecar (`test-harness/src/bin/mock_sidecar/`) gains a fail-once
connect mode (for example `connect-fail-once` or `connect-reject-empty-pwd`
with `MOCK_SIDECAR_SQLSTATE=28000`) so the retry-success path is testable.
