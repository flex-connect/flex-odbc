# Windows integrated data-source authentication (Phase 8)

Task: `8-oauth-integrated-auth` (queue task `8-oauth-integrated-auth`). Branch:
`feat/oauth-integrated-auth`. Frozen test contract for the coder; the architect
owns this file.

Normative sources: ADR 0011 decisions 1, 2, 3 (integrated arm only), 4, 5, 7,
8, 9, and 10; ADR 0009 decisions 1, 4, and 8 where ADR 0011 extends them; the
Reference digest below; and the shared `README.md` contract in this directory.
There is **no ODBC entrypoint and no SQL Server capture** for this task. The
oracle is ADR 0011 plus the Microsoft ODBC reference. No
`function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no baseline scenario, no export-table change, and
no `test-data/expected/*` edit.

**Scope is the integrated family only.** Certificate authentication
(`CertificateAuth`, `StoreCertificate`, `FileCertificate`, `CertificateStore`,
`supports_certificate_auth`) is **not implemented in this task** and has no wire
form here. The only certificate behavior frozen in this spec is the host
inference fail-closed rule in §4: `CertificateAuth` is never built, and every
recognized certificate key is `IM001`.

## Reference

- `SQLDriverConnect`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- `SQLConnect`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- `SQLCancelHandle`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
- Appendix A, ODBC error codes:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `Returns`

`SQLDriverConnect`:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR,
> SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

`SQLConnect`:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or
> SQL_STILL_EXECUTING.

### `SQLDriverConnect` completion modes (Driver Guidelines)

> - SQL_DRIVER_PROMPT: The driver displays a dialog box, using the values from
>   the connection string and system information (if any) as initial values.
>   When the user exits the dialog box, the driver connects to the data source.
>   It also constructs a connection string from the value of the **DSN** or
>   **DRIVER** keyword in \***InConnectionString* and the information returned
>   from the dialog box. It places this connection string in the
>   \***OutConnectionString* buffer.
> - SQL_DRIVER_COMPLETE or SQL_DRIVER_COMPLETE_REQUIRED: If the connection
>   string contains enough information, and that information is correct, the
>   driver connects to the data source and copies \***InConnectionString* to
>   \***OutConnectionString*. If any information is missing or incorrect, the
>   driver takes the same actions as it does when *DriverCompletion* is
>   SQL_DRIVER_PROMPT, except that if *DriverCompletion* is
>   SQL_DRIVER_COMPLETE_REQUIRED, the driver disables the controls for any
>   information not required to connect to the data source.
> - SQL_DRIVER_NOPROMPT: If the connection string contains enough information,
>   the driver connects to the data source and copies \***InConnectionString*
>   to \***OutConnectionString*. Otherwise, the driver returns SQL_ERROR for
>   **SQLDriverConnect**.

### Dialog-cancel rule (`SQLDriverConnect`)

> If the user cancels a dialog box presented by the Driver Manager or the
> driver, **SQLDriverConnect** returns SQL_NO_DATA.

### Connection-string attribute rules (`SQLDriverConnect`)

> | **UID** | A user ID. |
> | **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |

### `SQLConnect` argument rules

> *UserName* [Input] User identifier.
> *Authentication* [Input] Authentication string (typically the password).

### `SQLDriverConnect` diagnostics (in context)

> | 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
> | 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the ***szMessageText* buffer describes the error and its cause. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
> | HYC00 | Optional feature not implemented | The driver does not support the version of ODBC behavior that the application requested. |
> | HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT. |
> | IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |

### `SQLConnect` diagnostics (in context)

> | 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |

### Appendix A error codes

> | 08001 | Client unable to establish connection | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
> | 28000 | Invalid authorization specification | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
> | HY000 | General error | All ODBC functions except:**SQLError** **SQLGetDiagField** **SQLGetDiagRec** |
> | HY008 | Operation canceled | All ODBC functions that can be processed asynchronously:**SQLBrowseConnect** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLDescribeCol** **SQLDescribeParam** **SQLDisconnect** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetData** **SQLGetTypeInfo** **SQLMoreResults** **SQLNumParams** **SQLNumResultCols** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLPutData** **SQLSetConnectAttr** **SQLSetPos** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | HYC00 | Optional feature not implemented | **SQLBindCol** **SQLBindParameter** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetEnvAttr** **SQLGetInfo** **SQLGetStmtAttr** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetConnectAttr** **SQLSetEnvAttr** **SQLSetPos** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | HYT00 | Timeout expired | **SQLBrowseConnect** **SQLBulkOperations** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLDriverConnect** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLForeignKeys** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetPos** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
> | IM001 | Driver does not support this function | All ODBC functions except:**SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |

### Reference-gap notes (not conflicts; ADR 0011 decides explicitly)

- The reference defines `IM001` as a Driver Manager state. ADR 0011 §8 reuses
  it for a host configuration defect and for a sidecar that cannot run SSPI,
  the same repo convention as ADR 0008 §5 and ADR 0009 §8. The spec follows
  ADR 0011.
- The reference returns `SQL_NO_DATA` when the user cancels a driver-presented
  dialog. ADR 0011 §5 applies that rule to a cancelled SSPI credential prompt,
  but a local connect cancellation via `SQLCancelHandle` is `HY008` (or `HYC00`
  without `supports_cancel`). The spec follows ADR 0011: `SQL_NO_DATA` for a
  prompt the user cancels, `HY008`/`HYC00` for `SQLCancelHandle`.
- The `SQLCancelHandle` page defines no `HYC00` row and leaves whether a cancel
  is processed to the driver and data source. The no-`supports_cancel`
  `HYC00` with no frame is therefore the host capability-gate contract from
  ADR 0009 decision 11 and ADR 0011, not a reference SQLSTATE.
- The reference defines `28000` as the data source rejecting the user
  identifier or authorization string. ADR 0011 §8 uses it for an insufficient
  ambient identity under `allow_ui = false`, rejected prompted credentials, and
  a rejected integrated identity. The spec follows ADR 0011.
- The reference is silent on SSPI, the sidecar split, and `allow_ui`; ADR 0011
  decisions 2 and 5 decide them.

## 1. Scope and family precedence (ADR 0011 §1)

There is no `Authentication`, `AuthType`, `AuthMethod`, or `AuthMode` selector.
The families are inferred from the completed connection string. The existing
six families are unchanged. This task adds exactly one:

| Precedence | Family | Defining condition | Material |
|---|---|---|---|
| 1 | Integrated | `Trusted_Connection` or `Integrated Security` is truthy | `IntegratedAuth` |
| 2 | Certificate | any recognized `Certificate*` key (deferred; §4) | never built in this task |
| 3 | OAuth2 | any `OAuth2*` key | unchanged |
| 4 | API key | `ApiKey` or `ApiKeyName` | unchanged |
| 5 | Bearer | `AccessToken` | unchanged |
| 6 | Basic | `UID` and `PWD` both present | unchanged |
| 7 | UID-only | `UID` present and `PWD` absent | unchanged |
| 8 | Anonymous | no credential key | unchanged |

- Integrated is the highest selector, above OAuth2. A truthy integrated
  selector wins and every lower-family key (`UID`/`PWD`, `OAuth2*`,
  `AccessToken`, `ApiKey*`, vendor keys) is ignored, not an error. The host
  does not copy ignored values into `AuthMaterial`; the connection string is
  still forwarded unchanged (§9).
- `Trusted_Connection` and `Integrated Security` are the selectors. Keys are
  ASCII case-insensitive and the first occurrence wins, like every other key.
- Truthy tokens, ASCII case-insensitive after trimming ASCII whitespace:
  `yes`, `true`, `sspi`, `1`. Falsey: `no`, `false`, `0`, empty.
- Any other value of a recognized key is `IM001` (a typo must not fall through
  to a weaker family).
- If one key is truthy and the other is present with a falsey value (for
  example `Trusted_Connection=yes;Integrated Security=no`), the keys disagree
  and the string is `IM001`. Both truthy agree on integrated. Both falsey or
  empty are ignored and are not credential keys; the string falls through to
  the existing families.
- The pre-existing rules stay: a selected family with a missing or invalid
  required key is `IM001` (no fall-through); an unknown or vendor key is
  forwarded and selects no family; a removed credential key is `IM001`
  (`auth-wire.md` §2).

## 2. Wire additions (additive, protocol v1; ADR 0011 §3-§4)

Only the integrated arm is added. The certificate arm and the certificate
hello bit are **not** added in this task.

```proto
message IntegratedAuth {
    // True when the completion mode permits the sidecar to show the OS
    // credential prompt. False for SQLConnect and SQL_DRIVER_NOPROMPT.
    bool allow_ui = 1;
}

message AuthMaterial {
    oneof kind {
        // existing arms 1-6
        IntegratedAuth integrated = 7;   // new
        // certificate = 8 is NOT added in this task
    }
}

enum AuthMethod {
    // existing values 0-6
    AUTH_METHOD_INTEGRATED = 7;          // new
    // AUTH_METHOD_CERTIFICATE = 8 is NOT added in this task
}

message HelloRequest {
    // existing fields 1-6; field 7 is supports_auth_refresh,
    // field 8 is supports_output_parameters
    bool supports_integrated_auth = 9;   // new: host can send IntegratedAuth
}
message HelloResponse {
    // existing fields 1-6; field 7 is supports_auth_refresh,
    // field 8 is supports_output_parameters
    bool supports_integrated_auth = 9;   // new: sidecar can run SSPI
}
```

- No `PROTOCOL_VERSION` bump: this is additive to protocol version 1.
- `supports_integrated_auth` is meaningful only with `supports_auth_material`.
  A bit set without the material bit is ignored; the host sends no
  `IntegratedAuth` and an inferred integrated family is `IM001`.
- The host sends `IntegratedAuth` only when both the material bit and the
  integrated bit are advertised. Otherwise an inferred integrated family is
  `IM001` (the sidecar cannot receive it).
- `IntegratedAuth` has no required field and carries no secret: no token, user
  name, password, or credential. Exactly one `kind` is set; a second kind is a
  protocol error.
- The sidecar owns the SSPI exchange and the identity; the host never runs SSPI
  and never sees a token (ADR 0011 §2).

## 3. `allow_ui` policy (ADR 0011 §5)

| Entrypoint / completion mode | `allow_ui` |
|---|---|
| `SQLConnect`, `SQLConnectW` | `false` |
| `SQLDriverConnect`, `SQLDriverConnectW` with `SQL_DRIVER_NOPROMPT` | `false` |
| `SQLDriverConnect`, `SQLDriverConnectW` with `SQL_DRIVER_PROMPT` | `true` |
| `SQLDriverConnect`, `SQLDriverConnectW` with `SQL_DRIVER_COMPLETE` | `true` |
| `SQLDriverConnect`, `SQLDriverConnectW` with `SQL_DRIVER_COMPLETE_REQUIRED` | `true` |

- `SQLConnect` has no driver prompt; the reference lists no completion mode for
  it. It always sends `allow_ui = false`.
- On cancellation of the prompt (the sidecar reports
  `OperationStatus = NO_DATA`), the host returns `SQL_NO_DATA` with no SQLSTATE.
  It does not post an error record.
- `allow_ui = false` with insufficient ambient identity, prompted credentials
  rejected, and a data source rejecting the identity are `28000`; a sidecar
  that cannot display an allowed prompt is `HY000` (ADR 0011 §8).

## 4. Certificate peer rule (fail closed; ADR 0011 §1, §8)

Certificate authentication is deferred. The host recognizes **exactly** these
five ADR 0011 keys, ASCII case-insensitive, by presence (even with an empty
value):

`CertificateStore`, `CertificateThumbprint`, `CertificateFile`,
`CertificateKeyFile`, `CertificatePassword`.

- Any recognized certificate key selects the deferred certificate family.
- Certificate keys with no truthy integrated selector are `IM001` with a
  diagnostic saying certificate authentication is not implemented. Never
  anonymous, never a lower family.
- A truthy integrated selector plus **any** recognized certificate key is
  `IM001`: the two are peer identity selectors and the v1 wire carries one.
- A falsey integrated key plus a certificate key is the certificate family, so
  `IM001`.
- The host builds no `CertificateAuth` and sends no certificate material.
- `CertificatePassword` stays in the connection-string redaction list (§9).

## 5. Auth-config merge (ADR 0011 §7)

- A sidecar may list `AUTH_METHOD_INTEGRATED` in `methods` and may set it as
  `required`.
- An empty `methods` list still means no auth configuration; the host uses its
  own inference.
- If the application supplied no family key (the anonymous candidate) and the
  sidecar sets `required = AUTH_METHOD_INTEGRATED`, the host selects
  integrated, sends `IntegratedAuth`, and applies the `allow_ui` policy. No
  material is acquired.
- Explicit connection-string/DSN keys always win. If the application supplied
  a different family and the sidecar requires integrated, the host forwards the
  application's family; the sidecar validates at connect and rejects with
  `28000`. The host never switches families.
- If the sidecar requires integrated but does not advertise
  `supports_integrated_auth`, the host fails `IM001` and sends no `connect`.

## 6. SQLSTATE matrix (ADR 0011 §8)

| Condition | SQLSTATE |
|---|---|
| Invalid `Trusted_Connection`/`Integrated Security` value, or the two keys disagree on truthiness | `IM001` |
| Integrated and any recognized certificate key both selected | `IM001` |
| Certificate key with no truthy integrated selector (certificate deferred) | `IM001` |
| Inferred integrated family with no `supports_integrated_auth` (or no `supports_auth_material`) | `IM001` |
| Sidecar `required = AUTH_METHOD_INTEGRATED` with no advertised integrated bit | `IM001` |
| Sidecar cannot run SSPI (no security package, unsupported platform) | `IM001` |
| Sidecar `AuthConfigResponse.success = false` | the reply's `sql_state` |
| `allow_ui = false` and the ambient identity is insufficient | `28000` |
| Prompted credentials are rejected | `28000` |
| Data source rejects the integrated identity | `28000` |
| Sidecar rejects the material at connect | `28000` |
| Connection or TLS breaks during the exchange | `08001` |
| Malformed `AuthMaterial` or an unexpected SSPI state | `HY000` |
| Sidecar cannot display a prompt the host allowed | `HY000` |
| Malformed `AuthConfigResponse` | `HY000` |
| Login timeout (`SQL_ATTR_LOGIN_TIMEOUT`) | `HYT00` |
| Host `SQLCancelHandle(SQL_HANDLE_DBC)` during connect, sidecar advertised `supports_cancel` | `HY008` |
| Host `SQLCancelHandle(SQL_HANDLE_DBC)` during connect, no `supports_cancel` (no frame, original deadline) | `HYC00` |
| User cancels the SSPI credential prompt | `SQL_NO_DATA` return, no SQLSTATE |

`08001` is connection establishment; `08S01` stays reserved for the transport
layer (ADR 0002). `IM001` is the repo's configuration-defect state.

## 7. Mock sidecar contract (frozen names)

Implemented by the coder in `test-harness/src/bin/mock_sidecar.rs`. The
default `MOCK_SIDECAR_MODE=ok` advertises no auth bit, preserving every
existing test.

### 7.1 Environment names

| Name | Values | Meaning |
|---|---|---|
| `MOCK_SIDECAR_AUTH_METHODS` | comma list; `integrated` accepted only when named | `auth_config.methods`; the default list stays exactly the existing six (anonymous, basic, uid_only, bearer, api_key, oauth2) |
| `MOCK_SIDECAR_AUTH_REQUIRED` | one family; add `integrated` | `auth_config.required` |
| `MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT` | `1` (truthy) | withhold `supports_integrated_auth` in auth modes for the `IM001` gate test |
| `MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME` | `ok` (default), `prompt_cancel`, `cannot_prompt`, `malformed`, `hold` | script the integrated connect outcome |
| `MOCK_SIDECAR_WITHHOLD_CANCEL` | `1` (truthy) | set the mock's `ServerConfig.advertise_cancel = false`, so its `hello` reply does not advertise `supports_cancel`; unset advertises cancel (default) |
| `MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL` | `1` (truthy) | compatibility remnant: cancel is advertised by default in every mode, so setting it changes no reply; retained so existing tests that set it keep passing |
| `MOCK_SIDECAR_AUTH_REJECT_FAMILY` | existing; add `integrated` | reject the connect with `28000` |

Outcome meanings: `ok` connects; `prompt_cancel` replies
`OperationStatus = NO_DATA` (host `SQL_NO_DATA`); `cannot_prompt` replies
success with `HY000`; `malformed` replies a malformed payload (host `HY000`);
`hold` holds the `connect` request without replying, for the login-timeout and
cancel tests. All auth modes advertise `supports_integrated_auth` when
`supports_auth_material` is advertised, unless
`MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT` is set. Cancel is advertised by
default in every mode; `MOCK_SIDECAR_WITHHOLD_CANCEL=1` withholds
`supports_cancel` for the no-cancel gate (§7.3).

### 7.2 Report lines

`MOCK_SIDECAR_REPORT` keeps every existing line and adds exactly:

- `auth integrated allow_ui=false`
- `auth integrated allow_ui=true`
- `integrated identity flex-test-integrated-identity`

The identity line is the fixed, synthetic **test identity fixture**
`flex-test-integrated-identity`, a constant string emitted only by the mock
after its own scripted identity exchange. It is never a real account or domain
credential, and the host never sends it; its presence proves the sidecar (not
the host) owns the exchange. The report records the received `allow_ui` and this
fixture only: never an SSPI token, a user name, a password, or any credential.
No sentinel secret may appear in the report, the mock's stderr, or any
`SQLGetDiagRec` text.

### 7.3 Server SDK cancellation advertisement

- `crates/flex-odbc-server`'s `ServerConfig` gains a public
  `advertise_cancel: bool`. Every literal construction site sets it to `true`,
  so the default is on and existing servers keep advertising cancel.
- After each `hello` handler reply, `service.rs` sets
  `HelloResponse.supports_cancel = config.advertise_cancel` instead of the
  unconditional `true`.
- No proto field change and no `PROTOCOL_VERSION` bump: this only makes the
  existing reply field configurable.
- The mock maps `MOCK_SIDECAR_WITHHOLD_CANCEL` (truthy) to
  `advertise_cancel = false`; unset maps to `true`.
- The no-cancel host path is therefore reachable end-to-end. With no
  `supports_cancel`, an in-flight connect makes `SQLCancelHandle` return
  `SQL_ERROR` and post no DBC diagnostic (the connect owns the DBC's records;
  `HYC00` is the `CancelOutcome::Unsupported` capability classification,
  asserted at the unit seam), sends no cancel frame, and leaves the original
  login deadline in effect (`HYT00`). The host sends a cancel only when the
  sidecar advertises `supports_cancel`.

## 8. Redaction and determinism

- `IntegratedAuth` carries no secret; it has only `allow_ui`.
- The connection string is forwarded unchanged and never logged. The host and
  the sidecar never print it, and no wire trace prints it.
- `Trusted_Connection` and `Integrated Security` are not secrets and may appear
  in a trace (ADR 0011 §9). `CertificatePassword` remains in the existing
  connection-string redaction list.
- Diagnostics name the key, never the value.
- A unique sentinel placed in an ignored credential key (for example a `PWD`
  alongside `Trusted_Connection=yes`) must not appear in the mock report, the
  mock's stderr, or any `SQLGetDiagRec` text.
- Determinism: no real network, no real Windows SSPI, no real credential
  prompt in the default gate. The mock scripts every outcome; the default gate
  stays hermetic. ABI/SDK tests that mutate process-global `MOCK_SIDECAR_*` run
  with `--test-threads=1`; waits are bounded at 2 s and login-timeout tests use
  a short `SQL_ATTR_LOGIN_TIMEOUT`.

## 9. Required tests

One test per line. Every test is in the default gate.

### Host unit (`sdk/src/odbc/auth.rs`; `sdk/src/odbc/connect.rs`)

Inference and certificate rule (`auth.rs`):

| Test | Contract |
|---|---|
| `integrated_is_the_highest_precedence_family` | `Trusted_Connection=yes` plus OAuth2, API-key, bearer, `UID`, and `PWD` keys selects integrated and ignores them. |
| `trusted_connection_and_integrated_security_both_select_integrated` | Either key alone with a truthy token selects integrated. |
| `integrated_tokens_are_ascii_case_insensitive_after_trimming` | ` YES `, `True`, `SSPI`, and `1` are truthy. |
| `falsey_integrated_values_are_not_selectors` | `no`, `false`, `0`, and empty select no family; `Trusted_Connection=no;UID=u;PWD=p` is Basic. |
| `unknown_integrated_value_is_im001` | `Trusted_Connection=maybe` is `IM001` with no fall-through. |
| `disagreeing_integrated_keys_are_im001` | A truthy key plus the other key present falsey is `IM001`. |
| `both_truthy_integrated_keys_agree` | Both truthy select integrated. |
| `both_falsey_integrated_keys_are_ignored` | Both falsey or empty are not credential keys and fall through. |
| `integrated_ignores_lower_family_keys_without_error` | Truthy integrated plus `UID`/`PWD`, `OAuth2*`, `AccessToken`, and `ApiKey*` selects integrated with no error and copies no ignored value. |
| `vendor_authentication_key_does_not_select_integrated` | `Authentication=...` is forwarded and selects no family. |
| `empty_integrated_key_value_counts_as_falsey` | `Trusted_Connection=` is falsey, not `IM001`. |
| `certificate_keys_without_integrated_are_im001` | Each of the five recognized certificate keys alone is `IM001`, not anonymous. |
| `integrated_plus_a_certificate_key_is_im001` | Truthy integrated plus each certificate key is `IM001`. |
| `certificate_rule_recognizes_exactly_the_five_adr_keys` | The five ADR keys match case-insensitively; an unrecognized `Certificate*` key is an unknown forwarded key. |

Wire and capability (`auth.rs`):

| Test | Contract |
|---|---|
| `integrated_material_builds_the_integrated_arm` | `IntegratedAuth` builds with `allow_ui` true and false. |
| `integrated_material_carries_only_allow_ui` | The message has no token, user, password, or credential field. |
| `integrated_material_passes_validation` | `build`/`validate_material` accepts an `IntegratedAuth` with either `allow_ui` value and requires no non-empty field (the `validate_material` arm is `Ok(())`). |
| `hello_fields_carry_supports_integrated_auth_in_both_directions` | `HelloRequest` and `HelloResponse` round-trip field 8 independently. |
| `protocol_version_remains_one` | The wire additions do not change `PROTOCOL_VERSION`. |
| `integrated_bit_is_ignored_without_supports_auth_material` | The integrated bit alone sends no `IntegratedAuth`; an inferred integrated family is `IM001`. |
| `integrated_material_is_sent_only_when_both_bits_are_advertised` | Material+integrated sends `IntegratedAuth`; material-only or integrated-only does not. |
| `required_integrated_without_the_bit_is_im001` | Sidecar `required = INTEGRATED` with no advertised integrated bit is `IM001`. |
| `sidecar_without_the_material_bit_rejects_integrated_im001` | No material bit plus an inferred integrated family is `IM001`. |

`allow_ui` policy (`connect.rs`):

| Test | Contract |
|---|---|
| `connect_sets_allow_ui_false` | `SQLConnect` and `SQLConnectW` send `allow_ui = false`. |
| `driver_connect_noprompt_sets_allow_ui_false` | `SQL_DRIVER_NOPROMPT` sends `allow_ui = false`. |
| `driver_connect_prompt_complete_and_complete_required_set_allow_ui_true` | The three prompting modes send `allow_ui = true`. |
| `wide_connect_entrypoints_share_the_allow_ui_policy` | `SQLConnectW` and `SQLDriverConnectW` follow the same table. |

Auth-config merge (`auth.rs`/`connect.rs`):

| Test | Contract |
|---|---|
| `anonymous_candidate_with_required_integrated_selects_integrated` | No family key plus `required = INTEGRATED` selects integrated. |
| `required_integrated_sends_integrated_material_and_applies_completion_policy` | The merge sends `IntegratedAuth` with the mode's `allow_ui`. |
| `explicit_family_wins_over_required_integrated` | An explicit Basic family is forwarded, not switched; the sidecar rejects `28000`. |
| `empty_methods_list_keeps_host_integrated_inference` | Empty `methods` leaves the host's integrated inference in effect. |

Redaction (`auth.rs`; `sdk/src/secret.rs`; `sdk/src/config.rs`):

| Test | Contract |
|---|---|
| `integrated_diagnostics_name_the_key_never_the_value` | An invalid integrated key names the key, never its value. |
| `integrated_material_debug_shows_only_kind_and_allow_ui` | `Debug` shows the variant and `allow_ui`, no secret. |
| `trusted_connection_and_integrated_security_may_appear_in_a_trace` | These two keys are not redacted. |
| `certificate_password_stays_in_the_redaction_list` | `CertificatePassword` is still redacted. |
| `integrated_sentinel_never_appears_in_diagnostics_or_debug` | A sentinel in an ignored credential key is absent from `Debug` and diagnostics. |
| `connection_string_is_forwarded_unchanged_and_never_logged` | `OutConnectionString` echo leaves the supplied `PWD` unchanged and is never logged; the wire string is separately redacted (`wire_connection_string` drops all seven secret keys). |

### ABI (`sdk/abi-tests/tests/auth_integrated_abi.rs`)

| Test | Contract |
|---|---|
| `integrated_connect_returns_success_through_the_dll` | Mock `auth-both`, `Trusted_Connection=yes`, `NOPROMPT`: `SQL_SUCCESS`. |
| `integrated_unknown_value_reports_im001_via_diag_rec` | `Trusted_Connection=maybe`: `SQL_ERROR`/`IM001`. |
| `integrated_plus_certificate_key_reports_im001_via_diag_rec` | `Trusted_Connection=yes;CertificateThumbprint=...`: `SQL_ERROR`/`IM001`. |
| `certificate_key_alone_reports_im001_via_diag_rec` | A certificate key with no integrated selector: `SQL_ERROR`/`IM001`. |
| `sidecar_without_integrated_bit_reports_im001_via_diag_rec` | `MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT=1`: `SQL_ERROR`/`IM001`, no `connect`. |
| `required_integrated_without_the_bit_reports_im001_via_diag_rec` | Required integrated plus the withheld bit: `SQL_ERROR`/`IM001`. |
| `noprompt_insufficient_identity_reports_28000_via_diag_rec` | `MOCK_SIDECAR_AUTH_REJECT_FAMILY=integrated`: `SQL_ERROR`/`28000`. |
| `prompt_cancel_returns_no_data_with_no_sqlstate_via_dll` | Outcome `prompt_cancel`: `SQL_NO_DATA`; `SQLGetDiagRec` record 1 is `SQL_NO_DATA`. |
| `cannot_prompt_reports_hy000_via_diag_rec` | Outcome `cannot_prompt`: `SQL_ERROR`/`HY000`. |
| `malformed_integrated_reply_reports_hy000_via_diag_rec` | Outcome `malformed`: `SQL_ERROR`/`HY000`. |
| `integrated_transport_break_reports_08001_via_diag_rec` | An existing transport-failure mode: `SQL_ERROR`/`08001`. |
| `integrated_login_timeout_reports_hyt00_via_diag_rec` | Outcome `hold` past a short `SQL_ATTR_LOGIN_TIMEOUT`: `SQL_ERROR`/`HYT00`. |
| `cancel_handle_during_integrated_connect_reports_hy008` | Outcome `hold` (cancel is advertised by default; `MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL=1` is a harmless no-op): `SQLCancelHandle(DBC)` returns `SQL_SUCCESS` and the connect reports `SQL_ERROR`/`HY008`. |
| `cancel_handle_without_supports_cancel_reports_hyc00` | Mock `auth-both`, `MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME=hold`, `MOCK_SIDECAR_WITHHOLD_CANCEL=1`, short `SQL_ATTR_LOGIN_TIMEOUT`; `SQLCancelHandle(SQL_HANDLE_DBC)` while the connect is held returns `SQL_ERROR` and posts no DBC diagnostic (the `HYC00` `CancelOutcome::Unsupported` classification is asserted at the unit seam in `sdk/src/odbc/ffi/cancel.rs`, not as an ABI record); the mock report contains no `request cancel` line; the connect then returns `SQL_ERROR`/`HYT00` on its login deadline. |

### SDK conformance (`test-harness/tests/auth_integrated.rs`)

| Test | Contract |
|---|---|
| `hello_advertises_the_integrated_bit_in_each_auth_mode` | Every material-advertising auth mode exposes `supports_integrated_auth`. |
| `withheld_integrated_bit_is_ignored_without_the_material_bit` | The withheld bit changes no other capability. |
| `integrated_connect_records_kind_and_allow_ui_false` | `NOPROMPT` reports `auth integrated allow_ui=false` and connects. |
| `integrated_connect_records_allow_ui_true_for_prompt_complete_and_complete_required` | The three prompting modes report `allow_ui=true`. |
| `connect_records_allow_ui_false` | `SQLConnect` reports `allow_ui=false`. |
| `integrated_connect_records_no_token_user_or_credential` | The report and diagnostics carry no sentinel, user, or credential. |
| `mock_owns_the_integrated_identity_fixture` | The report carries `integrated identity flex-test-integrated-identity`; the host request carries no identity. |
| `prompt_cancel_returns_no_data_and_stops_the_connect` | Outcome `prompt_cancel`: `SQL_NO_DATA` and no established connection. |
| `cannot_prompt_is_hy000` | Outcome `cannot_prompt`: `SQL_ERROR`/`HY000`. |
| `malformed_integrated_reply_is_hy000` | Outcome `malformed`: `SQL_ERROR`/`HY000`. |
| `reject_family_integrated_is_28000` | `MOCK_SIDECAR_AUTH_REJECT_FAMILY=integrated`: `SQL_ERROR`/`28000`. |
| `required_integrated_from_auth_config_selects_integrated` | No family key plus `required=integrated` sends `IntegratedAuth` with the completion-mode `allow_ui`. |
| `explicit_basic_with_required_integrated_is_28000_without_a_switch` | The report shows Basic; the connect is rejected `28000`. |
| `empty_methods_list_uses_host_integrated_inference` | Empty `methods` plus `Trusted_Connection=yes` connects integrated. |
| `connection_string_is_forwarded_unchanged` | The report's connection string equals the input, including `Trusted_Connection`. |
| `integrated_gate_is_hermetic` | No real SSPI, network, or prompt; the mock scripts every outcome. |

### Sample routing (`samples/rust-sample`, `samples/csharp-sample`, `samples/java-sample`)

The three samples advertise `supports_integrated_auth`, list
`AUTH_METHOD_INTEGRATED`, and accept the `integrated` marker on connect. The CSV
samples do **not** perform real SSPI: they route and acknowledge the marker, no
more. Each sample updates its README "Data-source authentication" section to
say so.

Rust (`samples/rust-sample/src/controller/mod.rs`, `.../backend/csv_backend.rs`):

| Test | Contract |
|---|---|
| `hello_advertises_supports_integrated_auth` | The controller hello sets the bit. |
| `auth_config_lists_integrated` | The reply lists `AUTH_METHOD_INTEGRATED`. |
| `accepts_the_integrated_marker` | `connect` accepts one `IntegratedAuth` and records `allow_ui`; no real SSPI. |
| `rejects_an_unknown_auth_family` | A non-accepted family is `28000`, as today. |

C# (`samples/csharp-sample/test/Controller/RequestRouterTests.cs`,
`test/Backend/CsvBackendTests.cs`):

| Test | Contract |
|---|---|
| `HelloAdvertisesSupportsIntegratedAuth` | The hello sets the bit. |
| `AuthConfigListsIntegrated` | The reply lists `AuthMethod.Integrated`. |
| `AcceptsTheIntegratedMarker` | `CsvBackend` accepts `IntegratedAuth`; no real SSPI. |
| `RoutesIntegratedConnectRequest` | The router dispatches an integrated `connect` to the backend. |

Java (`samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/RequestRouterTest.java`,
`.../backend/CsvBackendTest.java`):

| Test | Contract |
|---|---|
| `helloAdvertisesSupportsIntegratedAuth` | The hello sets the bit. |
| `authConfigListsIntegrated` | The reply lists `AUTH_METHOD_INTEGRATED`. |
| `acceptsTheIntegratedMarker` | `CsvBackend` accepts `IntegratedAuth`; no real SSPI. |
| `routesIntegratedConnectRequest` | The router dispatches an integrated `connect` to the backend. |

## 10. Definition of done

- Proto: `AuthMaterial.integrated = 7`, `IntegratedAuth { allow_ui = 1 }`,
  `AuthMethod.AUTH_METHOD_INTEGRATED = 7`, and
  `supports_integrated_auth = 9` in both hello messages. No
  `PROTOCOL_VERSION` bump and no certificate arm.
- Host: integrated inference and precedence, the certificate fail-closed rule,
  capability negotiation, the `allow_ui` policy, the auth-config merge, and the
  SQLSTATE mapping in §6.
- Mock: `integrated` accepted by `MOCK_SIDECAR_AUTH_METHODS` and
  `MOCK_SIDECAR_AUTH_REQUIRED` (the default methods list stays the existing
  six); the integrated bit advertised in each auth mode;
  `MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT`,
  `MOCK_SIDECAR_AUTH_INTEGRATED_OUTCOME`, and `MOCK_SIDECAR_WITHHOLD_CANCEL`
  (`MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL` stays as a harmless compatibility
  remnant); `MOCK_SIDECAR_AUTH_REJECT_FAMILY=integrated`; the report lines in
  §7.2.
- Server SDK: `ServerConfig.advertise_cancel` (every literal construction
  site sets `true`) drives `HelloResponse.supports_cancel` after each `hello`
  handler; no proto field change and no `PROTOCOL_VERSION` bump (§7.3).
- All three samples route the integrated marker and update their README
  claims.
- Every test named in §9 exists and passes with `--test-threads=1` where
  process-global environment is mutated.
- No baseline scenario, no `REQUIRED_SCENARIOS` change, no
  `function-baselines.json`/`query-baselines.json` change, and no
  `test-data/expected/*` edit.
- Gate (PowerShell): `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`; C# xunit and Java JUnit for the sample routing tests.

## 11. Deferred

- Certificate authentication: `CertificateAuth`, `StoreCertificate`,
  `FileCertificate`, `CertificateStore`, `CertificateThumbprint`,
  `CertificateFile`, `CertificateKeyFile`, `CertificatePassword`,
  `supports_certificate_auth`, and every certificate store/file behavior (ADR
  0011 §6, decision 10). This task only fails closed on the keys.
- Real SSPI (or any real credential prompt) in a sample backend; the CSV
  samples route the marker only.
- Kerberos delegation, S4U, impersonation, explicit SPN/package selection, and
  integrated authentication from a remote sidecar as the host user (ADR 0011
  decision 10).
- Host-owned SSPI token production and an `auth_token` request/reply for
  multi-round tokens.
- A connect-time certificate picker or enumeration; certificate selection by
  subject or issuer; a custom data-source CA or revocation policy; certificate
  rotation/reload without a new connection; combined client-certificate plus
  user/password (ADR 0011 decision 10).
- Encrypted client secrets, Windows Credential Manager, and certificate-store
  selection for the host-to-sidecar transport.
