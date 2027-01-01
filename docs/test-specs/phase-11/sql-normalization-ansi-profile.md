# SQL normalization ANSI/ODBC profile (Phase 11)

> **Superseded for bracket handling by ADR 0043:** `ScanRules` and the
> bracket-identifier scanner are removed; `[` is ordinary text for every
> profile. The `ScanRules`/`bracket_identifiers` design below records the
> original ADR 0022 stage-1 seam.

Task: `sql-normalization-ansi-profile` (ADR 0022 decision 2, decision 7).
Branch: `feat/sql-normalization-ansi-profile`.

Scope: the ANSI/ODBC input dialect profile (`SqlDialect::Ansi`) registers the
shared ODBC escape rewrite that stage 1 deferred, maps ODBC scalar function
names to ANSI equivalents where the Microsoft ODBC reference defines one, and
leaves T-SQL constructs literal. This is a host-local dialect-profile task, not
an ODBC entrypoint: no SQL Server capture, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` or `PENDING_REPLAY` change, and no function/query baseline
change. Do not edit `test-data/expected/function-baselines.json`,
`query-baselines.json`, or any `test-data/expected/*.csv`.

The golden fixture is the hand-authored `test-data/expected/sql-normalization.json`
file. This task appends a new top-level `"ansi"` section and does not modify
any existing byte of `version`, `engine`, `mappings`, `passthrough`, or
`fixtures`. The default `tsql` profile output stays byte-identical.

## Reference

Fetched once for this task (Microsoft ODBC 3.5 Programmer's Reference,
`?view=sql-server-ver17`):

- Appendix E, Scalar Functions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-e-scalar-functions
- String Functions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/string-functions
- Numeric Functions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/numeric-functions
- Time, Date, and Interval Functions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/time-date-and-interval-functions
- System Functions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/system-functions
- Explicit Data Type Conversion Function:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/explicit-data-type-conversion-function
- SQL-92 CAST Function:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-92-cast-function
- ODBC Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-escape-sequences
- Date, Time, and Timestamp Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/date-time-and-timestamp-escape-sequences
- Scalar Function Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scalar-function-escape-sequences
- Outer Join Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/outer-join-escape-sequences
- Procedure Call Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/procedure-call-escape-sequences
- LIKE Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/like-escape-sequences
- GUID Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/guid-escape-sequences
- Interval Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/interval-escape-sequences
- SQLNativeSql:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function

Note: the umbrella URL
`.../appendixes/odbc-scalar-functions?view=sql-server-ver17` returns HTTP 404;
the Appendix E page and its subpages above are the reference.

## Reference digest

Verbatim (tables condensed only where noted; wording is the Microsoft text).

### SQLNativeSql

Summary: "SQLNativeSql returns the SQL string as modified by the driver.
SQLNativeSql does not execute the SQL statement."

Syntax:

```c
SQLRETURN SQLNativeSql(
     SQLHDBC        ConnectionHandle,
     SQLCHAR        *InStatementText,
     SQLINTEGER     TextLength1,
     SQLCHAR        *OutStatementText,
     SQLINTEGER     BufferLength,
     SQLINTEGER     *TextLength2Ptr);
```

Arguments:

- `ConnectionHandle` [Input]: Connection handle.
- `InStatementText` [Input]: Pointer to a character string containing the SQL
  text. `TextLength1` is the length in characters of `*InStatementText`.
- `TextLength1` [Input]: Length in characters of `*InStatementText`.
- `OutStatementText` [Output]: Pointer to a buffer in which to return the
  translated SQL string.
- `BufferLength` [Input]: Length in characters of `*OutStatementText`.
- `TextLength2Ptr` [Output]: Pointer to a buffer in which to return the total
  number of characters (excluding the null-termination character) available to
  return in `*OutStatementText`. If the number of characters available to
  return is greater than `BufferLength`, the translated SQL string in
  `*OutStatementText` is truncated to `BufferLength` minus the length of the
  null-termination character. The total length is still returned in
  `*TextLength2Ptr`.

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
`SQL_INVALID_HANDLE`.

Diagnostics (SQLSTATE table):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The total number of characters available to return was greater than `BufferLength`, so the translated SQL string was truncated. `SQL_SUCCESS_WITH_INFO` is returned. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22018 | Invalid character value for cast specification | `InStatementText` contained a character string that was invalid. |
| 24000 | Invalid cursor state | A cursor was open on the connection and the SQL text refers to the open cursor. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the `ConnectionHandle`. The function was called and, before it completed, `SQLCancel` or `SQLCancelHandle` was called on the `ConnectionHandle`. The function then returned `SQL_ERROR` with SQLSTATE `HY008`. |
| HY009 | Invalid use of null pointer | `InStatementText` was a null pointer. |
| HY010 | Function sequence error | An asynchronously executing function was called for the `ConnectionHandle` and the function was still executing when `SQLNativeSql` was called. |
| HY013 | Memory management error | The driver could not process the function call because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | `TextLength1` was less than 0, but not equal to `SQL_NTS`. `BufferLength` was less than 0. |
| HY117 | Unknown transaction state | The connection is suspended due to an unknown transaction state. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |
| IM001 | Driver does not support this function | The driver does not support this function. |
| IM017 | Polling is disabled | Polling is disabled whenever notification is used. |
| IM018 | `SQL_DIAG_CANCEL_CURRENT` | If the previous call on this handle failed and `SQL_SUCCESS_WITH_INFO` was not returned, `SQLCancelHandle` can be called on the handle to cancel the current operation. |

Comments:

- "SQLNativeSql returns the SQL string as modified by the driver. SQLNativeSql
  does not execute the SQL statement."
- The driver is not required to translate the SQL text; it may return the
  input unchanged.
- `OutStatementText` is a null-terminated string; the returned length in
  `*TextLength2Ptr` excludes the null terminator.
- The wide entry point is `SQLNativeSqlW` with `SQLWCHAR` text and character
  lengths; the same return and SQLSTATE rules apply.
- The scalar function escape examples in the reference show:
  `SELECT {fn CONVERT(empid, SQL_INTEGER)} FROM employee` returns
  `SELECT CAST(empid AS INTEGER) FROM employee`.

### ODBC escape sequences

General escape syntax:

```bnf
{[keyword] | {[keyword] ...} | {[? =] call procedure-name [( [parameter] [, [parameter]]... )]}}
```

The driver translates escape sequences in SQL text to data-source-specific
SQL. The keywords recognized by the ODBC reference are: `d`, `t`, `ts`, `fn`,
`oj`, `call`, `escape`, `guid`, `interval`.

#### Date, time, and timestamp escape sequences

Syntax:

```bnf
{d 'yyyy-mm-dd'}
{t 'hh:mm:ss'}
{ts 'yyyy-mm-dd hh:mm:ss[.f...]'}
```

Remarks (verbatim): "ODBC specifies the date, time, and timestamp escape
sequences. ... The date, time, and timestamp escape sequences are translated
by the driver to the appropriate data source-specific data types." The `{d}`
escape is a date literal, `{t}` is a time literal, and `{ts}` is a timestamp
literal; the string value is a SQL character string literal. The reference's
ANSI SQL equivalents are `DATE '...'`, `TIME '...'`, and `TIMESTAMP '...'`.

#### Scalar function escape sequences

Syntax:

```bnf
{fn scalar-function}
```

where `scalar-function` is an ODBC scalar function (Appendix E) or a
user-defined scalar function. Remarks (verbatim): "The scalar function escape
sequence is used to specify a scalar function in an SQL statement. ... The
driver translates the scalar function escape sequence to the appropriate
data source-specific syntax." Scalar functions may be nested.

#### Outer join escape sequences

Syntax:

```bnf
{oj outer-join}
```

where `outer-join` is `table-name {LEFT | RIGHT | FULL} OUTER JOIN
{table-name | outer-join} ON search-condition`. Remarks: the escape is
translated by the driver to the data source-specific outer join syntax.

#### Procedure call escape sequences

Syntax:

```bnf
{[?=]call procedure-name[([parameter][,[parameter]]...)]}
```

Remarks (verbatim): "The procedure call escape sequence is used to call
stored procedures. ... A procedure call escape sequence can be used in an
SQLExecDirect or SQLPrepare statement." Parameters are parameter markers
`?` or literals; the return-value form is `{? = call ...}`.

#### LIKE escape sequences

Syntax:

```bnf
{escape 'escape-character'}
```

Remarks: the escape clause specifies the escape character used with the
`LIKE` predicate's `%` and `_` wildcards. The escape character must be a
single character.

#### GUID escape sequences

Syntax:

```bnf
{guid 'nnnnnnnn-nnnn-nnnn-nnnn-nnnnnnnnnnnn'}
```

Remarks: the GUID escape sequence represents a globally unique identifier
(GUID) literal; the driver translates it to the data source-specific GUID
type.

#### Interval escape sequences

Syntax:

```bnf
{interval 'interval-value' interval-qualifier}
```

Remarks (verbatim): "The interval escape sequence is used to specify an
interval literal. ... The interval qualifier specifies the units of the
interval and the precision." The interval literal syntax is:

```bnf
INTERVAL [+|-] 'interval-string' interval-qualifier
```

where `interval-qualifier` is one of `YEAR`, `MONTH`, `DAY`, `HOUR`,
`MINUTE`, `SECOND`, `YEAR TO MONTH`, `DAY TO HOUR`, `DAY TO MINUTE`,
`DAY TO SECOND`, `HOUR TO MINUTE`, `HOUR TO SECOND`, `MINUTE TO SECOND`,
optionally with precision. The escape's value is a character string literal;
the ANSI form is `INTERVAL '...' <qualifier>`.

### Appendix E: Scalar Functions

Verbatim introduction: "The following tables list the scalar functions that
are defined by ODBC. ... Scalar functions are implemented by the data source
and the driver. A driver can support additional scalar functions." The
functions are divided into string, numeric, time/date/interval, system,
explicit data type conversion, and SQL-92 CAST functions.

#### String functions (23)

| Function | Description (reference) |
| --- | --- |
| `ASCII(string_exp)` | Returns the ASCII code value of the leftmost character of `string_exp`. |
| `BIT_LENGTH(string_exp)` | Returns the length in bits of the string expression. |
| `CHAR(code)` | Returns the character with the ASCII code value `code`. |
| `CHAR_LENGTH(string_exp)` | Returns the length in characters of the string expression. |
| `CHARACTER_LENGTH(string_exp)` | Same as `CHAR_LENGTH`. |
| `CONCAT(string_exp1, string_exp2)` | Returns a character string that is the result of concatenating `string_exp1` and `string_exp2`. |
| `DIFFERENCE(string_exp1, string_exp2)` | Returns the difference between the Soundex values of the two strings. |
| `INSERT(string_exp1, start, length, string_exp2)` | Returns a string with `string_exp2` inserted into `string_exp1`. |
| `LCASE(string_exp)` | Returns a string equal to `string_exp` with all uppercase characters converted to lowercase. |
| `LEFT(string_exp, count)` | Returns the leftmost `count` characters of `string_exp`. |
| `LENGTH(string_exp)` | Returns the length in characters of `string_exp`. |
| `LOCATE(string_exp1, string_exp2, start)` | Returns the position of the first occurrence of `string_exp1` in `string_exp2`, starting at `start`. |
| `LTRIM(string_exp)` | Returns `string_exp` with leading spaces removed. |
| `OCTET_LENGTH(string_exp)` | Returns the length in bytes of `string_exp`. |
| `POSITION(character_exp IN character_exp)` | Returns the position of the first character expression in the second. |
| `REPEAT(string_exp, count)` | Returns a string consisting of `string_exp` repeated `count` times. |
| `REPLACE(string_exp1, string_exp2, string_exp3)` | Replaces all occurrences of `string_exp2` in `string_exp1` with `string_exp3`. |
| `RIGHT(string_exp, count)` | Returns the rightmost `count` characters of `string_exp`. |
| `RTRIM(string_exp)` | Returns `string_exp` with trailing spaces removed. |
| `SOUNDEX(string_exp)` | Returns the Soundex code of `string_exp`. |
| `SPACE(count)` | Returns a string consisting of `count` spaces. |
| `SUBSTRING(string_exp, start, length)` | Returns the substring of `string_exp` starting at `start` of length `length`. |
| `UCASE(string_exp)` | Returns a string equal to `string_exp` with all lowercase characters converted to uppercase. |

#### Numeric functions (24)

| Function | Description (reference) |
| --- | --- |
| `ABS(numeric_exp)` | Returns the absolute value. |
| `ACOS(float_exp)` | Returns the arc cosine. |
| `ASIN(float_exp)` | Returns the arc sine. |
| `ATAN(float_exp)` | Returns the arc tangent. |
| `ATAN2(float_exp1, float_exp2)` | Returns the arc tangent of the two arguments. |
| `CEILING(numeric_exp)` | Returns the smallest integer greater than or equal to the argument. |
| `COS(float_exp)` | Returns the cosine. |
| `COT(float_exp)` | Returns the cotangent. |
| `DEGREES(numeric_exp)` | Converts radians to degrees. |
| `EXP(float_exp)` | Returns the exponential value. |
| `FLOOR(numeric_exp)` | Returns the largest integer less than or equal to the argument. |
| `LOG(float_exp)` | Returns the natural logarithm. |
| `LOG10(float_exp)` | Returns the base-10 logarithm. |
| `MOD(integer_exp1, integer_exp2)` | Returns the remainder. |
| `PI()` | Returns pi. |
| `POWER(numeric_exp, integer_exp)` | Returns the value raised to the given power. |
| `RADIANS(numeric_exp)` | Converts degrees to radians. |
| `RAND([integer_exp])` | Returns a random float value. |
| `ROUND(numeric_exp, integer_exp)` | Rounds to `integer_exp` decimal places. |
| `SIGN(numeric_exp)` | Returns the sign. |
| `SIN(float_exp)` | Returns the sine. |
| `SQRT(float_exp)` | Returns the square root. |
| `TAN(float_exp)` | Returns the tangent. |
| `TRUNCATE(numeric_exp, integer_exp)` | Truncates to `integer_exp` decimal places. |

#### Time, date, and interval functions (21)

| Function | Description (reference) |
| --- | --- |
| `CURRENT_DATE()` | Returns the current date. |
| `CURRENT_TIME[(time-precision)]` | Returns the current local time. |
| `CURRENT_TIMESTAMP[(timestamp-precision)]` | Returns the current local date and time. |
| `CURDATE()` | Returns the current date. |
| `CURTIME()` | Returns the current local time. |
| `DAYNAME(date_exp)` | Returns the name of the day of the week. |
| `DAYOFMONTH(date_exp)` | Returns the day of the month. |
| `DAYOFWEEK(date_exp)` | Returns the day of the week. |
| `DAYOFYEAR(date_exp)` | Returns the day of the year. |
| `EXTRACT(interval FROM datetime_exp)` | Returns the interval field extracted from the datetime value. |
| `HOUR(time_exp)` | Returns the hour. |
| `MINUTE(time_exp)` | Returns the minute. |
| `MONTH(date_exp)` | Returns the month. |
| `MONTHNAME(date_exp)` | Returns the name of the month. |
| `NOW()` | Returns the current local date and time. |
| `QUARTER(date_exp)` | Returns the quarter. |
| `SECOND(time_exp)` | Returns the second. |
| `TIMESTAMPADD(interval, integer_exp, timestamp_exp)` | Adds an interval to a timestamp. |
| `TIMESTAMPDIFF(interval, timestamp_exp1, timestamp_exp2)` | Returns the difference of two timestamps in intervals. |
| `WEEK(date_exp)` | Returns the week of the year. |
| `YEAR(date_exp)` | Returns the year. |

#### System functions (3)

| Function | Description (reference) |
| --- | --- |
| `DATABASE()` | Returns the name of the database. |
| `IFNULL(exp1, exp2)` | Returns `exp2` if `exp1` is null, otherwise `exp1`. |
| `USER()` | Returns the user name. |

#### Explicit data type conversion function

`CONVERT(value_exp, data_type)` converts `value_exp` to `data_type`. The
reference lists the ODBC SQL data types as the `data_type` argument:
`SQL_CHAR`, `SQL_VARCHAR`, `SQL_LONGVARCHAR`, `SQL_DECIMAL`, `SQL_NUMERIC`,
`SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`, `SQL_REAL`, `SQL_FLOAT`,
`SQL_DOUBLE`, `SQL_BIT`, `SQL_BINARY`, `SQL_VARBINARY`, `SQL_LONGVARBINARY`,
`SQL_DATE`, `SQL_TIME`, `SQL_TIMESTAMP`, `SQL_WCHAR`, `SQL_WVARCHAR`,
`SQL_WLONGVARCHAR`, `SQL_TINYINT`, `SQL_GUID`, and `SQL_INTERVAL_*`.
The reference's SQL-92 form is `CAST(value_exp AS data_type)`.

#### SQL-92 CAST function

`CAST(value_exp AS data_type)` is the SQL-92 form of `CONVERT`; the reference
lists it in Appendix E as a scalar function and notes that `CONVERT` is the
ODBC escape function and `CAST` is the SQL-92 equivalent. The driver maps the
ODBC `{fn CONVERT(...)}` escape to `CAST(... AS ...)`.

## ANSI profile contract

### Profile registration

`Normalizer::for_dialect(SqlDialect::Ansi)` registers the ANSI/ODBC profile:

- name `"ansi"`;
- one rewrite: the shared ODBC escape rewrite (`OdbcEscapeRewrite` /
  `AnsiOdbcRewrite`), with `ScanRules { bracket_identifiers: false }`;
- no SQL translator;
- no T-SQL rewrites.

`SqlDialect::Postgres` stays stage-1 pass-through in this task (empty rewrite
list, `bracket_identifiers: false`, no translator); the postgres golden cases
remain byte-identical. `SqlDialect::Tsql` is unchanged; every existing
`engine`, `mappings`, `passthrough`, and `fixtures` entry stays byte-identical.

### Escape rewriting

The ANSI profile rewrites these ODBC escapes to their ANSI/ODBC forms:

| Escape | ANSI form |
| --- | --- |
| `{d 'yyyy-mm-dd'}` | `DATE 'yyyy-mm-dd'` |
| `{t 'hh:mm:ss'}` | `TIME 'hh:mm:ss'` |
| `{ts 'yyyy-mm-dd hh:mm:ss[.f...]'}` | `TIMESTAMP 'yyyy-mm-dd hh:mm:ss[.f...]'` |
| `{oj outer-join}` | `outer-join` with nested escapes normalized |
| `{interval 'value' qualifier}` | `INTERVAL 'value' qualifier` with the body recursively normalized |
| `{fn scalar-function}` | ANSI scalar form per the table below |

Optional whitespace after `{` and before `}` is accepted for `{d}`, `{t}`,
`{ts}`, `{oj}`, and `{interval}`, matching the T-SQL profile. The typed
literal string body is preserved verbatim. `{oj}` removes the braces and
keyword and recursively normalizes the outer-join body (nested `{fn}` and
other escapes inside the join condition normalize). `{interval}` requires a
terminated character string literal at the value position and a non-empty
qualifier; a signed interval (`{interval -'1' DAY}`) is malformed and passes
through unchanged, matching the T-SQL profile. A well-formed interval emits
`INTERVAL ` plus the recursively normalized trimmed body (`'value' qualifier`).

These escapes pass through unchanged (span preserved byte-for-byte, including
any nested escapes inside the span):

- `{call ...}` and `{? = call ...}` (procedure calls);
- `{escape 'c'}` (LIKE escape);
- `{guid '...'}` (GUID literal);
- any unknown escape keyword (`{foo ...}`);
- any malformed escape: unterminated `{...}`, missing or malformed argument,
  trailing text before `}`, empty name, non-word function name, and
  unterminated string literal in a typed/interval escape.

### ANSI scalar function mapping table

Function-name matching is ASCII case-insensitive. Every ODBC Appendix E
scalar function is classified below. A mapped name is emitted in canonical
uppercase. The whitespace between a function name and its opening `(` is
dropped. Argument text inside the parentheses is preserved except that nested
escapes are normalized recursively (matching the T-SQL profile).

#### Mapped names (7 renames)

| ODBC name | ANSI form | Rationale |
| --- | --- | --- |
| `LCASE(expr)` | `LOWER(expr)` | ANSI SQL has `LOWER`; ODBC Appendix E defines `LCASE` as the ODBC spelling. |
| `UCASE(expr)` | `UPPER(expr)` | ANSI SQL has `UPPER`; ODBC Appendix E defines `UCASE`. |
| `LOG(expr)` | `LN(expr)` | ODBC `LOG` is the natural logarithm; the ANSI/ODBC SQL form is `LN`. |
| `CURDATE()` | `CURRENT_DATE` | ANSI niladic `CURRENT_DATE`; ODBC `CURDATE` is the ODBC spelling. |
| `CURTIME()` | `CURRENT_TIME` | ANSI niladic `CURRENT_TIME`; ODBC `CURTIME` is the ODBC spelling. |
| `NOW()` | `CURRENT_TIMESTAMP` | ANSI niladic `CURRENT_TIMESTAMP`; ODBC `NOW` is the ODBC spelling. |
| `IFNULL(a, b)` | `COALESCE(a, b)` | ANSI SQL has `COALESCE`; ODBC Appendix E defines `IFNULL`. |

#### Niladic rule

For the ANSI niladic keywords `CURRENT_DATE`, `CURRENT_TIME`,
`CURRENT_TIMESTAMP`, and `USER`:

- an empty or whitespace-only argument list emits the bare keyword:
  `{fn CURDATE()}` -> `CURRENT_DATE`, `{fn CURRENT_DATE()}` -> `CURRENT_DATE`,
  `{fn CURRENT_TIME( )}` -> `CURRENT_TIME`, `{fn USER()}` -> `USER`;
- a non-empty argument list is preserved:
  `{fn CURRENT_TIME(3)}` -> `CURRENT_TIME(3)`,
  `{fn CURRENT_TIMESTAMP(6)}` -> `CURRENT_TIMESTAMP(6)`.

#### Identity ANSI names (33)

These Appendix E names already have the same-shape ANSI name; the escape
braces and `fn` keyword are removed, the name is emitted in canonical
uppercase, and arguments are preserved with nested escapes normalized.

| ODBC name | ANSI form |
| --- | --- |
| `BIT_LENGTH(expr)` | `BIT_LENGTH(expr)` |
| `CHAR_LENGTH(expr)` | `CHAR_LENGTH(expr)` |
| `CHARACTER_LENGTH(expr)` | `CHARACTER_LENGTH(expr)` |
| `OCTET_LENGTH(expr)` | `OCTET_LENGTH(expr)` |
| `POSITION(a IN b)` | `POSITION(a IN b)` |
| `SUBSTRING(expr, start, len)` | `SUBSTRING(expr, start, len)` |
| `ABS(expr)` | `ABS(expr)` |
| `ACOS(expr)` | `ACOS(expr)` |
| `ASIN(expr)` | `ASIN(expr)` |
| `ATAN(expr)` | `ATAN(expr)` |
| `ATAN2(a, b)` | `ATAN2(a, b)` |
| `CEILING(expr)` | `CEILING(expr)` |
| `COS(expr)` | `COS(expr)` |
| `COT(expr)` | `COT(expr)` |
| `DEGREES(expr)` | `DEGREES(expr)` |
| `EXP(expr)` | `EXP(expr)` |
| `FLOOR(expr)` | `FLOOR(expr)` |
| `LOG10(expr)` | `LOG10(expr)` |
| `MOD(a, b)` | `MOD(a, b)` |
| `PI()` | `PI()` |
| `POWER(a, b)` | `POWER(a, b)` |
| `RADIANS(expr)` | `RADIANS(expr)` |
| `ROUND(expr, n)` | `ROUND(expr, n)` |
| `SIGN(expr)` | `SIGN(expr)` |
| `SIN(expr)` | `SIN(expr)` |
| `SQRT(expr)` | `SQRT(expr)` |
| `TAN(expr)` | `TAN(expr)` |
| `CURRENT_DATE()` | `CURRENT_DATE` (niladic rule) |
| `CURRENT_TIME[(p)]` | `CURRENT_TIME` (niladic) / `CURRENT_TIME(p)` |
| `CURRENT_TIMESTAMP[(p)]` | `CURRENT_TIMESTAMP` (niladic) / `CURRENT_TIMESTAMP(p)` |
| `EXTRACT(field FROM expr)` | `EXTRACT(field FROM expr)` |
| `USER()` | `USER` (niladic rule) |
| `CAST(expr AS type)` | `CAST(expr AS type)` |

#### Recognized ODBC functions with no ANSI equivalent (32 pass-through)

These Appendix E functions have no same-shape ANSI/ODBC SQL equivalent with
the same argument list, or their semantics are driver-defined (locale,
vendor, or timestamp-interval extensions). They are recognized as ODBC
scalar functions, but the whole escape span passes through unchanged
(including the braces, the original function-name spelling and case,
whitespace, and any nested escape inside the span) so the sidecar can
resolve the ODBC escape. Only functions with an ANSI equivalent rewrite;
function-name matching is still ASCII case-insensitive, so a recognized
pass-through name in any ASCII case is left as written. Examples:
`{fn SOUNDEX(name)}` stays `{fn SOUNDEX(name)}`, `{fn SoundEx(name)}` stays
`{fn SoundEx(name)}`, and `{fn SOUNDEX (name)}` stays `{fn SOUNDEX (name)}`
(no rewrite, no whitespace change).

| Function | Pass-through rationale |
| --- | --- |
| `ASCII(expr)` | No ANSI/ODBC scalar name of the same shape; ODBC Appendix E string function, driver-defined. |
| `CHAR(code)` | No ANSI/ODBC scalar name of the same shape; ODBC Appendix E string function. |
| `CONCAT(a, b)` | ANSI SQL uses the `||` operator, not a same-shape function; leaving the escape is the safe pass-through. |
| `DIFFERENCE(a, b)` | Soundex-specific; no ANSI SQL equivalent. |
| `INSERT(s, start, len, t)` | No ANSI SQL same-shape function; ANSI has `OVERLAY`, different name and argument semantics. |
| `LEFT(s, n)` | No ANSI/ODBC same-shape scalar name in Appendix E; driver-defined. |
| `LENGTH(s)` | ANSI uses `CHAR_LENGTH`/`OCTET_LENGTH`; no ANSI `LENGTH` scalar. |
| `LOCATE(a, b, start)` | ANSI uses `POSITION`; `LOCATE` has a different argument order and optional start. |
| `LTRIM(s)` | ANSI SQL `TRIM(LEADING FROM s)` has a different shape; no same-shape function name. |
| `REPEAT(s, n)` | No ANSI SQL same-shape function; driver-defined. |
| `REPLACE(a, b, c)` | No ANSI/ODBC same-shape scalar name in Appendix E; driver-defined. |
| `RIGHT(s, n)` | No ANSI/ODBC same-shape scalar name in Appendix E; driver-defined. |
| `RTRIM(s)` | ANSI SQL `TRIM(TRAILING FROM s)` has a different shape. |
| `SOUNDEX(s)` | Soundex-specific; no ANSI SQL equivalent. |
| `SPACE(n)` | No ANSI SQL same-shape function; driver-defined. |
| `RAND([n])` | Random-value semantics are driver-defined; no ANSI SQL equivalent. |
| `TRUNCATE(x, n)` | No ANSI SQL same-shape scalar name; driver-defined. |
| `DAYNAME(d)` | Locale-specific name; no ANSI SQL equivalent. |
| `DAYOFMONTH(d)` | ANSI uses `EXTRACT(DAY FROM d)`; different shape. |
| `DAYOFWEEK(d)` | No ANSI SQL equivalent; driver-defined week start. |
| `DAYOFYEAR(d)` | No ANSI SQL equivalent. |
| `HOUR(t)` | ANSI uses `EXTRACT(HOUR FROM t)`; different shape. |
| `MINUTE(t)` | ANSI uses `EXTRACT(MINUTE FROM t)`; different shape. |
| `MONTH(d)` | ANSI uses `EXTRACT(MONTH FROM d)`; different shape. |
| `MONTHNAME(d)` | Locale-specific name; no ANSI SQL equivalent. |
| `QUARTER(d)` | No ANSI SQL equivalent. |
| `SECOND(t)` | ANSI uses `EXTRACT(SECOND FROM t)`; different shape. |
| `TIMESTAMPADD(i, n, ts)` | ODBC interval extension; no ANSI SQL same-shape function. |
| `TIMESTAMPDIFF(i, a, b)` | ODBC interval extension; no ANSI SQL same-shape function. |
| `WEEK(d)` | Driver-defined week rules; no ANSI SQL equivalent. |
| `YEAR(d)` | ANSI uses `EXTRACT(YEAR FROM d)`; different shape. |
| `DATABASE()` | Driver-defined system function; no ANSI SQL equivalent. |

Total classified: 7 renames + 33 identity/niladic + 32 pass-through +
`CONVERT` (special, below) = 73 Appendix E functions.

#### `{fn CONVERT(value, sql_type)}`

`CONVERT` maps to `CAST(value AS <ANSI type>)` using the same 21-entry
`CONVERT_TYPES` map as the T-SQL profile:

| `sql_type` | ANSI type |
| --- | --- |
| `SQL_CHAR` | `CHAR` |
| `SQL_VARCHAR` | `VARCHAR` |
| `SQL_LONGVARCHAR` | `CLOB` |
| `SQL_WCHAR` | `NCHAR` |
| `SQL_WVARCHAR` | `NVARCHAR` |
| `SQL_WLONGVARCHAR` | `NCLOB` |
| `SQL_DECIMAL` | `DECIMAL` |
| `SQL_NUMERIC` | `NUMERIC` |
| `SQL_SMALLINT` | `SMALLINT` |
| `SQL_INTEGER` | `INTEGER` |
| `SQL_BIGINT` | `BIGINT` |
| `SQL_REAL` | `REAL` |
| `SQL_FLOAT` | `DOUBLE PRECISION` |
| `SQL_DOUBLE` | `DOUBLE PRECISION` |
| `SQL_BIT` | `BOOLEAN` |
| `SQL_BINARY` | `BINARY` |
| `SQL_VARBINARY` | `VARBINARY` |
| `SQL_LONGVARBINARY` | `BLOB` |
| `SQL_DATE` | `DATE` |
| `SQL_TIME` | `TIME` |
| `SQL_TIMESTAMP` | `TIMESTAMP` |

Rules: the type name is matched ASCII case-insensitively; both arguments are
trimmed of surrounding whitespace (like T-SQL); `value` is normalized
recursively so nested escapes rewrite (`{fn CONVERT({fn UCASE(name)},
SQL_VARCHAR)}` -> `CAST(UPPER(name) AS VARCHAR)`). Exactly one top-level
comma and non-empty arguments are required; otherwise the whole escape is
malformed and passes through unchanged. `SQL_TINYINT`, `SQL_GUID`,
`SQL_INTERVAL_*` (all qualifiers), and unknown types pass the whole escape
through unchanged (including any nested escape in the value argument), as do
wrong-arity or empty-argument calls.

#### Unknown and malformed `{fn}`

A `{fn ...}` escape is well-formed only when it has the shape
`{fn <word>(<args>)}` with a matching closing parenthesis and no trailing
text before `}`. The function name is an ASCII word (letters, digits,
underscore; not starting with a digit). A name that is not in the complete
Appendix E list (for example `{fn GETDATE()}` or `{fn VENDOR_FN(x)}`) is an
unknown function: the whole escape span passes through unchanged and nested
escapes inside the span are not normalized. This differs from the T-SQL
profile's generic unwrap, which is intentionally unchanged; only ANSI
profile output changes.

When a known outer function contains a nested unknown escape, the outer
function rewrites and the inner span stays verbatim:
`{fn UCASE({fn GETDATE()})}` -> `UPPER({fn GETDATE()})`.

Malformed shapes pass through unchanged: `{fn}`, `{fn (x)}`, `{fn 123(x)}`,
`{fn UCASE}`, `{fn UCASE(x`, `{fn UCASE(x) y}`, and unterminated escapes.

### Protected regions and bracket context (G1-9)

Strings (`'...'` with doubled quotes), quoted identifiers (`"..."` with
doubled quotes), line comments (`-- ...` to end of line), and block comments
(`/* ... */`, nested) are protected: no escape inside them is rewritten.
Unterminated strings, quoted identifiers, and comments swallow the remainder
of the text unchanged (existing G1-9 rules).

Under `SqlDialect::Ansi`, `ScanRules.bracket_identifiers = false`: `[` and
`]` are ordinary text, not identifier delimiters. Brackets themselves are
never rewritten, and the text inside brackets is scanned normally, so an
escape inside brackets rewrites: `SELECT [{fn UCASE(x)}] FROM [t]` ->
`SELECT [UPPER(x)] FROM [t]`. `[col]`, `[a]]b]`, `ARRAY[1,2]`, and `[?]`
stay unchanged (the `?` in `[?]` is a parameter marker for SQLNumParams).

### No T-SQL rewrites

The ANSI profile has no T-SQL rewrites: bracket identifiers stay literal
text, `TOP n` is unchanged, `COUNT_BIG(...)` is unchanged, and T-SQL
`CONVERT(type, expr)` is not recognized. A statement combining T-SQL text and
ODBC escapes rewrites only the escapes:
`SELECT TOP 2 {fn UCASE(name)} FROM [t]` ->
`SELECT TOP 2 UPPER(name) FROM [t]`.

### Recursion and depth cap

Nested escapes and nested scalar functions normalize recursively under the
existing `MAX_ESCAPE_DEPTH = 64` cap. At depth 64 the innermost escape is
emitted unchanged rather than recursing further. A chain of 65 nested
`{fn UCASE(...)}` around `x` yields 64 `UPPER(` prefixes, the innermost
`{fn UCASE(x)}` verbatim, and 64 `)` suffixes; raw mode returns the input
unchanged.

### Encoding (wide/ANSI)

- ANSI entry points decode CP_ACP strictly; invalid CP_ACP bytes return
  `SQL_ERROR` with `22018` (existing G1-9 encoding rules) in both normalized
  and raw modes.
- The rewrite operates on UTF-16 code units; a lone surrogate (`<D800>`) in
  the input is preserved verbatim in its relative position when the
  surrounding text rewrites, including next to a rewritten escape, inside a
  rewritten scalar argument, and inside brackets.
- `SQLNativeSqlW` returns the mapped text as UTF-16 code units with the same
  rules as `SQLNativeSql`; truncation counts units and truncates at a unit
  boundary (it can split a surrogate pair).

### SQLNativeSql / SQLNativeSqlW under `SqlDialect=ansi`

`SQLNativeSql` and `SQLNativeSqlW` apply the connection's active profile to
`InStatementText` locally, without sending a sidecar request, in both
normalized and raw modes. Under `SqlDialect=ansi`:

- ODBC escapes and scalar functions map per the rules above;
- `[col]`, `TOP`, and `COUNT_BIG` stay unchanged;
- raw mode returns the input unchanged;
- truncation returns `SQL_SUCCESS_WITH_INFO` with `01004`, writes the
  truncated mapped text, and sets `TextLength2Ptr` to the full mapped length
  excluding the null terminator;
- a null input pointer returns `SQL_ERROR` with `HY009`; a null
  `OutStatementText` writes no text and succeeds, with `TextLength2Ptr` set to
  the untruncated mapped length;
- invalid CP_ACP bytes in the ANSI input return `SQL_ERROR` with `22018`;
- the wide entry point preserves lone surrogates and reports truncation in
  UTF-16 code units.

### SQLNumParams under `SqlDialect=ansi`

`SQLNumParams` uses the connection profile's `ScanRules` and counts parameter
markers with the profile's preserved constructs. Under `ansi`,
`bracket_identifiers=false`, so `[` and `]` are ordinary text: `select [?]
from t` counts 1, `select ARRAY[?] from t` counts 1, `select [a]]?]` counts 1,
and `select [abc ?` counts 1 (the `[` does not protect the marker). Markers
inside string literals, quoted identifiers, and comments are not counted (0).
Markers inside ODBC escapes are counted (the parameter counter is
escape-unaware): `select {fn UCASE(?)} from t` counts 1,
`select {fn CONVERT(?, SQL_INTEGER)} from t` counts 1,
`select {call myproc(?)}` counts 1, and `select {? = call myproc(?)}` counts
2. Unterminated string literals, quoted identifiers, and comments swallow the
rest (0). The count matches `SQLPrepare`'s prepared parameter count.

### `SqlDialect=ansi` configuration

The driver key `SqlDialect=ansi` (ASCII case-insensitive value; existing
`SqlDialect` parsing rules) selects the ANSI profile. The connection-string
and DSN override `SqlDialect=ansi` selects the ANSI profile for that
connection. An explicit connection-string override beats a DSN override; an
empty override uses the driver default (`tsql`); an unknown value such as
`ansi2` or `oracle` fails with `IM001` and sends no sidecar request. The
`SqlDialect` key alone does not make an otherwise unusable configuration
valid (existing config rule).

### `docs/developer/sidecar-guide.md` section 5b

The coder updates section 5b ("SQL text on the wire: normalized ANSI or raw
opt-out") to state:

- the profile table: `tsql` (T-SQL rewrites plus ODBC escape rewrite, brackets
  as identifiers), `ansi` (shared ODBC escape rewrite, ANSI scalar mappings,
  no T-SQL rewrites, brackets as ordinary text), `postgres` (stage-1
  pass-through in this task);
- the complete ANSI scalar mapping table (renames, niladic rule, identity
  names, pass-through list with rationale, `CONVERT` map);
- the pass-through list for `{call}`, `{? = call}`, `{escape}`, `{guid}`,
  unknown functions, and malformed escapes;
- the `SQLNumParams` rule: the ANSI profile does not treat brackets as
  identifiers, so `select [?] from t` counts one marker, while markers inside
  strings, quoted identifiers, and comments are not counted and markers inside
  escapes are counted;
- the depth cap 64 and raw-mode opt-out.

## Golden fixture

File: `test-data/expected/sql-normalization.json`. Append a new top-level
`"ansi"` object after `"fixtures"`; do not modify any existing key or byte.

Schema:

```json
"ansi": {
  "cases": [
    { "name": "ansi_...", "input": "...", "expected": "..." }
  ],
  "ansi_cases": [
    { "name": "ansi_...", "input": "...", "expected": "..." }
  ],
  "wide_cases": [
    { "name": "wide_ansi_...",
      "input_units": [ /* decimal UTF-16 code units */ ],
      "expected_units": [ /* decimal UTF-16 code units */ ] }
  ]
}
```

Test semantics:

- `cases` and `ansi_cases` are ANSI strings: `normalize_ansi(input) ==
  expected` and `normalize_ansi(expected) == expected` (idempotence);
  `ansi_cases` are additional idempotence rows for already-ANSI output.
- `wide_cases` are UTF-16 code-unit arrays (decimal `u16`, with `55296` for
  `<D800>`): `normalize_units(input_units) == expected_units` and
  `normalize_units(expected_units) == expected_units`; lone surrogates are
  preserved.
- Every `cases`/`ansi_cases` row is also run in raw mode: raw mode returns the
  input unchanged.
- The existing `golden_cases()` reader ignores the new `"ansi"` key, so the
  existing T-SQL golden tests remain green; the coder adds an ANSI reader and
  replaces the stage-1 `ansi_profile_passes_through` test with
  `ansi_profile_matches_golden_json`.
- The fixture commit itself must stay green with existing code: the new key
  is inert until the coder reads it.

## Scenarios

Golden fixture rows (each is one scenario; input -> expected is in the JSON
row and repeated in the Expected outcomes table):

- `ansi_date_literal`: `SELECT {d '2020-01-31'} FROM t` -> `SELECT DATE '2020-01-31' FROM t`
- `ansi_time_literal`: `SELECT {t '23:59:58'} FROM t` -> `SELECT TIME '23:59:58' FROM t`
- `ansi_timestamp_literal`: `SELECT {ts '2020-01-31 23:59:58.123'} FROM t` -> `SELECT TIMESTAMP '2020-01-31 23:59:58.123' FROM t`
- `ansi_typed_literal_optional_whitespace`: `SELECT { d '2020-01-31' } FROM t` -> `SELECT DATE '2020-01-31' FROM t`
- `ansi_outer_join_unwrapped`: `SELECT * FROM {oj t1 LEFT OUTER JOIN t2 ON t1.id = t2.id}` -> `SELECT * FROM t1 LEFT OUTER JOIN t2 ON t1.id = t2.id`
- `ansi_outer_join_optional_whitespace`: `SELECT * FROM { oj  t1 RIGHT JOIN t2 ON t1.id = t2.id }` -> `SELECT * FROM t1 RIGHT JOIN t2 ON t1.id = t2.id`
- `ansi_outer_join_nested_escape_normalized`: `SELECT * FROM {oj t1 LEFT OUTER JOIN t2 ON t1.id = {fn CONVERT(t2.id, SQL_INTEGER)}}` -> `SELECT * FROM t1 LEFT OUTER JOIN t2 ON t1.id = CAST(t2.id AS INTEGER)`
- `ansi_interval_day`: `SELECT {interval '1' DAY} FROM t` -> `SELECT INTERVAL '1' DAY FROM t`
- `ansi_interval_year_to_month`: `SELECT {interval '3-4' YEAR TO MONTH} FROM t` -> `SELECT INTERVAL '3-4' YEAR TO MONTH FROM t`
- `ansi_interval_day_to_second`: `SELECT {interval '5 6:7:8' DAY TO SECOND} FROM t` -> `SELECT INTERVAL '5 6:7:8' DAY TO SECOND FROM t`
- `ansi_interval_optional_whitespace`: `SELECT { interval '10' SECOND } FROM t` -> `SELECT INTERVAL '10' SECOND FROM t`
- `ansi_ucase_to_upper`: `SELECT {fn UCASE(name)} FROM t` -> `SELECT UPPER(name) FROM t`
- `ansi_lcase_to_lower`: `SELECT {fn LCASE(name)} FROM t` -> `SELECT LOWER(name) FROM t`
- `ansi_ucase_lowercase_name`: `SELECT {fn ucase(name)} FROM t` -> `SELECT UPPER(name) FROM t`
- `ansi_lcase_mixed_case_whitespace`: `SELECT { fn LcAsE(name) } FROM t` -> `SELECT LOWER(name) FROM t`
- `ansi_scalar_space_before_paren_dropped`: `SELECT {fn UCASE (name)} FROM t` -> `SELECT UPPER(name) FROM t`
- `ansi_scalar_argument_whitespace_preserved`: `SELECT {fn UCASE( name )} FROM t` -> `SELECT UPPER( name ) FROM t`
- `ansi_curdate_to_current_date`: `SELECT {fn CURDATE()} FROM t` -> `SELECT CURRENT_DATE FROM t`
- `ansi_curtime_to_current_time`: `SELECT {fn CURTIME()} FROM t` -> `SELECT CURRENT_TIME FROM t`
- `ansi_now_to_current_timestamp`: `SELECT {fn NOW()} FROM t` -> `SELECT CURRENT_TIMESTAMP FROM t`
- `ansi_current_date_empty_parens`: `SELECT {fn CURRENT_DATE()} FROM t` -> `SELECT CURRENT_DATE FROM t`
- `ansi_current_time_empty_parens`: `SELECT {fn CURRENT_TIME( )} FROM t` -> `SELECT CURRENT_TIME FROM t`
- `ansi_current_timestamp_empty_parens`: `SELECT {fn CURRENT_TIMESTAMP()} FROM t` -> `SELECT CURRENT_TIMESTAMP FROM t`
- `ansi_current_time_precision_preserved`: `SELECT {fn CURRENT_TIME(3)} FROM t` -> `SELECT CURRENT_TIME(3) FROM t`
- `ansi_current_timestamp_precision_preserved`: `SELECT {fn CURRENT_TIMESTAMP(6)} FROM t` -> `SELECT CURRENT_TIMESTAMP(6) FROM t`
- `ansi_ifnull_to_coalesce`: `SELECT {fn IFNULL(a, 0)} FROM t` -> `SELECT COALESCE(a, 0) FROM t`
- `ansi_log_to_ln`: `SELECT {fn LOG(x)} FROM t` -> `SELECT LN(x) FROM t`
- `ansi_user_niladic`: `SELECT {fn USER()} FROM t` -> `SELECT USER FROM t`
- `ansi_user_whitespace_args_niladic`: `SELECT {fn USER( )} FROM t` -> `SELECT USER FROM t`
- `ansi_cast_identity`: `SELECT {fn CAST(x AS INTEGER)} FROM t` -> `SELECT CAST(x AS INTEGER) FROM t`
- `ansi_identity_bit_length`: `SELECT {fn BIT_LENGTH(name)} FROM t` -> `SELECT BIT_LENGTH(name) FROM t`
- `ansi_identity_char_length`: `SELECT {fn CHAR_LENGTH(name)} FROM t` -> `SELECT CHAR_LENGTH(name) FROM t`
- `ansi_identity_character_length`: `SELECT {fn CHARACTER_LENGTH(name)} FROM t` -> `SELECT CHARACTER_LENGTH(name) FROM t`
- `ansi_identity_octet_length`: `SELECT {fn OCTET_LENGTH(name)} FROM t` -> `SELECT OCTET_LENGTH(name) FROM t`
- `ansi_identity_position`: `SELECT {fn POSITION('a' IN name)} FROM t` -> `SELECT POSITION('a' IN name) FROM t`
- `ansi_identity_substring`: `SELECT {fn SUBSTRING(name, 1, 3)} FROM t` -> `SELECT SUBSTRING(name, 1, 3) FROM t`
- `ansi_identity_extract`: `SELECT {fn EXTRACT(YEAR FROM d)} FROM t` -> `SELECT EXTRACT(YEAR FROM d) FROM t`
- `ansi_identity_abs`: `SELECT {fn ABS(x)} FROM t` -> `SELECT ABS(x) FROM t`
- `ansi_identity_ceiling`: `SELECT {fn CEILING(x)} FROM t` -> `SELECT CEILING(x) FROM t`
- `ansi_identity_floor`: `SELECT {fn FLOOR(x)} FROM t` -> `SELECT FLOOR(x) FROM t`
- `ansi_identity_log10`: `SELECT {fn LOG10(x)} FROM t` -> `SELECT LOG10(x) FROM t`
- `ansi_identity_mod`: `SELECT {fn MOD(a, b)} FROM t` -> `SELECT MOD(a, b) FROM t`
- `ansi_identity_pi`: `SELECT {fn PI()} FROM t` -> `SELECT PI() FROM t`
- `ansi_identity_power`: `SELECT {fn POWER(a, b)} FROM t` -> `SELECT POWER(a, b) FROM t`
- `ansi_identity_round`: `SELECT {fn ROUND(x, 2)} FROM t` -> `SELECT ROUND(x, 2) FROM t`
- `ansi_identity_sign`: `SELECT {fn SIGN(x)} FROM t` -> `SELECT SIGN(x) FROM t`
- `ansi_identity_sqrt`: `SELECT {fn SQRT(x)} FROM t` -> `SELECT SQRT(x) FROM t`
- `ansi_identity_trig`: `SELECT {fn ATAN2(y, x)} FROM t` -> `SELECT ATAN2(y, x) FROM t`
- `ansi_pass_ascii`: `SELECT {fn ASCII(name)} FROM t` -> unchanged
- `ansi_pass_char`: `SELECT {fn CHAR(65)} FROM t` -> unchanged
- `ansi_pass_concat`: `SELECT {fn CONCAT(a, b)} FROM t` -> unchanged
- `ansi_pass_difference`: `SELECT {fn DIFFERENCE(a, b)} FROM t` -> unchanged
- `ansi_pass_insert`: `SELECT {fn INSERT(name, 1, 2, 'x')} FROM t` -> unchanged
- `ansi_pass_left`: `SELECT {fn LEFT(name, 3)} FROM t` -> unchanged
- `ansi_pass_length`: `SELECT {fn LENGTH(name)} FROM t` -> unchanged
- `ansi_pass_locate`: `SELECT {fn LOCATE('a', name)} FROM t` -> unchanged
- `ansi_pass_ltrim`: `SELECT {fn LTRIM(name)} FROM t` -> unchanged
- `ansi_pass_repeat`: `SELECT {fn REPEAT(name, 2)} FROM t` -> unchanged
- `ansi_pass_replace`: `SELECT {fn REPLACE(name, 'a', 'b')} FROM t` -> unchanged
- `ansi_pass_right`: `SELECT {fn RIGHT(name, 3)} FROM t` -> unchanged
- `ansi_pass_rtrim`: `SELECT {fn RTRIM(name)} FROM t` -> unchanged
- `ansi_pass_soundex`: `SELECT {fn SOUNDEX(name)} FROM t` -> unchanged
- `ansi_pass_space`: `SELECT {fn SPACE(5)} FROM t` -> unchanged
- `ansi_pass_rand`: `SELECT {fn RAND(1)} FROM t` -> unchanged
- `ansi_pass_truncate`: `SELECT {fn TRUNCATE(x, 2)} FROM t` -> unchanged
- `ansi_pass_dayname`: `SELECT {fn DAYNAME(d)} FROM t` -> unchanged
- `ansi_pass_dayofmonth`: `SELECT {fn DAYOFMONTH(d)} FROM t` -> unchanged
- `ansi_pass_dayofweek`: `SELECT {fn DAYOFWEEK(d)} FROM t` -> unchanged
- `ansi_pass_dayofyear`: `SELECT {fn DAYOFYEAR(d)} FROM t` -> unchanged
- `ansi_pass_hour`: `SELECT {fn HOUR(t)} FROM t` -> unchanged
- `ansi_pass_minute`: `SELECT {fn MINUTE(t)} FROM t` -> unchanged
- `ansi_pass_month`: `SELECT {fn MONTH(d)} FROM t` -> unchanged
- `ansi_pass_monthname`: `SELECT {fn MONTHNAME(d)} FROM t` -> unchanged
- `ansi_pass_quarter`: `SELECT {fn QUARTER(d)} FROM t` -> unchanged
- `ansi_pass_second`: `SELECT {fn SECOND(t)} FROM t` -> unchanged
- `ansi_pass_timestampadd`: `SELECT {fn TIMESTAMPADD(SQL_TSI_DAY, 1, d)} FROM t` -> unchanged
- `ansi_pass_timestampdiff`: `SELECT {fn TIMESTAMPDIFF(SQL_TSI_DAY, a, b)} FROM t` -> unchanged
- `ansi_pass_week`: `SELECT {fn WEEK(d)} FROM t` -> unchanged
- `ansi_pass_year`: `SELECT {fn YEAR(d)} FROM t` -> unchanged
- `ansi_pass_database`: `SELECT {fn DATABASE()} FROM t` -> unchanged
- `ansi_pass_preserves_name_case`: `SELECT {fn SoundEx(name)} FROM t` -> unchanged
- `ansi_pass_preserves_whitespace`: `SELECT {fn SOUNDEX (name)} FROM t` -> unchanged
- `ansi_convert_sql_char`: `SELECT {fn CONVERT(c, SQL_CHAR)} FROM t` -> `SELECT CAST(c AS CHAR) FROM t`
- `ansi_convert_sql_varchar`: `SELECT {fn CONVERT(c, SQL_VARCHAR)} FROM t` -> `SELECT CAST(c AS VARCHAR) FROM t`
- `ansi_convert_sql_longvarchar`: `SELECT {fn CONVERT(c, SQL_LONGVARCHAR)} FROM t` -> `SELECT CAST(c AS CLOB) FROM t`
- `ansi_convert_sql_wchar`: `SELECT {fn CONVERT(c, SQL_WCHAR)} FROM t` -> `SELECT CAST(c AS NCHAR) FROM t`
- `ansi_convert_sql_wvarchar`: `SELECT {fn CONVERT(c, SQL_WVARCHAR)} FROM t` -> `SELECT CAST(c AS NVARCHAR) FROM t`
- `ansi_convert_sql_wlongvarchar`: `SELECT {fn CONVERT(c, SQL_WLONGVARCHAR)} FROM t` -> `SELECT CAST(c AS NCLOB) FROM t`
- `ansi_convert_sql_decimal`: `SELECT {fn CONVERT(c, SQL_DECIMAL)} FROM t` -> `SELECT CAST(c AS DECIMAL) FROM t`
- `ansi_convert_sql_numeric`: `SELECT {fn CONVERT(c, SQL_NUMERIC)} FROM t` -> `SELECT CAST(c AS NUMERIC) FROM t`
- `ansi_convert_sql_smallint`: `SELECT {fn CONVERT(c, SQL_SMALLINT)} FROM t` -> `SELECT CAST(c AS SMALLINT) FROM t`
- `ansi_convert_sql_integer`: `SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t` -> `SELECT CAST(c AS INTEGER) FROM t`
- `ansi_convert_sql_bigint`: `SELECT {fn CONVERT(c, SQL_BIGINT)} FROM t` -> `SELECT CAST(c AS BIGINT) FROM t`
- `ansi_convert_sql_real`: `SELECT {fn CONVERT(c, SQL_REAL)} FROM t` -> `SELECT CAST(c AS REAL) FROM t`
- `ansi_convert_sql_float`: `SELECT {fn CONVERT(c, SQL_FLOAT)} FROM t` -> `SELECT CAST(c AS DOUBLE PRECISION) FROM t`
- `ansi_convert_sql_double`: `SELECT {fn CONVERT(c, SQL_DOUBLE)} FROM t` -> `SELECT CAST(c AS DOUBLE PRECISION) FROM t`
- `ansi_convert_sql_bit`: `SELECT {fn CONVERT(c, SQL_BIT)} FROM t` -> `SELECT CAST(c AS BOOLEAN) FROM t`
- `ansi_convert_sql_binary`: `SELECT {fn CONVERT(c, SQL_BINARY)} FROM t` -> `SELECT CAST(c AS BINARY) FROM t`
- `ansi_convert_sql_varbinary`: `SELECT {fn CONVERT(c, SQL_VARBINARY)} FROM t` -> `SELECT CAST(c AS VARBINARY) FROM t`
- `ansi_convert_sql_longvarbinary`: `SELECT {fn CONVERT(c, SQL_LONGVARBINARY)} FROM t` -> `SELECT CAST(c AS BLOB) FROM t`
- `ansi_convert_sql_date`: `SELECT {fn CONVERT(c, SQL_DATE)} FROM t` -> `SELECT CAST(c AS DATE) FROM t`
- `ansi_convert_sql_time`: `SELECT {fn CONVERT(c, SQL_TIME)} FROM t` -> `SELECT CAST(c AS TIME) FROM t`
- `ansi_convert_sql_timestamp`: `SELECT {fn CONVERT(c, SQL_TIMESTAMP)} FROM t` -> `SELECT CAST(c AS TIMESTAMP) FROM t`
- `ansi_convert_mixed_case_whitespace`: `SELECT { fn convert(x, Sql_Integer) } FROM t` -> `SELECT CAST(x AS INTEGER) FROM t`
- `ansi_convert_whitespace_trimmed`: `SELECT {fn CONVERT( x , SQL_INTEGER )} FROM t` -> `SELECT CAST(x AS INTEGER) FROM t`
- `ansi_convert_expression_with_comma`: `SELECT {fn CONVERT(COALESCE(a, b), SQL_INTEGER)} FROM t` -> `SELECT CAST(COALESCE(a, b) AS INTEGER) FROM t`
- `ansi_convert_marker_preserved`: `SELECT {fn CONVERT(?, SQL_INTEGER)} FROM t` -> `SELECT CAST(? AS INTEGER) FROM t`
- `ansi_convert_nested_scalar`: `SELECT {fn CONVERT({fn UCASE(name)}, SQL_VARCHAR)} FROM t` -> `SELECT CAST(UPPER(name) AS VARCHAR) FROM t`
- `ansi_convert_nested_datetime`: `SELECT {fn CONVERT({d '2020-01-31'}, SQL_DATE)} FROM t` -> `SELECT CAST(DATE '2020-01-31' AS DATE) FROM t`
- `ansi_convert_sql_tinyint_passthrough`: `SELECT {fn CONVERT(c, SQL_TINYINT)} FROM t` -> unchanged
- `ansi_convert_sql_guid_passthrough`: `SELECT {fn CONVERT(c, SQL_GUID)} FROM t` -> unchanged
- `ansi_convert_sql_interval_day_passthrough`: `SELECT {fn CONVERT(c, SQL_INTERVAL_DAY)} FROM t` -> unchanged
- `ansi_convert_sql_interval_year_to_month_passthrough`: `SELECT {fn CONVERT(c, SQL_INTERVAL_YEAR_TO_MONTH)} FROM t` -> unchanged
- `ansi_convert_unknown_type_passthrough`: `SELECT {fn CONVERT(c, SQL_ORACLE)} FROM t` -> unchanged
- `ansi_convert_missing_arg_passthrough`: `SELECT {fn CONVERT(c)} FROM t` -> unchanged
- `ansi_convert_extra_arg_passthrough`: `SELECT {fn CONVERT(c, SQL_INTEGER, 1)} FROM t` -> unchanged
- `ansi_nested_scalar_functions`: `SELECT {fn UCASE({fn LCASE(name)})} FROM t` -> `SELECT UPPER(LOWER(name)) FROM t`
- `ansi_nested_convert_in_scalar`: `SELECT {fn UCASE({fn CONVERT(name, SQL_VARCHAR)})} FROM t` -> `SELECT UPPER(CAST(name AS VARCHAR)) FROM t`
- `ansi_known_function_with_unknown_nested_escape`: `SELECT {fn UCASE({fn GETDATE()})} FROM t` -> `SELECT UPPER({fn GETDATE()}) FROM t`
- `ansi_marker_in_scalar`: `SELECT {fn UCASE(?)} FROM t` -> `SELECT UPPER(?) FROM t`
- `ansi_non_ascii_scalar_argument`: `SELECT {fn UCASE(café)} FROM t` -> `SELECT UPPER(café) FROM t`
- `ansi_bracket_identifier_unchanged`: `SELECT [col] FROM [t]` -> unchanged
- `ansi_bracket_escaped_close_unchanged`: `SELECT [a]]b] FROM t` -> unchanged
- `ansi_bracket_subscript_unchanged`: `SELECT ARRAY[1,2] FROM t` -> unchanged
- `ansi_bracket_marker_unchanged`: `SELECT [?] FROM t` -> unchanged
- `ansi_bracket_with_escape_rewritten`: `SELECT [{fn UCASE(x)}] FROM [t]` -> `SELECT [UPPER(x)] FROM [t]`
- `ansi_top_unchanged`: `SELECT TOP 5 a FROM t` -> unchanged
- `ansi_count_big_unchanged`: `SELECT COUNT_BIG(*) FROM t` -> unchanged
- `ansi_tsql_compose_no_rewrite`: `SELECT TOP 2 {fn UCASE(name)} FROM [t]` -> `SELECT TOP 2 UPPER(name) FROM [t]`
- `ansi_guid_escape_unchanged`: `SELECT {guid '01234567-89ab-cdef-0123-456789abcdef'} FROM t` -> unchanged
- `ansi_call_escape_unchanged`: `SELECT {call myproc(?)}` -> unchanged
- `ansi_call_assignment_escape_unchanged`: `SELECT {? = call myproc(?)}` -> unchanged
- `ansi_like_escape_unchanged`: `SELECT a FROM t WHERE b LIKE 'x%' {escape '\'}` -> unchanged
- `ansi_unknown_escape_unchanged`: `SELECT {foo bar} FROM t` -> unchanged
- `ansi_unterminated_escape_unchanged`: `SELECT {d '2020-01-31' FROM t` -> unchanged
- `ansi_malformed_typed_literal_unchanged`: `SELECT {d 2020-01-31} FROM t` -> unchanged
- `ansi_malformed_fn_no_parens_unchanged`: `SELECT {fn UCASE} FROM t` -> unchanged
- `ansi_malformed_fn_unterminated_unchanged`: `SELECT {fn UCASE(x FROM t` -> unchanged
- `ansi_malformed_fn_trailing_text_unchanged`: `SELECT {fn UCASE(x) y} FROM t` -> unchanged
- `ansi_malformed_fn_empty_name_unchanged`: `SELECT {fn (x)} FROM t` -> unchanged
- `ansi_malformed_fn_empty_escape_unchanged`: `SELECT {fn} FROM t` -> unchanged
- `ansi_malformed_fn_nonword_name_unchanged`: `SELECT {fn 123(x)} FROM t` -> unchanged
- `ansi_unknown_function_unchanged`: `SELECT {fn GETDATE()} FROM t` -> unchanged
- `ansi_unknown_function_nested_unchanged`: `SELECT {fn VENDOR_FN({fn UCASE(x)})} FROM t` -> unchanged
- `ansi_signed_interval_unchanged`: `SELECT {interval -'1' DAY} FROM t` -> unchanged
- `ansi_unterminated_string_unchanged`: `SELECT 'abc {fn UCASE(x)}` -> unchanged
- `ansi_unterminated_quoted_identifier_unchanged`: `SELECT "abc {fn UCASE(x)}` -> unchanged
- `ansi_unterminated_line_comment_unchanged`: `SELECT 1 -- {fn UCASE(x)}` -> unchanged
- `ansi_unterminated_block_comment_unchanged`: `SELECT /* {fn UCASE(x)}` -> unchanged
- `ansi_escape_inside_string_literal_unchanged`: `SELECT '{fn UCASE(x)} {d ''2020-01-31''}' FROM t` -> unchanged
- `ansi_escape_inside_quoted_identifier_unchanged`: `SELECT "{fn UCASE(x)}" FROM t` -> unchanged
- `ansi_escape_inside_line_comment_unchanged`: `SELECT 1 -- {fn UCASE(x)}\nFROM t` -> unchanged
- `ansi_escape_inside_block_comment_unchanged`: `SELECT 1 /* {fn CONVERT(x, SQL_INTEGER)} */ FROM t` -> unchanged
- `ansi_nested_block_comment_unchanged`: `SELECT 1 /* a /* {fn UCASE(x)} */ b */ FROM t` -> unchanged
- `ansi_doubled_quote_string_literal_unchanged`: `SELECT 'it''s {fn UCASE(x)}' FROM t` -> unchanged

Idempotence rows (`ansi_cases`):

- `ansi_upper_output_is_idempotent`: `SELECT UPPER(name) FROM t` -> unchanged
- `ansi_lower_output_is_idempotent`: `SELECT LOWER(name) FROM t` -> unchanged
- `ansi_cast_output_is_idempotent`: `SELECT CAST(price AS DOUBLE PRECISION) FROM t` -> unchanged
- `ansi_date_literal_output_is_idempotent`: `SELECT DATE '2020-01-31' FROM t` -> unchanged
- `ansi_interval_output_is_idempotent`: `SELECT INTERVAL '1' DAY FROM t` -> unchanged
- `ansi_outer_join_output_is_idempotent`: `SELECT * FROM t1 LEFT OUTER JOIN t2 ON t1.id = t2.id` -> unchanged
- `ansi_current_timestamp_output_is_idempotent`: `SELECT CURRENT_TIMESTAMP FROM t` -> unchanged
- `ansi_pass_through_call_is_idempotent`: `SELECT {call myproc(?)}` -> unchanged
- `ansi_pass_through_unknown_function_is_idempotent`: `SELECT {fn GETDATE()} FROM t` -> unchanged
- `ansi_bracket_output_is_idempotent`: `SELECT [col] FROM [t]` -> unchanged
- `ansi_pass_through_function_name_is_idempotent`: `SELECT SOUNDEX(name) FROM t` -> unchanged
- `ansi_convert_output_is_idempotent`: `SELECT CAST(c AS INTEGER) FROM t` -> unchanged
- `ansi_no_tsql_output_is_idempotent`: `SELECT TOP 5 a FROM t` -> unchanged
- `ansi_unicode_output_is_idempotent`: `SELECT UPPER(café) FROM t` -> unchanged

Wide rows (`wide_cases`):

- `wide_ansi_datetime_next_to_lone_surrogate`: `SELECT {d '2020-01-31'}, <D800> FROM t` -> `SELECT DATE '2020-01-31', <D800> FROM t`
- `wide_ansi_scalar_rename_with_lone_surrogate_argument`: `{fn UCASE(<D800>a)}` -> `UPPER(<D800>a)`
- `wide_ansi_convert_next_to_lone_surrogate`: `{fn CONVERT(x, SQL_CHAR)}<D800>` -> `CAST(x AS CHAR)<D800>`
- `wide_ansi_pass_through_next_to_lone_surrogate`: `{fn GETDATE()}<D800>` -> unchanged
- `wide_ansi_lone_surrogate_in_bracket_identifier`: `SELECT [<D800>a] FROM t` -> unchanged

Host unit and harness scenarios:

- `ansi_profile_matches_golden_json` (`sdk/src/odbc/sql_normalize/`): reads the `ansi` section and asserts every `cases`, `ansi_cases`, and `wide_cases` row plus idempotence and raw-mode invariance.
- `ansi_profile_equals_expected_idempotence`: `normalize_ansi(normalize_ansi(x)) == normalize_ansi(x)` for all ANSI golden inputs.
- `ansi_profile_negative_cases`: the negative/pass-through rows above stay byte-identical.
- `ansi_profile_pass_through_cases`: `{call}`, `{? = call}`, `{escape}`, `{guid}`, unknown escapes, unknown functions, and the 32 recognized pass-through functions stay unchanged.
- `ansi_profile_no_tsql_rewrites`: `[col]`, `TOP`, `COUNT_BIG` stay unchanged.
- `ansi_profile_bracket_context_g1_9`: brackets are ordinary text; escape inside brackets rewrites; brackets themselves unchanged.
- `ansi_depth_cap_64`: 65 nested `{fn UCASE(...)}` yields 64 `UPPER(` + `{fn UCASE(x)}` + 64 `)`; raw mode unchanged.
- `ansi_profile_strict_decode_both_modes`: invalid CP_ACP bytes return `22018` in normalized and raw modes.
- `ansi_profile_cp_acp_non_ascii_roundtrip`: non-ASCII CP_ACP text round-trips and normalizes.
- `ansi_profile_wide_lone_surrogate_preserved`: wide golden rows preserve lone surrogates.
- `ansi_profile_unknown_function_passthrough`: unknown function span unchanged, including nested escapes.
- `postgres_profile_stays_pass_through`: all existing postgres golden cases and the ANSI-looking inputs stay unchanged.
- `tsql_profile_matches_golden_json`: existing T-SQL golden test unchanged and green.
- `sql_num_params_ansi_marker_counting` (`sdk/src/odbc/parameters.rs`): `select [?] from t` = 1; `select ARRAY[?] from t` = 1; `select [a]]?]` = 1; `select [abc ?` = 1; `select {fn UCASE(?)} from t` = 1; `select {fn CONVERT(?, SQL_INTEGER)} from t` = 1; `select {call myproc(?)}` = 1; `select {? = call myproc(?)}` = 2; markers in strings/quoted identifiers/comments = 0; unterminated string = 0.
- `driver_key_ansi_selects_ansi` (`sdk/src/config.rs`): driver key `SqlDialect=ansi` selects ANSI.
- `sql_dialect_parse_ansi_variants`: `ansi`, `ANSI`, `Ansi` parse to `SqlDialect::Ansi`; unknown values return `IM001`.
- `connection_override_ansi_selects_ansi_profile` (`sdk/src/odbc/connect.rs`): connection-string override `SqlDialect=ansi` selects ANSI.
- `dsn_override_ansi_applies`: DSN override `SqlDialect=ansi` selects ANSI.
- `connection_override_explicit_ansi_beats_dsn`: explicit connection-string override beats DSN.
- `unknown_dialect_ansi_like_is_im001_no_request`: `SqlDialect=ansi2` / `oracle` returns `IM001` and sends no sidecar request.
- `ansi_profile_exec_direct_prepare_wire_text` (`test-harness/tests/sql_normalization_seam.rs`): `SQLExecDirect`/`SQLExecDirectW` and `SQLPrepare`/`SQLPrepareW` send mapped text to the mock; `[col]`, `TOP`, `COUNT_BIG` unchanged; raw mode unchanged.
- `sql_native_sql_ansi_profile`: `SQLNativeSql` returns mapped text locally, no sidecar request; truncation returns `01004` and full mapped length; null input `HY009`; null output writes no text and succeeds; invalid CP_ACP `22018`.
- `sql_native_sql_w_ansi_profile`: `SQLNativeSqlW` returns mapped UTF-16 units, preserves lone surrogates, reports truncation in units.
- `sql_num_params_ansi_profile`: harness prepare counts match the ANSI marker rules.
- `sql_dialect_connection_override_ansi`: extends the stage-1 test to assert `{fn UCASE(x)}` maps to `UPPER(x)` and `[col]` stays unchanged; `select [?]` counts 1.
- `sql_dialect_driver_key_ansi`: driver key `SqlDialect=ansi` selects the ANSI profile end to end.
- `sql_dialect_dsn_override_ansi`: DSN override `SqlDialect=ansi` selects the ANSI profile end to end.
- `sidecar_guide_5b_ansi_profile_updated`: `docs/developer/sidecar-guide.md` section 5b contains the required profile table, ANSI scalar mapping table, pass-through list, and `SQLNumParams` rule (docs test or review check; coder edits the guide).

## Expected outcomes

| Scenario | Expected outcome |
| --- | --- |
| `ansi_date_literal` | `SELECT DATE '2020-01-31' FROM t` |
| `ansi_time_literal` | `SELECT TIME '23:59:58' FROM t` |
| `ansi_timestamp_literal` | `SELECT TIMESTAMP '2020-01-31 23:59:58.123' FROM t` |
| `ansi_typed_literal_optional_whitespace` | `SELECT DATE '2020-01-31' FROM t` |
| `ansi_outer_join_unwrapped` | outer join body without braces |
| `ansi_outer_join_optional_whitespace` | outer join body without braces |
| `ansi_outer_join_nested_escape_normalized` | `CAST(t2.id AS INTEGER)` inside the ON clause |
| `ansi_interval_*` (4 rows) | `INTERVAL '...' <qualifier>` |
| `ansi_ucase_to_upper`, `ansi_ucase_lowercase_name`, `ansi_scalar_space_before_paren_dropped` | `SELECT UPPER(name) FROM t` |
| `ansi_lcase_to_lower`, `ansi_lcase_mixed_case_whitespace` | `SELECT LOWER(name) FROM t` |
| `ansi_scalar_argument_whitespace_preserved` | `SELECT UPPER( name ) FROM t` |
| `ansi_curdate_to_current_date` | `SELECT CURRENT_DATE FROM t` |
| `ansi_curtime_to_current_time` | `SELECT CURRENT_TIME FROM t` |
| `ansi_now_to_current_timestamp` | `SELECT CURRENT_TIMESTAMP FROM t` |
| `ansi_current_date_empty_parens` | `SELECT CURRENT_DATE FROM t` |
| `ansi_current_time_empty_parens` | `SELECT CURRENT_TIME FROM t` |
| `ansi_current_timestamp_empty_parens` | `SELECT CURRENT_TIMESTAMP FROM t` |
| `ansi_current_time_precision_preserved` | `SELECT CURRENT_TIME(3) FROM t` |
| `ansi_current_timestamp_precision_preserved` | `SELECT CURRENT_TIMESTAMP(6) FROM t` |
| `ansi_ifnull_to_coalesce` | `SELECT COALESCE(a, 0) FROM t` |
| `ansi_log_to_ln` | `SELECT LN(x) FROM t` |
| `ansi_user_niladic`, `ansi_user_whitespace_args_niladic` | `SELECT USER FROM t` |
| `ansi_cast_identity` | `SELECT CAST(x AS INTEGER) FROM t` |
| `ansi_identity_*` (18 rows) | escape removed, canonical uppercase name, arguments preserved |
| `ansi_pass_*` (34 rows) | unchanged byte-for-byte |
| `ansi_convert_sql_*` (21 rows) | `CAST(c AS <ANSI type>)` per map |
| `ansi_convert_mixed_case_whitespace` | `SELECT CAST(x AS INTEGER) FROM t` |
| `ansi_convert_whitespace_trimmed` | `SELECT CAST(x AS INTEGER) FROM t` |
| `ansi_convert_expression_with_comma` | `SELECT CAST(COALESCE(a, b) AS INTEGER) FROM t` |
| `ansi_convert_marker_preserved` | `SELECT CAST(? AS INTEGER) FROM t` |
| `ansi_convert_nested_scalar` | `SELECT CAST(UPPER(name) AS VARCHAR) FROM t` |
| `ansi_convert_nested_datetime` | `SELECT CAST(DATE '2020-01-31' AS DATE) FROM t` |
| `ansi_convert_*_passthrough` (7 rows) | unchanged byte-for-byte |
| `ansi_nested_scalar_functions` | `SELECT UPPER(LOWER(name)) FROM t` |
| `ansi_nested_convert_in_scalar` | `SELECT UPPER(CAST(name AS VARCHAR)) FROM t` |
| `ansi_known_function_with_unknown_nested_escape` | `SELECT UPPER({fn GETDATE()}) FROM t` |
| `ansi_marker_in_scalar` | `SELECT UPPER(?) FROM t` |
| `ansi_non_ascii_scalar_argument` | `SELECT UPPER(café) FROM t` |
| `ansi_bracket_*_unchanged` (4 rows) | unchanged byte-for-byte |
| `ansi_bracket_with_escape_rewritten` | `SELECT [UPPER(x)] FROM [t]` |
| `ansi_top_unchanged`, `ansi_count_big_unchanged` | unchanged byte-for-byte |
| `ansi_tsql_compose_no_rewrite` | `SELECT TOP 2 UPPER(name) FROM [t]` |
| `ansi_guid_escape_unchanged`, `ansi_call_*`, `ansi_like_escape_unchanged` | unchanged byte-for-byte |
| `ansi_unknown_*`, `ansi_malformed_*`, `ansi_unterminated_*`, `ansi_*_comment_unchanged`, `ansi_escape_inside_*`, `ansi_doubled_quote_*`, `ansi_signed_interval_unchanged` | unchanged byte-for-byte |
| `ansi_*_idempotent` (14 `ansi_cases`) | `normalize_ansi(expected) == expected` |
| `wide_ansi_*` (5 rows) | expected units; lone surrogate preserved; idempotent |
| `ansi_profile_matches_golden_json` | all `ansi` rows pass |
| `ansi_profile_equals_expected_idempotence` | second pass equals first |
| `ansi_profile_negative_cases` | all negative rows unchanged |
| `ansi_profile_pass_through_cases` | all pass-through rows unchanged |
| `ansi_profile_no_tsql_rewrites` | `[col]`, `TOP`, `COUNT_BIG` unchanged |
| `ansi_profile_bracket_context_g1_9` | brackets unchanged; inner escape rewrites |
| `ansi_depth_cap_64` | 64 `UPPER(` + `{fn UCASE(x)}` + 64 `)`; raw unchanged |
| `ansi_profile_strict_decode_both_modes` | `SQL_ERROR`/`22018` in both modes |
| `ansi_profile_cp_acp_non_ascii_roundtrip` | round-trip and rewrite succeed |
| `ansi_profile_wide_lone_surrogate_preserved` | lone surrogate preserved |
| `ansi_profile_unknown_function_passthrough` | unknown span unchanged |
| `postgres_profile_stays_pass_through` | postgres outputs unchanged |
| `tsql_profile_matches_golden_json` | existing T-SQL golden rows unchanged |
| `sql_num_params_ansi_marker_counting` | counts per ANSI marker rule |
| `driver_key_ansi_selects_ansi`, `sql_dialect_parse_ansi_variants` | `SqlDialect::Ansi`; unknown `IM001` |
| `connection_override_ansi_selects_ansi_profile`, `dsn_override_ansi_applies`, `connection_override_explicit_ansi_beats_dsn` | ANSI selected with override precedence |
| `unknown_dialect_ansi_like_is_im001_no_request` | `IM001`, no sidecar request |
| `ansi_profile_exec_direct_prepare_wire_text` | mapped text on wire; raw unchanged |
| `sql_native_sql_ansi_profile` | mapped text; `01004` truncation; null input `HY009`; null output succeeds; `22018` |
| `sql_native_sql_w_ansi_profile` | mapped units; lone surrogate preserved; truncation units |
| `sql_num_params_ansi_profile` | harness counts match marker rule |
| `sql_dialect_connection_override_ansi`, `sql_dialect_driver_key_ansi`, `sql_dialect_dsn_override_ansi` | ANSI profile end to end |
| `sidecar_guide_5b_ansi_profile_updated` | section 5b contains required tables and rules |

## Replay plan

No Driver Manager replay and no capture replay for this task: every scenario
is host-local (Rust unit, config, connect, parameters, test-harness seam, or
docs) and none is a `ScenarioDefinition` or `REQUIRED_SCENARIOS` entry. Each
scenario is classified `portability = host-local` (no sidecar dialect
dependency; the mock sidecar only checks wire text) and `replay = not
applicable`; no scenario is `PENDING_REPLAY`. Every scenario listed in
Scenarios has outcome `pass` against its expected outcome above (the fixture
commit itself is inert for the new key; the coder makes the ANSI scenarios
green when implementing the profile).

| Scenario group | Classification | Outcome |
| --- | --- | --- |
| All `ansi.cases` golden rows | host-local unit | pass (`ansi_profile_matches_golden_json`) |
| All `ansi.ansi_cases` idempotence rows | host-local unit | pass |
| All `ansi.wide_cases` rows | host-local unit | pass |
| Negative/pass-through/bracket/depth/encoding unit rows | host-local unit | pass |
| Parameters unit rows | host-local unit | pass |
| Config/connect dialect rows | host-local unit | pass |
| Harness wire/SQLNativeSql/SQLNumParams rows | host-local harness (mock sidecar) | pass |
| Docs section 5b row | host-local docs check | pass after coder doc edit |

## Conflicts and pending

- `postgres` stays stage-1 pass-through in this task. ADR 0022 decision 2
  lists the shared ODBC escape rewrite for `postgres`; it is deferred to a
  follow-up task, so postgres golden rows and behavior are unchanged here.
- `{fn NAME(...)}` with an unknown function name passes the whole escape
  through unchanged in the ANSI profile (including nested escapes), while the
  existing T-SQL profile unwraps a generic `{fn}` call. This is an intentional
  ANSI-profile difference; the T-SQL output and golden rows are unchanged.
- Recognized Appendix E functions with no ANSI equivalent stay as `{fn ...}`
  text (whole span unchanged, including name case and whitespace); this is
  required so the sidecar can resolve the ODBC escape and matches the
  "pass-through" list.
- `docs/developer/sidecar-guide.md` section 5b is updated by the coder, not by
  this fixture commit.
- The stage-1 `ansi_profile_passes_through` unit test asserts the old
  pass-through behavior and must be replaced by the coder with the golden
  test; no golden entry or capture conflict exists.
- No SQL Server capture is involved; no `docs/archive/deferred.md` change and no
  `PENDING_REPLAY` entry are required.
