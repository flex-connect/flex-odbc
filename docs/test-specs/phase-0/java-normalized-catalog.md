# Java sample normalized-only query catalog (Phase 0, task `0-java-normalized-catalog`)

> **Superseded for bracket handling by ADR 0043:** the host no longer rewrites
> `[ident]` to `"ident"`, so the Java catalog keys stay bracketed
> (`[café😀]`, `[😀ab]`); the change list below records the ADR 0017-era
> change.

Task `0-java-normalized-catalog` replaces the Java sample's raw T-SQL catalog
keys with the normalized ANSI text the host puts on the wire under ADR 0017.
One ANSI catalog, no mode selection, no raw lookup, no dual dialect. Task
`0-drop-normalized-capability` (ADR 0017 §7 stage 2) removed the negotiated
`HelloResponse.supports_normalized_sql` advertisement (field 12 reserved), so
normalization is unconditional. This task adds no
capture and no driver behavior: no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry, and nothing under
`tools/sqlserver-baseline/` or `test-data/expected/` changes. The host
normalizer and the host wiring are already on `main`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17
- ADR 0017, `docs/adr/0017-host-sql-normalization.md` §§1–4 and 6–7 — the
  normative source for the normalized text and the no-dual-dialect rule.
- There is no ODBC page fetch and no SQL Server capture for this task. The
  reference leaves the transformation to the driver ("as modified by the
  driver") and defines no normalization mapping, so ADR 0017 is normative.

## Reference digest

Reused **by pointer** from `docs/test-specs/phase-0/sql-normalization.md`,
which holds the full verbatim digest. The statements this task relies on,
verbatim:

- **Summary.** SQLNativeSql returns the SQL string as modified by the driver.
  SQLNativeSql does not execute the SQL statement.
- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or
  SQL_INVALID_HANDLE.
- *InStatementText* [Input] SQL text string to be translated.

This task adds no entrypoint argument and no SQLSTATE to the host.

## Contract (normative)

1. **No capability bit.** The Java `hello` reply no longer carries
   `SupportsNormalizedSql`
   (`samples/java-sample/src/main/java/dev/flexconnect/odbc/view/ResponseFactory.java`,
   `ResponseFactory.hello`); field 12 is reserved by ADR 0017 §7 stage 2 and the
   host normalizes unconditionally. Every other capability bit
   (`supports_cancel`, `supports_auth_material`, `supports_auth_config`,
   `supports_static_cursor`, `supports_bookmarks`, `supports_set_pos`,
   `supports_output_parameters`, `supports_auth_refresh`,
   `supports_integrated_auth`) stays unchanged.
2. **Exactly one catalog.** `QueryCatalog` stores the host normalizer's ANSI
   output for the application text each replayed scenario sends. There is no
   raw T-SQL key, no second catalog, no mode selection, and no raw-to-normalized
   fallback: a miss is a miss. The keys are stored in the sample-local fold form
   (whitespace-collapsed, lowercase); every fixture application text and every
   changed key is already lowercase and single-spaced, so the stored key equals
   the normalizer output verbatim.
3. **A miss is `HYC00`.** A text that misses the one catalog on an execute path
   (`SQLExecDirect`, `SQLExecute`, or a batch statement after `SQLMoreResults`)
   is `SQL_ERROR`/`HYC00` with a non-empty diagnostic — never a raw hit, never
   `IM001`. This matches the Rust/C# precedent in commit `1f888622` (the
   starter backends answer `HYC00` for text outside their catalog). A prepare of
   an unknown text still succeeds with no metadata: validation is deferred to
   execute, matching the reference and the capture.
4. **`QueryNormalizer` is a comparison fold only.** The whitespace-collapse +
   lowercase fold in
   `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/QueryNormalizer.java`
   is the same role the mock's `normalize_sql` plays under the one-catalog rule.
   It is **not** the host normalizer and never transforms T-SQL: bracketed
   identifiers, escapes, and `TOP` pass through the fold unchanged. The catalog
   stores the folded normalized text.

## Catalog-key change list (exact)

Every current key was inspected against the normalizer's rewrite set (ADR 0017
§3): plain `TOP n`/`TOP (n)`, `[identifier]`, `{ fn ... }`, `{ d/t/ts ... }`,
`{ oj ... }`, `{ interval ... }`. Only two keys contain a rewritten construct.
Both are the wide descriptor-field alias probes in
`samples/java-sample/src/main/java/dev/flexconnect/odbc/model/QueryCatalog.java`,
built from the ASCII `CAFE_EMOJI_NAME` / `EMOJI_AB_NAME` char constants.

| # | Current key (raw) | Normalized key (must replace it) | Why |
|---|---|---|---|
| 1 | `select name as [café😀] from customers where 1 = 0` | `select name as "café😀" from customers where 1 = 0` | `[café😀]` → `"café😀"` (ADR 0017 §3 bracket rule; golden pairs `bracket_identifier_simple`, `ansi_cp_acp_roundtrip_non_ascii`, wide `wide_lone_surrogate_in_bracket_identifier`) |
| 2 | `select name as [😀ab] from customers where 1 = 0` | `select name as "😀ab" from customers where 1 = 0` | `[😀ab]` → `"😀ab"`; the manual wide text carries the astral pair in UTF-16 and the normalizer copies it |

The `ColumnSpec` alias names stay the unquoted content (`café😀`, `😀ab`); the
IRD `SQL_DESC_NAME`/`SQL_DESC_LABEL` text is the identifier content, not the
delimiters. The key strings remain built from the char constants so the source
stays pure ASCII; only the `[`/`]` delimiters change to `"`/`"`.

No other key changes. Explicitly unaffected:

- **All plain `select`/DML/DDL keys** (`select 1`, the empty string,
  `set nocount on`, the `#row_count_temp` create/insert/delete/update probes,
  every `select ... from customers|orders ...` key, the binary/GUID/text-cast
  keys): none contains `[...]`, `{...}`, or a plain `TOP`, so the normalizer
  copies it code unit for code unit.
- **Interval literals** (`INTERVAL_LITERALS_SQL`): the 13 values are
  single-quoted string literals (`'interval ''63'' year'`), not the braced
  `{interval ...}` escape. The scanner preserves doubled quotes inside a
  literal, so the text is a fixed point.
- **Date/time text** (`cast('2023-01-15' as varchar(20))` and friends): these
  are `CAST` over string literals, not `{d '...'}`/`{t '...'}`/`{ts '...'}`
  escapes. Unaffected.
- **`TOP`**: no catalog key contains `TOP`, and no replayed statement text
  contains a plain `TOP` (see the replay plan). Nothing to rekey.
- **`{ fn ... }`**: no catalog key contains an escape. The only `{ fn ... }`
  text on `main` is the host-local `SQLNativeSql` scenario, which never reaches
  a sidecar. Unaffected.
- **`"name?column"` (prepare-only)**: the text
  `select customer_id as "id?column", name as "name?column" from customers where customer_id = 1`
  in scenario `prepare_marker_in_quoted_identifiers` is *not* a catalog key.
  The scenario only calls `SQLPrepare`, `SQLNumParams`, and `SQLDescribeParam`
  and never executes the text. The text contains zero `?` markers because the
  marker is inside a double-quoted identifier, and the Java prepare of unknown
  text succeeds with no metadata (deferred validation). The reply is unchanged,
  so no key is added and none changes.
- **The two prefix matchers** `BY_ID_PREFIX` and `CAST_PROBE_PREFIX` (the
  parameterized `select name from customers where customer_id = ?` and the
  `cast(customer_id as varchar(10))` probe) contain no rewritable construct.
  Parameter substitution happens after the host wires the normalized text.

Method: `cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1`
passes (10 tests), including the golden pair table in
`test-data/expected/sql-normalization.json`; the bracket row and the ANSI
non-ASCII round-trip row were read by case name.

## Behavior to be tested

Java unit tests the coder adds or updates in `samples/java-sample/src/test`:

| Test id | Location | Assertion |
|---|---|---|
| `helloAdvertisesSupportsNormalizedSql` (delete) | `controller/RequestRouterTest.java` | Deleted by `0-drop-normalized-capability`: the hello no longer carries `SupportsNormalizedSql` (field 12 reserved). `helloUsesProtocolVersionOne` and `helloAdvertisesSupportsIntegratedAuth` stay and keep their other bit assertions. |
| `execDirectMatchesOnlyTheNormalizedCatalog` | `backend/CsvBackendTest.java` | `execDirect` of each normalized alias key (change list 1–2) succeeds with one `VARCHAR` (`-9`, size 64) column whose name is the unquoted alias (`café😀`, `😀ab`) and no rows; each raw spelling (`[café😀]`, `[😀ab]`), the plain `TOP` variant, and the `{ fn convert(...) }` variant reaching the backend unnormalized fails with `HYC00`, a non-empty message, and is never `IM001` or `HY000`. |
| `queryNormalizerFoldsOnlyCaseAndWhitespace` | `model` or `backend` test | `QueryNormalizer.normalize("SELECT   Name FROM Customers")` is `"select name from customers"`; `normalize("select [Name] from t")` keeps the bracketed identifier text unchanged (the fold is not a dialect). |
| `rejectsUnknownQueries` (update) | `backend/CsvBackendTest.java` | `execDirect("select * from nowhere")` is `HYC00` instead of `HY000` (execute-path catalog miss). |
| `executeRequiresAPreparedStatement` (update) | `backend/CsvBackendTest.java` | The unknown-text half moves from `HY000` to `HYC00`; the not-prepared half stays `HY010`. |

There is **no** former raw-key-fails-in-normalized-mode test in the Java test
tree (searched for `normaliz*`, bracket alias, and emoji fixtures); nothing is
removed with the raw catalog. The coder adds the negative cases above.

## Expected outcomes

| Check | Sample | Expected |
|---|---|---|
| hello capability | Java sample | no `SupportsNormalizedSql` field (field 12 reserved); every other bit unchanged |
| execute a normalized alias key | Java sample | `SQL_SUCCESS`; one `VARCHAR` alias column, no rows |
| execute a raw bracket/`TOP`/`{ fn }` spelling at the backend | Java sample | `SQL_ERROR`/`HYC00` with a diagnostic |
| prepare unknown text | Java sample | `SQL_SUCCESS`, no metadata (deferred) |
| execute unknown text | Java sample | `SQL_ERROR`/`HYC00` |
| `QueryNormalizer` | Java sample | case/whitespace fold only |

## Replay plan

- `DriverApi` methods needed: none new.
- New `ScenarioDefinition`s: none, so `replay`/`portability` are not applicable
  (`n/a`) to this task's tests; the golden set and the mock are unchanged.
- Existing flex/portable scenarios replay against the Java sidecar with the
  normalized catalog. With unconditional normalization the wire text changes
  for exactly five replayed scenarios; all five must stay green:
  - `get_desc_field_w_ird_names_after_execute` (key 1) — green.
  - `get_desc_field_w_truncation_across_surrogate` (key 2) — green.
  - `get_desc_rec_w_ird_names_after_execute` (key 1) — green.
  - `get_desc_rec_w_truncation_across_surrogate` (key 2) — green.
  - `prepare_marker_in_quoted_identifiers` (prepare-only `"name?column"`) —
    green; zero markers before and after.
  Every other replayed scenario sends a normalizer fixed point and is
  unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: `step_matches`; no baseline JSON or CSV is edited.

Measured on this branch before the change (raw mode) with
`cargo run -q -p flex-odbc-test-harness -- --library --replay --queries
--parameters --sidecar "java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar
samples\java-sample\target\java-sidecar.jar"`:

- function replay: **722 passed, 72 pending, 0 failed**
- queries: **3 passed, 0 failed**
- parameters: **2 passed, 0 failed**
- `all 1 sidecar(s) passed`

The normalized run must report the same numbers: no scenario is added or
removed, and the five changed-text scenarios above are in the 722. The
harness's `replayable_scenarios_are_the_expected_set` and
`pending_entries_name_real_flex_portable_scenarios` tests continue to pin the
set; the CLI asserts `0 failed` per tier rather than a literal in this spec.

## Acceptance commands

Run from the repository root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --replay --queries --parameters --sidecar 'java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar samples\java-sample\target\java-sidecar.jar'
```

The required CI job (`Java sample`) runs `mvn -B -f samples/java-sample/pom.xml
verify` and then
`.\scripts\sample-conformance.ps1 -SidecarPrefix 'java -XX:TieredStopAtLevel=1
-XX:+UseSerialGC -jar' -SidecarPath
'samples\java-sample\target\java-sidecar.jar'` (it consumes the downloaded
`artifacts/` bundle). Locally, `mvn -B -q -DskipTests -f
samples\java-sample\pom.xml package` builds the jar the tier needs. Pass bar:
the current tiers, unchanged (the counts above).

## Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved, the reference leaves the transformation to the driver, and ADR 0017
  §2/§3 is the sole normative source for the catalog text. This fixture makes
  no `docs/archive/deferred.md` entry.
- This task resolves, for Java, the 2026-12-02 open deferred entry "Sidecar
  query catalogs must accept host-rewritten SQL". The architect closes or
  updates it together with ADR 0015 §2/§8 and the sample-role table per the
  queue record; those edits are the architect's, not this fixture's.
- `docs/test-specs/phase-0/sql-normalization.md` has been updated for
  `0-drop-normalized-capability`, so the earlier note that it still said the
  Java sample advertises `supports_normalized_sql: false` no longer applies.
- The capability bit was removed by `0-drop-normalized-capability`
  (ADR 0017 §7 stage 2): the Java sample sets no `SupportsNormalizedSql` field,
  field 12 is reserved, and `helloAdvertisesSupportsNormalizedSql` is deleted.
- No `test-data/expected/*` change, no `function-baselines.json` or
  `query-baselines.json` change, no `REQUIRED_SCENARIOS` change, no
  `PENDING_REPLAY` change, and no ADR or deferred-log edit in this fixture.
