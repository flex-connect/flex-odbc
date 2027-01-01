# 0017 — Host SQL normalization to ANSI

- **Status:** accepted (2026-12-12, project-owner direction); amended
  (2026-12-13, stage 2 executed); amended (2026-12-13, interim host rejection of
  recognized T-SQL); amended (2026-12-15, interim rejection removed and §2
  pass-through restored)
- **Implementation:** implemented — `sdk/src/odbc/sql_normalize/`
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
  host is not a SQL validator, and every construct it does not rewrite passes
  through unchanged.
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
- The ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`. An
  invalid byte sequence is `SQL_ERROR`/`22018` with no request (a host
  decision; the reference is silent on statement-text encoding).
  `SQLExecDirect` and `SQLPrepare` normalize the decoded `String` and send it
  directly; `SQLNativeSql` re-encodes `CP_ACP` for its output buffer.
- The wide wire entrypoints (`SQLExecDirectW`, `SQLPrepareW`) normalize the
  UTF-16 code-unit (`[u16]`) sequence and convert with `String::from_utf16`; a
  lone surrogate is `SQL_ERROR`/`22018` with no request. `SQLNativeSqlW` stays
  host-local and preserves lone surrogates; it never round-trips through a
  Rust `String`, which would replace or reject them.
- Recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64). The outermost 64
  nested rewrites apply; the 65th and deeper pass through verbatim (the whole
  original span, no inner normalization). One O(n) brace/paren match table
  makes `escape_span` and `find_matching_paren` O(1); `map_escape` does not
  rescan the escape content; an unterminated `COUNT_BIG(` passes through
  unchanged without scanning past the `(`.

### 3. Initial mapping

| Input | Output | Notes |
|---|---|---|
| `SELECT TOP n ...`, `SELECT TOP (n) ...` | `... FETCH FIRST n ROWS ONLY` | Only a plain `TOP` whose operand is an integer literal in the outermost `SELECT` is rewritten. Appended to that query; the host never invents an `ORDER BY`. Disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP` (conservative case-insensitive word match), in addition to `;`, set operators, `OPTION`, `FOR`, and a trailing line comment. |
| `[identifier]` | `"identifier"` | ANSI delimited identifier; see the escaping rules in §2. A `[` starts a bracketed identifier only when the immediately preceding code unit is start-of-input, whitespace, or one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and passes through unchanged. |
| `COUNT_BIG(<arg>)` | `CAST(COUNT(<arg>) AS BIGINT)` | T-SQL-only aggregate. T-SQL `COUNT_BIG` returns `bigint`, so the ANSI `COUNT` cast preserves the value and type. The name is matched case-insensitively with optional whitespace before `(`; `<arg>` is trimmed and normalized recursively, and `*`, `DISTINCT`, `ALL`, or an expression keep their inner text. A schema-qualified name (`dbo.COUNT_BIG(...)`), an `OVER (...)` window clause, an empty argument list, or an unterminated argument passes through unchanged; comments count as whitespace in the qualification and `OVER` checks, but not before `(`. An unterminated `COUNT_BIG(` passes through unchanged without scanning past the `(`. |
| `{ fn CONVERT(expr, sql_type) }` | `CAST(expr AS <ANSI type>)` | Explicit type map below. |
| `{ fn name(args) }` (any other function) | `name(args)` | Braces and the `fn` keyword dropped; the function name and arguments are otherwise unchanged. |
| `{ d 'yyyy-mm-dd' }` | `DATE 'yyyy-mm-dd'` | |
| `{ t 'hh:mm:ss[.f...]' }` | `TIME 'hh:mm:ss[.f...]'` | |
| `{ ts 'yyyy-mm-dd hh:mm:ss[.f...]' }` | `TIMESTAMP 'yyyy-mm-dd hh:mm:ss[.f...]'` | |
| `{ oj <joined-table> }` | `<joined-table>` | Braces unwrapped; the join syntax is already ANSI. |
| `{ interval '...' <qualifier> }` | `INTERVAL '...' <qualifier>` | The braced form is the ODBC interval escape (`{interval-literal}`); the unbraced interval literal is ANSI. |
| `{ guid '...' }` | Unchanged | ANSI has no GUID literal; sidecar-owned, like `{call}` / `{escape}`. |
| `catalog.schema.table` | Unchanged | Already ANSI. |

`COUNT_BIG` is the only vendor function mapped: its result type is exactly
`bigint` for every argument shape, so the rewrite needs no type analysis (§2).
Every other vendor function stays in the pass-through list below.

Recursive rewrites (`COUNT_BIG`, `{interval}`, `{oj}`, generic `{fn}`, and
`{fn CONVERT}`) are capped at `MAX_ESCAPE_DEPTH` (64). The outermost 64 nested
rewrites apply; the 65th and deeper pass through verbatim (the whole original
span, no inner normalization). The normalizer builds one O(n) brace/paren match
table per statement, so `escape_span` and `find_matching_paren` are O(1) and
`map_escape` does not rescan the escape content.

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

**Formerly rejected T-SQL-only constructs — pass-through.** The interim
map-or-reject rule was removed on 2026-12-15 when the normalized-SQL epic
ended (§7). Every construct the tables above do not rewrite is forwarded
unchanged, including a statement-initial `SET` with a known T-SQL session
directive, a standalone `GO` batch separator, an unquoted `#name` / `##name`
temp-table identifier, a `0x` binary literal, the bare `uniqueidentifier`
type, a `TOP` form other than the mapped plain outermost `SELECT TOP n` /
`TOP (n)` (`TOP PERCENT`, `TOP WITH TIES`, a parameter or expression operand,
and `TOP` in a nested, `UNION`/`EXCEPT`/`INTERSECT`, `UPDATE`, or `DELETE`
context), and `ISNULL(...)` / `GETDATE()` calls. `ISNULL` and `GETDATE()`
return to pass-through, not to a rewrite: `COALESCE` changes NULL and type
behavior and `CURRENT_TIMESTAMP` changes evaluation semantics, both
contradicting §2's no-semantic-rewriting rule. The sidecar owns executing or
rejecting them.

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
application's original text. Every construct the mapping tables do not rewrite,
including the T-SQL-only constructs the interim rejection once blocked, reaches
the sidecar unchanged on each SQL-bearing request. The protocol version does
not change; the former `supports_normalized_sql` field is removed and reserved.

### 6. Test corpus

- A golden table of T-SQL input → ANSI output, including literals, comments,
  bracketed identifiers, plain `TOP n` / `TOP (n)`, the `COUNT_BIG(<arg>)` →
  `CAST(COUNT(<arg>) AS BIGINT)` mapping (`*`, `DISTINCT`, `ALL`, and an
  expression argument), every escape in §3, and idempotence.
- Negative golden cases: unterminated strings, identifiers, and comments pass
  through unchanged; an unrecognized construct or escape passes through
  unchanged; a `?`-looking byte inside a bracketed identifier is not treated
  as a parameter marker; a non-plain `TOP` form passes through unchanged; a
  schema-qualified or `OVER (...)`-windowed `COUNT_BIG`, an empty argument
  list, and a `COUNT_BIG`-looking word inside a literal, comment, or
  quoted/bracketed identifier pass through unchanged; and normalized ANSI
  input normalizes to itself.
- Pass-through golden cases: each formerly rejected T-SQL-only construct in §3
  (statement-initial `SET`, standalone `GO`, `#`/`##` temp tables, `0x`
  literals, `uniqueidentifier`, non-plain `TOP`, `ISNULL`/`GETDATE()`), each
  such word inside a literal, comment, or quoted/bracketed identifier (not
  inspected), and the forward of unrecognized text; ANSI and wide (a lone
  surrogate next to a formerly rejected construct).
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
  advertise the bit.
- **Stage 3 — interim rejection removed (2026-12-15).** The normalized-SQL
  epic ended, so the interim host rejection (§3) was deleted and ADR 0017 §2
  pass-through is restored: the normalizer is infallible, and every construct
  it does not rewrite is forwarded to the sidecar unchanged. The rejection
  goldens and the `PENDING_REPLAY` entries they caused were removed. The
  formerly excluded scenarios were re-captured in ANSI where an ANSI form
  exists, and the ODBC-only constructs with no ANSI form were dropped and
  covered by unit and mock wire pass-through tests.

## Consequences

- The host gains a SQL lexer/normalizer module. Its cost is proportional to
  the statement length and is negligible beside the IPC round trip.
- Literal-safe rewriting is the main correctness risk; the existing lexer
  discipline and the golden table are the mitigation.
- T-SQL constructs outside the table pass through and must be handled or
  rejected by the sidecar. The sidecar guide says so explicitly.
- The interim rejection (§3) is gone. The scenarios it excluded are
  re-captured in ANSI where an ANSI form exists, and the ODBC-only constructs
  with no ANSI form are covered by unit and mock wire pass-through tests.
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
  (`docs/adr/grill-notes/0015-0017-grill-notes.md`).
- The normalizer landed before the Java H2 sample (owner direction). Stage 2
  (unconditional normalization, capability removed) is complete; no
  request-side `HelloRequest.supports_normalized_sql` mirror was added.
- ADR 0017 §2 pass-through is restored and the interim host rejection is
  deleted (2026-12-15, `docs/deferred.md`).
- If a later decision exposes the sidecar's final SQL through
  `SQLNativeSql`, it needs its own request and ADR.
