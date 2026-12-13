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

## Mappings (task `0-host-sql-normalizer-mappings`)

This section is the fixture for task `0-host-sql-normalizer-mappings`, the
mapping layer that composes with the scanner above. It is still host-local and
hand-authored: no SQL Server capture, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS`, no `PENDING_REPLAY`, and no baseline tool run. The
normative rewrite table is ADR 0017 §3; the Microsoft pages below are the
reference for each escape's grammar, and the ADR decides behavior where the
reference leaves the mapping to the driver. `TOP` has no ODBC reference entry.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/odbc-escape-sequences?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/date-time-and-timestamp-escape-sequences?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/guid-escape-sequences?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-escape-sequences?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literal-syntax?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/like-escape-sequence?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/outer-join-escape-sequence?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/procedure-call-escape-sequence?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/scalar-function-escape-sequence?view=sql-server-ver17

### Reference digest

Verbatim from the pages above. Do not paraphrase.

**ODBC Escape Sequences (index).** The following escape sequences are used in
ODBC. The grammar in this section uses some elements defined in [Elements Used
in SQL Statements]. This section contains the following topics: Date, Time, and
Timestamp Escape Sequences; GUID Escape Sequences; Interval Escape Sequences;
LIKE Escape Sequence; Outer Join Escape Sequence; Procedure Call Escape
Sequence; Scalar Function Escape Sequence.

#### Date, time, and timestamp

ODBC defines escape sequences for date, time, and timestamp literals. The syntax
of these escape sequences is as follows:

```
{d 'value'}
{t 'value'}
{ts 'value'}
```

In BNF notation, the syntax is as follows:

```bnf
ODBC-date-time-escape ::=
     ODBC-date-escape
     | ODBC-time-escape
     | ODBC-timestamp-escape

ODBC-date-escape ::=
     ODBC-esc-initiator d 'date-value' ODBC-esc-terminator

ODBC-time-escape ::=
     ODBC-esc-initiator t 'time-value' ODBC-esc-terminator

ODBC-timestamp-escape ::=
     ODBC-esc-initiator ts 'timestamp-value' ODBC-esc-terminator

ODBC-esc-initiator ::= {

ODBC-esc-terminator ::= }

date-value ::=
     years-value date-separator months-value date-separator days-value

time-value ::=
     hours-value time-separator minutes-value time-separator seconds-value

timestamp-value ::= date-value timestamp-separator time-value

date-separator ::= -

time-separator ::= :

timestamp-separator ::=
     (The blank character)

years-value ::= digit digit digit digit

months-value ::= digit digit

days-value ::= digit digit

hours-value ::= digit digit

minutes-value ::= digit digit

seconds-value ::= digit digit[.digit...]
```

Remarks: "The date, time, and timestamp literal escape sequences are supported
if the date, time, and timestamp data types are supported by the data source. An
application should call **SQLGetTypeInfo** to determine whether these data types
are supported."

#### Scalar function

ODBC uses escape sequences for scalar functions. The syntax of this escape
sequence is as follows:

```
{fn scalar-function}
```

In BNF notation, the syntax is as follows:

*ODBC-scalar-function-escape* ::= *ODBC-esc-initiator* fn *scalar-function
ODBC-esc-terminator*

*scalar-function* ::= *function-name* (*argument-list*)

(The definitions for the nonterminals *function-name* and *function-name*
(*argument-list*) are derived from the list of scalar functions in [Appendix E:
Scalar Functions](appendix-e-scalar-functions).)

*ODBC-esc-initiator* ::= {

*ODBC-esc-terminator* ::= }

#### Outer join

ODBC uses escape sequences for outer joins. The syntax of this escape sequence
is as follows:

```
{oj outer-join}
```

In BNF notation, the syntax is as follows:

*ODBC-outer-join-escape* ::= *ODBC-esc-initiator* oj *outer-join
ODBC-esc-terminator*

*outer-join* ::= *table-name* [*correlation-name*] {LEFT | RIGHT | FULL} OUTER
JOIN{*table-name* [*correlation-name*] | *outer-join*} ON *search-condition*

*correlation-name* ::= *user-defined-name*

*ODBC-esc-initiator* ::= {

*ODBC-esc-terminator* ::= }

"For outer joins, *search-condition* must contain only the join condition
between the specified *table-names*."

#### Procedure call

ODBC uses escape sequences for procedure calls. The syntax of this escape
sequence is as follows:

**{**[?=]**call***procedure-name*[**(**[*parameter*][,[*parameter*]]...**)**]**}**

In BNF notation, the syntax is as follows:

*ODBC-procedure-escape* ::= *ODBC-esc-initiator* [?=] call *procedure
ODBC-esc-terminator*

*procedure* ::= *procedure-name* | *procedure-name*
(*procedure-parameter-list*)

*procedure-identifier* ::= *user-defined-name*

*procedure-name* ::= *procedure-identifier* | *owner-name*.*procedure-identifier*
| *catalog-name catalog-separator* *procedure-identifier* | *catalog-name
catalog-separator* [*owner-name*].*procedure-identifier*

*procedure-parameter-list* ::= *procedure-parameter* | *procedure-parameter*,
*procedure-parameter-list*

*procedure-parameter* ::= *dynamic-parameter* | *literal* | *empty-string*

*empty-string* ::=

*ODBC-esc-initiator* ::= {

*ODBC-esc-terminator* ::= }

"(If a procedure parameter is an empty string, the procedure uses the default
value for that parameter.)"

#### LIKE (escape character)

ODBC uses escape sequences for the LIKE clause. The syntax of this escape
sequence is as follows:

```
{'escape-character'}
```

In BNF notation, the syntax is as follows:

*ODBC-like-escape* ::= *ODBC-esc-initiator* escape '*escape-character*'
*ODBC-esc-terminator*

*escape-character* ::= *character*

*ODBC-esc-initiator* ::= {

*ODBC-esc-terminator* ::= }

#### GUID

ODBC uses escape sequences for GUID literals. The syntax of this escape sequence
is as follows:

```
{guid 'nnnnnnnn-nnnn-nnnn-nnnn-nnnnnnnnnnnn'}
```

In BNF notation, the syntax is as follows:

*ODBC-guid-escape* ::= *ODBC-esc-initiator guid* '*guid-value*'
*ODBC-esc-terminator*

*ODBC-esc-initiator* ::= {

*ODBC-esc-terminator* ::= }

*guid-value* ::= *clock-low-value guid-separator clock-middle-value
guid-separator clock-high-value guid-separator clock-seq-value guid-separator
node-value*

*guid-separator* ::= -

*clock-low-value* ::= *hex_digit* x 8; *clock-middle-value* ::= *hex_digit* x
4; *clock-high-value* ::= *hex_digit* x 4; *clock-seq-value* ::= *hex_digit* x
4; *clock-node-value* ::= *hex_digit* x 12; *hex_digit* ::= 0 | 1 | 2 | 3 | 4 |
5 | 6 | 7 | 8 | 9 | A | B | C | D | E | F

"The GUID literal escape sequence is supported if the GUID data type is
supported by the data source."

#### Interval

Interval escape sequence: "ODBC uses escape sequences for interval literals.
The syntax of this escape sequence is as follows: *{interval-literal}*. For the
BNF syntax of *interval-literal*, see the Interval Literal Syntax section later
in this appendix." / "The interval literal escape sequence is supported if the
interval data types are supported by the data source."

Interval literal syntax:

*interval-literal ::= INTERVAL* [+|*-*] *interval-string interval-qualifier*

*interval-string* ::= *quote* { *year-month-literal* | *day-time-literal* }
*quote*

*year-month-literal* ::= *years-value* | [*years-value* -] *months-value*

*day-time-literal* ::= *day-time-interval* | *time-interval*

*day-time-interval* ::= *days-value* [*hours-value* [:*minutes-value*[:*seconds-value*]]]

*time-interval* ::= *hours-value* [:*minutes-value* [:*seconds-value*]] |
*minutes-value* [:*seconds-value*] | *seconds-value*

*years-value* ::= *datetime-value*; *months-value* ::= *datetime-value*;
*days-value* ::= *datetime-value*; *hours-value* ::= *datetime-value*;
*minutes-value* ::= *datetime-value*

*seconds-value* ::= *seconds-integer-value* [.[*seconds-fraction*]]

*seconds-integer-value* ::= *unsigned-integer*

*seconds-fraction* ::= *unsigned-integer*

*datetime-value* ::= *unsigned-integer*

*interval-qualifier* ::= *start-field* TO *end-field* |
*single-datetime-field*

*start-field* ::= *non-second-datetime-field*
[(*interval-leading-field-precision*)]

*end-field* ::= *non-second-datetime-field* |
SECOND[(*interval-fractional-seconds-precision*)]

*single-datetime-field* ::= *non-second-datetime-field*
[(*interval-leading-field-precision*)] |
SECOND[(*interval-leading-field-precision* [, (*interval-fractional-seconds-precision*)]

*datetime-field* ::= *non-second-datetime-field* | SECOND

*non-second-datetime-field* ::= YEAR | MONTH | DAY | HOUR | MINUTE

*interval-fractional-seconds-precision* ::= *unsigned-integer*

*interval-leading-field-precision* ::= *unsigned-integer*

*quote* ::= '

*unsigned-integer* ::= *digit...*

#### Returns and SQLSTATE

These appendix pages define escape-sequence grammar only; they contain no
Returns or SQLSTATE table. This task adds no ODBC entrypoint behavior and no
SQLSTATE: the consuming entrypoints are the engine's `native_sql`,
`exec_direct`, and `prepare`, whose Returns/SQLSTATE digest is already in this
spec's engine section above. The mapping layer preserves text it does not
rewrite, so it introduces no new error path.

#### Argument rules and driver-defined choices

- The reference fixes each escape's grammar and says the escape is "supported"
  when the data source supports the corresponding type; it leaves the mapping
  from ODBC `sql_type` to a target type to the driver. ADR 0017 §3's explicit
  type map is authoritative for `{fn CONVERT}`; a `sql_type` outside it leaves
  the whole `CONVERT` escape unchanged.
- `{call ...}`, `{escape 'c'}`, and `{guid '...'}` have no ANSI equivalent here
  (procedure-call syntax, LIKE `ESCAPE` rewriting, and the GUID type are
  data-source-specific). ADR 0017 §3 passes them through unchanged; the sidecar
  owns them.
- `TOP` has no ODBC reference entry. ADR 0017 §3 is the sole normative source:
  only a plain integer-literal `TOP n` / `TOP (n)` in the outermost `SELECT` is
  rewritten, and the emitted `FETCH FIRST n ROWS ONLY` is appended to that
  query without inventing an `ORDER BY`.

### Composition with the scanner and entrypoints

The mapping layer is not a second normalizer. It composes into the same single
scan that preserves literals, quoted and bracketed identifiers, and comments:
mappings are recognized and rewritten only in the scanner's ordinary-text
regions, so an escape- or `TOP`-looking sequence inside a literal, identifier,
or comment is never rewritten. Bracketed identifiers still decode/re-encode to
ANSI in the same pass. Task `0-host-sql-normalizer-wiring` therefore calls one
normalizer per width, not a scanner followed by a separate mapping call.

- `mappings.cases` and `mappings.ansi_cases` validate the ANSI entrypoint
  (`normalize_ansi`, CP_ACP decode, normalize, CP_ACP encode) that
  `SQLExecDirect`/`SQLPrepare`/`SQLNativeSql` will call.
- `mappings.wide_cases` validate the wide `[u16]` entrypoint
  (`normalize_units`) that the wide forms will call, preserving lone
  surrogates.

The `engine` groups above still validate the scanner alone (bracket rewrite
only). They stay unchanged: every `engine` case must keep its current output,
including `mapping_constructs_pass_through`, which proves the scanner does not
apply `TOP`.

### Scenarios

One line per golden case under `mappings`. Behavior is ADR 0017 §3 and §2
(conservative, literal-safe, idempotent); no capture exists.

`CONVERT` type map, every ODBC `sql_type`:

- `convert_sql_char` - `SQL_CHAR` becomes `CHAR`.
- `convert_sql_varchar` - `SQL_VARCHAR` becomes `VARCHAR`.
- `convert_sql_longvarchar` - `SQL_LONGVARCHAR` becomes `CLOB`.
- `convert_sql_wchar` - `SQL_WCHAR` becomes `NCHAR`.
- `convert_sql_wvarchar` - `SQL_WVARCHAR` becomes `NVARCHAR`.
- `convert_sql_wlongvarchar` - `SQL_WLONGVARCHAR` becomes `NCLOB`.
- `convert_sql_decimal` - `SQL_DECIMAL` becomes `DECIMAL`.
- `convert_sql_numeric` - `SQL_NUMERIC` becomes `NUMERIC`.
- `convert_sql_smallint` - `SQL_SMALLINT` becomes `SMALLINT`.
- `convert_sql_integer` - `SQL_INTEGER` becomes `INTEGER`.
- `convert_sql_bigint` - `SQL_BIGINT` becomes `BIGINT`.
- `convert_sql_real` - `SQL_REAL` becomes `REAL`.
- `convert_sql_float_upper` - uppercase `SQL_FLOAT` becomes `DOUBLE PRECISION` (DirectQuery trace form).
- `convert_sql_float_lower` - lowercase `sql_float` becomes `DOUBLE PRECISION`; `sql_type` matching is case-insensitive.
- `convert_sql_double` - `SQL_DOUBLE` becomes `DOUBLE PRECISION`.
- `convert_sql_bit` - `SQL_BIT` becomes `BOOLEAN`.
- `convert_sql_binary` - `SQL_BINARY` becomes `BINARY`.
- `convert_sql_varbinary` - `SQL_VARBINARY` becomes `VARBINARY`.
- `convert_sql_longvarbinary` - `SQL_LONGVARBINARY` becomes `BLOB`.
- `convert_sql_date` - `SQL_DATE` becomes `DATE`.
- `convert_sql_time` - `SQL_TIME` becomes `TIME`.
- `convert_sql_timestamp` - `SQL_TIMESTAMP` becomes `TIMESTAMP`.
- `convert_unknown_sql_type_unchanged` - `SQL_GUID` is outside the map, so the whole `{fn CONVERT(...)}` text is unchanged.
- `convert_mixed_case_and_whitespace` - `{ fn convert(x, Sql_Integer) }` handles optional brace whitespace and case, emitting `CAST(x AS INTEGER)`.
- `convert_expression_with_arguments` - the expression may contain a comma inside a nested call: `COALESCE(a, b)` is kept whole and the top-level argument split is on the `CONVERT` comma.
- `convert_marker_preserved` - a `?` inside a rewritten `CONVERT` stays in place in the `CAST`.

Typed literals:

- `date_literal` - `{d '2020-01-31'}` becomes `DATE '2020-01-31'`.
- `time_literal` - `{t '23:59:58'}` becomes `TIME '23:59:58'`.
- `timestamp_literal` - `{ts '2020-01-31 23:59:58.123'}` becomes `TIMESTAMP '2020-01-31 23:59:58.123'`.
- `typed_literal_optional_whitespace` - `{ d '2020-01-31' }` handles optional brace whitespace.

Outer join:

- `outer_join_unwrapped` - `{oj ...}` braces are dropped and the ANSI join text kept.
- `outer_join_optional_whitespace` - `{ oj  ... }` handles optional brace whitespace.

Interval:

- `interval_day` - `{interval '1' DAY}` becomes `INTERVAL '1' DAY`.
- `interval_year_to_month` - `{interval '3-4' YEAR TO MONTH}` becomes the unbraced form.
- `interval_day_to_second` - `{interval '5 6:7:8' DAY TO SECOND}` becomes the unbraced form.
- `interval_optional_whitespace` - `{ interval '10' SECOND }` handles optional brace whitespace.

Pass-through and generic scalar functions:

- `guid_escape_unchanged` - `{guid '...'}` is unchanged byte for byte.
- `call_escape_unchanged` - `{call myproc(?)}` is unchanged.
- `call_assignment_escape_unchanged` - `{? = call myproc(?)}` is unchanged (the `?` is not a rewritten marker).
- `like_escape_unchanged` - `{escape '\'}` is unchanged.
- `generic_scalar_function_unwrapped` - `{fn UCASE(name)}` drops the braces and `fn`, keeping the function text.
- `generic_scalar_function_optional_whitespace` - `{ fn LCASE(name) }` handles optional brace whitespace.
- `three_part_name_unchanged` - `catalog.schema.table` is already ANSI and stays unchanged.

Unknown and malformed escapes:

- `unknown_escape_unchanged` - `{foo bar}` is not a recognized escape and passes through unchanged.
- `unterminated_escape_unchanged` - a missing `}` leaves the text after the `{` unchanged.
- `malformed_typed_literal_unchanged` - `{d 2020-01-31}` lacks the quoted value and is unchanged.

`TOP`:

- `top_plain_rewritten` - `SELECT TOP 3 a FROM t` removes `TOP 3` and appends `FETCH FIRST 3 ROWS ONLY`.
- `top_parenthesized_rewritten` - `SELECT TOP (5)` uses the parenthesized integer operand.
- `top_with_order_by_rewritten` - the `FETCH FIRST` is appended after the existing `ORDER BY`; no `ORDER BY` is invented.
- `top_zero_rewritten` - `TOP 0` is an integer literal and rewrites to `FETCH FIRST 0 ROWS ONLY`.
- `top_lowercase_keywords_rewritten` - SQL keywords are case-insensitive; `select top 3` rewrites while the surrounding text keeps its case and the emitted clause is uppercase.
- `top_percent_unchanged` - `TOP (5) PERCENT` is not plain `TOP` and passes through.
- `top_with_ties_unchanged` - `TOP (5) WITH TIES` passes through.
- `top_parameter_operand_unchanged` - `TOP (@n)` is a non-integer operand and passes through.
- `top_expression_operand_unchanged` - `TOP (1 + 2)` is a non-integer operand and passes through.
- `top_nested_select_unchanged` - `TOP` in a nested `SELECT` passes through.
- `top_union_unchanged` - `TOP` in a `UNION` context passes through.
- `delete_top_unchanged` - `DELETE TOP (3)` passes through.
- `update_top_unchanged` - `UPDATE TOP (3)` passes through.

Literal, identifier, and comment safety:

- `escape_inside_string_literal_unchanged` - `{d ''...''}` inside a `'...''...'` literal is not an escape.
- `escape_inside_quoted_identifier_unchanged` - `{d '...'}` inside a double-quoted identifier is not an escape.
- `escape_inside_bracket_identifier_rewritten_as_identifier` - the escape text inside `[...]` is identifier content; only the brackets rewrite to `"..."`.
- `escape_inside_line_comment_unchanged` - an escape inside `--` through `\n` is untouched.
- `escape_inside_block_comment_unchanged` - a `CONVERT` escape inside `/* */` is untouched.
- `top_inside_string_literal_unchanged` - `SELECT TOP 3` inside a string literal is untouched.
- `top_inside_bracket_identifier_rewritten_as_identifier` - `TOP 3` inside `[...]` is identifier content; only the brackets rewrite.

Combined:

- `top_and_convert_compose` - `TOP` rewrite and `CONVERT` mapping happen in one normalization pass.
- `top_and_bracket_compose` - bracket rewrite and `TOP` rewrite happen in one normalization pass.

Idempotence (`mappings.ansi_cases`):

- `fetch_first_without_escape_is_idempotent` - an escape-free `FETCH FIRST` statement normalizes to itself.
- `top_rewrite_output_is_idempotent` - the `TOP` rewrite output (with ANSI identifiers) normalizes to itself.
- `cast_output_is_idempotent` - `CAST(... AS ...)` normalizes to itself.
- `date_literal_output_is_idempotent` - an unbraced `DATE '...'` literal normalizes to itself.
- `interval_output_is_idempotent` - an unbraced `INTERVAL '...' DAY` literal normalizes to itself.
- `outer_join_output_is_idempotent` - an unwrapped join normalizes to itself.
- `braced_passthrough_is_idempotent` - a `{guid '...'}` pass-through normalizes to itself on a second pass.

Wide `[u16]` cases (only where a mapping adds value):

- `wide_mapping_next_to_lone_surrogate` - a `{d '...'}` mapping next to a lone `0xD800` rewrites while the surrogate survives.
- `wide_top_rewrite_next_to_lone_surrogate` - a `TOP 3` rewrite next to a lone `0xD800` while the surrogate survives.

### Expected outcomes

Grouped by the JSON keys. `↦` separates input and expected. Newlines in inputs
are shown as `\n`, and `<D800>` denotes the single code unit `0xD800` (decimal
55296) in `wide_cases`, never a character in a JSON string.

| Group | Case | Input ↦ Expected |
|---|---|---|
| cases | `convert_sql_char` | `SELECT {fn CONVERT(c, SQL_CHAR)} FROM t` ↦ `SELECT CAST(c AS CHAR) FROM t` |
| cases | `convert_sql_varchar` | `SELECT {fn CONVERT(c, SQL_VARCHAR)} FROM t` ↦ `SELECT CAST(c AS VARCHAR) FROM t` |
| cases | `convert_sql_longvarchar` | `SELECT {fn CONVERT(c, SQL_LONGVARCHAR)} FROM t` ↦ `SELECT CAST(c AS CLOB) FROM t` |
| cases | `convert_sql_wchar` | `SELECT {fn CONVERT(c, SQL_WCHAR)} FROM t` ↦ `SELECT CAST(c AS NCHAR) FROM t` |
| cases | `convert_sql_wvarchar` | `SELECT {fn CONVERT(c, SQL_WVARCHAR)} FROM t` ↦ `SELECT CAST(c AS NVARCHAR) FROM t` |
| cases | `convert_sql_wlongvarchar` | `SELECT {fn CONVERT(c, SQL_WLONGVARCHAR)} FROM t` ↦ `SELECT CAST(c AS NCLOB) FROM t` |
| cases | `convert_sql_decimal` | `SELECT {fn CONVERT(c, SQL_DECIMAL)} FROM t` ↦ `SELECT CAST(c AS DECIMAL) FROM t` |
| cases | `convert_sql_numeric` | `SELECT {fn CONVERT(c, SQL_NUMERIC)} FROM t` ↦ `SELECT CAST(c AS NUMERIC) FROM t` |
| cases | `convert_sql_smallint` | `SELECT {fn CONVERT(c, SQL_SMALLINT)} FROM t` ↦ `SELECT CAST(c AS SMALLINT) FROM t` |
| cases | `convert_sql_integer` | `SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` ↦ `SELECT CAST(c AS INTEGER) FROM t` |
| cases | `convert_sql_bigint` | `SELECT {fn CONVERT(c, SQL_BIGINT)} FROM t` ↦ `SELECT CAST(c AS BIGINT) FROM t` |
| cases | `convert_sql_real` | `SELECT {fn CONVERT(c, SQL_REAL)} FROM t` ↦ `SELECT CAST(c AS REAL) FROM t` |
| cases | `convert_sql_float_upper` | `SELECT {fn CONVERT(c, SQL_FLOAT)} FROM t` ↦ `SELECT CAST(c AS DOUBLE PRECISION) FROM t` |
| cases | `convert_sql_float_lower` | `SELECT {fn CONVERT(c, sql_float)} FROM t` ↦ `SELECT CAST(c AS DOUBLE PRECISION) FROM t` |
| cases | `convert_sql_double` | `SELECT {fn CONVERT(c, SQL_DOUBLE)} FROM t` ↦ `SELECT CAST(c AS DOUBLE PRECISION) FROM t` |
| cases | `convert_sql_bit` | `SELECT {fn CONVERT(c, SQL_BIT)} FROM t` ↦ `SELECT CAST(c AS BOOLEAN) FROM t` |
| cases | `convert_sql_binary` | `SELECT {fn CONVERT(c, SQL_BINARY)} FROM t` ↦ `SELECT CAST(c AS BINARY) FROM t` |
| cases | `convert_sql_varbinary` | `SELECT {fn CONVERT(c, SQL_VARBINARY)} FROM t` ↦ `SELECT CAST(c AS VARBINARY) FROM t` |
| cases | `convert_sql_longvarbinary` | `SELECT {fn CONVERT(c, SQL_LONGVARBINARY)} FROM t` ↦ `SELECT CAST(c AS BLOB) FROM t` |
| cases | `convert_sql_date` | `SELECT {fn CONVERT(c, SQL_DATE)} FROM t` ↦ `SELECT CAST(c AS DATE) FROM t` |
| cases | `convert_sql_time` | `SELECT {fn CONVERT(c, SQL_TIME)} FROM t` ↦ `SELECT CAST(c AS TIME) FROM t` |
| cases | `convert_sql_timestamp` | `SELECT {fn CONVERT(c, SQL_TIMESTAMP)} FROM t` ↦ `SELECT CAST(c AS TIMESTAMP) FROM t` |
| cases | `convert_unknown_sql_type_unchanged` | `SELECT {fn CONVERT(x, SQL_GUID)} FROM t` ↦ same |
| cases | `convert_mixed_case_and_whitespace` | `SELECT { fn convert(x, Sql_Integer) } FROM t` ↦ `SELECT CAST(x AS INTEGER) FROM t` |
| cases | `convert_expression_with_arguments` | `SELECT {fn CONVERT(COALESCE(a, b), SQL_INTEGER)} FROM t` ↦ `SELECT CAST(COALESCE(a, b) AS INTEGER) FROM t` |
| cases | `convert_marker_preserved` | `SELECT {fn CONVERT(?, SQL_INTEGER)} FROM t` ↦ `SELECT CAST(? AS INTEGER) FROM t` |
| cases | `date_literal` | `SELECT {d '2020-01-31'} FROM t` ↦ `SELECT DATE '2020-01-31' FROM t` |
| cases | `time_literal` | `SELECT {t '23:59:58'} FROM t` ↦ `SELECT TIME '23:59:58' FROM t` |
| cases | `timestamp_literal` | `SELECT {ts '2020-01-31 23:59:58.123'} FROM t` ↦ `SELECT TIMESTAMP '2020-01-31 23:59:58.123' FROM t` |
| cases | `typed_literal_optional_whitespace` | `SELECT { d '2020-01-31' } FROM t` ↦ `SELECT DATE '2020-01-31' FROM t` |
| cases | `outer_join_unwrapped` | `SELECT * FROM {oj t1 LEFT OUTER JOIN t2 ON t1.id = t2.id}` ↦ `SELECT * FROM t1 LEFT OUTER JOIN t2 ON t1.id = t2.id` |
| cases | `outer_join_optional_whitespace` | `SELECT * FROM { oj  t1 RIGHT JOIN t2 ON t1.id = t2.id }` ↦ `SELECT * FROM t1 RIGHT JOIN t2 ON t1.id = t2.id` |
| cases | `interval_day` | `SELECT {interval '1' DAY} FROM t` ↦ `SELECT INTERVAL '1' DAY FROM t` |
| cases | `interval_year_to_month` | `SELECT {interval '3-4' YEAR TO MONTH} FROM t` ↦ `SELECT INTERVAL '3-4' YEAR TO MONTH FROM t` |
| cases | `interval_day_to_second` | `SELECT {interval '5 6:7:8' DAY TO SECOND} FROM t` ↦ `SELECT INTERVAL '5 6:7:8' DAY TO SECOND FROM t` |
| cases | `interval_optional_whitespace` | `SELECT { interval '10' SECOND } FROM t` ↦ `SELECT INTERVAL '10' SECOND FROM t` |
| cases | `guid_escape_unchanged` | `SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t` ↦ same |
| cases | `call_escape_unchanged` | `SELECT {call myproc(?)}` ↦ same |
| cases | `call_assignment_escape_unchanged` | `SELECT {? = call myproc(?)}` ↦ same |
| cases | `like_escape_unchanged` | `SELECT a FROM t WHERE b LIKE 'x%' {escape '\'}` ↦ same |
| cases | `generic_scalar_function_unwrapped` | `SELECT {fn UCASE(name)} FROM t` ↦ `SELECT UCASE(name) FROM t` |
| cases | `generic_scalar_function_optional_whitespace` | `SELECT { fn LCASE(name) } FROM t` ↦ `SELECT LCASE(name) FROM t` |
| cases | `three_part_name_unchanged` | `SELECT catalog.schema.tbl.a FROM catalog.schema.tbl` ↦ same |
| cases | `unknown_escape_unchanged` | `SELECT {foo bar} FROM t` ↦ same |
| cases | `unterminated_escape_unchanged` | `SELECT {d '2020-01-31' FROM t` ↦ same |
| cases | `malformed_typed_literal_unchanged` | `SELECT {d 2020-01-31} FROM t` ↦ same |
| cases | `top_plain_rewritten` | `SELECT TOP 3 a FROM t` ↦ `SELECT a FROM t FETCH FIRST 3 ROWS ONLY` |
| cases | `top_parenthesized_rewritten` | `SELECT TOP (5) a FROM t` ↦ `SELECT a FROM t FETCH FIRST 5 ROWS ONLY` |
| cases | `top_with_order_by_rewritten` | `SELECT TOP 10 a, b FROM t ORDER BY a` ↦ `SELECT a, b FROM t ORDER BY a FETCH FIRST 10 ROWS ONLY` |
| cases | `top_zero_rewritten` | `SELECT TOP 0 a FROM t` ↦ `SELECT a FROM t FETCH FIRST 0 ROWS ONLY` |
| cases | `top_lowercase_keywords_rewritten` | `select top 3 a from t` ↦ `select a from t FETCH FIRST 3 ROWS ONLY` |
| cases | `top_percent_unchanged` | `SELECT TOP (5) PERCENT a FROM t` ↦ same |
| cases | `top_with_ties_unchanged` | `SELECT TOP (5) WITH TIES a FROM t ORDER BY a` ↦ same |
| cases | `top_parameter_operand_unchanged` | `SELECT TOP (@n) a FROM t` ↦ same |
| cases | `top_expression_operand_unchanged` | `SELECT TOP (1 + 2) a FROM t` ↦ same |
| cases | `top_nested_select_unchanged` | `SELECT a FROM (SELECT TOP 3 b FROM t) x` ↦ same |
| cases | `top_union_unchanged` | `SELECT TOP 3 a FROM t UNION SELECT a FROM u` ↦ same |
| cases | `delete_top_unchanged` | `DELETE TOP (3) FROM t` ↦ same |
| cases | `update_top_unchanged` | `UPDATE TOP (3) t SET a = 1` ↦ same |
| cases | `escape_inside_string_literal_unchanged` | `SELECT '{d ''2020-01-31''}' FROM t` ↦ same |
| cases | `escape_inside_quoted_identifier_unchanged` | `SELECT "{d '2020-01-31'}" FROM t` ↦ same |
| cases | `escape_inside_bracket_identifier_rewritten_as_identifier` | `SELECT [{d '2020-01-31'}] FROM [t]` ↦ `SELECT "{d '2020-01-31'}" FROM "t"` |
| cases | `escape_inside_line_comment_unchanged` | `SELECT 1 -- {d '2020-01-31'}\nFROM t` ↦ same |
| cases | `escape_inside_block_comment_unchanged` | `SELECT 1 /* {fn CONVERT(x, SQL_INTEGER)} */ FROM t` ↦ same |
| cases | `top_inside_string_literal_unchanged` | `SELECT 'SELECT TOP 3 a FROM t' FROM t` ↦ same |
| cases | `top_inside_bracket_identifier_rewritten_as_identifier` | `SELECT [TOP 3] FROM [t]` ↦ `SELECT "TOP 3" FROM "t"` |
| cases | `top_and_convert_compose` | `SELECT TOP 3 {fn CONVERT(x, SQL_INTEGER)} FROM t` ↦ `SELECT CAST(x AS INTEGER) FROM t FETCH FIRST 3 ROWS ONLY` |
| cases | `top_and_bracket_compose` | `SELECT TOP 2 [a] FROM [t]` ↦ `SELECT "a" FROM "t" FETCH FIRST 2 ROWS ONLY` |
| ansi_cases | `fetch_first_without_escape_is_idempotent` | `SELECT a FROM t FETCH FIRST 3 ROWS ONLY` ↦ same |
| ansi_cases | `top_rewrite_output_is_idempotent` | `SELECT "a" FROM "t" FETCH FIRST 3 ROWS ONLY` ↦ same |
| ansi_cases | `cast_output_is_idempotent` | `SELECT CAST(price AS DOUBLE PRECISION) FROM t` ↦ same |
| ansi_cases | `date_literal_output_is_idempotent` | `SELECT DATE '2020-01-31' FROM t` ↦ same |
| ansi_cases | `interval_output_is_idempotent` | `SELECT INTERVAL '1' DAY FROM t` ↦ same |
| ansi_cases | `outer_join_output_is_idempotent` | `SELECT * FROM t1 LEFT OUTER JOIN t2 ON t1.id = t2.id` ↦ same |
| ansi_cases | `braced_passthrough_is_idempotent` | `SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t` ↦ same |
| wide_cases | `wide_mapping_next_to_lone_surrogate` | `SELECT {d '2020-01-31'}, <D800> FROM t` ↦ `SELECT DATE '2020-01-31', <D800> FROM t` |
| wide_cases | `wide_top_rewrite_next_to_lone_surrogate` | `SELECT TOP 3 <D800> FROM t` ↦ `SELECT <D800> FROM t FETCH FIRST 3 ROWS ONLY` |

### Fixture and acceptance

The mapping cases live under the top-level `mappings` key of the same
hand-authored file, `test-data/expected/sql-normalization.json`. The `engine`
key and every `engine` case stay unchanged. Shape:

```json
{ "version": 1,
  "engine":   { "cases": [...], "ansi_cases": [...], "wide_cases": [...] },
  "mappings": {
    "cases":       [ { "name": "...", "input": "...", "expected": "..." } ],
    "ansi_cases":  [ { "name": "...", "input": "...", "expected": "..." } ],
    "wide_cases":  [ { "name": "...", "input_units": [0,0], "expected_units": [0,0] } ]
  } }
```

**Test semantics the coder implements** in `sdk/src/odbc/sql_normalize/`
(module `mappings`):

- ANSI path: encode each `mappings.cases`/`mappings.ansi_cases` `input` to
  `CP_ACP` bytes, call the composed ANSI normalizer, decode the result from
  `CP_ACP`, and compare with `expected`. Do not run the ANSI path on UTF-8
  bytes.
- Wide path: pass `mappings.wide_cases` `input_units` directly to the composed
  `[u16]` normalizer and compare `expected_units`; the lone surrogate must
  survive. Use the same JSON readers as the engine tests, scoped to the
  `mappings` key.
- Idempotence: assert the composed normalizer returns `expected` unchanged for
  every `mappings.cases` entry and for every `mappings.ansi_cases` entry.
- Composition: the same module must keep every `engine` case green, including
  `mapping_constructs_pass_through`, so the scanner-only groups still prove the
  scanner alone.
- Negative unit cases: the three unknown/malformed escapes, the seven
  literal/identifier/comment safety cases (as mappings not applied), and every
  non-plain `TOP` passthrough.

**Acceptance command.**

```powershell
cargo test -q -p flex-odbc --lib sql_normalize::mappings -- --test-threads=1
```

### Conflicts / pending

- No capture conflict: there is no SQL Server capture for this task. The
  Microsoft escape-sequence pages fix each grammar; ADR 0017 §3 is the sole
  normative source for the `CONVERT` type map, the unbraced interval output,
  the pass-through set, and `TOP` (which has no ODBC reference entry).
- Deliberately out of scope, per ADR 0017 §3 and still unchanged: `+`
  concatenation, `SET NOCOUNT`/`GO`, `ISNULL`, `GETDATE()`, vendor functions,
  and `NVARCHAR` literals.
- No `PENDING_REPLAY`, `REQUIRED_SCENARIOS`, or baseline-tool change: the
  fixture commit adds no runtime assertion until the coder lands the mapping
  module, so it is green by construction.

## Host wiring (task `0-host-sql-normalizer-wiring`)

This section is the fixture for task `0-host-sql-normalizer-wiring`, the gated
wiring of the composed mapping normalizer into the six SQL-bearing
entrypoints: `SQLExecDirect`, `SQLExecDirectW`, `SQLPrepare`, `SQLPrepareW`,
`SQLNativeSql`, and `SQLNativeSqlW`. The normalizer, the capability accessor
(`handles::Environment::supports_normalized_sql()`, set from
`HelloResponse.supports_normalized_sql`), and ADR 0017 §1/§2/§4 are already on
`origin/main`; this task adds no normalizer behavior and no mapping. It is
spec-only: no SQL Server capture, no `function-baselines.json`,
`query-baselines.json`, or CSV change, no `REQUIRED_SCENARIOS`, no
`PENDING_REPLAY`, and no new golden JSON.

The Composition subsection above already fixes that the wiring calls one
normalizer per width — `normalize_ansi` for the ANSI exports and
`normalize_units` for the wide exports — and not a scanner followed by a
separate mapping pass. This section fixes only where and when each entrypoint
calls it.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

The Reference digest above is reused by pointer and is unchanged; it was
re-verified against that page for this task (Returns, the full SQLSTATE table,
and the argument rules are identical). Nothing is duplicated here and nothing
is missing: the wiring adds no argument rule and no SQLSTATE. The page leaves
the transformation to the driver — `SQLNativeSql` "returns the SQL string as
modified by the driver" — so ADR 0017 §1/§2 defines the normalization and §4
fixes the returned text. `SQLExecDirect`, `SQLExecDirectW`, `SQLPrepare`, and
`SQLPrepareW` change no text semantics or diagnostics in the reference; their
existing host SQLSTATEs and validation order stay exactly as the ODBC behavior
rule documents them.

### Wiring rules (normative)

- **Call site and order.** Each of the six exports normalizes inside its
  existing `guard_with_handle` closure after every handle, connection-state,
  pointer, and length validation and after the application text is read to its
  validated extent, and before any request is built (`SQLExecDirect`/`W`,
  `SQLPrepare`/`W`) or any output is measured or written (`SQLNativeSql`/`W`).
  Exactly one normalizer call per invocation. A validation that already fails
  keeps its current SQLSTATE and is never normalized.
- **Gate.** `Environment::supports_normalized_sql()` decides. False — including
  a host-only environment with no channel — forwards and returns the
  application text byte-for-byte (wide: unit-for-unit): today's behavior and
  SQLSTATEs, unchanged. All six entrypoints still require an open connection
  first; `08003` and the other existing failures are unchanged and
  normalization is never reached for them.
- **ANSI.** `SQLExecDirect`, `SQLPrepare`, and `SQLNativeSql` pass the validated
  `CP_ACP` byte extent to `normalize_ansi` and continue with the normalized
  bytes (decoded to the existing `String` for the request, or written as the
  ANSI output). Do not normalize UTF-8 bytes.
- **Wide.** `SQLExecDirectW`, `SQLPrepareW`, and `SQLNativeSqlW` pass the
  validated `[u16]` extent to `normalize_units`, before the existing lossy
  UTF-8 conversion that builds the request. That conversion is otherwise
  unchanged: a lone surrogate in ExecDirectW/PrepareW text still becomes the
  replacement character on the wire, as today. `SQLNativeSqlW` returns units
  with no UTF-8 round trip, so a lone surrogate survives end to end.
- **ExecDirect.** Normalize before the data-at-execution split in the shared
  direct-execute path, so the text retained for the final `SQLParamData`
  execution is the normalized text. The split itself, the parameter snapshot,
  and every parameter-conversion SQLSTATE are unchanged.
- **Prepare.** The statement's retained prepared text is the normalized text;
  `?` marker positions are preserved, so `SQLNumParams` reports the same count
  and `SQLDescribeParam` (which carries no text) is unchanged. The open-cursor
  `24000` gate and the validation order are unchanged: the gate runs before any
  request, and normalization adds no request.
- **NativeSql.** The returned text is exactly the text the host would put on
  the wire: normalized when the bit was advertised, raw otherwise. A null
  `OutStatementText`, `TextLength2Ptr`, `BufferLength`, and the `01004`
  truncation warning are all measured on the returned (normalized) text, in
  today's units — ANSI bytes, wide `SQLWCHAR` units. Normalization can change
  the length (a `{d '...'}` escape grows by one byte; a plain `TOP n` grows by
  the appended clause), so a buffer that fit the raw text can truncate the
  normalized text.
- **No new SQLSTATE.** The composed normalizer is conservative and never
  rejects, so it cannot fail a call. Every existing diagnostic, including the
  truncation `01004`, keeps its trigger and message.
- **Exactly once.** Do not normalize the retained prepared text again at
  `SQLExecute`, the retained direct text at `SQLParamData`, or the NativeSql
  output a second time.

### Scenarios

One line per scenario. All are ABI tests in
`sdk/abi-tests/tests/statement.rs`; none is a `ScenarioDefinition` and none is
a capture. The capability-present cases use
`with_mock_env("", &[("MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL", "1")], ...)`
(the empty mode selects no mock fault mode); the absent cases omit that
variable, so the mock's default `false` applies. The present cases observe the
wire text through `MOCK_SIDECAR_REPORT`: the existing
`prepare <c> <s> <query>` line and the single-statement `exec_direct` line,
which this task extends with the query as its trailing field —
`exec_direct <c> <s> static_cursor=<bool> row_limit=<n> <query>` — an approved
additive test-observability change in the mock. NativeSql is host-local, so its
scenarios assert the returned buffer and that the report gained no data-request
line.

- `exec_direct_capability_absent_forwards_raw_text` - `SQLExecDirect` with the bit absent sends the application bytes unchanged.
- `exec_direct_normalizes_before_the_wire` - `SQLExecDirect` with the bit present sends the normalized `TOP` text.
- `exec_direct_w_capability_absent_forwards_raw_text` - `SQLExecDirectW` with the bit absent sends the application units unchanged.
- `exec_direct_w_normalizes_before_the_wire` - `SQLExecDirectW` with the bit present sends the normalized bracketed-identifier text.
- `exec_direct_data_at_execution_retains_normalized_text` - with the bit present, the text retained across the data-at-execution split and sent on the final `SQLParamData` is normalized, not the application text.
- `prepare_capability_absent_forwards_raw_text` - `SQLPrepare` with the bit absent sends the application bytes unchanged.
- `prepare_normalizes_before_the_wire` - `SQLPrepare` with the bit present sends the normalized `{d '...'}` text.
- `prepare_marker_count_unchanged_after_normalization` - normalization preserves `?` positions, so a prepared `UPDATE ... ? ... ?` reports the same `SQLNumParams` count.
- `prepare_w_capability_absent_forwards_raw_text` - `SQLPrepareW` with the bit absent sends the application units unchanged.
- `prepare_w_normalizes_before_the_wire` - `SQLPrepareW` with the bit present sends the normalized `{fn CONVERT}` text.
- `native_sql_capability_absent_returns_raw_text` - `SQLNativeSql` with the bit absent returns the CP_ACP application text and its length and sends nothing.
- `native_sql_returns_normalized_text` - `SQLNativeSql` with the bit present returns the normalized CP_ACP text, keeps a non-ASCII round trip, and measures `TextLength2Ptr`, `01004` truncation, and a null `OutStatementText` on the normalized text.
- `native_sql_w_capability_absent_returns_raw_units` - `SQLNativeSqlW` with the bit absent returns the application units and their unit length.
- `native_sql_w_returns_normalized_units` - `SQLNativeSqlW` with the bit present returns normalized units, preserves a lone surrogate end to end, and measures the unit count and `01004` truncation on the normalized units.

### Expected outcomes

Every row returns `SQL_SUCCESS` except where noted, and no row changes a
SQLSTATE. `<D800>` is the single code unit `0xD800`. `<c>` and `<s>` are the
mock's connection and statement ids, which the assertions do not pin. CP_ACP
text is encoded and decoded with `flex_odbc::platform::encode_ansi` /
`decode_ansi` (the `flex_odbc` dev-dependency) on both sides, never
hand-written, so the non-ASCII assertion stays code-page portable.

| Scenario | API | Bit | Input ↦ observed text |
|---|---|---|---|
| `exec_direct_capability_absent_forwards_raw_text` | SQLExecDirect | absent | `SELECT TOP 3 a FROM t` ↦ wire query `SELECT TOP 3 a FROM t` |
| `exec_direct_normalizes_before_the_wire` | SQLExecDirect | present | `SELECT TOP 3 a FROM t` ↦ wire query `SELECT a FROM t FETCH FIRST 3 ROWS ONLY` |
| `exec_direct_w_capability_absent_forwards_raw_text` | SQLExecDirectW | absent | `SELECT [col] FROM [t]` ↦ wire query `SELECT [col] FROM [t]` |
| `exec_direct_w_normalizes_before_the_wire` | SQLExecDirectW | present | `SELECT [col] FROM [t]` ↦ wire query `SELECT "col" FROM "t"` |
| `exec_direct_data_at_execution_retains_normalized_text` | SQLExecDirect | present | `SELECT [name] FROM [customers] WHERE customer_id = ?` with a data-at-execution `SQL_C_CHAR` value `1` ↦ `SQL_NEED_DATA`, `SQL_NEED_DATA`, `SQL_SUCCESS`; no `exec_direct` line before the final `SQLParamData`, then one line whose query is `SELECT "name" FROM "customers" WHERE customer_id = '1'` (the mock substitutes a text literal) |
| `prepare_capability_absent_forwards_raw_text` | SQLPrepare | absent | `SELECT {d '2020-01-31'} FROM t` ↦ `prepare <c> <s> SELECT {d '2020-01-31'} FROM t` |
| `prepare_normalizes_before_the_wire` | SQLPrepare | present | `SELECT {d '2020-01-31'} FROM t` ↦ `prepare <c> <s> SELECT DATE '2020-01-31' FROM t` |
| `prepare_marker_count_unchanged_after_normalization` | SQLPrepare | present | `UPDATE [t] SET [a] = ? WHERE [b] = ?` ↦ `prepare <c> <s> UPDATE "t" SET "a" = ? WHERE "b" = ?`; `SQLNumParams` reports 2 |
| `prepare_w_capability_absent_forwards_raw_text` | SQLPrepareW | absent | `SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` ↦ `prepare <c> <s> SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` |
| `prepare_w_normalizes_before_the_wire` | SQLPrepareW | present | `SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` ↦ `prepare <c> <s> SELECT CAST(c AS INTEGER) FROM t` |
| `native_sql_capability_absent_returns_raw_text` | SQLNativeSql | absent | CP_ACP `SELECT [café], 'naïve €' FROM t` ↦ identical bytes, `TextLength2Ptr` = input byte length, no report line |
| `native_sql_returns_normalized_text` | SQLNativeSql | present | CP_ACP `SELECT [café], 'naïve €' FROM t` ↦ CP_ACP `SELECT "café", 'naïve €' FROM t`, `TextLength2Ptr` = normalized byte length, no report line |
| `native_sql_returns_normalized_text` (truncation) | SQLNativeSql | present | same input, `BufferLength` one byte below the normalized length ↦ `SQL_SUCCESS_WITH_INFO`/`01004`, `BufferLength - 1` bytes plus NUL written, `TextLength2Ptr` = full normalized byte length |
| `native_sql_returns_normalized_text` (null out) | SQLNativeSql | present | same input, null `OutStatementText`, negative `BufferLength` ↦ `SQL_SUCCESS`, `TextLength2Ptr` = full normalized byte length, nothing written |
| `native_sql_w_capability_absent_returns_raw_units` | SQLNativeSqlW | absent | units `SELECT [<D800>a] FROM t` (18 units) ↦ same 18 units, `TextLength2Ptr` 18 |
| `native_sql_w_returns_normalized_units` | SQLNativeSqlW | present | units `SELECT [<D800>a] FROM t` ↦ 18 units `SELECT "<D800>a" FROM t` with `<D800>` at index 8, `TextLength2Ptr` 18 |
| `native_sql_w_returns_normalized_units` (truncation) | SQLNativeSqlW | present | same input, `BufferLength` 10 units ↦ `SQL_SUCCESS_WITH_INFO`/`01004`, first 9 units plus NUL written, `TextLength2Ptr` 18 |

All other assertions are the entrypoints' today's behavior, unchanged: the
`HY009` null-text and `HY090` bad-length checks run before normalization, a
disconnected connection keeps its current code, and the Prepare open-cursor
`24000` gate posts no request and no normalizer call.

### Fixture and acceptance

This task is the spec only. The fixture commit adds no test and no golden file:
no `test-data/` change, no SQL Server capture, no
`tools/sqlserver-baseline/` scenario, no `REQUIRED_SCENARIOS`, no
`PENDING_REPLAY`, and no new JSON. The coder adds the scenarios as ABI tests in
`sdk/abi-tests/tests/statement.rs` and makes the one-line mock change above;
`MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` already exists and is not a fixture
change.

The ABI tests that assert raw passthrough today stay valid: the six dedicated
capability-absent tests pass an explicit `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL=0`
once the mock's default flips to true (see "Mock normalized fixtures" below).
`native_sql_through_the_dll`, `native_sql_w_through_the_dll`,
`exec_direct_w_through_the_dll`, `prepare_through_the_dll`,
`prepare_w_through_the_dll`, and `data_at_execution_through_the_dll` need no
environment override because their SQL text is a host-normalizer fixed point,
so they exercise the capability-present branch without a text change.

**Acceptance commands** (PowerShell, from the repository root):

```powershell
cargo build -p flex-odbc-test-harness
cargo build --release -p flex-odbc
cargo test -q -p flex-odbc-abi-tests --test statement -- --test-threads=1
```

The ABI package is `flex-odbc-abi-tests` (test target `statement`), and those
tests load `target\release\flex_odbc.dll`; a debug-only build leaves the old
release DLL in place and would exercise the unwired host.

### Replay plan

- `DriverApi` methods needed: none beyond the ABI symbols the tests resolve
  directly — `SQLAllocHandle`, `SQLFreeHandle`, `SQLSetEnvAttr`,
  `SQLDriverConnect`, `SQLDisconnect`, `SQLBindParameter`, `SQLExecDirect`/`W`,
  `SQLPrepare`/`W`, `SQLNativeSql`/`W`, `SQLParamData`, `SQLPutData`,
  `SQLNumParams`, and `SQLGetDiagRec`.
- Replay test location and scenario filter: `sdk/abi-tests/tests/statement.rs`,
  run with `--test statement`; the harness replay runner is not involved.
- Classification: every scenario is an ABI test of host behavior, so `replay`
  and `portability` do not apply (`n/a`). They are not flex/portable
  `ScenarioDefinition`s, never enter `function-baselines.json`, and are never
  captured. There is no `PENDING_REPLAY` entry and none is removed.
- Assertions: exact text equality on the report line's trailing query field and
  on the returned buffer; return codes exactly as above; no `match` fields.
  Each scenario's outcome: the six absent-bit rows assert the unchanged raw
  path, so they pass with or without the wiring; the eight present-bit rows
  (including the data-at-execution and marker-count rows) are green only after
  the coder lands the wiring. The fixture commit itself is green by
  construction because it adds no assertion.

### Conflicts / pending

- No capture conflict: no SQL Server capture is involved, and the reference
  explicitly leaves the transformation to the driver ("as modified by the
  driver"), so ADR 0017 is the sole normative source for what normalization
  does. No deviation is recorded in `docs/deferred.md`.
- The raw branch and the capability bit are temporary: ADR 0017 §7 stage 2
  removes them once no capability-absent sidecar ships, an owner decision
  already tracked in `docs/deferred.md`; it is not this task.
- Deliberately out of scope: `SQLExecDirectW`/`SQLPrepareW` wire text stays
  lossy for a lone surrogate because the existing UTF-8 conversion is
  unchanged; only `SQLNativeSqlW` carries units end to end.

## Harness dual dialect modes (task `0-normalized-dual-mode`)

This section is the fixture for task `0-normalized-dual-mode`, stage 1 of ADR
0017 §7. The host wiring (task `0-host-sql-normalizer-wiring`) already
normalizes SQL before the wire when the connected sidecar advertised
`HelloResponse.supports_normalized_sql`, and forwards raw bytes when the bit is
absent. This task adds per-wave capability control to the
`flex-odbc-test-harness` CLI and proves both dialect modes end to end: the
driver under test (`--library` or `--dll`) executes one probe statement against
a harness-owned, in-process recording stub gRPC server whose hello reply
advertises the wave's capability.

The probe is the frozen golden pair `top_and_bracket_compose` from
`test-data/expected/sql-normalization.json`; it exercises the bracket rewrite
and the `TOP` rewrite in one statement. This fixture adds no golden case.

### Normative sources

- `docs/adr/0017-host-sql-normalization.md` §1 (capability-negotiated
  normalization) and §7 stage 1 (raw and normalized dual-mode runs).
- `docs/test-specs/phase-0/sidecar-capabilities.md` (the
  `supports_normalized_sql` hello capability the stub advertises).
- `test-data/expected/sql-normalization.json` `mappings.cases`
  `top_and_bracket_compose` (the probe and its normalized text).
- The "Host wiring" section above (the gated entrypoint behavior the waves
  observe).

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

### Reference digest

Re-fetched once for this task and unchanged from the engine section's digest,
which this section reuses by pointer for its sixteen-row **SQLSTATE** table and
its **Argument rules**. The statements this task relies on, verbatim:

- **Summary.** SQLNativeSql returns the SQL string as modified by the driver.
  SQLNativeSql does not execute the SQL statement.
- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or
  SQL_INVALID_HANDLE.
- *InStatementText* [Input] SQL text string to be translated.

No entrypoint behavior changes: the dialect waves drive `SQLExecDirect`, add no
Returns value and no SQLSTATE, and assert only the query text that reaches the
wire. The reference leaves that text to the driver ("as modified by the
driver"), so ADR 0017 §1/§2 fixes what "normalized" text is.

### CLI contract

`flex-odbc-test-harness` gains `--sql-dialect <raw|normalized|absent>`,
repeatable; each occurrence is one wave, and the waves run in argument order.
Each wave:

1. Starts a fresh, harness-owned, in-process recording stub gRPC server with
   the same TLS/PKI and `GrpcConfig::for_mode` machinery the CLI already uses.
   Its `HelloResponse` advertisement is:
   - `normalized`: `supports_normalized_sql: true`;
   - `raw`: `supports_normalized_sql` explicitly `false`;
   - `absent`: the field left at its proto3 default (wire-identical to
     `false`), modeling a pre-capability version-1 sidecar.
2. Connects through the selected driver, allocates one statement, and executes
   exactly one probe with `SQLExecDirect` (see the wire table).
3. Asserts the stub received exactly one `ExecDirectRequest` whose `query`
   equals the expected text and that `SQLExecDirect` returned `SQL_SUCCESS`.
4. Prints `PASS  dialect <mode>`; on failure `FAIL  dialect <mode>` plus an
   indented reason. The run prints `      <n> passed, <m> failed` like the other
   tiers, and exits non-zero when any wave fails.

Validation (each is a distinct usage error naming the conflicting flag):

- `--sql-dialect` with an unknown value is an error naming `raw`,
  `normalized`, and `absent`.
- `--sql-dialect` cannot be combined with `--sidecar`, `--dm`, `--replay`,
  `--queries`, `--parameters`, or `--allow-unsupported`: it runs only its own
  waves, so no two driver configurations are ever alive at once.
- `--library` / `--dll` select the driver as today; neither is required.

Library API the coder provides (the fixture names it so it is not reinvented):

- `flex_odbc_test_harness::grpc_conformance::SqlDialect` enum `Raw`,
  `Normalized`, `Absent`; `SqlDialect::parse(&str) -> Option<Self>`;
  `SqlDialect::as_str(&self) -> &'static str`.
- `StubFactory::dialect(dialect: SqlDialect) -> (Self, QueryCapture)` — a stub
  that records every `exec_direct` query and answers success.
- `QueryCapture::exec_direct_queries(&self) -> Vec<String>`.
- `grpc_conformance::run_dialect_wave(mode: &DriverMode, dialect: SqlDialect)
  -> Result<(), String>` — the one-wave driver body, reusable from tests.

### Wire assertion table

| Mode | Sidecar advertisement | Probe input | Expected wire query |
|---|---|---|---|
| `raw` | `supports_normalized_sql: false` | `SELECT TOP 2 [a] FROM [t]` | `SELECT TOP 2 [a] FROM [t]` |
| `absent` | field at proto3 default (decodes `false`) | `SELECT TOP 2 [a] FROM [t]` | `SELECT TOP 2 [a] FROM [t]` |
| `normalized` | `supports_normalized_sql: true` | `SELECT TOP 2 [a] FROM [t]` | `SELECT "a" FROM "t" FETCH FIRST 2 ROWS ONLY` |

The probe and its normalized text are the frozen golden pair
`mappings.cases.top_and_bracket_compose`; a wire query that differs by any byte
fails that wave.

### Scenarios

One line per test, all in `test-harness/tests/grpc_conformance.rs`.

CLI validation and waves:

- `cli_sql_dialect_waves_run_both_modes` - one invocation with
  `--library --sql-dialect raw --sql-dialect normalized --sql-dialect absent`
  exits success and prints all three `PASS  dialect <mode>` lines.
- `cli_sql_dialect_rejects_an_unknown_mode` - `--sql-dialect maybe` fails and
  names `raw`, `normalized`, and `absent`.
- `cli_sql_dialect_rejects_a_sidecar_wave` - `--sidecar <mock> --sql-dialect
  raw` fails and names `--sidecar`.
- `cli_sql_dialect_rejects_a_golden_tier` - `--replay`, `--queries`,
  `--parameters`, `--allow-unsupported`, and `--dm --dsn <name>` each fail with
  `--sql-dialect` and name the conflicting flag.

Library-level waves (`StubFactory::dialect` + `LibraryDriver`):

- `sql_dialect_absent_bit_forwards_raw_text` - the proto3-default advertisement
  forwards the probe verbatim.
- `sql_dialect_raw_wave_sends_raw_text` - an explicit `false` forwards the probe
  verbatim.
- `sql_dialect_advertised_bit_sends_normalized_text` - `true` sends the exact
  normalized text.

### Expected outcomes

Every call returns `SQL_SUCCESS`; no row changes a SQLSTATE. `<probe>` is
`SELECT TOP 2 [a] FROM [t]`; `<normalized>` is
`SELECT "a" FROM "t" FETCH FIRST 2 ROWS ONLY`. Each library-level test asserts
`exec_direct_queries()` is exactly one element.

| Test | Driver | Dialect | Wire query | Return |
|---|---|---|---|---|
| `cli_sql_dialect_waves_run_both_modes` | library | raw, normalized, absent | `<probe>`, `<normalized>`, `<probe>` | `SQL_SUCCESS` per wave |
| `cli_sql_dialect_rejects_an_unknown_mode` | library | `maybe` | none (usage error) | n/a |
| `cli_sql_dialect_rejects_a_sidecar_wave` | library | raw | none (usage error) | n/a |
| `cli_sql_dialect_rejects_a_golden_tier` | library / dm | raw | none (usage error) | n/a |
| `sql_dialect_absent_bit_forwards_raw_text` | library | absent | `<probe>` | `SQL_SUCCESS` |
| `sql_dialect_raw_wave_sends_raw_text` | library | raw | `<probe>` | `SQL_SUCCESS` |
| `sql_dialect_advertised_bit_sends_normalized_text` | library | normalized | `<normalized>` | `SQL_SUCCESS` |

The `normalized` text is exactly the golden pair's expected value; the two raw
rows are the probe byte for byte.

### Fixture and acceptance

This task adds no SQL Server capture, no `tools/sqlserver-baseline/` scenario,
no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry, and no
`test-data/expected/*.json` or CSV change. The in-process CSV stub behind the
existing golden tiers still advertises `supports_normalized_sql: false`, while
the Rust and C# starters advertise true as of task `0-starters-normalized` and
the Java sample advertises true as of task `0-java-normalized-catalog`, and
therefore receive host-normalized text; the in-process and sample `--replay`,
`--queries`, and `--parameters` tiers remain behaviorally unchanged because the
query-tier text is a host-normalizer fixed point. The mock's hello reply is
unchanged by this task; `0-normalized-dual-mode-fixtures` flips that mock
default to true and rekeys its catalogs, which moves only the mock's golden
replay to normalized text.

The fixture commit adds only this section and the tests; it is red by
construction until the coder lands the CLI flag, `SqlDialect`, `QueryCapture`,
`StubFactory::dialect`, and `run_dialect_wave`.

**Acceptance command.**

```powershell
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
```

### Replay plan

- `DriverApi` methods needed: none beyond the existing helpers — the tests use
  `alloc_handle`, `set_env_attr`, `driver_connect`, `exec_direct`,
  `free_handle`, and `diagnostics`; the CLI waves reuse `run_dialect_wave`.
- Replay test location and scenario filter:
  `test-harness/tests/grpc_conformance.rs`; no `ScenarioDefinition` and no
  harness replay filter is involved.
- Classification: every scenario is a host-only SDK conformance test, so
  `replay` / `portability` do not apply (`n/a`). None enters
  `function-baselines.json`; none is captured.
- `PENDING_REPLAY` entries added or removed: none.
- Assertions: exact string equality on the captured `ExecDirectRequest.query`,
  the exact `SQL_SUCCESS` return, and CLI text (`PASS  dialect <mode>` and the
  conflicting flag name). No `match` fields. Each scenario's outcome: the three
  library-level waves are green once `StubFactory::dialect` and `QueryCapture`
  land; the four CLI scenarios are green once the flag, its validation, and the
  wave printer land. Before that the whole test binary fails to compile, so the
  fixture commit adds no passing assertion.

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved, the reference leaves the wire text to the driver, and ADR 0017
  §1/§2/§7 is the sole normative source for both dialect texts. Nothing is
  recorded in `docs/deferred.md`.
- Deliberately out of scope: the default flip that removes the raw branch
  (ADR 0017 §7 stage 2) and the mock/golden rekey
  (`0-normalized-dual-mode-fixtures`).

## Mock normalized fixtures (task `0-normalized-dual-mode-fixtures`)

This section is the fixture for task `0-normalized-dual-mode-fixtures`, the
mock-and-golden rekey of ADR 0017 §7 stage 1. The queue record's current goal
supersedes the earlier dual-catalog plan. There is **one catalog**, and its
text is the exact host-normalizer output. The mock's hello reply advertises
`supports_normalized_sql: true` by default, so the gated host sends that text;
there is no raw catalog, no dual-mode run, and no fallback between dialects.
The capability-removal task `0-drop-normalized-capability` deletes the
advertisement and the harness's dual-mode control; that removal is out of
scope here.

This task adds no capture and no driver behavior. It rekeys the mock's three
exact-text consumers — `GOLDEN_CASES`, `REPLAY_CASES`, and the DirectQuery
case fragments — to the normalized text and freezes the shared
raw/normalized pair table the drift guard reads. `direct-query-cases.json`
alone is not enough: the mock replay and the golden catalog are exact-text
fixtures too, and all three move together.

### Normative sources

- `docs/adr/0017-host-sql-normalization.md` §3 (the mapping table the
  normalized text must equal), §6 (the captured corpus replays through the
  normalizer), and §7 stage 1 (the capability gate). §7's "one catalog per
  dialect mode" wording is superseded for this task by the queue record: the
  mock has one normalized catalog, and raw/absent behavior stays proven by the
  in-process harness stub (`grpc_conformance::SqlDialect::Absent`) until the
  capability is removed.
- `docs/test-specs/phase-0/sql-normalization.md` "Mappings" and "Host wiring"
  above (the mapping golden pairs and the capability gate).
- `test-data/expected/function-baselines.json` (the replayed statements),
  `test-data/expected/query-baselines.json` (the golden cases), and
  `test-data/power-bi/direct-query/power-bi-directquery.json` (the DirectQuery
  trace text). None of those files changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

### Reference digest

Re-fetched once for this task (page `updated_at` 2026-08-24) and identical to
the engine section's digest, which this section reuses **by pointer** for its
**Returns**, its full sixteen-row **SQLSTATE** table, and its **Argument
rules**. The statements this task relies on, verbatim:

- **Summary.** SQLNativeSql returns the SQL string as modified by the driver.
  SQLNativeSql does not execute the SQL statement.
- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or
  SQL_INVALID_HANDLE.
- *InStatementText* [Input] SQL text string to be translated.

Nothing in the digest is stale and nothing is duplicated. This task adds no
entrypoint argument and no SQLSTATE: it changes only which frozen text the mock
catalog answers and which text the gated host sends. The reference leaves the
transformation to the driver ("as modified by the driver"), so ADR 0017 §2/§3
is the normative source for the normalized text.

### The one-catalog rule (normative)

- The mock selects **no** dialect. Its `GOLDEN_CASES`, `REPLAY_CASES`, and
  DirectQuery fragments store the host normalizer's output; a request is
  matched against that one catalog. There is no raw catalog and a miss is a
  miss.
- The mock's existing `normalize_sql` (whitespace collapse + ASCII lower-case)
  is only a comparison fold. It is **not** the host normalizer and must never
  produce the fixture's normalized text. The catalog text is the host
  normalizer's ADR 0017 §3 output, frozen here.
- Golden-case matching keeps the fold on both sides (`normalize_sql(query) ==
  normalize_sql(case.sql)`), so the stored text may keep the host's case and
  spacing. DirectQuery matching applies the same fold to the query **and** to
  each fragment (`normalized.contains(&normalize_sql(fragment))`) so the
  fixture can store the exact normalized text (`CAST`, `FETCH FIRST`) without
  lower-casing it in the file. The first case whose fragments all match wins,
  most-specific first, unchanged.
- The mock advertises `HelloResponse.supports_normalized_sql: true` by default.
  `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` remains an override with the existing
  `env_flag` truthiness: absent means true; a present value is true only for
  `1`/`true`/`yes` and false otherwise (`0`/`false`/`no` included).
  `SidecarConfig::set_supports_normalized_sql(false)` must therefore set `0`
  instead of removing the variable; `SidecarConfig::new` still removes it, so
  a fresh mock advertises true. The helper is
  `match env_var("MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL") { None => true, Some(_) => env_flag("MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL") }`.
- The host's capability-absent (proto3-default) branch remains covered by the
  in-process stub in `test-harness/tests/grpc_conformance.rs` (`SqlDialect::
  Absent` leaves the field at its wire default), not by the mock. The mock's
  explicit `0` covers the false branch that the ABI tests need.
- `scripts/test.ps1` needs no change: it sets no
  `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL`, runs the whole workspace suite with
  `--test-threads=1` (picking up the updated `sidecar_capabilities` test), and
  its sample golden tiers use the Rust/C#/Java sample sidecars: the Java sample
  advertises true as of task `0-java-normalized-catalog` and receives the
  normalized text, and the Rust and C# starters advertise true as of task
  `0-starters-normalized` (the tiers still pass because the query case is a
  fixed point).

### Pair-table shape (decision)

The drift guard reads a sibling group, `fixtures.pairs`, in
`test-data/expected/sql-normalization.json`:

```json
"fixtures": {
  "pairs": [
    { "name": "...", "raw": "...", "normalized": "..." }
  ]
}
```

The group stays a sibling so the host tests that index `engine` and
`mappings` ignore it. It holds 37 pairs: 3 `golden.*`, 22 `replay.*`, and 12
`direct-query.*`. Each mock fixture has exactly one pair. The two bracket-alias
catalog pairs and the six rewritten DirectQuery fragments carry a `raw` that
differs from `normalized`; the rest store both explicitly with equal text.

One DirectQuery fragment is a region, not a standalone statement:
`direct-query.created_at_count_projection` (`select top 1000001 "created_at",
count(`). The host moves the `TOP` operand to a `FETCH FIRST 1000001 ROWS ONLY`
clause appended to the whole statement, outside this fragment, so
`normalize(raw)` would append the clause inside `count(`. Its `normalized` is
the corresponding region of the whole statement; the guard asserts the exact
`TOP`-removal relation below instead of calling `normalize` on it. Every other
pair's `normalized` is the literal `normalize_units(raw)` output.

### Audit of every exact-text SQL match

`GOLDEN_CASES` (3) and `REPLAY_CASES` (22): 23 texts are host-normalizer fixed
points and stay byte-identical. The two aliased IRD cases rewrite the bracketed
identifier only:

- `replay.ird_alias_bmp_and_astral` — `select name as [café😀] ...` ↦
  `select name as "café😀" ...`.
- `replay.ird_alias_astral_first` — `select name as [😀ab] ...` ↦
  `select name as "😀ab" ...`.

DirectQuery (9 cases, 12 distinct fragments): six rewrite and six stay
identical. The rewritten ones are the two `sum({ fn convert("quantity",
sql_float) })` fragments, the two whole-`TOP` fragments, the `created-at-count`
projection fragment, and the `{ fn convert(count(distinct(...)), sql_float) }`
fragment. The identity ones are `sum("revenue") as "c1"`, the rating and
created-at filters, the created-at `group by`, and the two `from` fragments.

Special-cased strings in the mock are already fixed points and need no rekey:
`set nocount on`, `select n from many_rows`, `select cast(null as int) as
nullable_value` (bare and `... from customers order by customer_id`), `select
'ab😀cd' as pair_text`, `select '😀' as pair_text`, the parameterized
`select name from customers where customer_id = ?` and
`... cast(customer_id as varchar(10)) = cast(` shapes, the four modeled batch
selects, and the DirectQuery parameter substitution. None contains a plain
`SELECT TOP`, an ODBC `{...}` escape, or a bracketed identifier.

The captured baselines need no text edit: the function replay's two
`SQLNativeSql`/`W` inputs contain an escape but their scenarios match only
`return` (the `result.text` field is not asserted), and the one prepared
`[name?column]` statement also matches only `return`; its prepare still
succeeds because the mock models no metadata for it. The two bracketed IRD
executes are the rekeyed `REPLAY_CASES` entries.

### Tests (one line each)

All new or changed tests are `#[cfg(test)]` unit tests in
`test-harness/src/bin/mock_sidecar.rs` unless named otherwise. Each is green
once the coder lands the changes below.

- `fixture_pairs_are_unique_and_referenced` - the pair table parses; names are unique; `raw`/`normalized` are non-empty; the counts are 3 `golden.`, 22 `replay.`, 12 `direct-query.` (37 total); the catalog and fragment tests below assert every pair is referenced, so no orphan pair survives.
- `fixture_pairs_are_host_normalizer_output` - for every pair, `normalize_units(&pair.raw.encode_utf16().collect::<Vec<_>>())` equals `pair.normalized.encode_utf16().collect::<Vec<_>>()`, except `direct-query.created_at_count_projection`, for which `raw.replacen("select top 1000001 ", "select ", 1)` equals `normalized`. A failure names the pair. This is the proof that no `normalized` text was guessed.
- `mock_catalog_matches_the_pair_normalized_text` - for `GOLDEN_CASES` (prefix `golden.`) and `REPLAY_CASES` (prefix `replay.`), the pair count equals the case count (3 and 22); each case has exactly one pair whose `normalized` equals `case.sql` byte for byte with the matching prefix; and `normalize_units(case.sql)` equals `case.sql` (the fixture is already host output, so a stale bracket or escape fails).
- `direct_query_fragments_match_the_pair_normalized_text` - the `direct-query.` pair count is 12; each `contains` fragment equals exactly one pair's `normalized` byte for byte; the number of distinct fragments is 12 and the number of referenced pairs is 12; and `normalize_units(fragment)` equals `fragment` for every fragment (no raw construct can hide in a fragment).
- `direct_query_cases_route_normalized_text` - replaces the existing routing test's raw inputs with the normalized `sum(...)`/`CAST(...)` text and asserts the rating-filtered → created-at-filtered → unfiltered order; a raw `select top ...` or `{ fn convert ... }` query returns `None`, proving there is no raw fallback.
- `sidecar_capabilities` (`test-harness/tests/sidecar_capabilities.rs`) - a fresh `SidecarConfig` reports `(true, Vec::new())`; `set_supports_normalized_sql(true)` still reports `(true, vec!["SQLColumns", "SQLGetData"])`; `set_supports_normalized_sql(false)` reports `(false, Vec::new())`. The test no longer claims an absent bit decodes false for the mock; `SqlDialect::Absent` owns that wire-default branch.
- Capability-absent ABI tests (`sdk/abi-tests/tests/statement.rs`, coder-owned): `exec_direct_capability_absent_forwards_raw_text`, `exec_direct_w_capability_absent_forwards_raw_text`, `prepare_capability_absent_forwards_raw_text`, `prepare_w_capability_absent_forwards_raw_text`, `native_sql_capability_absent_returns_raw_text`, and `native_sql_w_capability_absent_returns_raw_units` add `("MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL", "0")` to their `with_mock_env` extras. Their assertions and every other ABI test are unchanged; the other mock-backed ABI statements (`SELECT 1`, `select customer_id ...`) are normalizer fixed points.

### Expected outcomes

Every row is `SQL_SUCCESS` and no SQLSTATE changes; these are fixture texts, not
calls. "Same" means the normalized text is byte-identical to the raw text (the
pair table still stores both explicitly). Pair names are keys in
`fixtures.pairs`.

**Mock catalogs (`GOLDEN_CASES` / `REPLAY_CASES`, 25 cases).**

| Pair | Fixture | Raw text | Normalized text |
|---|---|---|---|
| `golden.country_revenue` | `GOLDEN_CASES[0]` | `select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country` | Same |
| `golden.customer_projection` | `GOLDEN_CASES[1]` | `select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id` | Same |
| `golden.order_projection` | `GOLDEN_CASES[2]` | `select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id` | Same |
| `replay.customer_id_and_name` | `REPLAY_CASES[0]` | `select customer_id, name from customers order by customer_id` | Same |
| `replay.credit_limit` | `REPLAY_CASES[1]` | `select credit_limit from customers order by customer_id` | Same |
| `replay.rating` | `REPLAY_CASES[2]` | `select rating from customers order by customer_id` | Same |
| `replay.active` | `REPLAY_CASES[3]` | `select active from customers order by customer_id` | Same |
| `replay.created_at` | `REPLAY_CASES[4]` | `select created_at from customers order by customer_id` | Same |
| `replay.country` | `REPLAY_CASES[5]` | `select country from customers order by customer_id` | Same |
| `replay.revenue` | `REPLAY_CASES[6]` | `select revenue from orders order by order_id` | Same |
| `replay.created_at_active_rating` | `REPLAY_CASES[7]` | `select created_at, active, rating from customers order by customer_id` | Same |
| `replay.ird_alias_bmp_and_astral` | `REPLAY_CASES[8]` | `select name as [café😀] from customers where 1 = 0` | `select name as "café😀" from customers where 1 = 0` |
| `replay.ird_alias_astral_first` | `REPLAY_CASES[9]` | `select name as [😀ab] from customers where 1 = 0` | `select name as "😀ab" from customers where 1 = 0` |
| `replay.binary_value` | `REPLAY_CASES[10]` | `select cast(0x0001ff as varbinary(3)) as bin_value` | Same |
| `replay.guid_value` | `REPLAY_CASES[11]` | `select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value` | Same |
| `replay.numeric_text` | `REPLAY_CASES[12]` | `select cast('1234.56' as varchar(20)) as num_text` | Same |
| `replay.numeric_text_invalid` | `REPLAY_CASES[13]` | `select cast('12x' as varchar(20)) as num_text` | Same |
| `replay.date_text` | `REPLAY_CASES[14]` | `select cast('2023-01-15' as varchar(20)) as date_text` | Same |
| `replay.time_text` | `REPLAY_CASES[15]` | `select cast('10:30:00' as varchar(20)) as time_text` | Same |
| `replay.timestamp_text` | `REPLAY_CASES[16]` | `select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text` | Same |
| `replay.bad_date_text` | `REPLAY_CASES[17]` | `select cast('2023-13-45' as varchar(20)) as bad_text` | Same |
| `replay.interval_year_text` | `REPLAY_CASES[18]` | `select 'INTERVAL ''163'' YEAR' as iv_text` | Same |
| `replay.interval_year_text_invalid` | `REPLAY_CASES[19]` | `select 'INTERVAL ''abc'' YEAR' as iv_text` | Same |
| `replay.interval_columns` | `REPLAY_CASES[20]` | the 13-column `select 'INTERVAL ''63'' YEAR' as c1, … as c13` case in the pair table | Same |
| `replay.unnamed_expression` | `REPLAY_CASES[21]` | `select 1 + 1` | Same |

**DirectQuery fragments (`direct-query-cases.json`, 9 cases and 12 distinct
fragments).** The `contains` list stores the normalized text below; the mock's
fold is applied to both the query and each fragment at match time.

| Pair | Case(s) | Raw fragment | Normalized fragment |
|---|---|---|---|
| `direct-query.sum_revenue_c1` | rating-filtered, created-at-filtered, unfiltered join | `sum("revenue") as "c1"` | Same |
| `direct-query.sum_convert_quantity_c2` | rating-filtered, created-at-filtered, unfiltered join | `sum({ fn convert("quantity", sql_float) }) as "c2"` | `sum(CAST("quantity" AS DOUBLE PRECISION)) as "c2"` |
| `direct-query.sum_convert_quantity_c1` | join-quantity | `sum({ fn convert("quantity", sql_float) }) as "c1"` | `sum(CAST("quantity" AS DOUBLE PRECISION)) as "c1"` |
| `direct-query.rating_filter` | rating-filtered | `"itbl"."rating" >=` | Same |
| `direct-query.created_at_filter` | rating-filtered, created-at-filtered | `where "itbl"."created_at" >=` | Same |
| `direct-query.country_group` | country-group | `select top 501 "country" from "flex_odbc_test"."dbo"."customers" group by "country" order by "country"` | `select "country" from "flex_odbc_test"."dbo"."customers" group by "country" order by "country" FETCH FIRST 501 ROWS ONLY` |
| `direct-query.created_at_count_projection` | created-at-count | `select top 1000001 "created_at", count(` | `select "created_at", count(` |
| `direct-query.created_at_count_group_by` | created-at-count | `from "flex_odbc_test"."dbo"."customers" group by "created_at"` | Same |
| `direct-query.created_at_group` | created-at-group | `select top 1000001 "created_at" from "flex_odbc_test"."dbo"."customers" group by "created_at"` | `select "created_at" from "flex_odbc_test"."dbo"."customers" group by "created_at" FETCH FIRST 1000001 ROWS ONLY` |
| `direct-query.count_case_from_customers` | count-case-customers | `from "flex_odbc_test"."dbo"."customers"` | Same |
| `direct-query.count_case_convert` | count-case-customers, count-case-orders | `{ fn convert(count(distinct("customer_id")), sql_float) }` | `CAST(count(distinct("customer_id")) AS DOUBLE PRECISION)` |
| `direct-query.count_case_from_orders` | count-case-orders | `from "flex_odbc_test"."dbo"."orders"` | Same |

### Fixture and acceptance

The fixture commit (tester) changes exactly three files:

- this section;
- `test-data/power-bi/direct-query/direct-query-cases.json`: each case's single
  `contains` list holds the normalized fragments above;
- `test-data/expected/sql-normalization.json`: the `fixtures.pairs` group.

The coder then changes `test-harness/src/bin/mock_sidecar.rs` (rekey the two
catalog entries, fold DirectQuery fragments, default the capability to true,
add the drift-guard tests and update the routing test),
`test-harness/src/lib.rs` (`set_supports_normalized_sql(false)` writes `0`),
`test-harness/tests/sidecar_capabilities.rs`, and the six capability-absent
cases in `sdk/abi-tests/tests/statement.rs` listed above. No `sdk/src/`,
`proto/`, `samples/`, or script change; no SQL Server capture; no
`function-baselines.json`, `query-baselines.json`, or CSV change; no
`REQUIRED_SCENARIOS` or `PENDING_REPLAY` change.

**Acceptance commands** (PowerShell, from the repository root):

```powershell
cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo run -q -p flex-odbc-test-harness -- --library --replay --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
cargo run -q -p flex-odbc-test-harness -- --library --queries --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
cargo build --release -p flex-odbc
cargo test -q -p flex-odbc-abi-tests --test statement -- --test-threads=1
```

The first command proves the sibling `fixtures` key is ignored by the host
golden. The harness suite builds the mock and now replays the normalized
catalog (the mock advertises true); the `--replay` and `--queries` tiers are
the golden normalized replay. The last two rerun the capability-absent ABI
branch with the explicit `0` and require the release DLL.

### Replay plan

- `DriverApi` methods needed: none beyond the existing replay surface
  (`alloc_handle`, `set_env_attr`, `driver_connect`, `exec_direct`,
  `prepare`/`execute`, `bind_parameter`, `fetch`, `get_data`, `free_handle`).
- Replay test location and scenario filter: `test-harness` unit/integration
  tests plus the mock-sidecar golden `--replay` and `--queries` tiers; no
  `ScenarioDefinition` and no harness replay filter is involved.
- Classification: every scenario is a fixture/drift-guard or host-only SDK
  conformance test, so `replay` / `portability` do not apply (`n/a`). None
  enters `function-baselines.json`; none is captured. The existing flex/portable
  scenarios replay once, against the normalized catalog; the passed set and
  every `PENDING_REPLAY` entry are unchanged.
- `PENDING_REPLAY` entries added or removed: none. This task resolves no
  deviation and introduces none.
- Assertions: exact byte equality between each fixture text and the pair table
  (or the explicit `TOP`-removal relation for the one fragment region), exact
  `SQL_SUCCESS` returns for the replay tiers, and the existing matchers. The
  fixture commit itself is red until the coder lands the rekey: the current
  mock still routes the old raw fragments, so
  `direct_query_cases_route_filtered_joins_before_the_unfiltered_shape` fails
  on the new normalized `contains` list, and the two bracket `REPLAY_CASES`
  would fail once the default capability flips. Both go green in the coder's
  commit, not by weakening a fixture.

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved; the reference leaves the wire text to the driver, and ADR 0017
  §3 is the sole normative source for each normalized text. Nothing is
  recorded in `docs/deferred.md`.
- The normalized texts were taken from the host normalizer itself (the mapping
  module), not guessed: the two catalog texts and the six rewritten fragments
  were checked byte for byte, and the guard recomputes them with
  `normalize_units`.
- The prior "Mock dual dialect fixtures" text was a draft under the superseded
  dual-catalog plan; the queue record's "there are no raw-mode fixtures and no
  dual-mode run" replaces it. That is a plan-currency change, not a deviation.
- Deliberately out of scope: `0-drop-normalized-capability` (delete the
  advertisement and the harness's dual-mode control and raw wave), the sample
  catalogs and `docs/sidecar-guide.md` (separate consumers), and any
  `--sql-dialect` CLI change.
