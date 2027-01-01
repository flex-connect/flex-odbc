# Phase 11 — ADR: SQL normalization extension seam and sidecar opt-out (`11-adr-sql-normalization-seam`)

> **Superseded for bracket handling by ADR 0043:** `ScanRules` and the
> bracket-identifier scanner are removed; `[` is ordinary text for every
> profile. The `ScanRules`/`bracket_identifiers` design below records the
> original ADR 0022 stage-1 seam.

Plan task: `11-adr-sql-normalization-seam` (Phase 11, lane 1, branch
`feat/adr-sql-normalization-seam`). Findings: Grok 08 G8-8 (S2),
`docs/audits/architecture/agreed-findings.md:862-876`; S2 row `:712`; related G1-9
`docs/audits/architecture/agreed-findings.md:518`.

This is a **docs-only ADR task**. There is no ODBC entrypoint, no ODBC reference
page, no SQL Server capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
change, no baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md`
deviation entry. The tester writes only this spec; the coder/architect writes
the ADR, the grill notes, and the deferred entries. The ADR is design only; no
implementation lands in this task.

## Authority

- Task record `11-adr-sql-normalization-seam` (goal, notes, `touches`).
- `docs/audits/architecture/agreed-findings.md` G8-8 / S2 (`:862-876`, `:712`) and
  G1-9 (`:518`).
- `docs/adr/0017-host-sql-normalization.md` (§1 `:38-57`, §2 `:59-93`, §3
  `:95-179`, §4 `:181-187`, §5 `:189-197`, §6 `:199-225`, §7 `:227-261`).
- `.claude/skills/adr-grill/SKILL.md` and `.claude/rules/adr-process.md`.
- `scripts/check-adr-grill.ps1`.
- Owner direction of 2026-12-18 (quoted in §2.2).
- `docs/archive/deferred.md`, `docs/archive/deferred/open.md`,
  `docs/archive/deferred/archive/2026-12.md`.
- `docs/developer/sidecar-guide.md` §5b (`:483-605`).
- `proto/driver.proto` `HelloResponse` (`:112-131`).
- `sdk/src/odbc/sql_normalize/` (`mod.rs`, `engine.rs`, `mappings.rs`).
- `docs/adr/grill-notes/0015-0017-grill-notes.md` (grill-notes format).

## Scope

Allowed edits for the ADR task:

- `docs/adr/0022-<slug>.md` (new ADR);
- `docs/adr/grill-notes/0022-<slug>-grill-notes.md` (new grill notes);
- `docs/archive/deferred/open.md` (S2 ADR-pending item);
- `docs/archive/deferred/archive/2026-12.md` (full archive entry);
- `docs/archive/deferred.md` (index counts only, if the item count changes).

Do not edit `sdk/`, `proto/`, `samples/`, `scripts/`, `test-data/`, `tools/`,
`.claude/`, or `.github/`. Do not commit; the architect commits the fixture.
The tester does not edit `docs/adr/` or `docs/archive/deferred/`.

## Contract

### 1. ADR file and header

- Path: `docs/adr/0022-<slug>.md`. The next free ADR number is **0022** (0021
  is the highest existing ADR). Never reuse or renumber an ADR.
- `<slug>` is lowercase kebab-case; the same `<slug>` is used in the ADR and
  the grill-notes file names.
- The header follows `.claude/rules/adr-process.md` and opens with
  `# 0022 — <title>` and a bullet list containing:
  - `- **Status:** Proposed` (the owner is the only one who moves it to
    `Accepted`);
  - `- **Date:** <YYYY-MM-DD>`;
  - `- **Deciders:** project owner (direction), task architect (design)`;
  - `- **Related:** ...` (ADR 0017, G8-8/S2, G1-9, `docs/developer/sidecar-guide.md`,
    `proto/driver.proto`, `sdk/src/odbc/sql_normalize/`);
  - `- **Amends:** ADR 0017 §7` **or** `- **Supersedes:** ADR 0017` (exactly
    one; see §2.9);
  - `- **Wire impact:** ...` (must state the additive `HelloResponse` field 17,
    that field 12 stays reserved, no `PROTOCOL_VERSION` bump, and the default);
  - `- **Grill:** required — [notes](0022-<slug>-grill-notes.md)` (exact form;
    the link target must match the notes file name).

### 2. Required ADR content

The ADR must have `## Context`, `## Decision` (numbered decisions),
`## Consequences`, `## Alternatives considered`, and `## Follow-ups`. The
Decision must cover every item below; each is a required decision, not optional
prose.

#### 2.1 Current state and the forced T-SQL half

Describe the current unconditional normalization (ADR 0017 §1, §7 stage 2) and
the forced T-SQL half with **current** `file:line` anchors:

- `sdk/src/odbc/sql_normalize/mappings.rs:40` `CONVERT_TYPES`;
- `:101` `top_rewrite`;
- `:190` `normalize_core`;
- `:293` `rewrite_count_big`;
- `:386` `map_escape`;
- `:70` `normalize_units`, `:83` `normalize_ansi`;
- `sdk/src/odbc/sql_normalize/engine.rs:136` `bracket_starts_identifier`,
  `:192` `skip_bracketed`, `:246` `push_bracket_identifier`, `:119`
  `starts_construct`;
- `sdk/src/odbc/sql_normalize/mod.rs:11-12` module declarations;
- callers: `sdk/src/odbc/ffi/statement.rs:664` `normalize_ansi_statement`,
  `:673` `normalize_wide_statement`, `:733`, `:801`, `:959`, `:1035`;
  `sdk/src/odbc/ffi/connection.rs:1263`, `:1376`; imports
  `statement.rs:35`, `connection.rs:17`.

The G8-8 anchors are stale (the finding cites `map_escape` 318,
`CONVERT_TYPES` 31, `top_rewrite` 92, `rewrite_count_big` 231,
`normalize_core` 177, and callers `ffi/statement.rs:663,726,884,960` and
`ffi/connection.rs:1274,1376`). The ADR must use the current anchors and
re-check them before writing.

State the design tension: the host is dialect-agnostic but unconditionally
normalizes T-SQL; stage 2 removed the capability bit; the bracket rewrite hits
every dialect (G1-9, `docs/audits/architecture/agreed-findings.md:518`).

#### 2.2 Owner direction (2026-12-18)

Record the owner direction verbatim in substance: the input dialect may be any
ODBC dialect (T-SQL/ODBC, PostgreSQL/ODBC, ANSI/ODBC), while the target is
strict ANSI/non-ODBC (for example, removing ODBC sequence escapes); leave an
interface so a later implementation can inject its own SQL parser/translator.

The ADR must define:

- how the host selects the input dialect (T-SQL/ODBC, PostgreSQL/ODBC,
  ANSI/ODBC) and how it produces the strict ANSI/non-ODBC target;
- how this reconciles with ADR 0017 §2 ("conservative, not a translator") and
  §3 (ODBC escapes in scope; `{call}`, `{escape}`, `{guid}` sidecar-owned),
  including what happens to ODBC sequence escapes (`{d}`, `{t}`, `{ts}`,
  `{fn}`, `{oj}`, `{interval}`, `{call}`, `{escape}`, `{guid}`) under the
  strict ANSI/non-ODBC target;
- the effect on `docs/developer/sidecar-guide.md` §5b and on the capture corpus (the
  capture corpus stays ANSI/ODBC; the host output target changes).

#### 2.3 `Rewrite` trait + `Normalizer` seam and injected parser/translator

Define the seam in `sdk/src/odbc/sql_normalize/`:

- a `Rewrite` trait (name and method signatures) for one rewrite pass, with
  the invariants: literal/comment/quoted-identifier preservation, `?` marker
  preservation, idempotence, no rejection, depth cap (`MAX_ESCAPE_DEPTH` 64),
  and a stable ordering/composition contract;
- a `Normalizer` type that owns an ordered list of `Rewrite` implementations
  and is the single entry point for ANSI and wide normalization, replacing the
  direct `mappings::normalize_ansi`/`normalize_units` calls at the FFI call
  sites;
- the current T-SQL/ODBC mappings (`map_escape`, `CONVERT_TYPES`,
  `top_rewrite`, `rewrite_count_big`, `normalize_core`, and the bracket
  identifier rewrite) become one `Rewrite` implementation (the T-SQL/ODBC
  dialect profile), not hard-coded branches in `normalize_core`/`map_escape`;
- the injected parser/translator interface: a trait (for example
  `SqlParser`/`SqlTranslator`) that a later implementation can inject to parse
  and translate its own dialect to strict ANSI/non-ODBC. Define the
  input/output types, error/pass-through behavior, ownership, and how it is
  selected (host-internal vs public SDK API; configuration vs capability bit).
  State whether the interface is public API (and its compatibility/versioning
  impact) or crate-internal.

State that this ADR is design-only and the refactor lands in a follow-up
implementation task.

#### 2.4 Capability-bit wire shape

- Additive `HelloResponse` field; field 12 is reserved and must not be reused
  (`proto/driver.proto:126`).
- Name the next free field number: **17**. Current `HelloResponse` fields are
  1-11, reserved 12, 13-16; field 16 is `supports_wide_decimal`
  (`proto/driver.proto:130`).
- Specify the field name, type (`bool`), polarity (what true/false means), and
  semantics; no `PROTOCOL_VERSION` bump; no reuse of field 12; state whether a
  `HelloRequest` mirror is added (ADR 0017 follow-up says none was added;
  justify).
- State the default when the bit is absent (raw vs normalized) and the
  compatibility consequence for existing version-1 sidecars.

#### 2.5 Default (raw vs normalized)

The ADR must decide and state the default when the sidecar does not advertise
the bit, and justify it against ADR 0017 §7 stage 1 (raw default) and the owner
direction. The default must be one of raw or normalized, not "depends".

#### 2.6 Dual-path migration and removal criterion

- **Stage 1 — dual path.** Capability-negotiated: the host normalizes only
  when the sidecar advertises the bit (or the chosen polarity) and uses the
  raw path when absent. Both paths are tested; the harness runs both dialect
  modes; a handshake-negative test proves the absent bit selects the default.
  Exact-text consumers are rekeyed together: the mock's `REPLAY_CASES` and
  `GOLDEN_CASES`, the DirectQuery case fragments, all three sample catalogs,
  and `docs/developer/sidecar-guide.md`.
- **Removal criterion.** State the explicit condition for removing the
  capability and the raw branch (for example, no capability-absent sidecar
  ships in the supported set, after one release, or an owner decision), the
  flip owner, and the end state. State that field 12 stays reserved after
  removal.
- No `PROTOCOL_VERSION` bump in either stage.

#### 2.7 Test corpus

Define the corpus the later implementation must satisfy:

- a golden table of input dialect → strict ANSI/non-ODBC output for
  T-SQL/ODBC, PostgreSQL/ODBC, and ANSI/ODBC inputs, including the current §3
  mappings and the strict ANSI target (removing ODBC sequence escapes);
- idempotence; negative cases (unterminated literals/identifiers/comments,
  unrecognized constructs, `?` inside brackets, non-plain `TOP`,
  schema-qualified/`OVER`-windowed `COUNT_BIG`, empty argument list, words
  inside literals/comments/identifiers); pass-through cases; wide/ANSI encoding
  (`CP_ACP` strict decode, lone surrogates, `SQLNativeSqlW`); depth cap;
  bracket context (G1-9);
- the captured Power BI Import and DirectQuery corpus replayed through the
  normalizer;
- dual-path tests (raw and normalized), a handshake-negative test, and
  capability-bit tests;
- injected parser/translator seam tests (a fake parser/translator proves
  injection and pass-through);
- mock and three-sample catalog tests keyed on the normalized text; exact-text
  consumers rekeyed.

State that the corpus is a contract for the follow-up implementation, not
implemented in this ADR task.

#### 2.8 Effect on the mock and the three samples

- **Mock:** `test-harness/src/bin/mock_sidecar/mod.rs` (`normalize_units` tests
  at `:5774`, `:7402`, `:7435`, `:7454`, `:7487`; `REPLAY_CASES` and
  `GOLDEN_CASES`). State whether the mock advertises the capability bit and how
  the dual-path harness and handshake-negative test work.
- **Rust sample:** `samples/rust-sample/src/backend/csv_backend.rs:131`,
  `:914-925`; `samples/rust-sample/src/model/query_normalizer.rs:3-6`
  (comparison fold only).
- **C# sample:** `samples/csharp-sample/src/Backend/CsvBackend.cs:96`;
  `samples/csharp-sample/src/Model/QueryNormalizer.cs:4`.
- **Java sample:**
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/QueryNormalizer.java:8-12`;
  `H2Backend.java:618-639`; `EscapeCatalog.java`; `WireBackend.java`;
  `QueryCatalog.java`; H2 executes host-normalized ANSI text.
- `docs/developer/sidecar-guide.md:483-605` §5b must be updated to the new contract.
- State whether the samples advertise the capability bit and how their catalogs
  change.

#### 2.9 ADR 0017 §7 amendment or supersession

The ADR must declare in its header either `Supersedes: ADR 0017` or
`Amends: ADR 0017 §7` (exactly one), and the body must explain the effect on
ADR 0017 §1, §2, §3, §4, §5, §6, and §7. If `Amends`, it must name §7 and state
which stages are replaced; if `Supersedes`, it must state which ADR 0017
decisions carry forward (for example §2 conservative rules, §3 mapping table,
§4 `SQLNativeSql`, §5 protocol contract, §6 test corpus) and which are
replaced. The header field and the body must agree.

#### 2.10 Consequences, alternatives, follow-ups

- Consequences: host seam cost, sidecar compatibility, mock/sample migration,
  sidecar guide, deferred implementation task.
- Alternatives considered: at least the status quo (unconditional T-SQL),
  sidecar-owned T-SQL, a full AST parser, per-driver-key opt-in, and no
  capability bit (unconditional strict ANSI).
- Follow-ups: implementation task(s), ADR 0017 amendment/supersession,
  sidecar-guide update, deferred item.

### 3. Grill process

Follow `.claude/skills/adr-grill/SKILL.md` and `.claude/rules/adr-process.md`.

1. Draft the ADR with the `Grill: required` header line.
2. Spawn three `adr-griller` agents in parallel, one per lens: `reference`,
   `code-impact`, and `adversarial`, round `first`. They are read-only; no
   reviewer sees another's challenges before the first pass returns.
3. Answer every challenge: accept (with the amendment), reject (with
   evidence), or mark partial. Do not silently drop a high or medium challenge.
4. Run **one counter-round**: send the replies back to the same three agents;
   each concedes or defends with new evidence. No second counter-round; a
   challenge still disputed is recorded as `open` with the exact owner
   question.
5. Resolve and amend the ADR. Record each challenge as `resolved`, `partial`,
   or `open`; an `open` row states the owner question and ends with `?`.
6. Write `docs/adr/grill-notes/0022-<slug>-grill-notes.md` following
   `docs/adr/grill-notes/0015-0017-grill-notes.md`:
   - `# ADR 0022 grill notes`;
   - the review-record note, Date/Scope;
   - `## Method` naming all three lenses (`reference`, `code-impact`,
     `adversarial`);
   - `## Outcome`;
   - `## Challenges` table `| ID | Lens | Challenge | Resolution | Amendment |`
     with rows `| G<n> | ... |`.
7. Run `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` and require it
   green.
8. Status remains `Proposed`; the owner is the only one who moves it to
   `Accepted`; open challenges are reported to the owner with the exact
   question.

### 4. Deferred update

- `docs/archive/deferred/open.md`: add or update the S2 item as ADR-pending, in the
  compact four-line format from `docs/archive/deferred.md`:
  - heading `### DEF-<YYYY-MM-DD>-<slug> — <title> — open`;
  - `- Function: cross-cutting`;
  - `- Needed: ...` stating S2 is ADR-pending (ADR 0022 decides the seam and
    capability; implementation follows the ADR);
  - `- Detail: docs/archive/deferred/archive/2026-12.md#<anchor>`.
- `docs/archive/deferred/archive/2026-12.md`: add the full entry with the same ID and
  anchor, `Found by`, `Observed`, `Expected`, and `Needed`; newest first by
  item date.
- `docs/archive/deferred.md`: update the index counts if the item count changes
  (currently 350 items / 87 open; adding one item makes 351 / 88; if updating
  an existing item, keep the counts). The index table and open count must match
  the files.
- The ID is stable and never reused; the archive anchor is the lowercase ID.

### 5. Docs-only gate

- `.\scripts\gate.ps1 -Base origin/main` must pass. It detects a docs-only
  change and skips `cargo fmt`, `cargo clippy`, and `test.ps1`, but still runs
  the audit ledger, `check-adr-grill.ps1`, `check-agent-docs.ps1`,
  `check-docs-export-surface.ps1`, `check-secrets.ps1`, and
  `check-rs-line-budget.ps1`.
- `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` must pass.
- No Rust build or test is required for this docs-only task.

## Acceptance

- [ ] `docs/adr/0022-<slug>.md` exists with the header fields in §1, Status
      `Proposed`, the `Grill: required` line, and the `Amends`/`Supersedes`
      field.
- [ ] The ADR covers §2.1-§2.10: current anchors, owner direction, `Rewrite`
      trait + `Normalizer` seam and injected parser/translator, capability bit
      field 17 with field 12 reserved, default, dual-path migration and removal
      criterion, test corpus, mock and three samples, ADR 0017 §7
      amendment/supersession, consequences/alternatives/follow-ups.
- [ ] `docs/adr/grill-notes/0022-<slug>-grill-notes.md` exists, follows the
      `0015-0017-grill-notes.md` format, names all three lenses, and every
      challenge row has a `resolved`, `partial`, or `open` resolution.
- [ ] `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` is green.
- [ ] `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` record S2
      as ADR-pending with a stable ID and matching anchor; `docs/archive/deferred.md`
      counts match.
- [ ] `.\scripts\gate.ps1 -Base origin/main` is green (docs-only skip).
- [ ] No file outside the allowed edits in §Scope is changed.

## Conflicts / pending

- **G8-8 anchors are stale.** The finding cites `map_escape` 318,
  `CONVERT_TYPES` 31, `top_rewrite` 92, `rewrite_count_big` 231,
  `normalize_core` 177, and callers `ffi/statement.rs:663,726,884,960` and
  `ffi/connection.rs:1274,1376`; the current tree has the anchors in §2.1. The
  ADR must use the current anchors and re-check them before writing.
- **Owner direction changes ADR 0017's unconditional normalization.** The ADR
  must reconcile the strict ANSI/non-ODBC target and the injected
  parser/translator with ADR 0017 §2/§3 and the sidecar guide; the grill must
  challenge the default and the removal criterion.
- **No ODBC reference or capture conflict applies.** This is a design-only ADR
  contract; no SQL Server capture, baseline, or `PENDING_REPLAY` entry changes.
- **Implementation is a follow-up task.** The ADR is design only; the seam,
  capability bit, mock/sample changes, and corpus land after the ADR is
  accepted.
- **Tester scope.** The tester writes only this spec; the coder/architect
  writes `docs/adr/` and `docs/archive/deferred/`.
