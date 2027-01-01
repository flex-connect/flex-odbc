# SQL_TINYINT signed range and Java H2 TINYINT mapping (Phase 10, task `java-signed-tinyint`)

The ODBC reference defines `SQL_TINYINT` (-6) as an exact numeric with
precision 3 and scale 0, signed (`-128..=127`) or unsigned (`0..=255`), with
`SQLGetTypeInfo`/`SQLColAttribute` deciding a type's or column's signedness
(footnote [3]). The host's current cell and parameter range check
(`integer_in_range` in `sdk/src/odbc/convert/value.rs`) accepts only `0..=255`,
rejecting signed values. The Java H2 arbitrary fallback maps JDBC `TINYINT` to
`SQL_SMALLINT` (5) for the same reason (`H2Backend.wireShape`).

Architect decision: widen the host `SQL_TINYINT` range check to the union of
the two reference ranges, `-128..=255`, for both cells and bound parameters.
Do not condition on `ColumnDetail.unsigned`; the wire column carries no
required signedness at cell validation. This keeps SQL Server's unsigned
`0..=255` values valid (no regression) while accepting the signed H2 `TINYINT`.
In the Java H2 sample, the arbitrary (catalog-miss) fallback `wireShape` maps
JDBC `Types.TINYINT` to `SQL_TINYINT` (-6), column size 3, decimal digits 0;
`Types.SMALLINT` stays `SQL_SMALLINT` (5), size 5, digits 0. H2 `TINYINT` is
signed, so `cast(-1 as tinyint)` delivers integer -1 under type -6.

Host facts already true (pinned, no implementation change needed):
`SQL_TINYINT`'s descriptor default is signed (`SQL_DESC_UNSIGNED` 0, display
size 4); `SQL_C_DEFAULT` maps `SQL_TINYINT` to the signed
`SQL_C_TINYINT`/`SQL_C_STINYINT` layout; `SQL_C_BINARY` output uses the
one-byte image (`integer as u8`, so -1 -> `0xff`); binary parameter input to
`SQL_TINYINT` decodes as `i8` (`0xff` -> -1).

This is a fixture-stage contract: spec docs only. There are no new SQL Server
baseline scenarios, no captures, no `REQUIRED_SCENARIOS` change, and no
`PENDING_REPLAY` entries — the range is reference-defined and the sample
mapping is sample-only. No SQL Server capture is possible or needed. The coder
changes `sdk/` (the range check and host tests) and
`samples/java-sample/` (the mapping and JUnit tests), and refreshes the
developer docs named below. `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, and `scripts/` are untouched. The architect
records the resolution of
`DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma` in
`docs/archive/deferred/`; this fixture does not edit it.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/display-size?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/decimal-digits?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17

The combined column-size/decimal-digits/transfer-octet-length/display-size
page carries only the definitions; its rows live on the three child pages
(Column Size, Display Size, Decimal Digits) quoted below.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQL Data Types (SQL_TINYINT, SQL_SMALLINT, SQL_INTEGER, SQL_BIGINT)

```text
| SQL type identifier[1] | Typical SQL datatype[2] | Typical type description |
| --- | --- | --- |
| SQL_SMALLINT | SMALLINT | Exact numeric value with precision 5 and scale 0 (signed: -32,768 <= n <= 32,767, unsigned: 0 <= n <= 65,535)[3]. |
| SQL_INTEGER | INTEGER | Exact numeric value with precision 10 and scale 0 (signed: -2[31] <= n <= 2[31] - 1, unsigned: 0 <= n <= 2[32] - 1)[3]. |
| SQL_TINYINT | TINYINT | Exact numeric value with precision 3 and scale 0 (signed: -128 <= n <= 127, unsigned: 0 <= n <= 255)[3]. |
| SQL_BIGINT | BIGINT | Exact numeric value with precision 19 (if signed) or 20 (if unsigned) and scale 0 (signed: -2[63] <= n <= 2[63] - 1, unsigned: 0 <= n <= 2[64] - 1)[3],[9]. |
```

Footnote [3], verbatim:

```text
[3] An application uses **SQLGetTypeInfo** or **SQLColAttribute** to determine whether a particular data type or a particular column in a result set is unsigned.
```

### Column Size

Intro, verbatim:

```text
The column (or parameter) size of numeric data types is defined as the maximum number of digits used by the data type of the column or parameter, or the precision of the data. For character types, this is the length in characters of the data; for binary data types, column size is defined as the length in bytes of the data. For the time, timestamp, and all interval data types, this is the number of characters in the character representation of this data. The column size defined for each concise SQL data type is shown in the following table.
```

Rows, verbatim:

```text
| SQL type identifier | Column size |
| --- | --- |
| SQL_TINYINT[c] | 3 |
| SQL_SMALLINT[c] | 5 |
| SQL_INTEGER[c] | 10 |
| SQL_BIGINT[c] | 19 (if signed) or 20 (if unsigned) |
```

Footnote [c], verbatim:

```text
[c] The *ColumnSize* argument of **SQLBindParameter** is ignored for this data type.
```

### Display Size

Intro, verbatim:

```text
The display size of a column is the maximum number of characters needed to display data in character form. The following table defines the display size for each ODBC SQL data type.
```

Rows, verbatim:

```text
| SQL type identifier | Display size |
| --- | --- |
| SQL_TINYINT | 4 if signed (a sign and 3 digits) or 3 if unsigned (3 digits). |
| SQL_SMALLINT | 6 if signed (a sign and 5 digits) or 5 if unsigned (5 digits). |
| SQL_INTEGER | 11 if signed (a sign and 10 digits) or 10 if unsigned (10 digits). |
| SQL_BIGINT | 20 (a sign and 19 digits if signed or 20 digits if unsigned). |
```

### Decimal Digits

Rows, verbatim:

```text
| SQL type | Decimal digits |
| --- | --- |
| All exact numeric types other than SQL_DECIMAL and SQL_NUMERIC[a] | 0 |
```

Footnote [a], verbatim:

```text
[a] The *DecimalDigits* argument of **SQLBindParameter** is ignored for this data type.
```

### C Data Types

Rows, verbatim:

```text
| C type identifier | ODBC C typedef | C type |
| --- | --- | --- |
| SQL_C_STINYINT[j] | SQLSCHAR | signed char |
| SQL_C_UTINYINT[j] | SQLCHAR | unsigned char |
```

Footnote [j], verbatim:

```text
[j] _SQL_C_SHORT, SQL_C_LONG, and SQL_C_TINYINT have been replaced in ODBC by signed and unsigned types: SQL_C_SSHORT and SQL_C_USHORT, SQL_C_SLONG and SQL_C_ULONG, and SQL_C_STINYINT and SQL_C_UTINYINT. An ODBC 3*.x* driver that should work with ODBC 2.*x* applications should support SQL_C_SHORT, SQL_C_LONG, and SQL_C_TINYINT, because when they are called, the Driver Manager passes them through to the driver.
```

### SQLSTATE

No single ODBC entrypoint Returns/SQLSTATE table is in scope: this slice
changes a reference-defined value range inside the existing host validation
and a sample-only JDBC mapping. The SQLSTATEs are the existing ones from the
phase-2/phase-3 conversion specs: `22003` (numeric value out of range) for a
parameter binding or a C target, and `HY000` (protocol error) for a malformed
or type-mismatched wire cell.

## Decision

1. **Host cell and parameter range.** `integer_in_range` in
   `sdk/src/odbc/convert/value.rs` widens `SQL_TINYINT` from `0..=255` to
   `-128..=255`. Both `value_from_cell` (wire cells) and the parameter
   conversion (`sdk/src/odbc/convert/parameter/numeric.rs`, via the shared
   helper) use it. No signedness field is consulted.
2. **No change to SQL-to-C targets.** `SQL_C_STINYINT`/`SQL_C_TINYINT` keep
   the signed 1-byte layout, `SQL_C_UTINYINT` keeps `0..=255` (so -1 is
   `22003`), `SQL_C_BINARY` keeps the 1-byte image (`-1` -> `0xff`, `200` ->
   `0xc8`), and text renders the signed decimal (`-1` -> `"-1"`). The existing
   descriptor defaults are unchanged: `SQL_DESC_UNSIGNED` 0, display size 4,
   `SQL_C_DEFAULT` -> `SQL_C_STINYINT`.
3. **Java H2 mapping.** In `H2Backend.wireShape`, JDBC `Types.TINYINT` maps to
   `(type_code -6 SQL_TINYINT, column_size 3, decimal_digits 0)`;
   `Types.SMALLINT` stays `(5 SQL_SMALLINT, 5, 0)`. Remove the stale comment
   that calls `SQL_TINYINT` unsigned. The arbitrary-path cell conversion for
   type -6 already delivers `DataCell.integer(value)`.

## Scenarios

One line per scenario. Host scenarios are Rust unit tests in the existing
`sdk/src/odbc/convert/` test modules; Java scenarios are in-process JUnit 5
tests in `samples/java-sample`. `_` is the Java `ColumnSpec` tuple
`(name, type_code, column_size, decimal_digits, nullability)` with
`nullability` 2 = `SQL_NULLABLE_UNKNOWN`.

- `tinyint_cell_accepts_the_reference_range` (new; `sdk/src/odbc/convert/value.rs` tests) — `value_from_cell` on a `SQL_TINYINT` column accepts -128, -1, 0, 127, 200, 255 and rejects -129 and 256 with `HY000`; the existing `rejects_an_integer_out_of_range_for_its_type` drops its `-1` assertion and keeps its INTEGER/SMALLINT rejections.
- `tinyint_parameter_accepts_the_reference_range` (new; `sdk/src/odbc/convert/parameter/mod.rs` tests) — binding to `SQL_TINYINT` accepts -128, -1, 0, 127, 200, 255 and rejects -129 and 256 with `22003`; a `SQL_C_UTINYINT` source value 200 is accepted and a `SQL_C_STINYINT` source value -128 is accepted.
- `tinyint_cell_converts_to_signed_targets_binary_and_text` (new; `sdk/src/odbc/convert/to_c.rs` tests) — a `SQL_TINYINT` cell -1 converts to `SQL_C_STINYINT` as -1 (1 byte `0xff`), to `SQL_C_BINARY` as `[0xff]`, to text as `"-1"`, and `SQL_C_DEFAULT` resolves to the same signed byte; `SQL_C_UTINYINT` on -1 is `22003`; the existing `binary_from_integer_is_natural_width` TINYINT 200 -> `SQL_C_BINARY` `[0xc8]` stays.
- `arbitraryFallbackMapsEveryBasicTypeToItsOdbcShape` (revised; `H2MetadataShapeTest`) — `cast(1 as tinyint) as c` emits `c _ (-6,3,0,2)`; `cast(1 as smallint) as c` stays `(5,5,0,2)`; every other basic type keeps its phase-0 shape.
- `arbitrarySelectMapsJdbcTypesToWireTypes` (revised; `H2QueryPathTest`) — `cast(-1 as tinyint) as tiny` emits `tiny (-6,3,0,2)` and delivers `DataCell.integer(-1)`; `small` stays `(5,5,0,2)`; the other columns and cells are unchanged.

Other old-shape assertions checked: in `samples/java-sample` only
`H2MetadataShapeTest` (the `cast(1 as tinyint)` case and its comment) and
`H2QueryPathTest` (the `tiny` `ColumnSpec`) assert the old `(5,5,0)` shape;
`H2WireBackendTest` and `H2NullabilityTest` have no `TINYINT` assertion. The
only host test that asserts the old cell rejection is
`rejects_an_integer_out_of_range_for_its_type` in `value.rs`.

## Expected outcomes

| # | Call / assertion | Return | SQLSTATE | Match |
|---|---|---|---|---|
| 1 | `value_from_cell(column(-6, 0), Integer(n))` for n in -128, -1, 0, 127, 200, 255 | `Ok(SqlValue::Integer(n))` | — | exact value |
| 1 | `value_from_cell(column(-6, 0), Integer(n))` for n in -129, 256 | `Err` | `HY000` | protocol error |
| 2 | `parameter_values` to `SQL_TINYINT` from `SQL_C_SLONG`/`SQL_C_LONG`/`SQL_C_STINYINT`/`SQL_C_UTINYINT` | -128, -1, 0, 127, 200, 255 (and `SQL_C_UTINYINT` 200, `SQL_C_STINYINT` -128) materialize as `Kind::Integer(n)` | — | exact value |
| 2 | binding -129 or 256 to `SQL_TINYINT` | `Err` | `22003` | out of range |
| 3 | `convert(Integer(-1), column(-6, 0), SQL_C_STINYINT, 1)` / `SQL_C_DEFAULT` | `Fixed([0xff])`, indicator length 1 | — | exact bytes |
| 3 | `convert(Integer(-1), column(-6, 0), SQL_C_BINARY, 1)` | `Binary([0xff])` | — | exact bytes |
| 3 | `convert(Integer(-1), column(-6, 0), SQL_C_CHAR, 4)` | `Char("-1")` | — | exact text |
| 3 | `convert(Integer(-1), column(-6, 0), SQL_C_UTINYINT, 1)` | `Err` | `22003` | out of range |
| 3 | `convert(Integer(200), column(-6, 0), SQL_C_BINARY, 1)` (existing) | `Binary([0xc8])` | — | unchanged |
| 4 | `H2MetadataShapeTest.arbitraryFallbackMapsEveryBasicTypeToItsOdbcShape` | `c _ (-6,3,0,2)` for tinyint; `c _ (5,5,0,2)` for smallint | — | exact `ResultSchema` |
| 5 | `H2QueryPathTest.arbitrarySelectMapsJdbcTypesToWireTypes` | `tiny _ (-6,3,0,2)` with cell `DataCell.integer(-1)`; `small _ (5,5,0,2)`; other columns/cells unchanged | — | exact schema and cells |

## Replay plan

- `DriverApi` methods needed: none. No `tools/sqlserver-baseline/Scenarios/`
  entry, no `REQUIRED_SCENARIOS` change, no capture, and no SQL Server replay.
  The behavior is reference-defined (host range) or sample-only (Java mapping).
- Replay test location and scenario filter:
  - Host: `cargo test -p flex-odbc --lib -- --test-threads=1` (focused:
    `cargo test -p flex-odbc --lib odbc::convert -- --test-threads=1`), from
    the repository root.
  - Java: `mvn -q -f samples/java-sample/pom.xml test` (focused:
    `mvn -q -f samples/java-sample/pom.xml test -Dtest=H2MetadataShapeTest,H2QueryPathTest`),
    from the repository root.
- Classification:
  - Scenarios 1–3: host unit tests, not `ScenarioDefinition`s; `replay: n/a`,
    `portability: portable` (reference-defined, no capture), run by the host
    `cargo test` command.
  - Scenarios 4–5: sample-only JUnit tests; `replay: n/a`,
    `portability: sample`.
  - No `PENDING_REPLAY` entry is added or removed.
- Per-scenario outcome (red before the coder's implementation, green after):
  - 1: red — the current `0..=255` check rejects -128 and -1 (0, 127, 200, 255
    already pass). The existing test's -1 rejection assertion is removed.
  - 2: red — the shared range check rejects -128 and -1 (200, 255, and the
    `SQL_C_UTINYINT` 200 source already pass; -129/256 already give `22003`).
  - 3: already green against the current `to_c.rs` (it takes a decoded
    `SqlValue`); it pins the conversion targets once scenario 1 admits -1.
  - 4: red — `wireShape` currently emits `(5,5,0)` for `Types.TINYINT`;
    `(5,5,0)` for `Types.SMALLINT` stays green.
  - 5: red — `tiny` currently emits `(5,5,0)`; the `DataCell.integer(-1)` and
    `small` assertions stay green.
- Assertions: exact `ResultSchema`/`DataCell` equality (Java seam) and exact
  `SqlValue`/`TargetData`/SQLSTATE equality (host unit tests); no
  `step_matches` (no baseline steps).

## Docs the coder must refresh

- `docs/developer/sidecar-guide.md`: the §7 wire-validity table row
  `TINYINT, SMALLINT, INTEGER, BIGINT` (currently "Must fit the named type's
  range") must state that `TINYINT` accepts `-128..=255` (the union of the
  reference's signed `-128..=127` and unsigned `0..=255` ranges).
- `docs/developer/conversion-matrix.md`: the Matrix 1 `SQL_C_DEFAULT` note
  ("a `SQL_TINYINT` value above the signed default's range takes that target's
  `01004`/`22003` state") must note that the host accepts `SQL_TINYINT` cells
  and parameters in `-128..=255` while the signed `SQL_C_STINYINT` default
  still reports `22003` above 127; add the three new host tests to the exact
  numeric Matrix 1/Matrix 2 test lists.

## Conflicts / pending

- None. The reference defines the `SQL_TINYINT` ranges and footnote [3]
  leaves signedness to `SQLGetTypeInfo`/`SQLColAttribute`; the host has no
  signedness field on the wire cell, so the architect's union-range decision is
  the host contract. No capture contradicts it.
- `DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma` is resolved by
  this task; the architect updates `docs/archive/deferred/` (this fixture does not).
- `docs/test-specs/phase-0/java-h2-metadata-shapes.md` and
  `docs/test-specs/phase-0/java-h2-arbitrary-sql.md` are revised to the new
  `TINYINT` mapping; see the fixture changes.
