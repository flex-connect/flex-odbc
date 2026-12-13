# 0017 — Host SQL normalization to ANSI

- **Status:** accepted (2026-12-12, project-owner direction); amended
  (2026-12-13, stage 2 executed); amended (2026-12-13, interim host rejection of
  recognized T-SQL)
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Wire impact:** `HelloResponse` field 12 (the former
  `supports_normalized_sql`) is removed and reserved; the dialect carried by
  `ExecDirectRequest.query` and `PrepareRequest.query` is always the normalized
  ANSI subset, and `SQLNativeSql` always returns the normalized text. No
  `PROTOCOL_VERSION` change; text the normalizer does not recognize is
  forwarded unchanged.

## Context

Power BI, Tableau, and other BI tools emit T-SQL: `SELECT TOP n`, bracketed
identifiers, ODBC escape sequences (`{ fn ... }`), `ISNULL`, `GETDATE()`,
three-part names, and `CASE`. Today the host forwards application SQL
verbatim, so every sidecar that wants to serve those tools must implement
T-SQL handling itself.

The project owner directed on 2026-12-12 that the host normalize SQL to ANSI
before the wire, so sidecars process one dialect. The transition was
capability-negotiated and is now complete: normalization is unconditional
(§1, §7). The host is still database-agnostic in the sense that it does not
translate ANSI to a target dialect: the sidecar owns that second stage, because
only it knows its database.

`SQLNativeSql` was host-local and returned the input text unchanged before
normalization landed; it now returns the normalized text (§4).
The captured Power BI Import and DirectQuery traces provide a real T-SQL
corpus for the normalizer.

## Decision

### 1. Unconditional normalization before the wire

Every SQL-bearing host entrypoint normalizes its text before building a
request:

- `SQLExecDirect` and `SQLExecDirectW`;
- `SQLPrepare` and `SQLPrepareW`;
- `SQLNativeSql` and `SQLNativeSqlW`;
- any future host path that forwards SQL text.

Normalization is not negotiated and there is no raw branch. The protocol's SQL
dialect is always the normalized ANSI subset, and text the normalizer does not
recognize passes through unchanged (§2). There is no driver-key opt-in. The
protocol version stays 1: the former `HelloResponse.supports_normalized_sql`
bool (field 12) is removed and reserved, and a sidecar must neither read nor
advertise it.

The transition was capability-negotiated during the normalized-SQL epic (§7).
Stage 2 is complete: the capability and the raw branch are gone, as the owner
directed.

### 2. The normalizer is conservative, not a translator

- Rewrite only constructs it recognizes. Text it does not recognize passes
  through unchanged, byte for byte.
- Never reject or short-circuit a statement because it does not parse. The
  host is not a SQL validator. The one interim exception (removed at epic end,
  §7) is the recognized-construct rejection in §3: the host rejects a
  T-SQL-only construct it explicitly names, not a statement it fails to parse,
  and text it does not recognize still passes through.
- Idempotent: normalized ANSI in produces identical ANSI out.
- Preserve string literals, double-quoted and bracketed identifiers, and
  `--` / `/* */` comments. Reuse the lexer discipline already in
  `sdk/src/odbc/parameters.rs` (it already skips literals, quoted and
  bracketed identifiers, and comments when counting markers).
- Preserve `?` parameter markers in place; do not reorder parameters.
- Do no type analysis and no semantic rewriting. Where a rewrite would need
  type information, leave the text alone.
- Bracket-identifier escaping is decoded and re-encoded, not copied: `]]`
  inside `[...]` denotes a literal `]`, which the ANSI form writes as `""`
  inside the double-quoted identifier, and an embedded `"` in an already
  double-quoted identifier is doubled.
- The ANSI entrypoints normalize decoded characters: `SQLExecDirect` and
  `SQLPrepare` text is in the process ANSI code page (`CP_ACP`), so the host
  decodes it to characters, normalizes, and re-encodes `CP_ACP`.
- `SQLNativeSqlW` (and any wide entrypoint) normalizes on the UTF-16 code-unit
  (`[u16]`) sequence and preserves lone surrogates; it never round-trips
  through a Rust `String`, which would replace or reject them.

### 3. Initial mapping

| Input | Output | Notes |
|---|---|---|
| `SELECT TOP n ...`, `SELECT TOP (n) ...` | `... FETCH FIRST n ROWS ONLY` | Only a plain `TOP` whose operand is an integer literal in the outermost `SELECT` is rewritten. Appended to that query; the host never invents an `ORDER BY`. |
| `[identifier]` | `"identifier"` | ANSI delimited identifier; see the escaping rules in §2. |
| `{ fn CONVERT(expr, sql_type) }` | `CAST(expr AS <ANSI type>)` | Explicit type map below. |
| `{ fn name(args) }` (any other function) | `name(args)` | Braces and the `fn` keyword dropped; the function name and arguments are otherwise unchanged. |
| `{ d 'yyyy-mm-dd' }` | `DATE 'yyyy-mm-dd'` | |
| `{ t 'hh:mm:ss[.f...]' }` | `TIME 'hh:mm:ss[.f...]'` | |
| `{ ts 'yyyy-mm-dd hh:mm:ss[.f...]' }` | `TIMESTAMP 'yyyy-mm-dd hh:mm:ss[.f...]'` | |
| `{ oj <joined-table> }` | `<joined-table>` | Braces unwrapped; the join syntax is already ANSI. |
| `{ interval '...' <qualifier> }` | `INTERVAL '...' <qualifier>` | The braced form is the ODBC interval escape (`{interval-literal}`); the unbraced interval literal is ANSI. |
| `{ guid '...' }` | Unchanged | ANSI has no GUID literal; sidecar-owned, like `{call}` / `{escape}`. |
| `catalog.schema.table` | Unchanged | Already ANSI. |

`{call ...}`, `{escape 'c'}`, and `{guid '...'}` are passed through unchanged
and are sidecar-owned. Translating `{call}` needs the database's
procedure-call syntax, and translating `{escape}` means rewriting the
associated `LIKE` predicate into an `ESCAPE` clause; the conservative
normalizer does neither. `{guid '...'}` is supported only when the data source
supports the GUID type, per the reference. `docs/sidecar-guide.md` documents
these pass-throughs. The braced `{interval}` form is the ODBC escape per the
reference ("Interval Escape Sequences"), not ordinary SQL; the unbraced
`INTERVAL '1' DAY` is the ordinary SQL form the normalizer emits.

`{fn CONVERT}` uses this explicit type map, matched case-insensitively: the
DirectQuery trace writes `SQL_FLOAT` and the modeled case fragments write
`sql_float`.

| ODBC `sql_type` | ANSI target type |
|---|---|
| `SQL_CHAR` / `SQL_VARCHAR` / `SQL_LONGVARCHAR` | `CHAR` / `VARCHAR` / `CLOB` |
| `SQL_WCHAR` / `SQL_WVARCHAR` / `SQL_WLONGVARCHAR` | `NCHAR` / `NVARCHAR` / `NCLOB` |
| `SQL_DECIMAL` / `SQL_NUMERIC` | `DECIMAL` / `NUMERIC` |
| `SQL_SMALLINT` / `SQL_INTEGER` / `SQL_BIGINT` | `SMALLINT` / `INTEGER` / `BIGINT` |
| `SQL_REAL` / `SQL_FLOAT` / `SQL_DOUBLE` | `REAL` / `DOUBLE PRECISION` / `DOUBLE PRECISION` |
| `SQL_BIT` | `BOOLEAN` |
| `SQL_BINARY` / `SQL_VARBINARY` / `SQL_LONGVARBINARY` | `BINARY` / `VARBINARY` / `BLOB` |
| `SQL_DATE` / `SQL_TIME` / `SQL_TIMESTAMP` | `DATE` / `TIME` / `TIMESTAMP` |

A `sql_type` outside this map leaves the whole `{fn CONVERT(...)}` text
unchanged.

Deliberately **not** rewritten, still forwarded unchanged:

- `+` for string concatenation. It is also numeric addition; rewriting it
  needs types, which the host does not have. The sidecar owns it.
- Vendor functions, `NVARCHAR` literals, `OPTION (...)` clauses, and any
  construct not in the table above. These are not recognized as T-SQL-only.
- Text the normalizer does not recognize, byte for byte.

**Recognized T-SQL-only constructs — interim host rejection.** While the
normalized-SQL epic is in flight, the normalizer is map-or-reject for the
constructs it recognizes. `SQLExecDirect`/`SQLExecDirectW`,
`SQLPrepare`/`SQLPrepareW`, and `SQLNativeSql`/`SQLNativeSqlW` return
`SQL_ERROR`/`HYC00` with one diagnostic,
`T-SQL-only construct rejected by host SQL normalization: <construct>`, and
send no request. (The `SQLNativeSql` reference SQLSTATE table does not list
`HYC00`; this is a deliberate driver-defined choice, matching the other five
entrypoints.) The decision inspects only ordinary-text tokens: string
literals, `--` and `/* */` comments, and double-quoted or bracketed
identifiers are never inspected. The rejected constructs are:

- a statement-initial `SET` with a known T-SQL session directive (`SET
  NOCOUNT`, `SET XACT_ABORT`, `SET ANSI_NULLS`, `SET TRANSACTION ISOLATION
  LEVEL`, and the other recognized directives; a bare `SET` such as
  `UPDATE ... SET` is not statement-initial and forwards);
- a standalone `GO` batch-separator line;
- an unquoted `#name` / `##name` temp-table identifier;
- a `0x` binary literal;
- the bare `uniqueidentifier` type;
- every `TOP` clause that is not the mapped plain outermost `SELECT TOP n` /
  `TOP (n)` with an integer-literal operand: `TOP PERCENT`, `TOP WITH TIES`, a
  parameter or expression operand, and `TOP` in a nested, `UNION`/`EXCEPT`/
  `INTERSECT`, `UPDATE`, or `DELETE` context;
- `ISNULL(...)` and `GETDATE()` calls.

A rejected word used as an identifier (`SELECT top`, `isnull` without a
following `(`) and text the normalizer does not recognize (`OPTION
(RECOMPILE)`, vendor functions, `+`) still pass through. The rejection is
deleted when the normalized-SQL epic ends and §2 pass-through is restored
(§7); it is tracked in `docs/deferred.md`. Removing it returns `ISNULL` and
`GETDATE()` to pass-through, not to a rewrite: `COALESCE` changes NULL and
type behavior and `CURRENT_TIMESTAMP` changes evaluation semantics, both
contradicting §2's no-semantic-rewriting rule.

`FETCH FIRST n ROWS ONLY` is valid ANSI without `ORDER BY`; SQL Server's
OFFSET/FETCH ordering rule belongs to its own parser, not the emitted dialect.

A sidecar that cannot execute a construct that passed through returns
`HYC00` (unsupported) or `HY000` with a diagnostic; it does not receive a
guarantee that the text is valid ANSI.

### 4. `SQLNativeSql`

`SQLNativeSql` and `SQLNativeSqlW` return the same normalized text the host
puts on the wire. They stay host-local with no round trip. Their ABI tests and
the reference-behavior documentation cover the normalized return. If a
future application needs the sidecar's final target-dialect SQL, that is a
separate request and a separate decision; this ADR does not add one.

### 5. Protocol contract

`docs/sidecar-guide.md` defines the ANSI subset a sidecar receives, including
the mapping and escape tables above and the explicit passthrough list. The wire
rules note that the query text is always the normalized subset, not the
application's original text. During the interim rejection (§3), the recognized
T-SQL-only constructs never reach a sidecar on any SQL-bearing request. The
protocol version does not change; the former `supports_normalized_sql` field is
removed and reserved.

### 6. Test corpus

- A golden table of T-SQL input → ANSI output, including literals, comments,
  bracketed identifiers, plain `TOP n` / `TOP (n)`, every escape in §3, and
  idempotence.
- Negative golden cases: unterminated strings, identifiers, and comments pass
  through unchanged; an unrecognized construct or escape passes through
  unchanged; a `?`-looking byte inside a bracketed identifier is not treated
  as a parameter marker; a non-plain `TOP` form is rejected under the interim
  rule in §3 (and returns to pass-through when that rule is removed); and
  normalized ANSI input normalizes to itself.
- Rejection golden cases: each recognized T-SQL-only construct in §3, each
  rejected word inside a literal, comment, or quoted/bracketed identifier (not
  inspected), and the forward of unrecognized text; ANSI and wide (a lone
  surrogate next to a rejected construct).
- A wide-input test normalizes `[u16]` text with a lone surrogate and asserts
  the surrogate survives, and an ANSI-input test asserts a `CP_ACP` round-trip
  for a character outside ASCII.
- The captured Power BI Import and DirectQuery queries replay through the
  normalizer before they reach the mock.
- When the normalizer lands, every exact-text consumer in §7 is rekeyed to the
  normalized shapes. The capture itself is unchanged.

### 7. Migration and compatibility

Normalization shipped as a dual path behind an additive capability and then
flipped to the unconditional end state in stage 2:

- **Stage 1 — dual path (complete, removed).** The sidecar-capability change
  added `HelloResponse.supports_normalized_sql` to the proto without a
  `PROTOCOL_VERSION` bump. The host normalized only when the connected
  sidecar's handshake advertised it and forwarded raw text when the bit was
  absent. The harness ran both dialect modes and a handshake-negative test
  proved an absent bit selected raw.
- **Exact-text consumers are part of the migration.** Every consumer that
  keys on captured SQL text is rekeyed together: the mock's `REPLAY_CASES`
  and `GOLDEN_CASES`, the DirectQuery case fragments
  (`test-data/power-bi/direct-query/direct-query-cases.json`), all three
  sample catalogs, and `docs/sidecar-guide.md`. Every catalog keys on the
  normalized text; no lookup falls back to the application's original text.
- **The corpus is not ANSI.** The DirectQuery trace and the modeled case
  fragments both carry `{ fn convert(..., SQL_FLOAT/sql_float) }`; the
  `CONVERT` type map in §3 is what makes the normalized text executable, so
  the map and its golden cases land with the normalizer, not later.
- **Stage 2 — unconditional (landed 2026-12-13).** No capability-absent
  sidecar ships, so the raw branch and the capability are removed and
  normalization is unconditional, as the owner directed. `HelloResponse` field
  12 is reserved and must not be reused, the harness loses its per-wave dialect
  control and its raw/absent tests, and the mock and samples no longer
  advertise the bit. Restoring ADR 0017 §2 pass-through after the epic is
  tracked in `docs/deferred.md`.

## Consequences

- The host gains a SQL lexer/normalizer module. Its cost is proportional to
  the statement length and is negligible beside the IPC round trip.
- Literal-safe rewriting is the main correctness risk; the existing lexer
  discipline and the golden table are the mitigation.
- T-SQL constructs outside the table pass through and must be handled or
  rejected by the sidecar. The sidecar guide says so explicitly.
- During the interim rejection (§3), captured scenarios whose statements use a
  rejected construct cannot replay through the host and are listed in
  `PENDING_REPLAY`; that coverage returns when the epic ends
  (`docs/deferred.md`).
- `SQLNativeSql` always returns the normalized text; the ABI tests cover that
  return.
- Sidecar samples (including Java/H2) are built against ANSI and no longer
  advertise the capability; the normalizer landed before the Java H2 sample,
  per the owner's direction.

## Alternatives considered

- **Opt-in per driver key.** Rejected by the project owner. The transition
  uses a sidecar-advertised capability so existing version-1 sidecars keep raw
  text; the end state is unconditional normalization.
- **Sidecar-owned T-SQL handling only.** Rejected: it duplicates the same
  work in every sidecar and leaves the dialect fragmented. The sidecar still
  owns ANSI-to-target translation, which is the part only it can do.
- **A full AST parser.** Rejected: a conservative string normalizer is
  sufficient for the known BI constructs and is safer for text it does not
  understand.
- **Rewrite `+` concatenation.** Rejected: ambiguous without type
  information.

## Follow-ups

- This ADR incorporates the 2026-12-12 grill review
  (`docs/adr/0015-0017-grill-notes.md`).
- The normalizer landed before the Java H2 sample (owner direction). Stage 2
  (unconditional normalization, capability removed) is complete; no
  request-side `HelloRequest.supports_normalized_sql` mirror was added.
- Restoring ADR 0017 §2 pass-through after the normalized-SQL epic, and
  deleting the interim host rejection, is tracked in `docs/deferred.md`.
- If a later decision exposes the sidecar's final SQL through
  `SQLNativeSql`, it needs its own request and ADR.
