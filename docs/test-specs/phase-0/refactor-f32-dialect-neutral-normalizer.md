# F32 dialect-neutral host SQL normalizer (Phase 0)

- Task: `refactor-f32-dialect-neutral-normalizer`
- Domain: SQL normalization host golden fixture; no ODBC entrypoint behavior changes
- ADR: `docs/adr/0043-dialect-neutral-sql-normalizer.md` (decision 5 test corpus)
- Owner decision 2026-12-27 (agreed-findings F32): the host normalizer is dialect-neutral. It tokenizes the query and unescapes ODBC escape sequences only. It removes T-SQL `TOP`, `COUNT_BIG`, and bracket-identifier rewrites and removes Appendix E function renames and `{fn CONVERT(...)}` -> `CAST(...)` rewrites. `{fn name(args)}` unwraps to `name(args)` with the function name unchanged. Positive tests use ANSI standard SQL (`OFFSET M ROWS FETCH FIRST N ROWS ONLY`); negative tests assert non-ANSI syntax (`LIMIT N OFFSET M`, `TOP N`, `COUNT_BIG`, `[ident]`) passes through unchanged.

## Reference digest (verbatim)

The three source pages are topic sections of the ODBC Programmer's Reference, not function reference entrypoint pages. They contain no **Returns** table and no **SQLSTATE** table. The verbatim source text for the applicable rules follows; the note about Returns/SQLSTATE is the only non-verbatim annotation.

### Escape Sequences in ODBC

Source: `https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/escape-sequences-in-odbc?view=sql-server-ver17`

> A number of language features, such as outer joins and scalar function calls, are commonly implemented by DBMSs. However, the syntaxes for these features tend to be DBMS-specific, even when standard syntaxes are defined by the various standards bodies. Because of this, ODBC defines escape sequences that contain standard syntaxes for the following language features:
>
> - Date, time, timestamp, and datetime interval literals
> - Scalar functions such as numeric, string, and data type conversion functions
> - LIKE predicate escape character
> - Outer joins
> - Procedure calls
>
> The escape sequence used by ODBC is as follows:
>
> ```
> (extension)
> ```
>
> ## Remarks
>
> The escape sequence is recognized and parsed by drivers, which replace the escape sequences with DBMS-specific grammar. For more information about escape sequence syntax, see [ODBC Escape Sequences](../appendixes/odbc-escape-sequences) in Appendix C: SQL Grammar.
>
> Note
>
> In ODBC 2.*x*, this was the standard syntax of the escape sequence: **--(\*vendor(***vendor-name***), product(***product-name***)***extension***\*)--**
>
> In addition to this syntax, a shorthand syntax was defined of the form: **{***extension***}**
>
> In ODBC 3.*x*, the long form of the escape sequence has been deprecated, and the shorthand form is used exclusively.
>
> Because the escape sequences are mapped by the driver to DBMS-specific syntaxes, an application can use either the escape sequence or DBMS-specific syntax. However, applications that use the DBMS-specific syntax will not be interoperable. When using the escape sequence, applications should make sure that the SQL\_ATTR\_NOSCAN statement attribute is turned off, which it is by default. Otherwise, the escape sequence will be sent directly to the data source, where it will generally cause a syntax error.
>
> Drivers support only those escape sequences that they can map to underlying language features. For example, if the data source does not support outer joins, neither will the driver. To determine which escape sequences are supported, an application calls **SQLGetTypeInfo** and **SQLGetInfo**. For more information, see the next section, [Date, Time, and Timestamp Literals](date-time-and-timestamp-literals).
>
> This section contains the following topics.
>
> - [Date, Time, and Timestamp Literals](date-time-and-timestamp-literals)
> - [Scalar Function Calls](scalar-function-calls)
> - [LIKE Predicate Escape Character](like-predicate-escape-character)
> - [Outer Joins](outer-joins)
> - [Procedure Calls](procedure-calls)
>
> **Returns:** none (topic page; no return-value table).
> **SQLSTATE:** none (topic page; no SQLSTATE table).

### Scalar Function Calls

Source: `https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scalar-function-calls?view=sql-server-ver17`

> Scalar functions return a value for each row. For example, the absolute value scalar function takes a numeric column as an argument and returns the absolute value of each value in the column. The escape sequence for calling a scalar function is
>
> **{fn***scalar-function***}**
>
> where *scalar-function* is one of the functions listed in [Appendix E: Scalar Functions](../appendixes/appendix-e-scalar-functions). For more information about the scalar function escape sequence, see [Scalar Function Escape Sequence](../appendixes/scalar-function-escape-sequence) in Appendix C: SQL Grammar.
>
> For example, the following SQL statements create the same result set of uppercase customer names. The first statement uses the escape-sequence syntax. The second statement uses the native syntax for Ingres for OS/2 and is not interoperable.
>
> ```
> SELECT {fn UCASE(Name)} FROM Customers
>
> SELECT uppercase(Name) FROM Customers
> ```
>
> An application can mix calls to scalar functions that use native syntax and calls to scalar functions that use ODBC syntax. For example, assume that names in the Employee table are stored as a last name, a comma, and a first name. The following SQL statement creates a result set of last names of employees in the Employee table. The statement uses the ODBC scalar function **SUBSTRING** and the SQL Server scalar function **CHARINDEX** and will execute correctly only on SQL Server.
>
> ```
> SELECT {fn SUBSTRING(Name, 1, CHARINDEX(',', Name) - 1)} FROM Customers
> ```
>
> For maximum interoperability, applications should use the **CONVERT** scalar function to make sure that the output of a scalar function is the required type. The **CONVERT** function converts data from one SQL data type to the specified SQL data type. The syntax of the **CONVERT** function is
>
> **CONVERT(***value\_exp***,***data\_type***)**
>
> where *value\_exp* is a column name, the result of another scalar function, or a literal value, and *data\_type* is a keyword that matches the **#define** name that is used by a SQL data type identifier as defined in [Appendix D: Data Types](../appendixes/appendix-d-data-types). For example, the following SQL statement uses the **CONVERT** function to make sure that the output of the **CURDATE** function is a date, instead of a timestamp or character data:
>
> ```
> INSERT INTO Orders (OrderID, CustID, OpenDate, SalesPerson, Status)
>    VALUES (?, ?, {fn CONVERT({fn CURDATE()}, SQL_DATE)}, ?, ?)
> ```
>
> To determine which scalar functions are supported by a data source, an application calls **SQLGetInfo** with the SQL\_CONVERT\_FUNCTIONS, SQL\_NUMERIC\_FUNCTIONS, SQL\_STRING\_FUNCTIONS, SQL\_SYSTEM\_FUNCTIONS, and SQL\_TIMEDATE\_FUNCTIONS options. To determine which conversion operations are supported by the **CONVERT** function, an application calls **SQLGetInfo** with any of the options that start with SQL\_CONVERT.
>
> **Returns:** none (topic page; no return-value table).
> **SQLSTATE:** none (topic page; no SQLSTATE table).

### Interval Literal Syntax

Source: `https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literal-syntax?view=sql-server-ver17`

> The following syntax is used for interval literals in ODBC.
>
> *interval-literal ::= INTERVAL* [+*|*-] *interval-string interval-qualifier*
>
> *interval-string* ::= *quote* { *year-month-literal* | *day-time-literal* } *quote*
>
> *year-month-literal* ::= *years-value* | [*years-value* -] *months-value*
>
> *day-time-literal* ::= *day-time-interval* | *time-interval*
>
> *day-time-interval* ::= *days-value* [*hours-value* [:*minutes-value*[:*seconds-value*]]]
>
> *time-interval* ::= *hours-value* [:*minutes-value* [:*seconds-value* ] ]
>
> | *minutes-value* [:*seconds-value* ]
>
> | *seconds-value*
>
> *years-value* ::= *datetime-value*
>
> *months-value* ::= *datetime-value*
>
> *days-value* ::= *datetime-value*
>
> *hours-value* ::= *datetime-value*
>
> *minutes-value* ::= *datetime-value*
>
> *seconds-value* ::= *seconds-integer-value* [.[*seconds-fraction*] ]
>
> *seconds-integer-value* ::= *unsigned-integer*
>
> *seconds-fraction* ::= *unsigned-integer*
>
> *datetime-value* ::= *unsigned-integer*
>
> *interval-qualifier* ::= *start-field* TO *end-field* | *single-datetime-field*
>
> *start-field* ::= *non-second-datetime-field* [(*interval-leading-field-precision* )]
>
> *end-field* ::= *non-second-datetime-field* | SECOND[(*interval-fractional-seconds-precision*)]
>
> *single-datetime-field* ::= *non-second-datetime-field* [(*interval-leading-field-precision*)] | SECOND[(*interval-leading-field-precision* [, (*interval-fractional-seconds-precision*)]
>
> *datetime-field* ::= *non-second-datetime-field* | SECOND
>
> *non-second-datetime-field* ::= YEAR | MONTH | DAY | HOUR | MINUTE
>
> *interval-fractional-seconds-precision* ::= *unsigned-integer*
>
> *interval-leading-precision* ::= *unsigned-integer*
>
> *quote* ::= '
>
> *unsigned-integer* ::= *digit...*
>
> **Returns:** none (topic page; no return-value table).
> **SQLSTATE:** none (topic page; no SQLSTATE table).

## Fixture contract

`test-data/expected/sql-normalization.json` is the normalizer's own hand-authored golden fixture, not an ODBC conformance capture baseline. This fixture commit revises it as follows:

- `engine` is unchanged scanner-only golden (22 `cases`, 3 `ansi_cases`, 3 `wide_cases`), including bracket-rewrite scanner tests. Production profiles set `bracket_identifiers: false`.
- `mappings` is dialect-neutral: typed literals, outer joins, signed and unsigned intervals, generic `{fn}` unwrapping (name unchanged, whitespace rules), malformed/pass-through escapes, all 21 `CONVERT` SQL type keywords unchanged, T-SQL/ANSI negative pass-through, and wide cases.
- `passthrough` is dialect-neutral: ANSI positive `OFFSET`/`FETCH` accepted unchanged; non-ANSI `LIMIT`/`TOP`/`COUNT_BIG`/bracket identifiers pass through unchanged; `{call}`, `{? = call}`, `{escape}`, `{guid}`, unknown/malformed escapes unchanged.
- `ansi` is the full dialect-neutral ANSI-profile golden: every Appendix E scalar function still unwraps to its own name and arguments, `CONVERT` and unknown types unwrap without arity/type validation, malformed recognized escapes stay verbatim, nested recognized escapes inside unknown spans unescape, `{call}`/`{escape}`/`{guid}` pass through, signs preserved, idempotence rows, wide lone-surrogate rows.
- `fixtures.pairs` keeps 44 pairs (9 `golden`, 23 `replay`, 12 `direct-query`). Bracket aliases stay bracketed; `top` and `convert` fragments stay raw/normalized without rewrites; `direct-query.created_at_count_projection` normalized equals raw (special case removed).
- `tools/client-simulator/power-bi/direct-query/direct-query-cases.json` is rekeyed to the same lowercase normalized text (`sum(convert("quantity", sql_float))`, `select top 501 ...`, `select top 1000001 ...`, `convert(count(distinct("customer_id")), sql_float)`). Its 12 fragments each match exactly one `fixtures.pairs` normalized value and are fixed points.
- Exact-text consumers in `sdk/src/odbc/sql_normalize/`, `test-harness/src/bin/mock_sidecar/`, and `test-harness/tests/` are rekeyed by the coder to the dialect-neutral outputs; no `sdk/` code is changed in this fixture commit.

## Scenarios

- S1 typed date/time/timestamp literals: `{d}`, `{t}`, `{ts}` unwrap to `DATE`, `TIME`, `TIMESTAMP` with leading/trailing whitespace dropped. (`mappings.date_literal`, `mappings.time_literal`, `mappings.timestamp_literal`, `mappings.typed_literal_optional_whitespace`, `ansi.ansi_date_literal`, `ansi.ansi_time_literal`, `ansi.ansi_timestamp_literal`, `ansi.ansi_typed_literal_optional_whitespace`)
- S2 interval literals: unsigned and signed intervals unwrap to `INTERVAL`, sign preserved (`{interval -'1' DAY}` -> `INTERVAL -'1' DAY`); malformed interval stays verbatim. (`mappings.interval_*`, `ansi.ansi_interval_*`, `ansi.ansi_signed_interval_normalized`, `ansi.ansi_interval_negative_sign`, `ansi.ansi_interval_positive_sign`)
- S3 outer joins: `{oj ...}` unwraps trimmed body and recursively normalizes nested escapes. (`mappings.outer_join_*`, `ansi.ansi_outer_join_*`)
- S4 scalar function unwrap: `{fn name(args)}` -> `name(args)` with name unchanged (no Appendix E renames), optional whitespace after `fn` dropped, whitespace before `(` and inside args preserved, nested recognized escapes recursively unwrapped, markers/non-ASCII/lone surrogates preserved, unknown names unwrap. (`mappings.generic_scalar_function_*`, `mappings.fn_*`, `ansi.ansi_ucase_unwrapped`, `ansi.ansi_lcase_unwrapped`, `ansi.ansi_ucase_lowercase_name_unwrapped`, `ansi.ansi_lcase_mixed_case_whitespace_unwrapped`, `ansi.ansi_scalar_space_before_paren_preserved`, `ansi.ansi_scalar_argument_whitespace_preserved`, `ansi.ansi_curdate_unwrapped`, `ansi.ansi_curtime_unwrapped`, `ansi.ansi_now_unwrapped`, `ansi.ansi_current_date_empty_parens_preserved`, `ansi.ansi_current_time_empty_parens_preserved`, `ansi.ansi_current_timestamp_empty_parens_preserved`, `ansi.ansi_current_time_precision_preserved`, `ansi.ansi_current_timestamp_precision_preserved`, `ansi.ansi_ifnull_unwrapped`, `ansi.ansi_log_unwrapped`, `ansi.ansi_user_niladic`, `ansi.ansi_user_whitespace_args_niladic`, `ansi.ansi_cast_identity`, `ansi.ansi_identity_*`, `ansi.ansi_pass_*`, `ansi.ansi_pass_preserves_name_case`, `ansi.ansi_pass_preserves_whitespace`, `ansi.ansi_convert_*`, `ansi.ansi_nested_scalar_functions`, `ansi.ansi_nested_convert_in_scalar`, `ansi.ansi_marker_in_scalar`, `ansi.ansi_non_ascii_scalar_argument`, `ansi.ansi_unknown_function_unwrapped`, `ansi.ansi_unknown_function_nested_unwrapped`)
- S5 no arity/type validation: `{fn CONVERT(c)}` and `{fn CONVERT(c, SQL_INTEGER, 1)}` unwrap; unknown/standard `SQL_*` type keywords stay unchanged as data; function name starts ASCII letter or `_`, no bare numeric name. (`mappings.fn_convert_integer`, `mappings.fn_convert_missing_arg`, `mappings.fn_convert_mixed_case_and_whitespace`, `mappings.fn_convert_expression_with_arguments`, `mappings.fn_convert_marker_preserved`, `mappings.fn_leading_underscore`, `mappings.convert_sql_*`, `mappings.convert_unknown_sql_type_unwrapped`, `mappings.fn_empty_args_space_preserved`, `ansi.ansi_convert_missing_arg_unwrapped`, `ansi.ansi_convert_extra_arg_unwrapped`, `ansi.ansi_convert_unknown_type_unwrapped`, `ansi.ansi_convert_sql_tinyint_unwrapped`, `ansi.ansi_convert_sql_guid_unwrapped`, `ansi.ansi_convert_sql_interval_*`)
- S6 malformed and unknown escapes: recognized keyword with malformed body emits whole span verbatim with no inner unescape; unknown brace span is ordinary text and nested recognized escape still unescapes; unterminated escape stays verbatim; malformed `{fn 123(x)}`, `{fn UCASE(x) y}`, `{fn UCASE}`, `{fn (x)}`, `{fn}`, `{fn 123({fn UCASE(x)})}`, `{d {fn UCASE(x)}}` stay verbatim. (`mappings.fn_malformed_*`, `mappings.malformed_*`, `mappings.unknown_escape_*`, `mappings.unterminated_escape`, `ansi.ansi_malformed_*`, `ansi.ansi_unknown_escape_*`, `ansi.ansi_unterminated_escape_unchanged`)
- S7 pass-through escapes: `{call}`, `{? = call}`, `{escape}`, `{guid}` pass through unchanged, including nested recognized escapes inside `{call}` and markers. (`mappings.call_*`, `mappings.like_escape_unchanged`, `mappings.guid_escape_unchanged`, `ansi.ansi_call_*`, `ansi.ansi_guid_escape_unchanged`, `ansi.ansi_like_escape_unchanged`, `passthrough.call_*`, `passthrough.assignment_call_unchanged`, `passthrough.escape_sequence_like_unchanged`, `passthrough.guid_escape_unchanged`)
- S8 removed T-SQL/Appendix E rewrites: `TOP`, `COUNT_BIG`, bracket identifiers pass through unchanged; no `UCASE` -> `UPPER` or `CONVERT` -> `CAST`. (`mappings.top_*`, `mappings.bracket_*`, `mappings.count_big_*`, `ansi.ansi_top_unchanged`, `ansi.ansi_count_big_unchanged`, `ansi.ansi_bracket_*`, `ansi.ansi_tsql_compose_no_rewrite`)
- S9 ANSI standard SQL positive vs non-ANSI negative: `OFFSET ... FETCH FIRST ... ROWS ONLY` accepted unchanged; `LIMIT ... OFFSET`, `TOP N`, `COUNT_BIG`, bracketed identifiers unchanged. (`mappings.ansi_offset_fetch_passthrough`, `mappings.limit_offset_passthrough`, `mappings.top_*`, `mappings.count_big_*`, `mappings.bracket_identifier_passthrough`, `passthrough.ansi_offset_fetch_positive`, `passthrough.limit_offset_negative`, `passthrough.top_negative`, `passthrough.count_big_negative`, `passthrough.bracket_*`, `ansi.ansi_limit_offset_unchanged`, `ansi.ansi_offset_fetch_positive`)
- S10 protected contexts and bracket ordinary text: string literals, doubled quotes, double-quoted identifiers, line/block/nested comments preserve text and markers; brackets are ordinary text so escapes inside `[...]` unescape while brackets stay; `?` markers preserved. (`mappings.escape_inside_*`, `mappings.protected_words_*`, `mappings.go_inside_block_comment_unchanged`, `mappings.three_part_name_unchanged`, `mappings.plus_concatenation_unchanged`, `mappings.bare_set_*`, `mappings.set_transaction_*`, `mappings.unrecognized_option_clause_unchanged`, `ansi.ansi_escape_inside_*`, `ansi.ansi_nested_block_comment_unchanged`, `ansi.ansi_bracket_with_escape_rewritten`, `ansi.ansi_doubled_quote_string_literal_unchanged`, `passthrough.double_dash_comment_markers_unchanged`, `passthrough.block_comment_markers_unchanged`, `passthrough.quoted_identifier_unchanged`)
- S11 idempotence: every expected output in `mappings`, `passthrough`, `ansi`, and `fixtures.pairs` is a fixed point; explicit idempotence rows cover `UCASE`, `LCASE`, `CAST`, `DATE`, unsigned and signed `INTERVAL`, outer join, `CURRENT_TIMESTAMP()`, `{call}`, `UCASE (name)`, brackets, `SOUNDEX(name)`, `CONVERT(c, SQL_INTEGER)`, `TOP 5`, `OFFSET ... FETCH`, non-ASCII `UCASE(café)`, unknown `{foo bar}`. (`mappings.ansi_cases`, `ansi.ansi_cases`, `mappings.wide_cases`, `ansi.wide_cases`, `passthrough.wide_cases`)
- S12 escape recursion depth cap: recursive escapes normalize only to `MAX_ESCAPE_DEPTH` = 64; the 65th nested `{fn UCASE(x)}` remains verbatim. This is a host unit scenario, not a golden JSON row, because the depth-cap output is intentionally not idempotent. (`sdk` `depth_cap_64`, `ansi_depth_cap_64`; coder rekeys `ansi_depth_cap_64` from `UPPER(` to `UCASE(`)
- S13 wide/ANSI encoding: lone surrogates preserved in mapped text, scalar unwrap, `CONVERT` unwrap, `GETDATE()` unwrap, `{call}` pass-through, and bracket text; ANSI `CP_ACP` non-ASCII round-trips strictly. (`mappings.wide_cases`, `passthrough.wide_cases`, `ansi.wide_cases`, `engine.ansi_cp_acp_roundtrip_non_ascii`; host `ansi_profile_cp_acp_non_ascii_roundtrip` rekey)
- S14 engine scanner golden unchanged: scanner-only cases include bracket/marker/literal/comment/subscript behavior and remain green. (`engine.cases`, `engine.ansi_cases`, `engine.wide_cases`)
- S15 Power BI corpus replay: `fixtures.pairs` 44 pairs, direct-query 12 fragments, and `power-bi-import.json` SQL replay through the host normalizer; each direct-query fragment matches exactly one pair normalized value and is a fixed point; `direct-query.created_at_count_projection` normalized equals raw and the mock special case plus `normalizer_matches` flag are removed by coder. (`fixtures.pairs`, `tools/client-simulator/power-bi/direct-query/direct-query-cases.json`, host `power_bi_corpus_replay`, mock `direct_query_*` tests)
- S16 exact-text consumer rekey (coder follow-through): `sdk/src/odbc/sql_normalize/mod.rs` golden/profile tests (`tsql_profile_matches_golden_json`, `ansi_profile_*`, `sidecar_guide_5b_ansi_profile_updated`), `mappings.rs` tests, `info.rs`, `parameters.rs`, harness seam/passthrough tests, mock sidecar `mod.rs`/`statement.rs`, ABI tests, samples, and docs `sidecar-guide`/`conformance-matrix` updated to new outputs; host `SQLNativeSql` still returns normalized text and never `22007` for malformed escapes; raw opt-out still skips normalization. (no driver code change in this fixture commit)

## Expected outcomes table

| Scenario | Expected outcome | Classification |
|---|---|---|
| S1-S10 | Exact golden row equality after coder implements ADR 0043; fixture commit is red on current profile-specific normalizer; malformed/negative/idempotence rows match JSON | golden list (host-local) |
| S11 | `idempotence_golden` and explicit idempotence rows green after coder; no `PENDING_REPLAY` | golden list (host-local) |
| S12 | `depth_cap_64` green; `ansi_depth_cap_64` red until coder rekeys to `UCASE(` | auto-pending call (host unit test) |
| S13 | Wide golden rows green; `ansi_profile_cp_acp_non_ascii_roundtrip` rekeyed and green | golden list (host-local) |
| S14 | Engine golden rows green now (unchanged fixture) | golden list (host-local) |
| S15 | 44 pairs, 12 direct-query fragments, Power BI corpus replay green after coder; fixture commit red on old normalizer for the 8 changed pairs/fragments | golden list (host-local) |
| S16 | Consumer tests green after coder rekeys; no host behavior expectation changes | auto-pending call (consumer rekey) |

No scenario is an ODBC entrypoint conformance scenario. All scenarios are `replay = not applicable` and `portability = host-local`; none produces a `PENDING_REPLAY` entry and no `REQUIRED_SCENARIOS` or `ScenarioDefinition` row is added or removed.

## Replay plan

- Capture: none. This is a host-only golden fixture; no SQL Server capture, no `test-data/expected/function-baselines.json` or `query-baselines.json` or CSV change, and no capture-derived PENDING_REPLAY entry.
- Fixture commit state: `engine` golden and JSON parse are green immediately. `mappings`/`passthrough`/`ansi`/`fixtures.pairs` rows that encode the new dialect-neutral output are red against the current profile-specific implementation (and against old exact-text tests). This is expected for a test-first fixture commit; coder rekeys implementation/tests to make them green.
- Commands after coder implementation (PowerShell 7, `--test-threads=1`):
  - `cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1`
  - `cargo test -q -p flex-odbc-test-harness --test sql_normalization_seam -- --test-threads=1`
  - `cargo test -q -p flex-odbc-test-harness --test sql_normalization_passthrough -- --test-threads=1`
  - mock sidecar binary tests covering `fixtures.pairs`, `direct-query-cases.json`, and `power_bi_corpus_replay`
- Per-scenario outcome in replay plan: S1-S11, S13-S16 are host golden/consumer scenarios, red at fixture commit until coder updates implementation and exact-text tests, then green; S12 depth cap stays host unit test (`depth_cap_64` green; `ansi_depth_cap_64` pending coder rekey); S14 is green now. Every flex/portable scenario is a golden list entry; there are no `PENDING_REPLAY` entries to add or remove, and no auto-pending driver call scenario.
- Expected-outcome assertions: exact string equality against `test-data/expected/sql-normalization.json`; idempotence of every `expected` value; raw lone-surrogate UTF-16 unit equality; strict ANSI `CP_ACP` round-trip; direct-query fragment equals exactly one pair `normalized` and is a fixed point. No `step_matches`, no trace call counts, no row-shape assertions added here.

## Conflicts and deferred items

- Reference vs owner decision: Microsoft's escape-sequence page says drivers parse escape sequences and replace them with DBMS-specific grammar, and the scalar-function page says applications call `SQLGetInfo` to learn supported functions and use `CONVERT(value_exp, data_type)`. The owner decision 2026-12-27 intentionally narrows the host to tokenization plus escape unescaping: function names stay unchanged, `CONVERT` type keywords stay sidecar-owned, and no Appendix E renames or `CAST` rewrite occur. This is a documented deliberate deviation from the reference, not a capture contradiction; it stays in the spec and fixture, not as a host `PENDING_REPLAY` entry.
- The old profile-specific expectations in `docs/test-specs/phase-0/sql-normalization.md`, the phase-11 ANSI-profile spec, and `sdk/src/odbc/sql_normalize/` tests are superseded for F32 by ADR 0043 and this fixture; coder updates code-side tests and sidecar-guide/conformance-matrix documentation as listed in ADR decision 5. No `docs/deferred/open.md` entry is required for this owner decision unless the architect chooses to record the reference deviation there.
- `engine` golden intentionally keeps bracket-scanner rewrite rows (`SELECT [col]` -> `SELECT "col"`) as scanner-only golden; production normalizer profiles set `bracket_identifiers: false`, so no contradiction with F32 output.
- `direct-query.created_at_count_projection` normalized is now identical to raw (`select top 1000001 "created_at", count(`); mock special-case logic and the `normalizer_matches` flag are removed by the coder per ADR 0043 decision 5. The 12 direct-query fragments in `direct-query-cases.json` stay lowercase and match exactly one pair `normalized` value.
- No ODBC entrypoint `Returns`/`SQLSTATE` table applies to this host normalizer fixture; malformed escapes never produce `22007`, and `SQLNativeSql` returns normalized text (existing host invariant asserted by coder tests).
