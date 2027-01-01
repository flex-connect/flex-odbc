# ADR 0015-0017 grill notes

Review record, not normative. The durable decisions belong in the ADRs; this
file records what an adversarial review of
[0015](../0015-sample-implementations-and-conformance-tiers.md),
[0016](../0016-performance-benchmarking.md), and
[0017](../0017-host-sql-normalization.md) settled, what it left open, and the
amendments the ADRs need before implementation starts. The three ADRs were
merged in PR #516 (`83b29db9`) in their original form; none of the amendments
below has landed yet.

Date: 2026-12-12. Scope: design only; no implementation was assessed.

## Method

Two independent agents reviewed the ADRs against the code, the reference, and
the captured fixtures:

- a griller produced 16 challenges (G1-G16) and, after each reply, a revised
  position;
- a responder verified every challenge against the named files and re-verified
  its own claims after being corrected;
- the coordinator resolved the one factual dispute (`{interval}`) directly
  against the Microsoft ODBC reference.

The review ran under the project-owner rule that a breaking change ships behind
a switch that runs both the old and the new path, with the old path removed
after the new one is proven.

## Outcome

No challenge remains fully open on technical grounds. Twelve are resolved and
four are partially resolved: each partial has either a narrow technical
definition left (G5, G6, G15) or an owner decision on scope or timing (G1).
Fourteen of the amendments are documentation changes to the ADRs; G2 and the
G5/G7 rules also imply harness and normalizer work.

The largest finding: the ADRs as merged describe end states ("unconditional",
"H2 only", "gates per push") without a mechanism, default, dual-path test,
drift guard, flip owner, or removal criterion. Each ADR needs a
**Migration and compatibility** section before implementation begins (G16).

## Agreed and settled

### Dialect transition (ADR 0017)

- Normalization is capability-negotiated, not unconditional at first. Add an
  additive `HelloResponse.supports_normalized_sql` bit; the host normalizes
  `SQLExecDirect`, `SQLPrepare`, and `SQLNativeSql` only when the sidecar
  advertises it. This follows the `supports_cancel` / `supports_auth_*`
  precedent and needs no protocol version bump.
- Default is raw passthrough (bit absent), so every version-1 sidecar keeps
  working unchanged.
- The wire impact line changes from "no proto change" to the additive field.
- The end state stays unconditional normalization; the capability and the raw
  branch are removed once no capability-absent sidecar ships.
- **Stage 2 landed 2026-12-13** (task `0-drop-normalized-capability`): the
  capability and the raw branch are gone, `HelloResponse` field 12 is reserved,
  and normalization is unconditional (ADR 0017 §7).

### Exact-text consumers are part of the migration

Every consumer that keys on captured text must be rekeyed for normalized SQL:
the mock's `REPLAY_CASES` and `GOLDEN_CASES`, the DirectQuery case fragments,
all three sample catalogs, and the sidecar guide. Rekeying
`direct-query-cases.json` alone (as ADR 0017 §6 says) is insufficient. One
catalog per dialect mode; never a dual lookup.

### H2 execution model (ADR 0015)

- The Java catalog selects the answer path per query: `H2_EXECUTABLE` (execute
  through H2 and convert JDBC values to typed cells) or `MODEL` (answer from
  the catalog). The catalog remains the only metadata source.
- `SET NOCOUNT`, `#temp` DML, hex/GUID literals, and any construct the
  normalizer leaves in T-SQL are `MODEL`. `{call ...}` procedures map to
  `CREATE ALIAS` routines described by the catalog.
- An exhaustive test asserts every one of the 722 replayable scenarios resolves
  to exactly one path; an unmarked scenario fails the test.

### Query fixture and comparator (ADR 0015)

The current query tier cannot carry the edge-case fixture: it reads every cell
as `SQL_C_CHAR`, errors on NULL, never asserts column metadata, and cannot bind
parameters. The fixture and runner must gain:

- per-column `typeCode`, `columnSize`, `decimalDigits`, `nullable`;
- a JSON `null` cell that reads as `SQL_NULL_DATA`, not an error;
- a `readAs` choice of `char` or `wchar` (`SQL_C_WCHAR` via `get_data_bytes`);
- an optional `parameters` array bound with `SQLBindParameter`;
- `SQLNumResultCols` / `SQLDescribeCol` assertions before reading rows;
- the existing 256-byte part-read and `01004` assertion in the query tier.

The old three cases stay runnable alongside the new fixture until the new
assertions are green.

### Acceptance bar and unattributed `HYC00`

- Java passes all 722 replayable function scenarios plus the query fixture,
  parameter cases, and lifecycle with zero skips.
- Java may not add a global `PENDING_REPLAY` entry; an unavoidable Java-only
  deviation goes to a separate `JAVA_PENDING` list with a coverage test, while
  the global list stays capture-versus-reference only.
- `--allow-unsupported` cannot attribute a host-generated `HYC00` to a backend.
  A starter advertises its gaps via `HelloResponse.unimplemented_functions`; the
  harness skips only a declared function that actually returns `HYC00`/`IM001`,
  and an unlisted function's `HYC00` fails even with the flag. Stale
  declarations must be exercised and must actually fail once. The mock and Java
  advertise nothing and reject the flag.
- `SQLGetFunctions` stays host-owned and reports driver support, per the
  reference; a backend's `HYC00` is a data-source limitation and requires no
  host change. The rule's "61 ids" against the table's 64 `true` entries is
  separate documentation drift.

### CLI consolidation (ADR 0015)

- No tier flags means lifecycle (step 0) plus every tier in one invocation.
- `--replay`, `--queries`, and `--parameters` remain deprecated hidden aliases
  during the transition; CI runs the unified form and one alias and asserts
  identical pass counts.
- A filter is added for bisection; the griller recommends `--case` staying
  query-only with a separate `--scenario`, tier-qualified (`query:<name>`,
  `function:<name>`) if a single knob is preferred. A no-match is an error;
  filtered runs are not CI acceptance.
- Aliases are removed after one release with no script, doc, or required-CI
  use.

### Performance gate (ADR 0016)

- `scripts/perf.ps1` is report-only by default; `-Compare <baseline>` compares
  and `-Enforce` exits non-zero.
- The CI `perf` job starts non-required; it is promoted after 20 consecutive
  green enforced runs across at least two runner images.
- The gate compares against the merge-base baseline, never the PR's own
  updated baseline. A scheduled job may open a baseline-refresh PR, but a
  reviewer approves the new numbers and machine tag; direct commits to `main`
  stay forbidden.
- `--local` means in-process mock setup plus host-local timing, not "no
  sidecar". Transports are `--library`, `--dll`, and `--dm`; the gate uses
  `--dll --local`.
- `MOCK_SIDECAR_MODE` defaults to `ok`; `bench` is opt-in and test-only, with a
  test that `bench` returns the same golden rows as `ok` and a floor/null
  control. The justification is corrected: DirectQuery JSON is parsed once
  through a `OnceLock`, so `bench` removes model and page construction, not
  protobuf or TLS.
- `tools/perf` is excluded from the root workspace (like `fuzz`), or the ADR
  states that clippy and tests build it.
- DM runs need a provisioning script modeled on `scripts/test-dm.ps1`; the tool
  loads `odbc32.dll` with `libloading` and the SDK never imports it.

### Other settled points

- The `ConnectionFactory` seam is removed from ADR 0015 and deferred to its own
  ADR with a stated contract and a shared golden test; `SidecarBackend` remains
  the implementer surface.
- The three-part quoted names (`"flex_odbc_test"."dbo"."customers"`) are
  Power BI DirectQuery translation corpus, mock-only, not a Java-strict
  requirement. Java does not claim DirectQuery support.
- H2 needs an explicit setup: a named in-memory database, lower-cased
  identifiers, a `dbo` schema, and the CSV fixture loaded; quoted identifiers
  are case-sensitive.
- `FETCH FIRST n ROWS ONLY` is valid ANSI without `ORDER BY`; SQL Server's
  OFFSET/FETCH ordering rule applies to its own parser, not the emitted
  dialect. The host normalizer must not invent an `ORDER BY`.

## Factual corrections accepted

These overturned earlier claims and must be reflected in the ADRs and specs:

- 794 flex/portable scenarios, 72 global `PENDING_REPLAY`, 722 runnable.
- The query tier already part-reads with a 256-byte buffer and asserts `01004`.
- `run_cli` drops lifecycle when a tier flag is set; `run_cli_sidecars` does
  not (`NoLifecycle` is only a config stub).
- The DirectQuery JSON is parsed once (`OnceLock`), not per request.
- The captured corpus uses lowercase `{ fn convert(..., sql_float) }`, so
  unwrapping it produces neither ANSI nor H2-executable text.
- `PENDING_REPLAY` is one global list and cannot express a Java-only deviation.

## Resolved factual dispute: `{interval}`

The responder claimed `{interval}` is not an ODBC brace escape. The Microsoft
reference says otherwise: the "Interval Escape Sequences" page defines the
escape as `{interval-literal}` with the grammar
`INTERVAL [+|-] interval-string interval-qualifier`, so `{INTERVAL '1' DAY}` is
the escape and the unbraced form is ordinary SQL. The normalize table must
cover the braced form or assign it explicitly to the sidecar.

## Still open

### Technical definitions

- **G5** — the exact policy for `{escape ...}` and `{call ...}`: translate or
  document as passed through and sidecar-owned. `{fn CONVERT}` maps to
  `CAST(expr AS <ANSI type>)` with an explicit type map; `{d}/{t}/{ts}` map to
  typed literals; `{oj}` unwraps; `{interval}` needs its own rule.
- **G6** — non-plain `TOP`: `TOP (n)` is equivalent, but `PERCENT`,
  `WITH TIES`, `TOP (@n)`, and `TOP` in nested/UNION/UPDATE/DELETE contexts
  each need an explicit rewrite-or-reject rule. `ISNULL` → `COALESCE` and
  `GETDATE()` → `CURRENT_TIMESTAMP` are semantic rewrites that contradict ADR
  0017's "no semantic rewriting"; neither appears in the captures, so drop them
  or move them to a deliberate-semantics subsection with golden cases.
- **G7** — the lexer and encoding rules in normative form: `]]` → `""`, an
  embedded `"` doubled, ANSI normalized on decoded characters and re-encoded
  `CP_ACP`, `SQLNativeSqlW` normalized on `[u16]` units with lone surrogates
  preserved, and negative golden cases (unterminated constructs, unrecognized
  passthrough, marker inside brackets, idempotence).
- **G15** — the metric and gate definition: tolerance values, the workload
  set, sample sizes, outlier policy, machine-tag fields, and the DM
  provisioning details.
- **G11** — the filter name and semantics (`--case` query-only plus
  `--scenario` versus a single tier-qualified knob).

### Owner decisions

- The H2 execution floor (which constructs must actually execute in H2) and
  when the backend default flips to `h2`.
- Whether a Java sample failure blocks an SDK-only PR, and approval of the
  `JAVA_PENDING` policy.
- Whether a human-readable unsupported-functions manifest is kept alongside
  `HelloResponse.unimplemented_functions`.
- The dialect default-flip schedule and whether the request-side
  `HelloRequest.supports_normalized_sql` mirror is added (the griller's
  position: the response bit alone is sufficient; an unused symmetric field
  invites false negotiation). **Decided 2026-12-13:** stage 2 landed; the
  response capability was removed entirely and no request-side mirror was
  added.
- Whether one prepared mock result makes `--local` a representative
  measurement.
- Performance-gate promotion timing and whether the nightly DM run ever gates.
- Whether the deferred seam ADR is scheduled now or later.

## Final status

| Id | Status | Reason |
|---|---|---|
| G1 | partial | H2 dispatch and 722 test agreed; execution floor and flip timing are owner calls |
| G2 | resolved | Extended query schema, NULL, wide, metadata, binding, and parameters |
| G3 | resolved | Sidecar-declared unimplemented list plus the mock strict oracle |
| G4 | resolved | Capability-negotiated normalization, raw default, dual paths |
| G5 | partial | CAST map and literal escapes agreed; `{interval}`, `{call}`, `{escape}` rules remain |
| G6 | partial | ORDER BY rule dropped; non-plain TOP and ISNULL/GETDATE remain |
| G7 | resolved | Escaping, CP_ACP versus UTF-16 units, lone surrogates, negative goldens |
| G8 | resolved | Three-part names are mock-only; H2 schema/folding setup added |
| G9 | resolved | 722 + fixture + parameters + lifecycle bar; `JAVA_PENDING` policy |
| G10 | resolved | Seam removed from 0015; deferred to its own ADR |
| G11 | resolved | Lifecycle step 0, aliases, parity guard; filter naming is a detail |
| G12 | resolved | Coverage matrix and mock `REPLAY_CASES`/`GOLDEN_CASES` migration |
| G13 | resolved | `--local` defined as in-process mock setup and host-local timing |
| G14 | resolved | Bench justification corrected; floor control and rows test |
| G15 | partial | Gate policy agreed; tolerance, workloads, DM provisioning remain |
| G16 | resolved | Migration sections accepted; complete once committed to the ADRs |

## Next steps

1. Amend ADR 0015, 0016, and 0017 in one documentation change: add the
   "Migration and compatibility" sections, correct the factual claims, and
   add the G5/G6/G7 rules. The amendments are merged only with that change;
   until then the ADRs remain as originally merged.
2. Implement in dependency order: normalizer and dialect capability (G4, G5,
   G7), query comparator (G2), Java H2 dispatch (G1), unsupported-function
   capability (G3), CLI consolidation (G11), performance tool (G15).
3. Settle the owner decisions before any default flips; the switches let the
   old and new paths run together until then.
