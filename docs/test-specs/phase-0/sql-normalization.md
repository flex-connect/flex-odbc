# SQL normalization engine (Phase 0)

This spec covers task `0-host-sql-normalizer-engine`, the pure host-local SQL
normalizer engine in `sdk/src/odbc/sql_normalize/engine.rs`. The engine backs the
SQL-bearing entrypoints in ADR 0017 §1 — `native_sql`, `exec_direct`, and
`prepare` (the ODBC names without the `SQL` prefix): `SQLNativeSql`/`SQLNativeSqlW`,
`SQLExecDirect`/`W`, and `SQLPrepare`/`W`. This task implements no entrypoint and
no mapping. It only preserves literals, quoted and bracketed identifiers, and
comments, rewrites bracketed identifiers to ANSI delimited identifiers, and
keeps `?` markers in place. The mapping constructs (`TOP`, ODBC escapes,
`CONVERT`) belong to task `0-host-sql-normalizer-mappings` and are out of scope
here.

This is a new, hand-authored golden fixture, not a SQL Server capture. Nothing in
`function-baselines.json`, `query-baselines.json`, the generated CSV views,
`REQUIRED_SCENARIOS`, or `PENDING_REPLAY` changes.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

`SQLNativeSql` is the reference surface whose text semantics the engine serves:
the driver returns "the SQL string as modified by the driver." No ODBC entrypoint
behavior or SQLSTATE changes in this task; the digest below is copied for the
entrypoint that will consume the engine.

## Reference digest

Verbatim from the page above. Do not paraphrase.

**Summary.** SQLNativeSql returns the SQL string as modified by the driver.
SQLNativeSql does not execute the SQL statement.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

| SQLSTATE | Error | Description |
|---|---|---|
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer *OutStatementText was not large enough to return the entire SQL string, so the SQL string was truncated. The length of the untruncated SQL string is returned in *TextLength2Ptr. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | The ConnectionHandle was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22007 | Invalid datetime format | *InStatementText contained an escape clause with an invalid date, time, or timestamp value. |
| 24000 | Invalid cursor state | The cursor referred to in the statement was positioned before the start of the result set or after the end of the result set. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by SQLGetDiagRec in the *MessageText buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) *InStatementText was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the ConnectionHandle and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument TextLength1 was less than 0, but not equal to SQL_NTS. |
|  |  | (DM) The argument BufferLength was less than 0 and the argument OutStatementText was not a null pointer. |
| HY109 | Invalid cursor position | The current row of the cursor had been deleted or had not been fetched. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through SQLSetConnectAttr, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the ConnectionHandle does not support the function. |

### Argument rules

- *ConnectionHandle* [Input] Connection handle.
- *InStatementText* [Input] SQL text string to be translated.
- *TextLength1* [Input] Length in characters of *InStatementText* text string.
- *OutStatementText* [Output] Pointer to a buffer in which to return the translated SQL string.
- If *OutStatementText* is NULL, *TextLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutStatementText*.
- *BufferLength* [Input] Number of characters in the *OutStatementText* buffer. Past versions of this documentation mistakenly implied that this count of characters must be even if the value returned in *InStatementText* is a Unicode string (when calling **SQLNativeSqlW**). There is no such a restriction. For optimal interoperability, driver writers should expect any count of characters to be passed to this function, while application writers are recommended to always use an even count.
- *TextLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding null-termination) available to return in *OutStatementText*. If the number of characters available to return is greater than or equal to *BufferLength*, the translated SQL string in *OutStatementText* is truncated to *BufferLength* minus the length of a null-termination character.

## Scenarios

One line per golden case. Behavior is ADR 0017 §2 (conservative, literal-safe,
idempotent) and §6 (test corpus); no capture exists.

Preservation and marker discipline:

- `string_literal_with_doubled_quote_preserved` - a `'...''...'` literal containing `[` is preserved byte for byte.
- `double_quoted_identifier_preserved` - a `"..."` identifier with `""` and `]` is preserved byte for byte.
- `line_comment_preserved` - a `--` comment through its `\n` is preserved, including `[...]` inside it.
- `block_comment_preserved` - a `/* */` comment is preserved, including `[...]` inside it.
- `nested_block_comment_preserved` - a nested `/* /* */ */` comment is preserved as one construct.
- `marker_inside_literal_and_comment_not_rewritten` - `?` inside a literal or comment is not a marker; real markers stay in place.
- `bracket_identifier_and_markers_preserved_in_place` - brackets rewrite while both `?` markers keep their order and position.

Bracket-identifier rewrite. Escaping is systematic decode/re-encode
(ADR 0017 §2, "decoded and re-encoded, not copied"): bracket content is decoded
(`]]` denotes a literal `]`) and re-encoded as an ANSI delimited identifier, so
an embedded `"` is doubled in the output exactly like `]]` becomes `""`.

- `bracket_identifier_simple` - `[col]` and `[t]` become `"col"` and `"t"`.
- `bracket_identifier_doubled_close` - `]]` decodes to `]` and re-encodes as `""`; `[a]]b]` becomes `"a""b"`.
- `bracket_identifier_embedded_quote` - a decoded `"` in bracket content is doubled in the ANSI form; `[a"b]` becomes `"a""b"`.
- `unrecognized`/non-engine constructs still rewrite brackets: `mapping_constructs_pass_through` - `TOP`/`GETDATE()` stay untouched (mapping is the next task) while `[a]`/`[t]` still rewrite.

Negative cases:

- `marker_inside_bracket_identifier_preserved` - a `?` inside `[...]` is identifier content, not a marker, and survives the rewrite.
- `unterminated_string_preserved` - an unterminated string passes the rest of the text through unchanged.
- `unterminated_quoted_identifier_preserved` - an unterminated double-quoted identifier passes the rest through unchanged.
- `unterminated_bracket_identifier_preserved` - an unterminated bracketed identifier passes the rest through unchanged.
- `unterminated_block_comment_preserved` - an unterminated block comment passes the rest through unchanged.
- `already_normalized_ansi_preserved` - already-normalized ANSI (identifiers, literals, comments, a marker) normalizes to itself.
- `bracket_rewrite_output_is_idempotent` - the rewrite's own output form (`"a""b"`) normalizes to itself.
- `bracket_embedded_quote_output_is_idempotent` - the embedded-quote rewrite output (`"a""b"` from `[a"b]`) normalizes to itself.

Code-page and wide paths:

- `ansi_cp_acp_roundtrip_non_ascii` - `café` (identifier) and `naïve €` (literal) decode from CP_ACP, normalize, and re-encode to the same characters.
- `wide_bracket_identifier_and_marker` - a `[u16]` statement rewrites `[col]`/`[t]` and keeps `?`.
- `wide_lone_surrogate_in_text_preserved` - a lone `0xD800` in ordinary text survives unchanged.
- `wide_lone_surrogate_in_bracket_identifier` - a lone `0xD800` inside `[`...`]` survives while the brackets rewrite.

## Expected outcomes

Grouped by the JSON keys. `↦` separates input and expected.

| Group | Case | Input ↦ Expected |
|---|---|---|
| cases | `string_literal_with_doubled_quote_preserved` | `SELECT 'it''s a [test]' FROM t` ↦ same |
| cases | `double_quoted_identifier_preserved` | `SELECT "a""b", "c]d" FROM "t"` ↦ same |
| cases | `line_comment_preserved` | `SELECT 1 -- [not] an identifier\nFROM t` ↦ same |
| cases | `block_comment_preserved` | `SELECT 1 /* [x] */ FROM t` ↦ same |
| cases | `nested_block_comment_preserved` | `SELECT 1 /* a /* [b] */ c */ FROM t` ↦ same |
| cases | `marker_inside_literal_and_comment_not_rewritten` | `SELECT '?', ? /* ? */ FROM t WHERE x = ?` ↦ same |
| cases | `bracket_identifier_simple` | `SELECT [col] FROM [t]` ↦ `SELECT "col" FROM "t"` |
| cases | `bracket_identifier_doubled_close` | `SELECT [a]]b] FROM t` ↦ `SELECT "a""b" FROM t` |
| cases | `bracket_identifier_embedded_quote` | `SELECT [a"b] FROM [t]` ↦ `SELECT "a""b" FROM "t"` |
| cases | `bracket_identifier_and_markers_preserved_in_place` | `UPDATE [t] SET [a] = ? WHERE [b] = ?` ↦ `UPDATE "t" SET "a" = ? WHERE "b" = ?` |
| cases | `marker_inside_bracket_identifier_preserved` | `SELECT [a?b] FROM [t]` ↦ `SELECT "a?b" FROM "t"` |
| cases | `unterminated_string_preserved` | `SELECT 'abc [x]` ↦ same |
| cases | `unterminated_quoted_identifier_preserved` | `SELECT "abc [x]` ↦ same |
| cases | `unterminated_bracket_identifier_preserved` | `SELECT [abc "x" FROM t` ↦ same |
| cases | `unterminated_block_comment_preserved` | `SELECT 1 /* abc [x]` ↦ same |
| cases | `mapping_constructs_pass_through` | `SELECT TOP 3 [a], GETDATE() FROM [t]` ↦ `SELECT TOP 3 "a", GETDATE() FROM "t"` |
| cases | `ansi_cp_acp_roundtrip_non_ascii` | `SELECT [café], 'naïve €' FROM t` ↦ `SELECT "café", 'naïve €' FROM t` |
| ansi_cases | `already_normalized_ansi_preserved` | `SELECT "a", "b""c", 'it''s' FROM "t" -- [note]\n/* block */ WHERE x = ?` ↦ same |
| ansi_cases | `bracket_rewrite_output_is_idempotent` | `SELECT "a""b", "c" FROM "t"` ↦ same |
| ansi_cases | `bracket_embedded_quote_output_is_idempotent` | `SELECT "a""b" FROM "t"` ↦ same |
| wide_cases | `wide_bracket_identifier_and_marker` | `SELECT [col], ? FROM [t]` ↦ `SELECT "col", ? FROM "t"` |
| wide_cases | `wide_lone_surrogate_in_text_preserved` | `SELECT <D800> AS c FROM t` ↦ same |
| wide_cases | `wide_lone_surrogate_in_bracket_identifier` | `SELECT [<D800>a] FROM t` ↦ `SELECT "<D800>a" FROM t` |

`<D800>` denotes the single code unit `0xD800` (decimal 55296) in a
`wide_cases` array; it is not a character and never appears in a JSON string.

## Fixture and acceptance

This task has no replay plan: it is a host-local pure function with no ODBC
entrypoint, no `ScenarioDefinition`, no SQL Server capture, and no
`REQUIRED_SCENARIOS` or `PENDING_REPLAY` change. Replay/portability
classification does not apply to a unit fixture; the acceptance is the engine
module's own `cargo test`.

**Golden file.** `test-data/expected/sql-normalization.json`, hand-authored, not
a capture. Top-level shape:

```json
{ "version": 1,
  "engine": {
    "cases":       [ { "name": "...", "input": "...", "expected": "..." } ],
    "ansi_cases":  [ { "name": "...", "input": "...", "expected": "..." } ],
    "wide_cases":  [ { "name": "...", "input_units": [0,0], "expected_units": [0,0] } ]
  } }
```

`cases` and `ansi_cases` are character strings; `wide_cases` are decimal `u16`
code-unit arrays, which is how a lone surrogate stays expressible in JSON. A
later `mappings` task adds a sibling key under the top-level object; the engine
cases stay under `engine`.

**Test semantics the coder implements.** `sdk/src/odbc/sql_normalize/engine.rs`
unit tests read this JSON (not the generated CSV views, which do not exist for
this fixture):

- ANSI path: encode each `cases`/`ansi_cases` `input` to CP_ACP bytes, call the
  ANSI normalizer, decode the result from CP_ACP, and compare with `expected`.
  ASCII inputs are code-page invariant; `ansi_cp_acp_roundtrip_non_ascii` proves
  the decode/normalize/re-encode round trip for a bracketed identifier and a
  literal. Do not run the ANSI path on UTF-8 bytes.
- Wide path: pass `input_units` directly to the `[u16]` normalizer with no Rust
  `String` and compare `expected_units`. `wide_lone_surrogate_in_text_preserved`
  and `wide_lone_surrogate_in_bracket_identifier` fail a `String` round trip.
- Idempotence: assert `normalize(expected) == expected` for every `cases` entry
  (each expected value is already ANSI) and for both `ansi_cases`; the
  `ansi_cases` group states it directly.
- Negative unit cases: the four unterminated constructs
  (`unterminated_{string,quoted_identifier,bracket_identifier,block_comment}`),
  `marker_inside_bracket_identifier_preserved`, and
  `already_normalized_ansi_preserved`.

**Fixture commit adds no assertions.** The golden file and this spec are the
fixture; no `sdk/` test reads them until the coder lands the engine and its
tests, so the fixture commit is green by construction.

**Acceptance command.**

```powershell
cargo test -q -p flex-odbc --lib sql_normalize::engine -- --test-threads=1
```

## Conflicts / pending

- No capture conflict: there is no SQL Server capture for this task, and the ADR
  is the sole normative source for the engine behavior.
- The capability negotiation, raw-text branch, and default flip are ADR 0017
  §1/§7 owner decisions already tracked in `docs/deferred.md`; they are not this
  task.
