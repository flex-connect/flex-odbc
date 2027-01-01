# Phase 11 — ADR: typed server SDK router and capability-split backend traits (`11-adr-server-sdk-router`)

Plan task: `11-adr-server-sdk-router` (Phase 11, lane 1, branch
`feat/adr-server-sdk-router`). Findings: Grok 08 G8-11 (S5), deferred item B5,
`docs/audits/architecture/agreed-findings.md:901-908`; S5 row `:715`.

This is a **docs-only ADR task**. There is no ODBC entrypoint, no ODBC reference
page, no SQL Server capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
change, no baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md`
deviation entry. The tester writes only this spec; the coder/architect writes
the ADR, the grill notes, and the deferred entries. The ADR is design only; no
implementation lands in this task.

## Authority

- Task record `11-adr-server-sdk-router` (goal, notes, `touches`).
- `docs/audits/architecture/agreed-findings.md` G8-11 (`:901-908`) and S5 (`:715`).
- `docs/adr/0007-grpc-transport.md` (decision 2 `:205-207`, decision 4a
  `:302-375`, implementation status `:575-609`), `0008-grpc-auth.md`,
  `0012-attribute-passthrough.md`,
  `0015-sample-implementations-and-conformance-tiers.md` (§4 `:127-147`, §6
  `:182-190`), `0018-connection-factory-seam.md`, `0021-sidecar-launch.md`
  (decision 7), and `0022-sql-normalization-seam.md` (format model).
- `docs/developer/sidecar-guide.md` §12 (`:1198-1287`).
- `docs/developer/grpc-deployment.md` §Server side (`:449-490`).
- `crates/flex-odbc-server/src/lib.rs` (`:32`, `:43-54`), `session.rs` (`:13`,
  `:29`, `:45`, `:65`, `:504`), `service.rs` (`:61`, `:85`, `:90`, `:99-108`,
  `:198-200`, `:274-286`, `:291-354`), `authorization.rs` (`:135`, `:148`),
  `config.rs` (`:201`), `server.rs` (`:30`, `:42`, `:177`), `Cargo.toml`
  (`:2-8`).
- `crates/flex-odbc-proto/build.rs` (`:4-43`, `:101`, `:129`, `:137`, `:148`,
  `:160`); `proto/driver.proto` (`:26-75`, `:82-93`, `:112-131`).
- `samples/rust-sample/src/backend/mod.rs` (`:22`), `controller/mod.rs`
  (`:37`, `:72-379`), `grpc.rs` (`:239`, `:253`, `:268`, `:292`).
- `samples/csharp-sample/src/Backend/ISidecarBackend.cs` (`:8`),
  `Controller/RequestRouter.cs` (`:9`, `:15`, `:30-381`).
- `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/SidecarBackend.java`
  (`:19`), `controller/RequestRouter.java` (`:24`, `:28`, `:45-420`),
  `controller/SessionBackend.java`.
- `.claude/skills/adr-grill/SKILL.md`, `.claude/rules/adr-process.md`,
  `scripts/check-adr-grill.ps1`.
- `docs/archive/deferred.md`, `docs/archive/deferred/open.md`,
  `docs/archive/deferred/archive/2026-12.md`.
- `docs/adr/grill-notes/0015-0017-grill-notes.md` and
  `docs/adr/grill-notes/0022-sql-normalization-seam-grill-notes.md` (grill-notes format).

## Scope

Allowed edits for the ADR task:

- `docs/adr/0023-<slug>.md` (new ADR);
- `docs/adr/grill-notes/0023-<slug>-grill-notes.md` (new grill notes);
- `docs/archive/deferred/open.md` (S5 ADR-pending item);
- `docs/archive/deferred/archive/2026-12.md` (full archive entry);
- `docs/archive/deferred.md` (index counts only, if the item count changes).

Do not edit `docs/adr/` (other than the two new files), `docs/archive/deferred/`
(other than the three files above), `sdk/`, `proto/`, `samples/`, `scripts/`,
`test-data/`, `tools/`, `.claude/`, or `.github/`. Do not commit; the architect
commits the fixture. The tester does not edit `docs/adr/` or `docs/archive/deferred/`.

## Contract

### 1. ADR file and header

- Path: `docs/adr/0023-<slug>.md`. The next free ADR number is **0023** (0022
  is the highest existing ADR). Never reuse or renumber an ADR.
- `<slug>` is lowercase kebab-case; the same `<slug>` is used in the ADR and
  the grill-notes file names.
- The header follows `.claude/rules/adr-process.md` and opens with
  `# 0023 — <title>` and a bullet list containing:
  - `- **Status:** Proposed` (the owner is the only one who moves it to
    `Accepted`);
  - `- **Date:** <YYYY-MM-DD>`;
  - `- **Deciders:** project owner (direction), task architect (design)`;
  - `- **Related:** ...` (ADR 0007, ADR 0008, ADR 0012, ADR 0015, ADR 0018,
    ADR 0021, G8-11/S5, `crates/flex-odbc-server`, the three samples,
    `docs/developer/sidecar-guide.md` §12, `docs/developer/grpc-deployment.md`);
  - `- **Amends:** ...` or `- **Supersedes:** ...` (exactly one; see §2.7) —
    the ADR must state whether it amends an accepted ADR or is standalone; if
    it amends, name the ADR and section (for example ADR 0007 decision 2 or
    ADR 0015 §6); if standalone, say so explicitly (`none (standalone)`);
  - `- **Wire impact:** ...` (must state that the wire protocol is unchanged:
    no proto field, no `PROTOCOL_VERSION` bump, no capability bit);
  - `- **Grill:** required — [notes](0023-<slug>-grill-notes.md)` (exact form;
    the link target must match the notes file name).

### 2. Required ADR content

The ADR must have `## Context`, `## Decision` (numbered decisions),
`## Consequences`, `## Alternatives considered`, and `## Follow-ups`. The
Decision must cover every item below; each is a required decision, not optional
prose.

#### 2.1 Current state and verified anchors

Describe the current state with **current** `file:line` anchors and verified
counts:

- **Kitchen-sink `Backend` trait:** `samples/rust-sample/src/backend/mod.rs:22`
  `trait Backend` has **36 methods** (28 required, 8 with defaults): `set_cancel`
  (`:25`), `alloc_env` (`:28`), `free_env` (`:33`), `set_env_attr` (`:36`),
  `alloc_connect` (`:39`), `connect` (`:44`), `disconnect` (`:52`),
  `free_connect` (`:55`), `refresh_auth` (`:59`), `prepare` (`:69`),
  `describe_param` (`:72`), `exec_direct` (`:81`), `exec_direct_with` (`:103`),
  `execute` (`:116`), `execute_with` (`:127`), `more_results` (`:139`), `fetch`
  (`:147`), `fetch_at` (`:154`), `set_pos` (`:167`), `get_tables` (`:178`),
  `get_columns` (`:188`), `get_primary_keys` (`:198`), `get_statistics`
  (`:208`), `get_special_columns` (`:218`), `get_procedures` (`:228`),
  `get_procedure_columns` (`:238`), `get_table_privileges` (`:248`),
  `get_column_privileges` (`:258`), `get_foreign_keys` (`:268`), `free_stmt`
  (`:277`), `free_cursor` (`:282`), `set_attribute` (`:286`), `get_attribute`
  (`:295`), `set_connection_attribute` (`:304`), `get_connection_attribute`
  (`:312`), `get_info` (`:316`). The defaults are `set_cancel` (no-op),
  `alloc_env` (success), `free_env` (no-op), `refresh_auth` (`HY000`),
  `exec_direct`/`execute`/`fetch` (delegate to the `_with`/`_at` forms), and
  `set_pos` (`HYC00`). The finding's "~30 methods, defaults returning `HYC00`"
  is imprecise: only `set_pos` returns `HYC00`; the rest are required or
  delegate.
- **~40-arm router:** `samples/rust-sample/src/controller/mod.rs:37`
  `RequestRouter::route` has a **34-arm** `request::Body` match (`:72-379`),
  one per `Request.body` variant (`proto/driver.proto:26-75`). Envelope-level
  decisions are in the router: protocol version (`:45-56`), missing body
  (`:58-69`), `free_env` close (`:83-86`), `hello` (`:73-81`), `auth_config`
  (`:91-99`), `enumerate` `HYC00` (`:167-169`), `cancel` (`:373-378`). The
  finding's "~40-arm" is approximate; the current count is 34.
- **Envelope-only server SDK:** `crates/flex-odbc-server/src/session.rs:45`
  `trait SessionHandler` (`:51` `call(&mut self, request: Request, token:
  CancelToken) -> SessionReply`, `:55` `connected_count`, `:60` `close`);
  `:65` `trait SessionFactory` (`:67` `type Session`, `:71` `create`);
  `:13` `SessionReply`; `:29` `CancelToken`; `:504` `DynSessionFactory`.
  `src/lib.rs:43-54` public re-exports; `:32` `#![warn(missing_docs)]`.
  `src/service.rs:61` `dispatch`; `:62-64` protocol version; `:85-87` cancel
  interception; `:90-95` hello once; `:99-108` exempt bodies (`Hello`,
  `FreeStmt`, `Disconnect`, `FreeConnect`, `FreeEnv`); `:110-126`
  authorization; `:198-200` hello capability advertisement
  (`supports_cancel`); `:274-286` `reply_shape`; `:291-354` `error_response`.
  `src/authorization.rs:135` `governed_operation`; `:148` `request_context`.
  `src/config.rs:201` `ServerConfig`; `src/server.rs:30` `BoundServer`, `:42`
  `bind`, `:177` `serve_blocking`.
- **Generated `Operation` enum:** `crates/flex-odbc-proto/build.rs:4-28`
  `GOVERNED` (23 entries), `:31-43` `EXEMPT` (11 entries), `:101`
  `generate_operation_enum`, `:129` `pub enum Operation`, `:137`
  `Operation::of`, `:148` `governed`, `:160` `as_str`. The enum has one variant
  per `Request.body` entry (34).
- **C#/Java mirrors:** `samples/csharp-sample/src/Backend/ISidecarBackend.cs:8`
  `interface ISidecarBackend` (33 methods + 4 properties; no `Enumerate`
  method); `Controller/RequestRouter.cs:9` `RequestRouter`, `:15` `Route`,
  `:30-381` 34 `Request.BodyOneofCase` arms, `:102-105` `Enumerate` `HYC00`.
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/SidecarBackend.java:19`
  `interface SidecarBackend` (36 distinct operation names with overloads,
  including `enumerate` at `:289`); `controller/RequestRouter.java:24`
  `RequestRouter`, `:28` `route`, `:45-420` 34 `case` arms plus `BODY_NOT_SET`,
  `:116-124` `Enumerate`. The Java sample also has the ADR 0018 seam
  (`controller/SessionBackend.java`).
- **Docs:** `docs/developer/sidecar-guide.md` §12 (`:1198-1287`): layering (`:1200-1206`),
  Rust sample (`:1221-1227`), `flex-odbc-server` surface (`:1229-1241`),
  C#/Java (`:1243-1251`), `Backend` surface list (`:1258-1266`), add-a-backend
  steps (`:1268-1282`), SDK guide link (`:1284-1287`). `docs/developer/grpc-deployment.md`
  §Server side (`:449-490`): Rust server SDK (`:451-453`), flags (`:455-462`),
  listener (`:478-483`), idle policy (`:485-489`).

The G8-11 anchors are partly stale: the finding cites
`crates/flex-odbc-server/src/session.rs:42` for `SessionHandler`, but the
current tree has it at `:45`; the finding's
`samples/rust-sample/src/backend/mod.rs:22` and
`samples/rust-sample/src/controller/mod.rs:73-373` are still current. The ADR
must use the current anchors and re-check them before writing.

#### 2.2 Typed Router in `crates/flex-odbc-server`

Define the typed Router in the server SDK:

- the trait(s) and types (names and signatures) for typed request/response
  dispatch, for example a `Router` trait with one method per supported
  operation or a typed `Request`/`Response` enum pair, and how an application
  implements only the operations it supports;
- how the SDK keeps envelope-level decisions: protocol version, missing body,
  `free_env` close, `hello` capability advertisement, cancel interception,
  authorization, the one-data-request slot, deadlines, and the reply shape;
- how the typed Router replaces the ~40-arm `request::Body` match in the Rust
  sample (and the C#/Java mirrors), and how an unsupported operation is
  answered (`HYC00`/`IM001`) without a catch-all in the application;
- how the generated `Operation` enum is used (or extended) for authorization
  and dispatch, and whether the typed Router is generic over the application
  backend or object-safe (`dyn`);
- the SDK/application boundary: the SDK owns the envelope, transport, auth,
  cancel, and dispatch; the application owns connection/statement state and
  ODBC semantics.

#### 2.3 Capability-split traits replacing the kitchen-sink `Backend` trait

Define the capability-split traits:

- the trait names and method signatures (for example environment, connection,
  statement, catalog, attribute, info, enumeration, and optional capabilities
  such as static cursor, bookmarks, set_pos, auth refresh, wide decimal);
- which capabilities are required and which are optional;
- composition/registration: how an application registers its capability
  implementations with the Router/session, and how a missing optional
  capability is represented;
- how an unimplemented capability answers `HYC00`/`IM001` (the ADR 0015 rule:
  `HYC00` for an unimplemented function, never `IM001` for a backend gap);
- how `HelloResponse.unimplemented_functions` and the capability bits
  (`supports_static_cursor`, `supports_bookmarks`, `supports_set_pos`,
  `supports_auth_refresh`, `supports_enumeration`, `supports_wide_decimal`,
  etc.) are derived from the registered capabilities;
- object-safety/dyn-compatibility: whether the traits are object-safe, how
  they are stored (`Box<dyn ...>`/generics), and the `Send`/`Sync`/`'static`
  bounds;
- the relationship to the existing `SessionHandler`/`SessionFactory` surface
  and the C#/Java `ISidecarBackend`/`SidecarBackend` mirrors.

#### 2.4 Public SDK change, versioning and compatibility

- `crates/flex-odbc-server` is a public Rust SDK (`publish = false` today, but
  a public crate surface; `#![warn(missing_docs)]` at `src/lib.rs:32`); state
  the semver/versioning policy and whether the change is additive or breaking.
- The compatibility shim/adapter for the old `SessionHandler`/`SessionFactory`
  surface: how an existing handler keeps working during the transition, and
  the deprecation window.
- Whether the C# and Java server SDKs (in the samples) mirror the change, and
  on what schedule.
- State that the wire protocol is unchanged: no proto field, no
  `PROTOCOL_VERSION` bump, no capability bit; the envelope and `Operation`
  enum are unchanged (or if the enum is extended, it is generated from the
  existing proto and adds no wire field).
- The versioning of the SDK crate and the compatibility promise for
  out-of-tree sidecars.

#### 2.5 Envelope-only server SDK

- The SDK stays envelope-only: no ODBC semantics, no connection/statement
  state, no SQL parsing, no result-set policy.
- The typed Router is a typed dispatch layer over the envelope, not a new
  transport or a stateful framework; it does not change the gRPC transport,
  the `Request`/`Response` envelope, or the session lifecycle.
- Define the SDK/application boundary precisely: what the SDK owns (transport,
  auth, authorization, cancel, session lifecycle, envelope validation, typed
  dispatch) and what the application owns (connection/statement state, ODBC
  semantics, SQL execution, result construction, capability advertisement).

#### 2.6 Migration path

- Staged migration: add the typed Router and capability-split traits alongside
  the old `SessionHandler`/`SessionFactory` surface; migrate the Rust sample
  first; then the C#/Java samples (or state they are not migrated in this
  ADR); state the removal criterion for the old surface (for example after
  the Rust sample and all in-tree consumers migrate and one release passes).
- The compatibility adapter: how the old `SessionHandler` is wrapped by the
  new Router (or vice versa) so existing handlers keep working.
- Test corpus: unit tests in `crates/flex-odbc-server` (typed dispatch,
  envelope-level decisions, capability derivation, `HYC00` for missing
  capabilities, object safety, compatibility adapter), sample tests (Rust,
  C#/Java if migrated), and cross-implementation conformance (the existing
  gRPC conformance tiers stay green; no wire change).
- Docs updates: `docs/developer/sidecar-guide.md` §12 (`:1198-1287`),
  `docs/developer/grpc-deployment.md` §Server side (`:449-490`), and any amended ADR
  (ADR 0007 decision 2 / ADR 0015 §6 if amended).
- State that the implementation is a follow-up task; this ADR is design only.

#### 2.7 ADR relationship (Amends/Supersedes/standalone)

The ADR must declare in its header either `Amends` (naming the ADR and
section) or `Supersedes`, or state explicitly that it is standalone. The body
must explain the effect on any amended ADR. Likely candidates: ADR 0007
decision 2 (`:205-207`, the server SDK receives a decoded `Request` and
returns a decoded `Response`) and ADR 0015 §6 (`:182-190`, the sample's
`SidecarBackend` is the implementer surface and the protocol adapter and
controller stay as they are). The header field and the body must agree.

#### 2.8 Consequences, alternatives, follow-ups

- Consequences: SDK surface change, compatibility shim cost, sample migration,
  docs updates, deferred implementation task, no wire change.
- Alternatives considered: at least the status quo (kitchen-sink `Backend`
  trait and ~40-arm router), one big trait with default methods, enum-based
  dispatch, codegen from proto, per-operation handler map, and moving the
  router into the SDK without typed traits.
- Follow-ups: implementation task(s), sample migration, docs updates,
  deferred item, owner approval.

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
6. Write `docs/adr/grill-notes/0023-<slug>-grill-notes.md` following
   `docs/adr/grill-notes/0015-0017-grill-notes.md`:
   - `# ADR 0023 grill notes`;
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

- `docs/archive/deferred/open.md`: add or update the S5 item as ADR-pending, in the
  compact four-line format from `docs/archive/deferred.md`:
  - heading `### DEF-<YYYY-MM-DD>-<slug> — <title> — open` (suggested ID
    `DEF-2026-12-18-server-sdk-router-adr`, matching the S2 pattern
    `DEF-2026-12-18-sql-normalization-seam-adr`);
  - `- Function: cross-cutting`;
  - `- Needed: ...` stating S5 is ADR-pending (ADR 0023 decides the typed
    Router, capability-split traits, versioning, and migration; implementation
    follows the ADR);
  - `- Detail: docs/archive/deferred/archive/2026-12.md#<anchor>` (the anchor is the
    lowercase ID, for example `#def-2026-12-18-server-sdk-router-adr`).
- `docs/archive/deferred/archive/2026-12.md`: add the full entry with the same ID and
  anchor, `Found by` (architect, while `11-adr-server-sdk-router`; G8-11 / S5;
  deferred item B5), `Observed`, `Expected`, and `Needed`; newest first by
  item date.
- `docs/archive/deferred.md`: update the index counts if the item count changes. The
  verified current counts are **351** archive items (`:42`) and **88** open
  items (`:44`); adding one item makes **352** / **89**. If updating an
  existing item, keep the counts. The index table and open count must match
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

- [ ] `docs/adr/0023-<slug>.md` exists with the header fields in §1, Status
      `Proposed`, the `Grill: required` line, the `Amends`/`Supersedes` field,
      and the `Wire impact` statement (no proto field, no `PROTOCOL_VERSION`
      bump, no capability bit).
- [ ] The ADR covers §2.1-§2.8: current anchors and counts, typed Router,
      capability-split traits, public SDK versioning/compatibility, envelope-
      only boundary, migration path, ADR relationship, consequences,
      alternatives, and follow-ups.
- [ ] `docs/adr/grill-notes/0023-<slug>-grill-notes.md` exists, follows the
      `0015-0017-grill-notes.md` format, names all three lenses, and every
      challenge row has a `resolved`, `partial`, or `open` resolution.
- [ ] `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` is green.
- [ ] `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` record S5
      as ADR-pending with a stable ID and matching anchor; `docs/archive/deferred.md`
      counts match (352 archive / 89 open if a new item is added).
- [ ] `.\scripts\gate.ps1 -Base origin/main` is green (docs-only skip).
- [ ] No file outside the allowed edits in §Scope is changed.

## Conflicts / pending

- **G8-11 anchors are partly stale.** The finding cites
  `crates/flex-odbc-server/src/session.rs:42` for `SessionHandler`; the current
  tree has it at `:45`. The finding's
  `samples/rust-sample/src/backend/mod.rs:22` and
  `samples/rust-sample/src/controller/mod.rs:73-373` are still current. The
  finding's "~30 methods, defaults returning `HYC00`" and "~40-arm" are
  approximate: the current trait has 36 methods (28 required, 8 defaults; only
  `set_pos` returns `HYC00`) and the router has 34 arms (one per `Request.body`
  variant). The ADR must use the current anchors and counts and re-check them
  before writing.
- **Design-only follow-up.** The ADR is design only; the typed Router,
  capability-split traits, compatibility shim, sample migration, tests, and
  docs land in follow-up implementation tasks after the ADR is accepted.
- **No ODBC reference or capture conflict applies.** This is a design-only ADR
  contract; no SQL Server capture, baseline, or `PENDING_REPLAY` entry changes.
  The ODBC reference does not govern the server SDK's internal trait design;
  the wire protocol and SQLSTATEs are unchanged.
- **Tester scope.** The tester writes only this spec; the coder/architect
  writes `docs/adr/` and `docs/archive/deferred/`.
