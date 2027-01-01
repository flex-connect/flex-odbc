# 0043 — Dialect-neutral host SQL normalizer

- **Status:** Proposed (owner direction 2026-12-27; owner decision 2026-12-30
  removes `ScanRules` and the bracket-identifier scanner; owner approval of
  this ADR pending)
- **Implementation:** implemented — `sdk/src/odbc/sql_normalize/`
- **Date:** 2026-12-29
- **Deciders:** project owner (direction, 2026-12-27), task architect (design)
- **Related:** ADR 0022 (SQL normalization seam; decision 2 superseded here),
  ADR 0017 (host SQL normalization), `docs/architecture/agreed-findings.md`
  F32, `docs/developer/sidecar-guide.md` §5b,
  `sdk/src/odbc/sql_normalize/`
- **Supersedes:** ADR 0022 decision 2 (input dialect profiles), decision 1's
  strict ANSI/non-ODBC target and escape-mapping parts, and the
  dialect-specific rewrite parts of decisions 7, 8, and 9. The seam
  (decisions 3-5), the `supports_raw_sql` opt-out, and the `SqlDialect` key
  carry forward; decision 6's removal criterion is amended by decision 6
  below.
- **Wire impact:** no proto field, capability bit, or `PROTOCOL_VERSION`
  change. The normalized SQL payload changes for every default connection (see
  Consequences). `HelloResponse.supports_raw_sql = 17` and the `SqlDialect`
  driver key stay.
- **Grill:** required — [notes](grill-notes/0043-dialect-neutral-sql-normalizer-grill-notes.md)

## Context

ADR 0022 made the host normalize SQL before the wire with a `SqlDialect`
profile (`tsql` default, `postgres`, `ansi`). The `tsql` profile rewrites
bracketed identifiers, `SELECT TOP n` to `FETCH FIRST n ROWS ONLY`,
`COUNT_BIG` to `CAST(COUNT(...) AS BIGINT)`, and `{fn CONVERT(...)}` to
`CAST(...)`, and unwraps `{fn name(args)}` to `name(args)` without renaming
the function. The `ansi` profile applies Appendix E renames (`UCASE` to
`UPPER`, `LCASE` to `LOWER`, `LOG` to `LN`, `CURDATE` to `CURRENT_DATE`,
`CURTIME` to `CURRENT_TIME`, `NOW` to `CURRENT_TIMESTAMP`, `IFNULL` to
`COALESCE`) and `{fn CONVERT(...)}` to `CAST(...)`.

F32 (`docs/architecture/agreed-findings.md`) records that the default `tsql`
profile leaves ODBC scalar function names for the sidecar: `{fn UCASE(x)}`
reaches the sidecar as `UCASE(x)`. A sidecar for a non-ODBC backend must know
ODBC function names unless the DSN sets `SqlDialect=ansi` or the sidecar opts
out with `supports_raw_sql`.

The owner decided on 2026-12-27 that the host normalizer is dialect-neutral:
tokenize the query and unescape ODBC escape sequences only. Remove the
dialect-specific parser and rewrites (T-SQL `TOP`, `COUNT_BIG`, bracket
identifiers) and do not rewrite function names (no Appendix E renames, no
`{fn CONVERT(...)}` to `CAST(...)`; `{fn name(args)}` unwraps to
`name(args)`). Positive tests use ANSI standard SQL (for example
`OFFSET M ROWS FETCH FIRST N ROWS ONLY`); negative tests assert non-ANSI
syntax (`LIMIT N OFFSET M`, `TOP N`) passes through unchanged.

The ODBC reference says drivers replace escape sequences with DBMS-specific
grammar and translate ODBC scalar function names to the data source's native
names
(https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/escape-sequences-in-odbc?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scalar-function-calls?view=sql-server-ver17).
The owner decision deliberately deviates: the host leaves ODBC scalar
function names to the sidecar, which owns the data source's native names.

## Decision

### 1. One dialect-neutral normalizer for every `SqlDialect` value

`Normalizer::for_dialect` returns the same profile for `Tsql`, `Postgres`, and
`Ansi`: one ODBC escape rewrite.
`Normalizer::name()` returns the configured `SqlDialect` key name (`"tsql"`,
`"postgres"`, `"ansi"`) as a configuration label; it does not describe
distinct behavior.

The scanner tokenizes string literals, double-quoted identifiers, comments,
and `?` markers; `[` is ordinary text for every profile. The scanner's only
identifier quote char is `"`, matching the host's default
`SQLGetInfo(SQL_IDENTIFIER_QUOTE_CHAR)` answer. The bracket-identifier scanner
and `ScanRules` are removed (owner decision 2026-12-30). A driver that quotes
identifiers with another character (for example SQL Server's `[name]`
extension) is a documented limitation, not a host bug: the scanner does not
call the sidecar for `SQL_IDENTIFIER_QUOTE_CHAR` and does not read a dynamic or
sidecar-advertised quote char. `SQLGetInfo(SQL_IDENTIFIER_QUOTE_CHAR)` itself
still resolves the per-driver `ODBCINST.INI` override, then a hello
advertisement, then the host default `"` (ADR 0028); the scanner ignores that
answer and always uses `"`.

### 2. Unescape recognized ODBC escape sequences only

- `{d '...'}` to `DATE '...'`, `{t '...'}` to `TIME '...'`, `{ts '...'}` to
  `TIMESTAMP '...'`.
- `{interval [+|-] '...' unit}` to `INTERVAL [+|-] '...' unit`; the optional
  sign is preserved (`{interval -'1' DAY}` to `INTERVAL -'1' DAY`).
- `{oj ...}` to `...`.
- `{fn name(args)}` to `name(args)` with the arguments normalized recursively;
  the function name is unchanged (no Appendix E renames, no
  `{fn CONVERT(...)}` to `CAST(...)`). The name starts with an ASCII letter or
  `_`; optional whitespace after `fn` is allowed and dropped; whitespace
  between the name and `(` is preserved; the parentheses must balance and no
  text may follow the closing `)`; unknown function names unwrap; the host
  does not validate
  arity (`{fn CONVERT(c)}` unwraps to `CONVERT(c)`). `{fn 123(x)}` and
  `{fn UCASE(x) y}` are malformed and pass through unchanged.
- Per-escape ANSI form: `{d}`, `{t}`, `{ts}`, `{interval}`, `{oj}`, and `{fn}`
  have ANSI forms and are unescaped. `{escape 'c'}` has an ANSI form
  (`ESCAPE 'c'`) but passes through unchanged in this change (sidecar-owned).
  `{call ...}`, `{? = call ...}`, and `{guid ...}` have no ANSI form and pass
  through unchanged
  (https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/like-escape-sequence?view=sql-server-ver17,
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literal-syntax?view=sql-server-ver17).
- Unknown keywords and malformed or unterminated escapes pass through
  unchanged. Only recognized escape keywords start an escape span; an unknown
  brace span is ordinary text, and a recognized escape nested inside it still
  unescapes. A recognized keyword with a malformed body emits the whole span
  verbatim with no inner unescaping.
- `SQL_*` type keywords (for example `SQL_INTEGER` in `{fn CONVERT(c,
  SQL_INTEGER)}`) are ODBC-specific and sidecar-owned.
- No T-SQL `TOP` rewrite, no `COUNT_BIG` rewrite, no bracket-identifier
  rewrite, no Appendix E function renames, and no `{fn CONVERT}` to `CAST`
  rewrite.
- The invariants carry forward: string literals, double-quoted identifiers,
  comments, and `?` markers are preserved; no rejection; idempotent; recursive
  escapes are capped at `MAX_ESCAPE_DEPTH` (64).

### 3. `SqlDialect` stays accepted for compatibility

The driver key and the connection-string/DSN override stay; `tsql`,
`postgres`, and `ansi` are accepted and resolve to the same dialect-neutral
profile; an unknown value stays a configuration error (`SQL_ERROR`/`IM001` on
connect, no request). Removing the key is out of scope.

`SQLNumParams` and the host `07002` marker check count `?` markers with the
host's fixed scan; `select [?] from t` counts one marker for every profile.
The public `parameters::parameter_marker_count` helper uses the same scan and
agrees with `SQLNumParams` and `07002`.

Per-dialect output-difference tests become acceptance tests proving the key is
accepted and the output is identical.

### 4. Raw opt-out unchanged

`HelloResponse.supports_raw_sql = 17` still selects `Mode::Raw`, which returns
the decoded text unchanged (encoding validation still runs). Absent/false
means normalized. `SQLNativeSql`/`SQLNativeSqlW` return the dialect-neutral
normalized text (or raw in opt-out mode). The reference says `SQLNativeSql`
returns the SQL string as modified by the driver, with `{fn CONVERT}`
translated to native syntax, and lists SQLSTATE 22007 for an invalid
date/time/timestamp escape value
(https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17).
The host returns the dialect-neutral normalized text and never emits 22007:
the conservative normalizer passes malformed escapes through.

### 5. Test corpus

- The golden table `test-data/expected/sql-normalization.json` is revised to
  the dialect-neutral output: the `mappings`, `ansi`, and `passthrough`
  sections and the `fixtures.pairs` entries that encoded T-SQL rewrites or
  Appendix E renames. The `engine` section stays the scanner-only golden; its
  bracket rows are identity (`[` is ordinary text, ADR 0043 owner decision
  2026-12-30).
- Positive tests use ANSI standard SQL (`OFFSET M ROWS FETCH FIRST N ROWS
  ONLY`); negative tests assert non-ANSI syntax (`LIMIT N OFFSET M`, `TOP N`,
  `COUNT_BIG`, `[ident]`) passes through unchanged.
- ODBC escape unescaping cases (`{d}`, `{t}`, `{ts}`, `{interval}` including
  `{interval -'1' DAY}`, `{oj}`, `{fn}` including `{fn UCASE(x)}` to
  `UCASE(x)`, `{fn CONVERT(c, SQL_INTEGER)}` to `CONVERT(c, SQL_INTEGER)`,
  `{fn GETDATE()}`, `{fn UCASE (x)}`, `{fn CONVERT(c)}`, and the malformed
  `{fn 123(x)}` and `{fn UCASE(x) y}`), pass-through cases (`{call}`,
  `{escape}`, `{guid}`, unknown/malformed, a malformed recognized escape with
  a nested recognized escape), idempotence, the depth cap, wide/ANSI encoding,
  and the Power BI corpus replay.
- Exact-text consumers keyed on the old normalized output are rekeyed:
  - the normalizer's own tests in `sdk/src/odbc/sql_normalize/{mod,mappings}.rs`;
  - `sdk/src/odbc/info.rs` (`native_sql_raw_mode_uses_the_bound_session`: the
    default key returns the input unchanged);
  - `sdk/src/odbc/parameters.rs` (the helper uses the same `"`-only scan as
    `SQLNumParams`);
  - `test-harness/tests/sql_normalization_seam.rs`,
    `test-harness/tests/sql_normalization_passthrough.rs`, and
    `test-harness/tests/statement_parameter_execution.rs` (`select 1 as [?]`
    now has one marker and zero bindings, so it expects `07002`);
  - `test-harness/src/bin/mock_sidecar/mod.rs` and
    `test-harness/src/bin/mock_sidecar/handlers/statement.rs` (the mock marker
    parser drops bracket skipping);
  - `tools/client-simulator/power-bi/direct-query/direct-query-cases.json`;
  - `sdk/abi-tests/tests/statement_execution.rs`,
    `sdk/abi-tests/tests/statement_attributes.rs`, and
    `sdk/abi-tests/tests/multi_driver_key.rs`;
  - the three sample catalogs, marker parsers, and tests;
  - `docs/developer/sidecar-guide.md` and
    `docs/developer/conformance-matrix.md`.
- The `direct-query.created_at_count_projection` special-case and the
  `normalizer_matches` flag are removed when the pair's `normalized` becomes
  its `raw`.

### 6. Effect on ADR 0022

- Decision 2 (input dialect profiles) is superseded by decision 1 above.
- Decision 1's strict ANSI/non-ODBC target and escape-mapping parts are
  superseded by decision 2 above.
- Decisions 3-5 (the `Rewrite`/`Normalizer` seam, `HelloResponse` field 17,
  default normalized, dual path) carry forward unchanged.
- Decision 6 (dual-path migration and removal criterion) carries forward with
  the removal criterion amended: remove the raw branch and field 17 at the
  first release review after the dialect-neutral normalizer has shipped and no
  supported sidecar (the mock, the three samples, or a documented out-of-tree
  sidecar) advertises `supports_raw_sql`. The end state is unconditional
  dialect-neutral ODBC-escape unescaping; field 12 stays reserved and field 17
  becomes reserved on removal.
- Decision 7 (test corpus) is amended by decision 5; decision 8 (mock/sample
  catalogs) is amended by the rekeying; decision 9 (effect on ADR 0017) is
  amended: the T-SQL mapping table is removed and only ODBC escape unescaping
  remains.
- ADR 0022's status becomes "Superseded in part by ADR 0043".

### 7. Effect on `docs/developer/sidecar-guide.md` §5b

Document the dialect-neutral normalizer: the ODBC escapes it unescapes, the
pass-through escapes, the `supports_raw_sql` opt-out, and that `SqlDialect`
values are accepted but no longer select different rewrites. Sidecars own
dialect-specific translation and ODBC scalar function names. Correct the
`{interval}` sign claim (the optional sign is valid ODBC and preserved).
Document the silent behavior change for `SqlDialect=ansi` and
`SqlDialect=postgres` users. Update the `docs/developer/conformance-matrix.md`
`SQLNumParams` and `SQLNativeSql` rows.

## Consequences

- The host no longer rewrites T-SQL constructs or function names.
  `{fn UCASE(x)}` reaches the sidecar as `UCASE(x)`; `{fn CONVERT(c,
  SQL_INTEGER)}` reaches it as `CONVERT(c, SQL_INTEGER)`; `SELECT TOP 5 a
  FROM t` and `SELECT [col] FROM [t]` reach it unchanged.
- The normalized SQL payload changes for every default connection. Sidecars
  keyed on the old normalized text (the mock, the three samples, and
  out-of-tree sidecars) must rekey or advertise `supports_raw_sql`.
- A sidecar for a non-ODBC backend must handle ODBC scalar function names or
  advertise `supports_raw_sql`.
- `SqlDialect` remains accepted; no configuration migration is required, but
  `SqlDialect=ansi` users silently lose Appendix E renames and
  `SqlDialect=postgres` users silently gain escape unescaping. No diagnostic
  or warning is emitted.
- The mock and sample catalogs and the Power BI DirectQuery fragments are
  rekeyed to the dialect-neutral normalized text.
- `SQLNumParams` and the host `07002` check count `?` inside `[...]` as a
  marker for every profile; the mock and sample marker parsers drop bracket
  skipping to match. A driver that quotes identifiers with another character
  is a documented limitation; captured SQL is ANSI/ODBC, so capture scenarios
  use `"name"`, not `[name]`.
- `SQL_ATTR_NOSCAN` deviation: `SQL_NOSCAN_ON` is forwarded to the sidecar;
  host normalization still unescapes. This is pre-existing and out of scope
  for F32; a follow-up tracks it.
- `SQL_*` type keywords are ODBC-specific and sidecar-owned.
- The normalizer is smaller: the T-SQL `TOP`/`COUNT_BIG`/bracket rewrites,
  `CONVERT_TYPES`, `map_convert`, `ANSI_RENAMES`, `ANSI_IDENTITY_FUNCTIONS`,
  `ANSI_PASSTHROUGH_FUNCTIONS`, and `ANSI_NILADIC_KEYWORDS` are removed.

## Alternatives considered

- **Add Appendix E renames to the `tsql` profile (the finding's smallest
  fix).** Rejected by the owner: the host would still be a dialect translator
  and would have to track every Appendix E function.
- **Keep the dialect profiles and add a neutral profile.** Rejected: the owner
  chose one dialect-neutral normalizer; profiles add surface without a
  consumer.
- **Remove the `SqlDialect` key.** Rejected: it is a public configuration key;
  removing it is a breaking change and out of scope.
- **Keep `{fn CONVERT}` to `CAST`.** Rejected: it is a function-name/type
  rewrite; the owner decision says no `{fn CONVERT(...)}` to `CAST(...)`
  rewrite.
- **Keep the bracket-identifier rewrite for the `tsql` profile.** Rejected:
  the owner decision removes the T-SQL bracket rewrite; `[` is ordinary text
  for every profile.
- **Read a dynamic or sidecar-advertised identifier quote char.** Rejected by
  the owner (2026-12-30): the host uses the SQLGetInfo default `"` and does
  not call the sidecar for `SQL_IDENTIFIER_QUOTE_CHAR`; a driver that quotes
  identifiers with another character is a documented limitation.

## Follow-ups

- Implementation lands in the F32 task PR.
- The operator applies the `.claude/rules/wire-results.md` and
  `.claude/rules/odbc-execute.md` updates recorded in
  `docs/agent-changes/dialect-neutral-normalizer-wire-rule.md`.
- `docs/architecture/agreed-findings.md` F32 status becomes fixed, including
  the M5 row; `docs/tracking/items/2026-12/F32.md` is closed and the views are
  regenerated.
- `SQL_ATTR_NOSCAN` suppression of escape unescaping (reference deviation) is
  a follow-up.
- `docs/developer/conformance-matrix.md` `SQLNumParams` and `SQLNativeSql`
  rows are updated.
