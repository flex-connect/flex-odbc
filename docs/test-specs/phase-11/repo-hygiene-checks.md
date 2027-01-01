# Phase 11 — Repo hygiene checks (`11-repo-hygiene-checks`)

Tooling task. Branch `feat/repo-hygiene-checks`, lane 1. No ODBC entrypoint.

## Reference

None — tooling task, no ODBC reference and no SQL Server capture. The contract
below and the existing repository scripts/docs are the authority.

## Contract

### 1. `scripts/check-secrets.ps1` and the secret scan

New offline script. Parameters: `[string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)`
and `[switch]$SelfTest`. `$ErrorActionPreference = 'Stop'`.

**Scan set.** Only two categories; nothing else is read:

1. **Expected baselines** — every file under `test-data/expected/**` (tracked
   plus untracked non-ignored files).
2. **Raw-capture files** — any tracked or untracked non-ignored file anywhere
   in the repository outside `tools/sqlserver-baseline/**` and `fuzz/corpus/**`
   whose file name matches one of:
   - `SQL.LOG` or `*.SQL.LOG` (case-insensitive);
   - `*.dsn`, `*.udl`, `*.conn`, `*.connstr`, `*.connection`,
     `*.connectionstring`, `*.connection-string`;
   - `dsn.<ext>`, `connection-string.<ext>`, `connectionstring.<ext>` where
     `<ext>` is **not** one of the source/doc extensions `.rs`, `.cs`, `.java`,
     `.ps1`, `.psm1`, `.md`, `.json`, `.toml`, `.yml`, `.yaml`, `.xml`,
     `.csproj`, `.sln`, `.proto`, `.lock`, `.sh`, `.bat`, `.cmd`, `.py`, `.js`,
     `.ts`, `.mjs`, `.cjs`, `.html`, `.css`, `.sql`, `.gitignore`,
     `.gitattributes`, `.editorconfig` (case-insensitive). So
     `sdk/src/setup_engine/dsn.rs` is not a raw capture, while
     `connection-string.txt`, `dsn.ini`, and `dsn.cfg` are;
   - `.env` or `.env.*`, excluding the templates `.env.example`, `.env.sample`,
     and `.env.template`.

Use `git -C $RepoRoot ls-files` plus
`git -C $RepoRoot ls-files --others --exclude-standard` to enumerate files, so
git-ignored local raw captures (`SQL.LOG`, `.env`, `.local/**`, `target/**`,
`.worktrees/**`) are not scanned. If `git -C $RepoRoot rev-parse
--is-inside-work-tree` fails, walk the tree with `Get-ChildItem -Recurse -File`
and skip directories named `.git`, `target`, `.local`, `.worktrees`,
`node_modules`, `bin`, and `obj`.

The scan set deliberately excludes `tools/sqlserver-baseline/**` (the six
`Password=|PWD=` hits in C# source are not flagged), `fuzz/corpus/**` (the
tracked `fuzz/corpus/config/connection-string` corpus file is not a raw
capture), and every other path. Raw-capture names are matched anywhere else in
the repository, but the `dsn.<ext>`/`connection-string.<ext>`/
`connectionstring.<ext>` form never matches a source or doc extension, so
`sdk/src/setup_engine/dsn.rs` is not scanned.

**Secret patterns.** Apply each pattern to every line of every scanned file.
Pattern names are the only thing printed; the matched value is never printed.

- `password-assignment` — `(?i)\b(?:password|passwd|pwd)\s*=\s*[^;\s"']+`
- `connection-string-keyword` — `(?i)\b(?:driver|dsn|server|data\s+source|initial\s+catalog|database|uid|user\s+id|trusted_connection)\s*=`
- `bearer-token` — `(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}`
- `api-key` — `(?i)\b(?:api[_-]?key|access[_-]?token|refresh[_-]?token|id[_-]?token|auth[_-]?token|secret[_-]?key|client[_-]?secret)\s*[:=]\s*["']?[A-Za-z0-9._~+/=-]{8,}`
- `private-key` — `-----BEGIN (?:RSA |EC |OPENSSH |DSA |PGP )?PRIVATE KEY-----`
- `aws-access-key` — `\bAKIA[0-9A-Z]{16}\b`
- `github-token` — `\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b`
- `jwt` — `\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b`

A bare `token` key (for example `"token": 1` in
`test-data/expected/function-baselines.json`) is not a secret pattern. A
`Data source name not found` message without `=` is not a connection-string
match.

**Raw-capture finding.** A file matching a raw-capture pattern is reported at
line 1 with the pattern name `raw-capture-file`; its lines are also scanned
with the secret patterns above.

**Output and exit.** Print `path:line: <pattern-name>` (repo-relative, `/`),
sorted by path, line, then pattern name, unique. Never print the matched value,
the line text, or the file content. Exit 1 on any finding; exit 0 with a
one-line summary (`secret scan passed (N files)`).

**`-SelfTest`.** Hermetic temp directory with `git init -q` and `git add -A`
(so tracked vs ignored behavior is exercised). Cover at least:

- clean expected file with `"token": 1` and `"Data source name not found"` →
  exit 0;
- `test-data/expected/leak.json` with `Password=hunter2` → exit 1, output
  matches `test-data/expected/leak\.json:1: password-assignment`, output does
  not contain `hunter2`;
- `test-data/expected/leak.json` with `Data Source=foo;UID=sa;PWD=bar` →
  `connection-string-keyword` and `password-assignment`, no matched values;
- `Bearer abcdefghijklmnop` → `bearer-token`, no value;
- `-----BEGIN PRIVATE KEY-----` → `private-key`;
- `ghp_` plus 20 characters → `github-token`;
- tracked `SQL.LOG` → `SQL.LOG:1: raw-capture-file`;
- tracked `foo.dsn` → `foo.dsn:1: raw-capture-file`;
- tracked `.env` → `.env:1: raw-capture-file`;
- tracked `connection-string.txt` → `connection-string.txt:1: raw-capture-file`;
- tracked `dsn.ini` with `DSN=foo` → `dsn.ini:1: raw-capture-file` and
  `dsn.ini:1: connection-string-keyword`;
- tracked `sdk/src/setup_engine/dsn.rs` with `Password=secret` → exit 0 (a
  source extension is not a raw capture);
- ignored `SQL.LOG` (`.gitignore` contains `SQL.LOG`) → exit 0;
- tracked `.env.example` → exit 0;
- tracked `fuzz/corpus/config/connection-string` with
  `DSN=flex-odbc Test;UID=user;PWD={pa}}ss}` → exit 0;
- tracked `tools/sqlserver-baseline/Scenarios/Foo.cs` with `Password=secret`
  and `Pwd=secret` → exit 0;
- tracked `docs/notes.md` with `Password=secret` → exit 0;
- tracked `SQL.LOG` with `PWD=secret` → `SQL.LOG:1: raw-capture-file` and
  `SQL.LOG:1: password-assignment`, no `secret`.

Print `PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

**CI step.** Add a `Secret scan` step to the `docs_checks` job (section 7):
`.\scripts\check-secrets.ps1`; `if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.

### 2. C type coverage in `docs/developer/conformance-matrix.md` and `scripts/check-docs-export-surface.ps1`

The current `docs/developer/conformance-matrix.md` has 90 export rows with a non-empty
`Test of record` cell but no `(function, C type)` table; the conversion cells
live in `docs/developer/conversion-matrix.md` (not in `touches`). Add a
`## C type coverage` section to `docs/developer/conformance-matrix.md` with this table:

```markdown
| Function | C type | Status | Test of record / evidence |
|---|---|---|---|
```

Use the conversion matrix's group labels verbatim. One row per
`(function, C type group)`:

- `SQLGetData` and `SQLBindCol` — the 13 Matrix 1 C target groups:
  `SQL_C_DEFAULT`, `CHAR / WCHAR`, `integer`, `FLOAT / DOUBLE`, `BIT`,
  `BINARY`, `DATE`, `TIME`, `TIMESTAMP`, `NUMERIC`, `GUID`, `interval 1-field`,
  `interval multi`.
- `SQLBindParameter` — the 15 Matrix 2 C source groups: `SQL_C_DEFAULT`,
  `character`, `exact numeric`, `approximate numeric`, `bit`, `binary`,
  `date`, `time`, `timestamp`, `SQL_C_NUMERIC`, `SQL_C_GUID`,
  `interval C YM single (101-102)`, `interval C YM multi (107)`,
  `interval C DT single (103-106)`, `interval C DT multi (108-113)`.

`Status` is `supported` or `unsupported`. A group is `supported` when at least
one SQL source/target family converts to/from it; the per-family cells and
their SQLSTATEs stay in `docs/developer/conversion-matrix.md`. `SQLBindParameter` /
`SQL_C_DEFAULT` is `unsupported` (`HYC00` for every SQL target). Every
`supported` row names at least one exact test ID (no wildcard, no file path
only); every `unsupported` row names a SQLSTATE or an existing spec path.
Recommended rows (the coder may use any exact existing test ID from the
corresponding row-basis proof in `docs/developer/conversion-matrix.md`):

| Function | C type | Status | Test of record / evidence |
|---|---|---|---|
| `SQLGetData` | `SQL_C_DEFAULT` | supported | `default_target_resolves_interval_sql_types`, `get_data_default_targets` |
| `SQLGetData` | `CHAR / WCHAR` | supported | `character_source_converts_to_character_and_parses_typed_targets`, `get_data_char_to_numeric` |
| `SQLGetData` | `integer` | supported | `integers_convert_to_every_integer_width`, `get_data_integer_targets` |
| `SQLGetData` | `FLOAT / DOUBLE` | supported | `doubles_truncate_toward_zero_with_fractional_warning`, `get_data_double_targets` |
| `SQLGetData` | `BIT` | supported | `bit_character_needs_two_units`, `get_data_bit_targets` |
| `SQLGetData` | `BINARY` | supported | `binary_column_renders_hex_to_character`, `binary_from_binary_and_guid_are_unchanged` |
| `SQLGetData` | `DATE` | supported | `date_source_converts_to_date_timestamp_and_character`, `get_data_date_targets` |
| `SQLGetData` | `TIME` | supported | `time_source_converts_to_time_and_character`, `get_data_time_targets` |
| `SQLGetData` | `TIMESTAMP` | supported | `timestamp_character_uses_the_column_scale`, `get_data_timestamp_targets` |
| `SQLGetData` | `NUMERIC` | supported | `decimal_to_numeric_struct_matches_the_capture`, `get_data_numeric_target` |
| `SQLGetData` | `GUID` | supported | `guid_column_converts_to_guid_and_binary`, `get_data_null_new_targets` |
| `SQLGetData` | `interval 1-field` | supported | `interval_targets_parse_character_literals`, `every_capture_struct_matches` |
| `SQLGetData` | `interval multi` | supported | `interval_targets_parse_character_literals`, `every_capture_struct_matches` |
| `SQLBindCol` | `SQL_C_DEFAULT` | supported | `default_target_resolves_interval_sql_types`, `get_data_default_targets` |
| `SQLBindCol` | `CHAR / WCHAR` | supported | `character_source_converts_to_character_and_parses_typed_targets`, `get_data_char_to_numeric` |
| `SQLBindCol` | `integer` | supported | `integers_convert_to_every_integer_width`, `get_data_integer_targets` |
| `SQLBindCol` | `FLOAT / DOUBLE` | supported | `doubles_truncate_toward_zero_with_fractional_warning`, `get_data_double_targets` |
| `SQLBindCol` | `BIT` | supported | `bit_character_needs_two_units`, `get_data_bit_targets` |
| `SQLBindCol` | `BINARY` | supported | `binary_column_renders_hex_to_character`, `binary_from_binary_and_guid_are_unchanged` |
| `SQLBindCol` | `DATE` | supported | `date_source_converts_to_date_timestamp_and_character`, `get_data_date_targets` |
| `SQLBindCol` | `TIME` | supported | `time_source_converts_to_time_and_character`, `get_data_time_targets` |
| `SQLBindCol` | `TIMESTAMP` | supported | `timestamp_character_uses_the_column_scale`, `get_data_timestamp_targets` |
| `SQLBindCol` | `NUMERIC` | supported | `decimal_to_numeric_struct_matches_the_capture`, `get_data_numeric_target` |
| `SQLBindCol` | `GUID` | supported | `guid_column_converts_to_guid_and_binary`, `get_data_null_new_targets` |
| `SQLBindCol` | `interval 1-field` | supported | `interval_targets_parse_character_literals`, `every_capture_struct_matches` |
| `SQLBindCol` | `interval multi` | supported | `interval_targets_parse_character_literals`, `every_capture_struct_matches` |
| `SQLBindParameter` | `SQL_C_DEFAULT` | unsupported | `HYC00` (all SQL targets; `conversion_states_follow_the_reference_tables`) |
| `SQLBindParameter` | `character` | supported | `character_decimal_text_states_follow_the_character_table`, `bind_parameter_execute_character_integer` |
| `SQLBindParameter` | `exact numeric` | supported | `integer_bindings_are_range_checked`, `bind_parameter_execute_integer` |
| `SQLBindParameter` | `approximate numeric` | supported | `approximate_values_convert_to_decimal_targets`, `bind_parameter_execute_double` |
| `SQLBindParameter` | `bit` | supported | `conversion_states_follow_the_reference_tables`, `bit_to_interval_is_undefined` |
| `SQLBindParameter` | `binary` | supported | `binary_values_convert_to_binary_character_and_fixed_targets`, `binary_length_states_follow_the_binary_table` |
| `SQLBindParameter` | `date` | supported | `temporal_structures_convert_across_the_temporal_and_character_targets`, `bind_parameter_execute_date` |
| `SQLBindParameter` | `time` | supported | `temporal_structures_convert_across_the_temporal_and_character_targets`, `bind_parameter_execute_time` |
| `SQLBindParameter` | `timestamp` | supported | `temporal_structures_convert_across_the_temporal_and_character_targets`, `bind_parameter_execute_timestamp` |
| `SQLBindParameter` | `SQL_C_NUMERIC` | supported | `numeric_struct_decodes_the_little_endian_magnitude`, `numeric_struct_uses_the_apd_scale` |
| `SQLBindParameter` | `SQL_C_GUID` | supported | `guid_struct_reorders_to_canonical`, `guid_character_target_36_succeeds` |
| `SQLBindParameter` | `interval C YM single (101-102)` | supported | `interval_single_field_to_exact_numeric`, `interval_same_class_target_succeeds` |
| `SQLBindParameter` | `interval C YM multi (107)` | supported | `interval_multi_field_to_exact_numeric_is_07006`, `interval_field_truncation_is_22015` |
| `SQLBindParameter` | `interval C DT single (103-106)` | supported | `interval_single_field_to_exact_numeric`, `interval_single_field_fraction_to_integer_succeeds` |
| `SQLBindParameter` | `interval C DT multi (108-113)` | supported | `interval_multi_field_to_exact_numeric_is_07006`, `interval_leading_precision_overflow_is_22015` |

**Checker extension.** Extend `scripts/check-docs-export-surface.ps1` (do not
add a sibling; the touches list has no new conformance script). Add
`[switch]$SelfTest` and keep the existing checks (a), (b), (c). Add check (d):

- Find the `## C type coverage` heading and the table with header
  `| Function | C type | Status | Test of record / evidence |`. Missing heading
  or header → finding at line 1.
- For each data row:
  - `Function` must name exactly one export (`Get-FunctionNames`); otherwise
    `path:line: <name> is not an export`.
  - `C type` is trimmed of whitespace and backticks; compare
    case-insensitively to the required labels above.
  - `Status` must be `supported` or `unsupported`; otherwise
    `path:line: status must be supported or unsupported`.
  - `supported`: extract backticked tokens; strip a leading `path::` prefix and
    a trailing `()`; ignore tokens containing `/`, ending in
    `.rs`/`.md`/`.json`/`.cs`/`.java`/`.toml`/`.ps1`, containing `*`, or
    shaped like a SQLSTATE (`HY000`, `07006`, `01S07`, etc.). A candidate
    matches when it is a whole word (case-sensitive) in the test-ID search
    set. No matching candidate → `path:line: supported cell <Function>/<C type>
    has no existing test ID`.
  - `unsupported`: the cell must contain a SQLSTATE token (`HYC00`, `07006`,
    `HY000`, `22018`, `22007`, `22008`, `22001`, `22003`, `22015`, `01S07`,
    `01004`) or a backticked existing spec path; otherwise `path:line:
    unsupported cell <Function>/<C type> has no evidence`.
- Require every one of the 41 `(Function, C type)` pairs above; a missing pair
  → `docs/developer/conformance-matrix.md:1: missing C type coverage row for
  <Function>/<C type>`; a duplicate → `path:line: duplicate C type coverage
  row for <Function>/<C type>`. Extra valid rows are allowed.
- Test-ID search set: `sdk/src/**/*.rs`, `sdk/abi-tests/tests/**/*.rs`,
  `test-harness/tests/**/*.rs`, `crates/**/tests/**/*.rs`,
  `crates/**/src/**/*.rs`, `samples/**/*.cs`, `samples/**/*.java`,
  `samples/**/*.rs`, `test-data/expected/function-baselines.json`, and
  `test-data/expected/query-baselines.json`. Do not search `docs/`,
  `scripts/`, or `tools/sqlserver-baseline/`.

**Output and exit.** Keep `path:line: message` (repo-relative, `/`), sorted
unique. Exit 1 on any finding; exit 0 with the existing summary plus the C type
coverage row count.

**`-SelfTest`.** Hermetic temp repo with a minimal export list
(`SQLGetData`, `SQLBindCol`, `SQLBindParameter`), the Export table, the C type
coverage table, `docs/developer/odbc-support.md` with a `## Not supported` section, the
three count files, a test file with `fn existing_test() {}`, and a baseline
JSON with `"name": "existing_replay"`. Cover at least: clean table; supported
row with a missing test ID; supported row with an empty test cell; supported
row with a wildcard or file-path-only test cell; unsupported row with `HYC00`;
unsupported row with no evidence; missing required row; duplicate row; unknown
function; invalid status; and the existing export-surface checks (missing
export row, unknown export in the matrix, stated count mismatch). Print
`PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

### 3. `scripts/check-rs-line-budget.ps1`

New offline script. Parameters: `[string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)`,
`[string]$BaselineRef = 'HEAD'`, and `[switch]$SelfTest`.
`$ErrorActionPreference = 'Stop'`.

**Scan set.** Every `.rs` file under `sdk/src` recursively. Count lines with
`Get-Content` (all lines, including blank; matches `wc -l` on the current tree:
`ffi/statement.rs` 10,325, `auth.rs` 5,243, `setup_engine/dialog.rs` 4,748,
`convert/parameter/mod.rs` 4,538, `descriptor/mod.rs` 4,398, `result_set.rs`
3,609; the next largest is `platform.rs` 2,702). The task record's 9,917 for
`ffi/statement.rs` is stale.

**Baseline.** Resolve `$BaselineRef` with `git -C $RepoRoot rev-parse --verify
--quiet $BaselineRef`; if it fails, print `cannot resolve baseline ref
'<ref>'` and exit 1. For each current file, read the baseline line count with
`git -C $RepoRoot show "<BaselineRef>:<relative>"`; a file absent at the
baseline has baseline count 0.

**Rules.**

- `current > 3000` and `baseline > 3000` and `current > baseline` → failure:
  `path:1: <current> lines grew from <baseline> at <BaselineRef> (above the
  3,000-line budget)`.
- `current > 3000` otherwise (including a file that crossed the threshold or is
  new) → warning: `path:1: warning: <current> lines exceeds the 3,000-line
  budget`.
- `current <= 3000` → no finding.
- A file that shrinks while still above 3,000 warns but does not fail.
- `sdk/src/odbc/ffi/statement.rs` is not exempt; it is one of the six
  grandfathered files and must not grow. Do not split it in this task (F12;
  `11-ffi-statement-split` owns the split).

**Output and exit.** Print warnings and failures as `path:1: ...` (repo-relative,
`/`), sorted by path. Exit 1 on any failure; exit 0 with a summary
(`rs line budget passed (N files, M warnings)` or `rs line budget failed (N
files, M warnings, K failures)`). The six current files produce six warnings
and exit 0 when unchanged.

**`-SelfTest`.** Hermetic temp git repo (`git init -q`, commit a baseline,
modify the working tree, run with `-BaselineRef HEAD`). Cover at least: clean
small file; exactly 3,000 lines; new file at 3,001 (warn, exit 0); crossing
from 2,999 to 3,001 (warn, exit 0); growing from 3,001 to 3,002 (fail, exit 1);
shrinking from 3,500 to 3,400 (warn, exit 0); unchanged at 3,001 (warn, exit
0); non-`.rs` file above 3,000 (ignored); `.rs` file outside `sdk/src`
(ignored); invalid baseline ref (exit 1); `ffi/statement.rs` growing (fail).
Print `PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

**CI step.** Add a `Rust line budget` step to `docs_checks` (section 7):
`.\scripts\check-rs-line-budget.ps1 -BaselineRef origin/main`;
`if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.

### 4. Size budget in `scripts/check-agent-docs.ps1`

Add a size budget to the existing script; keep the four existing rules and the
`$PendingOperatorChanges` allowlist. Budgets are binary kilobytes:
12 KB = 12,288 bytes; 15 KB = 15,360 bytes. Measure with
`(Get-Item -LiteralPath $full).Length`.

- `CLAUDE.md` over 12,288 bytes → finding:
  `CLAUDE.md:1: <N> bytes exceeds the 12 KB budget (12288 bytes)`; exit 1.
- `.claude/rules/*.md` over 15,360 bytes:
  - while `.claude/rules/odbc-behavior.md` exists (the rule split is not
    applied) → warning:
    `path:1: warning: <N> bytes exceeds the 15 KB rule-file budget (15360
    bytes); the rule split is pending`; exit 0 if there are no findings;
  - when `.claude/rules/odbc-behavior.md` is absent (the operator applied
    `docs/archive/agent-changes/rules-split.md`, which deletes it and adds the six
    per-area files) → finding:
    `path:1: <N> bytes exceeds the 15 KB rule-file budget (15360 bytes)`;
    exit 1.
- Exactly 12,288 / 15,360 bytes passes. The size budget is not allowlisted.
- Print warnings before findings; exit 1 only on findings. The summary is
  `agent docs check passed (N files)` or `agent docs check passed (N files, M
  warnings)`.

Current tree: `CLAUDE.md` is 10,236 bytes (passes); `.claude/rules/odbc-behavior.md`
is 46,801 bytes (warns until the operator applies the split);
`wire-protocol.md` 11,538, `adr-process.md` 2,324, `replay-fixtures.md` 1,105
(pass).

**`-SelfTest`.** Add cases to the existing self-test: `CLAUDE.md` at 12,288
bytes (exit 0); at 12,289 bytes (exit 1, `over the 12 KB budget`); rule file at
15,360 bytes (exit 0, no warning); rule file at 15,361 bytes with
`odbc-behavior.md` present (exit 0, warning); rule file at 15,361 bytes with
`odbc-behavior.md` absent (exit 1, no `warning:`); a warning plus a normal
finding (exit 1, both printed). Create exact byte lengths with
`[System.IO.File]::WriteAllText` (UTF-8, no BOM, no newline). Keep the existing
cases green.

### 5. `.github/CODEOWNERS` and the operator step

Add `.github/CODEOWNERS` with the maintainer handle `@xsgao-github` (the only
human author in the repository history; the operator may replace it with a
team handle). Cover the protected surfaces:

```text
# Code owners for the protected surfaces (G7-23).
# The operator enables "Require review from Code Owners" on main.
.github/CODEOWNERS @xsgao-github
.claude/ @xsgao-github
CLAUDE.md @xsgao-github
.github/workflows/ @xsgao-github
scripts/queue-*.ps1 @xsgao-github
proto/ @xsgao-github
sdk/src/odbc/ffi/ @xsgao-github
deny.toml @xsgao-github
Cargo.toml @xsgao-github
```

The operator step is outside the repository: enable **Require review from Code
Owners** on the `main` branch protection rule. Record it in the PR body with
this line:

```text
Operator step: enable "Require review from Code Owners" on the main branch protection rule (Settings -> Branches -> main -> Require review from Code Owners).
```

Also record it in `docs/developer/ai-assisted-development.md` §8 (section 8 below).

### 6. `ci.yml` `changes` job and `.github/PULL_REQUEST_TEMPLATE.md`

- `.github/workflows/ci.yml` `changes` job, `Classify changed paths` case:
  add `CLAUDE.md` to the tooling arm:
  `.claude/* | CLAUDE.md | config/* | scripts/* | .github/*)`.
  A `CLAUDE.md`-only diff is then classified as code (`docs_only=false`), so
  the code jobs run; `docs_checks` already runs on every PR.
- `scripts/gate.ps1` `Test-DocsOnly`: add `$normalized -eq 'CLAUDE.md'` to the
  tooling condition (alongside `.claude/*`, `config/*`, `scripts/*`,
  `.github/*`) so the gate's docs-only rule matches the CI `changes` job.
- `.github/PULL_REQUEST_TEMPLATE.md` checklist item 1 (line 7): replace
  `- [ ] One ODBC function per branch and PR.` with the D18 intake-batch
  wording from `docs/test-specs/phase-11/rulebook-consolidation.md` §3.4:

  ```markdown
  - [ ] One ODBC function per branch and PR (D18); an intake batch may bundle at most 5 functions in one PR, with one commit pair and one reviewer pass per function.
  ```

### 7. Wiring into `ci.yml` `docs_checks` and `scripts/gate.ps1`

**`.github/workflows/ci.yml` `docs_checks` job.** Keep the existing
`if: ${{ !cancelled() && github.event_name != 'schedule' }}` (no `docs_only`
condition), `fetch-depth: 0`, and the four existing steps. Add two steps, each
`shell: pwsh`:

- `Secret scan` — `.\scripts\check-secrets.ps1`;
  `if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.
- `Rust line budget` — `.\scripts\check-rs-line-budget.ps1 -BaselineRef
  origin/main`; `if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.

The existing `Docs export surface` step runs the extended
`check-docs-export-surface.ps1`; the existing `Agent docs` step runs the
extended `check-agent-docs.ps1`. Any non-zero exit fails the job.

**`scripts/gate.ps1`.** Add three stages before the `Test-DocsOnly` early
return, after the existing `agent-docs` stage, each with a timing block and a
throw on non-zero exit:

- `docs-export-surface` — `& (Join-Path $PSScriptRoot
  'check-docs-export-surface.ps1')`.
- `secrets` — `& (Join-Path $PSScriptRoot 'check-secrets.ps1')`.
- `rs-line-budget` — `& (Join-Path $PSScriptRoot 'check-rs-line-budget.ps1')
  -BaselineRef $mergeBase`.

The existing `agent-docs` stage runs the extended `check-agent-docs.ps1`.
All four run for docs-only diffs because they precede the early return.

### 8. `docs/developer/ai-assisted-development.md` updates

- §8 "main is protected" (lines 480-483): after the D18 sentence, add:
  "`.github/CODEOWNERS` names the protected surfaces (`.claude/`, `CLAUDE.md`,
  `.github/workflows/`, `scripts/queue-*.ps1`, `proto/`, `sdk/src/odbc/ffi/`,
  `deny.toml`, `Cargo.toml`); the operator enables **Require review from Code
  Owners** on `main`."
- §10.2 commands: add `.\scripts\check-secrets.ps1 -SelfTest`,
  `.\scripts\check-rs-line-budget.ps1 -SelfTest`,
  `.\scripts\check-docs-export-surface.ps1 -SelfTest`, and
  `.\scripts\check-agent-docs.ps1 -SelfTest`.
- §10.3 source-of-truth map: add a row for the repo hygiene checks naming
  `scripts/check-secrets.ps1`, `scripts/check-docs-export-surface.ps1`,
  `scripts/check-rs-line-budget.ps1`, `scripts/check-agent-docs.ps1`, and
  `.github/CODEOWNERS`, with the four `-SelfTest` commands and the docs
  `docs/developer/conformance-matrix.md` and this guide section 8.
- §10.4 change checklist: add "A new check has a `-SelfTest` and is wired into
  `docs_checks` and `gate.ps1`."

## Verification

Run from the repository root in PowerShell 7:

```powershell
.\scripts\check-secrets.ps1 -SelfTest
.\scripts\check-secrets.ps1
.\scripts\check-docs-export-surface.ps1 -SelfTest
.\scripts\check-docs-export-surface.ps1
.\scripts\check-rs-line-budget.ps1 -SelfTest
.\scripts\check-rs-line-budget.ps1 -BaselineRef origin/main
.\scripts\check-agent-docs.ps1 -SelfTest
.\scripts\check-agent-docs.ps1
.\scripts\gate.ps1 -Base origin/main
```

The reviewer also checks: `check-secrets.ps1` prints only `path:line:
<pattern-name>` and never a matched value; the six `tools/sqlserver-baseline/`
C# hits, `fuzz/corpus/config/connection-string`, and
`sdk/src/setup_engine/dsn.rs` are not flagged; the C type
coverage table has all 41 rows and every supported row names an existing test
ID; `check-rs-line-budget.ps1` warns on the six current files and fails only
when an above-threshold file grows; `check-agent-docs.ps1` warns on
`odbc-behavior.md` and fails on `CLAUDE.md` over 12,288 bytes; `.github/CODEOWNERS`
covers the listed paths; `ci.yml` `changes` treats `CLAUDE.md` as tooling;
`PULL_REQUEST_TEMPLATE.md` item 1 matches the D18 wording; `docs_checks` and
`gate.ps1` run all checks before the docs-only early return; the PR body
records the operator step.

## Conflicts / pending

- The task record's `ffi/statement.rs` 9,917 lines is stale; the current count
  is 10,325. The other five above-threshold files are `auth.rs` 5,243,
  `setup_engine/dialog.rs` 4,748, `convert/parameter/mod.rs` 4,538,
  `descriptor/mod.rs` 4,398, and `result_set.rs` 3,609.
- The rule split is operator-applied (`docs/archive/agent-changes/rules-split.md`).
  `.claude/rules/odbc-behavior.md` is 46,801 bytes, so the size budget warns
  until the operator deletes it and adds the six per-area files; then it flips
  to fail. The lane cannot edit `.claude/**`.
- `.github/CODEOWNERS` uses `@xsgao-github`, the only human author in the
  repository history. If the operator prefers a team handle, replace it. The
  operator must enable "Require review from Code Owners" on `main`; the
  repository change cannot toggle branch protection.
- `docs/developer/conformance-matrix.md` has no `(function, C type)` table today; the
  conversion cells live in `docs/developer/conversion-matrix.md`, which is not in
  `touches`. The spec adds the table to `docs/developer/conformance-matrix.md` and leaves
  `docs/developer/conversion-matrix.md` unchanged. If the architect prefers the table in
  `docs/developer/conversion-matrix.md`, expand `touches`.
- `fuzz/corpus/config/connection-string` contains
  `DSN=flex-odbc Test;UID=user;PWD={pa}}ss}` and is a tracked test corpus, not
  a raw capture. The raw-capture pattern requires an extension or a `.dsn`/
  `.udl`/`.conn`/`.connection*` suffix, so it is not flagged.
- `test-data/expected/function-baselines.json` contains `"token": 1`; the
  secret patterns do not match a bare `token` key.
- `tools/sqlserver-baseline/` has six `Password=|PWD=` hits in C# source
  (`Docker.cs:73,75,77,79`, `ScenarioContext.cs:415`, `Sql.cs:18`); the scan
  set excludes that directory.
- `docs/developer/queue-lanes.md` is not in `touches`; the CODEOWNERS operator step is
  recorded in `docs/developer/ai-assisted-development.md` and the PR body. If the
  architect wants it in `docs/developer/queue-lanes.md`, expand `touches`.
- `scripts/check-docs-export-surface.ps1` has no `-SelfTest` today; the spec
  adds one. The `docs_checks` `Docs export surface` step runs the script
  without `-SelfTest`; the self-test is a local/verification command.
- Treating `CLAUDE.md` as tooling in `ci.yml` `changes` and `gate.ps1`
  `Test-DocsOnly` means a `CLAUDE.md`-only diff runs the full code jobs and
  fmt/clippy/test. This is the intended parity with the agent directory.
- `docs/developer/ai-assisted-development.md` is scanned by `check-agent-docs.ps1`; the
  new backticked script paths and `-SelfTest` flags must exist when the doc
  edit lands.
