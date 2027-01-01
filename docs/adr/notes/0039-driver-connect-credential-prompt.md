# ADR 0039 notes — SQLDriverConnect COMPLETE/COMPLETE_REQUIRED credential prompting

Companion notes for [ADR 0039](../0039-driver-connect-credential-prompt.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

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
