# Database and schema enumeration — sample adoption (Phase 6, slice 5)

Task: `6-schema-enumeration-samples`. Branch: `feat/schema-enumeration-samples`.
Status: implementation spec for slice 5 of
`docs/test-specs/phase-6/schema-enumeration.md` (the frozen contract).
Slices 1–4 landed in #686–#688 and the setup-engine exchange (#688); this slice
adopts the capability in the three samples, adds the cross-implementation
coverage the frozen spec names, and brings the current-facing docs up to date.

Normative sources, in order: the frozen slice spec
(`docs/test-specs/phase-6/schema-enumeration.md`, Sections "Frozen wire
contract", "Capability-absent and provider-cannot-enumerate outcomes" and
"Invariant states"), ADR 0019, and this file where the frozen spec leaves the
sample split open. ODBC defines no enumeration function, so there is no
reference page, no capture, no baseline, and no `REQUIRED_SCENARIOS` change.

## Architect scope decisions (2026-12-15)

The frozen spec does not fix which scope a sample serves; the architect settles
it here and records it in the delivery notes.

| Sample | Hello bit | Databases | Schemas | Why |
|---|---|---|---|---|
| Rust CSV starter (`samples/rust-sample`) | `false` (already) | `HYC00` defensive reply (already) | unsupported | The CSV fixture has no database or schema concept; its catalog is two tables in the unnamed schema |
| C# CSV starter (`samples/csharp-sample`) | `false` (explicit) | `HYC00` defensive reply | unsupported | Same CSV fixture as the Rust starter |
| Java H2 starter (`samples/java-sample`) | `true` | `supported = false` | `supported = true`, H2's real schemas | H2 has real schemas (`dbo`, `information_schema`, `public`; the fixture URL sets `DATABASE_TO_LOWER=TRUE`) and is the one backend that can demonstrate the end-to-end path |

The Java sample answers exactly one scope: `EnumerateScope::DATABASES` is
`supported = false, success = false` with empty SQLSTATE (the frozen W4 shape,
a normal answer), and `EnumerateScope::SCHEMAS` returns the H2 schema names.
The two CSV starters advertise nothing and never receive a probe; their
defensive `Enumerate` branch (Rust has one today) keeps an unexpected frame
from panicking.

A sample-side schema list is a flat display list: unique names, case-insensitive
ascending order, at most `max_items` names (`0` means the host default of
1,024), `truncated = true` when more exist. No paging, no caching, no values
logged.

## Required tests

Names are frozen. The coder places each test in the language's existing test
tree and runs it in that sample's own test command.

### Rust sample — `samples/rust-sample/src` (`#[cfg(test)]`)

| Test | Proves |
|---|---|
| `hello_omits_the_enumeration_capability` | `ResponseFactory::hello` sets `supports_enumeration: false` |
| `enumerate_request_is_refused_as_unsupported` | an `Enumerate` frame answers one `HYC00` failure envelope and does not panic |

### C# sample — `samples/csharp-sample/test`

| Test | Proves |
|---|---|
| `Hello_OmitsEnumerationCapability` | the hello reply's `SupportsEnumeration` is `false` |
| `Enumerate_ReportsUnsupported` | an `Enumerate` request answers one `HYC00` failure (defensive, mirrors the Rust starter) |

### Java sample — `samples/java-sample/src/test/java/dev/flexconnect/odbc`

| Test | Proves |
|---|---|
| `hello_advertises_enumeration` | the hello reply's `supportsEnumeration` is `true` |
| `enumerate_schemas_returns_sorted_unique_names` | `SCHEMAS` answers `supported = true, success = true` with `dbo`, `information_schema`, and `public` in case-insensitive ascending order, unique |
| `enumerate_databases_reports_unsupported` | `DATABASES` answers `supported = false, success = false` and no names (W4) |
| `enumerate_schemas_caps_at_max_items_and_reports_truncated` | a `max_items` below the schema count returns that many names plus `truncated = true`; a `max_items` at or above the count returns them all with `truncated = false` |

### Cross-implementation — `test-harness/tests/setup_schema_enumeration.rs`

The harness CLI's `--sidecar` tiers drive ODBC only, and enumeration is not an
ODBC function; no harness mode exists for the setup probe. The cross-implementation
tier therefore runs the host service against every sidecar the tier is already
configured with, through the existing `FLEX_ODBC_CONFORMANCE_SIDECARS` mechanism
and the existing `SidecarConfig::from_command` fixture (no new CLI mode, no
`test-harness/src` change). It skips (returns) when the variable is unset,
exactly as the tier is absent.

| Test | Proves |
|---|---|
| `configured_sample_sidecars_answer_enumeration_consistently` | for every command in `FLEX_ODBC_CONFORMANCE_SIDECARS`, `setup_engine::enumerate` over `DATABASES` and `SCHEMAS` never returns `Failed`; each outcome is `Unsupported` or an `Enumerated` whose names are unique and case-insensitively ascending, and whose `truncated` is `true` only when more names exist |

The per-sample unit tests above pin which sample serves which scope; the harness
test pins that the host service interoperates with each configured real sidecar.

## Documentation updates (current-facing)

- `docs/developer/sidecar-guide.md`: add the `supports_enumeration` row to the §5
  capability table and one enumeration subsection: the request/reply fields,
  the connection-scoped probe, the per-scope `supported` answer, the ordering,
  `max_items`/`truncated`, the no-probe-without-the-bit rule, and the sample
  matrix (Rust/C# CSV omit; Java serves `SCHEMAS`).
- `docs/archive/setup-dialog-plan.md`: retitle "Enumeration (ADR 0019, deferred)" to
  "Enumeration (ADR 0019)" and rewrite it as implemented; drop the "Nothing in
  this section is implemented yet … await project-owner sign-off" paragraph;
  drop the enumeration bullet from "Out of scope / deferred".
- `docs/archive/roadmap.md`: the out-of-scope bullet at the ADR 0019 paragraph says the
  implementation is deferred and the ADR sign-off pending — update to
  implemented (keep the ADR 0020 `ConfigDriver` pending wording); update the
  follow-up table row at line ~616 and the Phase 6 ledger row so neither says
  "implementation deferred" or "owner sign-off pending" for ADR 0019.
- `DEVELOPMENT.md`: the cross-implementation section and the sample capability
  matrix state that enumeration adoption is per sample (Rust/C# omit, Java
  serves schemas) and that the harness probe above runs when
  `FLEX_ODBC_CONFORMANCE_SIDECARS` is set.
- `docs/archive/deferred.md`: close the 2026-12-05 "Database/schema enumeration needs a
  wire probe" entry as resolved, naming the frozen spec, ADR 0019 (accepted
  2026-12-15), and the slices/PRs that landed it.
- `docs/archive/agent-changes/schema-enumeration-wire-rule.md`: the exact proposed
  wording for `.claude/rules/wire-protocol.md`, following the existing
  proposal format (Target, Status, Apply step, Replacement text, Before).
  The proposal adds `enumerate = 43` to the `Request` envelope list and
  `enumerate = 17` to the `Response` list, and adds one capability bullet:
  `HelloRequest.supports_enumeration = 12` / `HelloResponse.supports_enumeration = 15`,
  the host sends `EnumerateRequest { connection_id, scope, max_items }` only
  when the sidecar advertised the bit and only from the setup engine (never the
  connect path), `EnumerateResponse { supported, success, sql_state,
  error_message, names, truncated }` answers one scope, `supported = false` is
  a normal per-scope refusal, names are unique in case-insensitive ascending
  order bounded by `max_items` (0 means 1,024), `truncated` reports more exist,
  and a sidecar without the bit never receives a probe. No `.claude/` edit.

## Out of scope / no-change list

- No `proto/`, `sdk/`, export-table, handle-registry, transport, dialog,
  baseline, or capture change; no `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or
  `tools/sqlserver-baseline` change.
- No `.claude/` edit (the lane may not write it; the proposal above is the
  deliverable).
- No new harness CLI mode or `test-harness/src` change; the cross-implementation
  test uses the existing env-var and fixture mechanism.
- No caching, paging, or live host→provider callback; no second transport.
