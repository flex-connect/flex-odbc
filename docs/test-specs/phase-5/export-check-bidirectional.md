# Export check is bidirectional (Phase 5, gate/infrastructure)

## Purpose

This is a gate/infrastructure task, not an ODBC function: there is no ODBC
reference page, no SQL Server capture, and no baseline scenario. The source is
`docs/audits/architecture/agreed-findings.md` **F5** (and its sibling F7), which record
that the two export gates only assert that expected names are present.

Task goal, verbatim from the queue:

> Export checks only assert expected names are present: sdk/abi-tests/tests/exports.rs:645-652 resolves each expected name and scripts/test.ps1:174 computes only missing names, so an accidental extra export passes both gates. Load the actual export table with libloading or dumpbin, filter SQL* and ConfigDSN*, and compare both directions against one checked-in list shared by the ABI test and the script. Where feasible, add a test that a synthetic extra export fails the comparison.

Architect decisions (fixed; do not reopen):

- `sdk/abi-tests/exported-symbols.txt` is the one checked-in driver export
  surface (client-simulator already reads it). The ABI test and
  `scripts/test.ps1` read it as the only expected set; the private `EXPORTED`
  array and the inline `$expected` array are gone.
- Both directions fail: an expected name absent from the DLL ("missing export")
  and an actual `SQL*` export absent from the list ("unexpected export").
- `scripts/test.ps1` additionally checks `flex_odbc_setup.dll`'s
  `ConfigDSN`/`ConfigDSNW` both ways against a checked-in setup expected set.
  Do not add `ConfigDSN` names to `exported-symbols.txt` (client-simulator
  counts that file as driver exports).
- The synthetic-extra test exercises a pure comparison helper (expected vs
  actual name slices) with an extra name; it needs no synthetic DLL.
- Prefer no new Cargo dependency. PE export-directory parsing from the DLL file
  bytes is acceptable, as is an existing dependency.

Implementation belongs to the coder (`sdk/abi-tests/`, `scripts/`). This spec
defines the contract only; it adds no scenario, capture, `REQUIRED_SCENARIOS`,
or baseline change.

## Shared-list contract

`sdk/abi-tests/exported-symbols.txt` is the single source for the driver export
surface, consumed by client-simulator, the ABI test, and `scripts/test.ps1`.

- One export per line. The **first whitespace-delimited token is the symbol**;
  the only permitted optional token is a second token exactly `direct`, which
  marks a call client-simulator direct replay dispatches. Any other extra token
  is a format error.
- Blank lines and lines whose first non-whitespace character is `#` are
  ignored.
- Symbols are `SQL`-prefixed. Keep the current order (the file comment says it
  mirrors the export surface); the comparison itself is set-based, so order is
  not a behavioral dependency.
- No `ConfigDSN`/`ConfigDSNW` entries. The setup expected set is a separate
  checked-in file, recommended as `sdk/abi-tests/setup-exported-symbols.txt`,
  using the same line format with the two names and no `direct` token.
- Adding an entrypoint means adding one line here; removing one means deleting
  its line. No second private copy is permitted in the test or the script.

## Required ABI-test behavior (`sdk/abi-tests/tests/export_table.rs`)

1. **Read the shared list.** Parse `exported-symbols.txt` (compile-time
   `include_str!` or a runtime path under `CARGO_MANIFEST_DIR`); there is no
   private `EXPORTED` array. Derive the expected driver set from the first
   token of each non-blank, non-comment line.
2. **Load the actual export table.** Obtain the actual export names from the
   built DLL chosen by the existing `dll_path()` (debug or release, honoring
   `FLEX_ODBC_DLL`), by parsing the PE export directory from the DLL file bytes
   or another existing mechanism. Resolving names through `libloading` alone
   cannot enumerate extras.
3. **Filter.** Keep only actual names beginning `SQL`. Non-`SQL` exports are out
   of scope for this gate.
4. **Compare both directions** with one pure helper, e.g.
   `compare_exports(expected: &[&str], actual: &[&str]) -> { missing, unexpected }`:
   - `missing = expected - actual` → fail naming each missing symbol.
   - `unexpected = actual - expected` → fail naming each unexpected symbol.
   - Success reports the expected count (82 today).
5. **Synthetic-extra unit test.** Call the helper with a synthetic expected set
   and an actual set containing an extra name; assert the extra is reported as
   unexpected. Also cover the missing direction (an actual set lacking an
   expected name) so both directions are pinned without a synthetic DLL.
6. **List format/duplicate check.** Assert no duplicate symbols and that every
   symbol begins `SQL`; reject any line with a token other than the optional
   second `direct`. A duplicate would let a deletion hide behind a copy.
7. **Keep resolving.** The existing `exports_all_entrypoints` name resolution
   may remain as a loadability check; the bidirectional comparison is additive,
   not a replacement for proving the DLL loads and its exports resolve.

## Required `scripts/test.ps1` behavior

Keep the existing structure: release build first, `Find-Dumpbin`, warn and skip
when `dumpbin.exe` is unavailable, and run only after the build succeeds.

1. **Parse dumpbin output.** Run `dumpbin /nologo /exports <dll>` (stdout only;
   never merge stderr), extract the actual exported symbol names from the export
   section, and filter by prefix. Do not keep matching expected names as
   substrings of the raw output; that is what lets extras pass.
2. **Driver DLL (`flex_odbc.dll`).** Expected names come from
   `sdk/abi-tests/exported-symbols.txt` (first token, skip blank/`#`), actual
   names filtered to `SQL*`. Compare both ways:
   - `Missing exports: <names>` (keep the existing wording) when expected names
     are absent.
   - `Unexpected exports: <names>` when actual `SQL*` names are not listed.
   - On success print the expected count (82 today).
3. **Setup DLL (`flex_odbc_setup.dll`).** Expected names come from the separate
   checked-in setup set (`ConfigDSN`, `ConfigDSNW`), actual names filtered to
   `ConfigDSN*`. Compare both ways with `Missing setup exports:` and
   `Unexpected setup exports:` messages. Do not source these names from
   `exported-symbols.txt`.
4. **Failure messages name the offending symbols** (not just a count), so a
   CI failure identifies the extra or missing entry.

## What must not regress

- The driver export surface stays exactly the 82 `SQL*` names in
  `exported-symbols.txt`; the gate now rejects an accidental extra `SQL*`
  export as well as a missing one.
- client-simulator parsing (`tools/client-simulator/src/direct.rs:35-57`):
  first token is the symbol, optional second token `direct`, blank/`#` skipped;
  ANSI = symbols not ending in `W` (53 today), dispatch = `direct` symbols
  (16 today). The file format must stay compatible, and the file must stay the
  same single source.
- `sdk/abi-tests/tests/setup_exports.rs` continues to load the setup DLL and
  resolve `ConfigDSN`/`ConfigDSNW`.
- `cargo build -p flex-odbc` (debug or release) is sufficient for the ABI test;
  no new build product is required. No new Cargo dependency unless one already
  exists and is justified in the implementation report.
- No hand edits to `test-data/expected/*`; no `ConfigDSN` names in
  `exported-symbols.txt`.

## Acceptance checklist

- [ ] `cargo build -p flex-odbc` then
      `cargo test -p flex-odbc-abi-tests -- --test-threads=1` passes.
- [ ] The ABI test reads `exported-symbols.txt`; the private `EXPORTED` array
      is gone, leaving no second driver list.
- [ ] The bidirectional comparison passes on the current 82 exports and prints
      the count.
- [ ] The synthetic-extra unit test fails if the helper stops reporting
      unexpected names; a missing-direction case also fails when expected is
      omitted from actual.
- [ ] Temporarily appending a bogus `SQL*` name to `exported-symbols.txt` makes
      the ABI test and `scripts/test.ps1` fail with `missing`; temporarily
      deleting a name makes both fail with `unexpected`. Revert the file; it is
      not committed.
- [ ] `.\scripts\test.ps1` is green and reports 82 driver exports and both setup
      exports; a perturbed setup set fails in both directions.
- [ ] client-simulator still derives 53 ANSI and 16 direct calls from the file
      and its replay tests are green.
- [ ] `cargo fmt --all -- --check` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass.
- [ ] No new Cargo dependency (or an existing one, justified), and no change to
      `test-data/expected/*` or to the 82-name driver list.

## Conflicts / pending

None. There is no ODBC reference or capture for this gate; F5 fixes the
contract, and the 82-name surface is the current checked-in list.
