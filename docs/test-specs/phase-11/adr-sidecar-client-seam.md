# Phase 11 — ADR: sidecar client seam and explicit handle parents (`11-adr-sidecar-client-seam`)

Plan task: `11-adr-sidecar-client-seam` (Phase 11, lane 1, branch
`feat/adr-sidecar-client-seam`). Findings: Grok 08 G8-12 (S6), deferred item B6,
`docs/audits/architecture/agreed-findings.md:910-917`; S6 row `:716`.

This is a **docs-only ADR task**. There is no ODBC entrypoint, no ODBC reference
page, no SQL Server capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
change, no baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md`
deviation entry. The tester writes only this spec; the coder/architect writes
the ADR, the grill notes, and the deferred entries. The ADR is design only; no
implementation lands in this task.

## Authority

- Task record `11-adr-sidecar-client-seam` (goal, notes, `touches`).
- `docs/audits/architecture/agreed-findings.md` G8-12 (`:910-917`), S6 (`:716`),
  G8-30 (`:1125-1133`), and the queue mapping (`:1224`).
- `docs/adr/0002-ipc-concurrency-cancellation.md`,
  `0003-odbc-object-model.md` (decision 1), `0007-grpc-transport.md`,
  `0008-grpc-auth.md`, `0010-scroll-fetch.md`, `0012-attribute-passthrough.md`,
  `0015-sample-implementations-and-conformance-tiers.md`,
  `0018-connection-factory-seam.md`, `0019-schema-enumeration.md`,
  `0021-sidecar-launch.md`, `0022-sql-normalization-seam.md` (format model),
  and `0023-server-sdk-router.md` (format model).
- `sdk/src/sidecar.rs` (`:65`, `:137`, `:148`, `:154`, `:189-306`, `:316`,
  `:586`, `:657`, `:739`, `:797`, `:914`, `:950`, `:960`, `:967`, `:1086`,
  `:1178`, `:1184`).
- `sdk/src/odbc/handles/env.rs` (`:39`, `:42`, `:44`, `:47`, `:51`, `:53`,
  `:55`, `:143`, `:200`, `:226`, `:241`, `:246`, `:270-332`, `:370`, `:381`,
  `:387`, `:444`, `:493`, `:510`, `:527`, `:575`, `:602`, `:639`, `:675`,
  `:732`), `channel.rs` (`:26`, `:36`, `:50`, `:61`, `:94-97`, `:139`, `:162`,
  `:179`, `:242`, `:310`, `:334`, `:387`, `:461`, `:472`), `registry.rs`
  (`:65`, `:67`, `:68`, `:98`, `:102`, `:109`, `:116`, `:128`, `:139`, `:157`,
  `:161`, `:171`, `:191`, `:203`, `:228`, `:246`), `connection.rs` (`:17`,
  `:18`, `:22`, `:24`, `:26`, `:27`, `:62`, `:81`, `:87`, `:98`, `:123`,
  `:128`, `:153`, `:158`), `statement.rs` (`:593`, `:594`, `:631`, `:663`,
  `:691`, `:757`, `:798`, `:813`, `:894`, `:1026-1028`, `:1192`, `:1203`,
  `:1253`), `ids.rs` (`:12`, `:39`, `:66`, `:93`, `:120`, `:148`, `:189`),
  `mod.rs` (`:17-32`, `:43`).
- `sdk/src/odbc/connect.rs` (`:50`, `:74`, `:86`, `:146`, `:158`, `:243`,
  `:258`, `:264`, `:563`, `:564`, `:580`, `:592`, `:593`, `:601`, `:602`,
  `:608`, `:665`, `:737`, `:748`, `:768`), `info.rs` (`:104`, `:117`, `:151`,
  `:153`, `:155`, `:157`, `:670`, `:679`, `:713`, `:721`, `:1042`, `:1063`,
  `:1067`), `enumerate.rs` (`:65`, `:76`, `:98`, `:113`, `:206`, `:214`),
  `setup_glue.rs` (`:313`, `:331`, `:334`, `:422`, `:432`, `:433`).
- `sdk/src/odbc/ffi/`: `allocation.rs` (`:56`, `:150`), `connection.rs` (`:32`,
  `:458`, `:703`), `env.rs` (`:34`, `:178`), `statement.rs` (`:58`, `:63`,
  `:171`, `:682`, `:3508`, `:4110`, `:9117-9118`), `cancel.rs` (`:58`),
  `common.rs` (`:43`), `diagnostics.rs` (`:49`, `:98`), `test_trust.rs`.
- `sdk/src/launcher.rs` (`:37`, `:403`, `:448`, `:474`, `:769`, `:794`, `:805`,
  `:822`, `:838`), `sdk/src/transport.rs` (`:354`, `:386`, `:403`, `:422`),
  `sdk/src/ipc/mod.rs` (`:67`, `:73`, `:80`, `:87`, `:95`, `:104`),
  `sdk/src/ipc/grpc.rs` (`:149`, `:158`, `:167`, `:387`, `:770`),
  `sdk/Cargo.toml` (`:16-23`), `sdk/src/lib.rs` (`:17`).
- `test-harness/Cargo.toml` (`flex-odbc` with `test-trust-roots`),
  `test-harness/src/bin/mock_sidecar/mod.rs` (`MOCK_SIDECAR_*`).
- `sdk/src/oauth/browser.rs:277`, `oauth/device.rs:606`, `:608`,
  `oauth/discovery.rs:474`, `oauth/http.rs:975`, `odbc/auth/seams.rs:46`
  (`SCRIPTED_*` statics, S7 context).
- `.claude/skills/adr-grill/SKILL.md`, `.claude/rules/adr-process.md`,
  `scripts/check-adr-grill.ps1`, `scripts/gate.ps1`.
- `docs/archive/deferred.md`, `docs/archive/deferred/open.md`,
  `docs/archive/deferred/archive/2026-12.md`.
- `docs/adr/grill-notes/0015-0017-grill-notes.md`,
  `docs/adr/grill-notes/0022-sql-normalization-seam-grill-notes.md`, and
  `docs/adr/grill-notes/0023-server-sdk-router-grill-notes.md` (grill-notes format).

## Scope

Allowed edits for the ADR task:

- `docs/adr/0024-<slug>.md` (new ADR);
- `docs/adr/grill-notes/0024-<slug>-grill-notes.md` (new grill notes);
- `docs/archive/deferred/open.md` (S6 ADR-pending item);
- `docs/archive/deferred/archive/2026-12.md` (full archive entry);
- `docs/archive/deferred.md` (index counts only, if the item count changes).

Do not edit `docs/adr/` (other than the two new files), `docs/archive/deferred/`
(other than the three files above), `sdk/`, `proto/`, `samples/`, `scripts/`,
`test-data/`, `tools/`, `.claude/`, or `.github/`. Do not commit; the architect
commits the fixture. The tester does not edit `docs/adr/` or `docs/archive/deferred/`.

## Contract

### 1. ADR file and header

- Path: `docs/adr/0024-<slug>.md`. The next free ADR number is **0024** (0023
  is the highest existing ADR). Never reuse or renumber an ADR.
- `<slug>` is lowercase kebab-case; the same `<slug>` is used in the ADR and
  the grill-notes file names.
- The header follows `.claude/rules/adr-process.md` and opens with
  `# 0024 — <title>` and a bullet list containing:
  - `- **Status:** Proposed` (the owner is the only one who moves it to
    `Accepted`);
  - `- **Date:** <YYYY-MM-DD>`;
  - `- **Deciders:** project owner (direction), task architect (design)`;
  - `- **Related:** ...` (ADR 0002, ADR 0003, ADR 0007, ADR 0008, ADR 0010,
    ADR 0012, ADR 0015, ADR 0018, ADR 0019, ADR 0021, ADR 0023, G8-12/S6,
    G8-30, `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/`, `sdk/src/odbc/ffi/`,
    `test-harness`, `docs/archive/deferred/open.md`);
  - `- **Amends:** ...` or `- **Supersedes:** ...` (exactly one; see §2.4) —
    the ADR must state whether it amends an accepted ADR or is standalone; if
    it amends, name the ADR and section (for example ADR 0003 decision 1); if
    standalone, say so explicitly (`none (standalone)`);
  - `- **Wire impact:** ...` (must state that the wire protocol is unchanged:
    no proto field, no capability bit, no `PROTOCOL_VERSION` bump);
  - `- **Grill:** required — [notes](0024-<slug>-grill-notes.md)` (exact form;
    the link target must match the notes file name).

### 2. Required ADR content

The ADR must have `## Context`, `## Decision` (numbered decisions),
`## Consequences`, `## Alternatives considered`, and `## Follow-ups`. The
Decision must cover every item below; each is a required decision, not optional
prose.

#### 2.1 Current state and verified anchors

Describe the current state with **current** `file:line` anchors and verified
counts:

- **Concrete `Sidecar` dependency:**
  - `sdk/src/sidecar.rs:65` `pub struct Sidecar` holds `session: Arc<Session>`
    (`:68`), `transport: TransportRuntime` (`:70`), the capability
    `AtomicBool`s (`:72-99`: `supports_auth_material`, `supports_auth_config`,
    `supports_integrated_auth`, `supports_certificate_auth`,
    `supports_auth_refresh`, `supports_static_cursor`, `supports_bookmarks`,
    `supports_output_parameters`, `supports_set_pos`, `supports_enumeration`,
    `supports_wide_decimal`), `unimplemented_functions: Mutex<Vec<String>>`
    (`:101`), and `deferred: Mutex<VecDeque<Request>>` (`:104`).
  - `Sidecar::connect_grpc` (`:137`) builds the `Session` and calls
    `TransportRuntime::connect`; `#[cfg(test)] connect_grpc_plaintext` (`:148`);
    `from_parts` (`:154`); capability getters/setters (`:189-306`); `request`
    (`:316`), `cancel` (`:586`), `shutdown` (`:657`),
    `env_handshake_deadline` (`:739`), `run_handshake` (`:797`).
  - `TransportRuntime` (`:914`) holds `abort: Box<dyn SessionAbort>`, `writer`,
    `reader`, and `writer_thread`; `TransportRuntime::connect` (`:950`)
    hard-codes `crate::ipc::grpc::GrpcTransport::connect(plan)?` at `:954`;
    `connect_plaintext` (`:960`); `start(transport: Box<dyn SessionTransport>,
    session)` (`:967`) already accepts the `SessionTransport` trait;
    `from_parts` (`:1086`).
  - `sdk/src/odbc/handles/env.rs:732` `connect_plan` hard-codes
    `launcher::acquire(plan)` (`:734`) and `Sidecar::connect_grpc(plan)`
    (`:736`); it is called from `establish_sidecar` (`:143`, call `:169`) and
    `reopen` (`:387`, call `:396`).
  - `Environment` (`:39`) owns `channel: Arc<Channel>` (`:44`),
    `connections: Mutex<HashSet<usize>>` (`:42`), `config_failure` (`:47`),
    `info_overrides` (`:51`), `next_request_id` (`:53`), and
    `launcher_released` (`:55`); `install_sidecar` (`:226`), `has_sidecar`
    (`:241`), `sidecar_handle` (`:246`), capability getters (`:270-332`),
    `acquire` (`:370`), `ensure_sidecar` (`:381`), `reopen` (`:387`),
    `restore_connections` (`:444`), `request` (`:493`),
    `request_with_connection` (`:510`), `request_with_connection_then`
    (`:527`), `notify` (`:575`), `request_with_refresh` (`:602`), `cancel`
    (`:639`), `dissolve` (`:675`).
  - `Channel` (`sdk/src/odbc/handles/channel.rs:94`) holds
    `data: Mutex<ChannelData>` (`:95`), `changed: Condvar` (`:96`), and
    `thread: Mutex<Option<JoinHandle<()>>>` (`:97`); `ChannelState` (`:61`),
    `Reopen` (`:26`), `Reservation` (`:36`), `Active` (`:50`); `install`
    (`:139`), `reserve_notice` (`:162`), `reserve` (`:179`),
    `begin_reopen_until` (`:242`), `finish_reopen` (`:310`),
    `finish_acquired` (`:334`), `launch_key` (`:387`), `sidecar` (`:461`),
    `stop_and_take` (`:472`).
  - `sdk/src/launcher.rs`: `LaunchKey` (`:37`), `acquire` (`:403`),
    `Establishing` (`:448`), `establishing` (`:474`), `register_channel`
    (`:769`), `connection_opened` (`:794`), `connection_closed` (`:805`),
    `request_completed` (`:822`), `release` (`:838`).
  - `sdk/src/transport.rs`: `GrpcClientPlan` (`:354`), `LaunchPlan` (`:403`),
    `for_launch_dial` (`:386`), `build_grpc_client_plan` (`:422`).
  - `sdk/src/ipc/mod.rs`: `PROTOCOL_VERSION` (`:67`), `SessionTransport`
    (`:73`), `SessionParts` (`:80`), `SessionSender` (`:87`),
    `SessionReceiver` (`:95`), `SessionAbort` (`:104`); `sdk/src/ipc/grpc.rs`:
    `GrpcTransport` (`:149`), `connect` (`:158`), `connect_plaintext` (`:167`),
    `impl SessionTransport for GrpcTransport` (`:387`), `test_support::TestServer`
    (`:770`).
- **Global registry look-ups:**
  - `sdk/src/odbc/handles/registry.rs`: `type Registry` (`:65`),
    `static REGISTRY: OnceLock<RwLock<Registry>>` (`:67`), `static NEXT_HANDLE`
    (`:68`), `get` (`:98`), `get_env` (`:102`), `get_dbc` (`:109`), `get_stmt`
    (`:116`), `get_stmt_and_dbc` (`:128`), `get_desc` (`:139`), `alloc_env`
    (`:157`), `alloc_dbc` (`:161`), `alloc_stmt` (`:171`), `alloc_desc`
    (`:191`), `free_statements` (`:203`), `free_descriptors` (`:228`), `free`
    (`:246`).
  - The finding's three files: `info.rs` **5** production look-ups (`:117`,
    `:153`, `:155`, `:157`, `:679`; test look-ups `:721`, `:1042`, `:1063`,
    `:1067`); `connect.rs` **5** production look-ups (`:86`, `:264`, `:564`,
    `:593`, `:602`; the finding's 7 includes 2 test look-ups `:748`, `:768`);
    `handles/statement.rs` **3** production look-ups (`:1027`, `:1028` in
    `supports_set_pos` `:1026`; `:1253` in `set_cursor_name_by_length`, called
    by `set_cursor_name` `:1192` and `set_cursor_name_wide` `:1203`).
  - Additional production look-ups outside the finding's three files:
    `handles/connection.rs:158` (`release` `:153`), `handles/env.rs:452`
    (`restore_connections` `:444`), `enumerate.rs:98`, `:214`,
    `setup_glue.rs:334`, `:433` (6); and the FFI layer: `ffi/statement.rs`
    122, `ffi/connection.rs` 16, `ffi/env.rs` 2, `ffi/allocation.rs` 6,
    `ffi/cancel.rs` 7, `ffi/common.rs` 0, `ffi/diagnostics.rs` 0 (153
    production; 217 including tests). Total production look-ups across
    `sdk/src/odbc/` are **172** (19 non-FFI + 153 FFI).
  - Handle ownership and parent links: `Environment.connections` (`env.rs:42`),
    `Connection.env: EnvId` (`connection.rs:18`), `Connection.statements`
    (`:24`), `Connection.descriptors` (`:26`), `Statement.connection: DbcId`
    (`statement.rs:594`), `Statement.descriptor_handles: [AtomicUsize; 4]`
    (`:631`); ids in `handles/ids.rs` (`StmtId` `:12`, `DbcId` `:39`, `EnvId`
    `:66`, `DescId` `:93`, `WireConnId` `:120`, `WireStmtId` `:148`,
    `DescriptorParent` `:189`); `handles/mod.rs` exports (`:17-32`),
    `TEARDOWN_TIMEOUT` (`:43`).
  - Test seams: `#[cfg(test)]` in-process `TestServer` (`ipc/grpc.rs:770`),
    `Sidecar::connect_grpc_plaintext` (`sidecar.rs:148`), `RecordingAbort`
    (`sidecar.rs:1178`), `test_sidecar` (`:1184`), `connect.rs` `Recording`
    `SidecarService` fixture (`:665`) and `Fixture::new` (`:737`),
    `test-trust-roots` feature (`sdk/Cargo.toml:23`,
    `sdk/src/odbc/ffi/test_trust.rs`), `test-harness` mock sidecar
    (`test-harness/src/bin/mock_sidecar/mod.rs`, `MOCK_SIDECAR_*`), and
    `test-harness/Cargo.toml` depending on `flex-odbc` with `test-trust-roots`.
  - S7 `test-seams` feature gate (G8-13) is not yet implemented; `SCRIPTED_*`
    statics currently ship in release (`oauth/browser.rs:277`,
    `oauth/device.rs:606`, `:608`, `oauth/discovery.rs:474`,
    `oauth/http.rs:975`, `odbc/auth/seams.rs:46`).
  - S1 `StmtState` and P1/P2 `CatalogCall`/`run_catalog`/handle-context
    extractor do not exist in the current tree (grep finds none); the seam
    lands after them.

The G8-12 anchors are partly stale: the finding cites
`sdk/src/sidecar.rs:838-847` for `TransportRuntime::connect`, but the current
tree has `TransportRuntime` at `:914` and `connect` at `:950-956` (hard-coded
`GrpcTransport::connect(plan)` at `:954`); the finding cites
`handles/env.rs:644` for `connect_plan`, but the current tree has it at
`:732-738`; the finding's `connect.rs` (7) includes 2 test look-ups (production
is 5). The finding's `info.rs` (5) and `handles/statement.rs` (3) are current.
The ADR must use the current anchors and counts and re-check them before
writing.

#### 2.2 Seam design: `SidecarClient` and `SidecarConnector`

Define the seam in the host:

- **`SidecarClient` trait:** the request/control surface the ODBC domain uses
  — the request methods (`request_until`, `request_internal`, `notify`,
  `cancel`, `shutdown`), the capability getters (`supports_auth_refresh`,
  `supports_static_cursor`, `supports_bookmarks`, `supports_output_parameters`,
  `supports_set_pos`, `supports_enumeration`, `supports_wide_decimal`,
  `auth_capabilities`, `unimplemented_functions`), and the handshake surface
  (`env_handshake_deadline`, `run_handshake`). State the exact method
  signatures, the error types (`IpcError`/`SidecarError`), object safety
  (`Arc<dyn SidecarClient>`), and the `Send`/`Sync`/`'static` bounds.
- **`SidecarConnector` trait:** establishes a client from a connection plan —
  for example `connect(&self, plan: &GrpcClientPlan) -> Result<Arc<dyn
  SidecarClient>, SidecarError>` — and is the injection point that replaces
  the hard-coded `connect_plan` (`env.rs:732`) and `TransportRuntime::connect`
  (`sidecar.rs:950`). State how the launcher (`launcher::acquire` `:403`,
  `launcher::establishing` `:474`) and the connect plan (`GrpcClientPlan`
  `transport.rs:354`, `LaunchPlan` `:403`) are injected through it.
- **Concrete implementation:** how the concrete gRPC `Sidecar` implements
  `SidecarClient` (direct impl or delegation), how the production
  `SidecarConnector` wraps `Sidecar::connect_grpc` (`sidecar.rs:137`) and
  `launcher::acquire`, and how `TransportRuntime::start` (`sidecar.rs:967`)
  already taking `Box<dyn SessionTransport>` relates to the upper seam (state
  whether `SessionTransport` stays the lower transport seam and
  `SidecarClient` is the domain-facing seam).
- **Injection into `Environment`:** how the connector is supplied to
  `Environment` (constructor/install path, `establish_sidecar` `:143`,
  `reopen` `:387`, `install_sidecar` `:226`), and whether the production
  connector is a zero-sized default or a field.
- **Explicit parent handles:** `Connection` holds an explicit parent reference
  to its `Environment` (for example `Arc<Environment>` or a parent context)
  instead of `env: EnvId` plus `registry::get_env` (`connection.rs:158`);
  `Statement` holds an explicit parent reference to its `Connection` instead
  of `connection: DbcId` plus `get_dbc` (`statement.rs:1027`); descriptors
  hold their parent (`DescriptorParent` `ids.rs:189`). State how the registry
  is narrowed or removed: the token-to-object map remains for FFI handle
  validation (monotonic non-reused tokens, `NEXT_HANDLE` `registry.rs:68`,
  stale/mismatched `SQL_INVALID_HANDLE`), while domain code receives resolved
  objects/contexts rather than looking them up; or the registry is split into
  a handle table and explicit parent links.
- **Preserved invariants:** stale/mismatched handle `SQL_INVALID_HANDLE`;
  parent-child tracking (`Environment.connections`, `Connection.statements`,
  `Connection.descriptors`); freeing a parent with live children `HY010`;
  `SQLDisconnect` invalidating statements and explicit descriptors (D1); no
  registry lock held while taking an object lock or doing I/O; `Environment`
  owns the sidecar channel/session invariant (one channel per environment,
  `ChannelState` `channel.rs:61`, `Reopen` `:26`, `Reservation` `:36`,
  `Active` `:50`).
- **FFI look-up reduction:** how the FFI layer's 153 production look-ups are
  reduced through the handle-context extractor from P1/P2 and
  `guard_with_handle` (`ffi/common.rs:43`), and how `get_stmt_and_dbc`
  (`registry.rs:128`) is replaced or kept.
- **Dependency on S1/P1/P2:** S1 `StmtState` enum design debt (not yet in
  tree) — the seam must not entangle statement state; P1/P2
  `11-catalog-call-template` (`CatalogCall` + `run_catalog` and the
  handle-context extractor, not yet in tree) — the seam lands after them and
  the extractor is the natural place to resolve explicit parents.
- **Migration path:** staged, dual-path (trait plus concrete `Sidecar` behind
  the trait; explicit parents alongside registry look-ups), with a removal
  criterion for the concrete dependency (`TransportRuntime::connect` hard-code
  and `connect_plan` hard-code) and for registry look-ups in domain code (zero
  production look-ups outside the FFI handle table/extractor), and a
  release/consumer criterion.

#### 2.3 Test seam

- How unit tests inject a fake `SidecarClient`/`SidecarConnector` without the
  global registry or a live gRPC sidecar (in-memory fake client, scripted
  replies, fake connector returning a fake client; `Environment` constructed
  with the fake connector; no `TestServer`/`connect_grpc_plaintext` needed for
  domain tests).
- The mock sidecar (`test-harness/src/bin/mock_sidecar/mod.rs`) and the
  conformance tiers stay green; no wire change.
- Relationship to the S7 `test-seams` feature gate (G8-13): the seam is the
  dependency-injection point that lets S7 gate the `SCRIPTED_*` statics; state
  whether the seam itself is behind a feature (it should not be — production
  uses the same trait) and how it composes with S7.
- No wire change: no proto field, no capability bit, no `PROTOCOL_VERSION`
  bump.

#### 2.4 ADR relationship (Amends/Supersedes/standalone)

The ADR must declare in its header either `Amends` (naming the ADR and
section) or `Supersedes`, or state explicitly that it is standalone. The body
must explain the effect on any amended ADR. Likely candidates: ADR 0003
decision 1 (handle objects stay the identity/lifetime layer; the registry owns
identity, children hold parent tokens, the parent tracks children) — the seam
keeps the identity layer but adds explicit parent references; ADR 0007 (gRPC
transport) — unchanged; ADR 0018 (sample-owned connection factory seam) — not
the host; ADR 0021 (sidecar launch) — launch injection; ADR 0023 (server SDK
router) — server side, not the host. The header field and the body must agree.

#### 2.5 Consequences, alternatives, follow-ups

- Consequences: host internal refactor, no wire change, improved testability,
  staged migration, deferred implementation tasks, docs updates.
- Alternatives considered: at least the status quo (concrete `Sidecar` plus
  global registry), trait objects vs generics, registry vs explicit parents,
  single client trait vs split client/connector, moving the seam into the
  server SDK, and a `SessionTransport`-only seam.
- Follow-ups: implementation task(s) after S1/P1/P2, docs updates, deferred
  item, owner approval.

#### 2.6 Wire impact

- None: no proto field, no capability bit, no `PROTOCOL_VERSION` bump. The
  `Request`/`Response` envelope, the gRPC transport, and the sidecar protocol
  are unchanged.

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
6. Write `docs/adr/grill-notes/0024-<slug>-grill-notes.md` following
   `docs/adr/grill-notes/0015-0017-grill-notes.md`:
   - `# ADR 0024 grill notes`;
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

- `docs/archive/deferred/open.md`: add or update the S6 item as ADR-pending, in the
  compact four-line format from `docs/archive/deferred.md`:
  - heading `### DEF-<YYYY-MM-DD>-<slug> — <title> — open` (suggested ID
    `DEF-2026-12-18-sidecar-client-seam-adr`, matching the S2/S5 pattern
    `DEF-2026-12-18-sql-normalization-seam-adr` and
    `DEF-2026-12-18-server-sdk-router-adr`);
  - `- Function: cross-cutting`;
  - `- Needed: ...` stating S6 is ADR-pending (ADR 0024 decides the
    `SidecarClient`/`SidecarConnector` seam, explicit parent handles, the
    registry narrowing, and the migration path; implementation follows the
    ADR);
  - `- Detail: docs/archive/deferred/archive/2026-12.md#<anchor>` (the anchor is the
    lowercase ID, for example `#def-2026-12-18-sidecar-client-seam-adr`).
- `docs/archive/deferred/archive/2026-12.md`: add the full entry with the same ID and
  anchor, `Found by` (architect, while `11-adr-sidecar-client-seam`; G8-12 /
  S6; deferred item B6), `Observed`, `Expected`, and `Needed`; newest first by
  item date.
- `docs/archive/deferred.md`: update the index counts if the item count changes. The
  verified current counts are **352** archive items (`:42`) and **89** open
  items (`:44`); adding one item makes **353** / **90**. If updating an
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

- [ ] `docs/adr/0024-<slug>.md` exists with the header fields in §1, Status
      `Proposed`, the `Grill: required` line, the `Amends`/`Supersedes` field,
      and the `Wire impact` statement (no proto field, no `PROTOCOL_VERSION`
      bump, no capability bit).
- [ ] The ADR covers §2.1-§2.6: current anchors and counts, the
      `SidecarClient`/`SidecarConnector` seam, explicit parent handles and
      registry narrowing, the S1/P1/P2 dependency and migration path, the test
      seam and S7 relationship, the ADR relationship, consequences,
      alternatives, and follow-ups.
- [ ] `docs/adr/grill-notes/0024-<slug>-grill-notes.md` exists, follows the
      `0015-0017-grill-notes.md` format, names all three lenses, and every
      challenge row has a `resolved`, `partial`, or `open` resolution.
- [ ] `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` is green.
- [ ] `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` record S6
      as ADR-pending with a stable ID and matching anchor; `docs/archive/deferred.md`
      counts match (353 archive / 90 open if a new item is added).
- [ ] `.\scripts\gate.ps1 -Base origin/main` is green (docs-only skip).
- [ ] No file outside the allowed edits in §Scope is changed.

## Conflicts / pending

- **G8-12 anchors are partly stale.** The finding cites
  `sdk/src/sidecar.rs:838-847` for `TransportRuntime::connect`; the current
  tree has `TransportRuntime` at `:914` and `connect` at `:950-956`
  (hard-coded `GrpcTransport::connect(plan)` at `:954`). The finding cites
  `handles/env.rs:644` for `connect_plan`; the current tree has it at
  `:732-738`. The finding's `connect.rs` (7) includes 2 test look-ups
  (`:748`, `:768`); production is 5 (`:86`, `:264`, `:564`, `:593`, `:602`).
  The finding's `info.rs` (5) and `handles/statement.rs` (3) are current. The
  finding omits the other production look-ups (`handles/connection.rs:158`,
  `handles/env.rs:452`, `enumerate.rs:98`, `:214`, `setup_glue.rs:334`,
  `:433`, and the 153 FFI look-ups). The ADR must use the current anchors and
  counts and re-check them before writing.
- **Design-only follow-up.** The ADR is design only; the `SidecarClient`/
  `SidecarConnector` traits, explicit parent handles, registry narrowing,
  fake-client test seam, and migration land in follow-up implementation tasks
  after S1/P1/P2 and the ADR is accepted.
- **No ODBC reference or capture conflict applies.** This is a design-only ADR
  contract; no SQL Server capture, baseline, or `PENDING_REPLAY` entry changes.
  The ODBC reference does not govern the host's internal trait design; the
  wire protocol and SQLSTATEs are unchanged.
- **Tester scope.** The tester writes only this spec; the coder/architect
  writes `docs/adr/` and `docs/archive/deferred/`.
