# Database and schema enumeration (Phase 6, ADR 0019)

Task: `6-schema-enumeration-adr`. Branch: `feat/schema-enumeration-adr`.
Status: **specification skeleton**. This slice is documentation and design
only; the probe, the `hello` capability, the host service, the dialog control,
and the provider exchange are deferred. The 2026-12-05 `docs/deferred.md` entry
stays open as the implementation tracker.

Scope: an optional, sidecar-backed probe that lists databases or schemas as a
setup aid, its capability and absence semantics, the host-side service, the
out-of-process provider exchange, and the failure/fallback rules. ADR 0019 is
the contract. It is not an ODBC entrypoint and adds no export.

This fixture is host-internal: there is no SQL Server oracle for a setup-only
probe, so this spec follows the phase-1a–2a/phase-4 convention — no capture, no
scenario, no `REQUIRED_SCENARIOS`, no baseline, no `PENDING_REPLAY`, no mock
mode, no `tools/sqlserver-baseline` change in this slice.

Normative sources, in order: ADR 0019 (the four open decisions and the
invariant), ADR 0005 §§3–4 and 11 (schema-only render, no sidecar on render,
Test is an explicit click), and `docs/setup-dialog-plan.md` (provider contract,
no-spawn-on-render). The ODBC reference defines no database/schema enumeration
function, so it supplies no behavior here; where the ADR and the plan leave a
detail open, the implementation slice records it in this spec.

## Reference

- None. Database/schema enumeration is driver-defined setup behavior, not an
  ODBC function. ADR 0019 is the normative design contract.
- Context: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdsn-function?view=sql-server-ver17
  (the setup surface; it defines no enumeration function).

## Frozen contract (from ADR 0019)

- **Capability:** `HelloResponse.supports_enumeration` gates the probe. Absent
  or `false` means the host sends no request and the outcome is `Unsupported`.
- **Envelope:** a connection-scoped `EnumerateRequest { connection_id, scope,
  max_items }` and `EnumerateResponse { supported, success, sql_state,
  error_message, names, truncated }`, sent only when the sidecar advertised the
  capability.
- **Scopes:** `databases` and `schemas`; `supported = false` is a per-scope
  normal answer, not an error.
- **Host service:** `setup_engine::enumerate` owns a transient
  environment → sidecar → connection → connect → enumerate → free session and
  returns `Unsupported | Enumerated { names, truncated } | Failed { sql_state,
  message }`.
- **Provider:** `flex-odbc-setup/1` gains an optional `action: "enumerate"`
  request/reply exchange, bounded to 8 round-trips; a provider that never uses
  it is unchanged.
- **Invariant:** rendering, validating/saving, and connecting never call the
  probe and never see an enumeration SQLSTATE.

## Scenarios

| Id | Scenario | Proves |
|---|---|---|
| E1 | Capability absent | no request is sent; `Unsupported`; dialog falls back to free text |
| E2 | Capability present, databases | names populate the control; `truncated` false |
| E3 | Capability present, schemas | the same path with the schema scope |
| E4 | Per-scope unsupported | `supported = false` → `Unsupported`, not an error |
| E5 | More names than `max_items` | the bounded prefix is returned with `truncated = true` |
| E6 | Connect/auth failure | inline `Failed`; the dialog stays open; values unchanged |
| E7 | Channel/handshake failure | inline `Failed`; no panic; no lingering child |
| E8 | Undecodable or unexpected reply | transport/protocol failure is `08S01`; a well-formed but unexpected reply is `HY000`; both inline |
| E9 | Probe deadline exceeded | inline `Failed` (`HYT00`); the dialog stays responsive |
| E10 | Transient session teardown | the connection and environment are freed and the sidecar reaped on every path |
| E11 | No probe on render/save/connect | opening, saving, or connecting sends no `enumerate`; no sidecar on render |
| E12 | Provider enumerate exchange | the provider receives the list on re-invocation; `supported: false` falls back |
| E13 | Provider round-trip cap | more than 8 enumerate actions is a provider failure, not an infinite loop |
| E14 | Secrets never leak | the probe forwards values but logs/returns no secret and no value |

## Expected outcomes

| Call | Return / outcome | Diagnostic | Match |
|---|---|---|---|
| `enumerate(databases)` with the capability absent | `Unsupported` | none | no request on the wire |
| `enumerate(databases)` with the capability present | `Enumerated { names, truncated }` | none on success | names equal the mock's scripted list |
| `enumerate(scope)` where the reply sets `supported = false` | `Unsupported` | none | no diagnostic promoted |
| connect/auth rejection during the probe | `Failed { sql_state, message }` | inline only | never an installer error or DSN SQLSTATE |
| undecodable reply / protocol failure | `Failed { sql_state: "08S01", .. }` | inline only | no panic; sidecar shut down |
| well-formed but unexpected reply | `Failed { sql_state: "HY000", .. }` | inline only | no panic |
| deadline | `Failed { sql_state: "HYT00", .. }` | inline only | the dialog remains open |
| truncated list | `Enumerated { truncated: true }` | "more results" note | the prefix matches `max_items` |
| save or connect after any enumeration outcome | unchanged return | unchanged | probe count is zero on save/connect |

Exact assertion names, counts, and mock scripting land with the implementation
slice; this table is the contract the implementation tests must satisfy.

## Replay plan

- Not applicable. There is no capture and no ODBC entrypoint.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: none; the implementation is covered by host unit tests, a mock
  sidecar enumeration mode, and provider-conformance tests (reference-based,
  not baseline-based).

## Anticipated implementation surface (deferred)

- `proto/driver.proto`: the `hello` bit pair, `EnumerateScope`,
  `EnumerateRequest`/`EnumerateResponse`, and the envelope entries.
- `sdk/src/sidecar.rs`: store the sidecar's `supports_enumeration`.
- `sdk/src/setup_engine/enumerate.rs`: the transient-session service.
- `sdk/src/setup_engine/engine.rs`, `provider.rs`: the provider exchange.
- `sdk/src/setup_engine/dialog.rs`: the optional list control and inline status.
- Mock sidecar mode, sample capability bits, dialog unit tests, provider
  conformance, and a cross-implementation tier.

## No-change list (this slice)

- No `proto/` change; no mock-sidecar, sample, or export-table change.
- No `function-baselines.json`, `query-baselines.json`, `test-data/expected/*`,
  `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or `tools/sqlserver-baseline` change.
- No `.claude/` edit.

## Conflicts / pending

- The four ADR 0019 open decisions (capability negotiation, envelope
  placement, unsupported semantics, and setup-engine versus separate service)
  are recorded with a recommended resolution and await project-owner sign-off;
  the implementation slice should not start before that sign-off.
- Field numbers in ADR 0019 are proposed. The proto slice reserves them and
  must not reuse `HelloResponse` field 12 (reserved by ADR 0017 §7).
- No reference/capture conflict: ODBC defines no enumeration function, so ADR
  0019 governs the behavior.
