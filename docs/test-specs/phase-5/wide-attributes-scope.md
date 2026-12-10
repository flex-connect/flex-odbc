# Wide attribute forms (Phase 5) — scope and open questions

Status: **not started**. Drafted 2026-12-05 by the architect while
`SQLGetTypeInfoW` was in review. This is a scope note, not a test spec; the
tester owns the frozen spec that will follow.

## What the four exports are

| ANSI (landed) | Wide (missing) | `SQL_API_*` id |
|---|---|---|
| `SQLSetConnectAttr` | `SQLSetConnectAttrW` | 1016 |
| `SQLGetConnectAttr` | `SQLGetConnectAttrW` | 1007 |
| `SQLSetStmtAttr` | `SQLSetStmtAttrW` | 1020 |
| `SQLGetStmtAttr` | `SQLGetStmtAttrW` | 1014 |

Per the reference's W/A function list
(https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17),
all four have Unicode versions. `sqlucode.h` declares each with the **same
signature as its ANSI form** — `SQLPOINTER rgbValue`, `SQLINTEGER cbValue` /
`cbValueMax` — because the width lives in the pointed-to value, not the ABI.

## Why this is not four aliases

The host has exactly one character-valued attribute across both objects:
`SQL_ATTR_CURRENT_CATALOG` (connection). Everything else is an integer or an
`HWND`. So the work is concentrated in two small paths:

1. **Writing the value** (`SQLSetConnectAttrW`): the `SQL_ATTR_CURRENT_CATALOG`
   branch must decode `SQLWCHAR` units with `read_wide_string` instead of
   `read_string`, and `StringLength` counts units. A null pointer is still
   `HY009`; a negative length other than `SQL_NTS` is still `HY090`.
2. **Reading it back** (`SQLGetConnectAttrW`): the `AttributeValue::Text` path in
   `write_attribute_output` must emit UTF-16LE with `write_wide_output_string`,
   with the truncation rule the tester fixes (`01004`, pair-safe).

`SQLSetStmtAttrW` / `SQLGetStmtAttrW` have no character attribute in the
host's accepted set, so they are behaviorally identical to ANSI; they are still
separate exports with their own `guard_with_handle` (c6ed444).

The precedent for the length rule is `SQLGetInfoW`: its `BufferLength` and
`StringLengthPtr` are **byte** counts, not `SQLWCHAR` unit counts. Whether the
attribute forms follow `SQLGetInfoW` (bytes) or `SQLColumnsW` (units) is **the
one open question** — see below.

## Open question for the tester (deferred to the user's morning)

**Which unit does `SQLSetConnectAttrW`'s `StringLength` and
`SQLGetConnectAttrW`'s `BufferLength`/`StringLengthPtr` use — `SQLWCHAR` units
or bytes?**

- The Unicode Function Arguments page says "For Unicode functions that always
  return or take strings or length arguments, the arguments are passed as
  count-of-characters", which argues for units. It also carves out `SQLGetInfoW`
  as taking bytes. Attributes are not in its exception list by name, but neither
  is the page explicit about `SQLSetConnectAttrW`.
- `SQLGetInfoW` sets the precedent that a byte-counted attribute-ish function is
  possible, and the host already implements it that way with a pair-safe,
  even-length rule.
- This must be resolved from the reference's `SQLSetConnectAttr` and
  `SQLGetConnectAttr` pages (Values/`StringLength` text) **and** `sqlucode.h`'s
  SAL annotations before the spec is frozen. Do not guess; if the reference is
  silent, record it as a documented gap and pick the `SQLColumnsW` unit rule by
  analogy with the other wide entrypoints (not the `SQLGetInfoW` exception).

## Shared files this block will change

- `sdk/src/odbc/ffi/connection.rs` (two exports + the catalog read/write paths)
- `sdk/src/odbc/ffi/statement.rs` (two exports)
- `sdk/src/odbc/ffi/common.rs` (`write_attribute_output` wide branch, if it
  takes a `wide` flag rather than a second function)
- `sdk/src/odbc/ffi/mod.rs` re-exports
- `sdk/abi-tests/exported-symbols.txt` (one line per symbol; the ABI test and
  `scripts/test.ps1` compare the actual export table against it), plus the four
  Fn aliases and four tests or one combined test in the ABI test files
- `scripts/test.ps1`, `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, `docs/roadmap.md`, `test-harness/tests/connection_get_functions.rs`
  (ids 1007/1014/1016/1020 join the shared-id list; `set_bits` grows by the
  number of newly supported ids)
- `docs/test-specs/phase-5/sql-set-connect-attr-w.md` (or one combined
  `sql-attributes-w.md`, as the ANSI forms landed combined under
  `phase-5/sql-attributes.md`)
- `.claude/rules/odbc-behavior.md`

## Related found task: the Power BI acceptance fixture (deferred decision)

`test-data/power-bi/import/power-bi-import.json` still lists
`SQLColumnsW`, `SQLGetDiagRecW`, `SQLTablesW`, and `SQLGetTypeInfo` in
`knownMissingFunctions` (the dispatched `SQLGetInfoW` was removed). Every one of
those now exists in the driver, and
`tools/client-simulator/src/direct.rs::supports_call` dispatches some — but not
the catalog calls. The replay filters the list through
`supports_call`, so `SQLTablesW`/`SQLColumnsW`/`SQLGetTypeInfo` still report as
missing even though the driver implements them.

Finishing it needs more than marking names `direct` in
`sdk/abi-tests/exported-symbols.txt`:

- `fixture::StepArgs` has no catalog filter fields (its `column` is a column
  *number* for `SQLGetData`/`SQLColAttribute`), so `SQLTables`/`SQLColumns`
  replay needs new fields plus extraction in `tools/client-simulator`'s trace
  parser.
- `Backend` needs catalog methods, with a `DirectBackend` impl over
  `DriverApi::tables`/`columns`/`get_type_info` (which exist) and a `DmBackend`
  impl.
- `SQLGetTypeInfo` alone is nearly free (no filter arguments), but it still
  needs a `data_type` field and a regenerated fixture.

Regenerating the fixture requires the original `SQL.LOG`, and the checked-in
JSON is generated data that should not be hand-edited. **Decision needed:**
extend the simulator and re-extract the fixture, or close the Power BI
acceptance item as "catalog surface complete" and retire the list. Do not
half-dispatch a catalog call so a test goes green — a PENDING that names the
missing function is more honest than a PASS that did not execute it.

## Sequencing

This is a **new block**, not a continuation of the catalog sweep. It needs the
user's go-ahead because it touches the attribute surface, and it should follow
`SQLGetTypeInfoW` and `SQLColumnsW` (both touch `exports.rs` and the export
counts). One PR for all four exports is defensible — they share one spec and
cannot land independently without leaving the wide surface half-done — and that
is the same delivery-boundary exception D18 already grants Phase 3's three
parameter functions. Confirm with the user before starting.
