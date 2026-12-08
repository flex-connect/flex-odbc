# Static data-source authentication wire and host policy (Phase 8)

Task: `8-auth-wire-static`. Branch: `feat/data-source-auth-wire-static`.
Frozen contract for the coder; the architect owns this file.

Normative sources: ADR 0009 decisions 1-4 and 9 (frozen design), the Reference
digest and shared contract in `README.md`, and the ODBC reference pages cited
there. There is no SQL Server capture. OAuth2 acquisition, discovery, cache,
refresh, and the interactive flow are `oauth-flows.md`; this slice stops at
building and forwarding the material and at the auth-config exchange.

## Scope

- In scope: proto `AuthMaterial`/`ConnectRequest.auth = 3`, the hello
  capability bits, `auth_config` request/reply, host inference and precedence,
  secret-source resolution, Basic/UID-only/anonymous, bearer/API-key material,
  the auth-config merge, redaction, and the mock and sample routing defaults.
- Out of scope: OAuth2 config validation, discovery, PKCE, token requests,
  cache, refresh, browser/loopback consent, and the connect-entrypoint
  completion-mode policy (all `oauth-flows.md`).

## Frozen design

### 1. Inference and precedence (ADR 0009 §1)

The family is inferred from the completed connection string: the application's
string plus DSN values plus the `SQLConnect` `UID`/`PWD` arguments (ADR 0005
§6). Keys are ASCII case-insensitive; the first occurrence wins. The precedence
table is verbatim in `README.md`.

- Highest-precedence family whose defining condition is met wins. Lower-family
  keys are ignored, not an error.
- A selected family with a missing or invalid required key is `IM001`; no
  fall-through to a lower family.
- `PWD` without `UID` is `IM001`.
- A `UID` with an empty `PWD` value is Basic with an empty password; an absent
  `PWD` key is UID-only.
- An empty value counts as absent for token-source keys but not for
  `UID`/`PWD`.
- An unknown or vendor key (for example `Authentication=...`) is forwarded
  unchanged and selects no family.
- Inference runs before the auth-config exchange, so the host knows the family
  it would use and can merge the sidecar's answer.

### 2. Secret sources and precedence (ADR 0009 §2)

Applies to bearer tokens, API keys, and pre-acquired OAuth2 access/refresh
tokens. Highest first:

1. `<prefix>File` — the value is a path; the secret is the file's first line
   with leading and trailing ASCII whitespace removed.
2. `<prefix>Env` — the value names an environment variable; the host reads it.
3. `<prefix>` — the literal value.

- Only the highest-precedence key with a non-empty value is resolved; lower
  keys are ignored and not validated.
- If the selected source cannot yield a value (unreadable or empty file;
  unset/empty variable), connect fails `IM001`; no fall-through.
- A file path is absolute or relative to the configuration directory the
  property loader consulted (never the process CWD). No `~` or environment
  expansion.
- A literal secret is normal; it is still never logged.
- API keys additionally require `ApiKeyName`. `ApiKeyLocation` is `header`
  (default) or `query`; any other value is `IM001`.
- Bearer material is sent as `Authorization: Bearer <token>`; an API key as the
  named header or query parameter. Basic is the data source's native
  user/password mechanism; UID-only supplies the user without a password. The
  host contract is the family, not the HTTP header.

### 3. `AuthMaterial` and `ConnectRequest.auth` (ADR 0009 §3)

```proto
message ConnectRequest {
    string connection_string = 1;
    uint64 connection_id = 2;
    AuthMaterial auth = 3;          // new
}

message AuthMaterial {
    oneof kind {
        AnonymousAuth anonymous = 1;
        BasicAuth basic = 2;
        UidOnlyAuth uid_only = 3;
        BearerAuth bearer = 4;
        ApiKeyAuth api_key = 5;
        OAuth2Auth oauth2 = 6;
    }
}
message AnonymousAuth {}
message BasicAuth { string user = 1; string password = 2; }
message UidOnlyAuth { string user = 1; }
message BearerAuth { string token = 1; }
message ApiKeyAuth {
    string name = 1;
    string value = 2;
    ApiKeyLocation location = 3;
}
enum ApiKeyLocation {
    API_KEY_LOCATION_HEADER = 0;
    API_KEY_LOCATION_QUERY = 1;
}
message OAuth2Auth {
    string access_token = 1;
    string token_type = 2;          // "Bearer"
    int64 expires_at_unix_seconds = 3; // 0 = unknown
    string scope = 4;
    string issuer = 5;
}
```

- When `auth` is present it is authoritative: the sidecar uses it and must not
  parse credential keys out of `connection_string`. When absent, the sidecar
  keeps the legacy parse.
- Exactly one `kind` is set. A missing kind, an empty required field, or a
  `token_type` other than `Bearer` (case-insensitive) is a protocol error
  (`SQL_ERROR`/`HY000`). Required non-empty fields are `Basic.user`,
  `UidOnly.user`, `Bearer.token`, `ApiKey.name`, `ApiKey.value`,
  `OAuth2.access_token`, and `OAuth2.token_type`; `Basic.password` may be
  empty (ADR 0009 §1). This enumeration is frozen in "Resolved decisions".
- Material is per connection, sent once on `connect`; the sidecar holds only
  what the connection needs and zeroizes it on disconnect or free.
- Refresh tokens, client secrets, and `code_verifier` values never cross the
  wire. The sidecar receives one access token with its expiry.
- The connection string is still forwarded unchanged and is never logged.

### 4. Auth-config exchange and capability negotiation (ADR 0009 §4)

Pre-connect, after `alloc_connect` and before `connect`, once per connect.

```proto
message HelloRequest {
    // existing fields 1-3
    bool supports_auth_material = 4;   // host can send ConnectRequest.auth
    bool supports_auth_config = 5;     // host can send auth_config
}
message HelloResponse {
    // existing fields 1-3
    bool supports_auth_material = 4;   // sidecar understands ConnectRequest.auth
    bool supports_auth_config = 5;     // sidecar understands auth_config
}
```

- The full structured path (`auth_config`, then `auth`) requires both bits.
  `ConnectRequest.auth` is gated by `supports_auth_material` alone, so a
  material-only sidecar receives `auth` and no `auth_config`. The config bit
  alone is ignored and sends nothing. The host sends `auth_config` only when
  both bits are advertised.
- A sidecar with neither bit keeps the legacy path; an inferred bearer,
  API-key, or OAuth2 family then fails `IM001`. Basic, UID-only, and anonymous
  remain available through the connection string.
- `AuthConfigRequest` carries `connection_id` and the raw connection string;
  it carries no secret field and must not be logged.

```proto
message AuthConfigRequest {
    uint64 connection_id = 1;
    string connection_string = 2;
}
message AuthConfigResponse {
    bool success = 1;
    string sql_state = 2;
    string error_message = 3;
    repeated AuthMethod methods = 4;   // accepted families
    AuthMethod required = 5;           // AUTH_METHOD_UNSPECIFIED = none
    OAuth2Provider oauth2 = 6;
}
enum AuthMethod {
    AUTH_METHOD_UNSPECIFIED = 0;
    AUTH_METHOD_ANONYMOUS = 1;
    AUTH_METHOD_BASIC = 2;
    AUTH_METHOD_UID_ONLY = 3;
    AUTH_METHOD_BEARER = 4;
    AUTH_METHOD_API_KEY = 5;
    AUTH_METHOD_OAUTH2 = 6;
}
message OAuth2Provider {
    string issuer = 1;
    string authorization_endpoint = 2;
    string token_endpoint = 3;
    string default_scope = 4;
    string default_client_id = 5;      // public client id, never a secret
    repeated OAuth2Flow flows = 6;
}
enum OAuth2Flow {
    OAUTH2_FLOW_UNSPECIFIED = 0;
    OAUTH2_FLOW_AUTHORIZATION_CODE = 1;
    OAUTH2_FLOW_CLIENT_CREDENTIALS = 2;
}
```

Merge rules:

- An empty `methods` list means no auth configuration; the host uses only its
  own inference, presets, and explicit keys, as if the exchange had not
  happened.
- Explicit connection-string/DSN values always win; the sidecar fills only
  values the application and preset leave absent. A client secret, refresh
  token, or access token is never taken from the sidecar.
- If the application supplied no family key (the anonymous candidate) and the
  sidecar sets `required`, the host selects that family and acquires its
  material using the sidecar's provider metadata.
- If the application supplied an explicit family and the sidecar does not list
  it, or lists a different `required`, the sidecar rejects the connect with
  `SQL_ERROR`/`28000`; the host does not silently switch families.
- Exchange transport failure is `08001`. `success = false` is surfaced on the
  DBC with its own `sql_state` and no `connect` is sent. A malformed reply is
  `HY000`.
- The exchange is advisory for acquisition and authoritative for the sidecar's
  acceptance: the sidecar still validates the material it receives on
  `connect`.

### 5. Redaction and echo (ADR 0009 §9)

- All secret material is held behind `Secret<T>`; `DriverConfig` and any
  `AuthMaterial` builder redact it in `Debug`.
- Diagnostics name the key or source and never the value.
- The connection string is forwarded unchanged and never logged; no wire trace
  may print it.
- `OutConnectionString` echoes a secret only when the application supplied it
  and never adds a sidecar-supplied or acquired secret.

## Mock sidecar auth modes and sample routing defaults

Implement the modes in the `README.md` shared contract in
`test-harness/src/bin/mock_sidecar.rs`, following its existing single-mode
fault-injection pattern. The default `ok` mode advertises neither auth bit.

Sample routing defaults (all three CSV samples). Hello advertises
`supports_auth_material = true` and `supports_auth_config = true`. The
`auth_config` reply lists `AUTH_METHOD_ANONYMOUS` and `AUTH_METHOD_BASIC`,
`required = AUTH_METHOD_UNSPECIFIED`, and no OAuth2 provider. `connect` accepts
`AnonymousAuth` and `BasicAuth`; any other received kind is rejected with
`28000`. The samples validate a received `AuthMaterial` exactly as the mock
does (exactly one kind, non-empty required fields, `Bearer` `token_type`
case-insensitively) and reject a malformed one with `HY000`. When `auth` is
absent, the sample keeps its legacy connection-string parse and its existing
empty-string (`08001`) and `DSN=FAIL` (`28000`) checks. No sample logs the
connection string or the material.

Files to change: `samples/rust-sample/src/controller/mod.rs`,
`samples/rust-sample/src/view/response_factory.rs`,
`samples/rust-sample/src/backend/csv_backend.rs`;
`samples/csharp-sample/src/Controller/RequestRouter.cs` (pipe),
`samples/csharp-sample/src/Server/GrpcService.cs` (gRPC),
`samples/csharp-sample/src/View/ResponseFactory.cs`, and
`samples/csharp-sample/src/Backend/CsvBackend.cs`;
`samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java`,
`.../server/GrpcService.java`, `.../view/ResponseFactory.java`, and
`samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/CsvBackend.java`.

## Required tests

All waits are bounded (2 s). Config, environment, and process-global tests run
with `--test-threads=1`. Secret-file tests use `tempfile`.

### Unit (`sdk/src/**`)

Inference (new `sdk/src/odbc/auth.rs`; parser `sdk/src/setup/dsn.rs`):

| Test | Contract |
|---|---|
| `inference_selects_the_highest_family` | OAuth2 + API-key + bearer + UID/PWD selects OAuth2; API-key + bearer + Basic selects API key. |
| `inference_does_not_fall_through_on_a_defect` | A malformed selected OAuth2 key with UID/PWD present is `IM001`, not Basic. |
| `pwd_without_uid_is_im001` | A `PWD` key with no `UID` is a configuration defect. |
| `uid_with_empty_pwd_is_basic` | `UID` plus `PWD=` selects Basic with an empty password. |
| `uid_without_pwd_is_uid_only` | `UID` alone selects UID-only. |
| `no_credential_key_is_anonymous` | No credential key selects anonymous. |
| `unknown_and_vendor_keys_do_not_select_a_family` | `Authentication=...` is forwarded and anonymous is selected. |
| `keys_are_ascii_case_insensitive_and_first_occurrence_wins` | Mixed case matches; a repeated key uses its first value. |

Secret sources (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `token_source_precedence_is_file_env_literal` | For `BearerToken*`, `ApiKey*`, `OAuth2AccessToken*`, and `OAuth2RefreshToken*`, file beats env beats literal. |
| `selected_token_source_does_not_fall_through` | An unreadable/empty file is `IM001` with env and literal set; an unset/empty variable is `IM001` with a literal set. |
| `secret_file_is_first_line_ascii_trimmed` | Leading/trailing ASCII whitespace is removed; an empty result is `IM001`. |
| `relative_secret_paths_resolve_against_the_config_directory` | A relative path resolves against the consulted config directory, not the CWD; no `~`/env expansion. |
| `api_key_location_defaults_to_header_and_rejects_unknown` | Absent is `header`; `query` is accepted; any other value is `IM001`. |
| `api_key_requires_a_name` | An API-key family with no `ApiKeyName` is `IM001`. |
| `empty_value_is_absent_for_token_sources_but_not_for_uid_pwd` | `BearerToken=` counts as absent; `PWD=` still selects Basic. |

Wire shape (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `auth_material_builds_exactly_one_kind_per_family` | Each of the six families builds exactly one `kind` with the expected variant. |
| `auth_material_rejects_empty_required_fields` | Each required field in §3 empty is `HY000`; `Basic.password` may be empty. |
| `non_bearer_oauth2_token_type_is_hy000` | A `token_type` other than `Bearer` (any case) is `HY000`. |
| `oauth2_auth_carries_only_access_token_expiry_scope_issuer` | The built message has no refresh token, client secret, or `code_verifier`. |

Capability and merge (new `sdk/src/odbc/auth.rs`):

| Test | Contract |
|---|---|
| `auth_config_is_requested_only_when_advertised` | Both bits send `auth_config`; a config-only or material-only sidecar sends none. |
| `connect_auth_is_sent_only_when_advertised` | `supports_auth_material=true` sets `auth`; false omits it. |
| `material_bit_alone_permits_connect_auth_and_config_alone_is_ignored` | A material-only sidecar receives `auth` and no `auth_config`; a config-only sidecar receives neither. |
| `sidecar_with_neither_bit_keeps_the_legacy_path` | Bearer/API-key/OAuth2 inferred is `IM001`; Basic/UID-only/anonymous stay available. |
| `empty_methods_list_means_no_auth_configuration` | The host uses its own inference and explicit keys. |
| `explicit_values_win_over_sidecar_defaults` | Explicit client id, scope, and endpoints are not overwritten. |
| `sidecar_required_anonymous_is_selected_when_no_family_key_is_present` | No application family + `required = ANONYMOUS` selects anonymous. |
| `sidecar_required_family_without_a_material_source_is_im001` | No application family and `required = BASIC`, `UID_ONLY`, `BEARER`, or `API_KEY` is `IM001`; only `ANONYMOUS` and `OAUTH2` (with provider metadata) are satisfiable. |
| `auth_config_request_carries_connection_id_and_raw_string_with_no_secret` | The request has only `connection_id` and the raw string. |

Redaction (new `sdk/src/odbc/auth.rs`; `sdk/src/config.rs`; `sdk/src/secret.rs`):

| Test | Contract |
|---|---|
| `driver_config_debug_redacts_every_auth_secret` | No `PWD`, bearer, API-key, OAuth2 access/refresh, or client-secret value appears in `Debug`. |
| `auth_diagnostics_name_the_key_or_source_never_the_value` | A failed file/env source names the key/path and not the secret. |
| `out_connection_string_echo_adds_no_secret_the_application_did_not_supply` | An acquired or sidecar-supplied secret is never added to the echo. |

### ABI (`sdk/abi-tests/tests/auth_abi.rs`)

| Test | Contract |
|---|---|
| `structured_basic_auth_connects_through_the_dll` | Mock `auth-both`; `SQLConnect` with UID/PWD returns `SQL_SUCCESS`. |
| `sidecar_without_material_bit_reports_im001_via_diag_rec` | Mock `auth-none` + a bearer key: `SQL_ERROR`/`IM001` on the DBC. |
| `sidecar_rejection_reports_28000_via_diag_rec` | Mock `auth-reject`: `SQL_ERROR`/`28000`. |
| `auth_config_success_false_reports_its_sqlstate_via_diag_rec` | Mock `auth-config-fail`: `SQL_ERROR` with the reply's state. |
| `auth_config_transport_failure_reports_08001_via_diag_rec` | Mock `auth-config-hang`: `SQL_ERROR`/`08001`. |
| `malformed_auth_config_reply_reports_hy000_via_diag_rec` | Mock `auth-config-malformed`: `SQL_ERROR`/`HY000`. |
| `legacy_sidecar_still_connects_with_uid_pwd` | Mock `auth-none`; UID/PWD connects through the legacy path. |

### SDK conformance (`test-harness/tests/auth_wire.rs`)

| Test | Contract |
|---|---|
| `hello_capability_bits_are_read_from_the_sidecar` | Each mock auth mode exposes the expected bits. |
| `auth_config_is_exchanged_once_before_connect` | The report shows one `auth_config` before `connect`. |
| `connect_carries_the_inferred_family_authoritatively` | Mock `auth-both` + UID/PWD reports `auth basic` and connects. |
| `auth_material_suppresses_connection_string_credential_parsing` | The report records the material kind; the connection string is still forwarded unchanged. |
| `bearer_token_literal_is_sent_as_bearer_material` | The report shows `auth bearer` and never the token value. |
| `api_key_name_location_and_value_are_sent` | The report shows `auth api_key <name> <location>` and never the value. |
| `legacy_sidecar_without_bits_uses_the_connection_string` | Mock `auth-none`; Basic connects and no `auth_config` is sent. |
| `inferred_structured_family_without_the_material_bit_is_im001` | Mock `auth-none` + bearer: `IM001` and no `connect`. |
| `auth_config_success_false_posts_no_connect` | The report has no `request connect`. |
| `empty_methods_list_uses_host_inference` | Mock `auth-config-empty`; UID/PWD connects Basic. |
| `explicit_family_is_not_switched_on_a_sidecar_mismatch` | The report shows the application's family; the connect is rejected `28000`. |
| `auth_config_transport_failure_is_08001` | Mock `auth-config-hang`: `SQL_ERROR`/`08001`. |
| `malformed_auth_config_reply_is_hy000` | Mock `auth-config-malformed`: `SQL_ERROR`/`HY000`. |
| `secrets_never_appear_in_the_mock_report_or_diagnostics` | A sentinel token is absent from the report, sidecar stderr, and every diagnostic. |
| `out_connection_string_echoes_only_application_supplied_secrets` | An application `PWD` is echoed; an acquired secret is not added. |

## SQLSTATE matrix for this slice

| Condition | SQLSTATE |
|---|---|
| Host auth configuration defect (unknown/missing key, `PWD` without `UID`, unreadable/empty selected source, unset/empty selected variable, invalid API-key location) | `IM001` |
| Inferred bearer, API-key, or OAuth2 family with no `supports_auth_material` | `IM001` |
| Sidecar rejects the material at connect | `28000` |
| `AuthConfigResponse.success = false` | the reply's `sql_state` |
| Malformed `AuthConfigResponse` or `AuthMaterial` | `HY000` |
| Auth-config exchange transport failure | `08001` |
| Data source rejects Basic, UID-only, anonymous, bearer, or API-key material | `28000` |
| Token rejected by the data source after connect | `28000` on that call |

## Resolved decisions

- **`AuthMaterial` required fields.** Freeze the list in §3: `Basic.user`,
  `UidOnly.user`, `Bearer.token`, `ApiKey.name`, `ApiKey.value`,
  `OAuth2.access_token`, and `OAuth2.token_type` are non-empty;
  `Basic.password` may be empty and `Anonymous` has none. Rationale: §1 makes
  an empty `PWD` Basic with an empty password, and every other field is the
  material itself.
- **`supports_auth_config` without `supports_auth_material`.** The host sends
  no `auth_config`; the config bit alone is ignored. Rationale: the full
  structured path requires both bits, while `ConnectRequest.auth` is gated by
  the material bit alone.
- **Sidecar `required` with no provider metadata and no application key.**
  Only `ANONYMOUS` and `OAUTH2` are satisfiable; any other required value with
  no application family is a host configuration defect (`IM001`). Rationale:
  §4 acquires material only from the sidecar's OAuth2 provider metadata, and
  the reply carries no Basic/bearer/API-key secret.
- **`required = AUTH_METHOD_UNSPECIFIED`.** The host does not reject locally;
  it forwards the explicit family and the sidecar validates it on `connect`.
  Rationale: §4 makes the exchange authoritative for the sidecar's acceptance.
  Tests use consistent replies.
- **`required` names a family other than the explicit application family.**
  The host does not switch or reject locally; it forwards the application's
  explicit family and the sidecar rejects `28000` if it does not accept it.
  Rationale: §4 forbids a silent family switch.
- **`success = false` with an empty `sql_state`.** Treat the reply as
  malformed (`HY000`). Rationale: §8 maps a malformed `AuthConfigResponse` to
  `HY000`, and there is no state to surface.
