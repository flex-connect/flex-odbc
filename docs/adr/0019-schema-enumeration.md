# 0019 — Optional sidecar-backed database and schema enumeration

- **Status:** Accepted (2026-12-15, project-owner sign-off). The project owner
  accepted the four decisions across §1–§5 and the implementation gate. No wire
  or implementation change lands with this ADR; `docs/deferred.md` (2026-12-05)
  stays open as the implementation tracker.
- **Date:** 2026-12-14
- **Deciders:** project owner (sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (IPC
  concurrency/cancellation), ADR 0005 (setup dialog), ADR 0007 (gRPC
  transport), `docs/setup-dialog-plan.md`, `docs/roadmap.md` Phase 6,
  `docs/deferred.md` (2026-12-05), `docs/test-specs/phase-6/schema-enumeration.md`
- **Wire impact:** none in this slice. A later implementation slice would add
  one capability bit pair to the `hello` exchange and one connection-scoped
  request/reply pair to the v1 envelope. No `proto/` file changes here.

## Context

ADR 0005 shipped the setup dialog without database or schema enumeration. The
dialog renders a declarative property schema and offers an explicit Test
button; it does not list the databases or schemas a backend knows. Users still
type those names by hand, and a typo is only caught by a connect. ADR 0005 §2
and §12, the phase-4 plan's out-of-scope section, and the 2026-12-05
`docs/deferred.md` entry all defer the feature to a wire probe and a host-side
service.

Listing databases or schemas needs a live query against the backend, which only
a sidecar can run. The host has no catalog of its own. Two facts constrain the
design:

1. **Enumeration is an optional setup aid.** Rendering a dialog and connecting
   must never depend on it. A driver that cannot enumerate must behave exactly
   as it does today.
2. **The protocol is version-1 gRPC with capability negotiation.** Optional
   behavior is gated by `hello` capability bits; there is no second transport
   (ADR 0007 decision 6). A v1 sidecar that predates enumeration keeps working
   and never receives a probe.

The setup engine also supports an out-of-process provider
(`flex-odbc-setup/1`, JSON over stdin/stdout). A provider is written in any
language, cannot link the Rust SDK, and has no callback channel into the host.
If the framework offers enumeration at all, it must reach a provider without a
new transport or a live callback.

## Decisions

### 1. Capability negotiation, not a protocol bump (open decision)

Enumeration is discovered by a `hello` capability, matching the existing
`supports_*` pattern (`supports_cancel`, `supports_static_cursor`, the auth
bits, `supports_bookmarks`, `supports_set_pos`):

- `HelloRequest.supports_enumeration` — the host can send an `enumerate`
  request.
- `HelloResponse.supports_enumeration` — the sidecar can answer one.

The host sends `enumerate` only when the sidecar advertised the bit. A sidecar
that does not advertise it never receives a probe; proto3's default `false` is
the absence semantics. No protocol version bump, no required behavior, and no
change to any existing request.

Both peers advertise the bit so the direction is explicit even though only the
sidecar's bit gates the request, mirroring how the existing capability pairs
are documented. Field numbers (the implementation slice reserves them):
`HelloRequest.supports_enumeration = 12` (12 is the next free field), and
`HelloResponse.supports_enumeration = 15` (field 12 is reserved, 13 is
`unimplemented_functions`, and 14 is `supports_certificate_auth`).

### 2. A connection-scoped `enumerate` entry in the v1 envelope (open decision)

The probe is a new entry in the version-1 envelope, not a reuse of an ODBC
catalog request or `get_info`:

```proto
enum EnumerateScope {
  ENUMERATE_SCOPE_UNSPECIFIED = 0;
  ENUMERATE_SCOPE_DATABASES = 1;
  ENUMERATE_SCOPE_SCHEMAS = 2;
}

message EnumerateRequest {
  uint64 connection_id = 1;      // an open connection
  EnumerateScope scope = 2;
  uint32 max_items = 3;          // 0 means the host default
}

message EnumerateResponse {
  bool supported = 1;            // false: this scope is not offered
  bool success = 2;              // meaningful only when supported
  string sql_state = 3;          // empty on success
  string error_message = 4;
  repeated string names = 5;     // unique, UTF-8, stable order
  bool truncated = 6;            // more names exist beyond max_items
}
```

Envelope entries (proposed): `Request.enumerate = 43` (the oneof uses 10–42)
and `Response.enumerate = 17` (the oneof uses 10–16 and 30).

Why this shape:

- **Connection-scoped.** Schemas are relative to a database, and a database
  list is still answered through a session. The probe reuses the existing
  `connection_id`; it does not invent a new session type. The setup flow
  already has the connect values, and the Test path already builds a transient
  session from them.
- **Separate from `SQLTables`/`SQLGetInfo`.** Those are application-facing,
  ODBC-defined result sets with a fixed column contract and paging through
  `fetch`. Enumeration is setup metadata: a flat, bounded, display-only list.
  Reusing a catalog request would couple setup to the cursor contract and force
  a page round-trip for a short list.
- **Flat and bounded.** `max_items` (host default 1,024) bounds the reply, and
  `truncated` says more exist. There is no paging: the list is for a control,
  not for `SQLFetch`. The 64 MiB envelope cap still applies.
- **Per-scope support in the reply.** The hello bit says the sidecar answers
  the request at all; `EnumerateResponse.supported` is authoritative for one
  scope, so a backend can offer databases but not schemas. `supported = false`
  is a normal answer, not an error.
- **Ordering is deterministic.** The sidecar returns unique names in
  case-insensitive ascending order; the host preserves that order. The dialog
  may sort again for display.
- **The host does not rewrite the connection values.** The probe connects with
  the values as given, exactly as Test does. It does not drop or substitute a
  database property to make a database list succeed; that would require the
  host to know backend-specific property meanings. A backend that needs a
  default database supplies one.

### 3. A host-side enumeration service beside the setup engine (open decision)

A new module, `sdk/src/setup_engine/enumerate.rs`, owns the probe. It is a
service beside the setup engine, not a method on the ODBC object model:

```rust
pub enum EnumerateScope { Databases, Schemas }

pub enum EnumerateOutcome {
    /// The sidecar did not advertise the capability, or the scope is not
    /// supported. Never an error.
    Unsupported,
    Enumerated { names: Vec<String>, truncated: bool },
    /// A live attempt failed. Informational; never blocks setup.
    Failed { sql_state: Option<String>, message: String },
}

pub fn enumerate(
    driver_config: &ResolvedDriverConfig,     // HKLM driver key
    values: &BTreeMap<String, String>,        // current dialog values
    scope: EnumerateScope,
    limits: EnumerateLimits,                  // max_items, deadline
) -> EnumerateOutcome;
```

The service owns a **transient** session and mirrors the existing
`HostConnectionTester` lifecycle in `sdk/src/odbc/connect.rs`: allocate one
environment, establish the sidecar (`hello`), allocate one connection, run the
shared connect path with the dialog's values, send `enumerate`, then free the
connection and environment on every path (success, unsupported, failure, and
timeout) so the sidecar is reaped. It reaches the sidecar through the
environment's host-internal handle and the existing `Sidecar::request`; it adds
no application-visible handle, no export, and no `odbc32` import.

- **No new transport.** The probe is a unary call on the same TLS gRPC channel.
- **No handle-registry or ABI change.** The transient environment and
  connection are host-internal, as Test's are. The export table is untouched.
- **Bounded.** A fixed, short host deadline (10 s) bounds the whole probe,
  independent of `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`, because
  no ODBC handle is involved. A hung sidecar leaves the dialog responsive and
  the outcome is `Failed`.
- **Secrets stay out.** `values` may include `PWD` or tokens and are forwarded
  exactly as a connect would forward them; they are never logged. Only names
  are returned.

The generic dialog calls the service directly from its "List…" action. The
provider bridge (§5) calls the same function, so a provider in any language
gets the host's enumeration without linking the SDK.

### 4. Unsupported is a first-class, non-fatal answer (open decision)

A provider that cannot enumerate answers "unsupported", and the setup surface
falls back to free text. These cases are independent:

- **The sidecar lacks the capability.** The host sends no request and the
  service returns `Unsupported`. The dialog disables the list control with a
  static note; nothing is logged as a failure and no diagnostic is posted.
- **The sidecar advertises the capability but the scope is unsupported.**
  `EnumerateResponse.supported = false` is mapped to `Unsupported`, same
  behavior.
- **The provider does not want to enumerate.** A provider that never asks the
  host for enumeration (and never enumerates itself) behaves exactly as today.
  The host service is offered, not required.

A live attempt that fails is `Failed`, is shown inline like a failed Test, and
leaves the dialog, the current values, and the last-good state unchanged. The
SQLSTATE and message are informational for the dialog; they are never mapped
to an installer error, a `ConfigDSN` failure, or a `SQLDriverConnect` return.
The failure classes are:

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

### 5. Out-of-process providers request enumeration from the host

The `flex-odbc-setup/1` contract stays one-shot: one process per dialog
invocation, JSON on stdin/stdout, no callback channel. Enumeration is added as
an optional, bounded request/response exchange inside that contract, not as a
new host→provider callback or a second transport.

A provider that wants a list responds with an enumerate action instead of
`ok`/`cancel`:

```json
{
  "contract": "flex-odbc-setup/1",
  "action": "enumerate",
  "enumeration": { "scope": "databases" }
}
```

The host runs §3's service against the request's current values and invokes the
provider again with the result added to the request:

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

- The provider then renders its own UI, requests a refresh with another
  `enumerate` action, or returns `ok`/`cancel` as today.
- `supported: false` carries the unsupported answer with empty `names`, so the
  provider falls back to free text.
- A live failure carries `supported: true` and `diagnostics`; it is an
  enumeration failure only, never a dialog or installer failure.
- The host bounds the exchange to 8 enumeration round-trips per invocation;
  exceeding it is a provider failure (`IM008` for prompt, installer error for
  `ConfigDSN`), because the provider is not converging.
- A provider that never emits the action is unchanged; providers may also
  enumerate through their own backend and ignore the host service.

The exact JSON is recorded in the phase-6 test-spec skeleton and finalized
with the implementation. No live host callback is added: it would be a second
transport and a new trust surface, both excluded by ADR 0007.

### 6. Rendering, saving, and connecting never depend on enumeration

This is the invariant the four decisions above protect:

- **Rendering** uses the property schema only (ADR 0005 §3). Opening a dialog
  spawns no sidecar and calls no probe. Enumeration is an explicit user action,
  like Test.
- **Validation and persistence** are host-local and schema-driven. A missing,
  unsupported, failed, or truncated enumeration is never a validation problem
  and never blocks Save.
- **Connecting** sends the merged connection string as today. The connect path
  (`SQLConnect`, `SQLDriverConnect`) issues no `enumerate` request; enumeration
  is not on the connect path.
- **No SQLSTATE leaks.** An enumeration failure never becomes a return code,
  installer error, or diagnostic on a DSN operation.
- **No implementation is required.** A sidecar, sample, or mock that never
  learns the capability produces the same dialog and the same successful
  connect as before; only the optional list is absent.

## Consequences

- A sidecar, sample, mock, or provider can adopt enumeration gradually; absence
  is invisible to setup and to every existing test.
- No driver export, ABI, handle-registry, or transport change. The wire gains
  one optional capability bit pair and one request/reply pair in a later slice.
- The setup engine gains one module and one provider exchange; the provider
  contract stays one-shot and backward compatible.
- The reply is bounded (`max_items`, the 64 MiB envelope cap), the transient
  session is freed on every path, and secrets are never logged.
- The four open decisions are now written down with a recommended resolution so
  the owner can accept or amend them before implementation.

## Alternatives considered

- **No negotiation; always send the probe.** Rejected: it breaks pre-existing
  sidecars and violates the optional-aid invariant.
- **Reuse `GetTablesRequest` or `GetInfoRequest`.** Rejected: both are
  ODBC-facing result-set contracts; enumeration is a flat setup list, and
  paging through `fetch` is needless.
- **Environment-scoped probe.** Rejected: schemas are database-relative, and a
  connection already exists on the setup Test path. Adding an env-scoped
  session type would duplicate lifecycle for no gain.
- **A live host→provider callback channel or a second transport.** Rejected:
  ADR 0007 makes gRPC the only transport; a callback is also a new trust
  surface.
- **Host-only enumeration with no provider access.** Rejected: a provider in
  another language could not populate its own UI.
- **Cache enumeration in the host between invocations.** Rejected for v1:
  freshness and secret handling are simpler when the probe is explicit and
  transient. Caching is a possible later optimization.
- **Required enumeration.** Rejected: it is the invariant above.

## Follow-ups

- Keep the 2026-12-05 `docs/deferred.md` entry open as the implementation
  tracker and point it at this ADR.
- Implementation slices, in order: proto + `hello` bit and `Sidecar` capability
  storage; `setup_engine::enumerate` with unit tests; the generic-dialog list
  control; the provider `enumerate` exchange; mock, sample, and conformance
  coverage; the `.claude/rules/` and current-facing docs update.
- Resolve the four open decisions with the project owner before the proto
  slice; this ADR records the recommended shape.
- No baseline, capture, or `PENDING_REPLAY` work: there is no SQL Server oracle
  for a setup-only probe (the phase-6 spec records this).
