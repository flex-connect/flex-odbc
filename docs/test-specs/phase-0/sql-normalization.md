# SQL normalization engine (Phase 0)

> **Superseded for bracket handling by ADR 0043 and
> `docs/test-specs/phase-0/refactor-f32-dialect-neutral-normalizer.md`:** the
> engine no longer rewrites bracketed identifiers; `[` is ordinary text and the
> `engine` golden bracket rows are identity (input equals expected). The
> bracket-rewrite sections below record the original ADR 0017 design.

This spec covers task `0-host-sql-normalizer-engine`, the pure host-local SQL
normalizer engine in `sdk/src/odbc/sql_normalize/engine.rs`. The engine backs the
SQL-bearing entrypoints named in ADR 0017 §1/§4 — `native_sql`, `exec_direct`,
and `prepare` (the ODBC names without the `SQL` prefix): `SQLNativeSql`/`SQLNativeSqlW`,
`SQLExecDirect`/`W`, and `SQLPrepare`/`W`. Normalization is unconditional
(ADR 0017 §7 stage 2). This task implements no entrypoint and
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

Bracket-identifier cases (ADR 0043: `[` is ordinary text, so every bracket
case is identity; the original ADR 0017 rewrite design is recorded in the
superseded banner above):

- `bracket_identifier_simple` - `[col]` and `[t]` pass through unchanged.
- `bracket_identifier_doubled_close` - `[a]]b]` passes through unchanged.
- `bracket_identifier_embedded_quote` - `[a"b]` passes through unchanged.
- `mapping_constructs_pass_through` - `TOP`/`GETDATE()` and `[a]`/`[t]` pass through unchanged.
- `bracket_subscript_array_literal`, `bracket_subscript_index`, `bracket_subscript_string_key`, `bracket_subscript_nested`, `bracket_identifier_and_subscript` - subscripts and bracketed text pass through unchanged.

Negative cases:

- `marker_inside_bracket_identifier_preserved` - a `?` inside `[...]` is ordinary text and passes through unchanged.
- `unterminated_string_preserved` - an unterminated string passes the rest of the text through unchanged.
- `unterminated_quoted_identifier_preserved` - an unterminated double-quoted identifier passes the rest through unchanged.
- `unterminated_bracket_identifier_preserved` - an unterminated `[` passes the rest through unchanged.
- `unterminated_block_comment_preserved` - an unterminated block comment passes the rest through unchanged.
- `already_normalized_ansi_preserved` - already-normalized ANSI (identifiers, literals, comments, a marker) normalizes to itself.
- `bracket_quoted_output_is_idempotent` - the double-quoted form (`"a""b"`) normalizes to itself.
- `bracket_embedded_quote_output_is_idempotent` - the embedded-quote form (`"a""b"`) normalizes to itself.

Code-page and wide paths:

- `ansi_cp_acp_roundtrip_non_ascii` - `café` (identifier) and `naïve €` (literal) decode from CP_ACP, normalize, and re-encode to the same characters.
- `wide_bracket_identifier_and_marker` - a `[u16]` statement passes `[col]`/`[t]` through and keeps `?`.
- `wide_lone_surrogate_in_text_preserved` - a lone `0xD800` in ordinary text survives unchanged.
- `wide_lone_surrogate_in_bracket_identifier` - a lone `0xD800` inside `[`...`]` survives unchanged.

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
| cases | `bracket_identifier_simple` | `SELECT [col] FROM [t]` ↦ same |
| cases | `bracket_identifier_doubled_close` | `SELECT [a]]b] FROM t` ↦ same |
| cases | `bracket_identifier_embedded_quote` | `SELECT [a"b] FROM [t]` ↦ same |
| cases | `bracket_identifier_and_markers_preserved_in_place` | `UPDATE [t] SET [a] = ? WHERE [b] = ?` ↦ same |
| cases | `marker_inside_bracket_identifier_preserved` | `SELECT [a?b] FROM [t]` ↦ same |
| cases | `unterminated_string_preserved` | `SELECT 'abc [x]` ↦ same |
| cases | `unterminated_quoted_identifier_preserved` | `SELECT "abc [x]` ↦ same |
| cases | `unterminated_bracket_identifier_preserved` | `SELECT [abc "x" FROM t` ↦ same |
| cases | `unterminated_block_comment_preserved` | `SELECT 1 /* abc [x]` ↦ same |
| cases | `mapping_constructs_pass_through` | `SELECT TOP 3 [a], GETDATE() FROM [t]` ↦ same |
| cases | `ansi_cp_acp_roundtrip_non_ascii` | `SELECT [café], 'naïve €' FROM t` ↦ same |
| cases | `bracket_subscript_array_literal` | `SELECT ARRAY[1,2] FROM t` ↦ same |
| cases | `bracket_subscript_index` | `SELECT arr[1] FROM t` ↦ same |
| cases | `bracket_subscript_string_key` | `SELECT m['k'] FROM t` ↦ same |
| cases | `bracket_subscript_nested` | `SELECT ARRAY[arr[1]] FROM t` ↦ same |
| cases | `bracket_identifier_and_subscript` | `SELECT [a], ARRAY[1,2] FROM [t]` ↦ same |
| ansi_cases | `already_normalized_ansi_preserved` | `SELECT "a", "b""c", 'it''s' FROM "t" -- [note]\n/* block */ WHERE x = ?` ↦ same |
| ansi_cases | `bracket_quoted_output_is_idempotent` | `SELECT "a""b", "c" FROM "t"` ↦ same |
| ansi_cases | `bracket_embedded_quote_output_is_idempotent` | `SELECT "a""b" FROM "t"` ↦ same |
| wide_cases | `wide_bracket_identifier_and_marker` | `SELECT [col], ? FROM [t]` ↦ same |
| wide_cases | `wide_lone_surrogate_in_text_preserved` | `SELECT <D800> AS c FROM t` ↦ same |
| wide_cases | `wide_lone_surrogate_in_bracket_identifier` | `SELECT [<D800>a] FROM t` ↦ same |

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
- The capability negotiation and the raw-text branch were removed by task
  `0-drop-normalized-capability` (ADR 0017 §7 stage 2): normalization is now
  unconditional, field 12 of `HelloResponse` is reserved, and the protocol stays
  version 1. That removal is not part of the engine described above.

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
- `top_percent_passthrough` - `TOP (5) PERCENT` is not a plain outermost `TOP n`, so it passes through unchanged (see the pass-through section below).
- `top_with_ties_passthrough` - `TOP (5) WITH TIES` passes through unchanged.
- `top_parameter_operand_passthrough` - `TOP (@n)` passes through unchanged.
- `top_expression_operand_passthrough` - `TOP (1 + 2)` passes through unchanged.
- `top_nested_select_passthrough` - a nested `SELECT` TOP passes through unchanged.
- `top_union_passthrough` - a `UNION` TOP passes through unchanged.
- `delete_top_passthrough` - `DELETE TOP (3)` passes through unchanged.
- `update_top_passthrough` - `UPDATE TOP (3)` passes through unchanged.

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
- Negative unit cases: the three unknown/malformed escapes and the seven
  literal/identifier/comment safety cases (as mappings not applied). The eight
  non-plain `TOP` forms are pass-through cases in the restored-pass-through
  section below; they are not mapping rewrites.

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

This section is the fixture for task `0-host-sql-normalizer-wiring`, the
unconditional wiring of the composed mapping normalizer into the six SQL-bearing
entrypoints: `SQLExecDirect`, `SQLExecDirectW`, `SQLPrepare`, `SQLPrepareW`,
`SQLNativeSql`, and `SQLNativeSqlW`. Task `0-drop-normalized-capability`
(ADR 0017 §7 stage 2) removed the negotiated
`HelloResponse.supports_normalized_sql` capability and the raw/absent branch:
every SQL-bearing host entrypoint now normalizes before the wire, with no
capability check, and field 12 of `HelloResponse` is reserved. The protocol
stays version 1. The normalizer and ADR 0017 §2/§4 are already on `origin/main`;
this task adds no normalizer behavior and no mapping. It is spec-only: no SQL
Server capture, no `function-baselines.json`, `query-baselines.json`, or CSV
change, no `REQUIRED_SCENARIOS`, no `PENDING_REPLAY`, and no new golden JSON.

The Composition subsection above already fixes that the wiring calls one
normalizer per width — `normalize_ansi` for the ANSI exports and
`normalize_units` for the wide exports — and not a scanner followed by a
separate mapping pass. This section fixes only where and when each entrypoint
calls it.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

The Reference digest above is reused by pointer and is unchanged; it was
re-verified against that page for this task (Returns, the full SQLSTATE table,
and the argument rules are identical). It already covers the unconditional
return: `SQLNativeSql` "returns the SQL string as modified by the driver", and
neither Returns nor the SQLSTATE table nor the argument rules mentions a
negotiated capability. Nothing is duplicated here and nothing is missing: the
wiring adds no argument rule and no SQLSTATE. The page leaves the transformation
to the driver, so ADR 0017 §2 defines the normalization and §4 fixes the
returned text. `SQLExecDirect`, `SQLExecDirectW`, `SQLPrepare`, and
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
- **Unconditional.** Every SQL-bearing host entrypoint normalizes; there is no
  capability check, no raw branch, and no `supports_normalized_sql` accessor.
  All six entrypoints still require an open connection first; `08003` and the
  other existing failures are unchanged and normalization is never reached for
  them, so a host-only or unconnected environment never returns application
  text from these entrypoints.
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
- **NativeSql.** `SQLNativeSql`/`SQLNativeSqlW` always return the normalized
  text host-locally — exactly the text the host would put on the wire — and
  send nothing to the sidecar. A null
  `OutStatementText`, `TextLength2Ptr`, `BufferLength`, and the `01004`
  truncation warning are all measured on the returned (normalized) text, in
  today's units — ANSI bytes, wide `SQLWCHAR` units. Normalization can change
  the length (a `{d '...'}` escape grows by one byte; a plain `TOP n` grows by
  the appended clause), so a buffer that fit the application text can truncate
  the normalized text.
- **Pass-through.** The composed normalizer rewrites only the constructs ADR
  0017 §2/§3 names (bracketed identifiers, `TOP`, ODBC escapes, `CONVERT`); any
  other text passes through unchanged (wide: unit for unit). This is the
  replacement for the removed raw branch: unrecognized text is not a mode, it
  is simply unchanged normalization output.
- **No new SQLSTATE.** The composed normalizer is conservative and never
  rejects, so it cannot fail a call. Every existing diagnostic, including the
  truncation `01004`, keeps its trigger and message.
- **Exactly once.** Do not normalize the retained prepared text again at
  `SQLExecute`, the retained direct text at `SQLParamData`, or the NativeSql
  output a second time.

### Scenarios

One line per scenario. Normalization is unconditional, so every SQL-bearing
entrypoint test asserts normalized wire text with no capability control: there
is no `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` variable and no raw/absent wave.
All are ABI tests in `sdk/abi-tests/tests/statement.rs`; none is a
`ScenarioDefinition` and none is a capture. The wire text is observed through
`MOCK_SIDECAR_REPORT`: the existing `prepare <c> <s> <query>` line and the
single-statement `exec_direct` line, extended with the query as its trailing
field — `exec_direct <c> <s> static_cursor=<bool> row_limit=<n> <query>`. The
mock receives no dialect control. NativeSql is host-local, so its scenarios
assert the returned buffer and that the report gained no data-request line.

- `exec_direct_normalizes_before_the_wire` - `SQLExecDirect` sends the normalized `TOP` text before the wire.
- `exec_direct_w_normalizes_before_the_wire` - `SQLExecDirectW` sends the normalized bracketed-identifier text.
- `exec_direct_data_at_execution_retains_normalized_text` - the text retained across the data-at-execution split and sent on the final `SQLParamData` is normalized, not the application text.
- `prepare_normalizes_before_the_wire` - `SQLPrepare` sends the normalized `{d '...'}` text.
- `prepare_marker_count_unchanged_after_normalization` - normalization preserves `?` positions, so a prepared `UPDATE ... ? ... ?` reports the same `SQLNumParams` count.
- `prepare_w_normalizes_before_the_wire` - `SQLPrepareW` sends the normalized `{fn CONVERT}` text.
- `native_sql_returns_normalized_text` - `SQLNativeSql` always returns the normalized CP_ACP text host-locally, keeps a non-ASCII round trip, and measures `TextLength2Ptr`, `01004` truncation, and a null `OutStatementText` on the normalized text.
- `native_sql_w_returns_normalized_units` - `SQLNativeSqlW` always returns normalized units, preserves a lone surrogate end to end, and measures the unit count and `01004` truncation on the normalized units.

Deleted by `0-drop-normalized-capability`: the six capability-absent scenarios
`exec_direct_capability_absent_forwards_raw_text`,
`exec_direct_w_capability_absent_forwards_raw_text`,
`prepare_capability_absent_forwards_raw_text`,
`prepare_w_capability_absent_forwards_raw_text`,
`native_sql_capability_absent_returns_raw_text`, and
`native_sql_w_capability_absent_returns_raw_units`. Their raw branch no longer
exists, so no replacement expectation is invented.

### Expected outcomes

Every row returns `SQL_SUCCESS` except where noted, and no row changes a
SQLSTATE. `<D800>` is the single code unit `0xD800`. `<c>` and `<s>` are the
mock's connection and statement ids, which the assertions do not pin. CP_ACP
text is encoded and decoded with `flex_odbc::platform::encode_ansi` /
`decode_ansi` (the `flex_odbc` dev-dependency) on both sides, never
hand-written, so the non-ASCII assertion stays code-page portable.

| Scenario | API | Input ↦ observed text |
|---|---|---|
| `exec_direct_normalizes_before_the_wire` | SQLExecDirect | `SELECT TOP 3 a FROM t` ↦ wire query `SELECT a FROM t FETCH FIRST 3 ROWS ONLY` |
| `exec_direct_w_normalizes_before_the_wire` | SQLExecDirectW | `SELECT [col] FROM [t]` ↦ wire query `SELECT "col" FROM "t"` |
| `exec_direct_data_at_execution_retains_normalized_text` | SQLExecDirect | `SELECT [name] FROM [customers] WHERE customer_id = ?` with a data-at-execution `SQL_C_CHAR` value `1` ↦ `SQL_NEED_DATA`, `SQL_NEED_DATA`, `SQL_SUCCESS`; no `exec_direct` line before the final `SQLParamData`, then one line whose query is `SELECT "name" FROM "customers" WHERE customer_id = '1'` (the mock substitutes a text literal) |
| `prepare_normalizes_before_the_wire` | SQLPrepare | `SELECT {d '2020-01-31'} FROM t` ↦ `prepare <c> <s> SELECT DATE '2020-01-31' FROM t` |
| `prepare_marker_count_unchanged_after_normalization` | SQLPrepare | `UPDATE [t] SET [a] = ? WHERE [b] = ?` ↦ `prepare <c> <s> UPDATE "t" SET "a" = ? WHERE "b" = ?`; `SQLNumParams` reports 2 |
| `prepare_w_normalizes_before_the_wire` | SQLPrepareW | `SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` ↦ `prepare <c> <s> SELECT CAST(c AS INTEGER) FROM t` |
| `native_sql_returns_normalized_text` | SQLNativeSql | CP_ACP `SELECT [café], 'naïve €' FROM t` ↦ CP_ACP `SELECT "café", 'naïve €' FROM t`, `TextLength2Ptr` = normalized byte length, no report line |
| `native_sql_returns_normalized_text` (truncation) | SQLNativeSql | same input, `BufferLength` one byte below the normalized length ↦ `SQL_SUCCESS_WITH_INFO`/`01004`, `BufferLength - 1` bytes plus NUL written, `TextLength2Ptr` = full normalized byte length |
| `native_sql_returns_normalized_text` (null out) | SQLNativeSql | same input, null `OutStatementText`, negative `BufferLength` ↦ `SQL_SUCCESS`, `TextLength2Ptr` = full normalized byte length, nothing written |
| `native_sql_w_returns_normalized_units` | SQLNativeSqlW | units `SELECT [<D800>a] FROM t` ↦ 18 units `SELECT "<D800>a" FROM t` with `<D800>` at index 8, `TextLength2Ptr` 18 |
| `native_sql_w_returns_normalized_units` (truncation) | SQLNativeSqlW | same input, `BufferLength` 10 units ↦ `SQL_SUCCESS_WITH_INFO`/`01004`, first 9 units plus NUL written, `TextLength2Ptr` 18 |

All other assertions are the entrypoints' today's behavior, unchanged: the
`HY009` null-text and `HY090` bad-length checks run before normalization, a
disconnected connection keeps its current code, and the Prepare open-cursor
`24000` gate posts no request and no normalizer call.

### Fixture and acceptance

This task is the spec only. The fixture commit adds no test and no golden file:
no `test-data/` change, no SQL Server capture, no
`tools/sqlserver-baseline/` scenario, no `REQUIRED_SCENARIOS`, no
`PENDING_REPLAY`, and no new JSON. The coder adds the eight unconditional
scenarios as ABI tests in `sdk/abi-tests/tests/statement.rs`, deletes the six
capability-absent tests named above, and makes the one-line mock change above.
`MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` is removed, not a fixture change.

The existing ABI tests that exercise these entrypoints stay valid:
`native_sql_through_the_dll`, `native_sql_w_through_the_dll`,
`exec_direct_w_through_the_dll`, `prepare_through_the_dll`,
`prepare_w_through_the_dll`, and `data_at_execution_through_the_dll` need no
environment override because their SQL text is a host-normalizer fixed point.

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
  Each scenario's outcome: the eight unconditional rows (including the
  data-at-execution and marker-count rows) are green only after the coder lands
  unconditional wiring; the six capability-absent rows are deleted by this
  task. The fixture commit itself is green by construction because it adds no
  assertion.

### Conflicts / pending

- No capture conflict: no SQL Server capture is involved, and the reference
  explicitly leaves the transformation to the driver ("as modified by the
  driver"), so ADR 0017 is the sole normative source for what normalization
  does. No deviation is recorded in `docs/archive/deferred.md`.
- Task `0-drop-normalized-capability` (ADR 0017 §7 stage 2) removed the raw
  branch and the capability bit, so unconditional normalization is the final
  contract.
- Deliberately out of scope: `SQLExecDirectW`/`SQLPrepareW` wire text stays
  lossy for a lone surrogate because the existing UTF-8 conversion is
  unchanged; only `SQLNativeSqlW` carries units end to end.

## Harness dual dialect modes (task `0-normalized-dual-mode`; removed)

Task `0-normalized-dual-mode` added a per-wave
`--sql-dialect <raw|normalized|absent>` control to `flex-odbc-test-harness` and
proved both dialect modes end to end against a harness-owned, in-process
recording stub whose hello reply advertised the wave's capability. Task
`0-drop-normalized-capability` (ADR 0017 §7 stage 2) removes that control and the
raw/absent waves: normalization is unconditional, so there is no `SqlDialect`
enum, no `--sql-dialect` flag, no `StubFactory::dialect`, no `QueryCapture`
dialect mode, and no `run_dialect_wave`. The protocol stays version 1.

No golden case changes. The probe was the frozen golden pair
`top_and_bracket_compose` from `test-data/expected/sql-normalization.json`; it
stays in that fixture and its normalized text remains the expected wire text,
now produced unconditionally.

### Normative sources

- `docs/adr/0017-host-sql-normalization.md` §2 (the rewrite rules), §4 (the
  `SQLNativeSql` return), and §7 stage 2 (unconditional normalization).
- `test-data/expected/sql-normalization.json` `mappings.cases`
  `top_and_bracket_compose` (the probe and its normalized text).
- The "Host wiring" section above (the unconditional entrypoint behavior the
  surviving wire assertion observes).

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

### Reference digest

The engine section's digest is reused by pointer and is unchanged; it already
covers the unconditional return (Summary, Returns, the full sixteen-row
SQLSTATE table, and the argument rules are identical). No entrypoint behavior
changes: the surviving assertion drives `SQLExecDirect` and asserts only the
query text that reaches the wire. The reference leaves that text to the driver
("as modified by the driver"), so ADR 0017 §2 fixes what "normalized" text is.

### Deleted tests

All seven dual-mode tests in `test-harness/tests/grpc_conformance.rs` are
deleted; they are not replaced, because the control they exercise is gone:

- `cli_sql_dialect_waves_run_both_modes`
- `cli_sql_dialect_rejects_an_unknown_mode`
- `cli_sql_dialect_rejects_a_sidecar_wave`
- `cli_sql_dialect_rejects_a_golden_tier`
- `sql_dialect_absent_bit_forwards_raw_text`
- `sql_dialect_raw_wave_sends_raw_text`
- `sql_dialect_advertised_bit_sends_normalized_text`

The unconditional normalized wire text stays covered by the mock golden
`--replay`/`--queries` tiers and the ABI scenarios in "Host wiring", which
already assert it with no dialect control.

### Fixture and acceptance

This removal adds no SQL Server capture, no `tools/sqlserver-baseline/`
scenario, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry, and no
`test-data/expected/*.json` or CSV change. The coder removes the CLI flag,
`SqlDialect`, `QueryCapture`, `StubFactory::dialect`, `run_dialect_wave`, and the
seven tests; the surviving golden tiers are behaviorally unchanged because the
query-tier text is a host-normalizer fixed point.

**Acceptance command.**

```powershell
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
```

The test binary still runs its remaining conformance tests; the seven deleted
tests no longer exist.

### Replay plan

- `DriverApi` methods needed: none beyond the existing helpers.
- Replay test location and scenario filter: `test-harness/tests/grpc_conformance.rs`;
  no `ScenarioDefinition` and no harness replay filter is involved.
- Classification: no scenario remains from this section, so `replay` /
  `portability` do not apply (`n/a`). None enters `function-baselines.json`;
  none is captured.
- `PENDING_REPLAY` entries added or removed: none.
- Assertions: none added. The deleted tests asserted exact string equality on
  the captured `ExecDirectRequest.query`; that coverage is subsumed by the mock
  golden tiers and the ABI scenarios.

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved, the reference leaves the wire text to the driver, and ADR 0017
  §2/§7 is the sole normative source for the normalized text. Nothing is
  recorded in `docs/archive/deferred.md`.

## Mock normalized fixtures (task `0-normalized-dual-mode-fixtures`)

This section is the fixture for task `0-normalized-dual-mode-fixtures`, the
mock-and-golden rekey of ADR 0017 §7 stage 1. The queue record's current goal
supersedes the earlier dual-catalog plan. There is **one catalog**, and its
text is the exact host-normalizer output. Task `0-drop-normalized-capability`
(ADR 0017 §7 stage 2) removed the negotiated `supports_normalized_sql` field
(field 12 reserved) and the harness's dual-mode control, so the host normalizes
unconditionally; the mock has no dialect control and no capability bit, and
there is no raw catalog, no dual-mode run, and no fallback between dialects.

This task adds no capture and no driver behavior. It rekeys the mock's three
exact-text consumers — `GOLDEN_CASES`, `REPLAY_CASES`, and the DirectQuery
case fragments — to the normalized text and freezes the shared
raw/normalized pair table the drift guard reads. `direct-query-cases.json`
alone is not enough: the mock replay and the golden catalog are exact-text
fixtures too, and all three move together.

### Normative sources

- `docs/adr/0017-host-sql-normalization.md` §2 (the rewrite rules), §3 (the
  mapping table the normalized text must equal), §6 (the captured corpus
  replays through the normalizer), and §7 stage 2 (unconditional
  normalization). The mock has one normalized catalog; there is no raw/absent
  branch, no `SqlDialect`, and no capability gate.
- `docs/test-specs/phase-0/sql-normalization.md` "Mappings" and "Host wiring"
  above (the mapping golden pairs and the unconditional entrypoints).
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
catalog answers and which text the host sends. The reference leaves the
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
- The mock advertises no dialect: `HelloResponse` no longer carries
  `supports_normalized_sql` (field 12 is reserved and must not be reused), and
  there is no `MOCK_SIDECAR_SUPPORTS_NORMALIZED_SQL` control. The host
  normalizes unconditionally, so the one catalog is matched against the
  normalized text.
- There is no capability-absent or raw branch to cover: `SqlDialect` and the
  `--sql-dialect` control are removed (`grpc_conformance` loses
  `SqlDialect::{Raw,Normalized,Absent}`, `StubFactory::dialect`, `QueryCapture`,
  and `run_dialect_wave`). No stub or mock advertises the removed field.
- `scripts/test.ps1` needs no change: it sets no capability variable, runs the
  whole workspace suite with `--test-threads=1` (picking up the updated
  `sidecar_capabilities` test), and its sample golden tiers use the
  Rust/C#/Java sample sidecars, none of which carries the removed field; the
  tiers pass because the query case is a host-normalizer fixed point.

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
`mappings` ignore it. It holds 44 pairs: 9 `golden.*`, 23 `replay.*`, and 12
`direct-query.*`. Each mock fixture has exactly one pair. Four pairs carry a
`raw` that differs from `normalized`: three DirectQuery fragments (the
`{fn convert(...)}` ones) and `golden.scalar_edge_values` (`{ts ...}` →
`TIMESTAMP ...`); the rest, including the two bracket-alias catalog pairs,
store both explicitly with equal text.

One DirectQuery fragment is a region, not a standalone statement:
`direct-query.created_at_count_projection` (`select top 1000001 "created_at",
count(`). The host moves the `TOP` operand to a `FETCH FIRST 1000001 ROWS ONLY`
clause appended to the whole statement, outside this fragment, so
`normalize(raw)` would append the clause inside `count(`. Its `normalized` is
the corresponding region of the whole statement; the guard asserts the exact
`TOP`-removal relation below instead of calling `normalize` on it. Every other
pair's `normalized` is the literal `normalize_units(raw)` output.

### Audit of every exact-text SQL match

`GOLDEN_CASES` (9) and `REPLAY_CASES` (25, of which 23 are paired and 2 are
`PASSTHROUGH_CATALOG`): all 34 texts are host-normalizer fixed points and stay
byte-identical. The two aliased IRD cases leave the bracketed identifier
unchanged (ADR 0043):

- `replay.ird_alias_bmp_and_astral` — `select name as [café😀] ...` is a fixed
  point.
- `replay.ird_alias_astral_first` — `select name as [😀ab] ...` is a fixed
  point.

DirectQuery (9 cases, 12 distinct fragments): three rewrite and nine stay
identical. The rewritten ones are the two `sum({ fn convert("quantity",
sql_float) })` fragments and the `{ fn convert(count(distinct(...)),
sql_float) }` fragment. The identity ones are `sum("revenue") as "c1"`, the
rating and created-at filters, the created-at `group by`, the two `from`
fragments, the two whole-`TOP` fragments, and the `created-at-count` projection
fragment.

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
statement (the frozen capture has `[name?column]`; the scenario source now uses
`"name?column"`) also matches only `return`; its prepare still
succeeds because the mock models no metadata for it. The two bracketed IRD
executes are unchanged `REPLAY_CASES` entries.

### Tests (one line each)

All new or changed tests are `#[cfg(test)]` unit tests in
`test-harness/src/bin/mock_sidecar.rs` unless named otherwise. Each is green
once the coder lands the changes below.

- `fixture_pairs_are_unique_and_referenced` - the pair table parses; names are unique; `raw`/`normalized` are non-empty; the counts are 9 `golden.`, 23 `replay.`, 12 `direct-query.` (44 total); the catalog and fragment tests below assert every pair is referenced, so no orphan pair survives.
- `fixture_pairs_are_host_normalizer_output` - for every pair, `normalize_units(&pair.raw.encode_utf16().collect::<Vec<_>>())` equals `pair.normalized.encode_utf16().collect::<Vec<_>>()`, except `direct-query.created_at_count_projection`, for which `raw.replacen("select top 1000001 ", "select ", 1)` equals `normalized`. A failure names the pair. This is the proof that no `normalized` text was guessed.
- `mock_catalog_matches_the_pair_normalized_text` - for `GOLDEN_CASES` (prefix `golden.`) and `REPLAY_CASES` (prefix `replay.`), the pair count equals the paired case count (9 and 23; the 2 `PASSTHROUGH_CATALOG` cases have no pair); each case has exactly one pair whose `normalized` equals `case.sql` byte for byte with the matching prefix; and `normalize_units(case.sql)` equals `case.sql` (the fixture is already host output, so a stale bracket or escape fails).
- `direct_query_fragments_match_the_pair_normalized_text` - the `direct-query.` pair count is 12; each `contains` fragment equals exactly one pair's `normalized` byte for byte; the number of distinct fragments is 12 and the number of referenced pairs is 12; and `normalize_units(fragment)` equals `fragment` for every fragment (no raw construct can hide in a fragment).
- `direct_query_cases_route_normalized_text` - routes the normalized `sum(...)`/`convert(...)` text and asserts the rating-filtered → created-at-filtered → unfiltered order; a normalized `select top 501 ...` routes to `country-group` and `sum(convert(...))` routes to `join-quantity` (TOP and the unwrapped escape stay in the normalized text).
- `sidecar_capabilities` (`test-harness/tests/sidecar_capabilities.rs`) - a fresh `SidecarConfig` reports an empty `unimplemented_functions`; `set_unimplemented_functions(&["SQLColumns", "SQLGetData"])` reports those two; `set_unimplemented_functions(&[])` reports empty. The `supports_normalized_sql` accessor and control are removed, and no dialect branch remains.
- The six capability-absent ABI tests listed in "Host wiring" are deleted; no replacement expectation is added. The other mock-backed ABI statements (`SELECT 1`, `select customer_id ...`) are normalizer fixed points and stay unchanged.

### Expected outcomes

Every row is `SQL_SUCCESS` and no SQLSTATE changes; these are fixture texts, not
calls. "Same" means the normalized text is byte-identical to the raw text (the
pair table still stores both explicitly). Pair names are keys in
`fixtures.pairs`.

**Mock catalogs (`GOLDEN_CASES` / `REPLAY_CASES`, 34 cases).**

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
| `replay.ird_alias_bmp_and_astral` | `REPLAY_CASES[8]` | `select name as [café😀] from customers where 1 = 0` | Same |
| `replay.ird_alias_astral_first` | `REPLAY_CASES[9]` | `select name as [😀ab] from customers where 1 = 0` | Same |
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

The table is partial: it lists 25 of the 34 cases. The other 9 are identity
pairs: `golden.empty_result`, `golden.many_rows`, `golden.scalar_edge_values`
(`{ts ...}` → `TIMESTAMP ...`), `golden.unicode_wchar`, `golden.wide_text`,
`golden.longvarchar_20kb`, `replay.date`, `replay.time`, and
`replay.time_fraction`.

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

Task `0-drop-normalized-capability` changes none of those three files: the
normalized catalog text and the pair table are unchanged, and only the removed
capability advertisement and harness control move.

The coder then changes `test-harness/src/bin/mock_sidecar.rs` (rekey the two
catalog entries, fold DirectQuery fragments, drop the capability advertisement,
add the drift-guard tests, and update the routing test),
`test-harness/src/lib.rs` (drop `set_supports_normalized_sql`),
`test-harness/tests/sidecar_capabilities.rs`, and deletes the six
capability-absent cases in `sdk/abi-tests/tests/statement.rs` listed above.
No `sdk/src/` behavior, `proto/` field, `samples/`, or script change; no SQL
Server capture; no `function-baselines.json`, `query-baselines.json`, or CSV
change; no `REQUIRED_SCENARIOS` or `PENDING_REPLAY` change.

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
golden. The harness suite builds the mock and replays the one normalized
catalog (normalization is unconditional); the `--replay` and `--queries` tiers
are the golden normalized replay. The last two run the ABI statement tests,
which assert normalized wire text with no capability control, and require the
release DLL.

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
  fixture commit itself was red until the coder landed the rekey: the earlier
  mock still routed the old raw fragments, so
  `direct_query_cases_route_filtered_joins_before_the_unfiltered_shape` failed
  on the new normalized `contains` list. It went green in the coder's commit,
  not by weakening a fixture.

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved; the reference leaves the wire text to the driver, and ADR 0017
  §3 is the sole normative source for each normalized text. Nothing is
  recorded in `docs/archive/deferred.md`.
- The normalized texts were taken from the host normalizer itself (the mapping
  module), not guessed: the two catalog texts and the six rewritten fragments
  were checked byte for byte, and the guard recomputes them with
  `normalize_units`.
- The prior "Mock dual dialect fixtures" text was a draft under the superseded
  dual-catalog plan; the queue record's "there are no raw-mode fixtures and no
  dual-mode run" replaces it. That is a plan-currency change, not a deviation.
- Task `0-drop-normalized-capability` removes the advertisement and the
  harness's dual-mode control and raw wave (ADR 0017 §7 stage 2). The sample
  catalogs and `docs/developer/sidecar-guide.md` remain separate consumers.

## Pass-through restored (task `0-restore-passthrough`)

This section reverses task `0-host-reject-vendor-syntax` (PR #548). ADR 0017 §2
is the normative source: the normalizer rewrites only the constructs it
recognizes and forwards everything else unchanged, byte for byte. §3 is the
unchanged mapping table, and §7 records that the interim recognized-T-SQL
rejection is deleted at epic end. This is a host-local normalizer fixture, so no
Microsoft reference page is fetched: the entrypoints' Returns and SQLSTATE
digest in the engine section above applies by pointer, and the reference leaves
the text transformation to the driver ("as modified by the driver").

### End-state contract (normative)

- **No rejection.** The normalizer never returns an error for SQL text. The
  `HYC00` recognized-T-SQL rejection is deleted; `sdk/src/odbc/sql_normalize/`
  has no rejection type and no recognized-construct list.
- **No normalizer-generated SQLSTATE.** `SQLExecDirect`/`W`, `SQLPrepare`/`W`,
  and `SQLNativeSql`/`W` keep every existing handle, connection-state, pointer,
  length, cursor-state, and conversion SQLSTATE. Normalization adds no failure:
  it cannot produce `HYC00`, and a call is never rejected because the text uses
  a construct the normalizer does not rewrite.
- **Byte-for-byte pass-through.** Text the normalizer does not rewrite reaches
  the wire unchanged (ANSI: identical CP_ACP bytes; wide: identical `[u16]`
  units). Idempotence and lone-surrogate preservation are unchanged (§2).
- **Mapping unchanged.** ADR 0017 §3 is unchanged: a plain outermost integer
  `SELECT TOP n` / `TOP (n)` still becomes `FETCH FIRST n ROWS ONLY`;
  bracketed identifiers still become ANSI delimited identifiers; the ODBC
  escapes and `{fn CONVERT}` still map. `{call}`, `{escape}`, `{guid}`, and
  unrecognized text still pass through.
- **Scenario corpus.** The 25 scenarios that were `PENDING_REPLAY` for the
  interim rejection are either re-captured in ANSI (13) or dropped because the
  vendor construct was their whole subject (12). No scenario is skipped because
  of a partial T-SQL recognizer, and no data-bearing entrypoint returns `HYC00`
  for text that is not otherwise invalid.

### Pass-through classes (normative)

The following constructs were the interim rejection's recognized set. Under §2
they are ordinary unrecognized text and pass through unchanged; no unit is
inspected differently from any other ordinary-text span.

- A statement-initial `SET` with a T-SQL session directive (`SET NOCOUNT`,
  `SET XACT_ABORT`, `SET TRANSACTION ISOLATION LEVEL`, the `SHOWPLAN` and
  `STATISTICS` groups, and the other directives the interim list named) is
  ordinary text. So is a bare `SET` after `UPDATE`.
- A standalone `GO` batch-separator line is ordinary text.
- An unquoted `#name` / `##name` temp-table identifier is ordinary text.
- A `0x` binary literal is ordinary text.
- The bare `uniqueidentifier` type word is ordinary text.
- Every `TOP` clause that is not the mapped plain outermost integer
  `SELECT TOP n` / `TOP (n)` passes through: `TOP PERCENT`, `TOP WITH TIES`, a
  parameter (`TOP (@n)`) or expression (`TOP (1 + 2)`) operand, a nested
  `SELECT` TOP, `TOP` under a top-level `UNION`/`EXCEPT`/`INTERSECT`,
  `UPDATE TOP`, `DELETE TOP`, and the leading plain form that `top_rewrite`
  refuses (a trailing `;`, `OPTION`/`FOR`, or trailing line comment).
- `ISNULL(...)` and `GETDATE()` calls are ordinary function calls. Per ADR 0017
  §3 they return to pass-through, not to a rewrite (`COALESCE` and
  `CURRENT_TIMESTAMP` would change semantics).
- `{fn GETDATE()}` is not a special case: the generic scalar-function escape
  unwraps to `GETDATE()` exactly like any other `{fn name(args)}`, and the
  unwrapped call then passes through.
- `OPTION (RECOMPILE)`, unknown vendor functions, and `+` concatenation remain
  unrecognized and pass through unchanged.
- Protected regions are unchanged: string literals, `--` and nested `/* */`
  comments, and double-quoted identifiers are never inspected; a bracketed
  identifier's content is never inspected and the brackets still rewrite.

### Golden cases

`passthrough.cases` (24) and `passthrough.wide_cases` (2) in
`test-data/expected/sql-normalization.json` assert each formerly rejected
construct's normalizer output. Every case except `fn_getdate_escape_unwrapped`
comes back byte for byte; that case unwraps its escape as §3 requires.

- `set_nocount_passthrough` - lowercase statement-initial `SET NOCOUNT`.
- `comment_then_set_nocount_passthrough` - `SET NOCOUNT` after a leading `--`
  comment.
- `set_xact_abort_passthrough` - uppercase `SET XACT_ABORT`.
- `set_transaction_isolation_level_passthrough` - the multi-word directive.
- `set_statistics_io_passthrough` - the `STATISTICS` group.
- `set_showplan_xml_passthrough` - the `SHOWPLAN` group.
- `go_batch_separator_passthrough` - a `GO` line between two statements.
- `temp_table_identifier_passthrough` - `#temp`.
- `global_temp_table_identifier_passthrough` - `##temp`.
- `binary_literal_passthrough` - `0x0001ff`.
- `uniqueidentifier_type_passthrough` - the bare type after `AS`.
- `top_percent_passthrough` - `TOP PERCENT`.
- `top_with_ties_passthrough` - `TOP WITH TIES`.
- `top_parameter_operand_passthrough` - `TOP parameter`.
- `top_expression_operand_passthrough` - `TOP expression`.
- `top_nested_select_passthrough` - a nested `SELECT` TOP.
- `top_union_passthrough` - a `UNION` TOP.
- `update_top_passthrough` - `TOP` in `UPDATE`.
- `delete_top_passthrough` - `TOP` in `DELETE`.
- `top_not_plain_semicolon_passthrough` - the leading plain form with a
  trailing `;`, which `top_rewrite` refuses.
- `top_with_option_passthrough` - the leading plain form with a trailing
  `OPTION (RECOMPILE)`, which `top_rewrite` refuses.
- `isnull_call_passthrough` - `ISNULL(a, 0)`.
- `getdate_call_passthrough` - `GETDATE()`.
- `fn_getdate_escape_unwrapped` - `{fn GETDATE()}` unwraps to `GETDATE()`.

Wide cases (`<D800>` is the single code unit `0xD800`):

- `wide_set_nocount_passthrough_next_to_lone_surrogate` - `SET NOCOUNT ON
  <D800>` comes back unit for unit and does not crash on the surrogate.
- `wide_top_percent_passthrough_next_to_lone_surrogate` - `SELECT TOP 5 PERCENT
  <D800>` comes back unit for unit.

### Expected outcomes

Groups are the JSON keys; `↦` separates input and expected. `<D800>` denotes the
single code unit `0xD800` in `wide_cases`, never a character in a JSON string.

| Group | Case | Input ↦ Expected |
|---|---|---|
| passthrough.cases | `set_nocount_passthrough` | `set nocount on` ↦ same |
| passthrough.cases | `comment_then_set_nocount_passthrough` | `-- session setup\nset nocount on` ↦ same |
| passthrough.cases | `set_xact_abort_passthrough` | `SET XACT_ABORT ON` ↦ same |
| passthrough.cases | `set_transaction_isolation_level_passthrough` | `SET TRANSACTION ISOLATION LEVEL SERIALIZABLE` ↦ same |
| passthrough.cases | `set_statistics_io_passthrough` | `SET STATISTICS IO ON` ↦ same |
| passthrough.cases | `set_showplan_xml_passthrough` | `SET SHOWPLAN_XML ON` ↦ same |
| passthrough.cases | `go_batch_separator_passthrough` | `SELECT 1\nGO\nSELECT 2` ↦ same |
| passthrough.cases | `temp_table_identifier_passthrough` | `SELECT name FROM #temp` ↦ same |
| passthrough.cases | `global_temp_table_identifier_passthrough` | `SELECT name FROM ##temp` ↦ same |
| passthrough.cases | `binary_literal_passthrough` | `SELECT 0x0001ff` ↦ same |
| passthrough.cases | `uniqueidentifier_type_passthrough` | `SELECT CAST('6f9619ff-8b86-d011-b42d-00c04fc964ff' AS uniqueidentifier)` ↦ same |
| passthrough.cases | `top_percent_passthrough` | `SELECT TOP (5) PERCENT a FROM t` ↦ same |
| passthrough.cases | `top_with_ties_passthrough` | `SELECT TOP (5) WITH TIES a FROM t ORDER BY a` ↦ same |
| passthrough.cases | `top_parameter_operand_passthrough` | `SELECT TOP (@n) a FROM t` ↦ same |
| passthrough.cases | `top_expression_operand_passthrough` | `SELECT TOP (1 + 2) a FROM t` ↦ same |
| passthrough.cases | `top_nested_select_passthrough` | `SELECT a FROM (SELECT TOP 3 b FROM t) x` ↦ same |
| passthrough.cases | `top_union_passthrough` | `SELECT TOP 3 a FROM t UNION SELECT a FROM u` ↦ same |
| passthrough.cases | `update_top_passthrough` | `UPDATE TOP (3) t SET a = 1` ↦ same |
| passthrough.cases | `delete_top_passthrough` | `DELETE TOP (3) FROM t` ↦ same |
| passthrough.cases | `top_not_plain_semicolon_passthrough` | `SELECT TOP 3 a FROM t;` ↦ same |
| passthrough.cases | `top_with_option_passthrough` | `SELECT TOP 3 a FROM t OPTION (RECOMPILE)` ↦ same |
| passthrough.cases | `isnull_call_passthrough` | `SELECT ISNULL(a, 0) FROM t` ↦ same |
| passthrough.cases | `getdate_call_passthrough` | `SELECT GETDATE()` ↦ same |
| passthrough.cases | `fn_getdate_escape_unwrapped` | `SELECT {fn GETDATE()}` ↦ `SELECT GETDATE()` |
| passthrough.wide_cases | `wide_set_nocount_passthrough_next_to_lone_surrogate` | `SET NOCOUNT ON <D800>` ↦ same units |
| passthrough.wide_cases | `wide_top_percent_passthrough_next_to_lone_surrogate` | `SELECT TOP 5 PERCENT <D800>` ↦ same units |

### Coder tests

- Unit test (normalizer, host-local): for each `passthrough.cases` entry, encode
  `input` to `CP_ACP`, call the composed ANSI normalizer, decode the result, and
  assert it equals `expected`; assert the call returns text rather than a
  rejection or error. For `passthrough.wide_cases`, pass `input_units` to the
  `[u16]` normalizer and assert `expected_units`; the lone surrogate must
  survive. This is the required "normalizer leaves the text unchanged" proof for
  every pass-through class.
- Mock wire test: drive each class through `SQLExecDirect` (and at least one
  wide form) against the mock and assert the `MOCK_SIDECAR_REPORT` `exec_direct`
  line's query is the exact input (or the `{fn GETDATE()}` mapping output). This
  is the required "query reaches the sidecar byte for byte" proof.
- No-normalizer-`HYC00`: assert the six SQL-bearing entrypoints return their
  ordinary result and post no rejection diagnostic for these texts.

The host unit test that reads the golden file today
(`sdk/src/odbc/sql_normalize/mappings.rs`) reads `rejections`; it must read
`passthrough` instead, and the rejection API and its recognized-construct list
are deleted rather than extended. The two tests to replace are
`rejection_cases_reject_with_the_exact_construct_and_message` and
`wide_rejection_cases_reject_without_a_string_round_trip`; at the fixture
commit both fail with `rejections.cases`/`rejections.wide_cases is an array`.

The 12 dropped scenarios below used a vendor construct as their whole point
(bounded BINARY/GUID source values, `SET NOCOUNT` affected-row counts, and `#`
temp INSERT/DELETE row counts). The vendor text is covered by the pass-through
unit and wire tests above; the C-target conversion behavior stays covered by
the existing host conversion unit tests, and neither is captured.

### Scenario and capture changes

Dropped from `tools/sqlserver-baseline/Scenarios/` and `REQUIRED_SCENARIOS`
(12 vendor-construct scenarios):

- `row_count_after_non_query`, `row_count_after_update_nocount`,
  `row_count_after_execute_update_nocount`, `row_count_after_insert`,
  `row_count_after_delete`, `row_count_after_zero_row_delete`;
- `get_data_binary_target`, `get_data_binary_to_character`,
  `get_data_guid_target`, `bind_col_binary_target`, `bind_col_binary_to_char`,
  `bind_col_guid_target`.

`get_data_default_guid_deviation` is also dropped: it used
`uniqueidentifier`, and with the scenario gone its pending capture-deviation
entry is gone too.

Re-captured in ANSI (kept):

- The shared `NonQuerySql` is now
  `update customers set name = name where customer_id <= 2`, a value-preserving
  searched UPDATE, replacing `set nocount on`, for
  `num_result_cols_after_non_query`, `describe_col_after_non_query`,
  `col_attribute_count_after_non_query`, `col_attribute_after_non_query`,
  `fetch_scroll_executed_no_result`, `fetch_executed_no_result`,
  `get_data_executed_no_result`, and `execute_after_exec_direct_non_query`.
- `execute_non_query_twice`, `row_count_after_execute_non_query`, and
  `num_result_cols_after_prepare_non_query` prepare an empty statement.
- `row_count_after_zero_row_update` uses the ANSI zero-row UPDATE
  `update customers set name = name where 1 = 0`.
- `get_data_default_targets` keeps its SQL_C_DEFAULT coverage and drops only the
  BINARY source step.
- `SelectBinary`/`SelectGuid` and the `#row_count_temp` constants are removed.

The mock already models the two searched UPDATEs and an empty statement, so
these substitutes replay without a mock change.

### Replay plan

Every substituted or kept scenario is `replay == "flex"`, `portability ==
"portable"`. None of the 13 surviving scenarios needs host pass-through any
more: its text is ANSI and the mock models it, so the golden run replays it
green. Outcomes:

- ANSI non-query substitutes (8): `num_result_cols_after_non_query`,
  `describe_col_after_non_query`, `col_attribute_count_after_non_query`,
  `col_attribute_after_non_query`, `fetch_scroll_executed_no_result`,
  `fetch_executed_no_result`, `get_data_executed_no_result`,
  `execute_after_exec_direct_non_query` - green against the mock.
- Empty prepared statement (3): `execute_non_query_twice`,
  `row_count_after_execute_non_query`,
  `num_result_cols_after_prepare_non_query` - green against the mock.
- Zero-row ANSI UPDATE (1): `row_count_after_zero_row_update` - green.
- Reduced default-target scenario (1): `get_data_default_targets` - green.
- Dropped (13, including `get_data_default_guid_deviation`): no replay; the
  scenarios and their tests are removed.
- `PENDING_REPLAY` removes exactly these 26 entries (the 25 interim-rejection
  entries plus `get_data_default_guid_deviation`); every unrelated entry stays.
  The 13 surviving names - `num_result_cols_after_non_query`,
  `describe_col_after_non_query`, `col_attribute_count_after_non_query`,
  `col_attribute_after_non_query`, `fetch_scroll_executed_no_result`,
  `fetch_executed_no_result`, `get_data_executed_no_result`,
  `num_result_cols_after_prepare_non_query`,
  `execute_after_exec_direct_non_query`, `execute_non_query_twice`,
  `row_count_after_execute_non_query`, `get_data_default_targets`,
  `row_count_after_zero_row_update` - are added to
  `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs`, so the pinned set matches the
  regenerated baseline (that test passed after the fixture edit). They replay
  green against the mock; the harness lib suite passed with this fixture.

### Fixture and acceptance

- Golden file: `passthrough` replaces the former `rejections` top-level key.
  `engine`, `mappings`, and `fixtures` are unchanged. Shape:

  ```json
  { "version": 1,
    "engine":      { "cases": [...], "ansi_cases": [...], "wide_cases": [...] },
    "mappings":    { "cases": [...], "ansi_cases": [...], "wide_cases": [...] },
    "passthrough": {
      "cases":       [ { "name": "...", "input": "...", "expected": "..." } ],
      "wide_cases":  [ { "name": "...", "input_units": [0,0], "expected_units": [0,0] } ]
    },
    "fixtures":    { "pairs": [...] } }
  ```

  Counts: `engine` 17/3/3 unchanged; `mappings` 98/8/4 (was 73/7/2 before
  task `0-sql-normalize-count-big` added 25/1/2; the eight non-plain `TOP`
  cases stay out of `mappings`); `passthrough` 24/2; `fixtures.pairs`
  unchanged.
- Capture: the captured-with driver is the legacy `SQLSRV32.DLL` the checked-in
  baseline records, so the run pins it and regenerates 939 scenarios (down from
  952); only the dropped scenarios disappear and the substituted ones change.
  The baseline is never hand-edited. (The default auto-detected ODBC Driver 18
  crashes the process in `copy_desc_source_ipd_before_prepare`, which the legacy
  driver captures.)

  ```powershell
  dotnet run --project tools\sqlserver-baseline -c Release -- functions --driver "SQL Server" --isolate copy_desc_stale_source --isolate copy_desc_stale_target
  ```

- Acceptance after the coder lands: `cargo test -q -p flex-odbc --lib
  sql_normalize -- --test-threads=1`, `cargo test -q -p flex-odbc-test-harness
  -- --test-threads=1`, and the mock wire test. At the fixture commit the host
  normalizer unit test is red because it still reads the removed `rejections`
  key; the scenario replay is green because no captured text needs pass-through
  any more. That is the intended test-first order.

### Conflicts / pending

- No capture conflict: no captured SQL Server behavior contradicts the
  reference. The reference leaves the text transformation to the driver ("as
  modified by the driver"), so ADR 0017 §2/§3/§7 is the sole normative source
  and nothing is recorded in `docs/archive/deferred.md`.
- `put_data_insert_multi_chunk_verified` still uses a `#` temp table, but it is
  `capture-only`/`server`, is not one of the 25 replayed scenarios, and is
  untouched by this task.

## COUNT_BIG mapping (task `0-sql-normalize-count-big`)

This section is the fixture for task `0-sql-normalize-count-big`: the mapping
that rewrites the SQL Server-only aggregate `COUNT_BIG(<arg>)` to the ANSI
`CAST(COUNT(<arg>) AS BIGINT)`. It is host-local and hand-authored, like the
mapping section above: no SQL Server capture, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS`, no `PENDING_REPLAY`, no baseline-tool run, and no
`tools/sqlserver-baseline/` change. The rewrite rules below are settled by the
architect; ADR 0017 §3 is their normative home.

### Reference

- https://learn.microsoft.com/en-us/sql/t-sql/functions/count-big-transact-sql?view=sql-server-ver17

`COUNT_BIG` is a Transact-SQL spelling; the mapping to ANSI is driver-defined.
The consuming entrypoints are the engine's `native_sql`, `exec_direct`, and
`prepare`, so the SQLNativeSql Returns/SQLSTATE digest in the engine section
above is reused **by pointer** and is unchanged. This task adds no ODBC
entrypoint behavior, no argument rule, and no SQLSTATE: the reference says
`SQLNativeSql` returns the SQL string "as modified by the driver", and a
conservative mapping cannot fail a call.

### Reference digest

Verbatim from the page above (page `updated_at` 2026-11-02). Do not paraphrase.

**Summary.** This function returns the number of items found in a group.
`COUNT_BIG` operates like the COUNT function. These functions differ only in
the data types of their return values. `COUNT_BIG` always returns a **bigint**
data type value. `COUNT` always returns an **int** data type value.

#### Syntax

Aggregation function syntax:

```syntaxsql
COUNT_BIG ( { [ [ ALL | DISTINCT ] expression ] | * } )
```

Analytic function syntax:

```syntaxsql
COUNT_BIG ( { [ ALL ] expression | * } ) OVER ( [ <partition_by_clause> ] )
```

#### Arguments

- **ALL** - Applies the aggregate function to all values. `ALL` serves as the default.
- **DISTINCT** - Specifies that `COUNT_BIG` returns the number of unique non-null values.
- **expression** - An expression of any type. `COUNT_BIG` doesn't support aggregate functions or subqueries in an expression.
- **\*** - Specifies that `COUNT_BIG` should count all rows to determine the total table row count to return. `COUNT_BIG(*)` takes no parameters and doesn't support the use of `DISTINCT`. `COUNT_BIG(*)` doesn't require an expression parameter because by definition, it doesn't use information about any particular column. `COUNT_BIG(*)` returns the number of rows in a specified table, and it preserves duplicate rows. It counts each row separately, including rows that contain null values.
- **OVER ( [ *partition_by_clause* ] [ *order_by_clause* ] )** - The *partition_by_clause* divides the result set produced by the `FROM` clause into partitions to which the `COUNT_BIG` function is applied. If you don't specify the *partition_by_clause*, the function treats all rows of the query result set as a single group. The *order_by_clause* determines the logical order of the operation.

#### Return types

**bigint**

#### Remarks

`COUNT_BIG(*)` returns the number of items in a group. This count includes
`NULL` values and duplicates.

`COUNT_BIG(ALL <expression>)` evaluates *expression* for each row in a group,
and returns the number of non-null values.

`COUNT_BIG(DISTINCT <expression>)` evaluates *expression* for each row in a
group, and returns the number of unique, non-null values.

`COUNT_BIG` is a *deterministic* function when used *without* the `OVER` and
`ORDER BY` clauses. `COUNT_BIG` is *nondeterministic* when used *with* the
`OVER` and `ORDER BY` clauses.

### Normative rewrite rules

1. **Recognition.** Rewrite an unqualified `COUNT_BIG` (matched
   case-insensitively, with optional whitespace before `(`, and only when a
   word boundary precedes the name), only when a matching `)` closes the
   argument and the following token is not `OVER`. The qualification check
   (whether a `.` precedes the name) and the following-token check both skip
   whitespace **and comments** (both `--` line comments and `/* */` block
   comments), and only those two checks do: a comment between the name and `(`
   is not optional whitespace. So `dbo. /* c */ COUNT_BIG(*)`,
   `COUNT_BIG(*) /* c */ OVER (...)`, and `COUNT_BIG(x) -- c\nOVER (...)` pass
   through, while `COUNT_BIG /* c */ (*)` passes through too (no rewrite). A
   comment after the argument that is not `OVER` does not block the rewrite:
   `COUNT_BIG(x) /* c */ + 1` still rewrites.
2. **Output.** Emit exactly `CAST(COUNT(<inner>) AS BIGINT)`. `<inner>` is the
   argument text with surrounding whitespace trimmed and then normalized
   recursively, so nested mappings and bracket rewrites compose.
3. **Inner text.** `COUNT_BIG(*)`, `COUNT_BIG(DISTINCT x)`,
   `COUNT_BIG(ALL x)`, and a plain expression keep their inner text;
   `DISTINCT` and `ALL` are not changed.
4. **Pass-through.** Rewrite nothing for a schema-qualified name (a `.` before
   the name, with whitespace or a comment allowed before the name), a matching
   `)` followed by `OVER (...)`, an empty argument list
   `COUNT_BIG()`, an unterminated `COUNT_BIG(`, or a longer word such as
   `my_count_big(` or `count_bigger(`.
5. **Protected regions.** A `COUNT_BIG(...)` inside a string literal, a `--`
   or `/* */` comment, or a double-quoted identifier passes through unchanged;
   inside a bracketed identifier the content is untouched and only the
   brackets rewrite to `"..."`.
6. **Idempotence and markers.** The output `CAST(COUNT(...) AS BIGINT)`
   normalizes to itself. `?` markers inside the argument stay in place.
7. **Width.** Match on `u16` units on the wide path; a lone surrogate never
   blocks the rewrite and survives it.

### Scenarios

One line per golden case under `mappings`. Behavior is ADR 0017 §3 and §2
(conservative, literal-safe, idempotent); no capture exists.

Rewrites:

- `count_big_star_rewritten` - `COUNT_BIG(*)` becomes `CAST(COUNT(*) AS BIGINT)`.
- `count_big_direct_query_rewritten` - the DirectQuery evidence text rewrites the lowercase aggregate between double-quoted identifiers.
- `count_big_distinct_rewritten` - `COUNT_BIG(DISTINCT x)` keeps `DISTINCT`.
- `count_big_all_rewritten` - `COUNT_BIG(ALL x)` keeps `ALL`.
- `count_big_nested_expression_rewritten` - a nested-paren `COALESCE(a, b)` argument is kept whole.
- `count_big_nested_mapping_composes` - an inner `{fn CONVERT(...)}` maps before the outer `COUNT_BIG` rewrite.
- `count_big_lowercase_whitespace_rewritten` - lowercase `count_big ( * )` matches with optional whitespace and trims the argument.
- `count_big_marker_rewritten` - a `?` argument marker stays in place.
- `count_big_bracket_compose` - the aggregate rewrite and the bracket rewrite happen in one pass.
- `count_big_comment_after_argument_rewritten` - a `/* */` comment after the argument is not `OVER`, so the call still rewrites and the comment stays in place.

Pass-throughs:

- `qualified_count_big_unchanged` - `dbo.COUNT_BIG(*)` is schema-qualified and is not rewritten.
- `count_big_over_unchanged` - the analytic `COUNT_BIG(*) OVER (...)` form is not rewritten.
- `count_big_inside_string_literal_unchanged` - `COUNT_BIG(*)` inside `'...'` is literal content.
- `count_big_inside_line_comment_unchanged` - a `--` comment through `\n` is untouched.
- `count_big_inside_block_comment_unchanged` - a `/* */` comment is untouched.
- `count_big_inside_quoted_identifier_unchanged` - a `"..."` identifier is untouched.
- `count_big_inside_bracket_identifier_rewritten_as_identifier` - the content is kept and only the brackets rewrite to `"..."`.
- `my_count_big_unchanged` - a `_`-prefixed longer word is not the aggregate.
- `count_bigger_unchanged` - a longer word is not the aggregate.
- `count_big_empty_argument_unchanged` - `COUNT_BIG()` has no argument and passes through.
- `count_big_unterminated_unchanged` - a missing `)` passes the rest through.
- `count_big_block_comment_before_over_unchanged` - a `/* */` comment between `)` and `OVER` is insignificant, so the analytic form passes through.
- `count_big_line_comment_before_over_unchanged` - a `--` line comment before `OVER` is insignificant, so the analytic form passes through.
- `count_big_comment_around_qualifying_dot_unchanged` - a `/* */` comment between the qualifying `.` and the name is insignificant, so the schema-qualified call passes through.
- `count_big_comment_before_open_paren_unchanged` - a comment between the name and `(` is not optional whitespace, so the call passes through.

Idempotence (`mappings.ansi_cases`):

- `count_big_rewrite_output_is_idempotent` - `CAST(COUNT(...) AS BIGINT)` normalizes to itself.

Wide `[u16]` cases (lone `0xD800`):

- `wide_count_big_rewrite_next_to_lone_surrogate` - a `COUNT_BIG(*)` rewrite next to a lone surrogate; the surrogate survives.
- `wide_count_big_lone_surrogate_argument` - a lone surrogate inside the argument survives the rewrite.

### Expected outcomes

Grouped by the JSON keys. `↦` separates input and expected. Newlines in inputs
are shown as `\n`, and `<D800>` denotes the single code unit `0xD800` (decimal
55296) in `wide_cases`, never a character in a JSON string.

| Group | Case | Input ↦ Expected |
|---|---|---|
| cases | `count_big_star_rewritten` | `SELECT COUNT_BIG(*) FROM t` ↦ `SELECT CAST(COUNT(*) AS BIGINT) FROM t` |
| cases | `count_big_direct_query_rewritten` | `select count_big(*) from "flex_odbc_test"."dbo"."orders"` ↦ `select CAST(COUNT(*) AS BIGINT) from "flex_odbc_test"."dbo"."orders"` |
| cases | `count_big_distinct_rewritten` | `SELECT COUNT_BIG(DISTINCT x) FROM t` ↦ `SELECT CAST(COUNT(DISTINCT x) AS BIGINT) FROM t` |
| cases | `count_big_all_rewritten` | `SELECT COUNT_BIG(ALL x) FROM t` ↦ `SELECT CAST(COUNT(ALL x) AS BIGINT) FROM t` |
| cases | `count_big_nested_expression_rewritten` | `SELECT COUNT_BIG(COALESCE(a, b)) FROM t` ↦ `SELECT CAST(COUNT(COALESCE(a, b)) AS BIGINT) FROM t` |
| cases | `count_big_nested_mapping_composes` | `SELECT COUNT_BIG({fn CONVERT(x, SQL_INTEGER)}) FROM t` ↦ `SELECT CAST(COUNT(CAST(x AS INTEGER)) AS BIGINT) FROM t` |
| cases | `count_big_lowercase_whitespace_rewritten` | `select count_big ( * ) from t` ↦ `select CAST(COUNT(*) AS BIGINT) from t` |
| cases | `count_big_marker_rewritten` | `SELECT COUNT_BIG(?) FROM t` ↦ `SELECT CAST(COUNT(?) AS BIGINT) FROM t` |
| cases | `count_big_bracket_compose` | `SELECT COUNT_BIG(*) FROM [t]` ↦ `SELECT CAST(COUNT(*) AS BIGINT) FROM "t"` |
| cases | `count_big_comment_after_argument_rewritten` | `SELECT COUNT_BIG(x) /* c */ + 1 FROM t` ↦ `SELECT CAST(COUNT(x) AS BIGINT) /* c */ + 1 FROM t` |
| cases | `qualified_count_big_unchanged` | `SELECT dbo.COUNT_BIG(*) FROM t` ↦ same |
| cases | `count_big_over_unchanged` | `SELECT COUNT_BIG(*) OVER (PARTITION BY a) FROM t` ↦ same |
| cases | `count_big_inside_string_literal_unchanged` | `SELECT 'COUNT_BIG(*)' FROM t` ↦ same |
| cases | `count_big_inside_line_comment_unchanged` | `SELECT 1 -- COUNT_BIG(*)\nFROM t` ↦ same |
| cases | `count_big_inside_block_comment_unchanged` | `SELECT 1 /* COUNT_BIG(*) */ FROM t` ↦ same |
| cases | `count_big_inside_quoted_identifier_unchanged` | `SELECT "COUNT_BIG(*)" FROM t` ↦ same |
| cases | `count_big_inside_bracket_identifier_rewritten_as_identifier` | `SELECT [COUNT_BIG(*)] FROM [t]` ↦ `SELECT "COUNT_BIG(*)" FROM "t"` |
| cases | `my_count_big_unchanged` | `SELECT my_count_big(a) FROM t` ↦ same |
| cases | `count_bigger_unchanged` | `SELECT count_bigger(a) FROM t` ↦ same |
| cases | `count_big_empty_argument_unchanged` | `SELECT COUNT_BIG() FROM t` ↦ same |
| cases | `count_big_unterminated_unchanged` | `SELECT COUNT_BIG(* FROM t` ↦ same |
| cases | `count_big_block_comment_before_over_unchanged` | `SELECT COUNT_BIG(x) /* c */ OVER (PARTITION BY a) FROM t` ↦ same |
| cases | `count_big_line_comment_before_over_unchanged` | `SELECT COUNT_BIG(x) -- c\nOVER (PARTITION BY a) FROM t` ↦ same |
| cases | `count_big_comment_around_qualifying_dot_unchanged` | `SELECT dbo. /* c */ COUNT_BIG(*) FROM t` ↦ same |
| cases | `count_big_comment_before_open_paren_unchanged` | `SELECT COUNT_BIG /* c */ (*) FROM t` ↦ same |
| ansi_cases | `count_big_rewrite_output_is_idempotent` | `SELECT CAST(COUNT(*) AS BIGINT) FROM t` ↦ same |
| wide_cases | `wide_count_big_rewrite_next_to_lone_surrogate` | `SELECT COUNT_BIG(*), <D800> FROM t` ↦ `SELECT CAST(COUNT(*) AS BIGINT), <D800> FROM t` |
| wide_cases | `wide_count_big_lone_surrogate_argument` | `SELECT COUNT_BIG(<D800>) FROM t` ↦ `SELECT CAST(COUNT(<D800>) AS BIGINT) FROM t` |

### Fixture and acceptance

The cases live under the existing `mappings` key of the hand-authored
`test-data/expected/sql-normalization.json`; `engine`, `passthrough`, and
`fixtures` are unchanged. Shape, identical to the mapping section above:

```json
"mappings": {
  "cases":       [ { "name": "...", "input": "...", "expected": "..." } ],
  "ansi_cases":  [ { "name": "...", "input": "...", "expected": "..." } ],
  "wide_cases":  [ { "name": "...", "input_units": [0,0], "expected_units": [0,0] } ]
}
```

Updated group counts: `mappings` is **98/8/4** (was 73/7/2; this task adds
25 `cases`, 1 `ansi_cases`, and 2 `wide_cases`); `engine` stays 17/3/3,
`passthrough` stays 24/2, and `fixtures.pairs` stays 37.

**Test semantics the coder implements.** No new host test plumbing is needed:
the existing `sdk/src/odbc/sql_normalize/mappings.rs` tests already read these
groups — `ansi_cases_normalize_as_expected` (cases and ansi_cases),
`expected_values_are_idempotent` (both), and `wide_cases_normalize_as_expected`
(unit arrays).

**Mock wire test.** One new `#[test]` in
`test-harness/tests/sql_normalization_passthrough.rs` drives `SQLExecDirect`
against the mock and asserts, with `last_exec_direct_query`:

- input `select count_big(*) from "flex_odbc_test"."dbo"."orders"` reaches the
  mock as
  `select CAST(COUNT(*) AS BIGINT) from "flex_odbc_test"."dbo"."orders"`;
- the pass-through input `select count_big(*) over (partition by a) from t`
  reaches the mock byte-identical;
- neither call posts a diagnostic (`SQLGetDiagRec` reports `SQL_NO_DATA`).

The T-SQL spellings above are normalizer *inputs* only, like the `TOP` mapping
cases; the wire text the ANSI-only mock sees is the ANSI output
(`CAST(COUNT(...) AS BIGINT)`), so no SQL Server dialect reaches the mock.

**Replay plan.** None of these cases is a `ScenarioDefinition`: they are a
host-local unit fixture plus a mock-wire test, so `replay`/`portability`
classification does not apply (`n/a`). None enters `function-baselines.json`,
none is captured, and no `PENDING_REPLAY` entry or `REQUIRED_SCENARIOS` row is
added or removed. Each scenario's outcome: against the landed implementation
(`3e174996`) this revision is red on exactly three `cases` —
`count_big_block_comment_before_over_unchanged`,
`count_big_line_comment_before_over_unchanged`, and
`count_big_comment_around_qualifying_dot_unchanged` — because rule 1's
qualification and `OVER` checks still skip only whitespace. The other 22
`cases` (including `count_big_comment_after_argument_rewritten` and
`count_big_comment_before_open_paren_unchanged`), the `ansi_cases` idempotence
case, the 2 wide cases, and both wire-test assertions are green. The temporary
red is the intended test-first order and no case is weakened.

**Acceptance commands** (PowerShell, from the repository root):

```powershell
cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test sql_normalization_passthrough -- --test-threads=1
```

The harness test target builds the mock from `CARGO_BIN_EXE_...`; the first
command is the host golden and is red only on the three comment pass-through
cases above until the coder's commit.

### Conflicts / pending

- No capture conflict and no reference ambiguity: `COUNT_BIG` has no ODBC
  reference spelling. The page above defines the aggregate, its arguments, and
  its `bigint` result; `SQLNativeSql` leaves the transformation to the driver
  ("as modified by the driver"), so ADR 0017 §3 and the normative rules above
  are the sole source for the ANSI form. Nothing is recorded in
  `docs/archive/deferred.md`.
- The analytic `COUNT_BIG(...) OVER (...)` form stays unchanged: wrapping the
  aggregate in `CAST(... AS BIGINT)` would move `OVER` off the aggregate.
  Rule 4 is the contract; the reference's separate analytic syntax is why the
  rewrite is aggregate-only.
- Deliberately out of scope and passed through by rule 1's required `(`: a
  bare `COUNT_BIG` identifier with no argument list. It has no golden case; it
  is ordinary unrecognized text and the byte-for-byte pass-through contract of
  ADR 0017 §2 covers it.
