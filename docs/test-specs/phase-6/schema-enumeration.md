# Database and schema enumeration (Phase 6, ADR 0019)

Task: `6-schema-enumeration-spec`. Branch: `feat/schema-enumeration-spec`.
Status: **frozen implementation spec**. ADR 0019 recommends the probe; it does
not decline it. This file freezes the wire request/reply, the host service, the
dialog seam, the provider exchange, the capability-absent and
provider-cannot-enumerate outcomes, the failure/fallback states, and the named
host and setup-engine tests that the later implementation slices must satisfy.
No implementation, proto, sample, mock, capture, or baseline change lands with
this slice. The 2026-12-05 `docs/deferred.md` entry stays open as the
implementation tracker.

Scope: an optional, sidecar-backed probe that lists databases or schemas as a
setup aid. It is not an ODBC entrypoint and adds no export, handle, or transport.

This fixture is host-internal: there is no SQL Server oracle for a setup-only
probe, so this spec follows the phase-1a–2a/phase-4 setup convention — no
capture, no scenario, no `REQUIRED_SCENARIOS`, no baseline, no `PENDING_REPLAY`,
no `tools/sqlserver-baseline` change.

Normative sources, in order: ADR 0019 (the four open decisions and the
invariant), ADR 0005 §§3–4 and 11 (schema-only render, no sidecar on render,
Test is an explicit click), and `docs/setup-dialog-plan.md` (provider contract,
no-spawn-on-render). The ODBC reference defines no database/schema enumeration
function, so it supplies no behavior here; where ADR 0019 leaves a detail open,
this spec fixes it and marks the choice as local.

## Reference

- None. Database/schema enumeration is driver-defined setup behavior, not an
  ODBC function. ADR 0019 is the normative design contract.
- Context: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
  (the setup surface; it defines no enumeration function).

## Reference digest

Verbatim from ADR 0019 §1. Do not paraphrase.

> The host sends `enumerate` only when the sidecar advertised the bit. A sidecar
> that does not advertise it never receives a probe; proto3's default `false` is
> the absence semantics. No protocol version bump, no required behavior, and no
> change to any existing request.
>
> Both peers advertise the bit so the direction is explicit even though only the
> sidecar's bit gates the request, mirroring how the existing capability pairs
> are documented.

Verbatim from ADR 0019 §2. Do not paraphrase.

> - **Connection-scoped.** Schemas are relative to a database, and a database
>   list is still answered through a session. The probe reuses the existing
>   `connection_id`; it does not invent a new session type.
> - **Separate from `SQLTables`/`SQLGetInfo`.** Those are application-facing,
>   ODBC-defined result sets with a fixed column contract and paging through
>   `fetch`. Enumeration is setup metadata: a flat, bounded, display-only list.
> - **Flat and bounded.** `max_items` (host default 1,024) bounds the reply, and
>   `truncated` says more exist. There is no paging: the list is for a control,
>   not for `SQLFetch`. The 64 MiB envelope cap still applies.
> - **Per-scope support in the reply.** The hello bit says the sidecar answers
>   the request at all; `EnumerateResponse.supported` is authoritative for one
>   scope, so a backend can offer databases but not schemas. `supported = false`
>   is a normal answer, not an error.
> - **Ordering is deterministic.** The sidecar returns unique names in
>   case-insensitive ascending order; the host preserves that order. The dialog
>   may sort again for display.
> - **The host does not rewrite the connection values.** The probe connects with
>   the values as given, exactly as Test does.

Verbatim from ADR 0019 §4. Do not paraphrase.

> - **The sidecar lacks the capability.** The host sends no request and the
>   service returns `Unsupported`. The dialog disables the list control with a
>   static note; nothing is logged as a failure and no diagnostic is posted.
> - **The sidecar advertises the capability but the scope is unsupported.**
>   `EnumerateResponse.supported = false` is mapped to `Unsupported`, same
>   behavior.
> - **The provider does not want to enumerate.** A provider that never asks the
>   host for enumeration (and never enumerates itself) behaves exactly as today.
>   The host service is offered, not required.
>
> A live attempt that fails is `Failed`, is shown inline like a failed Test, and
> leaves the dialog, the current values, and the last-good state unchanged. The
> SQLSTATE and message are informational for the dialog; they are never mapped
> to an installer error, a `ConfigDSN` failure, or a `SQLDriverConnect` return.

Verbatim from ADR 0019 §6. Do not paraphrase.

> - **Rendering** uses the property schema only (ADR 0005 §3). Opening a dialog
>   spawns no sidecar and calls no probe. Enumeration is an explicit user action,
>   like Test.
> - **Validation and persistence** are host-local and schema-driven. A missing,
>   unsupported, failed, or truncated enumeration is never a validation problem
>   and never blocks Save.
> - **Connecting** sends the merged connection string as today. The connect path
>   (`SQLConnect`, `SQLDriverConnect`) issues no `enumerate` request; enumeration
>   is not on the connect path.
> - **No SQLSTATE leaks.** An enumeration failure never becomes a return code,
>   installer error, or diagnostic on a DSN operation.

Verbatim from ADR 0019 §5. Do not paraphrase.

> - The host bounds the exchange to 8 enumeration round-trips per invocation;
>   exceeding it is a provider failure (`IM008` for prompt, installer error for
>   `ConfigDSN`), because the provider is not converging.
> - A provider that never emits the action is unchanged; providers may also
>   enumerate through their own backend and ignore the host service.

## Frozen wire contract (ADR 0019 §§1–2)

Proto (`proto/driver.proto`) gains exactly these additions; it changes nothing
else, and no existing request or response is modified:

```proto
// HelloRequest: the next free field is 12.
bool supports_enumeration = 12;   // the host can send EnumerateRequest

// HelloResponse: 12 is reserved (ADR 0017 §7), 13 is
// unimplemented_functions, and 14 is supports_certificate_auth.
bool supports_enumeration = 15;   // the sidecar can answer EnumerateRequest

enum EnumerateScope {
  ENUMERATE_SCOPE_UNSPECIFIED = 0;
  ENUMERATE_SCOPE_DATABASES = 1;
  ENUMERATE_SCOPE_SCHEMAS = 2;
}

message EnumerateRequest {
  uint64 connection_id = 1;       // an open connection
  EnumerateScope scope = 2;
  uint32 max_items = 3;           // 0 means the host default (1,024)
}

message EnumerateResponse {
  bool supported = 1;             // false: this scope is not offered
  bool success = 2;               // meaningful only when supported
  string sql_state = 3;           // empty on success
  string error_message = 4;
  repeated string names = 5;      // unique, UTF-8, stable order
  bool truncated = 6;             // more names exist beyond max_items
}

// Request oneof: Request.enumerate = 43 (the oneof uses 10–42).
// Response oneof: Response.enumerate = 17 (the oneof uses 10–16 and 30).
```

- The host sets `HelloRequest.supports_enumeration = true` on every hello; the
  bit advertises that the host can send the request and never gates anything.
- The host sends `EnumerateRequest` only when the sidecar's
  `HelloResponse.supports_enumeration` is `true`. Absent is `false`; no request
  is sent and no reply is awaited.
- Field numbers were the ADR's proposal and are now frozen. The proto slice
  reserves them and must not reuse `HelloResponse` field 12 (reserved by ADR
  0017 §7), field 13 (`unimplemented_functions`), or field 14
  (`supports_certificate_auth`). The implementation-time collision with field
  14 was resolved by the documented revision to field 15 (owner sign-off
  2026-12-15), not a silent renumber.
- `ENUMERATE_SCOPE_UNSPECIFIED` is never sent by the host. A reply may never
  carry it; an unknown or unspecified scope in a reply is well-formed but
  unexpected, so it maps to `HY000` (W7, `unexpected_reply_maps_hy000`), not to
  the undecodable-frame `08S01` class.
- The handler runs on the normal environment-serialized data path; it is a
  unary call on the existing TLS gRPC channel (ADR 0007 decision 6). It adds no
  transport.

## Frozen host service (ADR 0019 §3)

`sdk/src/setup_engine/enumerate.rs` (new). Names are frozen; private layout is
the coder's choice.

```rust
pub const DEFAULT_MAX_ITEMS: u32 = 1_024;
pub const DEFAULT_ENUMERATE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumerateScope { Databases, Schemas }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnumerateLimits {
    pub max_items: u32,   // 0 means DEFAULT_MAX_ITEMS
    pub deadline: Duration,
}

impl Default for EnumerateLimits { /* max_items: 0, deadline: DEFAULT_ENUMERATE_TIMEOUT */ }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerateOutcome {
    /// The sidecar did not advertise the capability, or the scope is not
    /// supported. Never an error.
    Unsupported,
    Enumerated { names: Vec<String>, truncated: bool },
    /// A live attempt failed. Informational; never blocks setup.
    Failed { sql_state: Option<String>, message: String },
}

/// The service: one transient environment -> sidecar -> connection ->
/// connect -> probe -> free. Never panics.
pub fn enumerate(
    driver_config: &DriverConfig,             // the resolved HKLM driver key
    values: &BTreeMap<String, String>,        // current dialog values, secrets included
    scope: EnumerateScope,
    limits: EnumerateLimits,
) -> EnumerateOutcome;
```

`DriverConfig` is the resolved HKLM driver key (`sdk/src/config.rs`); ADR 0019
names the parameter `ResolvedDriverConfig`, which has no such type in the
codebase, so this spec uses the real type. The service takes the resolved
config, never a DSN, `argv`, or the environment.

Behavior:

1. Resolve discovery from `driver_config` only. A missing or unusable
   configuration is `Failed` with the host's existing `IM002`/`IM001` and the
   same message the connect path records; it never allocates a sidecar.
2. Allocate one environment; this establishes the channel and the
   `hello`/`alloc_env` session. Read `HelloResponse.supports_enumeration`. If it
   is absent or `false`, return `Unsupported` without sending a connection
   request or an `EnumerateRequest`.
3. Otherwise allocate one connection and run the shared connect path with
   `values` exactly as given: the probe renders every value exactly as given
   (no value is dropped, substituted, or rewritten). The connect path runs
   under mandatory structured authentication: it sends `PWD` as Basic
   `AuthMaterial` and drops it (with every other secret key) from the wire
   connection string; a sidecar without `supports_auth_material` fails `IM001`
   (connect/auth failure, mapped to `Failed`). `values` may include `PWD` or
   tokens; nothing is logged and no value or secret appears in the outcome, a
   diagnostic, or a status string.
4. Send `EnumerateRequest { connection_id, scope, max_items }` where
   `max_items == 0` is sent as `0` (the sidecar and host both apply the host
   default) or as `DEFAULT_MAX_ITEMS`; the observable default is 1,024 either
   way. The host preserves the reply's `names` order and uniqueness; it does
   not re-sort, and it returns at most `max_items` names.
5. Free the connection, then the environment, on every path — success,
   unsupported, failed, and deadline — so the sidecar is reaped. This is the
   `HostConnectionTester` lifecycle (`sdk/src/odbc/connect.rs`), with the probe
   inserted between connect and free.
6. `limits.deadline` bounds the whole probe, independent of
   `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` (no ODBC handle is
   involved). A hung sidecar leaves the caller responsive.

No new transport, no handle-registry entry, no ABI change, no `odbc32` import,
no application-visible handle, and no export. The transient environment and
connection are host-internal, as Test's are.

## Frozen dialog seam (`sdk/src/setup_engine/dialog.rs`)

Mirrors the Test seam (`ConnectionTester`/`TestOutcome`/`ScriptedConnectionTester`)
so the dialog is testable without a window. Names are frozen.

```rust
/// The current inline enumeration state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerationStatus {
    /// Nothing has been listed in this dialog invocation.
    Idle,
    /// The last list action for `scope` succeeded.
    Listed { scope: EnumerateScope, names: Vec<String>, truncated: bool },
    /// The sidecar does not offer `scope`. The control is disabled for the
    /// rest of this dialog invocation; no further probe is sent.
    Unsupported { scope: EnumerateScope },
    /// The last attempt failed; shown inline like a failed Test.
    Failed { scope: EnumerateScope, sql_state: Option<String>, message: String },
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
pub struct ScriptedEnumerator { /* private */ }

impl ScriptedEnumerator {
    pub fn new(outcomes: impl IntoIterator<Item = EnumerateOutcome>) -> Self;
    /// The requests passed to `enumerate`, in order.
    pub fn observed(&self) -> &[EnumerateRequest];
}
impl Enumerator for ScriptedEnumerator { /* ... */ }

impl DialogModel {
    pub fn enumeration_status(&self) -> &EnumerationStatus;
    /// Human-readable status text; empty for Idle and complete lists; never
    /// contains a value or a secret. Exact strings: `setup-dialog-layout-polish.md` §5.
    pub fn enumeration_status_text(&self) -> String;
    /// Whether the list action is enabled for `scope` in this invocation.
    /// False after `Unsupported { scope }`; true after `Idle` or `Failed`.
    pub fn enumeration_available(&self, scope: EnumerateScope) -> bool;
    /// Reads the model's current values and calls `enumerator` exactly once.
    /// Never returns or changes a `DialogOutcome`, validation problem, value,
    /// or secret; the dialog stays open in every case.
    pub fn enumerate(
        &mut self,
        scope: EnumerateScope,
        enumerator: &mut dyn Enumerator,
    ) -> EnumerationStatus;
}
```

- `enumerate` passes the model's current `driver`, `values` (including
  secrets), and `secret_keys`, exactly like `test_connection`.
- `EnumerateOutcome::Enumerated` stores `Listed`; the status text is empty when
  `truncated = false` and carries the `"<Scope>: more exist."` note when
  `truncated = true` (the dialog may show the prefix).
- `EnumerateOutcome::Unsupported` stores `Unsupported` and
  `enumeration_available(scope)` becomes `false` for the rest of the dialog
  invocation. No diagnostic is posted.
- `EnumerateOutcome::Failed` stores `Failed` and keeps the control available so
  the user can retry, like a failed Test. The values, the validation problems,
  and the terminal action are unchanged.
- The Win32 adapter renders one `List…` control per offered scope, disables it
  when `!enumeration_available(scope)`, and shows `enumeration_status_text()`
  inline only when it is non-empty; when the text is empty the enumeration
  status control is hidden and reserves no height. The exact status text
  contract (Idle and complete lists are silent; truncated lists carry the
  "more exist" note; Unsupported and Failed show their inline text) and the
  multi-line, word-wrapped, complete status display are frozen in
  `docs/test-specs/phase-6/setup-dialog-layout-polish.md` §5–§6. Exact
  placement, labels, and which property a chosen name fills remain the
  implementation slice's UI decision; the geometry/status-display rules in
  `setup-dialog-layout-polish.md` are frozen. The adapter never constructs the
  production enumerator inside the window procedure; it is injected like
  `ConnectionTester`.
- The production enumerator resolves the driver config from `request.driver`
  and maps the `EnumerateRequest` to the service's
  `enumerate(driver_config, &values, scope, EnumerateLimits::default())`; it
  stores no
  capability cache between dialog invocations (ADR 0019 alternatives, caching
  rejected for v1).

## Frozen provider exchange (ADR 0019 §5)

The `flex-odbc-setup/1` contract stays one-shot. Two additions; everything else
is unchanged.

Response action (the provider requests a list instead of `ok`/`cancel`):

```json
{
  "contract": "flex-odbc-setup/1",
  "action": "enumerate",
  "enumeration": { "scope": "databases" }
}
```

Re-invocation request (the host adds the result to the request):

```json
{
  "contract": "flex-odbc-setup/1",
  "mode": "add",
  "values": { "Server": "localhost" },
  "enumeration": {
    "supported": true,
    "scope": "databases",
    "names": ["Sales", "Warehouse"],
    "truncated": false,
    "diagnostics": []
  }
}
```

- The request gains `enumeration: Option<EnumerationResult>`; it is absent
  (JSON `null`) on the first invocation and on every provider that never asks.
  `action` gains the lowercase string `enumerate`.
- The response gains `enumeration: Option<SetupEnumerateAction>`; it carries
  only `scope` (`"databases"` or `"schemas"`). `action: "enumerate"` without a
  scope is malformed (a dialog failure: `IM008` for prompt, installer error for
  `ConfigDSN`).
- `EnumerationResult` fields: `supported` (bool), `scope` (string), `names`
  (array of strings, empty when unsupported), `truncated` (bool),
  `diagnostics` (array of the existing `{severity, message}` objects).
- Mapping from `EnumerateOutcome`:
  - `Unsupported` → `supported: false`, empty `names`, `truncated: false`,
    empty `diagnostics`. The provider falls back to free text.
  - `Enumerated` → `supported: true`, the names and `truncated`, empty
    `diagnostics`.
  - `Failed` → `supported: true`, empty `names`, `truncated: false`, one
    diagnostic carrying the outcome's SQLSTATE and message (or the message
    alone when there is no SQLSTATE). It is an enumeration failure only.
- The engine re-invokes the provider with the result on the request. The
  provider then renders its own UI, requests a refresh with another
  `enumerate` action, or returns `ok`/`cancel` as today.
- The engine bounds the exchange to **8 enumeration round-trips per
  invocation**. The ninth `enumerate` action is a provider failure: `IM008`
  for `SQLDriverConnect` prompting, the installer error for `ConfigDSN`.
  This is the only place an enumeration exchange fails the dialog.
- A provider that never emits the action is byte-for-byte unchanged; it may
  also enumerate through its own backend and ignore the host service.

Frozen types (`sdk/src/setup_engine/provider.rs` needs no new module):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupAction { Ok, Cancel, Enumerate }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupEnumerateAction { pub scope: String }   // "databases" | "schemas"

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumerationResult {
    pub supported: bool,
    pub scope: String,
    pub names: Vec<String>,
    pub truncated: bool,
    pub diagnostics: Vec<SetupDiagnostic>,
}
// SetupRequest gains `pub enumeration: Option<EnumerationResult>`.
// SetupResponse gains `pub enumeration: Option<SetupEnumerateAction>`.
```

## Request/reply scenario table (wire)

| Id | Hello bit | Request | Reply | Host outcome |
|---|---|---|---|---|
| W1 | absent/`false` | none sent | none awaited | `Unsupported`; no probe on the wire |
| W2 | `true` | `scope: DATABASES` | `supported: true, success: true, names: [...]` | `Enumerated { names, truncated: false }` |
| W3 | `true` | `scope: SCHEMAS` | `supported: true, success: true, names: [...]` | `Enumerated { names, truncated: false }` |
| W4 | `true` | any scope | `supported: false` | `Unsupported`; no diagnostic |
| W5 | `true` | any scope | `success: false`, non-empty `sql_state` | `Failed { sql_state, message }` |
| W6 | `true` | names exceed `max_items` | `success: true`, prefix, `truncated: true` | `Enumerated { truncated: true }` |
| W7 | `true` | any scope | `success = false` with empty `sql_state`, `success = true` with non-empty `sql_state`, unspecified/unknown scope, or a different `Response` variant | `Failed { sql_state: Some("HY000") }` (well-formed but unexpected) |
| W8 | `true` | any scope | transport/TLS/frame error before a reply | `Failed { sql_state: Some("08S01") }`; sidecar shut down |
| W9 | `true` | any scope | no reply before `limits.deadline` | `Failed { sql_state: Some("HYT00") }` |
| W10 | any | none | — | the connect path (`SQLConnect`/`SQLDriverConnect`) sends no `enumerate` |

The reply's `names` are returned in the sidecar's order, de-duplicated by the
host (the first occurrence wins), capped at `max_items`, and only the capped
prefix is exposed. `truncated` is the reply's value; a host that had to drop
names because they exceeded `max_items` reports `truncated: true` regardless.

## Capability-absent and provider-cannot-enumerate outcomes

These are independent, non-fatal, and produce no diagnostic:

| Case | What happens | Setup surface |
|---|---|---|
| Sidecar omits `HelloResponse.supports_enumeration` | No connection and no `EnumerateRequest` are sent; `Unsupported` | List control disabled with a static note; save/connect unchanged |
| Sidecar advertises the bit but `supported = false` for the scope | `Unsupported` | Same: control disabled; no diagnostic; save/connect unchanged |
| Provider never emits `action: "enumerate"` | No host service call; the request/response is exactly as before | Unchanged dialog; provider owns its UI |
| Provider emits the action while the sidecar lacks the capability | The host service returns `Unsupported`; the re-invocation carries `supported: false` | Provider falls back to free text; the dialog stays open |
| Provider enumerates through its own backend | The host service is never called | Unchanged host behavior |

## Failure and fallback states (ADR 0019 §4)

First match wins. Every row leaves the dialog, the current values, the
validation problems, the last-good list, and the terminal action unchanged.
No SQLSTATE is posted as a `ConfigDSN`, `SQLDriverConnect`, or installer
diagnostic.

| Attempt | Outcome | Setup effect |
|---|---|---|
| Capability absent | `Unsupported` | list control disabled; save/connect unchanged |
| Scope unsupported | `Unsupported` | list control disabled; save/connect unchanged |
| Discovery/config unusable | `Failed` (`IM002`/`IM001`) | inline message; save/connect unchanged |
| Channel/TLS/handshake failure | `Failed` (`08001`/`08S01`) | inline message; save/connect unchanged |
| Connect/auth failure | `Failed` (connect SQLSTATE) | inline message; save/connect unchanged |
| Enumerate reply failure | `Failed` (reply SQLSTATE) | inline message; save/connect unchanged |
| Undecodable reply / protocol failure | `Failed` (`08S01`) | inline message; save/connect unchanged |
| Well-formed but unexpected reply | `Failed` (`HY000`) | inline message; save/connect unchanged |
| Deadline exceeded | `Failed` (`HYT00`) | inline message; save/connect unchanged |
| More names than `max_items` | `Enumerated { truncated: true }` | list shows the prefix and a "more exist" note |

Provider-surface failures keep their existing contract: a malformed response,
wrong contract, nonzero exit, or timeout is `IM008` for prompt and the installer
error for `ConfigDSN`; the 8-round-trip cap is the same class. A provider whose
re-invocation reports an enumeration `Failed` is not itself a failure.

## Invariant states (ADR 0019 §6)

| Action | Probe count | Observable |
|---|---|---|
| Open an add/configure/connect-prompt dialog | 0 | no sidecar spawned; no registry enumeration |
| Render or switch tabs | 0 | property schema only |
| Change a value, then Save | 0 | schema-driven validation and persistence unchanged |
| Test button | 0 `enumerate` (one connect/test session, as today) | `TestStatus` unaffected |
| List… click | 1 probe per click, except 0 after `Unsupported` | `EnumerationStatus` only |
| Save or connect after any enumeration outcome | 0 | the terminal action and return codes are unchanged |
| `ConfigDSN`/`ConfigDSNW` or `SQLDriverConnect` | 0 | no enumeration SQLSTATE on the DSN operation |

## Required tests

Names are frozen. The implementation slice places each in the file named; a
test may be split further but the named test must exist and pass.

### Host service — `sdk/src/setup_engine/enumerate.rs` (`#[cfg(test)]`)

| Test | Proves |
|---|---|
| `capability_absent_is_unsupported_without_a_request` | W1: absent bit → `Unsupported`; the scripted sidecar observes no `enumerate` |
| `databases_scope_returns_names_in_sidecar_order` | W2: names come back unchanged and ordered |
| `schemas_scope_returns_names` | W3: the schema scope uses the same path |
| `per_scope_unsupported_maps_to_unsupported` | W4: `supported = false` → `Unsupported`, no diagnostic |
| `truncated_reply_reports_truncated` | W6: `truncated = true` survives |
| `max_items_zero_applies_the_host_default` | 0 → 1,024 observable limit |
| `max_items_caps_forwarded_and_returned_names` | W6: the request carries `max_items`; the returned list is capped |
| `duplicate_names_keep_the_first_occurrence` | host de-duplicates and preserves order |
| `discovery_failure_maps_im002` | missing configuration → `Failed`/`IM002` |
| `unusable_configuration_maps_im001` | present but unusable → `Failed`/`IM001` |
| `channel_failure_maps_08001` | W8 class: channel establishment → `08001` |
| `transport_failure_maps_08s01` | W8: mid-call transport error → `08S01` |
| `connect_failure_maps_the_connect_sqlstate` | connect/auth → the connect path's SQLSTATE |
| `reply_failure_maps_the_reply_sqlstate` | W5: `success = false` → the reply's state and message |
| `malformed_reply_maps_08s01` | undecodable frame → `08S01` |
| `unexpected_reply_maps_hy000` | W7: contradictory reply, wrong response variant, or an unknown/unspecified scope → `HY000` |
| `deadline_maps_hyt00` | W9: a held reply → `HYT00` under a short deadline |
| `values_are_forwarded_unchanged` | the probe renders every value exactly as given (none dropped or substituted); `PWD` crosses as Basic material and is dropped from the wire connection string (`Server=db host;UID=user;`); a sidecar without `supports_auth_material` fails `IM001` → `Failed` |
| `outcome_and_status_contain_no_value_or_secret` | with `supports_auth_material` advertised and Basic material sent, no `PWD`/token appears in the outcome, message, or status text |

### Dialog seam — `sdk/src/setup_engine/dialog.rs` (`#[cfg(test)]`)

| Test | Proves |
|---|---|
| `dialog_render_sends_no_enumerate` | Invariant: constructing/first paint calls no enumerator; Idle status text is `""` (was `"No list requested."`) and the adapter hides the enumeration status control |
| `list_action_passes_current_values_and_scope` | `EnumerateRequest` carries the model's driver, values, secrets, scope |
| `enumerated_names_populate_without_touching_validation` | `Listed`; values and validation problems unchanged |
| `unsupported_disables_the_list_control` | `enumeration_available(scope)` false afterwards; one probe only |
| `failed_enumeration_is_inline_and_keeps_values` | `Failed`; control stays available; values/terminal action unchanged |
| `truncated_list_notes_more_exist` | `Listed { truncated: true }`; the status text is `"<Scope>: more exist."` |
| `status_text_never_contains_a_value_or_secret` | the inline text is value-free |
| `save_after_enumeration_is_unchanged` | terminal action and persisted values identical |
| `enumeration_status_text_is_silent_for_idle_and_complete_lists` | exact status text for Idle (`""`), `Listed { truncated: false }` (`""`), `Listed { truncated: true }` (`"<Scope>: more exist."`), `Unsupported`, and `Failed` with/without SQLSTATE; secrets redacted (`setup-dialog-layout-polish.md` §5) |
| `enumeration_status_control_hides_when_text_is_empty` | the adapter hides the enumeration status control when the text is empty and shows the complete text otherwise (`setup-dialog-layout-polish.md` §5–§6) |

### Setup-engine provider loop — `test-harness/tests/setup_engine.rs` (the prompt and `ConfigDSN` mappings live in `test-harness/tests/connection_driver_connect_prompt.rs` and `setup_config_dsn.rs`; the sdk crate cannot spawn the stub provider binary)

| Test | Proves |
|---|---|
| `provider_enumerate_action_returns_names_on_reinvocation` | the request's `enumeration` carries `supported: true` and the names |
| `provider_unsupported_is_supported_false_with_no_diagnostics` | `Unsupported` → `supported: false`, empty names/diagnostics |
| `provider_failed_enumeration_carries_diagnostics` | `Failed` → one diagnostic; the dialog is not failed |
| `provider_enumerate_round_trip_cap_is_im008` | prompt: the ninth action → `IM008` |
| `provider_enumerate_round_trip_cap_is_installer_error_for_configdsn` | `ConfigDSN`: the ninth action → installer error |
| `provider_without_enumerate_action_is_unchanged` | request/response bytes match the pre-change shape |

### Mock-sidecar wire tests — `test-harness/tests/setup_schema_enumeration.rs` (new)

| Test | Proves |
|---|---|
| `hello_request_advertises_enumeration_unconditionally` | the host's hello carries `supports_enumeration = true` even when the sidecar omits it |
| `enumerate_databases_returns_the_scripted_names` | W2 end to end over the real channel |
| `enumerate_schemas_returns_the_scripted_names` | W3 end to end |
| `enumerate_forwards_connection_id_and_max_items` | the request is connection-scoped and bounded |
| `enumerate_scope_unsupported_reply_is_unsupported` | W4 end to end |
| `enumerate_truncated_prefix` | W6 over the wire: prefix + `truncated` |
| `enumerate_frees_the_connection_and_environment` | teardown: `free_connect` when a connection was allocated, then `free_env` on every path; sidecar exits |
| `enumerate_hung_sidecar_times_out_hyt00` | W9; the call returns, the session is freed |
| `enumerate_transport_error_shuts_down_the_sidecar` | W8; later connects rebuild |
| `connect_path_sends_no_enumerate` | W10: a connect produces no `enumerate` frame |

Mock fixture contract (`test-harness/src/bin/mock_sidecar.rs`):

| Env | Behavior |
|---|---|
| unset | No `HelloResponse.supports_enumeration`; any `enumerate` frame is a test failure |
| `MOCK_SIDECAR_ENUMERATE=<name,...>` | Advertise the bit; answer `databases` with the comma-separated names in order |
| `MOCK_SIDECAR_ENUMERATE_SCHEMAS=<name,...>` | Advertise the bit; answer `schemas` with the names |
| `MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES=<scope,...>` | Advertise the bit; answer `supported: false` for the named scopes |
| `MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE` / `_MESSAGE` | Advertise the bit; answer `success: false` with that state/message |
| `MOCK_SIDECAR_ENUMERATE_HANG_MS` | Advertise the bit; hold the reply for that many milliseconds |

The mock returns at most `max_items` names and sets `truncated` when the
scripted list is longer. `MOCK_SIDECAR_REPORT` records each `enumerate` frame
like every other request so the no-probe tests can assert a zero count.

### Provider stub modes — `test-harness/src/bin/stub_setup_provider.rs`

| `--mode` | Behavior |
|---|---|
| `enumerate-databases` | First invocation: `action: "enumerate"`, `scope: "databases"`. Re-invocation with `enumeration` present: `ok`, echoing the received `enumeration` in `diagnostics`/values for the assertion. |
| `enumerate-unsupported` | Same action, then on re-invocation `ok`; the test asserts the request's `enumeration.supported == false` and empty `names`. |
| `enumerate-failed` | Same action, then on re-invocation `ok`; the request's `enumeration.supported == true` with one diagnostic. |
| `enumerate-forever` | Emit `action: "enumerate"` on every invocation, never `ok`; drives the 8-round-trip cap. |
| `enumerate-no-scope` | Emit `action: "enumerate"` with no `enumeration.scope`; a malformed provider response (`IM008`/installer error). |

## Replay plan

- Not applicable. There is no capture and no ODBC entrypoint.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: every scenario is a host-internal unit test or a mock-sidecar
  wire test. None is `replay == "flex"` or `portability == "portable"`.
- Slice-4 provider-loop tests: `provider_enumerate_action_returns_names_on_reinvocation`,
  `provider_unsupported_is_supported_false_with_no_diagnostics`,
  `provider_failed_enumeration_carries_diagnostics`,
  `provider_without_enumerate_action_is_unchanged` (stub-provider engine tests),
  `provider_enumerate_round_trip_cap_is_im008` (prompt),
  `provider_enumerate_round_trip_cap_is_installer_error_for_configdsn`
  (`ConfigDSN`), plus the `enumerate-no-scope` and direct provider-protocol
  coverage: each is `replay = none`, `portability = none`, and drives the stub
  provider with no baseline or `PENDING_REPLAY` entry.
- Assertions: direct Rust assertions on `EnumerateOutcome`,
  `EnumerationStatus`, the provider request/response JSON, and
  `MOCK_SIDECAR_REPORT` frame counts; no UI automation (ADR 0005 §11).

## Implementation slices (from ADR 0019 follow-ups, in order)

1. Proto + `hello` bit and `Sidecar` capability storage; mock capability and
   the mock `enumerate` handler with the fixture env vars above.
2. `sdk/src/setup_engine/enumerate.rs` with the named unit and mock-sidecar
   tests; wire the handler into request dispatch.
3. `DialogModel` enumeration seam and the Win32 `List…` control with the named
   dialog tests.
4. `sdk/src/setup_engine/engine.rs` provider `enumerate` exchange with the
   round-trip cap; provider stub modes and tests.
5. Sample capability adoption, the cross-implementation tier, and the
   `.claude/rules/` plus current-facing docs update.

## Out of scope / no-change list (the spec-only slice)

- No `proto/` change; no mock-sidecar, sample, export-table, handle-registry,
  or transport change.
- No `function-baselines.json`, `query-baselines.json`, `test-data/expected/*`,
  `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or `tools/sqlserver-baseline` change.
- No `.claude/` edit.
- No caching of enumeration results, no paging, no `SQLTables`/`SQLGetInfo`
  reuse, no live host→provider callback, and no second transport.
- The dialog control's placement and the property a chosen name fills are the
  implementation slice's UI decision, not frozen here; the layout and
  status-display rules in `setup-dialog-layout-polish.md` are frozen.

## Conflicts / pending

- The project owner accepted the four ADR 0019 decisions (capability
  negotiation, envelope placement, unsupported semantics, and setup-engine
  versus separate service) and the implementation gate on 2026-12-15; ADR 0019
  is Accepted. This spec freezes the accepted resolution.
- Field numbers are frozen in "Frozen wire contract"; the proto slice reserves
  them. The proposed `HelloResponse` field 14 collided with
  `supports_certificate_auth`, so it was revised to field 15 with owner
  sign-off (2026-12-15).
- `HelloResponse` field 12 is reserved by ADR 0017 §7, field 13 is
  `unimplemented_functions`, and field 14 is `supports_certificate_auth`; none
  is reused.
- No reference/capture conflict: ODBC defines no enumeration function, so ADR
  0019 governs the behavior. The 2026-12-05 `docs/deferred.md` entry stays open
  for the implementation and is not closed by this slice.
