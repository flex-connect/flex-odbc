# 0017 — Host SQL normalization to ANSI

- **Status:** accepted (2026-12-12, project-owner direction)
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Wire impact:** none structurally. The dialect carried by
  `ExecDirectRequest.query` and `PrepareRequest.query` becomes the normalized
  ANSI subset instead of the application's text, and `SQLNativeSql` returns
  the normalized text. No proto field, capability bit, or `PROTOCOL_VERSION`
  change.

## Context

Power BI, Tableau, and other BI tools emit T-SQL: `SELECT TOP n`, bracketed
identifiers, ODBC escape sequences (`{ fn ... }`), `ISNULL`, `GETDATE()`,
three-part names, and `CASE`. Today the host forwards application SQL
verbatim, so every sidecar that wants to serve those tools must implement
T-SQL handling itself.

The project owner directed on 2026-12-12 that the host normalize SQL to ANSI
unconditionally before the wire, so sidecars process one dialect. The host is
still database-agnostic in the sense that it does not translate ANSI to a
target dialect: the sidecar owns that second stage, because only it knows its
database.

`SQLNativeSql` is host-local today and returns the input text unchanged
(`sdk/src/odbc/ffi/connection.rs:1230`); the ABI tests assert that behavior.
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

Normalization is unconditional, per the owner's direction. There is no
driver-key opt-in and no capability negotiation: the protocol's SQL dialect is
the normalized ANSI subset for every sidecar.

### 2. The normalizer is conservative, not a translator

- Rewrite only constructs it recognizes. Text it does not recognize passes
  through unchanged, byte for byte.
- Never reject or short-circuit a statement because it does not parse. The
  host is not a SQL validator.
- Idempotent: normalized ANSI in produces identical ANSI out.
- Preserve string literals, double-quoted and bracketed identifiers, and
  `--` / `/* */` comments. Reuse the lexer discipline already in
  `sdk/src/odbc/parameters.rs` (it already skips literals, quoted and
  bracketed identifiers, and comments when counting markers).
- Preserve `?` parameter markers in place; do not reorder parameters.
- Do no type analysis and no semantic rewriting. Where a rewrite would need
  type information, leave the text alone.

### 3. Initial mapping

| Input | Output | Notes |
|---|---|---|
| `SELECT TOP n ...` | `... FETCH FIRST n ROWS ONLY` | Appended to the select's outermost query. `TOP` without `ORDER BY` is non-deterministic in T-SQL; the sidecar decides whether to accept `FETCH FIRST` without an ordering. |
| `[identifier]` | `"identifier"` | ANSI delimited identifier. |
| `{ fn ... }`, `{ d ... }`, `{ ts ... }`, `{ t ... }` | Unwrapped ANSI form | ODBC escape sequences are a Driver Manager translation; the sidecar receives the ANSI call. |
| `ISNULL(a, b)` | `COALESCE(a, b)` | Two-argument T-SQL form only. |
| `GETDATE()` | `CURRENT_TIMESTAMP` | |
| `catalog.schema.table` | Unchanged | Already ANSI. |

Deliberately **not** rewritten:

- `+` for string concatenation. It is also numeric addition; rewriting it
  needs types, which the host does not have. The sidecar owns it.
- `SET NOCOUNT`, `GO`, and other session/batch directives.
- Vendor functions, `NVARCHAR` literals, and any construct not in the table.

A sidecar that cannot execute a construct that passed through returns
`HYC00` (unsupported) or `HY000` with a diagnostic; it does not receive a
guarantee that the text is valid ANSI.

### 4. `SQLNativeSql`

`SQLNativeSql` returns the normalized text, host-local, with no round trip.
It changes from a byte-for-byte passthrough to a normalization view, and its
ABI tests and the reference-behavior documentation are updated with it. If a
future application needs the sidecar's final target-dialect SQL, that is a
separate request and a separate decision; this ADR does not add one.

### 5. Protocol contract

`docs/sidecar-guide.md` defines the ANSI subset a sidecar receives, including
the mapping table above and the explicit passthrough list. The wire rules note
that the query text is normalized, not application text. The protocol version
does not change; the dialect is documented as part of the existing version.

### 6. Test corpus

- A golden table of T-SQL input → ANSI output, including literals, comments,
  bracketed identifiers, nested `TOP`, and idempotence.
- The captured Power BI Import and DirectQuery queries replay through the
  normalizer before they reach the mock.
- When the normalizer lands, the DirectQuery case fragments
  (`test-data/power-bi/direct-query/direct-query-cases.json`) are rekeyed to
  the normalized shapes. The capture itself is unchanged.

## Consequences

- The host gains a SQL lexer/normalizer module. Its cost is proportional to
  the statement length and is negligible beside the IPC round trip.
- Literal-safe rewriting is the main correctness risk; the existing lexer
  discipline and the golden table are the mitigation.
- T-SQL constructs outside the table pass through and must be handled or
  rejected by the sidecar. The sidecar guide says so explicitly.
- `SQLNativeSql` behavior changes and the ABI tests are updated.
- Sidecar samples (including Java/H2) are built against ANSI from the start;
  the normalizer lands before the Java H2 sample, per the owner's direction.

## Alternatives considered

- **Opt-in per driver key.** Rejected by the project owner: unconditional
  normalization is simpler for sidecar implementers and is the chosen
  contract.
- **Sidecar-owned T-SQL handling only.** Rejected: it duplicates the same
  work in every sidecar and leaves the dialect fragmented. The sidecar still
  owns ANSI-to-target translation, which is the part only it can do.
- **A full AST parser.** Rejected: a conservative string normalizer is
  sufficient for the known BI constructs and is safer for text it does not
  understand.
- **Rewrite `+` concatenation.** Rejected: ambiguous without type
  information.

## Follow-ups

- The normalizer lands first, before the Java H2 sample (owner direction).
- Implementation tasks are intentionally not queued yet; the owner wants a
  `grill-me` review first.
- If a later decision exposes the sidecar's final SQL through
  `SQLNativeSql`, it needs its own request and ADR.
