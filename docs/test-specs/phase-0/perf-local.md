# Local performance benchmark: crate, `--local` phases, JSON report, and `scripts/perf.ps1` (Phase 0)

This spec covers queued task `0-perf-core`. It creates the benchmark crate
`tools/perf` (package `flex-odbc-perf`, binary `flex-odbc-perf`) and
`scripts/perf.ps1`, and it freezes the `--local` report contract: CLI parsing,
the machine tag, the JSON report, host-local timing over an in-process mock
setup, and a report-only script.

Task `perf-measurement-integrity` (performance findings P1, P2, P3) revises the
shared contract recorded in this spec: the default p95 tolerance is 200% with
an optional per-phase override, every benchmark run does one discarded warm-up
process run, the report and machine tag record the workload keys
(`iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`) and artifact
identity (`commit`, optional `dll_sha256`/`jar_sha256`), and comparison
requires symmetric tag equality and rejects a phase missing from either side.

This is a **tooling** fixture, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, and no
`PENDING_REPLAY` work. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `docs/archive/deferred.md`, `sdk/`, `proto/`, `test-harness/`,
or `samples/` changes. The tester artifacts for the measurement-integrity
revision are this spec, `perf-mock.md`, and the P1/P2/P3 resolved lines in
`docs/audits/performance/agreed-findings.md`. No new baseline JSON is checked in; the
coder raises `tools/perf/baselines/java-h2.json`'s `tolerance_percent` from
50.0 to 200.0.

**Revision (P10/P11/P14, performance findings).** This spec now also carries
the `scripts/perf.ps1 -Profile` contract, the release-baseline contract, and
the P11/P14 pinning tests. The fixture commit edits this file,
`perf-mock.md`, and `docs/audits/performance/agreed-findings.md` only; the coder's
implementation commit edits `scripts/perf.ps1` and adds tests and the release
baselines. P11 and P14 were already satisfied by PR #812 (commit e79a7873);
only P10 needs implementation.

**Revision (perf-tag-identity-normalized, tooling).** After P3 added `commit`,
`dll_sha256`, and `jar_sha256` to `MachineTag`, the nightly DM gate's tag
matching rejected every run whose commit or artifact digest differed from the
baseline. This revision treats those three keys as provenance, exactly like
`cpu`: a **normalized** comparison (non-empty calibrator preference list, the
mock and sidecar targets) ignores `cpu`, `commit`, `dll_sha256`, and
`jar_sha256` entirely (value, presence, and absence); an **absolute**
comparison (empty calibrator list, `--local`) still requires every key,
including those four. The fixture commit edits this file, `perf-dm-nightly.md`,
`perf-mock.md`, and `java-sidecar-perf-target.md` only. The coder's
implementation commit edits `tools/perf/src/report.rs` only: the
`UNMATCHED_TAG_KEYS` set, the doc comments on `UNMATCHED_TAG_KEYS`, `compare`,
and `tag_matches`, and the unit tests named below. No ODBC reference fetch
applies: the benchmark tag-matching rule is host tooling, the ODBC Programmer's
Reference is silent on it, and there is no SQL Server scenario, capture,
`REQUIRED_SCENARIOS` change, or `PENDING_REPLAY` work. No `docs/archive/deferred.md`
entry: there is no capture/reference deviation.

**Revision (perf-ci-stage2, DEF-2026-12-24-perf-ci-stage2-compare-enforce).**
Stage 2 of the CI perf job compares the per-push `--local` and `--target mock
--dll` runs against the merge-base release baselines with `-Enforce
-RequireMatch`. Because `commit` is the git HEAD and changes on every push, it
is now ignored in **every** comparison (absolute and normalized); `cpu`,
`dll_sha256`, and `jar_sha256` stay ignored only when normalized. `--local`
remains absolute and still matches `cpu`, `os_build`, `logical_cores`,
`ram_bytes`, `rustc`, and the workload keys, so a different runner CPU model is
a tag mismatch (exit 4) that asks for a baseline refresh. The release baselines
are captured on the `windows-latest` runner by the `perf_release_capture`
dispatch job in `perf-benchmark.yml` and committed through a reviewed PR. This
revision edits this file, `perf-mock.md`, `perf-dm-nightly.md`,
`java-sidecar-perf-target.md`, `perf-ci-per-push.md`,
`docs/audits/performance/agreed-findings.md`, `docs/adr/0016-performance-benchmarking.md`,
`tools/perf/src/report.rs`, `tools/perf/src/machine.rs`,
`tools/perf/tests/local_acceptance.rs`, `tools/perf/tests/release_baselines.rs`,
the two workflows, and the release baselines.

**Revision (perf-ci-stage2 follow-up, 2026-12-24).** The first enforced run on
`main` (run 51664359145) landed on a runner with `AMD64 Family 25 Model 1`
while the baseline was captured on `AMD64 Family 25 Model 17`, with identical
OS build, core count, RAM, and rustc; the absolute `--local` comparison exited
4 on the CPU model alone. The hosted `windows-latest` pool mixes CPU models
(ADR 0016 decision 9), so `cpu` is now ignored in **every** comparison, like
`commit`: `ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu"]` and
`NORMALIZED_UNMATCHED_TAG_KEYS = ["dll_sha256", "jar_sha256"]`. `--local`
remains absolute and matches `os_build`, `logical_cores`, `ram_bytes`, `rustc`,
and the workload keys; the 200% default tolerance absorbs the CPU model
difference. This revision edits this file, `perf-mock.md`, `perf-dm-nightly.md`,
`java-sidecar-perf-target.md`, `perf-ci-per-push.md`,
`docs/audits/performance/agreed-findings.md`, `docs/adr/0016-performance-benchmarking.md`,
`tools/perf/src/report.rs`, `tools/perf/src/machine.rs`, and
`tools/perf/tests/local_acceptance.rs`.

**Revision (perf-ci-stage2 identity keys, 2026-12-24).** Owner decision
2026-12-24 (ADR 0016 §4, §8; `0016-performance-benchmarking-grill-notes.md`):
the machine-tag identity keys (`commit`, `dll_sha256`, `jar_sha256`) are
provenance only for **both** absolute and normalized comparisons, like `cpu`.
This supersedes the identity-key matching described in the two revisions above.
`ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu", "dll_sha256", "jar_sha256"]`
is ignored in every comparison (value, presence, and absence);
`NORMALIZED_UNMATCHED_TAG_KEYS` and the `normalized` matching parameter are
removed, and `tag_maps_match(&current, &baseline)` / `tag_matches` match every
other key symmetrically. An absolute comparison (an empty calibrator list,
`--local`) matches `os_build`, `logical_cores`, `ram_bytes`, `rustc`,
`cargo_profile`, and the workload keys; the per-push `--local` run carries no
artifact digests and the 200% default tolerance absorbs the runner CPU model
difference. The fixture commit edits this file, `perf-dm-nightly.md`,
`perf-mock.md`, `java-sidecar-perf-target.md`, `perf-ci-per-push.md`,
`docs/audits/performance/agreed-findings.md`, and the DEF entry (`docs/archive/deferred/`).
The coder's implementation commit edits `tools/perf/src/report.rs`,
`tools/perf/src/machine.rs`, `tools/perf/tests/local_acceptance.rs`, and
`tools/perf/tests/release_baselines.rs`: it folds the digests into
`ALWAYS_UNMATCHED_TAG_KEYS`, removes `NORMALIZED_UNMATCHED_TAG_KEYS` and the
`normalized` parameter, updates `symmetric_tag_match`,
`normalized_ignores_identity_keys`, and
`artifact_digest_presence_and_comparison`, renames
`commit_and_cpu_mismatch_is_not_a_tag_mismatch` to
`identity_keys_mismatch_is_not_a_tag_mismatch` and extends it to all four
keys, and adds a provenance-only comment in `release_baselines.rs`. This
revision also updates the P10 release-baseline section to the runner-captured
baselines landed in #980 (`mock-release.json` is the DLL-transport runner
capture matching the CI `perf` job). No ODBC reference fetch applies, and no
SQL Server scenario, capture, `REQUIRED_SCENARIOS` change, or `PENDING_REPLAY`
entry is added.

## Scope

In scope:

- the crate scaffolding, CLI parsing, machine tag, JSON report;
- `--local`: host-local timing over an in-process mock setup;
- `scripts/perf.ps1` report-only by default;
- the shared measurement-integrity contract for every benchmark target: 200%
  default and per-phase tolerance, the discarded warm-up process run, the
  workload and identity keys, symmetric tag matching, and the missing-phase
  error.

Out of scope: the `--target mock` and `--target sidecar` phase lists and
workloads (`perf-mock.md`, `java-sidecar-perf-target.md`), the Driver Manager
job (`perf-dm-nightly.md`), and any change to the conformance mock. The shared
report, machine-tag, tolerance, warm-up, and comparison contract in this spec
applies to every target.

## Normative sources

- The task's settled contract: the architect owns the crate membership, the
  `--local` mechanics, the data page, the phase list, the CLI, the report
  schema, the machine-tag/tolerance rules, and the script.
- The settled contract for task `perf-measurement-integrity`: the raised stock
  tolerance and per-phase override, the warm-up process run, the completed
  report comparison key, the artifact identity keys, and the comparison and
  test requirements below.
- The settled contract for task `perf-tag-identity-normalized` as amended by
  owner decision 2026-12-24 (`perf-ci-stage2`): `cpu`, `commit`, `dll_sha256`,
  and `jar_sha256` are provenance only and are ignored in every comparison
  (value, presence, and absence); every other key is matched symmetrically in
  absolute and normalized comparisons alike. No ODBC reference fetch is
  needed: the reference is silent on benchmark tag matching, and this is
  tooling, not an ODBC function.
- `docs/adr/0016-performance-benchmarking.md`: the design. This task
  implements only the `--local` row of ADR 0016 §2 and the report-only stage
  of §8. The architect amends §6 to describe the workspace-membership decision
  below; the spec describes the resulting behavior and does not edit the ADR.
- `docs/test-specs/phase-2/sql-get-data-c-data-types.md`: the implemented ANSI
  C-target matrix and the C structure sizes. Its SQLGetData reference digest is
  the same reference reused below.
- `.claude/rules/odbc-behavior.md`: the host-local behavior of every entrypoint
  the benchmark drives.

This task adds no ODBC entrypoint, return code, or SQLSTATE. The reference
below is reproduced so the coder does not fetch it; it decides the timed
pairs' expected returns, not the benchmark's shape.

## Reference digest

Verbatim from
[SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17).
Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetData(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   Col_or_Param_Num,
     SQLSMALLINT    TargetType,
     SQLPOINTER     TargetValuePtr,
     SQLLEN         BufferLength,
     SQLLEN *       StrLen_or_IndPtr);
```

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE (the rows this benchmark relies on)

When **SQLGetData** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. The *Col_or_Param_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL_GD_BOUND bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL_GD_ANY_COLUMN bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL_GD_ANY_ORDER bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the *Col_or_Param_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the value in the SQL_DESC_COUNT field of the ARD was less than the *Col_or_Param_Num* argument. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). (DM) The argument *Col_or_Param_Num* was 0, and the argument *TargetType* was not SQL_C_BOOKMARK for a fixed-length bookmark or SQL_C_VARBOOKMARK for a variable-length bookmark. |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returned SQL_PARAM_DATA_AVAILABLE, but **SQLGetData** was called, instead of **SQLParamData**. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col_or_Param_Num* argument was set to 0, and the driver was an ODBC 2.*x* driver. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL_GD_BLOCK bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2.*x*, and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in C Data Types in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |

### Argument rules

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.

*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes.

The driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data, such as
character or binary data. Note that the driver counts the null-termination
character when returning character data to \**TargetValuePtr*.
\**TargetValuePtr* must therefore contain space for the null-termination
character, or the driver will truncate the data.

When the driver returns fixed-length data, such as an integer or a date
structure, the driver ignores *BufferLength* and assumes the buffer is large
enough to hold the data. It is therefore important for the application to
allocate a large enough buffer for fixed-length data or the driver will write
past the end of the buffer.

**SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
*BufferLength* is less than 0 but not when *BufferLength* is 0.

*StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the length
or indicator value. If this is a null pointer, no length or indicator value is
returned. This returns an error when the data being fetched is NULL.

**SQLGetData** can return the following values in the length/indicator buffer:

- The length of the data available to return
- SQL_NO_TOTAL
- SQL_NULL_DATA

### Part reads

To retrieve data from a column in parts, the application calls **SQLGetData**
multiple times in succession for the same column. On each call, **SQLGetData**
returns the next part of the data. It is up to the application to reassemble
the parts, taking care to remove the null-termination character from
intermediate parts of character data. If there is more data to return or not
enough buffer was allocated for the terminating character, **SQLGetData**
returns SQL_SUCCESS_WITH_INFO and SQLSTATE 01004 (Data truncated). When it
returns the last part of the data, **SQLGetData** returns SQL_SUCCESS. If
**SQLGetData** is called after this, it returns SQL_NO_DATA.

When **SQLGetData** is called multiple times in succession for the same column,
the indicator is the length of the data available at the start of the current
call; that is, the length decreases with each subsequent call.

## Crate and workspace contract

The crate is a member of the root Cargo workspace so the acceptance command
`cargo run -q -p flex-odbc-perf -- --local` works from the repository root.

- Root `Cargo.toml`: add `"tools/perf"` to `[workspace] members`. Do not add it
  to `exclude`.
- `tools/perf/Cargo.toml`: package `flex-odbc-perf`; binary target
  `flex-odbc-perf` from `src/main.rs`; library target `flex_odbc_perf` from
  `src/lib.rs` so integration tests can call the internals; inherit
  `version.workspace`, `edition.workspace`, `rust-version.workspace`,
  `license.workspace`, and `[lints] workspace = true`.
- Dependencies (workspace deps only; no new native dependency):
  `flex-odbc = { path = "../../sdk" }`,
  `flex-odbc-proto = { path = "../../crates/flex-odbc-proto" }`,
  `serde.workspace = true`, `serde_json.workspace = true`,
  `sha2.workspace = true` (added by `perf-measurement-integrity` for the
  lowercase hex SHA-256 artifact digests; `sha2` is already a workspace
  dependency), and on Windows
  `windows-sys.workspace = true` with the features the machine tag needs
  (`Win32_Foundation`, `Win32_System_SystemInformation`; add a feature module
  if a chosen API lives elsewhere). Dev-dependency: `tempfile.workspace =
  true`. Do not add `libloading`, `odbc32`, chrono, or a TLS/protokio crate in
  this task.
- `src/main.rs` is thin: `fn main() -> ExitCode { flex_odbc_perf::run(std::env::args_os()) }`.

ADR 0016 decision 6's intent ("the default clippy and test gates do not build
it") is preserved by exclusion, not by a second workspace. The following
commands gain `--exclude flex-odbc-perf` (the architect edits the scripts; the
coder does not widen this list):

- `scripts/gate.ps1`: `cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings`
- `scripts/test.ps1`: `cargo test -q --workspace --exclude flex-odbc-perf --no-run`
- `scripts/test.ps1`: `cargo test -q --workspace --exclude flex-odbc-perf -- --test-threads=1`

`cargo fmt --all -- --check` is unchanged and still checks the crate. The crate
is built and tested explicitly with `cargo build -p flex-odbc-perf`,
`cargo test -p flex-odbc-perf`, and
`cargo clippy -p flex-odbc-perf --all-targets -- -D warnings`. Because
`[lints] workspace = true` denies undocumented unsafe blocks, every `unsafe`
call in the crate carries a `SAFETY` comment.

## CLI contract

```text
flex-odbc-perf --local [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce]
```

- `--local` is required in this task. No argument is a usage error.
- Defaults: `--iterations 30`, `--warmup 5`, `--out` absent means **stdout**.
- `--iterations N`: integer `>= 1`. `--warmup N`: integer `>= 0`. A missing,
  non-numeric, or out-of-range value is a usage error.
- `--out PATH`: write the JSON report to that file (creating missing parent
  directories) and keep stdout empty. Without `--out`, write the JSON report
  to stdout.
- `--compare BASELINE` and `--enforce`: see "Comparison and enforcement".
  `--enforce` without `--compare` is a usage error.
- Value flags may appear once; a duplicate is a usage error. `--enforce` may
  appear once.
- The `--local` form accepts only the flags above. `--target`, `--dm`,
  `--library`, `--dll`, `--sidecar`, `--scan-rows`, `--environments`, and
  `--skip-lob` belong to the mock, sidecar, and DM contracts
  (`perf-mock.md`, `java-sidecar-perf-target.md`, `perf-dm-nightly.md`); with
  `--local` they are usage errors naming the flag, never silently ignored. The
  run also accepts `--require-match` with `--compare` (`perf-dm-nightly.md`),
  which the warm-up child does not receive. Any other unknown flag is a usage
  error.
- `--help`/`-h` prints the usage line to stdout and exits 0.
- The short human summary always goes to stderr. Stdout carries only the JSON
  report (when `--out` is absent), so a caller can pipe or capture it.
- Exit codes: `0` success (including a regression in report-only mode and a
  machine-tag mismatch under `--enforce`); `2` usage error; `3` an enforced
  regression; `1` any other runtime failure (I/O, malformed baseline, bad
  `schema`).

A usage error writes a message that names the flag and the reason to stderr,
writes no report, and exits 2.

## JSON report schema

Top level (all required): `schema` (integer, `1`), `mode` (`"local"`);
`generated_at` (RFC3339 UTC string); `iterations` (integer); `warmup`
(integer); `scan_rows` (integer; `options.scan_rows`, default `1,000,000` and
unused for `--local`); `environments` (integer; `options.environments`, default
`4` and unused for `--local`); `mock_mode` (string; `"none"` for `--local` and
`--target sidecar`, and the effective `MOCK_SIDECAR_MODE` for `--target mock`);
`cargo_profile` (`"debug"` or `"release"`, from `cfg!(debug_assertions)`);
`machine_tag` (object); `phases` (array). With `--compare` only: `comparison`
(object) and, when a comparison re-ran regressed phases, `retry` (object;
absent otherwise).

Per phase (all required): `name` (string), `samples` (integer, equals
`iterations`), `p50_ns` / `p95_ns` / `p99_ns` (f64 nanoseconds),
`throughput_per_sec` (f64).

Full example (values illustrative; the phase list is truncated here only for
size — a real report carries all 26 phases in the table order). `dll_sha256`
and `jar_sha256` are absent for `--local`:

```json
{
  "schema": 1,
  "mode": "local",
  "generated_at": "2026-12-23T14:05:09Z",
  "iterations": 30,
  "warmup": 5,
  "scan_rows": 1000000,
  "environments": 4,
  "mock_mode": "none",
  "cargo_profile": "debug",
  "machine_tag": {
    "os": "windows",
    "os_build": "22631",
    "arch": "x86_64",
    "cpu": "Intel64 Family 6 Model 154 Stepping 3, GenuineIntel",
    "logical_cores": 20,
    "ram_bytes": 34359738368,
    "rustc": "rustc 1.100.1 (f9d1c9b0f 2025-11-14)",
    "cargo_profile": "debug",
    "iterations": 30,
    "warmup": 5,
    "scan_rows": 1000000,
    "environments": 4,
    "mock_mode": "none",
    "commit": "0123456789abcdef0123456789abcdef01234567"
  },
  "phases": [
    {
      "name": "local.getdata.char",
      "samples": 30,
      "p50_ns": 1234.0,
      "p95_ns": 2345.0,
      "p99_ns": 3456.0,
      "throughput_per_sec": 810372.8
    },
    {
      "name": "local.getdata.wchar",
      "samples": 30,
      "p50_ns": 1456.0,
      "p95_ns": 2678.0,
      "p99_ns": 3901.0,
      "throughput_per_sec": 686813.2
    }
  ],
  "comparison": {
    "matched": true,
    "tolerance_percent": 200.0,
    "phases": [
      {
        "name": "local.getdata.char",
        "baseline_p95_ns": 2000.0,
        "current_p95_ns": 2345.0,
        "delta_percent": 17.25,
        "tolerance_percent": 200.0,
        "regressed": false
      }
    ]
  }
}
```

`phases` is ordered exactly as the phase table below. `samples` is the fixed
iteration count; every recorded sample is kept (no outlier discard). Write the
report with a trailing newline (pretty JSON is allowed and recommended).

Optional top-level `retry` (present only when a comparison re-ran regressed
phases; `skip_serializing_if = "Option::is_none"`): `attempts` (integer,
`1..=3`, the number of retry rounds performed) and `phases` (array of strings,
the re-run phase names in report order). Example:

```json
"retry": {
  "attempts": 1,
  "phases": ["local.info"]
}
```

### `machine_tag`

Required keys and sources (no new native dependency):

| Key | Type | Source |
| --- | --- | --- |
| `os` | string | `std::env::consts::OS` (`"windows"`) |
| `os_build` | string | Windows build number as a decimal string (for example `"22631"`) via `RtlGetVersion`/`GetVersionExW`; `"unknown"` only if the API fails |
| `arch` | string | `std::env::consts::ARCH` (`"x86_64"`) |
| `cpu` | string | `PROCESSOR_IDENTIFIER` (Windows sets it) or an OS API; `"unknown"` if absent |
| `logical_cores` | integer | `std::thread::available_parallelism()` (minimum 1) |
| `ram_bytes` | integer | `GlobalMemoryStatusEx().ullTotalPhys` (`u64`) |
| `rustc` | string | first line of `rustc -vV`; `"unknown"` if the command fails |
| `cargo_profile` | string | `cfg!(debug_assertions)` → `"debug"`, else `"release"`; equals the top-level field |
| `iterations` | integer | the run's `iterations`; equals the top-level field |
| `warmup` | integer | the run's `warmup`; equals the top-level field |
| `scan_rows` | integer | the run's `scan_rows`; equals the top-level field (default `1,000,000`; unused for `--local` and `--target sidecar`) |
| `environments` | integer | the run's `environments`; equals the top-level field (default `4`; unused for `--local`) |
| `mock_mode` | string | effective `MOCK_SIDECAR_MODE` for `--target mock`: `"ok"` when unset or empty, `"bench"`, or `"bench-floor"`; any other value maps to `"ok"`. `"none"` for `--local` and `--target sidecar` |
| `commit` | string | `FLEX_ODBC_PERF_COMMIT` when set and non-empty; else the trimmed output of `git rev-parse HEAD`; else `"unknown"` (git missing, failing, or empty) |

Optional keys and sources (`skip_serializing_if = "Option::is_none"`):

| Key | Type | Source |
| --- | --- | --- |
| `target` | string | `"mock"` or `"sidecar"` (from `perf-mock.md` / the sidecar spec); absent for `--local` |
| `transport` | string | `"library"`, `"dll"`, or `"dm"`; absent for `--local` |
| `sidecar` | string | the exact `--sidecar` command line for `--target sidecar`; absent otherwise |
| `dm_version` | string | the loaded `odbc32.dll` version for `--dm`; absent otherwise |
| `driver_registered` | bool | whether the real ODBC keys resolve the DSN's driver to an existing DLL for `--dm`; absent otherwise |
| `dll_sha256` | string | lowercase hex SHA-256 of the DLL file: hash `PATH` for `--dll PATH`, hash `FLEX_ODBC_DLL` for `--dm`; absent for `--library` and `--local` |
| `jar_sha256` | string | lowercase hex SHA-256 of the sidecar JAR: present for `--target sidecar` when the sidecar command contains a whitespace-separated token ending in `.jar` that resolves to an existing file (the first such token when more than one qualifies); absent otherwise, including `--target mock` and `--local` |

The first eight required keys are the 0-perf-core tag; the next six required
keys and the two digest keys are added by `perf-measurement-integrity`. The
optional `target`, `transport`, `sidecar`, `dm_version`, and
`driver_registered` keys are unchanged from the mock, sidecar, and DM specs.

The machine tag is assembled once before the timed phases. Tag assembly may run
`git rev-parse HEAD` and `rustc -vV` subprocesses and read the referenced DLL or
JAR for hashing, all outside every timed region. Before the recorded run,
`lib.rs::run` also executes one discarded warm-up process run (see "Warm-up
process run"); `--local` timing itself spawns no sidecar, TLS, IPC, or child
process.

### Machine-tag matching and `comparison`

The `--compare` baseline is a prior report JSON that may additionally carry a
top-level `tolerance_percent` (f64; default `200.0` when absent) and an optional
per-phase `tolerance_percent` (f64, serde default `None`) on a phase entry. It
must have `schema: 1`, `mode`, `machine_tag`, and `phases`; otherwise the tool
exits 1 with a stderr message and writes no report. `parse_baseline` keeps
reading `tolerance_percent`, `machine_tag`, and `phases`; the workload keys are
carried in the tag.

- `matched` is true only when the current tag and the baseline tag are
  **symmetrically equal**: for every key in either tag, the key must be present
  and equal in both tags, except the four provenance keys in
  `ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu", "dll_sha256", "jar_sha256"]`,
  which are ignored in **every** comparison (absolute and normalized): the git
  HEAD changes on every push, the hosted runner pool mixes CPU models, and the
  artifact digests identify a build without pinning it. An ignored key matches
  regardless of value, presence, or absence on either side. There is no
  separate normalized ignore set: `NORMALIZED_UNMATCHED_TAG_KEYS` and the
  `normalized` parameter are removed, so an **absolute** comparison (an empty
  calibrator list, `--local`) and a **normalized** comparison (a non-empty
  calibrator preference list: the mock and sidecar targets) use the same tag
  rule and match every key outside `ALWAYS_UNMATCHED_TAG_KEYS` — `os`,
  `os_build`, `arch`, `logical_cores`, `ram_bytes`, `rustc`, `cargo_profile`,
  the workload keys (`iterations`, `warmup`, `scan_rows`, `environments`,
  `mock_mode`), and the per-target keys — symmetrically. A key outside that
  set missing from either side is a mismatch, as is a different value, so an
  extra baseline key or an extra current key is a mismatch. A mismatch is
  reported (`comparison.matched = false`, `comparison.phases = []`) and is
  never a gate failure. In `tools/perf/src/report.rs`, `tag_maps_match` and
  `tag_matches` apply `ALWAYS_UNMATCHED_TAG_KEYS` unconditionally, and the doc
  comments on `ALWAYS_UNMATCHED_TAG_KEYS`, `compare`, `tag_maps_match`, and
  `tag_matches` state this rule.
- When `matched` is true, calibrator selection (the normalized targets only)
  requires a common candidate from the preference list; no common candidate is
  a runtime failure (exit 1) naming the side lacking one. Then every current
  phase except the chosen calibrator must have a baseline entry, and every
  baseline phase except the chosen calibrator must have a current entry;
  otherwise `compare` returns `Err` naming the missing phase and the side it
  is missing from (`baseline` or `run`). That is a runtime failure (exit 1,
  writes no report), never a gate verdict. A phase missing from either side is
  never silently skipped.
- The legacy calibrator fallback applies only when both sides lack the new
  calibrator: a legacy baseline that lacks the new calibrator while the run
  includes it chooses the legacy calibrator and then fails the missing-phase
  check on the run's new-calibrator phase. The unit test case "a legacy
  baseline lacking the new calibrator falls back to the next candidate" is
  revised accordingly.
- `delta_percent = 100.0 * (current_p95_ns - baseline_p95_ns) /
  baseline_p95_ns`, as f64. If `baseline_p95_ns <= 0`, `delta_percent = 0.0`.
  A normalized comparison (the mock and sidecar targets, `perf-dm-nightly.md`)
  divides `current_p95_ns` by `comparison.scale` first and adds
  `comparison.calibrator`; `--local` is absolute, so it writes no
  `calibrator` and `scale = 1.0`.
- `gated = baseline_p95_ns >= 100_000` (the 100 µs gate floor): a sub-floor
  phase is reported but cannot gate, because at that scale the p95 measures
  timer granularity and syscall jitter.
- The effective tolerance for a compared phase is its baseline per-phase
  `tolerance_percent` override when present, else the baseline top-level
  `tolerance_percent` (default `200.0`). Each `comparison.phases` entry copies
  that effective tolerance. A baseline may record per-phase tolerances at
  least the observed three-run spread (at least 2x / 200% on noisy phases).
- `regressed = gated && delta_percent > tolerance_percent` (strictly greater).
- `--enforce` exits 3 when any entry has `regressed = true`; otherwise 0.
  Report-only mode always exits 0. `comparison.matched = false` never gates.
- The default tolerance is 200% (2x), raised from the provisional 50%.
  `--enforce` remains opt-in; with the raised tolerance and the warm-up
  process run, `--enforce` gates on the effective tolerance. No new baseline
  JSON is checked in by this task; the existing
  `tools/perf/baselines/java-h2.json` raises its recorded
  `tolerance_percent` from 50.0 to 200.0, and the DM baselines keep their
  recorded 30.0.

## `--local` setup contract

No sidecar, no TLS, no IPC, and no child process during timing (the one
`rustc -vV` machine-tag subprocess runs once, before every timed region).
`--local` builds the prepared result in-process through the SDK's public
surface, once, outside every timed region. The coder uses only these public
SDK items; it does not reimplement conversion or add SDK code:

- `flex_odbc::odbc::handles::{alloc_env, alloc_dbc, alloc_stmt, get_dbc,
  get_stmt, to_handle}` create a real ENV/DBC/STMT handle trio. `alloc_env()`
  registers an environment with an empty channel; it does not discover or
  connect. Call `alloc_dbc(env_id, 0)` (connection id 0 is local-only) and
  `alloc_stmt(dbc_id)`.
- `flex_odbc::odbc::handles::get_dbc(dbc_id)` returns the `Connection`; store
  `true` into its public `connected` and `ever_connected` atomics with
  `Ordering::Release`. This is the in-process mock setup: an open-connection
  state without a sidecar, so the host-local entrypoints that gate on
  connection state run. Do not send any request.
- Build one `flex_odbc_proto::Result` (the columns) and one
  `flex_odbc_proto::Page` (the rows) from the data page below, and install
  them on the statement with its public
  `install_catalog_result(result, page, false)` method. This materializes the
  IRD and marks the statement executed. Keep pristine clones of the result and
  page for the per-iteration reset.
- Drive the real ANSI C entrypoints from `flex_odbc::odbc::ffi`:
  `SQLBindCol`, `SQLFetch`, `SQLGetData`, `SQLGetTypeInfo`,
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLGetInfo`,
  `SQLGetFunctions`, `SQLGetDescField`, `SQLSetDescField`, `SQLGetDescRec`,
  `SQLCopyDesc`, `SQLGetDiagRec`, `SQLGetDiagField`. Setup also uses
  `SQLGetStmtAttr` to obtain the implicit ARD/IRD handles and
  `SQLFreeStmt(SQL_CLOSE)` for the type-info reset.
- All output buffers are allocated and all bindings, handle lookups, and
  descriptor-handle lookups are done in setup, outside the clock. The coder
  may hold whatever buffers it needs.

Geometry: one ENV and one connected DBC for the run; each phase allocates its
own fresh statement (and frees it after) so ARD bindings, descriptor
mutation, and cursor state never leak between phases. `install_catalog_result`
is called on the fresh statement before the phase's setup.

The `SQLGetStmtAttr` calls that yield the implicit descriptor handles are
`SQL_ATTR_IMP_ROW_DESC` (for `local.descriptor.get` and `.copy`'s source) and
`SQL_ATTR_APP_ROW_DESC` (for `.set` and `.copy`'s target), with an 8-byte
output buffer and a string-length buffer.

## Data page

One all-types buffered page, ANSI result data only: no wide/UTF-16 result
matrix and no emoji. Text is ASCII. The page has four rows so every family
carries a normal value, a NULL, an empty-string value where meaningful, and a
long value that forces multi-call reads. Row 0 is the timed row for every
`local.getdata.*` phase except `char_parts`; rows 1-3 are read only by the
acceptance sanity checks.

### Columns

`Column` fields are `name`, `type_code`, `column_size` (u64),
`decimal_digits`, `nullable`.

| # | Name | SQL type (`type_code`) | `column_size` | `decimal_digits` | Nullable |
| --- | --- | --- | --- | --- | --- |
| 1 | `varchar_col` | `SQL_VARCHAR` 12 | 512 | 0 | yes |
| 2 | `wvarchar_col` | `SQL_WVARCHAR` -9 | 64 | 0 | yes |
| 3 | `numeric_text_col` | `SQL_VARCHAR` 12 | 16 | 0 | yes |
| 4 | `bit_col` | `SQL_BIT` -7 | 1 | 0 | yes |
| 5 | `decimal_col` | `SQL_DECIMAL` 3 | 10 | 2 | yes |
| 6 | `integer_col` | `SQL_INTEGER` 4 | 10 | 0 | yes |
| 7 | `double_col` | `SQL_DOUBLE` 8 | 15 | 0 | yes |
| 8 | `timestamp_col` | `SQL_TYPE_TIMESTAMP` 93 | 23 | 3 | yes |
| 9 | `date_value_col` | `SQL_TYPE_TIMESTAMP` 93 | 19 | 0 | yes |
| 10 | `binary_col` | `SQL_VARBINARY` -3 | 8 | 0 | yes |

`numeric_text_col` exists so the character-to-numeric conversion has a valid
text source for numeric C targets; `varchar_col`'s `"Alice"` is a valid
character source but not a valid numeric literal.

`date_value_col` carries midnight timestamp components so
`SQL_C_TYPE_DATE` is a clean success. The host's typed-cell validation
(`sdk/src/odbc/convert/value.rs::validate_family`) accepts
`SqlValue::Timestamp` only for `SQL_TYPE_TIMESTAMP`, and the proto `Value`
has no date-only or time-only variant, so a `SQL_TYPE_DATE`/`SQL_TYPE_TIME`
source column cannot be installed through `install_catalog_result`. The date
and time families are exercised as the ANSI C targets `SQL_C_TYPE_DATE` and
`SQL_C_TYPE_TIME` against these timestamp sources.

### Rows

`Page { rows, has_more: false, first_row: 1, row_count: 4 }`. With
`install_catalog_result(..., false)` the cursor is forward-only and ignores
the snapshot fields. A NULL cell is `Cell { null: true, value: None }`; a
non-NULL cell carries exactly one `Value` variant.

| Column | Row 0 (normal) | Row 1 (NULL) | Row 2 (empty / zero) | Row 3 (variant) |
| --- | --- | --- | --- | --- |
| `varchar_col` | text `"Alice"` | NULL | text `""` | text: 300 ASCII `x` characters (long; multi-call) |
| `wvarchar_col` | text `"Bob"` | NULL | text `""` | text `"Bob"` |
| `numeric_text_col` | text `"1"` | NULL | text `""` | text `"1"` |
| `bit_col` | bit `true` | NULL | bit `false` | bit `true` |
| `decimal_col` | decimal unscaled 500000, scale 2 (5000.00) | NULL | decimal unscaled 0, scale 2 (0.00) | decimal unscaled 1234, scale 2 (12.34) |
| `integer_col` | integer 42 | NULL | integer 0 | integer -7 |
| `double_col` | double 4.5 | NULL | double 0.0 | double -3.25 |
| `timestamp_col` | timestamp 2023-01-15 10:30:00.000 | NULL | timestamp 2023-01-15 00:00:00.000 | timestamp 2024-02-29 23:59:59.500 |
| `date_value_col` | timestamp 2023-01-15 00:00:00 | NULL | timestamp 2023-01-15 00:00:00 | timestamp 2024-02-29 00:00:00 |
| `binary_col` | binary `00 01 FF` | NULL | binary empty (0 bytes) | binary `DE AD BE EF` |

`Result.columns` is the table order. `Row.cells` is in column order and
`Row.bookmark` is 0. Build the typed values with
`flex_odbc_proto::{Column, Cell, Row, Value, DecimalValue, TimestampValue,
value}`.

## Phases

Each phase has a stable report name. A sample is one execution of the timed
call sequence; `samples = iterations`. Setup is outside the clock. A phase
that consumes cursor state resets outside the clock exactly as stated; the
timed call never includes the reset.

| Phase | Timed call sequence (one sample) | Reset outside the clock |
| --- | --- | --- |
| `local.getdata.char` | one `SQLFetch`, then one `SQLGetData(col, SQL_C_CHAR, buf[512], &ind)` per column in the char set | reinstall result+page on the phase statement |
| `local.getdata.wchar` | one `SQLFetch`, then one `SQLGetData(col, SQL_C_WCHAR, buf[512], &ind)` per column in the wchar set | reinstall result+page |
| `local.getdata.sint8` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_STINYINT` per column in its set | reinstall result+page |
| `local.getdata.uint8` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_UTINYINT` per column in its set | reinstall result+page |
| `local.getdata.sint16` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_SSHORT` per column in its set | reinstall result+page |
| `local.getdata.uint16` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_USHORT` per column in its set | reinstall result+page |
| `local.getdata.sint32` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_SLONG` per column in its set | reinstall result+page |
| `local.getdata.uint32` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_ULONG` per column in its set | reinstall result+page |
| `local.getdata.sint64` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_SBIGINT` per column in its set | reinstall result+page |
| `local.getdata.uint64` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_UBIGINT` per column in its set | reinstall result+page |
| `local.getdata.float` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_FLOAT` per column in its set | reinstall result+page |
| `local.getdata.double` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_DOUBLE` per column in its set | reinstall result+page |
| `local.getdata.bit` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_BIT` per column in its set | reinstall result+page |
| `local.getdata.date` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_TYPE_DATE` per column in its set | reinstall result+page |
| `local.getdata.time` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_TYPE_TIME` per column in its set | reinstall result+page |
| `local.getdata.timestamp` | one `SQLFetch`, then one `SQLGetData` with `SQL_C_TYPE_TIMESTAMP` per column in its set | reinstall result+page |
| `local.getdata.char_parts` | `SQLGetData(1, SQL_C_CHAR, buf[8], &ind)` repeatedly until the return is `SQL_SUCCESS`; all part-reads of one cell | reinstall result+page, then `SQLFetch` four times to position row 3 |
| `local.getdata.char_parts_probe` | one `SQLGetData(1, SQL_C_CHAR, buf[8], &ind)` probe, then one continuation `SQLGetData(1, SQL_C_CHAR, buf[512], &ind)` | reinstall result+page, then `SQLFetch` four times to position row 3 |
| `local.bindcol.fetch` | one `SQLFetch` (writes every ARD binding) | reinstall result+page (bindings survive) |
| `local.descriptor.get` | `SQLGetDescField(ird, 1, SQL_DESC_TYPE, &val, 8, null)` | none (read-only) |
| `local.descriptor.set` | `SQLSetDescField(ard, 0, SQL_DESC_ARRAY_SIZE, one, 0)` | none (idempotent, fixed value 1) |
| `local.descriptor.copy` | `SQLCopyDesc(ird, ard)` | none (idempotent); fresh statement per phase |
| `local.metadata.typeinfo` | `SQLGetTypeInfo(stmt, SQL_ALL_TYPES)`, then seven `SQLFetch` calls | `SQLFreeStmt(stmt, SQL_CLOSE)` before each sample |
| `local.metadata.describe` | `SQLNumResultCols` once; per column one `SQLDescribeCol` (256-byte name buffer) and one `SQLColAttribute(SQL_DESC_NAME, 256-byte buffer)` and one `SQLColAttribute(SQL_DESC_TYPE, SQLLEN)` | none |
| `local.info` | `SQLGetInfo` for `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DRIVER_ODBC_VER`, `SQL_MAX_CONCURRENT_ACTIVITIES`, `SQL_ACTIVE_STATEMENTS`, `SQL_GETDATA_EXTENSIONS`; then `SQLGetFunctions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap[250])` | none |
| `local.diagnostics` | `SQLDescribeCol(stmt, 11, ...)` (expect `SQL_ERROR`/`07009`), then `SQLGetDiagRec(SQL_HANDLE_STMT, stmt, 1, ...)`, then `SQLGetDiagField(SQL_HANDLE_STMT, stmt, 1, SQL_DIAG_SQLSTATE, ...)` | none (each sample re-posts the diagnostic) |

"Reinstall result+page" means
`install_catalog_result(result.clone(), page.clone(), false)` on the phase
statement and an assertion that it returns `SQL_SUCCESS`.

`local.getdata.char_parts`: the long cell is 300 bytes at row 3. With
`BufferLength = 8` the driver copies seven bytes per call and NUL-terminates.
There are 43 calls: calls 1-42 return `SQL_SUCCESS_WITH_INFO`/`01004` with the
indicator decreasing 300, 293, ..., 13, and call 43 returns `SQL_SUCCESS` with
indicator 6. Reassembling the parts yields the 300 `x` bytes.

`local.getdata.char_parts_probe` reads the same row-3 cell with a changed
`BufferLength`: the 8-byte probe returns `SQL_SUCCESS_WITH_INFO`/`01004` with
indicator 300 and the first 7 `x` bytes; the 512-byte continuation returns
`SQL_SUCCESS` with indicator 293 and the remaining 293 `x` bytes. It was added
by the read-path task (#748), making the phase list 26 names; `local::PHASES`
in `tools/perf/src/local.rs` is authoritative.

`local.bindcol.fetch` bindings, one per column, all defined conversions and
clean on row 0:

| Column | C target | Buffer |
| --- | --- | --- |
| `varchar_col` | `SQL_C_CHAR` | 64 bytes |
| `wvarchar_col` | `SQL_C_WCHAR` | 64 bytes |
| `numeric_text_col` | `SQL_C_CHAR` | 16 bytes |
| `bit_col` | `SQL_C_BIT` | 1 byte |
| `decimal_col` | `SQL_C_DOUBLE` | 8 bytes |
| `integer_col` | `SQL_C_SLONG` | 4 bytes |
| `double_col` | `SQL_C_DOUBLE` | 8 bytes |
| `timestamp_col` | `SQL_C_TYPE_TIMESTAMP` | 16-byte struct |
| `date_value_col` | `SQL_C_TYPE_DATE` | 6-byte struct |
| `binary_col` | `SQL_C_CHAR` | 16 bytes |

Bind an `SQLLEN` indicator per column. `SQLBindCol` is called in setup;
`install_catalog_result` preserves ARD bindings, so the per-iteration reinstall
does not re-bind.

The date/time output buffers are `#[repr(C)]` structs defined in the perf crate
mirroring `DATE_STRUCT` (six `u16`), `TIME_STRUCT` (six `u16`), and
`TIMESTAMP_STRUCT` (`i16, u16, u16, u16, u16, u16, u32`), matching
`docs/test-specs/phase-2/sql-get-data-c-data-types.md`. Fixed targets ignore
`BufferLength`; allocate at least the C type's size.

## Timed C-target source sets and expected outcomes

Every timed pair is a defined conversion that returns `SQL_SUCCESS` on row 0.
Warnings (`01S07`, `01004`) and errors (`07006`, `22003`) are conversion-
correctness concerns already covered by the SDK's conversion tests; the
benchmark does not time error paths. Column symbols: V `varchar_col`,
W `wvarchar_col`, N `numeric_text_col`, B `bit_col`, D `decimal_col`,
I `integer_col`, F `double_col`, T `timestamp_col`, Z `date_value_col`,
X `binary_col`.

| Phase (C target) | Source columns | Buffer / indicator |
| --- | --- | --- |
| `local.getdata.char` (`SQL_C_CHAR`) | V W N B D I F T Z X | 512 bytes; indicator = converted bytes |
| `local.getdata.wchar` (`SQL_C_WCHAR`) | V W N B D I F T Z X | 512 bytes; indicator = UTF-16LE bytes |
| `local.getdata.sint8` (`SQL_C_STINYINT`) | N I B | 1 byte; indicator 1 |
| `local.getdata.uint8` (`SQL_C_UTINYINT`) | N I B | 1 byte; indicator 1 |
| `local.getdata.sint16` (`SQL_C_SSHORT`) | N I B D | 2 bytes; indicator 2 |
| `local.getdata.uint16` (`SQL_C_USHORT`) | N I B D | 2 bytes; indicator 2 |
| `local.getdata.sint32` (`SQL_C_SLONG`) | N I B D | 4 bytes; indicator 4 |
| `local.getdata.uint32` (`SQL_C_ULONG`) | N I B D | 4 bytes; indicator 4 |
| `local.getdata.sint64` (`SQL_C_SBIGINT`) | N I B D | 8 bytes; indicator 8 |
| `local.getdata.uint64` (`SQL_C_UBIGINT`) | N I B D | 8 bytes; indicator 8 |
| `local.getdata.float` (`SQL_C_FLOAT`) | N I B D F | 4 bytes; indicator 4 |
| `local.getdata.double` (`SQL_C_DOUBLE`) | N I B D F | 8 bytes; indicator 8 |
| `local.getdata.bit` (`SQL_C_BIT`) | N B | 1 byte; indicator 1 |
| `local.getdata.date` (`SQL_C_TYPE_DATE`) | Z | 6-byte struct; indicator 6 |
| `local.getdata.time` (`SQL_C_TYPE_TIME`) | T Z | 6-byte struct; indicator 6 |
| `local.getdata.timestamp` (`SQL_C_TYPE_TIMESTAMP`) | T Z | 16-byte struct; indicator 16 |

The `SQL_C_CHAR` values on row 0 are `"Alice"`, `"Bob"`, `"1"`, `"1"`,
`"5000.00"`, `"42"`, `"4.5"`, `"2023-01-15 10:30:00.000"`,
`"2023-01-15 00:00:00"`, and `"0001FF"`. The `SQL_C_WCHAR` values are the same
ASCII text encoded as UTF-16LE.

`local.descriptor.get` expects `SQL_DESC_TYPE` for record 1 (a numeric field;
`SQLGetDescField` ignores `BufferLength` for it). `local.descriptor.set` sets
the implicit ARD header `SQL_DESC_ARRAY_SIZE` to `1`. `local.descriptor.copy`
copies the implicit IRD to the implicit ARD; the IRD source is valid because
`install_catalog_result` marked the statement executed, and the ARD is a
legal target.

`local.metadata.typeinfo` asserts the install returned `SQL_SUCCESS` and that
the seven fetches return `SQL_SUCCESS` (the type catalog is
`SQL_WVARCHAR`, `SQL_BIT`, `SQL_DECIMAL`, `SQL_INTEGER`, `SQL_DOUBLE`,
`SQL_VARCHAR`, `SQL_TYPE_TIMESTAMP` in `DATA_TYPE` order).

`local.metadata.describe` output buffers: `SQLNumResultCols` takes a 2-byte
`SQLSMALLINT`; `SQLDescribeCol` takes a 256-byte name buffer, a 2-byte
`SQLSMALLINT` type, an 8-byte `SQLULEN` size, a 2-byte `SQLSMALLINT` digits,
and a 2-byte `SQLSMALLINT` nullable; `SQLColAttribute` takes a 256-byte
character buffer for `SQL_DESC_NAME` and an 8-byte `SQLLEN` for
`SQL_DESC_TYPE`.

`local.info` uses only host-owned values; it must not ask
`SQL_DBMS_NAME`/`SQL_DBMS_VER`, which are sidecar-forwarded and fail without a
sidecar. Character InfoTypes use a 256-byte buffer,
`SQL_MAX_CONCURRENT_ACTIVITIES`/`SQL_ACTIVE_STATEMENTS` use a 2-byte
`SQLUSMALLINT`, `SQL_GETDATA_EXTENSIONS` uses a 4-byte `SQLUINTEGER`, and the
`SQLGetFunctions` bitmap is 250 `SQLUSMALLINT` words (500 bytes).

`local.diagnostics` expects `SQLDescribeCol` at column 11 (`07009`) and
successful `SQLGetDiagRec`/`SQLGetDiagField` reads of record 1. Its buffers are
a 6-byte SQLSTATE, a 4-byte `SQLINTEGER` native error, a 256-byte message,
and `SQLLEN` length outputs.

## Metrics

- Warm-up: `warmup` iterations run the same reset+timed sequence and are not
  recorded.
- Samples: `iterations` fixed iterations. Each sample is the elapsed
  `std::time::Instant` duration of the timed call sequence, in nanoseconds as
  `u64`, converted to `f64` for the report. No outlier is discarded.
- Percentiles use the nearest-rank method on the ascending sorted samples:
  `p = sorted[ceil(p * n) - 1]`, 1-based, clamped to `n - 1`. There is no
  interpolation. For `n = 30`, `p50` is the 15th, `p95` the 29th, and `p99`
  the 30th sample.
- `throughput_per_sec = 1_000_000_000.0 / p50_ns` (phase executions per
  second), or `0.0` when `p50_ns <= 0`.
- The default `iterations = 30` satisfies the "at least 30 fixed iterations"
  policy. A smaller value is a smoke/dev run; the report records the actual
  count.

## Comparison and enforcement

See "Machine-tag matching and `comparison`" for the JSON shape. Behavior:

- In the recorded run, `--compare BASELINE` reads and validates the baseline
  before any phase runs; a read, parse, or `schema` failure writes no report and
  exits 1.
- The effective tolerance is the baseline per-phase `tolerance_percent` when
  present, else the baseline top-level `tolerance_percent` (default `200.0`).
- Report-only (no `--enforce`) exits 0 even when a phase regressed.
- `--enforce` exits 3 when at least one `comparison.phases` entry has
  `regressed = true`; otherwise 0.
- A machine-tag mismatch reports `matched = false` and never fails the run,
  even with `--enforce`.
- With matched tags, a current phase missing from the baseline or a baseline
  phase missing from the run (other than the chosen calibrator) is a runtime
  failure: `compare` returns an error naming the phase and side, the tool exits
  1, and no report is written.

### Single-phase retry on regression

When the initial comparison is matched and at least one `comparison.phases`
entry has `regressed = true` (report-only or `--enforce`), the tool retries
only the regressed phases before deciding the verdict (`tools/perf/src/retry.rs`,
`compare_with_retry`):

- Each regressed phase is re-run alone, on a fresh environment/DBC/connection
  (for `--local`, a fresh statement on the fixture), with the run's
  `iterations` and `warmup`; its samples and metrics replace that phase's
  entry in `phases`, and the comparison is recomputed. A phase that passes on a
  retry is not re-run again; a phase still regressed after the last retry stays
  regressed and `--enforce` exits 3.
- Up to `MAX_RETRIES = 3` retry rounds per phase. Before each retry the tool
  sleeps a fixed `COOLDOWN = 1s` so transient runner load (a finishing
  process, paging, an AV scan) can settle. The test-only
  `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` environment variable overrides the pause
  with a non-negative integer millisecond count (unset, invalid, or negative
  values keep `COOLDOWN`); benchmark tests set it to `0` so retry coverage does
  not pay the pause, and a recorded run leaves it unset. The whole retry loop is capped at
  `RETRY_BUDGET = 120s`: no retry starts once the budget is exhausted, so a
  run with many regressed phases cannot turn a gate failure into a job timeout.
- The calibrator is never re-run: `comparison.scale` and
  `comparison.calibrator` stay those of the recorded run, so a retry cannot
  move the normalization baseline for the other phases.
- A tag mismatch (`matched = false`) or a run with no regression performs no
  retry and writes no `retry` object.
- When at least one retry round ran, the report carries
  `retry: { attempts, phases }` (`attempts` is the number of rounds, `phases`
  the re-run phases in report order) and stderr prints
  `flex-odbc-perf: retried N phase(s) in M attempt(s): <names>`.
- A retry that returns a missing or unexpected phase is a runtime failure
  (exit 1, no report).

## Warm-up process run

Every benchmark run (`Parsed::Run`, for every target) performs one discarded
warm-up process run before the recorded run, unless the test-only
`FLEX_ODBC_PERF_NO_WARMUP=1` environment variable suppresses it (only the exact
value `"1"` suppresses it; benchmark tests set it so they skip the extra
process, and a recorded run leaves it unset):

- `lib.rs::run` spawns `current_exe()` once with the same command-line
  arguments minus `--out <path>`, `--compare <path>`, `--enforce`,
  `--require-match`, `--scan-rows <N>`, and `--skip-lob` (and, for
  `--target mock` and `--local`, minus `--iterations <N>` and `--warmup <N>`),
  setting
  `FLEX_ODBC_PERF_WARMUP_CHILD=1` in the child environment. It discards the
  child's stdout, captures the child's stderr, and waits for the child to
  exit; then it runs the recorded benchmark.
- A process that sees `FLEX_ODBC_PERF_WARMUP_CHILD=1` is the warm-up child and
  skips spawning a warm-up child. `--serve` and `--help` never spawn a warm-up
  child.
- The warm-up child writes no `--out` file (the flag is stripped, so its report
  goes to stdout and is discarded by the parent) and performs no comparison.
  The recorded run's report is the only report; a run with `--out` writes
  exactly one report and exits 0, and the warm-up child does not overwrite it.
- If the warm-up child fails (a non-zero exit or a spawn failure), the parent
  returns an error containing the child's stderr and exits 1. For example,
  `--dll PATH` without the trust seam still exits 1 with `test trust seam
  absent`. On success the child's stderr is discarded and the parent proceeds
  with the recorded run.
- For `--target mock`, the warm-up child is cheap: the parent appends
  `--skip-lob --scan-rows 1000 --iterations 1 --warmup 0` to the stripped
  arguments, so the child touches every phase once (including starting its own
  sidecar) without paying for the full scan, LOB, or iteration workload. For
  `--local`, the parent appends `--iterations 1 --warmup 0`, so the child
  touches every local phase once without paying for the full iteration
  workload. For `--target sidecar`, the warm-up child runs the full benchmark
  including starting its own sidecar. Each recorded run sequentially starts
  one warm-up child (and its sidecar) and then the recorded run's own sidecar.
  The parent's recorded report is unchanged.
- Warm-up argument stripping is a unit-testable helper: the child argv omits
  `--out` and its value, `--compare` and its value, `--enforce`,
  `--require-match`, `--scan-rows` and its value, and `--skip-lob`, and
  preserves every other argument in order; for `--target mock` and `--local`
  it also omits `--iterations` and its value and `--warmup` and its value, and
  appends `--iterations 1 --warmup 0` (`--target mock` also appends
  `--skip-lob --scan-rows 1000`).
- Acceptance: three consecutive runs on the same tag/profile, with run 2 and
  run 3 compared against a baseline built from run 1 (carrying per-phase
  `tolerance_percent` values at least the observed three-run spread), report 0
  regressions with `--enforce` (exit 0). The coder records the measured
  three-run spreads and the per-phase tolerances used in this spec's P1
  acceptance evidence or in the P1 resolved line in
  `docs/audits/performance/agreed-findings.md`.

## `scripts/perf.ps1`

Report-only by default. PowerShell 7, strict mode. This spec owns the base
`local` wrapper contract and the `-Profile` switch; the full switch matrix
(`-Target` `local`/`java/h2`/`mock`, `-Dm`, `-Dll`, `-Dsn`, `-DriverName`,
`-Provision`, `-VerifyCleanup`, `-ScanRows`, `-Environments`, `-RequireMatch`,
and the `cargo run --locked -q -p flex-odbc-perf -- ...` fallback) is frozen in
`perf-dm-nightly.md` and is not repeated here. P11's wrapper additions (`-Dll`
with `-Target mock` without `-Dm`, `-ScanRows`, `-Environments`, and
`--locked`) are already implemented by PR #812 (commit e79a7873) and pinned by
`perf_script_dll_mode`, `perf_script_environments`, and
`perf_script_cargo_locked` in `tools/perf/tests/dm_script.rs`; this task does
not re-spec them.

Parameter additions for P10:

```powershell
param(
    ...,
    [string]$Profile = "debug"
)
```

- `-Profile` accepts exactly `debug` (default) and `release`, matched
  case-sensitively. Any other value, including an empty string and `Release`,
  is a usage error: exit 2, stdout empty, stderr names `-Profile` and the
  value, no report is written, and no cargo or tool process runs. The check
  runs with the other parameter validation, before `-Out` resolution or any
  side effect.
- `-Profile debug` passes no `--release`: the cargo fallback argv is unchanged
  from today, `cargo run --locked -q -p flex-odbc-perf -- <toolArguments>`.
- `-Profile release` inserts `--release` immediately after `--locked`:
  `cargo run --locked --release -q -p flex-odbc-perf -- <toolArguments>`. The
  tool arguments after `--` are identical to the `debug` run; exactly one
  `--release` appears, at 0-based argv index 2 (after `run` and `--locked`).
- `-Profile` applies to every target (`local`, `mock`, `java/h2`) with or
  without `-Dm`; it selects only the cargo build profile of the benchmark
  tool. It does not change the `-Dm` default `-Dll` path
  (`target\test-dll\debug\flex_odbc.dll`) or the profile of an explicit
  `--dll` artifact.
- The prebuilt `CARGO_BIN_EXE_flex-odbc-perf` branch: when the variable names
  an existing file, the script runs that binary directly with the same tool
  arguments and never invokes cargo, for either profile. The report's
  `cargo_profile` therefore reflects that binary's own `cfg!(debug_assertions)`;
  the script does not inspect or override it. (The integration-test prebuilt
  binary is a debug test build, so a `-Profile release` run through it reports
  `"debug"`.) **Revision (CI speedup step 1, 2027-01-01):** when the variable
  is set to a path that does not exist, the script exits 1 with stderr naming
  the path and writes no report, instead of falling back to cargo; the CI
  `perf` job sets it to the downloaded `artifacts\flex-odbc-perf.exe`.
- The default `-Out` does not change with `-Profile`: it stays
  `<RepoRoot>/.local/perf/local.json` for `-Target local` (and the
  `perf-dm-nightly.md` defaults for the other targets). Release baselines are
  written with an explicit `-Out`.
- The report's `cargo_profile` and `machine_tag.cargo_profile` are unchanged:
  both come from `cfg!(debug_assertions)` in `tools/perf`, so no Rust change
  is part of this task. `cargo_profile` is a machine-tag key, so a debug
  report compared against a release baseline (or the reverse) is
  `matched: false` with `comparison.phases = []`, and cross-profile comparison
  is impossible.
- `-Enforce` without `-Compare` is a usage error (exit 2); `-Iterations >= 1`
  and `-Warmup >= 0` are unchanged; the script resolves the repository root
  from `$PSScriptRoot`, runs from it, leaves stdout empty, and propagates
  `$LASTEXITCODE` unchanged. The tool creates the `--out` parent directory and
  writes its summary to stderr.

### Release baselines (P10; runner-captured since Stage 2)

One release baseline per canonical target, now captured on the GitHub
`windows-latest` runner by the `perf_release_capture` dispatch job in
`.github/workflows/perf-benchmark.yml` (input `perf_release_capture: true`,
which skips the nightly DM job) with the same commands the CI `perf` job runs,
and committed through a reviewed PR:

- `tools/perf/baselines/local-release.json`:
  `.\scripts\perf.ps1 -Profile release -Out target\perf\local.json` (committed
  as `local-release.json`; defaults: 30 iterations, 5 warmup; all 26 `local.*`
  phases in `local::PHASES` order, `samples == 30`).
- `tools/perf/baselines/mock-release.json`:
  `.\scripts\perf.ps1 -Target mock -Dll target\test-dll\debug\flex_odbc.dll
  -Profile release -ScanRows 100000 -Out target\perf\mock-dll.json` (committed
  as `mock-release.json`; the DLL transport matching the CI job; defaults: 30
  iterations, 5 warmup, `--scan-rows 100000`, `--environments 4`; all 28
  `mock.*` phases in `mock::PHASES` order, no `--skip-lob`; 22 non-scan/non-LOB
  phases with `samples == 30`, `mock.scan.getdata.call` 800,000,
  `mock.scan.getdata.page100` 1,000, `mock.scan.bindcol.call` 100,000,
  `mock.scan.bindcol.page100` 1,000, and the two `mock.lob.*` phases
  `[30, 2_400]`).

P10 originally captured both baselines locally with the library transport;
Stage 2 (#980) re-captured them on the runner so `-RequireMatch` compares
against a tag with the runner's `os_build`, `logical_cores`, `ram_bytes`, and
`rustc`.

Required content: `schema: 1`, `mode`, `target`/`transport` for the mock
baseline, `cargo_profile: "release"`, `machine_tag.cargo_profile: "release"`,
and the full ordered phase list. The local baseline has no top-level or tag
`target`/`transport`/`sidecar`, and carries no `dll_sha256`, `jar_sha256`,
`dm_version`, or `driver_registered`. The mock baseline has `target: "mock"`,
`transport: "dll"`, `machine_tag.target: "mock"`,
`machine_tag.transport: "dll"`, and `machine_tag.dll_sha256` — the lowercase
hex SHA-256 of the test DLL, provenance only because the identity keys are
ignored in every comparison; it carries no `jar_sha256`, `dm_version`, or
`driver_registered`. `tolerance_percent` is optional (the comparison default is
200.0). The existing debug baselines (`java-h2.json`, `mock-dm.json`,
`java-h2-dm.json`) are unchanged by P10 (`java-h2.json`'s `tolerance_percent`
is raised to 200.0 by P1–P3).

P10 acceptance (original local capture): three consecutive release runs of
`.\scripts\perf.ps1 -Target mock -Profile release -Out target\perf\release-mock-<n>.json`
on the same tag give a median `mock.execute` p95 of at most 620,250 ns (50% of
the debug audit median 1,240,500 ns, per P6's acceptance); the coder cites the
three values and their median. The release report's tag differs from a debug
baseline in `cargo_profile`, so the comparison is `matched: false` and never
gates.

## Tests the coder must write

This is a tooling fixture, so the tests are the fixture's executable form. The
coder writes them red-first inside the implementation commit and reports the
red→green evidence.

Unit tests inside `tools/perf` (plus the `cli_parsing_errors` integration test
that spawns `env!("CARGO_BIN_EXE_flex-odbc-perf")`), all run with
`cargo test -p flex-odbc-perf` from the root:

| Test | Assertion |
| --- | --- |
| `percentiles_nearest_rank` | samples 1..=100 give p50 50, p95 95, p99 99; `n = 30` gives the 15th/29th/30th sorted values; `n = 1` gives the single value for all three |
| `machine_tag_fields_present` | the built tag has non-empty `os`, `os_build`, `arch`, `cpu`, `rustc`, `commit`; `os == "windows"`; `logical_cores >= 1`; `ram_bytes > 0`; `cargo_profile` agrees with `cfg!(debug_assertions)`; `iterations`, `warmup`, `scan_rows`, `environments`, and `mock_mode` equal the run options; `dll_sha256`/`jar_sha256` are absent for a plain or `--library` run |
| `report_json_round_trip` | serialize then deserialize a report; the JSON object has exactly the required top-level keys (`cargo_profile`, `generated_at`, `iterations`, `machine_tag`, `mode`, `phases`, `schema`, `scan_rows`, `environments`, `mock_mode`, `warmup`) and every phase has `name`, `samples`, `p50_ns`, `p95_ns`, `p99_ns`, `throughput_per_sec`; numeric metrics are JSON numbers (f64), not strings; the machine tag carries `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`, and `commit` (plus the exact per-target key lists in `mock_report_round_trip`/`sidecar_report_round_trip`) |
| `per_phase_tolerance_and_default_200` | a baseline without a top-level `tolerance_percent` uses 200.0; a baseline phase with `tolerance_percent: Some(x)` uses `x` as the compared phase's `tolerance_percent` and regression threshold; equality with the effective tolerance is not a regression and a delta just above it is; the top-level `comparison.tolerance_percent` stays the baseline top-level value |
| `symmetric_tag_match` | equal tags match; a current non-provenance key missing from the baseline (e.g. `target` or `sidecar`), a baseline non-provenance key missing from the current tag, an extra non-provenance key on either side, and a changed non-provenance value (e.g. `rustc`) each give `matched = false` in an absolute comparison; changed values and presence/absence differences for each of `commit`, `cpu`, `dll_sha256`, and `jar_sha256` still match in an absolute comparison (all four are ignored in every comparison) |
| `normalized_ignores_identity_keys` | normalized (calibrator list `["cal"]`) and absolute (empty calibrator list): tags differing only in `commit`, `cpu`, `dll_sha256`, or `jar_sha256` match — for each of the four keys, a changed current value matches, a key present only on the baseline (missing from the current tag) matches, and a key present only on the current tag (absent from the baseline) matches; the ignore set is provenance-only — a changed matched key such as `cargo_profile`, `target`, `rustc`, or a workload key (`iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`) still gives `matched = false` in both a normalized and an absolute comparison |
| `missing_phase_is_an_error` | with matched tags: a current phase absent from the baseline returns `Err` naming the phase and `baseline`; a baseline phase absent from the run returns `Err` naming the phase and `run`; the chosen calibrator is excluded from both checks; `comparison_normalizes_by_the_calibrator` is revised so the legacy fallback succeeds only when both sides lack the new calibrator (a run phase missing from the baseline is an error) |
| `commit_resolution` | `FLEX_ODBC_PERF_COMMIT` set and non-empty overrides git; unset or empty falls back to the trimmed `git rev-parse HEAD`; a failing or unavailable git or empty output yields `"unknown"` |
| `artifact_digest_presence_and_comparison` | `dll_sha256` is the lowercase hex SHA-256 of `PATH` for `--dll PATH` and of `FLEX_ODBC_DLL` for `--dm`, and absent for `--library`/`--local`; `jar_sha256` is present with the correct lowercase hex SHA-256 when a sidecar command has a whitespace-separated token ending in `.jar` that exists, and absent when no such token/file exists; changing `dll_sha256` or `jar_sha256` still matches in an absolute comparison, as do changed `commit` and `cpu` and a digest absent on either side (all four identity keys are ignored in every comparison), while a changed non-provenance key still mismatches (in `machine.rs`) |
| `mock_mode_mapping` | effective mock mode maps unset, empty, and any value other than `bench`/`bench-floor` to `"ok"`, `"bench"` to `"bench"`, and `"bench-floor"` to `"bench-floor"`; `--local` and `--target sidecar` report and tag `"none"` |
| `warmup_argument_stripping` | the child-argument helper drops `--out` and its value, `--compare` and its value, `--enforce`, `--require-match`, `--scan-rows` and its value, and `--skip-lob`, preserves every other argument in order, and for `--target mock` and `--local` also drops `--iterations` and its value and `--warmup` and its value and appends `--iterations 1 --warmup 0` (`--target mock` also appends `--skip-lob --scan-rows 1000`); the child environment sets `FLEX_ODBC_PERF_WARMUP_CHILD=1` |
| `comparison_match_and_mismatch` | equal tags → `matched = true` and per-phase `delta_percent`; one changed tag field → `matched = false`, `phases` empty, and `--enforce` still exits 0; `delta > effective tolerance` → `regressed = true`, equality → false; `delta = 0` for a zero baseline p95; default with no top-level tolerance is 200.0 |
| `no_regression_does_not_retry` | a matched comparison with no regressed phase calls neither `rerun` nor `sleep`, returns `retry = None`, and leaves the phases unchanged |
| `tag_mismatch_does_not_retry` | a tag mismatch (`matched = false`) with a large delta calls neither `rerun` nor `sleep` and returns `retry = None` |
| `retry_passes_on_the_first_attempt` | one regressed phase is re-run once with `COOLDOWN` slept before it; the fresh samples replace that phase's entry, the comparison passes, and `retry = { attempts: 1, phases: ["a"] }` |
| `retry_stops_after_max_retries` | a phase that stays regressed is re-run exactly `MAX_RETRIES` (3) times with `COOLDOWN` before each, stays `regressed = true`, and `retry = { attempts: 3, phases: ["a"] }` |
| `retry_only_reruns_still_regressed_phases` | with `a` and `b` regressed, `a` passes on its first retry and is not re-run again; `b` is retried twice; `retry = { attempts: 2, phases: ["a", "b"] }` in report order |
| `retry_stops_when_the_budget_is_exhausted` | a zero retry budget performs no rerun and no sleep, returns `retry = None`, and leaves the phase regressed |
| `retry_rejects_a_missing_phase` | a rerun that omits a requested phase returns `Err` naming the phase |
| `retry_rejects_an_unexpected_phase` | a rerun that returns a phase that was not requested returns `Err` naming it |
| `retry_keeps_the_calibrator_scale` | with calibrator `cal` (baseline 100k, current 200k → `scale = 2.0`) and regressed `a` (800k), the retry re-runs only `a` (never `cal`); fresh `a` 200k normalizes to 100k and passes, and `comparison.scale` stays `2.0` with `calibrator = "cal"` |
| `cli_parsing_errors` | no args; `--enforce` without `--compare`; `--iterations 0`; `--warmup -1`; `--target mock`; `--dm`; `--library`; `--dll`; an unknown flag — each exits 2, names the offending flag, writes nothing to stdout, and writes the reason to stderr; `--help` exits 0 |
| `generated_at_is_rfc3339_utc` | the string matches `YYYY-MM-DDTHH:MM:SSZ` and parses as a UTC instant (no date crate; assert the shape and the trailing `Z`) |
| `java_h2_baseline_is_valid` | `tools/perf/baselines/java-h2.json` has `tolerance_percent == 200.0` and `parse_baseline` returns 200.0; `mock-dm.json` and `java-h2-dm.json` carry 200.0 (`dm_baselines_are_valid`) |

`normalized_ignores_identity_keys` assertions, one per line (unit test in
`tools/perf/src/report.rs`, using a non-empty calibrator list such as `["cal"]`
for normalized and `&[]` for absolute, matching the existing `tag()` /
`baseline_for()` helpers; `tag_maps_match` takes `(&current, &baseline)` with
no `normalized` flag):

- normalized: a changed `commit` on the current tag still matches.
- normalized: a changed `cpu` on the current tag still matches.
- normalized: a changed `dll_sha256` on the current tag still matches.
- normalized: a changed `jar_sha256` on the current tag still matches.
- normalized: `commit` present only on the baseline (missing from the current tag) still matches.
- normalized: `cpu` present only on the baseline (missing from the current tag) still matches.
- normalized: `dll_sha256` present only on the baseline (missing from the current tag) still matches.
- normalized: `jar_sha256` present only on the baseline (missing from the current tag) still matches.
- normalized: `commit` present only on the current tag (absent from the baseline) still matches.
- normalized: `cpu` present only on the current tag (absent from the baseline) still matches.
- normalized: `dll_sha256` present only on the current tag (absent from the baseline) still matches.
- normalized: `jar_sha256` present only on the current tag (absent from the baseline) still matches.
- absolute: a changed value for each of `commit`, `cpu`, `dll_sha256`, and `jar_sha256` still matches.
- absolute: each of the four keys present only on the baseline (missing from the current tag) still matches.
- absolute: each of the four keys present only on the current tag (absent from the baseline) still matches.
- normalized and absolute: a changed matched key (`cargo_profile`, `target`, `rustc`, `iterations`, `warmup`, `scan_rows`, `environments`, or `mock_mode`) gives `matched = false`.

One end-to-end acceptance test (integration test spawning
`env!("CARGO_BIN_EXE_flex-odbc-perf")`):

| Test | Assertion |
| --- | --- |
| `local_report_covers_phases` | `--local --iterations 3 --warmup 1 --out <temp>` exits 0; the file parses; `schema == 1`, `mode == "local"`, `iterations == 3`, `warmup == 1`, `scan_rows == 1000000`, `environments == 4`, `mock_mode == "none"`, `cargo_profile == "debug"` (the spawned binary is a test build); machine tag `os == "windows"`, `logical_cores >= 1`, `ram_bytes > 0`, `iterations == 3`, `warmup == 1`, `scan_rows == 1000000`, `environments == 4`, `mock_mode == "none"`, and a non-empty `commit` (the machine tag carries it; there is no top-level `commit`), with no `dll_sha256`/`jar_sha256`; `phases` names equal the 26 names in the phase table, in order; every phase has `samples == 3` and finite non-negative metrics; exactly one report file is written (the test sets `FLEX_ODBC_PERF_NO_WARMUP=1`; the warm-up child is covered by `out_written_once_with_warmup`) |
| `local_fixture_sanity` | driving the same setup in-process: row 0 `SQLGetData(1, SQL_C_CHAR)` is `"Alice"`; row 1 `SQLGetData(6, SQL_C_SLONG)` is `SQL_SUCCESS` with indicator `SQL_NULL_DATA`; row 2 `SQLGetData(1, SQL_C_CHAR)` is `SQL_SUCCESS` with indicator 0; row 3 `char_parts` needs 43 calls as specified and reassembles 300 `x` bytes; `SQLGetTypeInfo(SQL_ALL_TYPES)` then seven fetches all succeed |
| `report_carries_workload_and_identity_keys` | for `--local` and (in `perf-mock.md`) a mock run, the report carries `scan_rows`, `environments`, and `mock_mode` at top level (no top-level `commit`), and the machine tag carries `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`, and `commit` with the same values as the run |
| `identity_keys_mismatch_is_not_a_tag_mismatch` (renamed from `commit_and_cpu_mismatch_is_not_a_tag_mismatch`) | a baseline whose `machine_tag.commit` and `machine_tag.cpu` differ from the run's and whose `machine_tag.dll_sha256` and `machine_tag.jar_sha256` are absent from the run's tag still matches (`comparison.matched == true`, every phase compared), exits 0 with `--enforce`, and writes the report; all four identity keys are ignored in every comparison (value, presence, and absence), while a changed non-provenance key (e.g. `rustc`) is still a tag mismatch |
| `missing_phase_exits_1` | a matched-tag baseline with one non-calibrator phase removed (and the reverse: a baseline phase absent from the run) makes the binary exit 1, write no report, and name the missing phase and side on stderr; it is never a gate verdict |
| `out_written_once_with_warmup` | a `--local --out <temp>` run with `FLEX_ODBC_PERF_NO_WARMUP` removed exits 0, writes exactly one report (the warm-up child's stdout report is discarded and it never writes `<temp>`), and leaves stdout empty; the `--local` warm-up child runs `--iterations 1 --warmup 0` (the mock child also `--skip-lob --scan-rows 1000`) |
| `local_retry_reruns_only_the_regressed_phase` | a baseline with `tolerance_percent = 0.0`, `local.info` at `GATE_FLOOR_NS`, and every other phase at `1e12` makes only `local.info` regress; `--local --iterations 1 --warmup 0 --compare <baseline> --enforce` exits 3, the report has `retry.attempts == 3` and `retry.phases == ["local.info"]`, only `local.info` is `regressed`, and stderr contains `retried 1 phase(s) in 3 attempt(s): local.info` |

The same integration test also writes temporary baselines from its own
report: one with a matching machine tag and `tolerance_percent = 50.0`
(expects exit 0), and one with a matching tag, `tolerance_percent = -1000.0`,
and every phase's `p95_ns = GATE_FLOOR_NS` so every phase is gated and
regresses whatever the runner's measured speed (expects exit 3; do not use
`0.0`, which the contract maps to delta 0, do not use a sub-floor baseline,
which never gates, and do not rely on a zero tolerance, which needs the
measured p95 to exceed the baseline). These comparison runs use
`--iterations 1 --warmup 0`, so the temporary baselines carry
`machine_tag.iterations == 1` and `machine_tag.warmup == 0`. A third
baseline with one changed machine-tag field expects `matched = false` and exit
0 even with `--enforce`. A baseline without a top-level tolerance expects the
200.0 default. These are temp files under the test's `tempfile`
directory, never `test-data/expected/`.

### Profile, release-baseline, and ADR pin tests (P10, P11, P14)

The coder adds these in the implementation commit, red-first. They are
host-only tooling tests (`replay: none`, `portability: host`).

| Test | Kind | Assertion |
| --- | --- | --- |
| `perf_script_profile` | script (`tools/perf/tests/dm_script.rs` or a sibling `profile_script.rs`) | usage: `-Profile bogus`, `-Profile ''`, and `-Profile Release` (case-sensitive) each exit 2, stdout empty, stderr names `-Profile`, no report is written, and a stub `cargo` is never invoked; stub-cargo argv (a stub `cargo.cmd` first on `PATH`, `CARGO_BIN_EXE_flex-odbc-perf` unset): no `-Profile` and `-Profile debug` record `["run", "--locked", "-q", "-p", "flex-odbc-perf", "--", ...]` with no `--release`, while `-Profile release` records `["run", "--locked", "--release", "-q", "-p", "flex-odbc-perf", "--", ...]` with exactly one `--release` at index 2 and the tool arguments after `--` identical to the debug run (cover `-Target local` and `-Target mock`); prebuilt branch: with `CARGO_BIN_EXE_flex-odbc-perf` set to the test binary, `-Profile release` never invokes the stub cargo, exits 0, writes the report, and the report's `cargo_profile` equals that binary's own cfg (`"debug"` for the test build), not `"release"`; `-Profile release` without `-Out` leaves the default `-Out` unchanged |
| `perf_script_prebuilt_missing` | script (`tools/perf/tests/dm_script.rs`) | with `CARGO_BIN_EXE_flex-odbc-perf` set to a missing path and a stub `cargo` first on `PATH`, `-Target mock` exits 1, stdout empty, stderr names the missing path, no report is written, and the stub cargo is never invoked (CI speedup step 1) |
| `release_baselines_are_valid` | integration (`tools/perf/tests/`) | reads `tools/perf/baselines/local-release.json` and `tools/perf/baselines/mock-release.json` (never writes them): both parse, `schema == 1`, `iterations == 30`, `warmup == 5`, `cargo_profile == "release"`, `machine_tag.cargo_profile == "release"`, `generated_at` is a non-empty string, `machine_tag` has non-empty `os`/`os_build`/`arch`/`cpu`/`rustc`/`commit` with `os == "windows"`, `logical_cores >= 1`, `ram_bytes > 0`, and neither baseline nor tag carries `jar_sha256`, `dm_version`, or `driver_registered` (nor a top-level `dll_sha256`); `local-release.json` has `mode == "local"`, no `dll_sha256` in the tag, no top-level `target`/`transport`/`sidecar`, no tag `target`/`transport`, phase names equal `local::PHASES` (26) in order, and `samples == 30` for every phase; `mock-release.json` has `mode == "mock"`, `target == "mock"`, `transport == "dll"`, `scan_rows == 100000`, `machine_tag.target == "mock"`, `machine_tag.transport == "dll"`, `machine_tag.dll_sha256` is a 64-character lowercase hex string (the test DLL digest; a provenance-only comment in the test notes that `dll_sha256` is never matched), phase names equal `mock::PHASES` (28) in order, the 22 non-scan/non-LOB phases have `samples == 30`, the four `mock.scan.*` phases have `800_000` (`mock.scan.getdata.call`), `1_000` (`mock.scan.getdata.page100`), `100_000` (`mock.scan.bindcol.call`), `1_000` (`mock.scan.bindcol.page100`) samples at `--scan-rows 100000`, and the two `mock.lob.*` phases have `[30, 2_400]`; every `p50_ns`, `p95_ns`, `p99_ns`, and `throughput_per_sec` is a finite non-negative JSON number; `report::compare` reports `matched == false` and an empty `phases` for two otherwise identical tags differing only in `cargo_profile` (both directions), and a debug-tag mock report compared against `mock-release.json` is `matched == false` |
| `adr_0016_names_dll_and_local_separately` | integration (`tools/perf/tests/`) | reads `docs/adr/0016-performance-benchmarking.md` from the crate's `../..`, collapses whitespace, asserts the §5 sentence `The gate runs --local and --target mock --dll <path> separately.` is present, and asserts the file contains neither `--dll --local` nor `--local --dll` (P14, satisfied by e79a7873) |
| P11 re-assertion (no new test) | existing script tests | `perf_script_dll_mode`, `perf_script_environments`, and `perf_script_cargo_locked` in `tools/perf/tests/dm_script.rs` stay green: `-Dll` with `-Target mock`, `-ScanRows`, `-Environments`, and the `--locked` cargo fallback are already pinned by e79a7873 |

## Acceptance commands

Red before implementation (the package does not exist; the binary rejects
`--local`):

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --local
```

After implementation, from the repository root:

```powershell
cargo run -q -p flex-odbc-perf -- --local
.\scripts\perf.ps1
.\scripts\perf.ps1 -Compare <baseline.json> -Enforce
.\scripts\perf.ps1 -Profile release -Out target\perf\local-release.json
.\scripts\perf.ps1 -Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile release -Out target\perf\mock-release.json
.\scripts\perf.ps1 -Target mock -Profile debug -Compare tools/perf/baselines/mock-release.json -Out target\perf\mock-debug-vs-release.json
cargo test -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
```

The P1 acceptance runs three consecutive `--local` runs on the same tag and
profile, builds a baseline from run 1 (with per-phase `tolerance_percent`
values at least the observed three-run spread), and compares runs 2 and 3
against it under `--enforce`:

```powershell
cargo run -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/p1-run1.json
cargo run -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/p1-run2.json
cargo run -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/p1-run3.json
cargo run -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --compare target/perf/p1-run1.json --enforce --out target/perf/p1-gate.json
```

(The gate run is against the run-1 baseline after its per-phase tolerances are
set; `--enforce` must exit 0 and stderr must report `0 regressed`. The coder
records the measured three-run spreads in this spec or the P1 resolved note.)

The two release baselines are captured on the `windows-latest` runner by the
`perf_release_capture` dispatch job in `.github/workflows/perf-benchmark.yml`
(since Stage 2, #980) with the commands above, and committed through a
reviewed PR as `tools/perf/baselines/local-release.json` and
`mock-release.json` (the mock baseline is the DLL transport, matching the CI
`perf` job). The debug-vs-release compare exits 0 with
`comparison.matched == false` and `comparison.phases == []` (cross-profile
comparison is impossible).

And the gate exclusion must stay green:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q --workspace --exclude flex-odbc-perf --no-run
cargo test -q --workspace --exclude flex-odbc-perf -- --test-threads=1
```

Acceptance matrix:

| Command | Expected |
| --- | --- |
| `cargo run -q -p flex-odbc-perf -- --local` | exit 0; stdout is one JSON report with all 26 phases, `scan_rows: 1000000`, `environments: 4`, `mock_mode: "none"`, and a machine-tag `commit` (no top-level `commit`); stderr carries the summary; the recorded run is preceded by one discarded warm-up child; machine-tag (`git`, `rustc`) and warm-up subprocesses run outside timing, and `--local` timing spawns no sidecar, TLS, IPC, or child process |
| `.\scripts\perf.ps1` | exit 0; `.local/perf/local.json` written and parses; stdout empty; one warm-up child precedes the recorded run |
| `.\scripts\perf.ps1 -Compare <baseline.json> -Enforce` | exit 0 when no phase exceeds its effective tolerance (per-phase override or top-level/default 200%); a matched regression re-runs only the regressed phases (up to 3 retries, 1 s cooldown unless `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` overrides it, 120 s budget, calibrator never re-run) and exits 3 only if a phase is still regressed; exit 0 on a machine-tag mismatch; exit 1 (no report) on a missing phase or malformed baseline |
| `.\scripts\perf.ps1 -Profile bogus` (also `-Profile ''`, `-Profile Release`) | exit 2; stderr names `-Profile`; stdout empty; no report; no cargo invocation |
| `.\scripts\perf.ps1 -Profile release` | exit 0; report `cargo_profile: "release"` and `machine_tag.cargo_profile: "release"`; default `-Out` `.local/perf/local.json` unchanged; cargo fallback `cargo run --locked --release -q -p flex-odbc-perf -- ...` |
| `.\scripts\perf.ps1 -Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile release -ScanRows 100000 -Out tools/perf/baselines/mock-release.json` | exit 0; baseline parses with `schema 1`, `mode "mock"`, `target "mock"`, `transport "dll"`, `cargo_profile "release"`, `scan_rows 100000`, `machine_tag.dll_sha256` a 64-character lowercase hex digest of the test DLL, 28 phases in order, no `jar_sha256` or DM keys |
| `.\scripts\perf.ps1 -Target mock -Profile debug -Compare tools/perf/baselines/mock-release.json` | exit 0; `comparison.matched == false`, `comparison.phases == []` (cross-profile tag mismatch never gates) |
| `cargo test -p flex-odbc-perf` | all unit and integration tests green |
| gate commands above | green, and the benchmark crate is not built by the workspace clippy/test invocations |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test and every phase is a
  host-only tooling fixture (`replay: none`, `portability: host`). All run
  green in their own binary after implementation. No SQL Server capture, no
  new baseline JSON, no deviation entry in `docs/archive/deferred.md`. The only
  checked-in fixture edit is `tools/perf/baselines/java-h2.json`'s
  `tolerance_percent` (50.0 → 200.0); temp comparison baselines live under
  each test's `tempfile` directory, never `test-data/expected/`.
- The temporal-source refinement (no `SQL_TYPE_DATE`/`SQL_TYPE_TIME` source
  column) is a proto/host shape fact, not an ODBC behavior deviation; it is
  documented here and reported to the architect.
- Regression is frozen by `cargo test -p flex-odbc-perf` plus the gate
  commands, which must stay green.
- The `perf-tag-identity-normalized` revision adds `normalized_ignores_identity_keys`
  and keeps `symmetric_tag_match`, `commit_mismatch_is_not_a_tag_mismatch`, and
  `artifact_digest_presence_and_comparison` green; all are host-only tooling
  (`replay: none`, `portability: host`), run green in their own binary, and add
  no SQL Server scenario, capture, or `PENDING_REPLAY` entry. The
  `perf-ci-stage2` revision moves `commit` into `ALWAYS_UNMATCHED_TAG_KEYS`
  (ignored in every comparison) and keeps the same tests green; the follow-up
  moves `cpu` there too and renames `commit_mismatch_is_not_a_tag_mismatch` to
  `commit_and_cpu_mismatch_is_not_a_tag_mismatch`.
- The `perf-ci-stage2` identity-keys revision (owner decision 2026-12-24) folds
  `dll_sha256` and `jar_sha256` into
  `ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu", "dll_sha256", "jar_sha256"]`
  (ignored in every comparison, value, presence, and absence), removes
  `NORMALIZED_UNMATCHED_TAG_KEYS` and the `normalized` matching parameter, and
  renames `commit_and_cpu_mismatch_is_not_a_tag_mismatch` to
  `identity_keys_mismatch_is_not_a_tag_mismatch` (extended to all four keys).
  It updates `symmetric_tag_match`, `normalized_ignores_identity_keys`, and
  `artifact_digest_presence_and_comparison` to assert changed, missing, and
  baseline-absent identity keys still match in absolute and normalized
  comparisons, and updates `release_baselines_are_valid` for the
  runner-captured DLL-transport `mock-release.json` (`dll_sha256` provenance
  only). All are host-only tooling (`replay: none`, `portability: host`), run
  green in their own binary after implementation, and add no SQL Server
  scenario, capture, or `PENDING_REPLAY` entry.
- The single-phase retry revision adds `tools/perf/src/retry.rs`
  (`compare_with_retry`, `MAX_RETRIES = 3`, `COOLDOWN = 1s` with the test-only
  `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` override, `RETRY_BUDGET = 120s`), the
  optional top-level `retry` report object, and
  per-target `rerun` entry points for `--local`, `--target mock`, and
  `--target sidecar`; it adds the `retry::tests::*` unit tests and the
  `local_retry_reruns_only_the_regressed_phase` and
  `mock_retry_reruns_only_the_regressed_phase` integration tests. All are
  host-only tooling (`replay: none`, `portability: host`), run green in their
  own binary after implementation, and add no SQL Server scenario, capture, or
  `PENDING_REPLAY` entry.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `percentiles_nearest_rank` | host-only tooling | red: package missing | **green** |
| `machine_tag_fields_present` | host-only tooling | red: package missing | **green** (updated for new keys) |
| `report_json_round_trip` | host-only tooling | red: package missing | **green** (updated for new keys) |
| `per_phase_tolerance_and_default_200` | host-only tooling | red: package missing | **green** |
| `symmetric_tag_match` | host-only tooling (`replay: none`, `portability: host`) | red: absolute comparison mismatches a changed or absent identity key | **green** (updated: all four identity keys ignored in every comparison) |
| `normalized_ignores_identity_keys` | host-only tooling (`replay: none`, `portability: host`) | red: absolute comparison mismatches changed or absent `dll_sha256`/`jar_sha256`; `tag_maps_match` still takes `normalized` | **green** (updated: all four ignored in both normalized and absolute) |
| `missing_phase_is_an_error` | host-only tooling | red: package missing | **green** |
| `commit_resolution` | host-only tooling | red: package missing | **green** |
| `artifact_digest_presence_and_comparison` | host-only tooling (`replay: none`, `portability: host`) | red: package missing (then red again: changed digests mismatch an absolute comparison) | **green** (`machine.rs` absolute comparison; all four identity keys ignored) |
| `mock_mode_mapping` | host-only tooling | red: package missing | **green** |
| `warmup_argument_stripping` | host-only tooling | red: package missing | **green** |
| `comparison_match_and_mismatch` | host-only tooling | red: package missing | **green** (updated) |
| `comparison_normalizes_by_the_calibrator` | host-only tooling | red: package missing | **green** (legacy fallback revised) |
| `cli_parsing_errors` | host-only tooling | red: package missing | **green** |
| `generated_at_is_rfc3339_utc` | host-only tooling | red: package missing | **green** |
| `java_h2_baseline_is_valid` | host-only tooling | red: package missing | **green** with 200.0 in `java-h2.json` |
| `local_report_covers_phases` | host-only tooling | red: `cargo run -p flex-odbc-perf` reports no such package | **green** (updated) |
| `local_fixture_sanity` | host-only tooling | red: `cargo run -p flex-odbc-perf` reports no such package | **green** |
| `report_carries_workload_and_identity_keys` | host-only tooling | red: fields absent | **green** |
| `identity_keys_mismatch_is_not_a_tag_mismatch` (renamed from `commit_and_cpu_mismatch_is_not_a_tag_mismatch`) | host-only tooling (`replay: none`, `portability: host`) | red: no `commit` key (then red again: `dll_sha256`/`jar_sha256` presence-only on the baseline mismatches) | **green** (`commit`, `cpu`, `dll_sha256`, and `jar_sha256` ignored in every comparison) |
| `missing_phase_exits_1` | host-only tooling | red: missing phase silently skipped | **green** |
| `out_written_once_with_warmup` | host-only tooling | red: no warm-up child / report count unchecked | **green** |
| `.\scripts\perf.ps1` (report-only) | host-only tooling | red: script absent | **green** |
| `.\scripts\perf.ps1 -Compare -Enforce` | host-only tooling | red: script absent | **green** |
| `perf_script_profile` | host-only tooling (`replay: none`, `portability: host`) | red: `-Profile` is an unknown parameter | **green** |
| `release_baselines_are_valid` | host-only tooling (`replay: none`, `portability: host`) | red: the release baselines do not exist | **green** (updated by `perf-mock-phases`: 28 mock phases, 22 non-scan/non-LOB; updated for the runner-captured DLL baseline: `transport "dll"`, 64-hex `dll_sha256`, provenance-only comment) |
| `adr_0016_names_dll_and_local_separately` | host-only tooling (`replay: none`, `portability: host`) | red: the test does not exist (the ADR sentence landed in e79a7873) | **green** |
| `perf_script_dll_mode` / `perf_script_environments` / `perf_script_cargo_locked` (P11 re-assertion) | host-only tooling (`replay: none`, `portability: host`) | already green since e79a7873 | **green** |
| `.\scripts\perf.ps1 -Profile release` / `-Profile bogus` | host-only tooling (`replay: none`, `portability: host`) | red: `-Profile` is an unknown parameter | **green** |

## Conflicts / pending

- None in the ODBC reference sense: this is a tooling contract; the reference
  is silent on benchmark CLI and report shape, and no capture contradicts it.
- Documentation follow-up for the architect: ADR 0016 §4 and §8 record a 30%
  p95 tolerance, while `perf-measurement-integrity` settles a 200% default
  with optional per-phase overrides (the task brief is authoritative). The
  spec follows the task. Amend §4/§8 as well as §6 (the workspace-membership
  change) so the ADR matches.
- Existing checked-in baseline tags predate the P2/P3 keys (`iterations`,
  `warmup`, `scan_rows`, `environments`, `mock_mode`, `commit`, and optional
  `dll_sha256`/`jar_sha256`). With symmetric tag matching they report
  `matched: false` against new runs until re-captured. This task changes only
  `java-h2.json`'s `tolerance_percent` to 200.0; `mock-dm.json` and
  `java-h2-dm.json` were re-captured from the 2026-12-24 nightly artifact by
  `perf-dm-baseline-refresh` (28/12 phases, `tolerance_percent: 200.0`).
- The legacy calibrator fallback is narrowed as specified: it succeeds only
  when both sides lack the new calibrator. The existing
  `comparison_normalizes_by_the_calibrator` test case where the run has the
  new calibrator and the baseline lacks it is revised to expect a missing-phase
  error.
- **P11/P14 already satisfied.** `-Dll` with `-Target mock`, `-ScanRows`,
  `-Environments`, and `--locked` are on `origin/main` from PR #812 (commit
  e79a7873), pinned by `perf_script_dll_mode`, `perf_script_environments`, and
  `perf_script_cargo_locked`; ADR 0016 §5 already reads "The gate runs
  `--local` and `--target mock --dll <path>` separately." (`docs/adr/0016-performance-benchmarking.md:148`).
  No new implementation is spec'd for them, only the pinning tests above. P14's
  finding acceptance was a docs-only diff; the ADR change landed inside #812,
  while this task's fixture commit is docs-only (the gate skips the Rust tier)
  and the coder's implementation commit adds the ADR pin test (a Rust test).
- **Baseline-refresh follow-up (P1–P3, PR #953 not on `origin/main`).** The
  release baselines are captured against the current tag keys only: no
  `commit`, `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`,
  or `dll_sha256`/`jar_sha256`. When `perf-measurement-integrity` (#953) lands,
  symmetric tag matching will make `local-release.json` and `mock-release.json`
  report `matched: false` until re-captured, exactly as the existing DM
  baselines will. Re-capture after #953; this is a baseline-refresh follow-up,
  not a spec defect.
- **Phase count.** The task brief says 25 `local.*` phases; the tree has 26
  because `local.getdata.char_parts_probe` landed in #748. The spec, the
  release baseline, and `release_baselines_are_valid` use the 26-name
  `local::PHASES` order.
- Decisions refined beyond the brief, recorded for the architect:
  - The page carries temporal values as two `SQL_TYPE_TIMESTAMP` columns
    (`timestamp_col`, `date_value_col`) because the host cannot carry
    `SQL_TYPE_DATE`/`SQL_TYPE_TIME` source cells; the date/time families are
    covered as ANSI C targets.
  - `--out` absent means stdout, so the stated acceptance command
    `cargo run -q -p flex-odbc-perf -- --local` produces the report.
  - `samples`/`iterations` below 30 are allowed for smoke runs; the default is
    30.
  - The baseline's `tolerance_percent` defaults to 200.0 when absent; a
    per-phase `tolerance_percent` overrides it for that phase.
  - `scripts/perf.ps1` also accepts `-Warmup` (default 5) for smoke runs.
  - Every benchmark run performs one discarded warm-up process run before the
    recorded run; the child's report is discarded and its failure propagates
    its stderr (exit 1).
