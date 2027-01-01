# ADR 0039 grill notes

Grill for [ADR 0039](../0039-driver-connect-credential-prompt.md)
(`SQLDriverConnect` COMPLETE/COMPLETE_REQUIRED credential prompting).

## Method

Three independent read-only reviewers, one per lens, ran in parallel against
the draft ADR and the code it cites:

- **reference** — checked the ODBC 3.5 `SQLDriverConnect` page (Driver
  Guidelines, `SQL_DRIVER_COMPLETE`/`SQL_DRIVER_COMPLETE_REQUIRED`, cancel
  `SQL_NO_DATA`, `OutConnectionString`) and the ADR process rules.
- **code-impact** — traced the draft's decisions through
  `sdk/src/odbc/setup_glue.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/setup_engine/`,
  `sdk/src/odbc/auth/infer.rs`, `test-harness/src/bin/mock_sidecar/`, and the
  host and ABI test files.
- **adversarial** — attacked the draft for security, credential handling,
  compatibility, and testability holes.

Each reviewer returned numbered challenges with evidence. The architect
answered every challenge and sent one counter-round to the same three agents;
all three conceded the accepted challenges, and the adversarial lens raised one
new consistency challenge (G24) in the counter-round, which the architect
resolved by standardizing on `editable_keys`. The ADR was amended for every
accepted challenge.

## Outcome

All 34 challenges are resolved; none is open. The ADR header, decisions 1–5,
consequences, and test matrix were amended. The ADR remains `Proposed` pending
owner approval.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | COMPLETE_REQUIRED disables controls for information not required to connect; on a `28000` retry the user ID may be wrong, so disabling `UID` would prevent correcting it. | resolved — the retry prompt sets `editable_keys` to `PWD` and the schema user property (`UID`), so both stay editable while unrelated controls stay disabled. | decision 3 |
| G2 | reference | The reference does not define a blank password as missing; a blank `PWD` could be a valid password. | resolved — the task and the reference's `PWD=;` example treat a blank/empty password as missing; the ADR states it explicitly. | decision 1 |
| G3 | reference | "Incorrect" in the reference is broader than a `28000` credential rejection; the draft's Consequences overclaim that the missing-or-incorrect rule is honored. | resolved — scope "incorrect" to a `28000` from the `connect` reply and state that other failures keep existing behavior. | decision 2, Consequences |
| G4 | reference | The reference's cancel rule and the ADR's null-`HWND` rule interact: a new prompt trigger with a null `HWND` must still be `IM008`. | resolved — a null `WindowHandle` in any non-NOPROMPT mode is `SQL_ERROR`/`IM008`, including the new triggers. | decision 1 |
| G5 | reference | The ADR process requires grill notes for an ADR that supersedes an accepted decision. | resolved — the grill notes file is written and the header links it. | header, grill notes |
| G6 | reference | The reference's "missing or incorrect" applies to any connection; the draft excludes anonymous connections from the missing-password rule but then prompts on a `28000` for anonymous. | resolved — anonymous does not prompt from the missing-password rule and a successful anonymous connect does not prompt; a `28000` on anonymous in COMPLETE/COMPLETE_REQUIRED prompts and retries once. | decisions 1–2, Consequences |
| G7 | reference | With an explicit `DRIVER` the DSN term is absent; the merged-values definition must say so. | resolved — an explicit `DRIVER` suppresses the DSN term in the merged values and the alternative-selector inference. | decision 1 |
| G8 | reference | A failed initial connect leaves diagnostics; opening the retry prompt and then cancelling must return `SQL_NO_DATA` with no diagnostic. | resolved — clear the failed attempt's diagnostics before opening the retry prompt. | decision 2 |
| G9 | adversarial | Anonymous connections could be turned into prompts by the missing-password rule or the `28000` retry. | resolved — same reconciliation as G6: anonymous never prompts from the missing-password rule; a `28000` on anonymous prompts and retries once. | decisions 1–2, Consequences |
| G10 | adversarial | A schema without a `PWD` property has no password control; prompting or retrying would be meaningless. | resolved — require the schema's `PWD` property for the missing-password prompt and the `28000` retry; otherwise return the sidecar's `28000` without prompting. | decisions 1–2 |
| G11 | adversarial | A schema could declare a password-typed property under another key; the prompt would collect a value the sidecar does not read. | resolved — the password property is the schema property keyed `PWD` (ASCII case-insensitive), with no type-password fallback. | decisions 1, 3 |
| G12 | adversarial | A wrong supplied or stored password could be echoed into the retry prompt or the completed string. | resolved — remove `PWD` from the DSN and explicit maps (absent, not empty), leave the schema password blank, and omit a blank password from the completed string. | decision 2 |
| G13 | adversarial | The connect path does not expose whether the attempt used a password-capable family, so the retry could prompt for a non-password family. | resolved — the connect path exposes a password-capable flag (host-inferred `Basic`/`UidOnly`/`Anonymous` and no sidecar-selected non-password family through `auth_config`). | decision 2 |
| G14 | adversarial | A `28000` from `auth_config` or OAuth2 token acquisition is not a credential rejection the prompt can fix. | resolved — only a `28000` from the `connect` operation reply triggers the retry. | decision 2 |
| G15 | adversarial | Diagnostics from the failed attempt could leak into the cancel result. | resolved — clear the failed attempt's diagnostics before opening the retry prompt. | decision 2 |
| G16 | adversarial | Removing `PWD` by setting it empty still leaves a `PWD=;` segment in the prefill. | resolved — remove the password keys from the maps (absent, not empty) and add a `clear_keys` engine option. | decision 2 |
| G17 | adversarial | The retry-success path cannot be tested with the current mock sidecar, which fails every connect. | resolved — add a fail-once connect mode to the mock sidecar and include it in scope. | Test matrix |
| G18 | adversarial | ABI tests build without `test-seams`, so a prompt would open a real Win32 dialog. | resolved — ABI tests are headless assertions only; prompt and retry tests live in the host harness with the scripted dialog. | Test matrix |
| G19 | adversarial | The draft's test list is not an explicit matrix mapping each required case to a test. | resolved — add an explicit test matrix naming each required case and its file. | Test matrix |
| G20 | adversarial | Adding a provider flag without a compatibility rule could break older providers. | resolved — document the unknown-field compatibility rule in `docs/setup-dialog-plan.md`; the flag is optional and defaulted. | decisions 3, 5 |
| G21 | adversarial | NOPROMPT with `UID` and no `PWD` would now prompt if the missing-password rule applied to it. | resolved — NOPROMPT never prompts; a `UID`-without-`PWD` NOPROMPT connect is forwarded and the sidecar's `28000` is returned without prompting when the schema does not mark `PWD` required. | decision 4 |
| G22 | adversarial | Adding a field to `RunOptions`/`DialogPlan` breaks struct-literal callers. | resolved — initialize the field in `RunOptions::new` and `dialog_plan` and update the struct-literal test callers. | decision 3 |
| G23 | adversarial | `PWD` without `UID` is an inference error (`IM001`), so the missing-password rule cannot prompt for it; the reference would prompt. | resolved — record the `PWD`-without-`UID` non-prompt as a documented deviation in `docs/deferred/open.md`. | Consequences |
| G24 | adversarial | The counter-round draft used both `password_required` and `editable_keys` for the provider flag, contradicting itself. | resolved — standardize on `editable_keys` (a JSON array of schema property keys, default empty) throughout. | decisions 3, 5 |
| G25 | code-impact | `plan_connect` works from `Completion.values`, which omits undeclared keywords; the merged-values definition must use the raw maps. | resolved — merged values are the raw resolved DSN + explicit + schema defaults, not `Completion.values`. | decision 1 |
| G26 | code-impact | Inference on schema defaults could misclassify a family. | resolved — infer the alternative selector on the forwarded merged connection string (resolved DSN + explicit, or explicit-only with an explicit `DRIVER`), not schema defaults. | decision 1 |
| G27 | code-impact | The retry needs the resolved selection and password capability; duplicating it in ANSI and wide would drift. | resolved — a shared helper (or new `ConnectPlan` variant) returns the resolved selection/password-capability and owns the retry prompt, `update_server_name`, and echo; the retry re-runs `auth_config` when advertised. | decision 2 |
| G28 | code-impact | Reusing the failed sidecar connection binding would skip `bind_connection` and `replay_pre_connect_attributes`. | resolved — the retry forces a fresh sidecar connection binding (releasing the failed one) so `bind_connection` and `replay_pre_connect_attributes` run again and the autocommit mirror is replayed. | decision 2 |
| G29 | code-impact | The engine has no way to remove a stored DSN password from the prefill. | resolved — add a `clear_keys` option (or equivalent) to the engine and remove the password key from the DSN and explicit maps. | decision 2 |
| G30 | code-impact | The failed attempt's diagnostics are recorded on the DBC before the retry prompt. | resolved — clear them before opening the retry prompt. | decision 2 |
| G31 | code-impact | The mock sidecar's `legacy_connect` fails every connect when `mode` is `fail` or the string contains `FAIL`. | resolved — add a fail-once connect mode to the mock sidecar. | Test matrix |
| G32 | code-impact | The ABI test DLL is built without `test-seams`. | resolved — headless ABI assertions only; prompt/retry tests in the host harness. | Test matrix |
| G33 | code-impact | `provider_request` and `dialog_plan` signatures change; test callers construct `RunOptions` literally. | resolved — name the signature change and the struct-literal test caller update; `editable_keys` populates the provider flag. | decision 3 |
| G34 | code-impact | `plan_connect` and `DialogModel` would each need the password-property rule. | resolved — one shared password-property helper (key `PWD`, ASCII case-insensitive) used by both. | decisions 1, 3 |
