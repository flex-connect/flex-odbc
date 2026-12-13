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
