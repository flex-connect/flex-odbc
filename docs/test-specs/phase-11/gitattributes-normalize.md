# Gitattributes normalization (Phase 11, tooling)

Plan task: `11-gitattributes-normalize`. Findings: Grok 07 G7-24 (Low),
operator item A9.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a line-ending and
repository-hygiene change with no ODBC reference. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/gitattributes_normalize.rs`; the coder extends
`.gitattributes`, writes the operator draft, updates the two deferred entries
to point to the draft (keeping them open), and updates the existing
`crate_surface.rs` assertion that pins `.gitattributes` to `*.ps1` only.

## Scope

In scope (line-ending and repository hygiene; no logic, SQLSTATE,
wire-protocol, or baseline change):

1. **Extend `.gitattributes`.** Replace the `*.ps1`-only file with a full text
   normalization policy:
   - `* text=auto eol=lf` (the default for every text file).
   - Explicit LF rules for `.ps1`, `.rs`, `.md`, `.java`, `.cs`, `.json`,
     `.toml`, `.yml`, `.proto`, `.py`, `.txt`, and `.csv`.
   - Binary rules that keep binary files untouched: at least
     `fuzz/corpus/protobuf/* binary` and common binary extensions.
   - `fuzz/corpus/config/*` is text and must not be marked binary.
2. **Renormalize outside `.claude/`.** Run `git add --renormalize` on every
   path outside the agent directory (for example
   `git add --renormalize . ':(exclude).claude'`). In this lane worktree the
   command is a no-op because every tracked text file is already LF (see
   "Measured current tree"); the coder still runs it and verifies
   `git ls-files --eol` shows no CRLF outside `.claude/`.
3. **Verify the golden run and the full gate.** Run the acceptance commands
   below after the `.gitattributes` change. No `.csv` view or baseline is
   byte-compared, so no exclusions are needed (see "Measured current tree").
4. **Operator draft for `.claude/`.** Write
   `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` covering the 18
   CRLF files under `.claude/` in the primary checkout, with the exact
   `git add --renormalize .claude` command and the working-tree rewrite
   `git checkout -- .claude`.
5. **Deferred entry pointer.** Update
   `DEF-2026-12-18-gitattributes-normalize` in `docs/archive/deferred/open.md` and
   `docs/archive/deferred/archive/2026-12.md` to point to the operator draft, keeping
   the entry open until the operator applies it. Once the operator applies the
   draft, the entry is closed in `docs/archive/deferred/open.md` and marked resolved in
   `docs/archive/deferred/archive/2026-12.md` (#848).
6. **Existing test update.** Update
   `test-harness/tests/crate_surface.rs::repo_hygiene_docs_and_gitattributes`,
   which currently asserts `.gitattributes` contains only
   `*.ps1 text eol=lf`, so the existing suite stays consistent with the
   extended file.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. Existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).
- The tester does not implement `.gitattributes`, the operator draft, the
  deferred-entry edits, or the `crate_surface.rs` update.

## Measured current tree

- `.gitattributes` currently contains only:
  ```gitattributes
  # PowerShell scripts are checked out with LF line endings.
  *.ps1 text eol=lf
  ```
- `git ls-files --eol` in this lane worktree reports 1023 tracked files:
  1022 `i/lf w/lf` and 1 `i/-text w/-text`
  (`fuzz/corpus/protobuf/connect-request`). There are **0 CRLF files** in the
  lane worktree. `.claude/` has 41 tracked files, all `i/lf w/lf` here.
- The task's 357 CRLF files (18 under `.claude/`) are in the primary
  checkout's working tree, which the lane cannot see or write. The lane's
  `git add --renormalize` is therefore a no-op. The test must not fail on the
  lane's already-LF state; the tracked-file guard is green now and stays
  green after the coder's changes.
- Binary files: `fuzz/corpus/protobuf/connect-request` is binary protobuf
  (`i/-text w/-text`). `fuzz/corpus/config/connection-string`,
  `fuzz/corpus/config/setup-schema.json`, and
  `fuzz/corpus/config/transport-endpoint` are text (`i/lf w/lf`). No
  image/dll/exe/etc. files are tracked today; the binary rules are forward
  protection.
- Byte-compared CSV/baseline check: `test-harness/src/function_baselines.rs`
  and `test-harness/src/query_baselines.rs` parse JSON; `test-data/expected/*.csv`
  are generated human-readable views; `tools/sqlserver-baseline/QueryBaselines.cs`
  writes LF (`string.Join("\n", output) + "\n"`) and
  `tools/sqlserver-baseline/Program.cs` writes LF JSON
  (`Replace("\r\n", "\n")` and `json + "\n"`). No `.csv` view or baseline is
  byte-compared, so no exclusions are needed.
- `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` both carry
  `DEF-2026-12-18-gitattributes-normalize` as open.

## Target layout

### 1. `.gitattributes`

The file must contain these rules (comments and blank lines allowed; whitespace
between tokens is normalized):

- `* text=auto eol=lf`
- Explicit LF rules for each of `.ps1`, `.rs`, `.md`, `.java`, `.cs`, `.json`,
  `.toml`, `.yml`, `.proto`, `.py`, `.txt`, `.csv`:
  `*.<ext> text eol=lf` (a `text=auto` spelling is accepted).
- Binary rules:
  - `fuzz/corpus/protobuf/* binary`
  - `*.png binary`, `*.jpg binary`, `*.jpeg binary`, `*.gif binary`,
    `*.ico binary`, `*.bmp binary`, `*.webp binary`, `*.dll binary`,
    `*.exe binary`, `*.pdb binary`, `*.zip binary`, `*.gz binary`,
    `*.7z binary`, `*.pdf binary`, `*.woff binary`, `*.woff2 binary`,
    `*.ttf binary`, `*.bin binary`.
- No binary rule for `fuzz/corpus/config/*` (those files are text).

### 2. Operator draft

`docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` exists and covers the
18 CRLF files under `.claude/` in the primary checkout. It contains the exact
commands:

```powershell
git add --renormalize .claude
git checkout -- .claude
```

`git add --renormalize .claude` re-applies the attributes to tracked files
under `.claude/` and stages the normalized LF content in the index; it does
not rewrite the working tree. `git checkout -- .claude` copies the staged
index content back to the working tree so the files become LF. The draft warns
the operator to run from the primary checkout root, to commit or stash
unrelated `.claude/` edits first (the checkout discards unstaged working-tree
changes under `.claude/`), and to verify with `git ls-files --eol .claude`.
It does not recommend `git rm --cached -r .claude && git reset --hard`, because
`git reset --hard` discards working-tree changes repo-wide.

### 3. Deferred entry

`DEF-2026-12-18-gitattributes-normalize` is closed in
`docs/archive/deferred/open.md` and marked resolved in
`docs/archive/deferred/archive/2026-12.md` once the operator applies the draft (#848);
the archive entry points to `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`.

### 4. Existing `crate_surface.rs` assertion

`test-harness/tests/crate_surface.rs::repo_hygiene_docs_and_gitattributes`
currently requires `.gitattributes` to contain only `*.ps1 text eol=lf`.
Extending `.gitattributes` breaks that assertion; the coder updates it in the
same implementation commit to accept the extended rules (for example, assert
the file contains `*.ps1 text eol=lf` and the new default/binary rules, or
relax the "only" check).

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- Every tracked text file outside `.claude/` is LF (`i/lf w/lf`); binary files
  stay untouched.
- No `.csv` view or baseline is excluded: none is byte-compared.
- No new dependencies.
- The operator draft is the only place the `.claude/` renormalization is
  applied; the lane does not write `.claude/`.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test gitattributes_normalize -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The `cargo run` line is the unified golden run; `gate.ps1`
is the full gate.

## Test contract

`test-harness/tests/gitattributes_normalize.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree
and passes once the coder implements the changes. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent. The
tracked-file guard invokes `git -C <root> ls-files --eol` through
`std::process::Command`.

| Test | Assertion |
| --- | --- |
| `gitattributes_normalizes_text_and_keeps_binaries_untouched` | `.gitattributes` exists; contains `* text=auto eol=lf`; has an explicit LF rule (`text` or `text=auto` plus `eol=lf`) for each of `.ps1`, `.rs`, `.md`, `.java`, `.cs`, `.json`, `.toml`, `.yml`, `.proto`, `.py`, `.txt`, `.csv`; has `binary` rules for `fuzz/corpus/protobuf/*` and the common binary extensions; does not mark `fuzz/corpus/config/*` binary |
| `tracked_text_files_outside_agent_dir_are_lf` | `git ls-files --eol` reports no `crlf` or `mixed` index/worktree line endings for tracked text files outside `.claude/` (binary `-text` files and `.claude/` paths are skipped); at least one tracked text file is checked |
| `operator_draft_covers_agent_directory` | `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` exists, mentions `.claude/` and the 18-file count, and contains `git add --renormalize .claude` and `git checkout -- .claude` |
| `deferred_entry_points_to_operator_draft` | `DEF-2026-12-18-gitattributes-normalize` is absent from `docs/archive/deferred/open.md`, and the `docs/archive/deferred/archive/2026-12.md` entry is marked resolved and references `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` |

The test does not pin comment text, rule order, or the exact wording of the
operator draft beyond the required commands, path, and 18-file count.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `gitattributes_normalizes_text_and_keeps_binaries_untouched` | host-only tooling | red: `.gitattributes` has only `*.ps1 text eol=lf`; no `* text=auto eol=lf`, explicit extension rules, or binary rules | **green** |
| `tracked_text_files_outside_agent_dir_are_lf` | host-only tooling | green guard: all 1022 tracked text files in the lane are `i/lf w/lf`; the binary protobuf file is skipped | **green** |
| `operator_draft_covers_agent_directory` | host-only tooling | red: `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` is absent | **green** |
| `deferred_entry_points_to_operator_draft` | host-only tooling | red: the open and archive entries do not reference the operator draft | **green** (resolved in archive; closed in open.md) |

## Conflicts / pending

- **Lane vs primary checkout CRLF discrepancy.** The task says 357 CRLF files
  (18 under `.claude/`); this lane worktree has 0 CRLF files (1022 `i/lf w/lf`
  plus 1 binary `i/-text w/-text`). The primary checkout's working tree is
  outside the lane's allowed paths. The lane's `git add --renormalize` is a
  no-op; the tracked-file guard is green now and does not fail on the lane's
  already-LF state. The operator draft covers the 18 `.claude/` files in the
  primary checkout.
- **`.claude/` file count.** `.claude/` has 41 tracked files in the lane; the
  task says 18 are CRLF in the primary checkout. The operator draft covers the
  `.claude/` directory with `git add --renormalize .claude` and
  `git checkout -- .claude`, which renormalizes whichever tracked files are
  CRLF.
- **Binary files.** `fuzz/corpus/protobuf/connect-request` is binary protobuf;
  `fuzz/corpus/config/*` are text. No image/dll/exe/etc. are tracked today.
  The binary rules are forward protection and must not mark
  `fuzz/corpus/config/*` binary.
- **No CSV/baseline exclusions.** `test-harness/src/function_baselines.rs` and
  `query_baselines.rs` parse JSON; `test-data/expected/*.csv` are generated
  human-readable views; `QueryBaselines.cs` and `Program.cs` write LF. No
  `.csv` view or baseline is byte-compared, so no exclusions are needed.
- **Deferred entry decision.** The coder updates
  `DEF-2026-12-18-gitattributes-normalize` in `docs/archive/deferred/open.md` and
  `docs/archive/deferred/archive/2026-12.md` to point to
  `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`, keeping the entry
  open until the operator applies the draft. The operator applied the draft and
  #848 closed the entry, so the test now asserts the resolved state.
  `docs/archive/deferred.md` is unchanged.
- **Existing `crate_surface.rs` assertion.** Extending `.gitattributes` breaks
  `test-harness/tests/crate_surface.rs::repo_hygiene_docs_and_gitattributes`,
  which asserts `.gitattributes` contains only `*.ps1 text eol=lf`. The coder
  must update that assertion in the implementation commit; the tester does not
  edit `crate_surface.rs`.
- **Git renormalize behavior.** `git add --renormalize .claude` updates the
  index only; `git checkout -- .claude` rewrites the working tree from the
  renormalized index. The draft warns to commit or stash unrelated `.claude/`
  edits first and avoids `git reset --hard`.
- No ODBC reference or capture conflict applies; this is a tooling contract.
