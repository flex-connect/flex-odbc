# Deferred work

Items discovered while implementing a phase that are intentionally not fixed in
that phase. The driver agent records them here; they become GitHub issues in a
batch the user approves (roadmap D4).

## How to record an item

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates this file and is the only one who files GitHub issues, in a batch the
user approves. Use this format — a single `###` heading per item, newest first:

```markdown
### <YYYY-MM-DD> — <short title> — <open|resolved>
- Found by: <role>, while <phase / scenario / function>
- Observed: <capture or host behavior, with file/scenario references>
- Expected: <ODBC reference section, or the decision that governs it>
- Needed: <what must be decided or done, and by when / by whom>
```

Spec-vs-capture conflicts are recorded the same way. The ODBC reference decides
behavior and SQLSTATEs; a capture is the oracle only where the reference is
silent or explicitly driver-defined. A contradicting capture stays in the
baseline as a documented deviation and may be an explicit `PENDING_REPLAY`
entry, never the host expectation. Record the deviation and proceed; escalate
only when the reference is genuinely ambiguous. Never change a capture or
driver behavior to resolve an item silently.

## Secrets and auth hardening (Phase 10)

### 2026-12-18 — OAuth token/device response buffers and Basic client-secret copies are not zeroized — open
- Found by: reviewer, while reviewing phase-10 secrets/auth hardening (Part 4).
- Observed: `sdk/src/oauth/token.rs:190` (also `device.rs:409`, `http.rs:30`)
  hold token/device response bodies in plain `Vec<u8>` and parsed
  `serde_json::Value` strings; `sdk/src/oauth/http.rs:1058` (also
  `sdk/src/platform/winhttp.rs:172-179`) clone the Basic client-secret
  `Authorization` header into plain `String`/UTF-16 buffers; and
  `sdk/src/oauth/mod.rs:31` `ConsentGrant.code` is a plain `String` that lives
  across the exchange until the closure returns.
- Expected: security-review checklist point 2 (key material buffers) and
  spec Part 4 item 6 ("no copy outlives the exchange").
- Needed: wrap response bodies in `Zeroizing`, parse without retaining secret
  `Value` strings, make `ConsentGrant.code` a `Secret<String>`, and zeroize
  header strings; scope as a follow-up task.

## Documentation and specifications

### 2026-12-16 — `.claude/rules/odbc-behavior.md` diagnostics bullet omits the phase-10 fields — open
- Found by: reviewer, while reviewing phase-10 wire evolution.
- Observed: the diagnostics bullet lists only `NUMBER`, `RETURNCODE`, `SQLSTATE`,
  `NATIVE`, and `MESSAGE_TEXT`; the host also answers `SQL_DIAG_CLASS_ORIGIN`,
  `SQL_DIAG_COLUMN_NUMBER`, `SQL_DIAG_ROW_NUMBER`, and their `-1` sentinels
  (`SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER`).
- Expected: `docs/sidecar-guide.md` section 8 and
  `docs/test-specs/phase-10/wire-evolution.md` Part 3 define the added fields;
  the path-scoped rule is the normative summary and must agree.
- Needed: an operator with write access to `.claude/` applies the update; the
  lane cannot write `.claude/` (sensitive-path guard).

### 2026-12-16 — Phase-10 Part 6 (diagnostic completeness and SQLSTATE validity) is not in the frozen fixture — open
- Found by: coder, while implementing phase-10 wire evolution.
- Observed: the task goal's Part 6 (D2 sanitize, D3 every `SQLGetDiagField`
  field, D4 ranking/eviction, D5 `08S01`-vs-`08001`, D6 prefix, B1
  `SQL_MAX_STATEMENT_LEN`) is not in
  `docs/test-specs/phase-10/wire-evolution.md`, which covers Parts 1-5. The host
  therefore implements none of it in this change.
- Expected: a follow-up queue task with its own spec and fixture, per one
  function/phase per PR (D18).
- Needed: the scheduler queues a phase-10 Part 6 task and the owner prioritizes
  it.

### 2026-12-16 — `SQL_DIAG_CLASS_ORIGIN` for the ODBC-defined `HY` class is ambiguous in the reference — open
- Found by: reviewer, while reviewing phase-10 wire evolution.
- Observed: the SQLGetDiagField reference defines `"ODBC 3.0"` as the class
  origin for "ODBC-specific SQLSTATEs (all those whose SQLSTATE class is 'IM')"
  and `"ISO 9075"` for SQLSTATEs defined by Open Group/ISO, so the ODBC-defined
  class `HY` (including `HYT00`/`HYT01`) falls in neither stated category. The
  host derives `"ODBC 3.0"` for class `HY`; see
  `docs/test-specs/phase-10/wire-evolution.md` Part 3.
- Expected:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
  `SQL_DIAG_CLASS_ORIGIN` row. The reference is silent for class `HY`, so the
  driver keeps `"ODBC 3.0"` because the class is ODBC-defined.
- Needed: an owner decision on the intended `HY`/`HYT` class origin; until then
  the host keeps `"ODBC 3.0"`, pinned by the unit test in
  `sdk/src/odbc/ffi/diagnostics.rs` and the mock's
  `MOCK_SIDECAR_DIAGNOSTIC_MULTI` records.

### 2026-12-16 — `.claude/rules/wire-protocol.md` omits the phase-10 additive wire surface — open
- Found by: tester, while phase-10 wire evolution.
- Observed: the path-scoped wire rule still describes the version-1 envelope
  without `max_bytes` on the page-carrying requests, without
  `DecimalValue.unscaled_be` / `HelloResponse.supports_wide_decimal`, without
  `Diagnostic`/multi-record diagnostics, without the protocol default and
  maximum for `max_rows = 0`, and without the non-fatal oversized-reply rule.
- Expected: the spec `docs/test-specs/phase-10/wire-evolution.md` and the
  updated `docs/sidecar-guide.md` define them; the rule file is the normative
  summary and must agree.
- Needed: an operator with write access to `.claude/` applies the update; the
  lane cannot write `.claude/` (sensitive-path guard). The exact wording is in
  the spec's "Wire contract" sections.

### 2026-12-16 — Local launch mode: host-chosen random port — resolved (2026-12-16, 7-sidecar-launch-random-port)
- Found by: architect, project-owner direction.
- Observed: launch mode requires a fixed loopback `TransportEndpoint` and
  passes `SidecarLaunchArgs` verbatim, so two host processes that share a
  driver key collide on the bind port and a local deployment must pin a port.
- Expected: ADR 0021 decision 8 — the host chooses a free loopback port,
  substitutes `{port}` in `SidecarLaunchArgs`, dials
  `https://127.0.0.1:<port>`, ignores a configured `TransportEndpoint` in
  launch mode, and retries when another process takes the port.
- Resolved: launch mode reads no endpoint, requires `{port}` in
  `SidecarLaunchArgs`, draws a loopback port per spawn, retries a lost port
  (3 spawn attempts within the deadline), keys the launcher by driver, and
  relaunches on a new port; docs and sample READMEs updated.

### 2026-12-16 — Launched sidecar: a TLS trust rejection waits out a bounded readiness settle — resolved (2026-12-16, `7-launch-mode-guides`)
- Found by: task-coder, while implementing the ADR 0021 host launcher
  (`7-sidecar-launch-idle-stop`).
- Observed: ADR 0021 decision 4 requires failing a TLS trust rejection
  immediately. Tonic maps a certificate rejection and a connection to a
  listener that has not finished TLS startup to the same `IpcError::Closed`,
  so `sdk/src/launcher.rs` cannot tell them apart. A freshly spawned child
  therefore retries a closed handshake for a bounded 2 s readiness settle
  before failing; an already-running process and an authentication rejection
  still fail immediately.
- Expected: the ADR's "immediately" for a trust rejection.
- Needed: decide whether to keep the bounded settle (current behavior,
  documented in `docs/grpc-deployment.md`) or distinguish the two cases, for
  example by inspecting the handshake error source or probing the TLS
  listener; if kept, the ADR wording should say "after a bounded readiness
  settle".
- Resolution: the bounded settle is kept. `READINESS_SETTLE` in
  `sdk/src/launcher.rs` is 2 s; a failed handshake against an endpoint that
  already accepts is retried only inside that window, then reported as
  `08001`. ADR 0021 decision 3 now describes the failure as happening "inside
  a bounded 2-second readiness settle", and `docs/grpc-deployment.md`
  documents the same behavior.
- Addendum 2026-12-16 (`7-launch-owned-material`): the launch-mode pin verifier
  records a certificate-key mismatch explicitly, so a launched child no longer
  depends on the settle window to tell a trust rejection from a listener that
  has not finished TLS startup. A mismatch is a failed attempt (new port, fresh
  material) and the settle covers only readiness. Operator-started mode is
  unchanged, and there is still no system-store fallback in launch mode.

### 2026-12-16 — Launch provisioning minted material files and imported a root — resolved (2026-12-16, `7-launch-owned-material`)
- Found by: project-owner direction. The launch registration added by
  `7-launch-mode-guides` (`build-sdk.ps1 -Register -SidecarLaunch`) minted a
  certificate, key, and token under `%LOCALAPPDATA%`, imported the certificate
  into `Cert:\CurrentUser\Root`, and expanded `{cert}`/`{key}`/`{token}` into
  `SidecarLaunchArgs`, so a launched child still depended on
  operator-provisioned files and the system trust store.
- Expected: launch mode owns its authentication material. The host mints a
  random bearer token and an ephemeral self-signed certificate per spawn,
  writes the framed payload to the child's stdin, pins the leaf SPKI, and never
  writes a secret to disk, argv, or the environment (ADR 0021 decision 9,
  ADR 0008 decision 12). Remote endpoints keep TLS and require at least one
  client credential, a certificate pair or a bearer token, instead of mutual
  TLS.
- Resolved: `sdk/src/launcher.rs` mints, frames, and pins;
  `sdk/src/transport.rs` and `sdk/src/ipc/grpc.rs` verify the pin with no store
  fallback; `-Register -SidecarLaunch` writes only the five launch values and
  mints nothing; the operator guides and the Java Power BI demo describe the
  material-free launch path.

### 2026-12-15 — `.claude/rules/odbc-behavior.md` rowset-size sentence is doc-behind — open
- Found by: architect, while reviewing the `memory-m2-rowset-size-cap`
  implementation.
- Observed: `.claude/rules/odbc-behavior.md` says `SQL_ATTR_ROW_ARRAY_SIZE`
  (with the `SQL_ROWSET_SIZE` alias) “accepts any value at or above 1”. After
  M2 the host caps the fetch rowset size at `MAX_ROW_ARRAY_SIZE = 65535` and
  rejects a larger value with `SQL_ERROR`/`HY024`
  (`sdk/src/odbc/attributes.rs`); the ARD header `SQL_DESC_ARRAY_SIZE` write
  shares the cap (`sdk/src/odbc/descriptor.rs`).
- Expected: the rule should read that the attribute accepts `1..=65535` and
  rejects a larger value with `HY024`, leaving the stored value unchanged, and
  that the `SQL_DESC_ARRAY_SIZE` header shares the cap.
- Needed: apply in the main session, the only actor allowed to write
  `.claude/`; a queue task may not.

### 2026-12-15 — Host-launched sidecar (“auto-spin”) — resolved (2026-12-16, `7-sidecar-launch-idle-stop`)
- Found by: architect, project-owner direction.
- Observed: ADR 0007 decision 6 removed the process supervisor and states
  “There is no local-process production mode”; `SidecarCommand`,
  `TransportType`, and `IpcTimeoutMs` are retired and ignored. Every local
  deployment, including the Java Power BI demo, therefore needs an
  operator-started sidecar shell.
- Expected: ADR 0021 defines an opt-in loopback launch mode with
  `SidecarLaunch`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and
  `SidecarIdleTimeoutMs`; a shared host-started process with per-environment
  sessions; bounded readiness; a kill-on-close Job Object; an idle stop after
  a grace period with no connected connection (an idle connection holds the
  process); a connected session counting as server activity; and unchanged
  TLS/token authentication. The retired `SidecarCommand` stays retired.
- Needed: none. The server idle policy landed as `7-server-idle-connected-session`
  (#722) and the host launcher as `7-sidecar-launch-idle-stop`, with
  `docs/grpc-deployment.md`, `BUILD.md`, and the sample READMEs updated.

### 2026-12-14 — ADR 0015 §7 three-part names narrowed for the Java sample — resolved (2026-12-14, `java-catalog-identity`)
- Found by: architect, while reviewing the `java-catalog-identity` fixture.
- Observed: ADR 0015 §7 says the quoted three-part names
  (`"flex_odbc_test"."dbo"."customers"`) are "Power BI DirectQuery translation
  corpus, mock-only. Java does not claim DirectQuery support." This task makes
  the Java sample report `TABLE_CAT = flex_odbc_test`/`TABLE_SCHEM = dbo` and
  resolve those names on its in-memory H2 database (`IGNORE_CATALOGS=TRUE` on
  the URL), which the Power BI catalog replay now exercises.
- Expected: the task goal (Power BI gap 2 of 3) is authoritative. The Java
  sample still makes no DirectQuery capability claim and no wire, host, or
  proto behavior changes; the ADR is not edited, following the
  `java-h2-arbitrary-sql` precedent (a sample-level narrowing recorded here).
- Needed: none; recorded so ADR 0015 §7's sentence is read as a capability
  scope, not a prohibition on catalog-qualified H2 execution.
- Resolution: implemented in `java-catalog-identity`; the sample sidecar's H2
  database resolves `"flex_odbc_test"."dbo"."customers"`.

### 2026-12-14 — Doc-audit round 4: `.claude/rules` drift (D54–D58) — resolved (2026-12-14, `fix/rules-drift-d54-d58`)
- Found by: document-audit round 4, while auditing docs against code at
  `9468c314`. These edits are doc-behind fixes to files under `.claude/`, which
  a queue task may not write; apply them in the main session.
- Observed and needed (each is doc-behind; the code/ADR is the contract):
  - **D54** `.claude/rules/odbc-behavior.md:492` says "61 supported ids (89
    exported symbols, 30 of them wide forms ...)"; the table has 64 supported
    ids (`sdk/src/odbc/functions.rs`) and 92 exported symbols. Edit to "64
    supported ids (92 exported symbols, 30 of them wide forms ...)".
  - **D55 (high)** `.claude/rules/odbc-behavior.md:330-335` says
    `SQL_PARAM_INPUT` is the only implemented kind and output/input-output are
    `HYC00`; `sdk/src/odbc/convert/parameter.rs` and
    `sdk/src/odbc/ffi/statement.rs:1646-1658` implement INPUT/OUTPUT/INPUT_OUTPUT
    (only the ODBC 3.8 streamed kinds are `HYC00`), per ADR 0004. Replace the
    sentence accordingly.
  - **D56 (high)** `.claude/rules/odbc-behavior.md:618-620` (and the
    `SQLBindCol` bullet at `:314-316`) calls `SQL_C_DEFAULT`/`NUMERIC`/
    `BINARY`/`GUID`/interval targets "deferred" and `HYC00`;
    `sdk/src/odbc/convert/to_c.rs:4,97-99,116-141` implements them
    (`SQL_C_BINARY` for binary sources only). State they are implemented, keep
    `HYC00` for a genuinely unimplemented target and `HY003` for an unknown C
    id.
  - **D57** `.claude/rules/wire-protocol.md` has no normalization bullet; the
    `query` field always carries host-normalized ANSI, `SQLNativeSql` returns
    it, and `HelloResponse` field 12 is reserved
    (`sdk/src/odbc/ffi/statement.rs:755-765,841-848`;
    `proto/driver.proto:115-117`; already written in
    `docs/deferred.md:166-190`). Add those bullets.
  - **D58** `.claude/rules/wire-protocol.md:155` says the three samples are
    CSV-backed; the Java sample defaults to H2
    (`samples/java-sample/.../server/GrpcOptions.java:195-221`). Edit to: "The
    Rust and C# samples are CSV-backed; the Java sample ships H2 by default and
    loads the same CSV fixture to seed it."
- Expected: the operator applies these five rule edits in the main checkout;
  they are documentation only and change no behavior.
- Needed: operator action (queue tasks cannot write `.claude/`).
- Resolution: all five edits applied in the main session on
  `fix/rules-drift-d54-d58`; no behavior changed.

### 2026-12-14 — Doc-audit round 4: sample/test-harness README drift (D77, D81) — resolved (2026-12-14, #608, #610)
- Found by: document-audit round 4, while auditing docs against code at
  `9468c314`. Both files are outside this task's `touches`, so the edits are
  recorded here rather than applied.
- Observed and needed (doc-behind):
  - **D77** `test-harness/README.md:200-205` says the reduced Rust/C#/Java
    samples implement the three legacy cases and `:313-318` says the golden
    suite runs unchanged against C# and Java; `scripts/test.ps1:305-331` gives
    Rust and C# `--queries --case customer_types` only (no `--replay`) and Java
    `--replay --queries --parameters` over the full eight cases. State that
    Rust/C# implement `customer_types` and run the query tier, while Java runs
    the eight cases and the replay wave.
  - **D81** `samples/rust-sample/README.md:120-122` says `test.ps1` runs
    `--replay --queries` against the C# and Java samples; `scripts/test.ps1:326-327`
    shows C# is queries-only and Java runs `--replay --queries --parameters`.
    Edit to: "runs the lifecycle and `--queries --case customer_types` against
    this one, `--queries --case customer_types` against the C# starter, and
    `--replay --queries --parameters` against Java."
- Expected: apply in a docs change that includes `test-harness/` and `samples/`.
- Needed: none blocking; operator or a follow-up docs task.
- Resolution: the intake queued both as `doc-d77-harness-readme-sample-waves`
  (#608) and `doc-d81-rust-sample-readme-invocations` (#610).

### 2026-12-14 — Java query wave covers the extended fixture locally; the required CI bar stays pinned — resolved (2026-12-14, `java-strict-acceptance`)
- Found by: architect, while `java-query-fixture-coverage`
- Observed: the Java sample's `QueryCatalog` now answers all eight checked-in
  query cases and `scripts/test.ps1` passes all eight to the local
  `replay-java`/`lifecycle-java` query waves. The required `samples_java`
  sample-conformance job still pins
  `case: country_revenue,customer_types,order_types` in
  `.github/workflows/ci.yml`, so CI does not yet run `empty_result`,
  `many_rows`, `scalar_edge_values`, `unicode_wchar`, or `wide_text` against the
  Java sidecar.
- Expected: the Java epic's `java-strict-acceptance` slice removes the pinned
  `case:` list so the required job runs the full extended fixture (ADR 0015
  §1/§8).
- Resolution: `java-strict-acceptance` drops the `case:` pin, adds the
  harness's `--strict-acceptance` modifier (derived lifecycle/replay/query/
  parameter counts, no literal count), wires it through
  `scripts/sample-conformance.ps1 -StrictAcceptance` and the required Java
  job, and adds the empty `JAVA_PENDING` visibility list with coverage tests.

### 2026-12-14 — Java CSV evaluator does not serve the five extended query cases — resolved (2026-12-14, java-backend-rename)
- Found by: architect, while `java-query-fixture-coverage`
- Observed: the five new `QueryCatalog` kinds (`empty_result`, `many_rows`,
  `scalar_edge_values`, `unicode_wchar`, `wide_text`) were served by `H2Backend`
  only; `QueryEvaluator`'s default arm returned zero rows for them, so the
  optional CSV backend answered the five cases with an empty (or mismatched)
  result. The shipped default and every required/local tier used H2.
- Resolution: `java-backend-rename` removes `CsvBackend`, its `QueryEvaluator`,
  and the `csv` selector value. H2 is the only Java backend, so it is the only
  path for every query case; no CSV row models are needed.

### 2026-12-14 — Java seam does not yet carry wire control operations — resolved (2026-12-14, java-h2-default-flip)
- Found by: architect, while `java-csv-backend-seam`
- Observed: `CsvBackend` now implements the sample seam
  (`ConnectionFactory` → `Connection` → `Statement`, ADR 0018) for direct
  execution, fetch, the catalog calls, and `SQLGetInfo`, and the transitional
  `controller.SessionBackend` lets one constructed backend serve both the seam
  and the unchanged `SidecarBackend`. The seam does not yet expose prepared
  execution, non-query outcomes (affected rows, row-count results, batches),
  attributes, `freeCursor`, `moreResults`, `setPos`, `describeParam`, or
  environment/authentication, so `RequestRouter` and the handlers still
  dispatch those on `SidecarBackend`.
- Resolution: `java-h2-default-flip` routes the wire surface without growing
  the seam. `H2Backend` extends `CsvBackend` and inherits the proven
  `SidecarBackend` implementation; `CsvBackend` exposes a protected
  `evaluate(spec, sql, cancel)` hook that the H2 backend overrides to drain its
  seam. The wire layer therefore serves H2 by default while CSV keeps its exact
  behavior, and the handlers stay on `SidecarBackend` (ADR 0018 §1 permits the
  two surfaces to coexist). A future slice may still move the handlers onto
  seam objects; no wire change is implied by doing so.

### 2026-12-14 — H2 wire execution does not serve the ODBC escapes — resolved (2026-12-14, java-h2-arbitrary-sql)
- Found by: architect, while `java-h2-default-flip`
- Observed: the H2 backend serves `{call ...}`, `{escape ...}`, and
  `{guid '...'}` from the catalog through its seam, but the inherited wire
  layer resolves a query through `QueryCatalog` before the `evaluate` hook
  runs, so those texts are `HYC00` when they arrive over the wire. No
  function-replay or query fixture executes them, so the required strict tiers
  are unaffected; the seam behavior stays pinned by
  `docs/test-specs/phase-0/java-h2-procedures-escapes.md`.
- Resolution: `java-h2-arbitrary-sql` removes the wire layer's
  `QueryCatalog` admission gate for ordinary SQL and delegates the catalog miss
  to the seam, whose `EscapeCatalog` runs first. A recognized escape spelling
  now serves the same catalog-owned records over the wire, and an unrecognized
  escape spelling stays `HYC00` with the escape layer; see
  `docs/test-specs/phase-0/java-h2-arbitrary-sql.md`.

### 2026-12-15 — SQL Server has no SQL_TYPE_TIME; an ANSI TIME projection captures as SQL_SS_TIME2 (-154) — resolved (2026-12-15, task `2-sql-time-type-capture`)
- Found by: tester, while adding the SQL_TYPE_DATE/TIME result-cell scenarios
  (`2-sql-date-time-result-cells`).
- Observed: `describe_col_time` (`select cast('10:30:00' as time(0)) as t`)
  describes the column as the driver-specific `SQL_SS_TIME2` (-154), size 8,
  scale 0. The reference defines `SQL_TYPE_TIME` (92), and the host and the
  ANSI sidecars report 92. The scenario is an explicit `PENDING_REPLAY` entry
  in `test-harness/src/function_baseline_replay.rs` because the capture can
  never match the host's reference behavior.
- Expected: the SQL-to-C Time page and the ODBC SQL type codes; the host
  follows the reference (92).
- Needed: none for this slice; the deviation is permanent for SQL Server
  captures. A future capture-tool change could synthesize the reference type
  code for a `time` projection. The five new scenarios were captured with ODBC
  Driver 18 and merged into the existing baseline, whose `capturedWith.driver`
  still names the original `SQLSRV32.DLL` capture (`CaptureAndMerge` keeps the
  original header); a whole-file re-capture would refresh it.
- Resolved (2026-12-15, task `2-sql-time-type-capture`): the capture tool's
  `DescribeCol` helper now records a described SQL_SS_TIME2 (-154) as the
  reference's `SQL_TYPE_TIME` (92), leaving the name, column size, decimal
  digits, and nullable fields as captured. `describe_col_time` was re-captured
  through the merge path (size 8, scale 0, nullable 1, `capturedWith`
  unchanged) and moved out of `PENDING_REPLAY` into the golden set.

### 2026-12-15 — Java H2 signed TINYINT keeps the SQL_SMALLINT shape — open
- Found by: architect, while `java-h2-metadata-shapes`
- Observed: H2 `TINYINT` is signed (-128..127), while the host validates a
  `SQL_TINYINT` (-6) cell as 0..=255 (`sdk/src/odbc/convert/value.rs`). The
  arbitrary fallback therefore maps JDBC `TINYINT` to `SQL_SMALLINT` (5) with
  column size 5, so negative values do not fail `HY000`.
- Expected: ODBC's `SQL_TINYINT` is the concise type for a byte; the host's
  unsigned range check is the constraint.
- Needed: if an H2 signed `TINYINT` should describe as `SQL_TINYINT` (-6, size
  3), the host range check must accept the signed range first. That is a host
  change outside the sample-only task.

### 2026-12-14 — Java arbitrary-SQL metadata is JDBC-shaped — resolved (2026-12-15)
- Found by: architect, while `java-h2-arbitrary-sql`
- Observed: a catalog-miss query now executes on H2 and describes its result
  from `java.sql.ResultSetMetaData`, because the checked-in catalog cannot
  enumerate arbitrary SQL. H2's shapes differ from the SQL Server captures for
  the same logical types (for example `INTEGER` `getPrecision` is 32 and
  `SMALLINT` 16, where the ODBC display sizes are 10 and 5). None of this is a
  `HYC00` reject: the text reaches H2.
- Scope decision: the catalog stays authoritative for every recognized fixture
  query and every catalog/metadata operation; only the arbitrary fallback is
  JDBC-described. This narrows ADR 0015 §2's blanket "does not derive metadata
  from JDBC" sentence without editing the ADR, per the
  `java-h2-arbitrary-sql` task goal.
- Resolved (2026-12-15, task `2-sql-date-time-result-cells`): `DATE`/`TIME`
  result cells now cross the wire (`Value.date` 8 / `Value.time` 9, type codes
  91/92), and the Java H2 fallback maps JDBC `DATE`/`TIME` to 91/92 with the
  `TIME` fractional seconds preserved.
- Resolved (2026-12-15, task `java-h2-metadata-shapes`): the arbitrary
  fallback now maps the JDBC type, precision, and scale to the ODBC concise
  type, column size, and decimal digits per
  `docs/test-specs/phase-0/java-h2-metadata-shapes.md`, so the host derives
  the SQL Server descriptor shapes (INTEGER 10/11, SMALLINT 5/6, BIGINT
  19/20, FLOAT/DOUBLE 6/53/24, and the TIME/TIMESTAMP sizes with fractional
  seconds). The checked-in catalog remains authoritative for recognized
  fixtures.
- Needed: none.

### 2026-12-13 — Nightly Driver Manager perf job starts report-only — open
- Found by: architect, while `0-perf-dm` (nightly Driver Manager perf job)
- Observed: `docs/adr/0016-performance-benchmarking.md` §5 now schedules a
  non-required `Driver Manager perf (nightly)` job that runs `--target mock
  --dm` and `--target sidecar --dm` with `scripts/perf.ps1 -Dm -Provision`,
  machine-tagged with `dm_version` and `driver_registered`. This task checks in
  no `tools/perf/baselines/<target>-dm.json` and passes no `-Compare`/`-Enforce`
  (the lane has no driver registration), so the job runs report-only and
  publishes the JSON reports and stderr logs as artifacts.
- Expected: ADR 0016 §4/§5 and the 20-consecutive-green-enforced-run promotion
  rule; a DM baseline is reviewed like any other machine-tagged baseline, and
  `dm_version` follows the `windows-latest` image.
- Needed: the owner decides when to check in reviewed DM baselines and whether
  the nightly job is promoted to an enforced or required check. Until then the
  job stays report-only and no DM number gates.

### 2026-12-13 — Java epic — scheduled
- Found by: architect, while `0-java-normalized-catalog` (owner decision 2026-12-13)
- Observed: the Java sample is the strict showcase and performance target
  (ADR 0015 §1), but its expanded acceptance is not the current required
  job's bar: the job runs the existing strict tiers and stays green, while the
  strict zero-skip acceptance, the H2 backend and default, and the
  `JAVA_PENDING` policy are future work.
- Scope: strict zero-skip acceptance (every replayable function scenario plus
  the extended query fixture, its parameter cases, and lifecycle step 0) and
  H2 are the epic's definition of done. H2 executes the host-normalized ANSI
  text with no T-SQL dispatch; the catalog supplies metadata and the
  sidecar-owned escape results (ADR 0015 §2). `JAVA_PENDING` stays a
  visibility list, not a skip mechanism. The sidecar performance target
  (provisional 50% p95) and the nightly DM perf job `0-perf-dm` are
  scheduled after the starters and the SDK/harness chain. The deferred
  `ConnectionFactory` → `Connection` → `Statement` seam ADR is the epic's
  first slice, interface-first: the contract plus a golden test that runs one
  scenario through both the seam and `SidecarBackend`; then the sample
  interfaces, including catalog and metadata operations; then `CsvBackend`
  adapted behind them; then H2 implementing the seam with JDBC confined to the
  backend; then routing and the H2 default flip; then procedures and the
  sidecar-owned escapes. `java.sql` types never appear in the seam or
  `SidecarBackend`, metadata stays catalog-owned (never `DatabaseMetaData` or
  `INFORMATION_SCHEMA`), and the backend handles `{call}`, `{escape}`, and
  `{guid}` itself. The demo rationale: the sample shows a real embedded
  database while remaining the sidecar performance target.
- Start condition: after the starters and the SDK/harness chain (the
  normalized catalog, the dual-mode fixtures, and the capability removal of
  ADR 0017 §7) land.
- Closes: the 2026-12-12 "Java H2 backend default flip and execution floor"
  and 2026-12-12 "`ConnectionFactory` seam ADR" items, superseded by this
  scheduled epic. The 2026-12-12 "Performance-gate promotion to a required CI
  check" item is resolved in `0-perf-core` (ADR 0016 §4/§5); only the nightly
  DM perf job is scheduled inside the epic.
- Resolved in part 2026-12-14: the seam ADR, sample interfaces, `CsvBackend`
  seam, H2 backend, and H2 default flip landed (see the 2026-12-14 entries
  above); only `java-strict-acceptance` remains.

### 2026-12-12 — ADR 0015 starter tier wording conflicts with the skip rule — open
- Found by: architect, while `0-rust-starter`
- Observed: ADR 0015 §4 lets `--allow-unsupported` skip only a declared,
  sidecar-attributed `HYC00`; `SQLExecDirect`, `SQLExecute`, `SQLFetch`,
  `SQLGetInfo`, and the connect entrypoints are `HostPreRoundTrip` and never
  skippable (pinned by `cli_undeclared_hyc00_fails_even_with_the_flag`). The
  Consequences in §8 say CI runs the C#/Rust starters with
  `--allow-unsupported` plus their `--case` selection, which reads as the full
  function-replay wave. A minimal starter that returns `HYC00` for every other
  statement cannot pass that wave.
- Expected: the §8 Consequences state that the function-replay tier gates the
  mock and Java only; the starters are gated on lifecycle plus their selected
  query case, and the full wave stays their implementer to-do list. §1 already
  says the SDK's conformance obligation is tested against the mock, not every
  sample.
- Needed: owner confirmation of the ADR wording amendment. `0-rust-starter`
  implements the corrected reading (lifecycle plus `--queries --case
  customer_types`, no replay wave); `0-csharp-starter` follows it. No code or
  baseline change beyond that.

### 2026-12-12 — Wire rule for normalization is still unstated — open
- Found by: architect, while `0-normalization-docs`; refreshed 2026-12-13 by
  `0-drop-normalized-capability`
- Observed: the tasks update `docs/sidecar-guide.md` and
  `.claude/rules/wire-protocol.md`. The guide change is delivered; the harness
  denies the rule edit to the architect and `task-coder` ("requested
  permissions to edit ... which is a sensitive file"), and the lane may not
  write under `.claude/`. The current wire rule still says nothing about SQL
  normalization.
- Expected: two bullets in the wire rule. (1) SQL text is always normalized
  before the wire: `ExecDirectRequest.query` and `PrepareRequest.query` carry
  the normalized ANSI subset in `docs/sidecar-guide.md` §5b, not the
  application's original text; there is no capability negotiation, and
  `HelloResponse` field 12 (the former `supports_normalized_sql`) is reserved;
  `SQLNativeSql` returns that same normalized text host-locally; text the
  normalizer does not recognize is forwarded unchanged. (2) A starter declares
  its gaps in `HelloResponse.unimplemented_functions`; the harness skips only a
  declared function whose call returns `HYC00`/`IM001`, never attributes a
  host-generated `HYC00` to a backend, and an undeclared `HYC00` fails even
  under `--allow-unsupported`; the mock and Java declare nothing and reject the
  flag (ADR 0015). The rule should also note that normalized SQL stays a UTF-8
  `string`: ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`
  and post `SQL_ERROR`/`22018` on invalid input with no request; wide wire
  entrypoints (`SQLExecDirectW`, `SQLPrepareW`) convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request; `SQLNativeSqlW` stays host-local and preserves lone surrogates. A
  `[` starts a bracketed identifier only when the immediately preceding code
  unit is start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
  passes through unchanged.
- Needed: an operator allow for `.claude/rules/wire-protocol.md`, or a manual
  edit by the operator; this is documentation only, not a behavior change.

### 2026-12-18 — Wire rule needs the rewrite-safety amendments — open
- Found by: tester, while `10-sql-rewrite-safety`
- Observed: `.claude/rules/wire-protocol.md` is operator-owned and the lane
  cannot write under `.claude/`. Its SQL-normalization bullet still says "wide
  entrypoints preserve lone surrogates" and omits the bracket-context,
  strict-decode, depth-cap, and TOP-disqualifier rules.
- Expected: the operator updates the SQL-normalization bullet in
  `.claude/rules/wire-protocol.md` to match ADR 0017 §2/§3 and
  `docs/sidecar-guide.md` §5b:
  - ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`; invalid
    input is `SQL_ERROR`/`22018` with no request. `SQLExecDirect`/`SQLPrepare`
    send the normalized `String` directly; `SQLNativeSql` re-encodes `CP_ACP`.
  - Wide wire entrypoints (`SQLExecDirectW`, `SQLPrepareW`) convert with
    `String::from_utf16`; a lone surrogate is `SQL_ERROR`/`22018` with no
    request. `SQLNativeSqlW` stays host-local and preserves lone surrogates.
  - A `[` starts a bracketed identifier only when the immediately preceding
    code unit is start-of-input, whitespace, or one of
    `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
    passes through unchanged.
  - Recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64); the outermost 64
    apply and the 65th and deeper pass through verbatim. The TOP rewrite is
    disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a second
    top-level `TOP`.
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; documentation
  only, no behavior change.

### 2026-12-12 — Dialect default flip: normalized SQL becomes unconditional — resolved 2026-12-13
- Found by: architect, while `0-adr-migration-sections` (ADR 0017 amendment)
- Observed: ADR 0017 §1 made normalization capability-negotiated;
  `HelloResponse.supports_normalized_sql` absent meant raw passthrough, and §7
  kept the raw branch and the capability until the flip.
- Resolved: the owner directed stage 2, and `0-drop-normalized-capability`
  removed the raw branch and the capability, reserved `HelloResponse` field 12,
  and made normalization unconditional (ADR 0017 §7 stage 2, 2026-12-13). No
  request-side `HelloRequest.supports_normalized_sql` mirror was added; the
  response bit alone was sufficient.

### 2026-12-13 — Restore ADR 0017 §2 pass-through after the normalized-SQL epic — resolved (2026-12-15, task `0-restore-passthrough`)
- Found by: architect, while `0-drop-normalized-capability`
- Observed: normalization is now unconditional, and ADR 0017 §2 has the host
  forward every construct it does not recognize byte for byte. Task
  `0-host-reject-vendor-syntax` adds the interim host-side rejection (`HYC00`)
  for recognized T-SQL-only constructs so no recognized T-SQL reaches a sidecar
  while the epic is in flight: statement-initial `SET` directives, standalone
  `GO`, `#`/`##` temp tables, `0x` literals, `uniqueidentifier`, non-plain
  `TOP`, and `ISNULL`/`GETDATE` calls.
- Coverage cost of the interim: 26 flex/portable captured scenarios whose
  statements use those constructs cannot replay through the host; 25 are newly
  listed in `PENDING_REPLAY`, and `get_data_default_guid_deviation` was already
  pending for its capture deviation (non-query metadata and row-count scenarios
  that use
  `set nocount on`, binary/GUID `SQLGetData`/`SQLBindCol` scenarios that use
  `0x`/`uniqueidentifier`, and temp-table row-count DML). The mock's binary and
  GUID replay catalog entries are removed with them. That coverage returns when
  the rejection is deleted; it is not re-captured in the interim.
- Expected: once the normalized-SQL epic completes and every sidecar handles
  the normalized subset, delete the interim rejection and restore the §2
  pass-through: unrecognized or unsupported constructs are forwarded, and the
  sidecar owns its target-dialect handling or rejection. The goal is that no
  construct is ever rejected on the basis of a partial T-SQL recognizer.
- Needed: the epic end (`0-host-reject-vendor-syntax` landed and the catalog
  consumers stable). Not queued separately; tracked by this entry.
- Resolved (2026-12-15, task `0-restore-passthrough`): the interim rejection is
  deleted from the normalizer, the six FFI call sites, and `SQLNativeSql`; the
  normalizer is infallible and forwards every construct it does not rewrite.
  The rejection goldens and the 25 `PENDING_REPLAY` entries are removed, and the
  mock's binary and GUID replay catalog entries are restored. The formerly
  excluded scenarios are re-captured in ANSI where an ANSI form exists, and the
  ODBC-only constructs with no ANSI form are dropped and covered by unit and
  mock wire pass-through tests (ODBC-only corpus rule).

### 2026-12-12 — Java H2 backend default flip and execution floor — resolved (2026-12-13, scheduled in the Java epic)
- Found by: architect, while `0-adr-migration-sections` (ADR 0015 amendment)
- Observed: ADR 0015 §2 and §8 dispatch each query `H2_EXECUTABLE` or `MODEL`;
  the Java sample currently uses the CSV backend.
- Expected: the owner decides the floor of constructs that must actually
  execute in H2 and when the shipped Java default flips from CSV to H2. The
  `H2_EXECUTABLE`/`MODEL` dispatch and the 722-scenario coverage test are
  settled in the ADR.
- Resolution: the owner scheduled one Java epic on 2026-12-13 (see the
  2026-12-13 "Java epic" entry). ADR 0015 §2 now says H2 executes the
  host-normalized ANSI text with no per-query dispatch, and §8 states the
  acceptance bar without a literal scenario count.

### 2026-12-12 — Performance-gate promotion to a required CI check — resolved (2026-12-13)
- Found by: architect, while `0-adr-migration-sections` (ADR 0016 amendment)
- Observed: ADR 0016 §5/§8 stage the `perf` job report-only, then enforced,
  then required; it stays outside `scripts/gate.ps1`.
- Expected: promotion after 20 consecutive green enforced runs across at least
  two runner images, and whether the nightly DM run ever gates. The owner also
  approves any tolerance change.
- Resolution: the owner fixed the initial enforced tolerance at a deliberately
  loose, provisional 50% p95, carried in the machine-tagged baseline and
  tightened independently per tag from the observed spread once at least a
  dozen matched-machine-tag runs exist. The CI `perf` job is the authoritative
  gate and is promoted under the existing 20-run / two-image rule; local runs
  stay report-only and never tune the CI baselines. The nightly DM run is not
  permanently report-only: it may be promoted under the same evidence rule
  once its machine tag (including Driver Manager version and driver
  registration) matches across 20 consecutive green enforced nightly runs;
  until then DM numbers are reported and compared only. The nightly DM job
  `0-perf-dm` is scheduled in the follow-on Java epic, not this epic. Recorded
  in ADR 0016 §4, §5, and §8 and implemented by `0-perf-core`.

### 2026-12-12 — `ConnectionFactory` seam ADR — resolved (2026-12-13, scheduled first in the Java epic)
- Found by: architect, while `0-adr-migration-sections` (ADR 0015 amendment)
- Observed: ADR 0015 §7 defers the sample-level `ConnectionFactory` →
  `Connection` → `Statement` seam to its own ADR; `SidecarBackend` remains the
  implementer surface until then.
- Expected: the deferred ADR states the seam's contract and adds a shared
  golden test that runs one scenario through both the seam and
  `SidecarBackend`.
- Resolution: the owner scheduled the ADR as the first slice of the Java epic
  on 2026-12-13 (see the 2026-12-13 "Java epic" entry), interface-first.

### 2026-12-12 — `.claude/rules` reject output parameters and are stale on C targets, sample backend, and export count — open
- Found by: architecture-evaluator, while auditing `7-architecture-audit-round`
  (finding F15)
- Observed: `.claude/rules/odbc-behavior.md:330-335` says `SQL_PARAM_INPUT` is
  the only implemented kind and that `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT`
  are `HYC00`; `.claude/rules/wire-protocol.md:51-57` describes
  `repeated Parameter { number, sql_type, value }` with no direction field.
  After #479 the host binds both kinds, sends `Parameter.input_output_type`,
  and writes back `OperationResponse.output_parameters`, and the proto adds
  `OutputParameter`/`supports_output_parameters`.
- Expanded (2026-12-14 audit at `b86ae758`, still F15): `odbc-behavior.md:336`
  and `:619-620` still list `SQL_C_NUMERIC`/`GUID`/`BINARY`/interval as `HYC00`
  though `sdk/src/odbc/convert/to_c.rs:92-96` implements them; `:492` says
  "89 exported symbols, 30 wide" while the tree has 92
  (`sdk/abi-tests/exported-symbols.txt`, `DEVELOPMENT.md:390`); and
  `.claude/rules/wire-protocol.md:155` still calls all three samples CSV-backed
  though the Java sample defaults to H2 (`DEVELOPMENT.md:267-268,837-838`).
  #502 changed only `docs/agent-changes/rules-doc-sweep.md`; no `.claude/` edit
  landed.
- Expected: the rules match the shipped behavior and `proto/statement.proto`
  `:47-65` / `proto/driver.proto:97,111,199`.
- Needed: an interactive session outside the queue, because queue briefs cannot
  write under `.claude/`; extend the sweep to the C-target, export-count, and
  sample-backend sentences, and correct the stale
  `docs/architecture/doc-code-audit.md:99` row in the same change. The export
  guard `scripts/check-docs-export-surface.ps1:251-257` does not scan
  `.claude/rules/`, so it cannot catch the count drift.
- Proposal (task `7-rules-doc-sweep`):
  `docs/agent-changes/rules-doc-sweep.md` edits 2, 3, 16, and 17 hold the
  exact verbatim before/after for the behavior and wire bullets, including
  `Parameter.input_output_type` and `OperationResponse.output_parameters`.
  Main-session apply step: apply those edits, apply or reconcile the
  capability field numbers noted in the proposal's apply checklist, then close
  this entry.

### 2026-12-12 — `.claude/agents/architecture-evaluator.md` names the pre-rename setup path — open
- Found by: architect, while `7-architecture-audit-round`
- Observed: the definition's OS-code rule cites `sdk/src/setup/dialog.rs`, but
  the module is `sdk/src/setup_engine/dialog.rs` after the #398 rename.
- Expected: the setup-surface exception names `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` (ADR 0005 decision 13).
- Needed: an interactive session outside the queue applies the exact
  before/after proposal at
  `docs/agent-changes/architecture-evaluator-setup-path.md` to
  `.claude/agents/architecture-evaluator.md`; the path-scoped rule files are
  correct.

### 2026-12-12 — `exported-symbols.txt` comment names the deleted ABI test file — resolved
- Found by: architecture-evaluator, while `7-architecture-audit-round`
- Observed: `sdk/abi-tests/exported-symbols.txt:8` says
  `sdk/abi-tests/tests/exports.rs` reads the file, but F6 split that file into
  nine domain test files under `sdk/abi-tests/tests/`.
- Expected: the comment names the current consumers or no file.
- Needed: a one-line comment fix in a normal docs PR.
- Resolved 2026-12-12 by fix/exported-symbols-comment: the comment now names
  the real consumers (client-simulator, the ABI export table test,
  `scripts/test.ps1`, and `scripts/check-docs-export-surface.ps1`); no symbol,
  order, marker, or behavior changed.

### 2026-12-11 — `.claude/rules` are stale after the free_cursor release — resolved
- Found by: coders/architect, while landing
  `2-sql-close-cursor-release-sidecar` (Phase 2)
- Observed: `.claude/rules/wire-protocol.md` still omits `free_cursor = 40` from
  the envelope list and the host-sends prose, and
  `.claude/rules/odbc-behavior.md` still says `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` are host-local and send nothing. The task agents
  cannot edit `.claude/` — the harness guards that directory as agent
  configuration — so the two rule files were left unchanged.
- Needed: a human applies the two rule updates. Expected text:
  `free_cursor = 40` is a host-sent statement entry keyed by
  `(connection_id, statement_id)` that releases the active-cursor slot, pending
  fetch page, catalog cursor, and static snapshot while preserving prepared
  text, retained direct-execute text, and statement attributes; both close
  paths send it only with an open cursor (the no-cursor paths stay local:
  `24000` for `SQLCloseCursor`, success with no effect for `SQLFreeStmt`), and
  map a transport failure to `08S01` and a missed query deadline to `HYT00`.
- Resolved 2026-12-11 by the round-2 documentation audit (D43–D44): the wire
  rule lists `free_cursor = 40`, and the behavior rule has both close paths
  sending it with an open cursor and the no-request no-cursor paths stated.

### 2026-12-10 — Architecture audit refresh accepted findings need fix PRs — resolved
- Found by: architect, while running `7-architecture-audit-refresh` (Phase 7)
- Observed: the refreshed audit against `origin/main` @ `d6904bb` accepted five
  findings; each needs its own reviewable PR and none changes behavior in this
  task. Full evidence, smallest fix, and scope are in
  `docs/architecture/agreed-findings.md`.
  - F7 (medium): the host-side OAuth2 token POST runs synchronously on the
    application thread, a DBC cancel cannot reach the pre-frame window, and
    `WinHttpSetTimeouts` applies four per-phase bounds rather than one deadline
    (ADR 0009 decisions 6 and 11; phase-8 refresh spec). Resolved by PR #402
    (`fix/oauth2-cancel-deadline` scope): the acquisition carries the DBC
    host-work cancel window, the WinHTTP exchange aborts on cancel or one
    `OAuth2HttpTimeoutMs` whole-request deadline, and a cancel synthesizes
    `HY008` on the original operation with no `refresh_auth` frame and no
    retry.
  - F8 (low): process-global `TokenCache` entries/flights and
    `DiscoveryCache.entries` grow without eviction while the persistent tier
    caps at 64. Resolved by PR #403 (`feat/oauth-cache-bound` scope): both
    `TokenCache.entries` and `DiscoveryCache.entries` cap at the persistent
    store's `MAX_ENTRIES` (64), evicting the stalest entry, and
    `TokenCache::flight` prunes idle flight locks, each bound covered by a
    unit test.
  - F9 (low): the module-wide `allow(dead_code)` in `sdk/src/oauth/mod.rs`
    hid the uncalled `OAuth2Config::is_confidential`. Resolved by PR #405 and
    closed out in #423: the blanket attribute is gone,
    `OAuth2Config::is_confidential` is deleted, and `TokenCache::new` is
    cfg-gated to its two real seams (`not(windows)` and `test`) instead of
    relying on a suppression. No behavior, wire, or baseline change.
  - F10 (low): `scripts/test-dm.ps1` `SetupSmoke` leaks
    `HKCU:\SOFTWARE\ODBC\ODBC.INI` and duplicates the lifecycle
    provision/cleanup path. Resolved by PR #399: `New-DmProvisioning`/
    `Remove-DmProvisioning` are the one tracked path for both functions, and
    cleanup removes `$IniRoot` and every parent the run created. This branch
    (`fix/test-dm-registry-leak`) adds the automated, unprivileged `-SelfTest`
    of that HKCU path
    (`docs/test-specs/phase-6/test-dm-provisioning-selftest.md`).
  - F11 (low): `.github/workflows/ci.yml` copies the stage block into two jobs
    and the cross-implementation step into three. Resolved in this branch
    (`fix/ci-stage-dedup`): the stage block is the one composite action
    `.github/actions/stage-binaries` (landed by #400), and the
    cross-implementation step is the one composite action
    `.github/actions/sample-conformance`, used by the three sample jobs. The
    sample jobs stay literal, not a matrix: #419 reverted the matrix because a
    job skipped through `needs` never expands, so the required `Rust sample`,
    `C# sample`, and `Java sample` contexts would never report. Job names,
    required-check contexts, and commands are unchanged.
- Expected: one PR per finding through the normal roles; no rewrite.
- Needed: nothing; all five fix PRs and this closeout doc pass landed.

### 2026-12-10 — `.claude/rules/wire-protocol.md` does not describe `refresh_auth` — resolved (2026-12-11, document audit D26)
- Found by: architecture-evaluator, while auditing task
  `7-architecture-audit-refresh`
- Observed: the v1 envelope carries `RefreshAuthRequest refresh_auth = 37` and
  `RefreshAuthResponse refresh_auth = 15`, and both hello sides advertise
  `supports_auth_refresh` (`proto/driver.proto:54-55,71,83,93`;
  `proto/auth.proto:100`), but the path-scoped wire-protocol rule has no
  `refresh_auth` or `supports_auth_refresh` entry.
- Expected: the rule matches `proto/` and the phase-8 refresh spec
  (`docs/test-specs/phase-8/auth-refresh-wire.md`).
- Needed: an interactive session outside the queue; the queue brief forbids
  writes under `.claude/`.
- Resolved (2026-12-11, document audit D26): the rule now lists
  `refresh_auth = 37`, `Response.refresh_auth = 15`, and
  `supports_auth_refresh`, and states that the host sends `refresh_auth` only
  when both peers advertised it.

### 2026-12-10 — `.claude/rules/wire-protocol.md` predates the bare-value auth surface — resolved (2026-12-11, main session)
- Found by: architect, task `8-auth-docs-reconcile`
- Observed: the path-scoped rule names `ConnectRequest.auth = 3`,
  `auth_config = 35`, and the material/config capability bits, and it now
  carries `supports_auth_refresh`, `Request.refresh_auth = 37`, and
  `Response.refresh_auth = 15` (D26, 2026-12-11). It does not state
  that the auth material carries only bare values (`ApiKey` with an optional
  `ApiKeyName`, `AccessToken`, and literal `OAuth2AccessToken`/
  `OAuth2RefreshToken`), that the sidecar owns API-key placement, or that
  `ApiKeyAuth` has no `location` field and `ApiKeyLocation` is removed.
- Expected: the rule matches `proto/auth.proto` and `proto/driver.proto`.
- Resolved (2026-12-11, main session): the bullet from
  `docs/agent-changes/wire-protocol-bare-value.md` is applied to
  `.claude/rules/wire-protocol.md`; the refresh and `-TlsCa` wording stays as
  it was.

### 2026-12-10 — Token-cache redaction clause names `DriverConfig`, which holds no OAuth2 tokens — resolved (2026-12-11, task `7-token-cache-redaction-spec-type`)
- Found by: task-coder, while closing an `task-reviewer` finding on task
  `8-oauth-protected-cache`
- Observed: `docs/test-specs/phase-8/oauth-token-cache.md` requires
  `sentinel_token_is_absent_from_debug_diagnostics_and_file_bytes` to assert
  `DriverConfig` `Debug`; `DriverConfig` (`sdk/src/config.rs`) carries only
  registry transport values, while OAuth2 access and refresh tokens live in
  `OAuth2Config` (`sdk/src/oauth/config.rs`). The test asserts the redaction of
  `CacheEntry`, `CacheKey`, and `OAuth2Config` `Debug` instead.
- Expected: the same redaction guarantee, applied to the type that actually
  carries the tokens; no behavior or SQLSTATE change.
- Needed: correct the frozen spec's type name when it is next touched; no code
  change.
- Resolved (2026-12-11, task `7-token-cache-redaction-spec-type`): the
  redaction clauses in `oauth-token-cache.md`, `README.md`,
  `auth-refresh-wire.md`, and `auth-wire.md` now name `OAuth2Config`, the
  type that carries the literal OAuth2 access and refresh tokens. The
  guarantee is unchanged; the landed test still asserts `CacheEntry`,
  `CacheKey`, and `OAuth2Config` `Debug`. Documentation-only.

### 2026-12-10 — `docs/sidecar-guide.md` still describes the removed `-TlsCa` registration — resolved (2026-12-11, document audit D34)
- Found by: `task-reviewer`, task `8-auth-docs-reconcile`
- Observed: `docs/sidecar-guide.md` (the registration section, the paragraph
  after the driver-key example) still says the queued `7-grpc-system-trust`
  makes `scripts\build-sdk.ps1 -Register` take the endpoint and credential
  without `-TlsCa`, and that until it lands the script still requires `-TlsCa`
  and the driver still reads `TransportTlsCa`. The script takes
  `-TransportEndpoint` and `-TokenFile` only, and the host ignores the key.
- Expected: the guide states the current registration surface and the system
  trust source, matching `BUILD.md`.
- Needed: update that paragraph in `docs/sidecar-guide.md`, which is outside
  this task's declared `touches`; no code change.
- Resolved (2026-12-11, document audit D34): the paragraph now states that
  `scripts\build-sdk.ps1 -Register` takes the endpoint and credential without
  `-TlsCa`, and that the driver reads no `TransportTlsCa` value.

### 2026-12-09 — gRPC system trust only; follow-ups for the removed CA key — resolved (2026-12-10, tasks `7-grpc-system-trust`, `8-auth-docs-reconcile`)
- Found by: architect, task `7-grpc-system-trust-adr`
- Observed: ADR 0008 decisions 1-2 remove `TransportTlsCa` and make the
  Windows system store the only server-trust source; decision 11 settles a
  feature-gated test trust seam. This task updated ADR 0008,
  `docs/grpc-deployment.md`, `BUILD.md`, `docs/sidecar-guide.md`, and this log.
  `DEVELOPMENT.md`, the three sample READMEs, ADR 0007's historical mapping,
  and the phase-5/phase-7 test specs still name the key.
- Expected: `8-auth-docs-reconcile` is the single writer for `DEVELOPMENT.md`
  and the sample READMEs and reconciles them. ADR 0007 remains the historical
  decision record; ADR 0008 supersedes its `TransportTlsCa` row. Historical
  test specs stay as written.
- Needed: the `7-grpc-system-trust` implementation was to remove the key from
  `sdk/src/config.rs` and the PEM-root branch from the transport, move the
  fixture to the test seam, and update `scripts/build-sdk.ps1` and
  `scripts/test-dm.ps1`. The gate builds a feature-enabled test DLL for the
  ABI and `--dll` tiers and asserts the release DLL exports no
  `FlexOdbcTest*` symbol; the release DLL and its ODBC export table stay
  unchanged.
- Resolved (2026-12-10, tasks `7-grpc-system-trust` and
  `8-auth-docs-reconcile`): `7-grpc-system-trust` removed the key and the
  PEM-root branch, moved the fixture to the feature-gated trust seam, and
  updated the scripts, gate, and CI; the release DLL still exports no
  `FlexOdbcTest*` symbol. `8-auth-docs-reconcile` removed the remaining
  `TransportTlsCa` wording from `DEVELOPMENT.md`, the three sample READMEs,
  `BUILD.md`, and ADR 0008's implementation status. ADR 0007 remains the
  historical decision record; historical test specs stay as written.

### 2026-12-09 — gRPC credential lifecycle contract settled; automation is deployment tooling — resolved
- Found by: architect, task `7-grpc-credential-lifecycle-adr`
- Observed: ADR 0008 decision 9 deferred token provisioning, token refresh and
  rotation, encrypted private keys and passphrase sourcing, Windows
  certificate-store selection, and certificate issuance and rotation
  automation without deciding which side owns them.
- Expected: ADR 0008 decision 10 now fixes a restricted-ACL file as the v1
  token delivery mechanism, rejects an inherited-handle bootstrap because the
  host does not spawn the sidecar, keeps read-once/no-refresh semantics with
  rotation by re-establishment, keeps PEM-only unencrypted keys and no store
  selection, and assigns issuance, distribution, and rotation ordering to
  operator deployment tooling. `docs/grpc-deployment.md` records the runbook.
- Needed: none for the contract. Deployment automation remains operator-owned
  and outside this repository; a future encrypted-key or certificate-store
  mode needs its own decision.

### 2026-12-09 — Windows integrated and certificate authentication contract proposed; both resolved — resolved (2026-12-15, task `8-certificate-auth`)
- Found by: architect, task `8-auth-integrated-cert-adr`
- Observed: `Trusted_Connection`/SSPI and certificate-based data-source
  authentication have no family or wire shape. They are separate from the
  gRPC mutual TLS in ADR 0008.
- Expected: ADR 0011 defines the inference keys and precedence, the
  `IntegratedAuth`/`CertificateAuth` variants and hello bits, the sidecar-owned
  multi-round SSPI exchange, the certificate sources and key protection,
  NOPROMPT and prompting behavior, SQLSTATEs, and redaction. The private key
  never crosses the wire; the host sends a store thumbprint or a sidecar-local
  path.
- Resolved for integrated: ADR 0011 was accepted 2026-12-11 and
  `8-oauth-integrated-auth` landed the integrated half — `IntegratedAuth`
  (`AuthMaterial.integrated = 7`, `allow_ui`), `AUTH_METHOD_INTEGRATED = 7`,
  `supports_integrated_auth = 8` in both hello directions, highest-precedence
  `Trusted_Connection`/`Integrated Security` inference, the dual capability
  gate, the completion-mode policy, mock outcome modes, the three samples'
  accept-and-route contract, and host unit/ABI/SDK/sample tests
  (`docs/test-specs/phase-8/integrated-auth.md`).
- Resolved for certificate: `8-certificate-auth` landed the certificate half —
  `CertificateAuth` (`AuthMaterial.certificate = 8`),
  `StoreCertificate`/`FileCertificate`, `AUTH_METHOD_CERTIFICATE = 8`,
  `supports_certificate_auth = 14` in both hello directions, the five-key
  inference and grammar matrix, the store/file capability gate, the auth-config
  merge, mock outcome modes and report lines, the three samples'
  accept-and-route contract, and host unit/ABI/SDK/sample tests
  (`docs/test-specs/phase-8/certificate-auth.md`). The follow-ups (a connect-time
  picker/enumeration, subject/issuer selection, a custom data-source CA or
  revocation policy, combined certificate plus user/password, rotation without a
  new connection, non-literal passphrase sources, a host→sidecar transport
  store, real certificate loading in a sample, and the setup-schema `secret`
  mark) remain deferred per ADR 0011 §10.

### 2026-12-11 — Integrated HYC00 (no `supports_cancel`) ABI case is infrastructure-bound — resolved (2026-12-15, task `8-sql-cancel-without-support`)
- Found by: task-coder, task `8-oauth-integrated-auth`; confirmed by the
  architect after the reviewer flagged the missing test.
- Observed: the frozen spec names
  `cancel_handle_without_supports_cancel_reports_hyc00`, but the shared server
  SDK (`crates/flex-odbc-server/src/service.rs:129-134`) rewrites
  `HelloResponse.supports_cancel = true` after every hello handler. The ABI
  tier spawns the mock binary, and the mock binary is built on that same server
  SDK, so its hello gating never reaches the host either. A focused attempt
  (outcome `hold`, no `MOCK_SIDECAR_AUTH_INTEGRATED_CANCEL`) returned
  `SQL_SUCCESS` from `SQLCancelHandle(SQL_HANDLE_DBC, ...)`, not `HYC00`.
- Expected: the generic no-cancel path is already unit-tested in
  `sdk/src/odbc/ffi/cancel.rs` (`plan_cancel`); the integrated family shares it.
- Needed: an ABI-level no-cancel case needs a server SDK mode that can withhold
  `supports_cancel` (a shared protocol change outside this task), or a test
  server that bypasses the shared service layer. No integrated-specific
  behavior is missing.
- Resolved (2026-12-15, task `8-sql-cancel-without-support`): the shared SDK's
  public `ServerConfig.advertise_cancel` (default `true`) now drives
  `HelloResponse.supports_cancel` after every hello handler, and the mock maps
  `MOCK_SIDECAR_WITHHOLD_CANCEL` to `false`. The ABI case
  `cancel_handle_without_supports_cancel_reports_hyc00` passes: the in-flight
  integrated connect cancel returns `SQL_ERROR` with no DBC diagnostic (`HYC00`
  is the unit-tested capability classification), sends no cancel frame, and the
  connect keeps its `HYT00` deadline. No proto field or `PROTOCOL_VERSION`
  change.

### 2026-12-11 — CSV samples route `IntegratedAuth` but do not run SSPI — open (by design)
- Found by: architect, task `8-oauth-integrated-auth`
- Observed: the three samples are CSV-backed. They advertise
  `supports_integrated_auth`, list `AUTH_METHOD_INTEGRATED`, and accept and
  route the marker (recording `allow_ui`), but they perform no Windows SSPI
  exchange and authenticate no real identity.
- Expected: a real data-source backend owns the SSPI exchange and the identity
  (ADR 0011 §2 and §5); the mock scripts every outcome so the default gate
  stays hermetic.
- Needed: none for the host contract. A real Windows-auth backend is
  deployment/backend work, not a driver entrypoint.

### 2026-12-09 — Static credential file/env sources and API-key placement are removed — resolved
- Found by: architect, task `8-auth-bare-value-surface`
- Observed: the host previously resolved `ApiKeyFile`/`ApiKeyEnv`,
  `BearerTokenFile`/`BearerTokenEnv`, and the OAuth2 access/refresh File/Env
  keys, and `ApiKeyLocation` chose header versus query. The host now carries
  only bare per-connection values (`ApiKey` with an optional `ApiKeyName`,
  `AccessToken`, `OAuth2AccessToken`, `OAuth2RefreshToken`) and the sidecar
  owns placement.
- Expected: ADR 0009 decisions 1-3, 5, 8, and 9 and the Phase 8 specs
  (`auth-wire.md`, `oauth-flows.md`, `oauth-device-code.md`,
  `oauth-token-cache.md`) are amended; a connection string that still sets a
  removed key is `IM001` naming the replacement.
- Needed: the lane-1 task `8-auth-bare-value-impl` implements the contract;
  close this entry when it lands. No further design work.

### 2026-12-09 — ADR 0008 §6 `ABORT_GRACE` backstop retired — resolved
- Found by: architect, while closing `7-grpc-abort-grace` (Phase 7)
- Observed: the gRPC `SessionAbort::abort` enqueues `IpcError::Aborted` on the
  transport result channel before returning, and the reader loop discards it
  and keeps receiving (`sdk/src/ipc/grpc.rs`, `sdk/src/sidecar.rs`), so the
  blocking `recv` cannot outlive the abort. The five-second grace followed by
  channel teardown had no deterministic trigger and no test in v1.
- Expected: ADR 0008 §6 and ADR 0007 §3 state the sentinel guarantee and no
  watchdog; a future transport that violates the `SessionAbort` contract would
  need its own mechanism.
- Needed: none. `docs/test-specs/phase-7/grpc-abort-grace.md` records the
  decision and the existing tests that pin it.

### 2026-12-09 — `.claude/rules/odbc-behavior.md` still calls statement cancel an advisory no-op — resolved (2026-12-09 closeout)
- Found by: task-coder, while implementing `7-sqlcancel-statement` (Phase 7)
- Observed: the path-scoped rule ends its cancellation bullet with "A statement
  cancel is an advisory no-op `SQL_SUCCESS` until sidecar workers can
  interrupt" and says a transport failure "kills the sidecar". The host now
  sends `CancelRequest` for a matching in-flight statement and a missed cancel
  acknowledgement reports `08001` without shutting the environment down
  (`sdk/src/session.rs`, `sdk/src/odbc/ffi/cancel.rs`).
- Expected: the rule matches ADR 0002 §4 as amended and `docs/odbc-support.md`.
- Needed: an interactive session outside the queue; the queue brief forbids
  writes under `.claude/`.

### 2026-12-09 — Architecture audit accepted findings need fix PRs — resolved
- Found by: architect, while running `7-code-map-evaluation` (Phase 7)
- Observed: the refreshed two-agent audit accepted five findings against
  `origin/main` @ `5b13492`; each needs its own reviewable PR and none changes
  behavior in this task. The full evidence, smallest fix, and scope are in
  `docs/architecture/agreed-findings.md`.
  - F1 (high): best-effort teardown uses `SQL_ATTR_CONNECTION_TIMEOUT` (default
    0 = no deadline), so a live-but-unresponsive sidecar can block
    `SQLFreeStmt(SQL_DROP)`, `SQLFreeHandle`, or `SQLDisconnect` forever; the
    phase-7 teardown spec (`grpc-only-slice2-deadlines.md:247-249`) must change
    with the code. Resolved by `arch-f1-teardown-deadline`
    (`feat/teardown-deadline`): notification-only frees take a fixed 1 s host
    teardown bound, while `SQLDisconnect` keeps the DBC attribute (0 may
    block).
  - F2 (medium): six truncation sites record `SQL_ERROR` instead of
    `SQL_SUCCESS_WITH_INFO`, so `SQL_DIAG_RETURNCODE` lies (a recurrence after
    resolved F14). Resolved by `arch-f2-diag-returncode`
    (`feat/diag-returncode`): `DiagSink::set_warning` records the warning return
    code at all six sites.
  - F3 (medium): a contained server handler panic maps to fatal
    `IpcError::Protocol` and shuts down the environment. Resolved by
    `arch-f3-server-panic` (`feat/server-panic`): `IpcError::Server` covers
    `Internal`/`FailedPrecondition`, reports `HY000`, and does not call
    `env.shutdown()`; fatal `Protocol` stays for version/id/shape errors.
  - F5 (low): dead pipe-era `CommandSpec::parse`/`resolve_program`. Resolved by
    `arch-f5-dead-command-spec` (`feat/platform-dead-command-spec`): both and
    their tests are deleted; `CommandSpec::parse_absolute` remains for the
    setup-provider path.
  - F6 (low): split the 32,237-line ABI test file and share its symbol loading.
    Resolved by `arch-f6-abi-split` (`feat/abi-test-split`): domain files under
    `sdk/abi-tests/tests/` share the loader in `tests/common/mod.rs`.
- Expected: one PR per accepted finding through the normal roles; no rewrite.
- Needed: nothing; all five fix PRs and the 2026-12-09 closeout docs pass
  landed.

### 2026-12-09 — Current-facing docs, `.claude/rules`, and agent-file drift cleared — resolved
- Found by: architect, in `fix/architecture-audit-closeout`
- Observed: the 2026-12-09 documentation audit (D1–D21) and a backlog of
  `.claude/rules` and agent-file entries still described the pipe-era
  transport, stale export/wide counts, and superseded behavior. `README.md`,
  `BUILD.md`, `DEVELOPMENT.md`, and `docs/grpc-deployment.md` had already been
  refreshed; the remaining drift was in `CLAUDE.md`, `docs/roadmap.md`, the two
  path-scoped rule files, and the agent/skill files. The queue's sensitive-file
  guard had deferred every `.claude/` write to an interactive session.
- Resolved: this PR brings `CLAUDE.md` (gRPC-only transport, configuration,
  lifecycle, follow-ups), `docs/roadmap.md` (landed Phase 5/9 surface, docs
  pass), `.claude/rules/wire-protocol.md` (gRPC envelope, catalog/auth/scroll
  entries, attribute deadlines, cancellation), and
  `.claude/rules/odbc-behavior.md` (30 wide entrypoints, 60 ids/88 symbols,
  descriptor/row-wise/array binding, statement cancel, `SQLEndTran`, cursor
  fetch, `SQL_ATTR_ROW_NUMBER`, current catalog surface) current. It also
  applies the pending spec-precedence and OS-code rule updates to the
  architecture-evaluator, architecture-cartographer, task-tester, task-coder,
  task-reviewer, and task-architect agent files and the test-author skill,
  records the resolution status in `docs/architecture/agreed-findings.md` and
  `docs/architecture/doc-code-audit.md`, and corrects the replay `--sidecar`
  path in `CLAUDE.md`. The older rule-file entries below are superseded by this
  pass.
- Needed: nothing.

### 2026-12-09 — Documentation audit rows D1–D21 closed — resolved
- Found by: architect, while closing the 2026-12-09 audit backlog
- Observed: `docs/architecture/doc-code-audit.md` recorded D1–D21 as deferred.
  D1 and D3–D12, D15–D18, and D20 had already been refreshed on `main`; D13
  and D19 were current; D14 is a dated spike with no change. The remaining
  rows were D2 (a false positive: the export table has 30 wide symbols, so the
  README's "30 wide" is correct), D11 (`CLAUDE.md`), D16 (the behavior rule),
  and D21 (stale `docs/deferred.md` transport bullets).
- Resolved: this PR updates `CLAUDE.md`, the two rule files, `docs/roadmap.md`,
  and the remaining `docs/deferred.md` transport bullets, and refreshes the
  audit's disposition table.
- Needed: nothing.

### 2026-12-09 — Frame conformance vector retired with the pipe — resolved
- Found by: architect, while landing `7-grpc-only-slice4-flip` (Phase 7)
- Observed: slice 4 removes the pipe codec, so
  `test-data/frame-conformance-vector.json` and
  `docs/test-specs/phase-7/frame-conformance-vector.md` were deleted with the
  host and sample `FrameCodec` implementations and their tests.
- Expected: ADR 0007 remains the historical record of the pipe wire; no
  current-facing surface references a frame vector.
- Needed: none. Slice 5 removes any remaining current-facing references.

### 2026-12-09 — The three sample READMEs still describe the pipe and `--grpc` surface — resolved
- Found by: task-reviewer, while reviewing `7-grpc-only-slice5-docs` (Phase 7)
- Observed: `samples/rust-sample/README.md`, `samples/csharp-sample/README.md`,
  and `samples/java-sample/README.md` predate slice 4: they document
  `--grpc`, a `grpc` feature, and pipe/frame server layers, while the samples
  now run a TLS gRPC server by default with no `--grpc` flag.
- Expected: the gRPC-only sample surface, as linked from `BUILD.md` and
  `docs/grpc-deployment.md`.
- Needed: none. `7-sidecar-developer-guide` rewrote all three sample READMEs
  for the TLS gRPC server surface and linked them to `docs/sidecar-guide.md`.

### 2026-12-08 — gRPC `cancel-hang` cannot produce the cancel report line — resolved
- Found by: task-coder, while implementing `7-grpc-only-slice3-fixtures` (Phase 7)
- Observed: with `MOCK_SIDECAR_MODE=cancel-hang`, the gRPC server SDK intercepts
  `CancelRequest` before the mock handler, so the mock never appends the
  `request cancel` report line the pipe writes.
- Expected: ADR 0007 capability-negotiated cancel; the host behavior is covered
  by
  `grpc_conformance::connection_cancel_reports_hy008_and_the_session_survives`
  and the `sdk/src/odbc/ffi/cancel.rs` unit tests.
- Needed: none. Slice 4 retires the pipe mock and deletes the ABI report-line
  test `cancel_handle_interrupts_a_hung_connect_through_the_dll`; no
  `flex-odbc-server` cancel observer is added.

### 2026-12-08 — Slice-3 spec matrix omits the gRPC host-only establish-failure branch — resolved
- Found by: task-reviewer, while reviewing `7-grpc-only-slice3-fixtures` (Phase 7)
- Observed: `test-harness/tests/transport_failures.rs` branches on
  `!config.uses_pipe()` for the handshake modes. ADR 0008 §5 keeps a host-only
  environment with `08001` stored after a gRPC establish failure, while the pipe
  fails `SQLAllocHandle(ENV)`. The spec's test matrix row `harness_bodies_grpc`
  says "no test file needs a transport branch except the exclusions", which does
  not name this branch; the exclusion table's `transport_failures` row implies
  the split but not the differing assertion.
- Expected: ADR 0008 §5 and the slice-3 spec's "Observable difference, not a
  failure" principle.
- Needed: none. The slice-4 spec's `transport_failures_host_only` row names the
  gRPC branch, and `test-harness/tests/transport_failures.rs` no longer has a
  `uses_pipe` split.

### 2026-12-08 — gRPC-only transport is split into ordered slices — resolved
- Found by: architect, while queue task `7-grpc-only-transport` (Phase 7)
- Observed: removing the pipe from `sdk/` breaks the harness, ABI tests, mock,
  and samples in the same change; about 1,600 lines of host pipe/config code,
  a 5,900-line pipe mock used by 40 harness fixtures, the ABI export fixture,
  and three sample pipe transports must move together, and the timeout
  refactor reaches every `Environment::request` call site.
- Expected: one green PR per slice, per the task's own instruction.
- Needed: none. The implementation slices landed through the slice-4 pipe flip,
  and slice 5 (this change) completes the current-facing documentation pass.
  `7-sidecar-developer-guide` unblocks after it, and the umbrella task is
  removed when this merges. ADR 0007 decisions 6 and 7 are frozen.

### 2026-12-08 — Catalog/info deadline SQLSTATE: `HYT01` vs `SQLSetConnectAttr`'s `HYT00` — resolved (deviation)
- Found by: task-reviewer, while reviewing `7-grpc-only-slice1-contract`
  (Phase 7)
- Observed: the frozen table in
  `docs/test-specs/phase-7/grpc-only-transport.md` §3.2 and ADR 0007 decision 7
  assign `HYT01` to expiry of `SQL_ATTR_CONNECTION_TIMEOUT` on catalog and info
  requests. `SQLGetInfo` lists `HYT01` and `SQLTables` lists both, but the
  `SQLSetConnectAttr` description of `SQL_ATTR_CONNECTION_TIMEOUT` says the
  driver "should return SQLSTATE HYT00 (Timeout expired) anytime that it is
  possible to time out in a situation not associated with query execution or
  login" — exactly this case.
- Expected: one SQLSTATE per operation, fixed by the reference.
- Needed: none. Slice 2 settled it in
  `docs/test-specs/phase-7/grpc-only-slice2-deadlines.md`: `HYT01` stands.
  `SQLGetInfo` lists `HYT01` and no `HYT00`; `SQLTables` lists `HYT01` for the
  connection-timeout source and `HYT00` only for the query-timeout source. The
  catalog/info row of §3.2 selects `SQL_ATTR_CONNECTION_TIMEOUT`, so `HYT01`
  matches the source. The `SQLSetConnectAttr` `HYT00` sentence is the documented
  reference deviation; the frozen table is unchanged. Task
  `7-grpc-only-slice2-deadlines`.

### 2026-12-08 — gRPC-only contract slice count reads as four and as five — resolved
- Found by: task-reviewer, while reviewing `7-grpc-only-slice1-contract`
  (Phase 7)
- Observed: the split entry above and ADR 0007's implementation status say
  "four slices"/"all four", counting only the implementation slices, while
  `docs/test-specs/phase-7/grpc-only-transport.md` §4 numbers five including the
  docs-only contract slice and says "slices 1–5".
- Expected: one count in the current-facing text.
- Needed: none. Slice 5 rewrites the current-facing wording; the frozen spec and
  ADR stay historical.

### 2026-12-08 — `wire-protocol.md` rule omits the scroll fields — resolved (2026-12-09 closeout)
- Found by: architect, while landing `9-scroll-cursor-wire` (Phase 9)
- Observed: `.claude/rules/wire-protocol.md` lists the version-1 envelope and
  request fields but not the additive `static_cursor`/`row_limit`,
  `FetchRequest.start_row`, `Page.first_row`/`row_count`, or the hello
  `supports_static_cursor` bit.
- Expected: ADR 0010 decision 3 and the current `proto/*.proto` schema.
- Needed: update the path-scoped rule; the queue process is not permitted to
  write under `.claude/`, so a harness-permitted session must do it.

### 2026-12-08 — CLAUDE.md replay `--sidecar` path is relative — resolved (2026-12-09 closeout)
- Found by: reviewer, while running the D3 gate for `9-scroll-cursor-wire`
  (Phase 9)
- Observed: the replay command in `CLAUDE.md` passes
  `--sidecar "target\debug\flex-odbc-mock-sidecar.exe"`. The harness resolves a
  relative sidecar program against the DLL directory (`target\debug`), so the
  path becomes `target\debug\target\debug\flex-odbc-mock-sidecar.exe` and the
  replay cannot spawn the mock. An absolute path works.
- Expected: the documented command should use an absolute path (or the harness
  should resolve relative to the process CWD).
- Needed: fix the command in a separate documentation change; it predates this
  slice and is unrelated to the wire behavior.
- Resolved (2026-12-10, task `7-docs-stale-deferred-entries`): the
  2026-12-09 closeout changed the command to
  `--sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"`. PowerShell
  expands `$PWD` before the harness parses the command line, so the mock path
  is absolute and resolves from the repository root.

### 2026-12-08 — Stale `dm-tier` references after the DM tier moved into `build-test` — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `5-ci-optimize-workflow` (Phase 5)
- Observed: `build-test` now runs the Driver Manager steps and `dm-tier` is a
  required-check gate, but `BUILD.md:57`, `docs/odbc-support.md:38`,
  `scripts/build-sdk.ps1:6`, and `scripts/test-dm.ps1:2` still describe a
  separate DM job. The resolved `dm-tier` entries below and
  `docs/test-specs/phase-6/dm-ci.md` are historical records of the original
  job.
- Expected: the current-facing references should name `build-test` as the DM
  runner and the `dm-tier` gate as the check-name holder.
- Needed: a follow-up documentation pass; outside this task's `touches`
  (`.github/workflows/ci.yml`, `DEVELOPMENT.md`).
- Resolved (2026-12-10, task `7-docs-stale-deferred-entries`): the
  `d0e803d` docs pass fixed all four current-facing references. All four name
  `build-test` as the DM runner; `BUILD.md`, `docs/odbc-support.md`, and
  `scripts/test-dm.ps1` also name the `dm-tier` check name as a gate that
  depends on it. `docs/test-specs/phase-6/dm-ci.md` stays as the historical
  record of the original DM job.
- Correction (2026-12-10): the #334 test-job split replaced `build-test` with
  `build`, `test`, and `abi`, and moved the Driver Manager steps to the end of
  `abi`. The current-facing references now name `abi` as the DM runner and
  `changes`, `build`, `test`, and `abi` as the gate's needs.

### 2026-12-07 — `.claude/rules/wire-protocol.md` still describes the pipe-only wire — resolved (2026-12-09 closeout)
- Found by: architect, while writing `7-grpc-deployment-docs`
- Observed: after the slice-4 flip, the path-scoped rule still describes the
  4-byte frame codec, stdin/stdout, one process per environment, the pipe
  writer thread, `ipc.timeout.ms`, and deadline kill/reap. It does not describe
  the version-1 envelope over the unary gRPC `Sidecar.Call` with TLS and
  `authorization: Bearer` metadata on every call (including cancel), the 64 MiB
  bound, or attribute-derived deadlines with cancel-out-of-band and session
  survival. `.claude/rules/odbc-behavior.md`'s connection bullet still says
  `SQLAllocHandle(ENV)` "spawns the sidecar". The queue brief forbids writes
  under `.claude/` (the harness guards it).
- Expected: a gRPC-only rewrite — same `PROTOCOL_VERSION` and envelope, no
  frame prefix, TLS-only endpoint, auth metadata on every call including
  cancel, the 64 MiB bound, attribute-derived deadlines, and
  environment-opens-a-channel wording.
- Needed: an interactive session outside the queue.

### 2026-12-07 — Generated architecture snapshots predate the gRPC deployment guide — resolved
- Found by: architect, while writing `7-grpc-deployment-docs`
- Observed: `docs/architecture/code-map.md` and
  `docs/architecture/design-review.md` are git-ignored generated snapshots and
  were not refreshed by this docs task. The tracked layout in `DEVELOPMENT.md`
  now names `src/transport.rs`, `src/secret.rs`, and `src/ipc/grpc.rs`.
- Expected: refresh both snapshots with the `architecture-cartographer` and
  `architecture-evaluator` agents after the gRPC transport, authentication, and
  deployment work.
- Resolved (2026-12-09, task `7-code-map-evaluation`): both snapshots were
  regenerated against `origin/main` @ `5b13492`; the tracked deliverable is
  `docs/architecture/agreed-findings.md`. The snapshots stay git-ignored.
- Needed: nothing; the findings that need code fixes are tracked separately.

### 2026-12-07 — `.claude/rules/odbc-behavior.md` lacks the `SQLEndTran` bullet — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `5-sql-end-tran` (Phase 5)
- Observed: the spec's export/surface expectations ask for an `SQLEndTran`
  bullet in the path-scoped behavior rule; the queue brief forbids writes under
  `.claude/` (the harness guards it), so the behavior is recorded in
  `docs/test-specs/phase-5/sql-end-tran.md` and `docs/conformance-matrix.md`
  instead.
- Expected: the rule states the autocommit-only no-op contract (connected DBC
  `SQL_SUCCESS`, ENV always `SQL_SUCCESS`, unconnected or disconnected DBC
  `08003`, bad `CompletionType` `HY012`, bad `HandleType` `HY092`, null, freed,
  or mismatched token `SQL_INVALID_HANDLE`, cursor and prepared state preserved).
- Needed: an interactive session outside the queue.

### 2026-12-07 — `.claude/agents/architecture-evaluator.md` quotes the pre-G9 OS-code rule — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `6-setup-dialog-placement` (G9)
- Observed: `.claude/agents/architecture-evaluator.md:27` still says
  "CLAUDE.md's \"OS-specific code stays in sdk/src/platform.rs\"". ADR 0005
  decision 13 and `CLAUDE.md` now record the setup-surface exception
  (`sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`, `setup/src/installer.rs`).
  The queue brief forbids writes under `.claude/`, so the agent file could not
  be updated in this PR.
- Expected: update the evaluator's placement rule to match `CLAUDE.md`.
- Reconfirmed (2026-12-09, task `7-code-map-evaluation`): the stale line is
  still present. The audit brief carried the ADR 0005 decision 13 exception so
  the evaluator did not raise a false placement finding; the edit still needs
  an interactive session.
- Needed: an interactive session outside the queue.

### 2026-12-06 — Spec-precedence rule in `.claude/` agent files not updated — resolved (2026-12-09 closeout)
- Found by: architect, while queue task `7-spec-precedence`
- Observed: the queue brief forbids writes under `.claude/` (the harness guards
  it), so the spec-precedence change landed in `CLAUDE.md`,
  `docs/deferred.md`, `docs/test-specs/README.md`, `DEVELOPMENT.md`, and ADR
  0006, but four `.claude/` statements still say a reference/capture conflict
  stops the task. Apply these in an interactive session, outside the queue:
  - `.claude/agents/task-tester.md:29` — replace "If the reference and a
    capture conflict, stop and report it. Do not choose." with: "The ODBC
    reference decides behavior and SQLSTATEs; a capture is the oracle only
    where the reference is silent or explicitly driver-defined. If a capture
    contradicts the reference, record the deviation in `docs/deferred.md` and
    proceed (an explicit `PENDING_REPLAY` entry, never the host expectation);
    escalate only when the reference is genuinely ambiguous."
  - `.claude/agents/task-architect.md:29` — replace "If the tester reports a
    reference/capture conflict, set `status: blocked` and stop; do not choose."
    with: "If the tester records a reference/capture deviation, keep it in
    `docs/deferred.md`; block only when the reference is genuinely ambiguous."
  - `.claude/agents/task-reviewer.md:16-18` — keep the independent fetch and
    add: "The reference decides behavior and SQLSTATEs; a contradicting
    capture is a documented deviation, not the expectation."
  - `.claude/skills/odbc-test-author/SKILL.md:21-28` — replace "captures are
    the concrete test oracle ... escalate to the user" with the same rule: the
    reference decides; a capture is the oracle only where the reference is
    silent or driver-defined; a contradiction is a documented deviation and
    may be an explicit `PENDING_REPLAY` entry; record and proceed, escalating
    only on genuine ambiguity.
  - `.claude/agents/task-coder.md:27` ("If a captured expectation looks wrong,
    stop and escalate.") should point at the same rule if it covers reference
    conflicts.
  - `.claude/rules/odbc-behavior.md` has no matching statement; no change.
- Expected: the decision of 2026-12-06 — the ODBC reference is authoritative;
  SQL Server captures are the oracle only where the reference is silent or
  driver-defined.
- Needed: apply the edits above before `7-spec-precedence-audit` and the
  `7-spec-fix-*` tasks rely on the new rule.

## Samples

### 2026-12-16 — Sample cursors retain the whole result, not one page — open
- Found by: task-coder, while phase-10 wire evolution (Part 5).
- Observed: `samples/rust-sample/src/model/row_cursor.rs` (and the C# and Java
  cursors) hold the full `Vec<DataRow>` the backend built and clone one page
  out of it, so a sample's peak still includes every row of every open cursor.
  The host-side `Cursor::finish` does release its buffered page (implemented in
  this phase).
- Expected: `docs/test-specs/phase-10/wire-evolution.md` Part 5 asks the
  samples to keep at most one page (or a bounded lookahead) and re-fetch the
  next page from the backend.
- Needed: a backend page-provider seam per sample, so the cursor owns a query
  handle instead of the rows. Deferred because it changes the sample backend
  interface and its tests, and the fixture result sets are six rows; the host
  behavior and the query-tier rows are unaffected.

### 2026-12-16 — No 200 KB LONGVARCHAR query case for the Part 2 cross-impl tier — open
- Found by: task-coder, while phase-10 wire evolution (Part 2).
- Observed: the fixture commit `bdeb9e2a` adds no `test-data/expected`
  query case with a large `LONGVARCHAR` value, so the Part 2 cross-impl row
  ("three samples run the query tier with a 200 KB `LONGVARCHAR` case") cannot
  run; the byte-bounded page and streaming behavior are proven by the perf P9
  LOB phase and the SDK conformance tiers instead.
- Expected: a tester-authored query case (200,000-byte `LONGVARCHAR`, streamed
  by all three samples) added by a new fixture commit.
- Needed: tester fixture revision; the coder does not edit the baseline.

## Data-source authentication (Phase 8)

The v1 implementation landed in Phase 8 (ADR 0009; `sdk/src/odbc/auth.rs`,
`sdk/src/oauth/`, and the connect wiring). The entries below are the remaining
v1 limitations and follow-ups, not unimplemented Phase 8 slices.

### 2026-12-17 — Sidecar-authoritative OAuth2 provider configuration — implemented (`3fdd0ef6`)
- Found by: owner decision (2026-12-17), reconciling
  `docs/security/agreed-findings.md` G6-2 and G6-3 (10-secrets-auth Part 2)
- Observed: the host merged connection-string/DSN OAuth2 provider keys over
  sidecar `AuthConfigResponse.oauth2` metadata, so an application could
  override the admin-configured endpoints, discovery URL, scope, client id,
  flow, client auth, redirect URI, and timeouts. The sidecar-chosen endpoints
  and discovery URL were also an SSRF surface (G6-3), and
  `token_response_fields` allowed a slot to reuse another slot's reserved
  RFC 6749 default name (G6-2).
- Expected: the sidecar is the admin-configured source of truth for OAuth2
  provider and client configuration. Connection-string/DSN provider keys
  (`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
  `OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
  `OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
  `OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`)
  are `IM001` by presence, before inference, `auth_config`, or `connect`.
  Secrets (`OAuth2ClientSecret`, literal access/refresh tokens) and
  `OAuth2Proxy` stay host-side. Additive `OAuth2Provider` fields 10-14
  (`default_flow`, `client_auth`, `redirect_uri`, `http_timeout_ms`,
  `interactive_timeout_ms`) and the `OAUTH2_FLOW_DEVICE_CODE`/`OAuth2ClientAuth`
  enum additions are gated by `supports_auth_config` with no version bump.
  OAuth2 requires both `supports_auth_material` and `supports_auth_config`;
  empty `methods` or an absent provider for OAuth2 is `IM001`; every provided
  provider value is validated fail-closed as `IM001`; `token_response_fields`
  adds the reserved cross-name check (G6-2 resolved); discovery uses the
  provider `discovery_url` else `issuer`; G6-3 is accepted by design under the
  sidecar-authoritative decision.
- Needed: the docs-only task `8-oauth-sidecar-config` amended ADR 0009
  decisions 1, 2, 4-6, 8, 10, 12, `oauth-flows.md`, `auth-wire.md`, the phase-8
  README, `docs/sidecar-guide.md` §5, and `docs/security/agreed-findings.md`.
  The lane-1 task `3fdd0ef6` implemented it, including the reserved cross-name
  check in `TokenResponseFields::validate`; no capture deviation and no
  baseline change. The accepted residual for G6-3 is recorded in ADR 0009
  decision 4.

### 2026-12-10 — Auth-config deadline reports `HYT00`, frozen spec says `08001` — resolved (deviation)
- Found by: task-reviewer on lane-1 task `8-auth-bare-value-impl`, folded in
  by task `8-auth-docs-reconcile`
- Observed: the mock's `auth-config-hang` mode drives the auth-config exchange
  past `SQL_ATTR_LOGIN_TIMEOUT`. `test-harness/tests/auth_wire.rs::auth_config_expiry_is_hyt00`
  asserts `SQL_ERROR`/`HYT00`; `docs/test-specs/phase-8/auth-wire.md` names
  `auth_config_transport_failure_is_08001`, and ADR 0009 decision 8 lists an
  auth-config exchange transport failure as `08001`.
- Expected: a deadline is a timeout, so the reference's timeout state (`HYT00`
  for the login-timeout source; `HYT01` is the connection-timeout source) wins
  over the frozen spec's generic transport-failure wording. A genuine
  transport failure before/after the deadline remains `08001`.
- Needed: correct the frozen spec's case name and expected state, and the ADR
  decision-8 row, when next touched; no code change. The behavior is
  reference-aligned.
- Resolved (2026-12-11, task `8-auth-deadline-sqlstate`): the phase-8 spec now
  names `auth_config_expiry_is_hyt00` and
  `auth_config_expiry_reports_hyt00_via_diag_rec` with `HYT00`, and ADR 0009
  decision 8 lists login-timeout expiry as `HYT00` alongside the genuine
  transport failure's `08001`. No code change.

### 2026-12-09 — Sidecar-driven OAuth2 discovery — resolved (2026-12-10, task `8-oauth-sidecar-discovery`)
- Found by: architect, task `8-oauth-sidecar-discovery-contract`
- Observed: the landed auth-config exchange carries `issuer`, full endpoints,
  `default_scope`, and `default_client_id`, but has no `discovery_url` or
  `device_authorization_endpoint`, and the host has no explicit
  `OAuth2DiscoveryUrl` key. The `SQLDriverConnect` echo returns an
  application-supplied OAuth2 access token, refresh token, or client secret
  unchanged.
- Expected: ADR 0009 decisions 4, 6, and 9 and
  `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze
  `OAuth2Provider.discovery_url` (field 7) and
  `device_authorization_endpoint` (field 8), the explicit
  `OAuth2DiscoveryUrl` key, the explicit-then-sidecar precedence, exact-URL
  fetching, issuer matching, the `IM001`/`HY000`/`08001` mapping, the discovery
  cache key (normalized supplied issuer when known, else the discovery URL),
  and echo redaction of `OAuth2AccessToken`, `OAuth2RefreshToken`, and
  `OAuth2ClientSecret` to `***`. `PWD` is unchanged. There is no wire version
  bump; the new fields are optional and gated by `supports_auth_config`.
- Needed: the lane-1 task `8-oauth-sidecar-discovery` implements the proto
  fields, key parsing, precedence, cache key, and redaction; no further design
  work.
- Resolved (2026-12-10, task `8-oauth-sidecar-discovery`): the proto fields 7-8,
  the explicit `OAuth2DiscoveryUrl` key, the explicit-then-sidecar precedence,
  exact-URL fetching, issuer matching, the discovery cache key, and the echo
  redaction landed. `8-auth-abi-coverage-sidecar-discovery` added ABI cases for
  sidecar discovery precedence, the non-https `IM001` (naming
  `OAuth2DiscoveryUrl`), a full sidecar provider config, and echo redaction.
- Superseded (2026-12-17, `8-oauth-sidecar-config`): the explicit
  `OAuth2DiscoveryUrl` key and explicit-then-sidecar precedence are replaced by
  sidecar-authoritative provider configuration; the key is `IM001` and the
  provider `discovery_url` wins over `issuer`.

### 2026-12-09 — Sidecar-supplied OAuth2 token-response field names — contract frozen; implemented — resolved
- Found by: architect, task `8-oauth-token-response-fields-contract`
- Observed: the host parses token responses with the fixed RFC 6749 names
  (`access_token`, `token_type`, `expires_in`, `refresh_token`, `scope`) and a
  relative-seconds `expires_in`. A host-driven IdP that renames a field or
  returns an absolute expiry cannot connect without a connector.
- Expected: ADR 0009 decisions 4 and 6 and
  `docs/test-specs/phase-8/auth-wire.md` and `oauth-flows.md` freeze the
  optional `OAuth2Provider.token_response_fields` map (field 9,
  `OAuth2TokenResponseFields`) with `access_token`, `token_type`,
  `expires_in`, `refresh_token`, and `scope` names, each defaulting to the
  RFC 6749 name, plus `expiry_mode` (`relative_seconds` default,
  `absolute_unix_seconds`). The map applies to every token response (code
  exchange, client credentials, refresh, and device-code poll); explicit
  connection-string values win; the sidecar fills only absent values and never
  supplies an access token, refresh token, client secret, or scope value; a
  non-empty name is 1 to 128 UTF-8 bytes with no control character; a missing
  `expires_in` keeps `expires_at = 0`; a missing `refresh_token` keeps the
  fresh/interactive fallback. No wire version bump; `PROTOCOL_VERSION` stays 1;
  the fields are gated by `supports_auth_config`.
- Resolved (2026-12-11, task `8-oauth-token-response-fields`): the proto message
  (`proto/auth.proto` field 9, `expiry_mode = 6`), the host merge and validation
  (`sdk/src/oauth/config.rs`), and the SDK conformance cases
  (`test-harness/tests/oauth_flows.rs:2849,2946`) landed. No further design
  work.

### 2026-12-07 — Vendor OAuth2 presets are not built into the host — open
- Found by: architect, while writing ADR 0009
- Observed: v1 presets are flow bundles (`oidc`, `authorization_code`,
  `client_credentials`); vendor endpoints come only from the sidecar's
  `AuthConfigResponse.oauth2` metadata (owner decision 2026-12-17: explicit
  provider keys are `IM001`). There is no host-side
  `salesforce`/`azure`/`snowflake` catalog.
- Expected: ADR 0009 decision 5; the sidecar auth-config is the only
  provider-metadata source, and a host catalog is additive.
- Needed: add vendor presets only if a sidecar cannot supply the metadata;
  they are non-secret defaults and need no wire change.

### 2026-12-07 — The OAuth2 token cache is in-memory only — resolved (2026-12-09, task `8-oauth-protected-cache-adr`)
- Found by: architect, while writing ADR 0009
- Observed: the landed v1 cache (`sdk/src/oauth/cache.rs`) is in-memory and
  process-global, partitioned by a SHA-256 key over the client identity and
  grant, with a 60-second reuse margin, single-flight, and refresh. It
  persists nothing; save-password and a protected store are not implemented
  (ADR 0005 already defers secret persistence).
- Expected: a persistent, protected cache would need a storage design and a
  threat model; v1 accepts one interactive consent per process lifetime.
- Resolved (2026-12-09, task `8-oauth-protected-cache-adr`): ADR 0009
  decision 6 (**Persistent cache (protected store)**) and
  `docs/test-specs/phase-8/oauth-token-cache.md` freeze a DPAPI per-user file
  store under `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\` as the
  second tier behind the unchanged in-memory cache. It persists only
  authorization-code and device-code entries that carry a refresh token and a
  known expiry; it never stores the client secret, `code_verifier`, `state`,
  `device_code`, or any static credential. The partition key is validated
  after decryption, entries are deleted at a 30-day cap or on `invalid_grant`,
  the directory is bounded at 64 entries, and any store failure degrades to
  the in-memory tier without failing the connect. Windows Credential Manager
  is rejected (blob size, user-visible entries, roaming) and "no persistence"
  is rejected (it forces consent every process). The
  `FLEX_ODBC_OAUTH_CACHE_ROOT` test/deployment override keeps the gate
  hermetic. Save-password and DSN secret persistence stay out under ADR 0013
  and ADR 0014.
- Needed: the lane-1 task `8-oauth-protected-cache` implements the store and
  its seam tests; no further design decision is required.
- Implemented (2026-12-10, task `8-oauth-protected-cache`): the DPAPI per-user
  file store, the persisted-field set, the partition-key validation, the
  30-day/64-entry eviction, `invalid_grant` deletion, the store-unavailable
  fallback, and the `FLEX_ODBC_OAUTH_CACHE_ROOT` override landed. The frozen
  spec's redaction clause named `DriverConfig`; the test asserts
  `OAuth2Config`, `CacheEntry`, and `CacheKey` instead (corrected in task
  `7-token-cache-redaction-spec-type`).

### 2026-12-07 — Mid-session OAuth2 token refresh is not defined — resolved (2026-12-09, task `8-oauth-refresh-contract`)
- Found by: architect, while writing ADR 0009
- Observed: the host acquires a token at connect and sends one
  `OAuth2Auth` access token. There is no message to push a refreshed token to
  the sidecar, so a token rejected after connect returns `28000` on that
  call; a new connection refreshes.
- Expected: ADR 0009 decision 6 records this as a v1 limitation.
- Resolved (2026-12-09, task `8-oauth-refresh-contract`): ADR 0009 decision 6
  (**Mid-session refresh (reactive)**) and
  `docs/test-specs/phase-8/auth-refresh-wire.md` freeze exactly one v1 path.
  The sidecar signals a rejected token with an `OperationResponse`
  `success = false` / `28000`; the host acquires a fresh token
  non-interactively from the cache or a refresh grant, sends
  `Request.refresh_auth = 37` carrying only the access token, and retries the
  operation once. The capability bit is `supports_auth_refresh = 7` in both
  hello messages and `PROTOCOL_VERSION` stays 1. A refresh-acquisition failure
  is `28000`, a sidecar `success = false` reply surfaces its own `sql_state`,
  and a transport failure is `08S01`. Proactive refresh near expiry stays out of
  v1. The lane-1 tasks `8-oauth-refresh-wire` and `8-oauth-refresh-samples`
  implement it.
- Needed: nothing.
- Implemented (2026-12-10, tasks `8-oauth-refresh-wire` and
  `8-oauth-refresh-samples`): the `28000` signal, `supports_auth_refresh`, the
  access-token-only `Request.refresh_auth = 37` / `Response.refresh_auth = 15`,
  the one-retry host path, the mock modes, and the Rust/C#/Java sample support
  landed. Proactive refresh near expiry remains out of v1.

### 2026-12-07 — OAuth2 grants beyond code+PKCE, client credentials, and device code are out of v1 — open
- Found by: architect, while writing ADR 0009
- Observed: the JWT bearer grant, token exchange, DPoP/token binding, and
  OAuth2 over mutual TLS to the data source are not part of the inference or
  acquisition surface. The device authorization grant is now implemented by
  queue task `8-oauth-device-code` (contract in ADR 0009 decisions 5-10 and
  `docs/test-specs/phase-8/oauth-device-code.md`).
- Expected: ADR 0009 decisions 1 and 5; each remaining grant adds keys and
  flow logic.
- Needed: a later ADR per remaining grant if a target data source requires
  it.

### 2026-12-09 — Device authorization grant contract frozen; implementation landed — resolved (2026-12-10, task `8-oauth-device-code`)
- Found by: architect, task `8-oauth-device-code-contract`
- Observed: RFC 8628 is frozen in ADR 0009 decisions 5-10 and
  `docs/test-specs/phase-8/oauth-device-code.md` (key surface, discovery,
  device authorization, polling with `slow_down` and expiry, token cache,
  Win32 presenter, NOPROMPT, and SQLSTATEs). `sdk/src/oauth` has no device
  flow yet.
- Expected: the contract is normative; the lane-1 follow-up
  `8-oauth-device-code` implements it without editing docs.
- Needed: close this entry when that task lands; no further design work.
- Resolved (2026-12-10, task `8-oauth-device-code`): the `device_code` preset
  and flow, `OAuth2DeviceAuthorizationEndpoint`, the Win32 presenter, polling
  with `slow_down`/expiry bounds, the `28000`/`HY000`/`HY008` mapping, and the
  cache integration landed. The frozen stderr assertion still needs the
  test-harness accessor recorded in the 2026-12-10 entry below.

### 2026-12-07 — Windows integrated and certificate data-source authentication are out of v1 — resolved (2026-12-09, task `8-auth-integrated-cert-adr`)
- Found by: architect, while writing ADR 0009
- Observed: `Trusted_Connection`/SSPI and certificate-based data-source
  authentication had no family or wire shape.
- Expected: ADR 0011 (proposed) now defines the contract for both families;
  ADR 0009 decision 1 listed only anonymous, Basic, UID-only, bearer, API key,
  and OAuth2.
- Needed: none for the design; the implementation is tracked by the
  `2026-12-09 — Windows integrated and certificate authentication contract
  proposed` entry.

### 2026-12-08 — Encrypted client secrets and protected credential storage are deferred — resolved (2026-12-11, task `8-oauth-encrypted-secrets-adr`)
- Found by: architect, while completing the Phase 8 docs pass
- Observed: `OAuth2ClientSecret` and the token values are held behind `Secret`
  and zeroized, but there is no encrypted-at-rest client-secret store and no
  Windows Credential Manager integration. A DSN persists no secret (ADR 0005).
  The OAuth2 token cache now has a DPAPI-protected persistent tier (ADR 0009
  decision 6), but it stores no client secret or DSN secret. Data-source
  certificate-store selection is a separate layer and is designed in ADR 0011
  (proposed). The host→sidecar transport is settled separately: ADR 0008
  decision 10 keeps unencrypted PEM files, no passphrase source, and no
  certificate-store selection, with issuance and rotation owned by deployment
  tooling.
- Expected: ADR 0013 decides the storage surfaces stay out of scope in v1,
  reaffirms ADR 0005 §8 (no secret in a DSN or the registry) and ADR 0008
  decision 10 (unencrypted PEM, no passphrase source), and fixes the threat
  model and the constraints a future protected store must satisfy. ADR 0009
  decision 10 now points at it.
- Needed: none for v1. A named consumer that needs unattended connect without a
  per-connect secret must open a new ADR that explicitly revises ADR 0005 §8
  and ADR 0013 decision 1; the token-cache store remains decision 6.

### 2026-12-07 — OAuth2 HTTP proxy and custom CA configuration were deferred — resolved (2026-12-09, task `8-oauth-system-trust-contract`)
- Found by: architect, while writing ADR 0009
- Observed: the OAuth2 HTTP client uses the Windows system trust store and
  system proxy, and endpoints must be https. There was no `OAuth2Proxy` or CA
  key, and the tests use the in-process `ScriptedTransport` seam instead of a
  local HTTPS server, so no test CA is installed.
- Expected: ADR 0009 decisions 5-6 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze `OAuth2Proxy` as
  `system`/`none`/explicit-`http`; external PEM trust roots
  (`OAuth2CaFile`/`OAuth2CaCert`) are not supported (the Windows system store
  is the only source) and a supplied CA key is `IM001`.
- Needed: no CA design work; the CA half is closed. Still deferred: proxy
  authentication and proxy-credential storage, an `https://` proxy, and a
  real-TLS test tier (GH-runner-only provisioned test CA installed in the
  machine Root store; the default gate stays hermetic). Do not add an
  insecure, plaintext, or skip-verify mode.

### 2026-12-09 — OAuth2 CA and proxy contract frozen — resolved (CA half superseded)
- Found by: architect, task `8-oauth-ca-proxy-contract`
- Observed: ADR 0009 decisions 5, 6, 8, and 10 and
  `docs/test-specs/phase-8/oauth-flows.md` froze PEM-only
  `OAuth2CaFile`/`OAuth2CaCert` roots that replace the Windows trust store,
  `OAuth2Proxy` as `system`/`none`/explicit, and the `IM001`/`08001` mapping.
  WinHTTP has no per-session custom-root API, so the CA contract could not be
  implemented without a validation bypass, and the task blocked.
- Expected: `8-oauth-system-trust-contract` supersedes the CA half: the
  Windows system store is the only trust source and a supplied CA key is
  `IM001`. The proxy grammar and mapping carry forward.
- Needed: no further CA design work.

### 2026-12-09 — OAuth2 proxy contract frozen; implementation pending — resolved (2026-12-10, task `8-oauth-proxy-fixture`)
- Found by: architect, task `8-oauth-system-trust-contract`
- Observed: ADR 0009 decisions 5, 6, 8, and 10 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze `OAuth2Proxy` as
  `system`/`none`/explicit-`http`, no proxy credentials, `https://` proxy
  deferred and `IM001`, and the `IM001`/`08001` mapping. `sdk/src/oauth` had no
  proxy key yet.
- Expected: the contract is normative; the lane-1 fixture and implementation
  replace the old CA fixture and implement it.
- Needed: none. `OAuth2Proxy` parsing and validation, the per-request policy
  recording, and the WinHTTP system/none/explicit-http wiring landed with the
  proxy-only fixture on the same branch. Still deferred: proxy authentication
  and credential storage, an `https://` proxy, and the GH-runner-only
  real-TLS/proxy tier.

### 2026-12-08 — The mock OIDC server is an in-process transport, not a local HTTPS server — resolved
- Found by: architect, while planning `8-oauth-host`
- Observed: the Phase-8 test contract describes a hermetic mock OIDC server
  that binds `127.0.0.1:0` over HTTPS with a test CA the harness installs and
  removes. The production `WinHttpTransport` validates against the Windows
  system trust store, so a real local HTTPS server would require mutating the
  trust store (and, for the Current User Root store, an interactive consent
  dialog), which is not viable in the hermetic gate.
- Expected: `sdk/src/oauth/http.rs` exposes a public `ScriptedTransport`
  install seam whose discovery and token mode tables cover the frozen
  `discovery-*` / token modes and record only non-secret request fields; the
  `test-harness` OAuth2 tests drive it in-process. It satisfies the
  "no real network" determinism rule without a certificate store change.
- Needed: none. The landed `ScriptedTransport` seam in `sdk/src/oauth/http.rs`
  covers the frozen discovery and token modes, records only non-secret request
  fields, and the `test-harness/tests/oauth_flows.rs` tier drives it
  in-process. If a test ever needs real TLS through `WinHttpTransport`, add a
  GH-runner-only tier that provisions a test CA explicitly; the default gate
  stays hermetic.

### 2026-12-07 — OIDC discovery metadata TTL — resolved (2026-12-10, task `8-oauth-discovery-ttl`)
- Found by: architect, while writing ADR 0009
- Observed: ADR 0009 decision 6 cached discovery metadata per issuer for the
  process lifetime; a changed endpoint needed a new process.
- Expected: ADR 0009 decision 6 (**Discovery cache**) and
  `docs/test-specs/phase-8/oauth-flows.md` §2 plus the Discovery unit and SDK
  conformance tables freeze a fixed five-minute TTL measured from fetch
  completion, single-flight per normalized issuer, an expiry re-fetch whose
  failure surfaces the ordinary discovery mapping and discards the stale
  entry, and a best-effort token-failure re-fetch that keeps the previous
  metadata and does not replace the original `08001`.
- Needed: implement it in `8-oauth-discovery-ttl`
  (`sdk/src/oauth/discovery.rs`, `config.rs`, `test-harness/tests/oauth_flows.rs`);
  no wire message and no new SQLSTATE.
- Resolved (2026-12-10, task `8-oauth-discovery-ttl`): the five-minute TTL
  measured from fetch completion, per-issuer single-flight, the expiry re-fetch
  (with the ordinary discovery mapping on failure), and the token-failure
  re-fetch that keeps the previous metadata landed in `sdk/src/oauth/` with the
  clock seam and SDK-conformance tests.

### 2026-12-07 — Cancel-during-connect for interactive consent — resolved (2026-12-10, task `8-auth-cancel-connect`)
- Found by: architect, while writing ADR 0009
- Observed: the consent wait is bounded by `OAuth2InteractiveTimeoutMs`; there
  is no `SQLCancelHandle(SQL_HANDLE_DBC, ...)` path to abort it. `SQLCancel`
  takes a statement handle, and connect has no statement. The reference permits
  the another-thread connection-handle cancel without asynchronous execution.
- Expected: ADR 0009 decisions 7 and 11 and
  `docs/test-specs/phase-8/cancel-connect.md` freeze the contract: a winning
  cancel returns the original connect `SQL_ERROR`/`HY008`, the cancel is an
  advisory `SQL_SUCCESS` with no diagnostic, the host-side consent wait needs
  no sidecar frame, and a cancelled connect leaves the DBC allocated and
  disconnected.
- Needed: the lane-1 follow-up `8-auth-cancel-connect` implements it without
  editing docs. Close this entry when that task lands.
- Resolved (2026-12-10, task `8-auth-cancel-connect`): the another-thread
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` path wakes the host-side consent and
  token-acquisition wait, the original connect returns `HY008`, the cancel is
  an advisory `SQL_SUCCESS` with no diagnostic, and the DBC stays allocated
  and disconnected. The sidecar round-trip window keeps the ADR 0002
  `supports_cancel` rule, and `NOPROMPT`/`SQLConnect` are unchanged.

### 2026-12-09 — Cancel-during-connect contract frozen; implementation landed — resolved (2026-12-10, task `8-auth-cancel-connect`)
- Found by: architect, task `8-auth-cancel-connect-contract`
- Observed: ADR 0009 decision 11 and
  `docs/test-specs/phase-8/cancel-connect.md` freeze
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during `SQLConnect`/`SQLDriverConnect`:
  the another-thread reference path, `HY008` on the original call, the advisory
  race (a connect that finishes first keeps its result), the host-local
  consent/token-acquisition window, the `HYC00` capability rule for an
  in-flight sidecar round trip, `NOPROMPT`/`SQLConnect` behavior, sidecar
  connection fate, and thread safety. The host exports `SQLCancelHandle` and
  has the statement and connection-target paths (ADR 0002); the connect's
  host-side consent wait is not yet wakeable.
- Expected: the contract is normative; the lane-1 follow-up
  `8-auth-cancel-connect` implements it without editing docs. No proto
  message, export, or `PROTOCOL_VERSION` change.
- Needed: close this entry when that task lands; no further design work.
- Resolved (2026-12-10, task `8-auth-cancel-connect`): implemented as frozen;
  the SDK-conformance cases and the unit tests cover the winning cancel, the
  advisory race, the sidecar round-trip window, and the no-prompt families.

### 2026-12-08 — Custom-scheme OAuth2 redirect URIs are deferred — resolved (2026-12-10, task `8-oauth-custom-scheme`)
- Found by: architect, while completing the Phase 8 docs pass
- Observed: the interactive authorization-code flow accepted only `http`
  loopback redirect URIs (`127.0.0.1`, `[::1]`, or `localhost`, no query or
  fragment, path defaulting to `/callback`). A custom application scheme and
  its app-registered protocol handler were not implemented.
- Expected: ADR 0009 decision 12 and
  `docs/test-specs/phase-8/oauth-flows.md` freeze the private-use URI scheme
  grammar (`scheme:/path`; the `scheme://` authority form is `IM001`), the
  per-user `HKCU\Software\Classes` registration at DSN setup with no elevation,
  the one-shot named-pipe callback, the fail-closed behavior when another
  application owns or steals the scheme, and the `IM001`/`HY000`/`HY008`/`28000`
  mapping. The loopback default is unchanged.
- Needed: the lane-1 task `8-oauth-custom-scheme` implements it; no further
  design work.
- Resolved (2026-12-10, task `8-oauth-custom-scheme`): the `scheme:/path`
  grammar, the per-user `HKCU\Software\Classes` registration at DSN setup, the
  one-shot named-pipe callback through the `flex-odbc-oauth-callback` helper,
  the fail-closed behavior, and the `IM001`/`HY000`/`HY008`/`28000` mapping
  landed. The conformance job builds the callback helper before the harness
  tier runs.
- Superseded (2026-12-17, task `8-remove-oauth-custom-scheme`): the owner
  decision makes desktop loopback the only supported OAuth2 redirect.
  Custom-scheme redirects, the per-user registration, the callback helper, and
  the named pipe are removed; a custom-scheme `OAuth2RedirectUri` is `IM001`
  for the authorization-code flow. ADR 0009 decision 12 is superseded and
  removed.

### 2026-12-07 — Data-source authorization policy and audit are sidecar-owned — resolved (2026-12-11, task `7-grpc-authorization-policy`)
- Found by: architect, while writing ADR 0009
- Observed: the host authenticates the sidecar to the data source; which
  principal may use which DSN, and audit shipping, remain the sidecar
  deployment's responsibility (ADR 0007 decision 4 already defers the gRPC
  equivalent).
- Expected: ADR 0009 decision 10.
- Needed: a server-side authorization and audit design, not a host change.
- Resolved: ADR 0007 §4a and `docs/sidecar-guide.md` §5a freeze the server-SDK
  decision point. The policy sees the listener identity (method and principal),
  the operation, the connection/statement ids, and the connection string for
  `connect`; a deny answers the ordinary reply shape with SQLSTATE `42000`;
  lifecycle, teardown, and cancel are exempt; every decision is audited to
  stderr without tokens, credentials, or the connection string. Rust, C#, and
  Java implement and test allow, deny, unauthenticated, exempt, no-policy, and
  panic cases. The host is unchanged and never authorizes. Remote audit-log
  shipping stays operator-owned, and per-certificate caller identity beyond
  the listener principal is not adopted in v1.

### 2026-12-07 — `.claude/rules/wire-protocol.md` does not name the auth entries — resolved (2026-12-09 closeout)
- Found by: architect, while writing ADR 0009
- Observed: the path-scoped wire rule lists the envelope entries and says the
  host sends every entry today; it does not mention `auth_config`,
  `ConnectRequest.auth`, or the two hello capability bits. The harness guards
  writes under `.claude/`.
- Expected: the rule should name `Request.auth_config = 35` /
  `Response.auth_config = 14`, `ConnectRequest.auth = 3`, and
  `supports_auth_material`/`supports_auth_config`, and say the host sends the
  exchange and the material only when the sidecar advertises the capability.
- Needed: apply when writes under `.claude/` are permitted; no code change.

### 2026-12-07 — The auth sentinel test cannot assert the mock sidecar's stderr — retired (obsolete; 2026-12-10, task `8-auth-docs-reconcile`)
- Found by: reviewer, while reviewing `8-auth-wire-static`
- Observed: `secrets_never_appear_in_the_mock_report_or_diagnostics` asserts
  the report and diagnostics but not the sidecar's stderr, which the frozen
  contract names. The SDK spawned the sidecar with inherited stderr
  (`sdk/src/supervisor.rs`) and exposed no redirection seam; the mock writes
  only framing/decode errors, never auth material.
- Expected: the sentinel is absent from stderr by construction; asserting it
  needs a capture seam the harness does not have.
- Retired (2026-12-10, task `8-auth-docs-reconcile`): the gRPC-only host does
  not spawn or supervise the sidecar (ADR 0007), so the SDK has no
  `sdk/src/supervisor.rs` and no stderr of its own to redirect; this entry's
  premise no longer holds. The test harness spawns each sidecar; the
  remaining test-only accessor gap is recorded in the 2026-12-10 entry below.
- Needed: none for the host; see the new entry.

### 2026-12-10 — Auth sentinel stderr assertions lack a harness accessor — resolved (2026-12-11, task `8-auth-sentinel-stderr-accessor`)
- Found by: odbc-device-code reviewer (lane-1 deviation), folded in by task
  `8-auth-docs-reconcile`
- Observed: the frozen phase-8 specs name sidecar stderr as an observable for
  `secrets_never_appear_in_the_mock_report_or_diagnostics`,
  `refresh_token_is_never_in_the_mock_report_or_diagnostics`, and
  `device_flow_values_never_appear_in_the_mock_report_diagnostics_or_stderr`.
  The test harness spawns the sidecar but exposes no stderr accessor, so those
  cases assert the mock report and diagnostics only. The sidecars write no auth
  material to stderr by construction.
- Expected: the sentinel absent from stderr, asserted by the frozen cases.
- Needed: add a test-harness stderr-capture accessor (or a mock-side redirect)
  in a test-infrastructure change; no production change.
- Resolved: `GrpcForwarder` now appends every child's stderr to one shared
  bounded tail (`STDERR_TAIL_CAP`, 64 KiB, oldest whole lines evicted), exposed
  as `stderr_tail()` through `DriverConfigFixture` and `SidecarConfig`. The
  three frozen cases assert the sentinel absent from the captured tail and
  keep their report and diagnostic assertions; a `grpc listening on` positive
  control proves the capture is live. Test infrastructure only.

## Setup engine

### 2026-12-07 — `ES_NUMBER` still permits pasted non-digits and blocks a leading minus — resolved (2026-12-10, task `6-setup-numeric-input`)
- Found by: coder, while implementing `6-setup-dialog-property-controls`
- Observed: a numeric property renders as an `EDIT` with `ES_NUMBER`. Win32
  still permits pasting non-digits into that control, and `ES_NUMBER` blocks a
  leading minus, so a schema with a negative `min` cannot be entered as a
  negative value.
- Expected: `engine::validate_values` remains the authority for numeric input;
  a pasted or otherwise out-of-range value is rejected on submit with the
  matching `ProblemKind`, so the dialog never persists an invalid number.
- Resolved: the `Int` control drops `ES_NUMBER` and renders as a plain `EDIT`
  (`WS_BORDER | ES_AUTOHSCROLL`), so a leading minus can be typed. No
  `EN_CHANGE` handler or edit subclass is added; submit-time
  `engine::validate_values` stays the sole authority (`InvalidType` for a
  pasted non-integer, `OutOfBounds` outside a negative `min`/`max`), and
  `DialogModel::try_submit` returns `None` before the write path. Unit tests
  pin the style and the accept/reject cases. Landed in #345 (commit 124159e).

### 2026-12-07 — A schema-valid secret enum renders as an unmasked dropdown — resolved (2026-12-10, task `6-setup-secret-enum`)
- Found by: coder, while implementing `6-setup-dialog-property-controls`
- Observed: an `enum` property with `"secret": true` is accepted by schema
  validation but maps to the Enum branch of `control_kind`, so it renders as a
  `CBS_DROPDOWNLIST` combo box with its selected value visible.
- Expected: the frozen control-mapping precedence puts the Enum branch ahead of
  `secret`; the value is a choice from a declared closed list, not free text.
- Resolved: schema validation now rejects `secret` on `enum` properties with
  `SchemaError::SecretNotAllowed`, matching the existing Int/Bool precedent; a
  `CBS_DROPDOWNLIST` cannot mask its selection, so a masked closed-list control
  would have to be invented. The `control_kind` precedence is preserved because
  validation prevents the contradictory Enum-plus-secret shape from ever
  reaching it.

### 2026-12-07 — SQLPostInstallerError: Learn page says RETCODE, SDK header declares BOOL — resolved (G7 corrected)
- Found by: tester, while authoring `6-setup-installer-bool`
- Observed: the Microsoft Learn page shows `RETCODE SQLPostInstallerError(DWORD,
  LPSTR)` and Returns "SQL_SUCCESS or SQL_ERROR", while
  `docs/architecture/design-review.md` G7 and the task record claimed the SDK
  `odbcinst.h` declares `BOOL SQLPostInstallerError(DWORD, LPSTR)` (TRUE
  non-zero, FALSE 0). A direct probe of the installed 64-bit `odbccp32.dll`
  through the real setup DLL settled it: code 5 returns `0` and code 24 returns
  `65535` (`0xFFFF`), i.e. `-1` as a 16-bit return. The BOOL retry-on-0 change
  regressed the ABI test `invalid_request_posts_an_installer_error`
  (`left: 1, right: 5`).
- Expected: the function is a 16-bit `RETCODE` (`SQL_SUCCESS` 0, `SQL_ERROR`
  -1); the existing `i16` + `result < 0` retry is correct and reachable. The
  reference page's `RETCODE` wording is right and design-review G7's BOOL
  premise is corrected.
- Needed: none. Task `6-setup-installer-bool` keeps `i16`/`< 0`, adds hermetic
  retry tests, and corrects the comments; see
  `docs/test-specs/phase-6/setup-installer-bool.md`.

### 2026-12-06 — PROMPT with a null HWND: capture HY024 vs reference HY092 — resolved (deviation)
- Found by: tester, while authoring `6-setup-prompt-modes`
- Observed: the installed 64-bit Windows Driver Manager returns
  `SQL_ERROR`/`HY024` ("[Microsoft][ODBC Driver Manager] Invalid argument
  value") for `SQLDriverConnect` with `SQL_DRIVER_PROMPT` and a null
  `WindowHandle`, reproducing with a complete and a DRIVER-only string. The
  SQLDriverConnect reference documents `HY092` for that case.
- Expected: `HY092` is a (DM) check that never reaches the driver, and the
  reference is authoritative over the capture, so the capture is not a host
  expectation. The `driver_connect_prompt_null_window` baseline scenario is
  dropped. Flex's driver-side rule is unchanged: a null `WindowHandle` in any
  non-NOPROMPT mode is `SQL_ERROR`/`IM008` (ADR 0005 §7), covered by host
  tests (`driver_connect_prompt_null_window_im008` and siblings).
- Needed: none. The scenario is dropped and the reference governs; no driver
  behavior change. Cite task `6-setup-prompt-modes`.

### 2026-12-07 — Setup dialog Test button and the opt-in DM smoke are implemented — resolved
- Found by: architect, while implementing `6-setup-test-button`
- Observed: the generic dialog now has an inline Test (one environment ->
  connect `NOPROMPT` -> free, freeing the DBC then the ENV on success, a
  connect failure, and a discovery/spawn failure), every provider request the
  host sends carries `flags.test = true`, and `scripts/test-dm.ps1` is the
  opt-in 64-bit `odbcad32.exe` smoke.
- Expected: ADR 0005 §4 and `docs/setup-dialog-plan.md` phase 4; Test spawns
  and reaps exactly one child, an invalid value spawns nothing, and opening
  the dialog spawns no sidecar.
- Needed: none for the contract. The `test-dm.ps1` human add/Test/remove smoke
  was not run in this task because it opens an interactive window; run it on a
  provisioned 64-bit machine. Database/schema enumeration was tracked
  separately (the 2026-12-05 entry, resolved 2026-12-15).

### 2026-12-08 — Two DSN-seeding Fixture structs restore a deleted ODBC.INI root — resolved (2026-12-09, task `6-setup-fixture-drop-order`)
- Found by: reviewer, while reviewing `6-test-isolation-odbc-ini`
- Observed: `test-harness/tests/setup_config_dsn.rs::Fixture` declares `_config`
  before `_root_guard`, and
  `test-harness/tests/connection_driver_connect_prompt.rs::Fixture` declares
  `sidecar` before `_root_guard`. Rust drops struct fields in declaration order,
  so the shared `DriverConfigFixture` restores the prior
  `FLEX_ODBC_ODBCINI_ROOT` first, and `_root_guard` then restores the fixture's
  now-deleted `...-ini` root. The process variable is left pointing at a deleted
  key after the fixture drops. No test observes it today because every
  ODBC.INI reader either holds a live fixture or sets its own root.
- Expected: a fixture restores the environment to its value from before the
  fixture, never to a deleted intermediate root.
- Needed: none. `_root_guard` is declared before `_config` and `sidecar` in the
  two structs, the spec's "must not change" note now freezes that order, and
  `dropping_the_fixture_restores_the_odbc_ini_root` in each file asserts the
  prior `FLEX_ODBC_ODBCINI_ROOT` value is restored after the fixture drops.

### 2026-12-06 — Direct-FFI and conformance connect tests read the real ODBC.INI — resolved
- Found by: coder, while implementing `6-setup-dsn-resolution`
- Observed: `sdk/abi-tests/tests/exports.rs` and the mock-conformance tests
  connect with `DSN=mock`, `DSN=café`, `DSN=😀`, and `DSN={a;b}}}` and assert
  the echoed string. With connect-time DSN resolution, each connect now reads
  HKCU/HKLM ODBC.INI; a developer machine with a user DSN of one of those names
  would resolve it and fail the raw-echo assertion. CI and a clean registry are
  green.
- Expected: direct-FFI tests are hermetic and never observe machine state.
- Needed: set `FLEX_ODBC_ODBCINI_ROOT` to a fresh empty root in the shared
  ABI/mock fixture, in a test-only PR. Low; no driver behavior change.
- Status (2026-12-08): the `FLEX_ODBC_CONFIG` half is resolved by
  `5-config-registry-only`, which replaced the file seam with the
  `FLEX_ODBC_ODBCINST_ROOT` registry fixture. The `FLEX_ODBC_ODBCINI_ROOT` half
  is resolved by `6-test-isolation-odbc-ini` (branch
  `feat/test-isolation-odbc-ini`): `DriverConfigFixture` now sets
  `FLEX_ODBC_ODBCINI_ROOT` to a fresh empty `HKCU` root and deletes it on drop.

### 2026-12-06 — Explicit DRIVER with DSN: reference says no system-information lookup — resolved
- Found by: reviewer, while reviewing `6-setup-dsn-resolution`
- Observed: `setup_engine::dsn::complete_connection_string` merges the DSN entry even
  when the application supplies an explicit `DRIVER`, with the explicit
  `DRIVER` winning. The SQLDriverConnect reference's Driver Guidelines say:
  "If the connection string contains the DRIVER keyword, the driver cannot
  retrieve information about the data source from the system information."
- Expected: ADR 0005 §6 asks the host to resolve and merge `DSN=` at connect,
  and §9 says a connection uses "the `DRIVER` keyword or the resolved DSN's
  `Driver=` value"; the phase-6 spec freezes explicit values winning and the
  DSN filling the gaps.
- Resolved: `6-setup-explicit-driver-dsn` (queue decision). The driver-side
  Driver Guidelines govern. A `DRIVER` keyword present in the application
  connection string (ASCII case-insensitive, any position relative to `DSN`)
  suppresses the ODBC.INI lookup entirely: no DSN values merge, no DSN-driven
  prefill, and the raw input is forwarded and echoed unchanged. A
  schema-required value supplied only by the DSN is missing. `SQLConnect` has
  no `DRIVER` keyword and keeps merging. The reference's Comments line "If the
  DSN and DRIVER keywords are included in the same connection string, the
  Driver Manager and the driver use whichever keyword appears first" is in
  tension with the Driver Guidelines; the fixture records the tension and
  follows the Driver Guidelines. Not captured (not headlessly observable);
  host tests are frozen in `docs/test-specs/phase-6/connect-dsn-resolution.md`
  §G-§H.

### 2026-12-06 — Two connection-string `quote_value` implementations — resolved
- Found by: coder, while implementing `6-setup-schema-dsn`
- Observed: `sdk/src/setup_engine/dsn.rs` adds `quote_value` with the same
  brace/`}}` rule as the existing `sdk/src/odbc/ffi/strings.rs::quote_value`;
  the slice was kept to new files so it did not edit a shared ODBC module.
- Expected: one quoting rule for connection-string rendering.
- Resolved: `6-setup-dsn-resolution` widens the rule to the reference grammar's
  full brace set and makes `odbc::ffi::strings::quote_value` delegate to
  `setup_engine::dsn::quote_value`, with the FFI-helper test pinning it.

### 2026-12-06 — Non-null `HWND` confirmation and the generic dialog are not implemented — resolved
- Found by: coder, while implementing `6-setup-configdsn-headless`
- Observed: `ConfigDSN`/`ConfigDSNW` reject a non-null `HWND` with
  `ODBC_ERROR_REQUEST_FAILED`; there is no overwrite/remove confirmation and no
  masked-secret dialog.
- Expected: ADR 0005 §8 and `docs/setup-dialog-plan.md` phase 2.
- Resolved: `6-setup-configdsn-dialog` adds the schema-driven dialog model and
  Win32 adapter, provider precedence for add/configure with the decimal `HWND`,
  the host-owned overwrite/remove confirmations, and the headless
  `config_dsn_with` seam. The `.claude/rules` staleness item remains open until
  writes under `.claude/` are permitted.

### 2026-12-06 — ConfigDSN add dialog: reference says the passed DSN is read-only, ADR 0005 §5 says editable — resolved
- Found by: reviewer, while reviewing `6-setup-configdsn-dialog`
- Observed: `ConfigDSN` requires `DSN=` in `lpszAttributes` for every request,
  and the phase-2b `DialogModel` makes the Add name field editable per ADR 0005
  §5 ("DSN add | editable, validated"). A dialog or the stub provider can also
  return a different DSN, which the engine uses for Add. The ConfigDSN
  reference's "Adding a Data Source" section says: "If ConfigDSN displays a
  dialog box, it must display any connection information passed to it in
  lpszAttributes. In particular, if a data source name was passed to it,
  ConfigDSN displays that name but does not allow the user to change it."
- Expected: resolve the reference against ADR 0005 §5; no capture exercises it.
- Resolved: `6-setup-configdsn-add-readonly`. ADR 0005 §5 recorded no
  deliberate deviation, so the reference wins: an Add that supplies a DSN shows
  it read-only (the dialog plan's `name_field` is `ReadOnly`), an Add with no
  DSN keeps the editable name so the generic dialog can collect it, and the
  engine pins the final Add name to the supplied DSN so a dialog or provider
  cannot rename it. ADR 0005 §5, the phase-2b spec, and the dialog model are
  changed together.

### 2026-12-08 — ConfigDSN name-field rules beyond the Add-name task — resolved
- Found by: reviewer, while reviewing `6-setup-configdsn-add-readonly`
- Observed: (1) Configure keeps the name read-only and ignores a submitted
  name (ADR 0005 §5), while the ConfigDSN reference's "Modifying a Data Source"
  section describes changing the name (remove the old DSN, then add the new
  one). (2) An Add with a non-null `HWND` and a blank-only `DSN=` is normalized
  to "no name" and opens the editable dialog, while the reference says a passed
  DSN must pass `SQLValidDSN` (blank-only is invalid).
- Expected: the ConfigDSN reference.
- Resolved: the dialog sets a DSN's name when the source is created; it does
  not rename an existing source. The ConfigDSN `lpszAttributes` rule displays a
  supplied name without allowing the user to change it, and the "Modifying a
  Data Source" section describes renaming as the caller removing the old DSN
  and adding the new one, not as a dialog edit. Configure therefore keeps the
  name read-only; a caller that wants a rename does remove-then-add. This is
  recorded because the reference describes renaming only in that caller-side
  form. A supplied blank-only `DSN` is invalid (`ODBC_ERROR_INVALID_DSN`), not
  "no name", because a caller that sent `DSN=` meant to name a source. A
  connect prompt displays a supplied name read-only and omits the row when no
  name was supplied; it never edits a name.
- Also resolved in the same change: the setup schema no longer declares a
  `Description` property. The DSN description shown in `[ODBC Data Sources]`
  is registry metadata, and a same-named property persisted a conflicting
  second description under the DSN key.

### 2026-12-06 — DSN names accept characters `SQLValidDSN` rejects — resolved
- Found by: reviewer, while reviewing `6-setup-odbcini-config`
- Observed: `setup_engine::dsn::validate_dsn_name` rejects empty, blank-only,
  leading-blank, backslash, and over-length names, but accepts `[]{}(),;?*=!@`,
  which the ConfigDSN page's `SQLValidDSN` text rejects. The phase-1a fixture
  froze the accepted set.
- Expected: the ConfigDSN reference on `lpszAttributes` and `SQLValidDSN`.
- Resolved: `6-setup-configdsn-headless` extends the helper with
  `DsnError::InvalidCharacter` in the frozen check order, so the ConfigDSN
  character set is rejected. The name rule stays limited to the DSN name;
  schema-typed values may contain commas and semicolons.

### 2026-12-06 — `SQLWriteDSNToIni` `Default` DSN special case is not modeled — resolved
- Found by: reviewer, while reviewing `6-setup-odbcini-config`
- Observed: the SQLWriteDSNToIni reference also creates the default driver
  specification section when the data source name is `Default`;
  `OdbcIni::write_dsn` writes only the `<DSN>` section and the
  `[ODBC Data Sources]` entry.
- Expected: the SQLWriteDSNToIni reference.
- Resolved: `6-setup-dsn-ini-overrides`. `OdbcIni::write_dsn` writes the
  `Default` section with `Driver` and its values like any data source, but the
  reserved name is not listed in `[ODBC Data Sources]` and a stale listing is
  removed (Default Subkey: "it is not listed as a value under the ODBC Data
  Sources subkey"). The driver-side `DSN=DEFAULT` lookup already resolves the
  section through the ordinary `OdbcIni::resolve` path. Spec:
  `docs/test-specs/phase-6/setup-default-dsn.md`.

### 2026-12-06 — Engine `run` does not assert the HWND handoff end to end — resolved
- Found by: reviewer, while reviewing `6-setup-engine-core`
- Observed: `SetupEngine::provider_request` unit-tests a non-empty `hwnd`, and
  `run` passes `RunOptions::hwnd` through to it, but no test proves the
  handoff: the headless `run` unit test has no provider, and the `ok` stub
  does not observe request fields. The spec's required test 21 names "through
  `run`".
- Expected: a provider-backed assertion that a non-empty `RunOptions::hwnd`
  reaches `SetupRequest::hwnd`.
- Resolved: `6-setup-configdsn-dialog` adds the stub provider's
  `--expect-hwnd <decimal>` flag and a conformance test that configures a
  provider, calls `config_dsn_with` with a non-null `HWND`, and fails unless the
  request carries that decimal handle.

## Task queue (tooling)

### 2026-12-16 — OpenRouter model presets for the review agents — open
- Found by: scheduler, while reconciling the six external review passes.
- Observed: every agent runs on the same default preset, so a cold-read
  proposer and an ADR-anchored adjudicator share one model's priors. The
  intake showed the misses clustered in adversarial input, guard reachability,
  and FFI/Win32 lifetime, not in sampling settings.
- Expected: `docs/ai-assisted-development.md` §3.1 — three presets (`quick`,
  `standard`, `deep`) assigned by role, with reasoning effort and output cap as
  the levers; a second model family for the cold-read proposer where one is
  available.
- Needed: rerun one source review under the new presets and score accepted
  versus refuted findings against the six-ledger benchmark. The operator
  created `deepseek-quick`, `deepseek-standard`, and `deepseek-max` and mapped
  them to the `haiku`, `sonnet`, and `opus` aliases; each agent's `model:`
  frontmatter now names its alias.

### 2026-12-16 — `test-flex-odbc` stalls in `spawn_child_probe` under the parallel gate — resolved (2026-12-16, PR #736)
- Found by: task-coder, while implementing `fix-test-gate-timeout-and-reaping`
- Observed: the 4-way parallel `test.ps1` gate stalled in
  `platform::tests::spawn_child_probe` for `test-flex-odbc`
  (`cargo test -p flex-odbc`) until the new 900 s per-job bound killed it. The
  same suite passes isolated (29 s) and in `gate.ps1 -Sequential`. Pre-existing
  and unrelated to the timeout/reaping diff.
- Cause: the probe child inherited the gate job's stdin pipe, and the probe's
  file-identity check called `GetFileInformationByHandle` on it, which blocks
  in `NtQueryVolumeInformationFile` for a pipe whose peer never answers.
- Fixed: `file_identity` reports no identity for a non-disk handle, and the
  probe wait is bounded and names the probe. The launch-mode host now also
  gives a launched child a host-owned stdin pipe instead of inheriting one.

### 2026-12-16 — `test-flex-odbc-server` cancel-metric assertion flakes under the parallel gate — resolved (2026-12-16)
- Found by: task-coder, while implementing `fix-test-gate-timeout-and-reaping`
- Observed: under the 4-way parallel `test.ps1` gate, `test-flex-odbc-server`
  failed `cancel_trips_the_handler_token...` on its cancel-metric assertion; it
  passes isolated and sequentially. Pre-existing and unrelated to the
  timeout/reaping diff.
- Cause: the transport answers a cancelled call with `HY008` as soon as the
  cancel signal fires, independently of the blocking handler, so the test could
  read the metric before the handler recorded it.
- Fixed: the handler signals after it records the observation, and the test
  waits for that signal under the shared test deadline before asserting.

### 2026-12-10 — First-run CI failure history has no open reproducible defect — resolved (2026-12-10, task `7-ci-first-run-failures`)
- Found by: architect, while acting on the 2026-12-10 dev-flow analysis
- Observed: the `7-dev-flow-timing` analysis recorded 20 `checks-failed`
  events across its 107-delivery window (18.7%). The shared queue now holds 109
  task records (101 merged), where the same 20 events are 18.3% (19.8% of the
  merged deliveries). Eighteen are from 2026-12-08..09 under the pre-#304 CI
  layout and the old check-wait logic: 12 are real defects fixed by `debdad7`
  (#246), `32792eb` (#249), and `eb8251f` (#252); 3 are check-wait bugs (an
  immediate failure on an empty rollup or on a check at the completion cap)
  fixed by `db488db` (#285); and 3 are one Java-sample flake (#271) that passed
  on the same commit's rerun. The other 2 are #357's conformance-helper gap,
  fixed by `c09e1d5`. The `build-test` and legacy sample contexts are retired
  by #304 and #346. No `checks-failed` event occurs after #357; the 13 merged
  first-run passes are #361-#370, #388, #389, and #393.
- Expected: a fixes-only follow-up. The conformance callback helper was
  removed by `8-remove-oauth-custom-scheme` (owner decision 2026-12-17); the
  current gate exercises the DLL replay path that #246 missed; pending/no-rollup
  checks keep waiting under the hard cap. Nothing in the historical categories
  reproduces on the current workflow.
- Needed: no driver, wire, proto, CI-check, or baseline change. Keep the three
  sample jobs parallel and do not relax a required check. The follow-up was to
  classify the history, confirm the reproduction verdicts, and make the rate
  observable.
- Resolved: the classification table and the reproduction verdicts are in
  `docs/queue-progress.md` ("Delivery failure classification"). `-Progress`
  now prints a per-task `checks:` line and an aggregate `checks summary:` line
  that separates first-run real failures from retries and flakes by a documented
  precedence (`check-wait`, `real`, `retried`, `superseded`, `open`), pinned by
  the `delivery-checks-classification` cases in `-SelfTestTooling`. No
  workflow change was needed.

### 2026-12-10 — Rust CodeQL workflow is manual-only and unverified — resolved (2026-12-10, PR #404)
- Found by: task-coder, while implementing `7-security-scanning-ci` (Phase 7)
- Observed: `.github/workflows/codeql.yml` analyzes Rust on `windows-latest` with
  `github/codeql-action` autobuild, but it was added without a workflow run.
  The queue cannot push a branch or dispatch Actions, and the agent environment
  had no network access to the GitHub CodeQL documentation to confirm that
  Rust autobuild supports this Windows-only `cdylib`/C-ABI workspace.
- Expected: CodeQL analyzes the host crate without breaking a required check.
  The workflow is deliberately `workflow_dispatch` only, so it can never gate a
  pull request or leave a red scheduled run; a dispatch that cannot build the
  workspace stays an Actions-history failure until it is fixed or removed.
- Needed: dispatch the workflow from a session that can push/publish, read the
  autobuild log, and either fix the build command or remove the workflow. Do
  this before treating CodeQL as coverage. No driver, wire, or baseline change.
- Resolved (2026-12-10, PR #404): Rust supports only `build-mode: none`, so the
  workflow analyzes buildlessly and no longer autobuilds. It runs on pull
  requests, pushes to `main`, and weekly; the PR's own CodeQL check proved the
  analysis succeeds on `windows-latest`. It stays out of the required checks.

### 2026-12-10 — Security reviewer checklist is not wired into the reviewer agent — resolved (2026-12-11, main session)
- Found by: task-coder, while implementing `7-security-scanning-ci` (Phase 7)
- Observed: `docs/security-review.md` records the reviewer checklist (no
  secrets in logs, SQLSTATE text, or error strings; zeroize token paths; TLS
  verification never disabled; length validation before allocation;
  registry/config values untrusted), but `.claude/agents/task-reviewer.md` does
  not reference it. The queue brief forbids writes under `.claude/`, and the
  harness denies them.
- Proposal: `docs/agent-changes/reviewer-security-checklist.md` holds the exact
  `.claude/agents/task-reviewer.md` bullet and the driver-diff applicability
  map. The `docs/roadmap.md` reviewer brief now requires the five points and
  the `security:` finding line.
- Resolved (2026-12-11, main session): the five-point checklist bullet from
  `docs/agent-changes/reviewer-security-checklist.md` is in
  `.claude/agents/task-reviewer.md`. No driver or wire change.

### 2026-12-09 — Repair replay can force-push over a remote-only branch commit — resolved (2026-12-10, task `7-queue-runner-repair-safe-push`)
- Found by: reviewer, while splitting the repair push out of the agent
  (`7-queue-runner-repair-push`)
- Observed: the agent replays from the local branch tip, while the runner's
  explicit lease expects the remote tip it recorded after a fetch. When
  `origin/<branch>` was already ahead of the local branch at record time (for
  example a replay pushed by hand from another session), the cherry-pick omits
  the remote-only commit, and the lease still passes because the remote has not
  moved since; the force-push then drops that commit.
- Expected: a repair never discards a commit already on the remote branch.
  Either require the local tip to equal the recorded remote tip before repair,
  or replay from `origin/<branch>` instead of the local tip.
- Needed: a follow-up change to `scripts/queue-runner.ps1` with a self-test.
  Pre-existing — the former plain `--force-with-lease` had the same window — not
  a regression of `7-queue-runner-repair-push`. No driver or wire change.
- Resolved: `Get-RepairReplayPlan` resolves the remote tip after a fetch, records
  the reviewed subjects from it, and the brief replays `origin/main..<remote
  tip>` rather than the local tip; the leased push uses the same remote tip.
  `-SelfTestRepair` builds a throwaway repo where `origin/<branch>` is one
  commit ahead of the local branch and fails unless that remote-only subject
  survives the replay.

### 2026-12-09 — The background-shell memory reaper kills harness-managed lane runners — resolved (2026-12-11 closeout)
- Found by: scheduler, while lane 2 delivered `7-grpc-only-slice3-fixtures` and
  ran slice4's gate
- Observed: Claude Code reported critically low memory and stopped the
  harness-managed lane-2 runner and the state watchers; the lane-1 runner in a
  standalone terminal survived. Physical RAM was not exhausted (about 17 GB
  free of 48 GB); commit charge was 55.2 GB of a 66.5 GB limit, with the page
  file system-managed. Killing the lane-2 runner also killed its in-flight
  `claude -p` task architect, leaving `7-grpc-only-slice4-flip` claimed at
  `implemented` until it was manually unblocked.
- Expected: lane runners stay alive across an IDE restart and do not compete
  with the coordinator's shell for the reaper's attention.
- Needed: run each lane's runner in its own standalone pwsh or Windows Terminal
  window, started outside VS Code and outside the Claude Code session, so it is
  neither a child of the IDE terminal nor a tracked background shell. Set
  `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1` at Claude Code startup if the
  reaper fires again; free commit with unused VS Code windows, Edge, Docker's
  WSL VM, or idle agent sessions; serialise the two lanes' heavy gates. Deferred
  until it recurs; no driver or wire change.
- Resolved: `scripts/start-lanes.ps1` starts each lane in its own detached
  `pwsh` window through `Start-Process -WindowStyle Normal` (or a Windows
  Terminal window with `wt.exe -w new`), from a normal terminal, passing the
  absolute shared `-QueuePath`; `-SelfTest` checks the plan without starting
  a process.
  `docs/queue-lanes.md` documents the supported start method, the
  `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1` fallback, and the
  `Reset-StaleClaims` recovery for a claim orphaned by a killed architect,
  and the `scripts/queue-runner.ps1` help points at it. No driver, wire, or
  queue-format change.

### 2026-12-07 — `.claude/rules/wire-protocol.md` treats deadline kill/reap as transport-neutral — resolved (2026-12-09 closeout)
- Found by: architect, while refreshing the gRPC status surface
  (`7-grpc-status-refresh`)
- Observed: the deadline bullet and the process bullet still describe the pipe:
  a missed per-request deadline "kills and reaps the sidecar", and one process
  is spawned per environment. After slice 4 the only transport is TLS gRPC:
  a missed deadline cancels the in-flight RPC and keeps the session, deadlines
  come from the ODBC attributes, and `SQLAllocHandle(ENV)` opens a channel.
- Expected: the rule should state the gRPC behavior — attribute-derived
  deadlines, cancel-in-flight on expiry with the session kept, and
  environment-opens-a-channel wording.
- Needed: apply in the same `.claude/` rewrite as the pipe-only entry above;
  the harness's sensitive-file guard denies architect writes. No code change.

### 2026-12-06 — `-Checkpoint` has no `-Notes` option for the architect's gate result — resolved (2026-12-10, task `7-queue-runner-checkpoint-notes`)
- Found by: architect, while finishing `5-runner-coder-stages`
- Observed: the task-architect role says to record the gate result in the task
  record's `notes`, but `scripts/queue-runner.ps1 -Checkpoint` supports only
  `-Event`, `-Detail`, and `-Stage`. `docs/queue-progress.md` says not to
  hand-edit `tasks.json`, so the architect had to make a task-local file edit.
- Expected: a `-Notes <text>` option on `-Checkpoint` that sets `notes` under
  the same queue lock, so the documented checkpoint path covers the whole
  architect write.
- Needed: a later tooling task; no driver, wire, or baseline change.
- Resolved: `Set-TaskCheckpoint` applies `-Notes` to the record's `notes` field
  in the same locked write as `-Event`, `-Stage`, and the `claimed_at` refresh;
  `-SelfTestTooling` covers the field update and the omit case.

### 2026-12-06 — `.claude/agents/task-coder.md` does not name the coder sub-stage checkpoints — resolved (2026-12-11, main session)
- Found by: coder, while adding coder sub-stage progress events
  (`5-runner-coder-stages`)
- Observed: `.claude/agents/task-coder.md` does not mention the `progress`
  array or the runner checkpoint. The roadmap coder brief and
  `docs/queue-progress.md` carry the instruction instead.
- Expected: the coder agent file should tell task-coder to checkpoint
  `sdk-implemented`, `mock-implemented`, `sample-rust`, `sample-csharp`,
  `sample-java`, `gate-start`, and `gate-done` through
  `.\scripts\queue-runner.ps1 -Checkpoint <task-id> -Event <slug> -QueuePath
  <absolute path>`, with the host-local and wide skip rules, and must not print
  progress to stdout.
- Update (2026-12-11): the exact edit is the coder section of
  `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the coder bullet is applied to
  `.claude/agents/task-coder.md`. No code change.

### 2026-12-06 — The architect and planner agent files do not name the progress contract — resolved (2026-12-11, main session)
- Found by: architect, while implementing runner progress events
  (`5-runner-progress-events`)
- Observed: `.claude/agents/task-architect.md` describes the stage machine
  without a progress step, and `.claude/agents/queue-planner.md`'s sample task
  record has no `progress` field. The runner brief in
  `scripts/queue-runner.ps1` and `docs/queue-progress.md` carry the contract
  instead.
- Expected: the architect instructions should say to append a progress event
  after every stage transition and subagent spawn before waiting, refresh
  `claimed_at` in the same queue write, and never print progress to stdout;
  the planner's sample record should show the optional, backward-compatible
  `progress` array.
- Update (2026-12-11): the exact edits are the `task-architect` and
  `queue-planner` sections of `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the checkpoint paragraph, the
  branch-from-`origin/main` text, and the lane-worktree rule are in
  `.claude/agents/task-architect.md`; the `progress` bullet and the sample
  `progress` array are in `.claude/agents/queue-planner.md`. No code change.

### 2026-12-07 — The git-ignored code map's ADR index omits 0007 — resolved
- Found by: reviewer, while reviewing the gRPC transport ADR (`7-grpc-adr`)
- Observed: `docs/architecture/code-map.md` links `docs/adr/0001`...`0006` at
  the top and repeats that range in its docs section. The file is git-ignored,
  so the ADR 0007 link cannot be committed with the ADR even though the
  reviewer's cross-check used the map.
- Expected: the next architecture-cartographer refresh links ADR 0007 and updates the
  range to `0001`...`0007`.
- Resolved (2026-12-09, task `7-code-map-evaluation`): the refreshed map links
  ADRs `0001`...`0010`, including 0007–0010.
- Needed: nothing; the map is regenerated locally under the ignored path.

### 2026-12-07 — The git-ignored code map predates the transport selector — resolved
- Found by: reviewer, while reviewing `7-transport-config`
- Observed: `docs/architecture/code-map.md` still lists `implementation.cmd`,
  `protocol.type`, and `ipc.mode` as unconditionally required (`:93`), describes
  `alloc_env` as always requiring `ipc.mode=pipe` and parsing/spawning the
  command (`:262`, `:597`), and omits `InvalidTransportType` /
  `InapplicableTransportProperty` (`:101-102`). The file is git-ignored, so the
  refresh cannot be committed with this change.
- Expected: the next architecture-cartographer refresh records `TransportType` (default
  `pipe`), the conditional pipe/grpc values, the grpc host-only `IM001` branch,
  and the two new config error variants. The registry-only change
  (`5-config-registry-only`) also removes the property files and
  `FLEX_ODBC_CONFIG` and adds `FLEX_ODBC_ODBCINST_ROOT`, so the refresh must
  record the registry-only discovery path too.
- Resolved (2026-12-09, task `7-code-map-evaluation`): the refresh postdates
  the slice-4 flip, so it records the gRPC-only transport (no pipe spawn,
  `implementation.cmd`, or `TransportType`) and the registry-only discovery
  path; the pre-flip selector detail is no longer applicable.
- Needed: nothing; the map is regenerated locally under the ignored path.

### 2026-12-06 — Agent files do not carry the lane and checkpoint rules — resolved (2026-12-11, main session)
- Found by: coder, while adding two-lane queue runs (`5-runner-queue-lanes`)
- Observed: `.claude/agents/queue-planner.md` has no lane policy, and its
  front-matter description still names `.claude/queue/tasks.json` even though
  the queue is `target/queue/tasks.json`. `.claude/agents/task-architect.md`
  still creates the branch with `git checkout main` / `git pull` and checkpoints
  the queue by hand instead of through the locked command. The run-mode briefs
  in `scripts/queue-runner.ps1` and the planner brief in
  `scripts/queue-planner.ps1` carry the lane number, the
  branch-from-`origin/main` rule, and the `-Checkpoint` command until the agent
  files can be edited; `docs/queue-lanes.md` is the contract.
- Resolved (2026-12-10, `fix/queue-planner-lane-assignment`): the planner file
  now carries the queue path, the `queue` and `touches` fields, and the lane
  rule (dependency and disjoint `touches`, with the phase split only as a
  tie-breaker).
- Expected: the architect fetches `origin`, creates the branch with
  `git checkout -b <branch> origin/main`, never checks out local `main`, and
  writes every checkpoint with
  `.\scripts\queue-runner.ps1 -Checkpoint <task-id> -QueuePath <absolute path>`.
- Update (2026-12-11): the planner half is already applied; the remaining
  architect lane/checkpoint edits are in the `task-architect` section of
  `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): the architect file now fetches
  `origin`, creates the branch from `origin/main`, never checks out local
  `main`, and checkpoints only through the locked `-Checkpoint` command. No
  code change.

### 2026-12-06 — `/queue next` does not pass a lane — resolved (2026-12-11, main session)
- Found by: reviewer, while adding two-lane queue runs (`5-runner-queue-lanes`)
- Observed: `.claude/commands/queue.md:17` runs `.\scripts\queue-runner.ps1
  -Once` and `:27` describes starting the runner without a lane. A run now
  requires `-QueueNumber 1|2` (`scripts/queue-runner.ps1` line 770), so both
  invocations fail with the "required to run a lane" error.
- Expected: the command file's `next` and unattended-loop lines pass a lane
  (`-QueueNumber 1` or `2`), or document `/queue next <lane>`; `init`, `status`,
  and `unblock` stay lane-free.
- Update (2026-12-11): the exact edit is the `.claude/commands/queue.md`
  section of `docs/agent-changes/agent-progress-contract.md`.
- Resolved (2026-12-11, main session): `/queue next <lane>` and the
  unattended-loop command now pass `-QueueNumber` and the absolute queue path;
  `init`, `status`, and `unblock` stay lane-free. No code change.

### 2026-12-10 — Reviewer and architect agent files still require a duplicate full gate — resolved (2026-12-11, main session)
- Found by: architect, while implementing the delivery overlap and the
  review-gate policy (`7-dev-flow-timing`)
- Observed: `.claude/agents/task-reviewer.md` tells the reviewer to run the D3
  gate once unconditionally, and `.claude/agents/task-architect.md` does not
  describe the runner's early PR submission at `implemented`. The new policy
  (D3, the orchestration protocol, and the runner-installed architect brief)
  says the reviewer skips the full gate when the coder's green gate covers the
  same tree and review changes nothing, and that any review fix re-runs it.
- Expected: the reviewer file carries the skip condition and the fix rule; the
  architect file names the early `pr-submitted` event, the unchanged stage,
  and the merge gate on `reviewed`.
- Update (2026-12-11): the exact agent-file edits are in
  `docs/agent-changes/reviewer-duplicate-gate.md`. `scripts/queue-runner.ps1`
  (`Test-EarlyPrSubmit`/`Invoke-EarlyPrSubmit`, and the delivery gate on
  `reviewed`) and `docs/roadmap.md` (D3, the orchestration protocol, and the
  reviewer brief) already carry the contract and need no change.
- Resolved (2026-12-11, main session): the reviewer skip condition and the
  re-run rule are in `.claude/agents/task-reviewer.md`; the early
  `pr-submitted` event, the unchanged stage, and the merge gate on `reviewed`
  are in `.claude/agents/task-architect.md`. No driver or wire change.

### 2026-12-12 — Queue proposer rename and `.claude/` caller updates wait for the main session — open
- Found by: architect, while implementing `7-queue-control-split`
- Observed: the queue scripts now split four jobs — `queue-proposer.ps1`
  proposes and never writes the live queue, `queue-control.ps1` performs every
  mutation and checkpoint, `queue-runner.ps1` runs and reports, and the feeder
  paces. The `.claude/` agent briefs still name the old per-function surface:
  `queue-planner.md`, `queue-runner.ps1 -Checkpoint`, `-AddTask`, and
  `-Unblock`.
- Expected: `.claude/agents/queue-proposer.md` replaces
  `.claude/agents/queue-planner.md`, and every coder, architect, `/queue`, and
  document-audit command names `scripts/queue-control.ps1` for mutations and
  checkpoints and `scripts/queue-proposer.ps1` plus `-ApplyProposal` for
  planning.
- Needed: a main-session change applying the two exact proposals in the same
  commit: `docs/agent-changes/queue-proposer-agent.md` (create the proposer
  brief, delete the planner file) and
  `docs/agent-changes/queue-checkpoint-command.md` (the four caller edits;
  rechecked against `origin/main` on 2026-12-12 by task
  `7-agent-queue-command-proposal`, which superseded the
  `queue-control-callers.md` stub). Apply after this PR merges and both lanes
  are quiet; the feeder task `7-queue-feeder` depends on the rename. No driver,
  wire, or queue-format change.

## Configuration (issue #3)

### 2026-12-06 — The DM path for a config-failure diagnostic is untested — open
- Found by: architect, while implementing `6-config-bad-driver-diagnostic`
- Observed: the ABI tests cover only a direct-FFI caller. With the driver entry
  missing or unusable, `SQLAllocHandle(ENV)` now returns a host-only ENV and the
  four connect entrypoints report `IM002`/`IM001` on the DBC; whether
  `odbc32.dll` passes that record through or substitutes its own `IM004` (it
  allocates the ENV itself) is untested because the DM tier is not provisioned
  yet.
- Updated (2026-12-08, task `6-dm-config-failure-diagnostic`): the DM tier
  now observes both shapes through `odbc32.dll` in
  `scripts/test-dm.ps1` (harness `--dm --dsn <name> --dm-config-failure
  missing|unusable`). A unique HKCU scratch tree is pointed at with
  `FLEX_ODBC_ODBCINST_ROOT`: `missing` has no `flex-odbc` driver subkey (host
  `IM002`) and `unusable` has one with `ProtocolType=carrier-pigeon` (host
  `IM001`). The healthy HKLM driver key and HKCU DSN are untouched, and the
  script removes exactly the scratch keys it creates. The harness requires
  `SQLConnectW`/`SQLDriverConnectW` to return `SQL_ERROR` and successful
  teardown; it reads the diagnostic chain from the DBC, falls back to the ENV
  chain when the DBC chain is empty, and prints every record's handle, state,
  native error, and message plus a `SUMMARY ... classification=
  pass-through|dm-substituted|unobserved` line. An empty chain on both handles
  is recorded as `unobserved` and does not fail the run, so a DM substitution
  or a DM-held diagnostic is recorded rather than frozen as a host
  expectation.
- Expected: the opt-in DM tier (`6-dm-harness-*`) records the observed DM
  behavior; the direct-FFI contract is the oracle until then.
- Needed: run `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on
  a provisioned runner (the `ABI tests` job runs it on code-bearing
  pull requests, and the `dm-tier` gate depends on that job)
  and copy the four observed chains — shape, entrypoint, each record's
  state/native/message, classification, and teardown — into this entry, then
  close it if the DM either passes the host record through or substitutes a
  state consistently. Do not change the direct-FFI states to match an
  unverified DM substitution. The local session that added the case could not
  run the DM script (script/registry execution requires approval), so the
  first code-bearing `ABI tests` run is the observation.
- Updated (2026-12-11, task `6-dm-config-failure-provisioned-run`): the
  provisioned run is still unavailable to the queue architect session. It is
  medium-integrity with no HKLM driver registration, and script execution and
  registry access are approval-blocked, so
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` cannot be
  executed here. This task's change is documentation-only, so the `changes`
  job reports `docs_only=true` and the `ABI tests` job and the `dm-tier` gate
  are skipped on its own pull request; nothing in that run prints the chains.
  The authoritative provisioned run is therefore the most recent code-bearing
  run of the default DM tier: PR #435's `ABI tests` job,
  https://github.com/flex-connect/flex-odbc/actions/runs/48861140547/job/150255099671,
  which ran the exact command on `windows-latest` and prints the four chains;
  its `dm-tier` gate passed. The entry stays open with that run's link, as the
  fallback requires, because the four records are readable only in the job
  log. Close it once the chains — shape, entrypoint, each record's
  state/native/message, classification, and teardown — are copied here and the
  classification is confirmed consistent. The direct-FFI `IM002`/`IM001`
  contract, the mapping table, and every host state are unchanged; no
  direct-FFI state is aligned to an unverified DM substitution.

### 2026-12-11 — SAVEFILE secret omission is decided but not implemented — resolved (2026-12-12 closeout)
- Found by: architect, while writing ADR 0014
- Observed: the host has no `SAVEFILE` special case. `OutConnectionString`
  echoes an application `PWD` (ADR 0005 §7) and redacts only
  `OAuth2AccessToken`, `OAuth2RefreshToken`, and `OAuth2ClientSecret`;
  `PWD`, `ApiKey`, and the bearer `AccessToken` are echoed, so a Driver
  Manager that writes `OutConnectionString` on `SAVEFILE` would persist the
  password in a plaintext `.dsn`.
- Expected: ADR 0014 decision 5 — when the incoming connection string carries
  `SAVEFILE`, omit `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and any connection keyword
  the setup schema marks `secret` from `OutConnectionString`; leave non-secret
  keywords so the file remains a usable file data source. The non-`SAVEFILE`
  echo stays as it is.
- Needed: implement the omission in the `SQLDriverConnect` echo path, add an
  SDK conformance case (and update the phase-8 auth-wire spec), and keep the
  default gate DM-free.
- Resolved (2026-12-12): when the completed string carries `SAVEFILE`, the
  echo omits the six reserved keys and every setup-schema secret keyword,
  reading only the driver key's `SetupSchema` value with no DSN resolution and
  no sidecar; a missing or unreadable schema still omits the reserved keys, and
  the non-`SAVEFILE` echo is unchanged (`CertificatePassword` keeps its `***`
  redaction). Covered by the phase-8 `auth-wire` unit and SDK conformance
  tests; see `docs/test-specs/phase-8/auth-wire.md` §5.

### 2026-12-06 — `.claude/rules/odbc-behavior.md` is stale after the config-failure change — resolved (2026-12-09 closeout)
- Found by: architect, while implementing `6-config-bad-driver-diagnostic`
- Observed: the connection bullet still says `SQLAllocEnv` fails when the
  configuration fails, with details on stderr because there is no handle yet. A
  discovery failure now returns a host-only ENV and surfaces `IM002`/`IM001` on
  the DBC at connect; only spawn/handshake failures keep the stderr path.
- Expected: the rule files track the landed behavior (architect-owned writes
  under `.claude/` are guarded in this harness).
- Needed: update the connection bullet when `.claude/` writes are permitted.

### 2026-12-05 — Database/schema enumeration needs a wire probe — resolved (2026-12-15)
- Found by: architect, while designing the setup dialog
- Observed: the dialog offers a Test button, but listing databases or
  schemas needs a live sidecar query, and the protocol has no probe or
  property-discovery message.
- Expected: enumeration is an optional setup aid; it must not be required to
  render a dialog or connect.
- Resolved: ADR 0019 is accepted (2026-12-15) and the frozen contract in
  `docs/test-specs/phase-6/schema-enumeration.md` is implemented in five
  slices: the proto `supports_enumeration` bits and the mock handler; the host
  service `sdk/src/setup_engine/enumerate.rs`; the dialog seam (#687); the
  provider exchange (#688); and sample adoption with the cross-implementation
  probe (`docs/test-specs/phase-6/schema-enumeration-samples.md`). The
  `.claude/rules/wire-protocol.md` wording is proposed in
  `docs/agent-changes/schema-enumeration-wire-rule.md`.

### 2026-12-05 — ConfigDriver, file DSNs, and save-password are out of v1 — resolved except ConfigDriver (save-password: ADR 0013; file DSNs/SAVEFILE: ADR 0014)
- Found by: architect, while designing the setup dialog
- Observed: v1 covers `ConfigDSN`/`ConfigDSNW` add/configure/remove and
  `SQLDriverConnect` prompting only.
- Expected: driver installation, `FILEDSN`/`SAVEFILE`/file DSNs, and secret
  persistence are separate surfaces.
- Resolved (2026-12-11): ADR 0013 decides save-password and every DSN secret
  store out of scope in v1 (no save-password, no DSN secret, no protected
  credential store). ADR 0014 decides file DSNs and `SAVEFILE`: the Driver
  Manager resolves `FILEDSN` and writes the `.dsn` on `SAVEFILE`, `odbccp32`
  owns file-DSN create/read/write, the host reads and writes no `.dsn`, and
  `SAVEFILE` keeps secret keywords out of `OutConnectionString`. The
  `SAVEFILE` omission itself is tracked by the 2026-12-11 entry above.
- Needed: decide `ConfigDriver` in its own ADR. Save-password needs no further
  design unless a named consumer appears (ADR 0013 decision 4).

### 2026-12-04 — DSN-level ODBC.INI overrides are deferred — resolved
- Found by: coder, while implementing driver-level ODBCINST.INI discovery
- Observed: the configuration is resolved during
  `SQLAllocHandle(SQL_HANDLE_ENV)`, which spawns the sidecar before any DSN is
  supplied.
- Expected: `ODBC.INI\<DSN>` values are per-connection configuration applied at
  `SQLConnect`/`SQLDriverConnect`.
- Resolved: `6-setup-dsn-resolution` implements host-side, connection-level
  resolution at connect (`OdbcIni::resolve`: user scope then system, explicit
  connection-string values win, canonical completed `OutConnectionString`),
  per ADR 0005 §6 and `docs/test-specs/phase-6/connect-dsn-resolution.md`. The
  setup engine applies the same DSN values in its Configure/ConnectPrompt
  prefill. No sidecar-spawn deferral was needed.

### 2026-12-04 — IM002/IM001 for a bad driver entry are deferred — resolved
- Found by: coder, while implementing driver-level ODBCINST.INI discovery
- Observed: a missing or invalid driver entry returns `SQL_ERROR` with a stderr
  message, because environment allocation has no returned handle to carry a
  diagnostic record.
- Expected: `IM002` (data source not found) and `IM001` (driver does not
  support this function) are diagnostic records, which need a DBC or statement
  handle.
- Needed: a handle-bearing configuration failure path; depends on the same
  lifecycle change as the DSN overrides.
- Resolved: `6-config-bad-driver-diagnostic`, fixture 04253c0 / implementation
  2ddf137. A discovery failure stores an exhaustive `ConfigError`→SQLSTATE
  classification on the environment (`IM002` for a missing configuration,
  `IM001` for a present-but-unusable one); a host-only DBC is allocated and the
  four connect entrypoints report the state on it before DSN resolution or any
  request. The DM observation remains open above.

## SQLGetInfo (Phase 4)

### 2026-12-15 — Sidecar hello capability advertisement for `SQLGetInfo` values — open
- Found by: architect, while `10-sqlgetinfo-driver-overrides`.
- Observed: the per-driver `ODBCINST.INI` `SqlGetInfo.<InfoTypeName>` override
  (BUILD.md "Driver configuration"; `docs/test-specs/phase-4/sql-get-info.md`
  "Per-driver ODBCINST override") corrects a host-owned value without a new
  driver build, but a sidecar cannot advertise a capability value itself.
  flex-powerbi-connector/docs/flex-odbc-required-changes.md section 3 also asks
  for the sidecar hello to carry capability values, behind the per-driver
  override.
- Expected: an additive `HelloRequest`/`HelloResponse` capability
  advertisement (the sidecar reports `SQLGetInfo` values it knows) needs no
  `PROTOCOL_VERSION` bump but needs an ADR and touches `proto/`, the mock, the
  server crate, and every sample. Precedence stays: ODBCINST override > hello
  advertisement > host built-in default > connector-side override.
- Needed: an ADR and a separately queued slice. Not started; this task
  changes no proto, mock, server crate, sample, or `PROTOCOL_VERSION`, and adds
  no half-wired field.

### 2026-12-08 — `SQL_DRIVER_ODBC_VER` capture is "03.52"; the host reports "03.50" — documented deviation
- Found by: tester, task `6-driver-odbc-3-5` (Phase 6)
- Observed: the checked-in `get_info_driver_odbc_ver` scenario (SQLSRV32)
  records the text `"03.52"` and length 5. That is SQL Server's driver value.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  makes the driver choose `SQL_DRIVER_ODBC_VER` and requires 3.8 (or higher)
  only for a driver that supports C data type extensibility. flex-odbc targets
  ODBC 3.5, so its host-owned answer is `"03.50"`.
- Decision (architect): the host returns `"03.50"`; the capture stays as SQL
  Server's value and is never the host expectation. `get_info_driver_odbc_ver`
  matches only `["return"]`, and the client-simulator does not compare
  `SQLGetInfo` text, so the flex/portable scenario stays green with a `"03.50"`
  host and no `PENDING_REPLAY` entry is added.
- Needed: no baseline change; `scripts/build-sdk.ps1` registers
  `DriverODBCVer "03.50"` so the installed driver key mirrors the host value.

### 2026-12-08 — InfoType 999 (ODBC-reserved, undefined) returns HYC00 in the capture; the host returns HY096 — resolved (2026-12-10, task `4-docs-hy096-closeout`)
- Found by: tester, capturing `get_info_reserved_undefined_info_type` (Phase 4)
- Observed: SQLSRV32 returns SQL_ERROR/HYC00 for InfoType 999. In the Windows
  SDK headers (`um/sql.h`, read through the windows-sys-generated constants),
  `SQL_INFO_FIRST` is 0, `SQL_INFO_LAST` is 114, and
  `SQL_INFO_DRIVER_START` is 1000; the ODBC-reserved low block therefore runs
  0-999, and 999 is a literal probe inside it, not `SQL_INFO_LAST`. The
  supported version (the driver targets ODBC 3.5 and reports "03.50") defines no InfoType 999. The
  reference page gives no numeric boundary; the header values are the source.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  Comments say SQLGetInfo returns SQLSTATE HY096 (Invalid argument value) for
  values in the range reserved by ODBC but not defined by the supported
  version, and HYC00 (Optional feature not implemented) for unsupported
  driver-specific values.
- Decision (architect): the host returns HY096 for ODBC-reserved-undefined
  values and HYC00 for driver-specific values (1000 and 9999). The capture is
  kept as a documented deviation.
- Resolved (2026-12-10): the HY096 rule landed in #244 (commit a8855c6).
  `range_error` in `sdk/src/odbc/info.rs` classifies 0-999 and 10000-19999 as
  `InfoError::Reserved`, the FFI adapter posts `HY096`, and
  `test-harness/tests/connection_get_info.rs` pins 999, 10023, and 19999.
  `get_info_reserved_undefined_info_type` is a permanent `PENDING_REPLAY`
  entry in `test-harness/src/function_baseline_replay.rs`, and the
  reference-over-capture reason is recorded in
  `docs/test-specs/phase-4/sql-get-info.md`.
- Needed: none.

### 2026-12-10 — `.claude/rules/odbc-behavior.md` SQLGetInfo bullet is stale — resolved (2026-12-10, main session)
- Found by: task-reviewer, reviewing `4-docs-hy096-closeout` (Phase 4)
- Observed: the SQLGetInfo bullet still says every other InfoType is
  `SQL_ERROR`/`HYC00` and lists `SQL_DRIVER_ODBC_VER` as `"03.52"`. The host
  returns `"03.50"` (`sdk/src/odbc/info.rs`) and classifies ODBC-reserved
  undefined values (0-999 and 10000-19999) as `HY096`, with `HYC00` only for
  unsupported driver-specific values.
- Expected: the path-scoped rule matches the landed behavior and the
  current-facing spec.
- Resolved: the main session updated the bullet to `"03.50"` and to the landed
  classification (reference defaults for defined InfoTypes, `HY096` for
  reserved-undefined values, `HYC00` for unsupported driver-specific values).
  No code change.

### 2026-12-08 — `SQL_ODBC_VER` requires an open connection — resolved
- Found by: task-coder, while implementing the `SQLGetInfo` defaults (Phase 4)
- Observed: after the default-value slice, InfoType 10 (`SQL_ODBC_VER`) returns
  the empty-string default only on an open connection. On an
  allocated-but-never-connected DBC and after a later disconnect it is
  `SQL_ERROR`/`08003`.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  `08003` row says only `SQL_ODBC_VER` can be returned without an open
  connection.
- Decision (architect): keep `is_host_owned` limited to the eight implemented
  values so the Windows DM's pre-connect probe path is unchanged. The DM 3.x
  classification work has since landed and probes `SQL_DRIVER_ODBC_VER`, not
  `SQL_ODBC_VER`, so this relaxation is a separate reference-conformance item
  with no DM dependency; it remains open and should be queued on its own.
- Needed: allow `SQL_ODBC_VER` on a never-connected DBC (and after disconnect)
  and pin it with a host-only test.
- Resolved (2026-12-12, task `6-sql-odbc-ver-open-connection`): `SQL_ODBC_VER`
  is now host-owned and answerable in both unconnected states, on an
  allocated-but-never-connected DBC and after a later `SQLDisconnect`, with the
  reference's empty-string default (`SQL_SUCCESS`, `StringLengthPtr` 0, no
  diagnostic). The other host-owned values stay pre-connect only and are
  `08003` after disconnect; forwarded values and defaults remain `08003` in
  both states. Pinned by host-only tests in
  `test-harness/tests/connection_get_info.rs` and
  `sdk/abi-tests/tests/connect.rs`, plus the `sdk/src/odbc/info.rs` unit test.

### 2026-12-02 — Unimplemented InfoTypes return HYC00 instead of the reference default values — resolved
- Found by: tester, while capturing `SQLGetInfo` (Phase 4)
- Observed: the host slice implements only SQL_DRIVER_NAME, SQL_DRIVER_VER,
  SQL_DBMS_NAME, SQL_DBMS_VER, SQL_DRIVER_ODBC_VER, SQL_GETDATA_EXTENSIONS,
  SQL_MAX_CONCURRENT_ACTIVITIES, and SQL_ACTIVE_STATEMENTS, and answers every
  other InfoType with SQL_ERROR/HYC00. Ad-hoc probes (not scenarios in the
  checked-in catalog) showed the SQL Server driver returns SQL_SUCCESS with the
  reference's defaults for defined-but-unimplemented types (e.g.
  SQL_ALTER_DOMAIN, SQL_CURSOR_COMMIT_BEHAVIOR).
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  "Default Values for Unsupported/Inapplicable InfoTypes" requires a driver to
  return empty string, 0, or 0L for every information type defined by the
  supported ODBC version when it does not apply.
- Decision (architect): the first slice returns HYC00 for every unimplemented
  InfoType. HYC00 is the reference's answer for driver-specific values and
  matches the captured InfoType 9999; `get_info_invalid_info_type` therefore
  replays green. The reference defaults and the HY096 case for
  ODBC-reserved-undefined values are deferred together.
- Resolved (architect, 2026-12-08): the follow-up slice implements the reference
  default rule for every ODBC 3.5-defined InfoType that does not apply and the
  HY096 rule for ODBC-reserved-undefined values; the plain-SQLUINTEGER and
  SQLULEN defaults are an architect decision (0 at the named width). The
  fixtures are in `docs/test-specs/phase-4/sql-get-info.md`
  (`get_info_default_*`, `get_info_reserved_undefined_info_type`). The 999
  capture deviation stays as its own open item above.
- Needed: none; the coder implements the spec.

### 2026-12-02 — Invalid InfoType 9999 returns HYC00, not the planned HY096 — resolved
- Found by: tester, while capturing `get_info_invalid_info_type` (Phase 4)
- Observed: InfoType 9999 returns SQL_ERROR/HYC00 from the SQL Server driver.
  Ad-hoc probes (not in the checked-in catalog) were illustrative only; the
  checked-in 999 scenario also returns HYC00 where the reference requires
  HY096. 200, 1000, and
  9999 returned HYC00. The checked-in `get_info_invalid_info_type` scenario
  pins the 9999 case; the probe values are illustrative only, not captured
  expectations. The capture therefore cannot pin HY096. The host slice plan
  said every unimplemented InfoType returns HY096.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  reserves HY096 for values in the ODBC-reserved range that the supported
  version does not define, and HYC00 for driver-specific values it does not
  support.
- Decision (architect): follow the capture and the reference. 9999 is at or
  above `SQL_INFO_DRIVER_START` (1000) in the Windows SDK `um/sql.h`, so it is
  a driver-specific value the driver does not support and HYC00 is correct;
  the scenario replays green. The ODBC-reserved-undefined case (999) is the
  separate deviation above; the default-value rule is the item below.
- Needed: none for this slice.

### 2026-12-02 — Character StringLengthPtr is wide bytes on the DM truncation paths — resolved (2026-12-15)
- Found by: tester, while capturing `get_info_name_truncated`,
  `get_info_buffer_length_zero`, and `get_info_null_info_value` (Phase 4)
- Observed: SQL_DRIVER_NAME is 12 ANSI bytes ("SQLSRV32.DLL"), but the
  truncation path (`BufferLength` 4), the zero buffer, and the null
  `InfoValuePtr` path all report `StringLengthPtr` 24, the UTF-16 byte count
  left behind by the Driver Manager's ANSI-to-Unicode thunk. A full 256-byte
  read reports 12.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  defines `StringLengthPtr` as the ANSI byte count excluding the terminator.
  This is the same DM artifact recorded for SQLColAttribute.
- Needed: the host implements the reference's ANSI byte count
  (`sdk/src/odbc/info.rs` and the `SQLGetInfo` adapter) and the host-only
  `test-harness/tests/connection_get_info.rs` asserts the untruncated ANSI
  length; the fixture matches only `return`/`sql_state`, so the captured 24 is
  not pinned. The DM wide-byte artifact remains on the capture path; revisit
  only if the DM tier needs the captured value pinned.
- Resolution: closed 2026-12-15. The host returns the reference's untruncated
  ANSI byte count (`sdk/src/odbc/info.rs` and the `SQLGetInfo` adapter), and
  `test-harness/tests/connection_get_info.rs` pins it for the truncation,
  zero-buffer, and null-`InfoValuePtr` reads. The fixture matches only
  `return`/`sql_state`, so the DM's wide-byte `StringLengthPtr` is a capture
  artifact, never the host expectation.

## SQLColumns (Phase 4)

### 2026-12-03 — Sample backends keep a prior catalog cursor across prepare/non-query execute — resolved
- Found by: reviewer, while reviewing `SQLColumns` (Phase 4)
- Observed: the mock clears its shared catalog cursor on execute/prepare, but the Rust,
  C#, and Java samples only clear the prepared query and insert a cursor for
  result-set executions. The host rejects a catalog call over an open cursor with
  `24000` and the close paths are host-local (D19), so the host never reaches this;
  a direct sidecar client could fetch stale catalog rows after a prepare or a
  non-query execute on the same statement.
- Expected: a new execute/prepare on a statement replaces its prior result; parity
  with the mock's shared catalog cursor.
- Resolution: the Rust, C#, and Java `CsvBackend`s now remove the statement's
  catalog cursor at the same points the mock does — on a successful `prepare`,
  `exec_direct`, and `execute` — so a non-query or empty execution no longer
  leaves stale catalog rows fetchable. Each sample has a unit test for the
  prepare, direct-execute, and prepared-execute paths.

### 2026-12-03 — Catalog reply hardening and fetch-continuation coverage — resolved
- Found by: reviewer, while reviewing `SQLColumns` (Phase 4)
- Observed: `SQLTables` and `SQLColumns` install a successful operation reply with
  `unwrap_or_default` for `Result`/`Page`, so a malformed success (no `Result`)
  becomes a zero-column cursor instead of `HY000`. The mock also returns fewer
  than `PAGE_SIZE` catalog rows, so the host's catalog `fetch` continuation is not
  exercised.
- Expected: the definition of done's malformed-reply mapping (`HY000`) and the
  shared `fetch` path.
- Covered: the mock's `columns-batches` mode returns more than `PAGE_SIZE`
  `SQLColumns` rows, and `statement_columns_fetches_more_than_one_page` asserts
  the total across two pages plus the host's `fetch` request. The malformed
  success reply (`HY000`) is still open.
- Needed: treat a successful catalog reply with no `Result` as `HY000` in both
  catalog functions.
- Resolved 2026-12-11 by `2-catalog-reply-hardening` (Phase 4): every
  sidecar-backed catalog handler (`get_tables`, `get_columns`,
  `get_primary_keys`, `get_foreign_keys`, `get_statistics`,
  `get_special_columns`, `get_procedures`, `get_procedure_columns`,
  `get_table_privileges`, and `get_column_privileges`) now maps a successful
  operation with no `Result` to `SQL_ERROR`/`HY000` without installing a
  cursor; a missing `Page` with a present `Result` stays an empty first page.
  The mock gains `tables-no-result`, `tables-no-result-with-info`,
  `columns-no-result`, `columns-no-result-with-info`, `tables-no-page`, and
  `columns-no-page`, and the SDK conformance tests cover both catalog
  functions' malformed, prepared, and empty-page cases.

## SQLPrepare (Phase 0)

### 2026-12-02 — Parameter markers are captured; bind/execute capture landed (2026-12-15) — sidecar-dependent `07002` open
- Found by: tester, while capturing `SQLPrepare` (Phase 0)
- Observed (updated 2026-12-15): the Phase 0 marker fixture
  (`docs/test-specs/phase-0/sql-prepare.md`) captures seven scenarios through
  `odbc32.dll` against SQL Server. `SQLPrepare` succeeds with markers;
  `SQLNumParams` reports 1 for `customer_id = ?`, 3 for three markers, and 0
  when the only `?` is inside a string literal, a double-quoted or bracketed
  identifier, a `--` line comment, or a `/* */` block comment. `SQLDescribeParam`
  returns a data-source-defined `SQL_INTEGER` size 10 / digits 0 /
  `SQL_NO_NULLS` record for `customer_id = ?`, `SQL_BIT` size 1 / digits 0 /
  `SQL_NO_NULLS` for `active = ?`, and `07009` past the markers.
  `SQLExecDirect` of a marker with nothing bound is `07002`; a following
  `SQLNumParams` is `HY010` (Driver-Manager-screened). The host's
  `sdk/src/odbc/parameters.rs` scan implements the same literal/identifier/
  comment rules.
- Expected: the
  [SQLPrepare reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
  allows one or more parameter markers in `StatementText` and says parameter
  information may be checked at prepare or execute; the
  [SQLNumParams reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17)
  defines the count as the IPD `SQL_DESC_COUNT` and permits the call only after
  `SQLPrepare`; the
  [SQLDescribeParam reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  reads data-source-defined IPD values and lists `07009` past the markers; the
  [SQLExecDirect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  lists `07002` for fewer bound parameters than markers.
- Resolved (2026-12-15, task `3-sql-bind-parameter-execute-capture`):
  `docs/test-specs/phase-3/sql-bind-parameter.md` now carries thirteen
  `SQLBindParameter`+`SQLExecute` scenarios captured through `odbc32.dll`
  against SQL Server with real bound values (character/numeric/approximate,
  NULL, and a procedure input/output and output write-back). Six replay green
  against the mock; seven are `PENDING_REPLAY` with the reasons recorded in
  the spec.
- Remaining gap: the host does not itself reject a marker/binding count
  mismatch: it sends the APD snapshot and relies on the sidecar for the SQL
  Server driver's `07002`, so a sidecar that does not count markers would not
  reproduce the captured error. The successful and NULL bindings are captured;
  no capture exercises the count-mismatch `07002` against a sidecar that does
  not count markers.
- Status: the `SQLBindParameter`/`SQLExecute` capture is resolved; the
  sidecar-dependent `07002` remains open.

### 2026-12-02 — Server-side prepare validation is deferred to SQLExecute — open
- Found by: tester, while capturing `prepare_invalid_sql` and
  `execute_prepared_invalid_sql` (Phase 0)
- Observed: preparing `select * from missing_table` returns `SQL_SUCCESS`; the
  later `SQLExecute` returns `SQL_ERROR`/`42S02` with a second `42000`
  "Statement(s) could not be prepared." record. The reference notes that some
  drivers cannot return syntax/access errors at prepare and tells applications
  to handle them at `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and
  `SQLExecute`.
- Expected: [SQLPrepare
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17),
  "Comments"; [SQLExecute
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17),
  "SQLExecute can return any SQLSTATE that can be returned by SQLPrepare".
- Needed: the `SQLPrepare` slice stores the query and must not fabricate a
  prepare-time validation error; the `SQLExecute` PR surfaces the sidecar's
  deferred error. `prepare_invalid_sql` and `execute_prepared_invalid_sql` stay
  capture-only/server.

### 2026-12-02 — Closing an executed prepared statement's cursor must restore the prepared IRD — resolved
- Found by: reviewer, while reviewing `SQLPrepare` (Phase 0)
- Observed: `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` reset the executed
  state and clear the IRD but leave the prepared flag set. Today
  `prepared && executed` is unreachable (`SQLExecDirect` clears prepared and
  `SQLPrepare` clears executed), so no public path observes it. Once
  `SQLExecute` lands, closing the cursor of a prepared statement would leave
  `num_result_cols()` reporting `Some(0)` from an empty IRD instead of the
  prepared count or the closed-state `HY010`.
- Expected: the [SQLExecute
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17)
  says a prepared SELECT can be re-executed after `SQLCloseCursor`; closing the
  cursor returns the statement to the prepared state.
- Resolution: the `SQLExecute` fixture captures the sequence three ways.
  `num_result_cols_after_execute_close` reports the prepared count 2,
  `describe_col_after_execute_close` reports `name`/`SQL_WVARCHAR`/64/not
  nullable, and `col_attribute_after_execute_close` reports
  `SQL_DESC_CONCISE_TYPE` 4 and `SQL_DESC_COUNT` 2 after the close.
  `docs/test-specs/phase-0/sql-execute.md` pins them; the `SQLExecute` PR must
  restore the prepared IRD when the close returns the statement to the
  prepared state.

## SQLExecute (Phase 0)

### 2026-12-02 — Prepared non-query SQLRowCount is 0, not the direct path's -1 — resolved
- Found by: tester, while capturing `row_count_after_execute_non_query`
  (Phase 0 `SQLExecute`)
- Observed: prepare `set nocount on`, `SQLExecute`, then `SQLRowCount` returns
  `SQL_SUCCESS` with 0 (re-captured twice, stable). The direct-execute capture
  `row_count_after_non_query` (`SQLExecDirect` of the same SQL and
  `SQLRowCount`) returns `SQL_SUCCESS` with -1. The existing
  `row_count_after_execute` (-1) and
  `row_count_after_execute_empty_result` (0) otherwise match the direct
  captures.
- Expected: the [SQLRowCount
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)
  leaves the count driver-defined for non-DML statements; ADR 0003 section 6
  (and `CLAUDE.md`) pin the host's interim rule at 0 for an empty initial
  result page and -1 for a non-empty SELECT or a successful non-query.
- Decision (architect): follow each capture. A successful prepared non-query
  `SQLExecute` reports 0; the direct `SQLExecDirect` non-query keeps -1. The
  host sets 0 when `SQLExecute` succeeds with no page, and the direct path's
  rule is unchanged. `row_count_after_execute_non_query` pins 0; the host-only
  test asserts it. Do not change either capture.
- Needed: implement the `SQLExecute` no-page 0 rule and update the
  CLAUDE.md/ADR 0003 non-query wording to distinguish the direct (-1) and
  prepared (0) paths.
- Resolution: closed 2026-12-15. The `SQLExecute` no-page rule (`0`) is
  implemented, and ADR 0003 section 6 distinguishes the direct `SQLExecDirect`
  non-query (`-1`) from the prepared `SQLExecute` non-query (`0`); `CLAUDE.md`
  carries no row-count wording to update.

## Driver Manager compatibility (DM tier)

### 2026-12-08 — The DM posts no 01004 for a truncated SQLDriverConnectW echo — open
- Found by: architect, fixing `6-dm-wide-entrypoint-case` after the provisioned
  tier failed at scenario 1.
- Observed: through `odbc32.dll`, the Driver Manager completes the connection
  string before the driver sees it: the provisioned `flex-odbc Test` DSN
  echoes `DSN=flex-odbc Test;Driver=flex-odbc;` (36 SQLWCHAR units), not the
  application's 19-unit `DSN=flex-odbc Test;`. With an 8-unit
  `OutConnectionString` it returns `SQL_SUCCESS_WITH_INFO` and writes the first
  seven units plus the untruncated 36-unit `StringLength2Ptr`, but posts no
  diagnostic record; `SQLGetDiagRec` on the connection reports nothing. The
  driver itself posts `01004` (pinned by the ABI tier); the Driver Manager
  truncates its own copy of the completed echo.
- Expected: the reference says the Driver Manager constructs the connection
  string it passes to the driver, and its `01004` row is not marked (DM), so
  the enriched, recordless copy is a DM behavior the reference does not
  describe, not a host defect. The DM tier captures the completed echo with a
  full buffer and derives its truncation expectations from it.
- Needed: none for the host. The DM tier accepts `01004` or no record and
  prints a `NOTE`; revisit only if a future DM build starts posting the record.

### 2026-12-08 — A driver-side SQLDriverConnectW error leaves the DM DBC closed — open
- Found by: architect, fixing `6-dm-wide-entrypoint-case` scenario 6.
- Observed: with a negative `BufferLength` the Driver Manager passes the call
  to the driver; the driver connects and then rejects the output buffer with
  `SQL_ERROR` and no diagnostic. The Driver Manager then reports `SQL_ERROR`
  and keeps the application's DBC in the not-connected state, so
  `SQLDisconnect` returns `SQL_ERROR`/`08003`, while
  `SQLFreeHandle(SQL_HANDLE_DBC)` tears the driver connection down.
- Expected: the DM's connection state is its own; the DM tier frees the DBC
  instead of disconnecting on this path.
- Needed: none for the host; the tier's teardown follows the DM's state.

### 2026-12-07 — No CI job runs the DM lifecycle on a provisioned runner — resolved
- Found by: coder, while implementing `6-dm-harness-mode`
- Observed: `flex-odbc-test-harness --dm --dsn <name>` and
  `.\scripts\test-dm.ps1` are opt-in. `scripts/test.ps1` stays hermetic and
  DM-free, so CI exercises only the CLI argument validation and the skip/fail
  SQLSTATE classification; no CI job stages the DLLs, provisions a user-scope
  driver and DSN, and requires the real `odbc32.dll` lifecycle to pass.
- Expected: `docs/roadmap.md`'s required Driver Manager end-to-end tier.
- Needed: add a Windows CI job that runs `.\scripts\build-sdk.ps1` and then
  `.\scripts\test-dm.ps1 -Provision`, requiring exit 0 and the absence of
  leftover driver/DSN keys. Keep `scripts/test.ps1` unchanged so the default
  gate stays hermetic. The same invocation now covers the query flow
  (`SQLExecDirect`, result metadata, mixed `SQLBindCol`/`SQLFetch`/`SQLGetData`,
  NULL, and truncation) through the Driver Manager on the lifecycle's
  connection; the 2.x DM's bound-column `SQLGetData` `07009` screening is
  expected and is not a gap; the 3.x DM reads the cell (the direct-ABI rule)
  and the tier accepts either with a `NOTE`. That screen, and the mixed-binding reads of unbound columns
  below a higher bound column, rely on the Driver Manager honoring the
  driver's `SQL_GETDATA_EXTENSIONS` of `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`
  (no `SQL_GD_BOUND`); a DM build that relaxes the screen takes the harness's
  `NOTE` and failure path instead of passing silently. Local validation of
  `6-dm-harness-query` reached the skip path only (the permission layer
  blocked `test-dm.ps1 -Provision`), so the provisioned runtime run remains
  with this CI item. Follow-up `6-dm-harness-diagnostics` extends the same
  tier.
- Resolved (task `6-dm-ci`; corrected 2026-12-07): `.github/workflows/ci.yml`
  adds the required `dm-tier` job (`CI / Driver Manager tier (provisioned)`).
  On every push to `main` and every pull request it runs
  `.\scripts\build-sdk.ps1` then
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on a
  GitHub-hosted `windows-latest` runner. The job asserts an elevated runner,
  fails when an ODBC registration already exists, provisions the driver key and
  `ODBC Drivers` value under HKLM `ODBCINST.INI` and the test DSN as a user DSN
  under HKCU, requires the run to pass, and verifies that the cleanup removed
  what it created. The original HKCU-only provisioning made `SQLConnectW`
  return IM002 because the Driver Manager resolves driver names from HKLM; the
  fix PR's own `dm-tier` check is the confirming run. `scripts/test.ps1` stays
  hermetic and DM-free.

### 2026-12-07 — DM diagnostics and cleanup coverage is implemented; the provisioned run is pending — open
- Found by: architect, while implementing `6-dm-harness-diagnostics`
- Reference-derived, not yet observed locally: the reference marks the
  connected-state rules `(DM)`. `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` while the
  connection is connected is expected to return `SQL_ERROR`/`HY010` with the
  DBC still valid, and a second `SQLDisconnect` is expected to return
  `SQL_ERROR`/`08003`. The tier pins both; local validation reached the skip
  path only (the permission layer blocked `test-dm.ps1 -Provision`), so the
  provisioned runtime run is left to the required `dm-tier` CI job above.
- Reference-derived, not yet observed locally: the wide diagnostics entrypoints
  now run through the DM. `SQLGetDiagRecW` is expected to return the UTF-16
  `HY000` record with its unit-count `TextLengthPtr`; `SQLGetDiagFieldW` is
  expected to return `SQL_DIAG_SQLSTATE` with a 10-byte `StringLengthPtr` and
  truncate `SQL_DIAG_MESSAGE_TEXT` pair-safely. This is the wide-entrypoint
  coverage for diagnostics; confirm it with the provisioned run.
- Isolation gap resolved by `6-dm-cleanup-childless-dbc`: the connected-DBC
  free check allocated a live statement first, so the direct host would also
  return `HY010` for the live child, and the check could not isolate the DM's
  connected-state screen from the host's live-child rule. The tier now frees a
  childless connected DBC first (expecting `HY010` and a still-valid DBC, with
  a `NOTE` because the direct host frees it), then repeats the check with a
  live statement. The direct host still frees a childless connected DBC, while
  the reference marks the DM's before-disconnect `HY010` as `(DM)`; the host
  behavior stays as is.
- Open: the config-failure diagnostic path stays open. The standard provisioned
  run points at a healthy registry driver key, so it cannot exercise a driver
  whose configuration is missing; the `IM004`-through-DM item above remains
  open.
- Expected: the reference's `(DM)` `HY010`/`08003` rules and the direct-ABI
  host rules for the wide diagnostics fields. The tier prints a `NOTE` beside
  the childless connected-DBC free and takes the failure path if the DM stops
  returning `HY010`.
- Local validation (task `6-dm-ci`): the permission layer blocked invoking
  `test-dm.ps1` entirely, including the unprovisioned skip path, so the skip and
  `-RequireRun` behavior and the provisioning/cleanup contract were reviewed by
  inspection only. The pull request's own `dm-tier` check is the first
  provisioned run.
- Needed: the required `dm-tier` CI job is the confirming run; its first result
  is the pull request's own `dm-tier` check. Do not treat the reference-derived
  expectations as confirmed until that run passes; no host change.
- Updated (2026-12-11, task `7-dm-wide-diagnostics-provisioned-run`): the
  provisioned run is still unavailable to the queue architect session. It is
  medium-integrity with no HKLM driver registration, and script execution and
  registry access are approval-blocked, so
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` cannot be
  executed here. This task's change is documentation-only, so the `changes`
  job reports `docs_only=true` and the `ABI tests` job and the `dm-tier` gate
  are skipped on its own pull request; nothing in that run prints the checks.
  The authoritative provisioned run is therefore the most recent code-bearing
  run of the default DM tier: PR #459's `ABI tests` job,
  https://github.com/flex-connect/flex-odbc/actions/runs/48890256568/job/150356942006,
  which ran the exact command on `windows-latest` and prints each diagnostics
  and cleanup check's `PASS` line (the childless connected-DBC step also
  prints a `NOTE` with its observed SQLSTATE); its `dm-tier` gate passed. The
  entry stays open with that run's link, as the fallback requires, because
  those lines are readable only in the job log. Close it once the three
  `HY010` cleanup steps (free the ENV with a live DBC, free the childless
  connected DBC, free the DBC with a live statement), the second-disconnect
  `08003`, and the ANSI/wide diagnostics `PASS` lines are copied here and the
  observations are confirmed consistent. The direct-FFI host rules, the wide
  diagnostics contract, and every host state are unchanged.

### 2026-12-02 — Power BI Import trace pins the Phase 4/5 gap as PENDING, not failure — resolved (2026-12-12)
- Found by: coder, while implementing `tools/client-simulator`
- Observed: the captured Power BI Desktop Import sessions
  (`test-data/power-bi/import/power-bi-import.json`, threads `7250-48a4` and
  `18f4-66cc`) call the wide entrypoints and `SQLGetInfoW`, `SQLGetFunctions`,
  `SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and `SQLMoreResults`. As of
  2026-12-05 direct replay of the checked-in fixture (Rust sample sidecar)
  reports 220 PASS (53 unasserted: the trace lost the EXIT record), 0 DIFF,
  8 PENDING, 0 FAIL; the PENDING set is `SQLSetConnectAttrW`,
  `SQLSetStmtAttrW`, `SQLMoreResults` (two each) and the DM-screened
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` (two). `SQLGetInfoW`,
  `SQLGetFunctions`, and the `SQL_ATTR_LOGIN_TIMEOUT` `SQLSetConnectAttrW`
  calls are now PASS.
- The trace also probes `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW`/
  `SQLForeignKeysW`/`SQLGetTypeInfo` on Power BI's metadata threads. Those calls
  **are** in the raw `SQL.LOG` (6/5/4/7/3 occurrences, with full ENTER/EXIT
  records), but `extract` selects only the last two threads that execute a
  table SELECT, so they are not among the two data-session steps; they are
  recorded in `knownMissingFunctions`, which replay filters through
  `direct::supports_call`.
- Correction (2026-12-05): the earlier note here said those catalog calls
  "appear in `knownMissingFunctions`, not as steps" because they were absent
  from the source. They are present in the trace; the extractor simply does not
  select their threads. `SQLGetTypeInfo` and `SQLGetDiagRecW` do occur without
  a surrounding session, so they could not be replayed even if selected.
- Expected: `docs/test-specs/phase-4/power-bi-import-trace.md`; Phase 4 adds
  `SQLGetInfo`/`SQLGetFunctions`/attributes/`SQLMoreResults`, Phase 5 adds the
  wide forms.
- Needed: keep the fixture as a regression input and update the spec's counts
  when the replay changes. Extracting the catalog threads is a separate,
  bounded follow-up (see the next item), not required for this fixture's value.
- Deferred (2026-12-05, user decision): option A — accept the current fixture
  as the acceptance record and keep its prose accurate. Extending `extract` to
  select catalog threads and mapping Power BI's catalog queries onto the sample
  catalog is option B, a bounded follow-up only if the metadata path should be
  exercised for real.
- Resolved (2026-12-12, task `7-simulator-attribute-replay`): direct replay now
  dispatches `SQLSetConnectAttrW` and `SQLSetStmtAttrW`, forwarding the captured
  `ValuePtr` as the pointer value itself with the captured `StringLength`, so
  the Import fixture reports 226 PASS (53 unasserted: the lost EXIT record),
  0 DIFF, 0 FAIL, and 2 PENDING; the PENDING set is only the two DM-screened
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` calls. The DirectQuery fixture
  reports 396 PASS (1 unasserted) / 2 PENDING the same way; the unasserted step
  is the trailing fetch (`349-fetch`) of a parameterized statement whose row
  count depends on bound values the trace does not record (curated
  2026-12-14, task `java-power-bi-gaps`). The fixtures stay
  frozen and `knownMissingFunctions` still names the wide calls; both trace
  specs pin the counts. The catalog-thread follow-up below remains open.
- Option B outline (if taken): (1) let `extract` take the catalog-thread ids
  `164c-8b08`, `763c-3604`, `b14-7548`, `58e0-7334`, `6434-42b0`, `4e34-2f38`,
  `7f44-7100`, `818c-4128` (they are all `Microsoft.Mashu`); (2) add catalog
  filter fields to `StepArgs` (`column` currently means a column *number*) and
  extract them in `trace.rs`; (3) add `tables`/`columns`/`get_type_info` to the
  simulator `Backend` trait over `DriverApi` (already present) for both
  `DirectBackend` and `DmBackend`; (4) map each captured catalog query to a
  sample `sampleSql`, as the two data sessions already do. Do not half-dispatch
  a catalog call: a PENDING that names the missing function is more honest than
  a PASS that did not execute it.
- Resolved (2026-12-12, task `7-simulator-catalog-replay`): the catalog
  metadata path is replayed for real. `extract --sessions <id,...>` selects
  explicit threads; `SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`,
  `SQLForeignKeysW`, `SQLGetTypeInfo`, and `SQLGetDiagRecW` are marked `direct`
  and carry their captured filter fields, and replay dispatches them. The new
  DirectQuery catalog fixture
  (`test-data/power-bi/direct-query/power-bi-directquery-catalog.json`, threads
  `68dc-3d10`, `1d78-701c`, `be4-1f34`, 257 steps) reports 254 PASS, 0
  unasserted, 0 DIFF, 0 FAIL, and 3 PENDING (the DM-only pooling sets). This
  covers the follow-up because it exercises all six metadata entrypoints and
  the metadata-to-data handoff on the same capture, so selecting the Import
  trace's catalog threads would add no new dispatch coverage; the Import
  fixture keeps option A's acceptance record and its `knownMissingFunctions`
  stays frozen.
- Coverage deviation: the capture's `SQLNumResultCols` after `SQLColumnsW` is
  29 and after `SQLGetTypeInfo` is 20, while the host implements the reference
  widths 18 and 19. The fixture asserts those steps on their return codes only;
  the representative first result column exists in both widths. The mock's
  sample catalog has no SQL Server catalog name, so the retained catalog calls
  are the ones whose rows can be modeled; captured row text and message text
  are never asserted.

### 2026-12-02 — DirectQuery trace and fixture are not captured yet — resolved (2026-12-12)
- Found by: coder, while implementing the client simulator
- Observed: only Import mode is captured. The simulator and fixture schema are
  generic, but there is no DirectQuery `SQL.LOG`, fixture, or expected call
  sequence.
- Expected: the tool plan treats DirectQuery as the next capture; the DM tier
  will eventually replay both through `odbc32.dll`.
- Needed: capture a DirectQuery load, extract
  `test-data/power-bi/direct-query/<fixture>.json`, and add it to the simulator
  tests once the capture exists; no code change is expected beyond the fixture.
- Resolved: the DirectQuery load is captured and extracted to
  `test-data/power-bi/direct-query/power-bi-directquery.json`; the mock answers
  its nine statement shapes from `direct-query/direct-query-cases.json`, and
  `tools/client-simulator/tests/replay_direct.rs` replays it with 0 DIFF and 0
  FAIL. Bound values are synthesized (the trace prints the value pointer), and
  the captured row counts are modeled rather than re-evaluated. The
  catalog/preview threads remain a bounded follow-up, recorded with the Import
  catalog-thread item above. Spec:
  `docs/test-specs/phase-4/power-bi-directquery-trace.md`.

### 2026-12-02 — The DM classifies flex-odbc as ODBC 2.x and remaps date/time/timestamp C types — resolved (pre-connect classification)
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: through the 64-bit Windows DM (manually registered driver/DSN, Rust
  sample sidecar), `SQLBindCol(stmt, 4, SQL_C_TYPE_TIMESTAMP, ...)` logs
  `SWORD 93 <SQL_C_TYPE_TIMESTAMP>` at the DM level, but the driver receives C
  type 11 and returns `HY003` ("Invalid application buffer type: C type 11").
  The DM therefore treats flex-odbc as an ODBC 2.x driver and maps the 3.x
  timestamp C type to the 2.x identifier. With `created_at` bound as
  `SQL_C_CHAR`, the rest of the flow (connect, execute, metadata,
  SLONG/WCHAR/CHAR/BIT/DOUBLE binds, fetch, `SQLGetData`, `SQLRowCount`,
  truncation, NULL, teardown) runs green.
- Expected: a 3.x driver exposes `SQLGetInfo(SQL_DRIVER_ODBC_VER)`, which the DM
  uses to decide ANSI/Unicode and 2.x/3.x mapping; without it the DM falls back
  to 2.x behavior.
- Observed after Phase 4's ANSI `SQLGetInfo` landed: the DM's internal probe is
  `SQLGetInfo(SQL_DRIVER_ODBC_VER, BufferLength 12)` on the
  **allocated-but-unconnected** DBC (`connected = false`). The host follows the
  reference's open-connection rule and returns `08003`, so the DM still
  classifies 2.x and answers the application's `SQLGetInfo(77)` with its cached
  `"02.00"`. The probe is not in the DM trace (a driver-side diagnostic print
  observed it). A scratch build that answered host-owned info pre-connect made
  the DM return `"03.52"` and clear the `SQLDriverConnect` warning, but the next
  `SQLExecDirect` faulted (see the item below).
- Needed: decide whether to answer driver-owned info types (at least
  `SQL_DRIVER_ODBC_VER`) before connect, which the reference forbids (`08003`
  except `SQL_ODBC_VER`) but the Windows DM requires for 3.x classification.
  That relaxation alone is not enough: the DM's 3.x path faults at
  `SQLExecDirect`, so it must land with the fix for the next item. The
  reference-faithful `08003` stays until then.
- Confirmed and pinned (2026-12-08, task `6-dm-3x-exec-direct-fault`): the
  opt-in DM run now binds `created_at` as `SQL_C_TYPE_TIMESTAMP` and checks the
  fetched `SQL_TIMESTAMP_STRUCT` against the `customer_types` baseline, so the
  C type reaching the driver as 93 (rather than the 2.x rewrite to 11) is
  asserted on every provisioned run
  (`docs/test-specs/phase-6/dm-3x-classification.md`). The pull request's
  `dm-tier` job is the confirming run. The first-run trace is
  `%TEMP%\flex-trace\SQL.LOG.timestamp-c-type-11`; the pre-connect probe trace
  is `%TEMP%\flex-trace\SQL.LOG.getinfo-relax`; the demo source is
  `%TEMP%\flex-trace\demo` on the developer machine (not checked in).
- Decision (user, 2026-12-02): **defer the DM 3.x classification path.** Keep
  the reference-faithful `08003` and the DM's 2.x behavior until the 3.x path
  below is understood and a broader 3.x surface exists. No driver change is
  made for it in the `SQLGetInfo` PR; revisit after Phase 4/5 surface work.
- Resolved (user, 2026-12-07): answer host-owned `SQLGetInfo` values on an
  allocated-but-never-connected DBC and keep `08003` after a later disconnect.
  This is the DM-required deviation from the reference's open-connection rule
  (PR #194); forwarded `SQL_DBMS_NAME`/`SQL_DBMS_VER` still require a
  connection. The DM tier now exercises the 3.x path; the `SQLExecDirect` fault
  in the next item was retested and pinned against the current wide/attribute
  surface (PR #258).

### 2026-12-02 — The DM's 3.x path faults at SQLExecDirect before the driver is entered — resolved (retest pinned by the provisioned DM tier)
- Found by: architect, while validating the SQLGetInfo DM classification
- Observed: a scratch release build that answered host-owned `SQLGetInfo` types
  before connect made the DM classify flex-odbc as ODBC 3.x (`"03.52"`, no
  `SQLDriverConnect` warning). The first `SQLExecDirect` then access-violated
  (`0xC0000005`) inside the demo process **before** the driver's
  `SQLExecDirect` was entered (the entry diagnostic never printed). The DM trace
  (`%TEMP%\flex-trace\SQL.LOG.getinfo-relax`) ends at `ENTER SQLExecDirect`
  with no `EXIT`. The untouched demo reproduces; tracing and driver-side prints
  located the fault in the DM/odbc32 boundary, and no native debugger was
  available to capture a stack.
- Expected: a 3.x-classified driver must satisfy the DM's 3.x statement path.
  The untested candidates are the statement-attribute exports (the ANSI
  `SQLGetStmtAttr`/`SQLSetStmtAttr` now exist; the wide `SQL...W` forms the DM
  may call internally do not), `SQLGetFunctions`, and the wide
  `SQL...W` entrypoints. The direct-ABI tiers never exercise `odbc32`.
- Needed (2026-12-02): capture a native stack (cdb or a WER local dump) and
  identify the missing entrypoint before relaxing the pre-connect check. Likely
  pairs with Phase 4 attributes/`SQLGetFunctions` and/or Phase 5 wide
  entrypoints; do not ship the pre-connect relaxation alone. Out of scope for
  the ANSI `SQLGetInfo` PR.
- Decision (user, 2026-12-02): **deferred.** Do not pursue the DM 3.x path in
  the current Phase 4 slices; keep this item open as the prerequisite for the
  DM tier. Revisit when the attribute/wide-entrypoint surface is wider, or when
  a debugger is available to identify the faulting entrypoint.
- Updated (2026-12-08, task `6-dm-3x-exec-direct-fault`, PR #258): retested on
  the current surface. Since the pre-connect `SQLGetInfo` answer landed (PR
  #194), every provisioned `dm-tier` run classifies flex-odbc as ODBC 3.x (the
  host now reports `"03.50"`; the capture's `"03.52"` is SQL Server's value)
  and drives ANSI `SQLExecDirect` and `SQLExecDirectW` through `odbc32.dll`;
  those merges passed, so the pre-driver access violation no longer reproduces.
  The retest is now pinned in the opt-in DM run: PR #258 pinned the `03` major
  version, and PR #266 tightened the assertion to the exact
  `SQLGetInfo(SQL_DRIVER_ODBC_VER)` text `"03.50"`; it also binds
  `SQL_C_TYPE_TIMESTAMP` (93) through the DM and then executes both statement
  entrypoints on that connection
  (`docs/test-specs/phase-6/dm-3x-classification.md`). The missing entrypoint
  cannot be named retroactively: no native stack was captured and the fault no
  longer reproduces, so the resolution is attributed to the widened
  attribute/`SQLGetFunctions`/wide-entrypoint surface, not to one export. The
  local session could not run the provisioned tier (medium integrity, so no
  HKLM driver key; no cdb/procdump; registry inspection blocked), so the pull
  request's `dm-tier` job was the confirming run. If a future run faults, reopen
  this item with its last `PASS` line and the `ENTER SQLExecDirect` trace
  boundary; a native stack is still needed to name the entrypoint.
- Needed: no driver or host change. The DM-required pre-connect
  host-owned `SQLGetInfo` answer (PR #194) remains the only deviation from the
  reference's open-connection rule; do not relax it further or widen the DM
  skip set to work around a fault.

### 2026-12-02 — The DM screens cursor sequencing before the driver — resolved
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: after `SQLExecDirect` + `SQLFetch` left a cursor open, a second
  `SQLExecDirect` on the same statement returned `SQL_ERROR`/`24000` from the
  DM without reaching the driver. Calling `SQLCloseCursor` first succeeds. The
  direct-ABI tiers do not screen this, so they cannot catch it.
- Expected: the Driver Manager's per-handle function-sequence rules require the
  cursor to be closed before a new statement on the same handle; applications
  observe `24000`.
- Needed: encode the sequence in the DM-tier scenarios/spec (close the cursor
  before re-executing); no driver change. First-run trace:
  `%TEMP%\flex-trace\SQL.LOG.flow-with-24000`.
- Resolved (task `6-dm-cursor-sequencing`): the DM tier now runs the frozen
  sequence (execute, fetch one row, second execute -> `SQL_ERROR`/`24000`
  DM-screened, close cursor, re-execute) and prints
  `PASS  query (cursor sequencing)`; the direct-ABI `SQLExecDirect` replacement
  and the prepared `SQLExecute` `24000` are unchanged.

### 2026-12-02 — The DM uses Unicode entrypoints internally — resolved
- Found by: architect, while running the first DM-mediated end-to-end demo
- Observed: the demo calls the ANSI exports, but the DM trace records
  `SQLDriverConnectW` and `SQLGetDiagRecW`; the DM thunked to the driver's ANSI
  exports and the flow succeeded. A Unicode application will need the wide
  `SQL...W` entrypoints and their `SQLWCHAR` semantics directly.
- Expected: the DM's ANSI/Unicode thunking is lossy and version-dependent;
  Phase 5 implements the wide entrypoints.
- Needed: add at least one wide-entrypoint application case to the DM tier once
  Phase 5 lands; no driver change in this slice.
- Resolved (task `6-dm-wide-entrypoint-case`): the DM tier now drives
  `SQLDriverConnectW` and `SQLColAttributeW` through `odbc32.dll` and asserts
  the SQLWCHAR argument, truncation, and diagnostic semantics; no driver
  change.

## SQLBindParameter (Phase 3)

### 2026-12-15 — ODBC 2.x numeric C identifiers are outside the known-C-type set — resolved (2026-12-17, task `10-type-binding-conformance`)
- Found by: tester, on `3-sql-bind-parameter-input-conversion`
- Observed: the C to SQL: Numeric table names the ODBC 2.x numeric identifiers
  `SQL_C_LONG` (4), `SQL_C_SHORT` (5), and `SQL_C_TINYINT` (-6). The shared
  `is_known_c_type` (`sdk/src/odbc/convert/types.rs`) listed only the 3.x family
  (`SQL_C_SLONG` -16, `SQL_C_SSHORT` -15, `SQL_C_STINYINT` -26), so binding a
  2.x numeric identifier was `HY003` before conversion, and the frozen matrix
  used `SQL_C_SLONG` for the 2.x `SQL_C_LONG` row.
- Expected: the 2.x numeric names share their 3.x conversion rows, like
  9/10/11 do for the datetime identifiers (spec "Table selection and ODBC 2.x
  aliasing").
- Resolved: `is_known_c_type` accepts 4/5/-6 and
  `normalize_output_c_type` maps them to the signed 3.x layouts before every
  output conversion (`SQLGetData`, `SQLBindCol`, the fetch write-back, and the
  output-parameter write-back); the descriptor keeps the application's
  identifier. The input gate already accepted them. No conversion-row change was
  needed.

### 2026-12-15 — Conversion error messages echo the bound character value — open
- Found by: reviewer, on `3-sql-bind-parameter-input-conversion`
- Observed: `character_date_text`, `character_time_text`, `timestamp_text`, and
  the numeric-literal path put the bound text (`parameter text {text:?}`) into
  the diagnostic message, so a value bound where a numeric or datetime value is
  expected is readable through `SQLGetDiagRec`. The message shape predates this
  slice (present on `main`); the slice widens the set of conversions that can
  emit it.
- Expected: a conversion diagnostic describes the failure without reproducing
  the application's bound value.
- Needed: drop the value from the conversion messages (or redact it) in a
  separate fix PR across the parameter conversion paths (D4, a pre-existing
  defect gets its own change).

### 2026-12-15 — The APD reports the concise type for `SQL_DESC_TYPE` and rejects `SQL_DESC_DATETIME_INTERVAL_CODE` — open
- Found by: tester, on `3-sql-bind-parameter-2x-c-ids`
- Observed: the SQLBindParameter reference's *ValueType* section says a datetime
  `ValueType` sets the APD record's `SQL_DESC_TYPE` to `SQL_DATETIME`, its
  `SQL_DESC_CONCISE_TYPE` to the concise datetime C type, and its
  `SQL_DESC_DATETIME_INTERVAL_CODE` to a subcode. The host's `SQLGetDescField`
  on the APD returns the concise value (9/10/11, and already 91/92/93) for
  `SQL_DESC_TYPE` and `HY091` for `SQL_DESC_DATETIME_INTERVAL_CODE`; `SQLGetDescRec`
  reports `TypePtr` 9/10/11 with `SubTypePtr` 0 because `ColumnFamily::of` and
  `derived_datetime_interval_code` know only the 3.x identifiers.
- Expected: `SQL_DESC_TYPE` = `SQL_DATETIME` and `SQL_DESC_DATETIME_INTERVAL_CODE`
  = `SQL_CODE_DATE`/`SQL_CODE_TIME`/`SQL_CODE_TIMESTAMP` for a datetime C type,
  per the reference.
- Needed: a descriptor-reporting change in `sdk/src/odbc/descriptor.rs` and the
  `SQLGetDescField`/`SQLGetDescRec` paths it feeds, for both the 3.x and 2.x
  identifiers. It is a pre-existing descriptor-reporting defect, not specific
  to 9/10/11, so it gets its own change (D4); `3-sql-bind-parameter-2x-c-ids`
  freezes only the green `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_OCTET_LENGTH`
  behavior.

### 2026-12-15 — ODBC 2.x C identifiers bind but the SQL-to-C output path does not alias them — resolved (task `2-sql-get-data-2x-c-ids`)
- Found by: reviewer, on `3-sql-bind-parameter-input-conversion`
- Observed: `SQL_C_DATE` (9), `SQL_C_TIME` (10), and `SQL_C_TIMESTAMP` (11)
  are now in the shared `is_known_c_type`, so `SQLBindCol`, `SQLGetData`, and an
  output or input/output `SQLBindParameter` accept them. The SQL-to-C path
  (`sdk/src/odbc/convert/to_c.rs` and `temporal.rs`) still matches only
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93), so a 2.x C target binds and
  then fails at fetch or output write-back with `07006` instead of converting.
- Expected: the ODBC 2.x names share the same conversion rows and behavior as
  their 3.x equivalents (spec "Table selection and ODBC 2.x aliasing"); a
  `SQL_C_DATE` output target should convert exactly like `SQL_C_TYPE_DATE`.
- Needed: alias 9/10/11 to 91/92/93 in the SQL-to-C output path, in the
  output-conversion slice. That aliasing is a separate change (D18, one function
  per PR); the input matrix here does not change and `is_known_c_type` stays
  as-is.
- Resolved: `sdk/src/odbc/convert/to_c.rs` normalizes 9/10/11 to 91/92/93
  before dispatch, so `SQLGetData`, the `SQLBindCol`/`SQLFetch` write-back, and
  output-parameter write-back share the same 6/6/16 layouts, conversion rows,
  and SQLSTATEs as the 3.x identifiers. `is_known_c_type` and the input matrix
  are unchanged (spec section "ODBC 2.x datetime C identifiers
  (SQL_C_DATE/TIME/TIMESTAMP) (Phase 2, host-local)").

### 2026-12-02 — Bound parameter values are not sent at execute — resolved
- Found by: architect, while completing the Phase 3 host-local slice
- Observed: `SQLBindParameter` stores the APD binding and `SQLExecute`/`SQLExecDirect`
  do not read it; the wire protocol carries no parameter values and the samples
  do not parse `?` markers. A statement whose SQL contains markers still executes
  as text.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  requires the driver to send bound values (or data-at-execution) at execution
  time.
- Decision (architect, ADR 0004): `ExecDirectRequest` and `ExecuteRequest` carry
  `repeated Parameter { number, sql_type, value }` with a typed `Cell`; the host
  snapshots the APD at execution and converts each C value to the bound SQL
  type, and the mock substitutes each marker with the value's SQL literal.
- Needed: none for the host and mock. Sample substitution and the remaining
  conversion pairs are tracked below.

### 2026-12-03 — The samples do not substitute parameters — resolved
- Found by: architect, on the parameter-execution slice
- Observed: the host sends `repeated Parameter` and the mock substitutes each
  `?` marker; the Rust, C#, and Java samples ignore the field and execute the
  text with its markers, so a parameterized statement against a sample cannot
  return the bound row.
- Expected: a sidecar executes the statement with the values the application
  bound at execution time.
- Decision (architect): each sample renders each bound `Cell` value as a SQL
  literal and replaces the `?` markers in `exec_direct`/`execute` before query
  normalization, mirroring the mock. `OdbcBackend` substitutes literals too so
  both C# backends share one rule. A marker/count or number mismatch is
  `07002`; binary values are `HYC00`.
- Needed: none. The per-sample unit tests cover direct execution, per-execute
  rebinding, and the mismatch state; a cross-implementation harness scenario is
  tracked below.

### 2026-12-03 — No cross-implementation scenario binds a parameter — resolved
- Found by: architect, after adding sample substitution
- Observed: the sample unit tests cover parameter substitution, but the
  cross-implementation harness (`--library`/`--dll`) runs only the golden
  function and query baselines, none of which carries a `?` marker.
- Expected: the same parameterized statement should return the same row through
  the mock and through every sample.
- Decision (architect): a new `--parameters` tier consumes the hand-authored
  `test-data/expected/parameter-baselines.json`, whose case format carries each
  bound value's C type, SQL type, size, digits, and typed value. The runner
  binds with `SQLBindParameter(SQL_PARAM_INPUT)`, executes with
  `SQLExecDirect`, and reuses the query tier's fetch and row comparison. The
  `customer_lookup_carol` and `customer_lookup_frank` cases target the one
  parameterized shape the mock and every CSV sample substitute; the expected
  names come from the captured `customer_types` case.
- Needed: none. The mock conformance test and the Rust, C#, and Java sample
  waves run the tier, and `--replay`/`--queries` are unchanged.

### 2026-12-03 — Parameter conversion covers a subset of the reference matrix — resolved
- Found by: architect, while implementing ADR 0004
- Observed: the host converts character (including character-to-decimal and
  character-to-timestamp, landed 2026-12-10), fixed integer (including the full
  unsigned 64-bit range), approximate, bit, and timestamp C values to character,
  integer, approximate, bit, decimal, and timestamp SQL targets, with the
  reference's truncation states. Date/time SQL targets, approximate-to-decimal,
  and binary values are `HYC00`.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  defines the full C-to-SQL conversion table, including the date/time targets.
- Needed: pin the remaining date/time-target, approximate-to-decimal, and binary
  conversions (a SQL Server capture is preferable).
- Resolution (2026-12-15): the input-conversion matrix in
  `sdk/src/odbc/convert/parameter.rs` implements the character, exact-numeric,
  approximate, bit, binary, date, time, and timestamp C sources across the
  character, exact-numeric, approximate, bit, binary, date, time, and timestamp
  SQL targets, including the ODBC 2.x C identifiers 9/10/11 and the reference's
  `07006`/`HYC00` family-check precedence before the value and length states.
  `SQL_C_NUMERIC`, `SQL_C_GUID`, the interval C and SQL types,
  character-to-binary, and any other defined-but-unimplemented pair stay
  `HYC00`; a pair the reference's tables do not define is `07006`. Pinned by the
  frozen `test-harness/tests/statement_parameter_conversions.rs` scenarios and
  the module's host unit tests.

### 2026-12-02 — No SQL Server capture for the Phase 3 functions — resolved
- Found by: tester, while writing `docs/test-specs/phase-3/sql-bind-parameter.md`
- Observed: `tools/sqlserver-baseline` had no `SQLBindParameter` P/Invoke wrapper
  or bind-helper arguments, and the SQL Server container credentials were not
  available to the agent.
- Expected: the reference pages cited in the spec.
- Resolution (2026-12-11): the three P/Invoke wrappers already landed with the
  Phase 0 marker fixture; this slice adds the `SQLBindParameter` wrapper
  constants and the `ScenarioContext.BindParameter` arguments (input/output
  kind, optional null value pointer, optional indicator value, optional
  `BufferLength`). `dotnet run --project tools\sqlserver-baseline -c Release --
  functions --no-load` captured 22 new `bind_parameter_*` scenarios against SQL
  Server 2022 through the legacy `SQLSRV32` driver (version 10.00.26100) and
  regenerated `test-data/expected/function-baselines.json`. The capture is
  recorded in the spec's "Captured SQL Server scenarios" table; the differing
  expectations are the open entries below (the null indicator, output/data-at-
  execution, and `DecimalDigits`/`ColumnSize`).
- Capture note: the Driver Manager screens an unknown `ValueType` with `HY003`
  before the driver, although the reference assigns that check to the driver;
  `bind_parameter_unknown_value_type` is therefore recorded as flex/dm.

### 2026-12-03 — SQLNumParams reports the prepared text's marker count — resolved
- Found by: architect, on the user's direction (placeholder until sidecar
  parsing)
- Observed: after a successful prepare the host reported 0 whether or not
  anything was bound; it was a placeholder, not the marker count.
- Expected: the [SQLNumParams
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17)
  defines the answer as the IPD `SQL_DESC_COUNT`, i.e. the markers in the
  statement. Bindings do not define it.
- Resolution: the host counts the markers in the text a successful prepare
  stored (`sdk/src/odbc/parameters.rs`), skipping string literals, quoted and
  bracketed identifiers, and `--`/`/* */` comments; bindings do not change the
  count, and `HY010` precedes it. `statement_bind_parameter` and the ABI tier
  cover the count.

### 2026-12-03 — The samples answer SQLDescribeParam with HYC00 — resolved
- Found by: architect, on the user's direction (sidecar-backed, mock only)
- Observed: `SQLDescribeParam` forwards `describe_param` to the sidecar. The
  mock parses the prepared text's `?` markers and returns a deterministic
  record per parameter; the three CSV samples did not parse markers and
  answered `HYC00` "parameter metadata is not implemented".
- Expected: the [SQLDescribeParam
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  reads the IPD fields populated from the data source; a backend that cannot
  describe a parameter may return `HYC00`.
- Resolution: the Rust, C#, and Java `CsvBackend`s scan the stored prepared text
  for markers outside single-quoted strings and report `VARCHAR(10 * n)`,
  decimal digits 0, and nullable, matching the mock; an unprepared statement is
  `HY010`, a disconnected connection `08003`, and a number below 1 or past the
  markers `07009`. Each sample has unit tests and the router dispatch is
  covered. The C# `OdbcBackend` still answers `HYC00` because
  `System.Data.Odbc` exposes no parameter metadata before execution. Value
  substitution at execute now matches the mock (see the resolved entry above).

### 2026-12-03 — SQLDescribeParam after SQLExecDirect is HY010 — resolved
- Found by: architect, while wiring the sidecar-backed describe
- Observed: the host accepts `SQLDescribeParam` only after a successful
  `SQLPrepare`; a directly executed statement is `SQL_ERROR`/`HY010`. The
  statement does not retain the `SQLExecDirect` text, so the request could not
  name it.
- Expected: the [SQLDescribeParam
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  lists `HY010` for a call "before calling SQLPrepare or SQLExecDirect", so
  describing a directly executed statement is permitted.
- Resolution: a successful `SQLExecDirect` retains its original query text on
  the statement while the cursor is live, and `SQLDescribeParam` is permitted
  when the statement is prepared or has that retained text. Closing the cursor
  (`SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`), preparing, or a failed execute
  clears it, restoring `HY010`; prepared-statement behavior is unchanged. The
  mock and the three CSV samples retain the same text and clear it on statement
  free and disconnect. `statement_bind_parameter` covers the three direct
  execute scenarios.

### 2026-12-02 — SQLBindParameter requires StrLen_or_IndPtr for input parameters — resolved (2026-12-15, task `3-sql-bind-parameter-null-indicator`)
- Found by: tester, while writing the Phase 3 spec
- Observed: a null indicator with a non-null value is `HY009`, because a NULL
  value could not otherwise be expressed.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  `HY009` covers a null value pointer *and* a null indicator; a non-null value
  with a null indicator is not an error there. The 2026-12-11 SQLSRV32 capture
  confirms it: a null `StrLen_or_IndPtr` with a non-null value binds
  successfully (`bind_parameter_null_indicator`), and a null value with an
  ordinary length indicator (9) also binds (`bind_parameter_null_value_ordinary_indicator`).
  Both replay scenarios are `PENDING_REPLAY`.
- Needed: accept a null indicator for a non-null fixed-length or non-null value
  when the execution path can express "not NULL"; keep the narrow rejection
  until then. The host's `HY009` for a null value with an ordinary indicator is
  host-defined: the reference defines `HY009` only for both null pointers and is
  otherwise silent.
- Resolved (2026-12-15, task `3-sql-bind-parameter-null-indicator`): a null
  `StrLen_or_IndPtr` with a non-null value binds for input, input/output, and
  output; the execute path reads character data to its NUL terminator and a
  fixed C type at its C size. `SQL_PARAM_OUTPUT` with both pointers null still
  discards the value, and a null value with an ordinary indicator stays the
  host-defined `HY009`. `bind_parameter_null_indicator` moves to the golden set;
  `bind_parameter_null_value_ordinary_indicator` stays `PENDING_REPLAY`.

### 2026-12-02 — Output parameters and data-at-execution are not implemented — output values and data-at-execution resolved; streamed kinds open
- Found by: tester, while writing the Phase 3 spec
- Observed: `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT`, and the ODBC 3.8
  streamed kinds return `SQL_ERROR`/`HYC00`. A `SQL_PARAM_INPUT` with a null
  value and a data-at-execution indicator is accepted at bind, but
  `SQLParamData`/`SQLPutData` are not exported, so `SQLExecute`/`SQLExecDirect`
  report `SQL_ERROR`/`HYC00` without sending a request.
- Capture (2026-12-11, SQLSRV32): `SQL_PARAM_OUTPUT` and
  `SQL_PARAM_INPUT_OUTPUT` bind successfully (`bind_parameter_output_kind`,
  `bind_parameter_input_output_kind`), so the host's bind-time `HYC00` was a
  deviation. The legacy Driver Manager rejects the two streamed kinds with
  `HY105` (`bind_parameter_streamed_output_kinds`), contradicting the reference,
  which defines them and notes "the driver manager will not generate an error
  for an invalid SQL type". A null value with `SQL_DATA_AT_EXEC` (value -2)
  binds successfully, so `bind_parameter_null_value_data_at_exec` replays green.
- Resolved (2026-12-11, `feat/bind-parameter-output`): the bind-time `HYC00` for
  `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT` is gone. The host now binds both
  kinds, sends the direction as `Parameter.input_output_type`, and writes the
  sidecar's `OperationResponse.output_parameters` back through the SQLGetData
  SQL-to-C matrix after a successful reply (NULL/absent -> `SQL_NULL_DATA`,
  `01004` truncation, the SQLGetData conversion SQLSTATEs, and no write-back on
  a failed reply). Output support is capability-negotiated by
  `HelloResponse.supports_output_parameters`; a sidecar without it makes execute
  `HYC00` before any frame. `bind_parameter_output_kind` and
  `bind_parameter_input_output_kind` are now golden; the streamed kinds remain
  `PENDING_REPLAY` (DM `HY105`, host `HYC00`).
- Resolved (2026-12-12, `feat/param-data-put-data`): `SQLParamData` and
  `SQLPutData` are exported. A bound input parameter with `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC` makes `SQLExecDirect`/`SQLExecute` return
  `SQL_NEED_DATA` with no request; the host assembles the chunks and sends the
  ordinary parameter snapshot on the final `SQLParamData`. The scenario set is
  golden except `put_data_null_then_data`, which stays `PENDING_REPLAY` for the
  documented capture deviation below.
- Needed: the ODBC 3.8 streamed parameter kinds still return `HYC00`; they are
  a separate surface from data-at-execution.

### 2026-12-15 — SQLSRV32 rejects the SQL_TYPE_DATE/SQL_TYPE_TIME parameter targets with HYC00 — open (capture limitation)
- Found by: tester, while capturing `SQLBindParameter`+`SQLExecute` bound
  values (task `3-sql-bind-parameter-execute-capture`)
- Observed: `SQLBindParameter` with `SQL_C_TYPE_DATE` to `SQL_TYPE_DATE` (91)
  and `SQL_C_TYPE_TIME` to `SQL_TYPE_TIME` (92) returns `SQL_ERROR`/`HYC00`
  ("Optional feature not implemented") from `SQLSRV32.DLL` 10.00.26100. The
  ODBC 2.x concise spellings `SQL_DATE` (9) and `SQL_TIME` (10) are rejected
  the same way. `SQL_C_TYPE_DATE` to `SQL_TYPE_TIMESTAMP` (93) binds and
  executes (`bind_parameter_execute_date_to_timestamp`, Alice's date-cast row).
- Expected: the
  [SQLBindParameter reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  lists `HYC00` for a valid ODBC SQL type identifier the data source does not
  support, which is what `SQLSRV32` reports here, so the failure is the data
  source's limitation, not a host expectation. The host's
  C-to-SQL matrix implements both pairs and returns `SQL_SUCCESS`, and
  `docs/test-specs/phase-3/sql-bind-parameter.md` records both as host-local
  SDK expectations.
- Resolution: none needed in the host. The two scenarios
  (`bind_parameter_execute_date`, `bind_parameter_execute_time`) stop at the
  failed bind and are `PENDING_REPLAY` because the host succeeds where the
  capture errors; the paired `SQL_TYPE_TIMESTAMP` capture covers the temporal
  execute path.
- Remaining gap: no SQL Server capture exists for a successful bind/execute of
  the `SQL_TYPE_DATE`/`SQL_TYPE_TIME` parameter targets; the legacy capture
  driver cannot produce one.
- Status: open as a documented capture limitation.

### 2026-12-15 — Bound-value execute captures need mock-sidecar query modeling — open
- Found by: tester, while reconciling the new `SQLBindParameter`+`SQLExecute`
  captures with the replay
- Observed: six of the thirteen new scenarios replay green
  (`bind_parameter_execute_character_integer`, `_integer`, `_double`,
  `_double_to_decimal`, `_float`, `_null`). The mock sidecar models only the
  `select name from customers where customer_id = ?` literal lookup, so the
  remaining seven fail replay:
  - `_character_varchar` uses a `name = ?` predicate the mock does not model;
  - `_timestamp` uses `created_at = ?` and `_date_to_timestamp` a date cast,
    neither modeled;
  - `_input_output_value` and `_output_value` call
    `{call usp_parameter_echo(?, ?)}`; the mock does not model the call and
    returns deterministic output parameters (`40 + parameter`) instead of the
    procedure's value;
  - `_date` and `_time` are the SQLSRV32 `HYC00` deviation above.
- Expected: the reference and the host bind and execute these values; the
  capture asserts the observed rows and output write-backs.
- Needed: extend the mock's modeled statements with an equality predicate on a
  text column and a temporal predicate, and with a procedure call that echoes
  its input into an output parameter, so the replay can assert these captures.
  The scenarios stay `PENDING_REPLAY` until then.
- Status: open, mock-sidecar replay coverage.

### 2026-12-11 — SQLBindParameter validates DecimalDigits/ColumnSize where the reference ignores them — resolved (2026-12-12, task `3-sql-bind-parameter-validation-scope`)
- Found by: tester, reconciling the SQL Server capture
- Observed: a negative `DecimalDigits` is `SQL_ERROR`/`HY104` for every SQL
  type, and a `ColumnSize` that does not fit the descriptor's `SQLLEN` is
  `SQL_ERROR`/`HY104` for every SQL type.
- Expected: the [SQLBindParameter
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  maps `DecimalDigits` only for `SQL_TYPE_TIME`, `SQL_TYPE_TIMESTAMP`, and the
  interval-second types, and to the scale only for `SQL_NUMERIC`/`SQL_DECIMAL`;
  "for all other data types, the *DecimalDigits* argument is ignored". It maps
  `ColumnSize` only for the character/binary/datetime/interval length and the
  exact/approximate numeric precision; "for other data types, the *ColumnSize*
  argument is ignored".
- Capture (2026-12-11, SQLSRV32): `SQL_INTEGER` with `DecimalDigits = -1`
  (`bind_parameter_negative_decimal_digits_ignored`) and with `ColumnSize =
  SQLULEN` max (`bind_parameter_column_size_ignored_for_integer`) both bind
  successfully. A mapped type agrees with the host: `SQL_DECIMAL` with
  `DecimalDigits = -1` and `SQL_VARCHAR` with the same oversized `ColumnSize`
  are `HY104` (`bind_parameter_negative_decimal_digits_numeric`,
  `bind_parameter_column_size_out_of_range_character`).
- Needed: validate each argument only for the SQL types that map it. The two
  ignored-type scenarios are `PENDING_REPLAY` (`docs/test-specs/phase-3/sql-bind-parameter.md`).
- Resolved (2026-12-12, `fix/sqlbindparameter-validation-scope`): the host
  validates `ColumnSize` and `DecimalDigits` only for the SQL types the
  reference maps and ignores both for every other type; an unrepresentable
  ignored `ColumnSize` records a representable APD placeholder in the binding
  (the value is unused). The two ignored-type scenarios are golden and the
  mapped `HY104` cases are unchanged. The rule-file half is
  `docs/agent-changes/sqlbindparameter-validation-rule.md`; the main session
  applies it and corrects the `.claude/rules/odbc-behavior.md` `SQLBindParameter`
  bullet, which still states both checks for every type.

## SQLParamData / SQLPutData (Phase 3)

### 2026-12-12 — SQLParamData with a null ValuePtrPtr: page omits HY009 — open (reference gap)
- Found by: tester, while writing the Phase 3 data-at-execution spec
- Observed: `SQLParamData(stmt, NULL)` returns `SQL_NEED_DATA` through the
  legacy SQLSRV32 Driver Manager (`param_data_null_value_ptr`); it does not
  report an error for the null output pointer.
- Expected: the [SQLParamData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17)
  SQLSTATE table defines `HY009` only for an invalid use of a null pointer and
  does not name a null `ValuePtrPtr`; the general ODBC rule treats an output
  pointer that the driver must dereference as `HY009` when null. Because the
  page is silent, this is a reference gap, not a capture contradiction.
- Needed: no host change is implied. The scenario is `flex/dm`: the Driver
  Manager owns output-pointer validation and the direct-FFI host is not
  replayed for it, so it stays out of the golden replay. Documented so a later
  host decision starts from the general rule.

### 2026-12-12 — SQLPutData after a SQL_NULL_DATA chunk: HY020 vs SQL_NEED_DATA — resolved (capture deviation; scenario stays PENDING_REPLAY)
- Found by: tester, while writing the Phase 3 data-at-execution spec
- Observed: after a first `SQLPutData` with `SQL_NULL_DATA` for a character
  data-at-execution parameter, a second `SQLPutData` with data returns
  `SQL_NEED_DATA` on SQLSRV32 (`put_data_null_then_data`), not an error.
- Expected: the [SQLPutData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17)
  is explicit: `HY020` is "**SQLPutData** was called more than once since the
  call that returned SQL_NEED_DATA, and in one of those calls, the
  *StrLen_or_Ind* argument contained SQL_NULL_DATA or SQL_DEFAULT_PARAM" — i.e.
  sending data after a NULL chunk is `HY020`. The reference decides, so the
  host must return `HY020`.
- Needed: none beyond following the reference. The scenario is
  `PENDING_REPLAY` because the captured oracle is `SQL_NEED_DATA`; the host
  returns `HY020` and the replay entry records the deviation
  (`docs/test-specs/phase-3/sql-param-data-put-data.md`).
- Resolution: closed 2026-12-15. The host returns `HY020` for data after a
  `SQL_NULL_DATA` chunk (`ConvertError::concatenate_null` in
  `sdk/src/odbc/convert/mod.rs`, reached from the `SQLPutData` handler in
  `sdk/src/odbc/ffi/statement.rs`). The captured `SQL_NEED_DATA` stays a
  permanent capture deviation: `put_data_null_then_data` remains
  `PENDING_REPLAY` in `docs/test-specs/phase-3/sql-param-data-put-data.md`.

### 2026-12-12 — `.claude/rules/odbc-behavior.md` still describes data-at-execution as `HYC00` — open (lane documentation lock)
- Found by: coder, while implementing `SQLParamData`/`SQLPutData`
- Observed: the path-scoped behavior rule still says `SQLBindParameter`
  implements only `SQL_PARAM_INPUT`, with output/input-output and
  data-at-execution as `HYC00`, and its `SQLGetFunctions` bullet gives 61
  supported ids and 89 exported symbols.
- Expected: the rule should describe the input, input/output, and output kinds,
  the host-side data-at-execution flow, and the current surface (64 supported
  ids, 92 exported symbols).
- Needed: a follow-up documentation change; the lane harness forbids writing
  under `.claude/` (the same constraint as the D43–D44 audit entry above).
- Proposal (task `7-rules-doc-sweep`):
  `docs/agent-changes/rules-doc-sweep.md` edits 2 and 3 hold the exact
  verbatim before/after for the `SQLBindParameter` and
  `SQLParamData`/`SQLPutData` bullets, and edit 12 refreshes the counts to 64
  supported ids / 92 exported symbols. Main-session apply step: apply those
  edits, then close this entry.

## SQLBindCol (Phase 2)

### 2026-12-02 — SQLBindCol before execute and the ARD field API are not captured — resolved
- Found by: coder, while implementing `SQLBindCol` (Phase 2)
- Observed: the host accepts a bind before the statement is executed and defers
  the column-number check to the first fetch; a binding to a column past the
  eventual result therefore fails that fetch with `07009`.
  `SQLGetDescField`/`SQLSetDescField` and
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` did not exist, and `SQLSetStmtAttr`/
  `SQLGetStmtAttr` rejected row-wise and offset behavior with `HYC00`, so an
  application could not adjust the ARD or use row-wise binding, arrays, or
  offsets.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  allows binding at any time; descriptor fields and row-wise/array binding are
  ADR 0003 sequencing step 3's `SQLSetStmtAttr`/descriptor work.
- Resolved (2026-12-07, task `5-row-wise-binding`): the descriptor field API
  landed in Phase 5, and `SQL_ATTR_ROW_BIND_TYPE`/`SQL_ATTR_ROW_BIND_OFFSET_PTR`
  now store the ARD `SQL_DESC_BIND_TYPE`/`SQL_DESC_BIND_OFFSET_PTR` headers that
  `SQLFetch` applies in row-wise mode. The pre-execute bind capture remained
  open.
- Resolved (2026-12-15, task `sql-bind-col-pre-execute-capture`): four
  scenarios pin the pre-execute timing. `bind_col_before_exec_direct` and
  `bind_col_before_prepare_execute` bind before execute, succeed with no result
  set, and the next fetch writes the buffer (both replay green).
  `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` bind a column outside
  the eventual result: SQL Server accepts the bind and its fetch also returns
  `SQL_SUCCESS` with an empty indicator, while the reference's `07009` makes
  the fetch an error; the host follows the reference and the scenarios are
  reference-only.
- Needed: none.

### 2026-12-02 — SQLBindCol column out of range: reference 07009 vs capture SQL_SUCCESS — resolved
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_column_out_of_range` binds column 3 of the two-column
  `select customer_id, name from customers order by customer_id` and SQL Server
  returns `SQL_SUCCESS`; the capture shows the ARD count is extended rather
  than rejected.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  lists `07009` (invalid descriptor index) for `ColumnNumber` exceeding the
  maximum number of columns in the result set.
- Decision (architect): follow the reference. The host returns
  `SQL_ERROR`/`07009` for a `ColumnNumber` past the result column count.
  SQL Server's captured `SQL_SUCCESS` is a server deviation, not host
  behavior. The scenario stays named `bind_col_column_out_of_range` and keeps
  its capture but is reclassified `flex`/`dm` (reference-only, never
  replayed); `docs/test-specs/phase-2/sql-bind-col.md` states the host rule.
- Pre-execute form (2026-12-15, task `sql-bind-col-pre-execute-capture`): the
  same deviation appears at fetch time when the bind precedes execute. SQL
  Server accepts the bind (no result set exists yet) and its fetch returns
  `SQL_SUCCESS` with an empty indicator for the missing column; the reference's
  `07009` makes the fetch an error, so the host returns `SQL_ERROR`/`07009` at
  the fetch. `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` are `flex`/`dm`
  reference-only.
- Needed: none; the implementation adds the `07009` check.

### 2026-12-02 — SQLGetData on a bound column is Driver-Manager-screened — resolved
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_get_data_after_fetch` binds column 1, fetches, then calls
  `SQLGetData` for column 1; it returns `SQL_ERROR`/`07009`. SQL Server does
  not advertise `SQL_GD_BOUND` for `SQL_GETDATA_EXTENSIONS`, so the Driver
  Manager applies the bound-column restriction before the driver.
- Expected: the
  [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  marks the bound-column `07009` `(DM)` and permits bound-column reads only
  with `SQL_GD_BOUND`.
- Decision (architect): keep the host's existing `SQLGetData` behavior — it
  reads the buffered cell for the current row regardless of whether the column
  is also bound. The captured `07009` is a Driver-Manager/SQL Server
  restriction, so `bind_col_get_data_after_fetch` stays `flex`/`dm` and
  reference-only; the host adds no bound-column check.
- 3.x DM note (2026-12-07): once the pre-connect `SQLGetInfo` relaxation makes
  the DM classify flex-odbc as ODBC 3.x, the DM no longer screens the bound
  column; the driver reads the cell (the direct-ABI rule) and the DM tier
  accepts either with a `NOTE`. The `07009` capture remains the 2.x-DM
  behavior.
- Needed: none.

### 2026-12-02 — Array binding is not captured — resolved (reference-derived)
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: the fixture covers column-wise, single-row binding only.
  The `SQLSetStmtAttr`/`SQLGetStmtAttr` exports exist but reject
  `SQL_ATTR_ROW_BIND_TYPE` above `SQL_BIND_BY_COLUMN`, `SQL_ATTR_ROW_ARRAY_SIZE`
  above 1, `SQL_ATTR_ROW_BIND_OFFSET_PTR`, and `SQL_ATTR_APP_ROW_DESC` with
  `HYC00`; the binding-offset rules, row-wise structs, and the `SQL*Desc*` field
  API do not exist.
- Expected: the
  [SQLBindCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  "Binding Offsets", "Binding Arrays", "Column-Wise Binding", and "Row-Wise
  Binding" sections; ADR 0003 sequencing step 3 assigns them to the
  `SQLSetStmtAttr`/descriptor work.
- Resolved (2026-12-07, task `5-row-wise-binding`): row-wise binding and bind
  offsets are reference-derived, not captured (the queue record mandates no SQL
  Server capture). `SQL_ATTR_ROW_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR`
  store the ARD headers, and `SQLFetch` applies the offset to the data and
  indicator addresses in row-wise mode only.
- Resolved (2026-12-07, task `5-array-binding`): array binding is also
  reference-derived, not captured. `SQL_ATTR_ROW_ARRAY_SIZE` stores the ARD
  `SQL_DESC_ARRAY_SIZE` header, `SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR`
  store the IRD pointer headers, and `SQLFetch` consumes up to the array size,
  writes the status and rows-fetched buffers, and marks a partial rowset with
  `SQL_ROW_NOROW`. `SQLGetData` is `HY109` while a block rowset is positioned.
  Spec: `docs/test-specs/phase-5/sql-array-binding.md`.
- Needed: none.

### 2026-12-02 — SQLBindCol deferred C targets are captured only at bind time — resolved
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_deferred_c_types` shows SQL Server accepts
  `SQL_C_DEFAULT`, `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and
  `SQL_C_INTERVAL_YEAR` on an INTEGER column. No fetch follows them, and their
  conversions are not implemented in the host.
- Expected: [SQLBindCol
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  and the C data-type appendices.
- Resolved (2026-12-11): the remaining SQL-to-C targets landed, so the bound
  fetch now converts `SQL_C_DEFAULT` (the appendix default for the column's
  type), `SQL_C_BINARY`, `SQL_C_NUMERIC`/`SQL_NUMERIC_STRUCT`, `SQL_C_GUID`,
  every `SQL_C_INTERVAL_*`/`SQL_INTERVAL_STRUCT`, character-to-numeric and
  character-to-temporal parsing, and numeric/temporal/binary/GUID-to-character
  rendering through the shared conversion matrix. The fetch conversions are
  captured by the `bind_col_*` scenarios in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.

### 2026-12-02 — Bound SQL_C_CHAR truncation indicator is a SQL Server source length — resolved
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_char_truncation` binds `"Alice"` with a 3-byte
  `SQL_C_CHAR` buffer; the fetch is `SQL_SUCCESS_WITH_INFO`/`01004` with text
  `"Al"` and indicator 8. The reference defines the indicator as the length of
  the data available to return after conversion and before truncation (5).
- Expected: the [SQLBindCol
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  and the SQL-to-C Character table.
- Decision (architect): follow the reference. The host reports the converted
  length before this call's truncation (5 for `"Alice"` into a 3-byte buffer),
  not SQL Server's captured 8. The fixture records 8 but matches only the
  return and `01004`, so no capture change is needed.
- Needed: none; the implementation uses the same converted-length rule as
  SQLGetData.

### 2026-12-02 — Bound SQL_C_WCHAR indicators are bytes in the capture — resolved
- Found by: tester, while capturing `SQLBindCol` (Phase 2)
- Observed: `bind_col_wchar_target` reports indicator 10 for `"Alice"` on the
  bound path, the same UTF-16 byte count as the SQLGetData capture; the SQL-to-C
  Character table says the indicator is a length in characters.
- Expected: same decision as SQLGetData.
- Decision (architect): bytes. `BufferLength` is byte-oriented and the SQL
  Server driver reports bytes; the fixture records the indicator but matches
  only the return, so replay does not pin the unit.

## SQLRowCount (Phase 1)

### 2026-12-02 — A zero-row SELECT reports a row count of 0, not -1 — resolved
- Found by: tester, while capturing `SQLRowCount` (Phase 1)
- Observed: `row_count_for_select` (`select customer_id, name from customers
  order by customer_id`) and `row_count_after_non_query` (`set nocount on`)
  return `SQL_SUCCESS` with `rowCount` -1, but `row_count_empty_result_set`
  (`select customer_id from customers where 1 = 0`) returns `SQL_SUCCESS` with
  `rowCount` 0 through the SQL Server driver. The fixture now asserts all three
  values (see `docs/test-specs/phase-1/sql-row-count.md`).
- Expected: the
  [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17)
  defines the count only for UPDATE/INSERT/DELETE and the bulk/positioned
  operations; for a SELECT the value is driver-defined. ADR 0003 section 6
  pins the host's interim non-empty SELECT path at -1.
- Decision (architect): follow the capture. The refined behavior is empty
  initial result page -> 0 (the host detects it at execute time from the first
  page), non-empty SELECT -> -1, successful non-query -> -1. ADR 0003 section 6
  and the roadmap are updated to match; `row_count_empty_result_set` pins 0.

## SQLMoreResults (Phase 2)

### 2026-12-11 — SQLRowCount after a zero-row intermediate searched DML returns SQL_SUCCESS/0, not SQL_NO_DATA — resolved (deviation; scenario stays PENDING_REPLAY)
- Found by: tester, while capturing `more_results_zero_row_searched_dml` (Phase 2)
- Observed: the batch `select ...; update customers set name = name where 1 = 0;
  select ...` captured through SQLSRV32. `SQLMoreResults` stepping onto the
  zero-row searched UPDATE returns `SQL_SUCCESS`, which matches the reference.
  A following `SQLRowCount` then returns `SQL_SUCCESS` with `rowCount` 0.
- Expected: the
  [SQLMoreResults reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17)
  says: "If an application calls **SQLRowCount** to retrieve the row count
  after a call to **SQLMoreResults** has not affected any rows, **SQLRowCount**
  will return SQL\_NO\_DATA."
- Needed: the host follows the reference (`SQLRowCount` is `SQL_NO_DATA` for
  that state); `more_results_zero_row_searched_dml` stays flex/portable but in
  `PENDING_REPLAY` with this reason and never asserts the captured
  `SQL_SUCCESS`/0 as the host expectation. Revisit only if the reference or a
  later driver changes.
- Resolution: closed 2026-12-15. `SQLMoreResults` marks a row-count-only
  result whose count is 0 as a zero-row searched DML
  (`Statement::mark_more_results_count` in `sdk/src/odbc/handles/statement.rs`),
  and `SQLRowCount` then returns the reference's `SQL_NO_DATA` with no
  diagnostic (`Statement::row_count_no_data` in the `SQLRowCount` adapter,
  `sdk/src/odbc/ffi/statement.rs`). The captured `SQL_SUCCESS`/0 stays a
  permanent capture deviation, so the scenario remains `PENDING_REPLAY` in
  `docs/test-specs/phase-2/sql-more-results.md`.

### 2026-12-11 — C# `--odbc` sample backend does not materialize batch result sets — resolved (sample removed)
- Found by: reviewer, while reviewing the SQLMoreResults slice
- Observed: `samples/csharp-sample/src/Backend/OdbcBackend.cs` retains no
  `OdbcDataReader` across execute/fetch, so its `more_results` reply is always
  `NoData`. The CSV backend (the cross-implementation tier's path) implements
  batch stepping.
- Expected: `SQLMoreResults` should advance the retained reader with
  `NextResult` and return the next set's metadata and page or row count.
- Needed: implement reader retention and disposal across execute, fetch,
  `free_cursor`, `free_stmt`, disconnect, and `free_connect`. No tier or unit
  test exercises a live ODBC provider in this repository (`OdbcBackendTests`
  covers only allocation and rejection paths and `--odbc` needs a provider
  DSN), so the gap is documented rather than implemented untested.
- Resolution: closed 2026-12-15. The `OdbcBackend` and the `--odbc` flag were
  removed by the phase-0 `csharp-starter` reduction (ADR 0015), so there is no
  backend left to materialize batch results. `samples/csharp-sample/src/Backend`
  holds only the CSV backend, and `--odbc` is now a usage error
  (`samples/csharp-sample/test/Server/GrpcServerTests.cs` asserts
  `unknown flag: --odbc`). `docs/test-specs/phase-2/query-tier.md` marks the
  `--odbc` contracts historical.

### 2026-12-11 — `.claude/rules` SQLMoreResults and batch text is stale — resolved (documentation follow-up)
- Found by: reviewer, while reviewing the SQLMoreResults slice
- Observed: `.claude/rules/odbc-behavior.md` still reports 60 supported ids /
  88 exported symbols and has no `SQLMoreResults` or batch-`SQLRowCount`
  bullet; `.claude/rules/wire-protocol.md` does not list `more_results = 41` or
  the batch reply contract.
- Needed: update both files in a follow-up PR. The lane harness forbids writing
  under `.claude/`, so the SQLMoreResults task could not carry them. The
  current-facing docs (README, `DEVELOPMENT.md`, `BUILD.md`,
  `docs/conformance-matrix.md`, `docs/odbc-support.md`, `docs/roadmap.md`) are
  updated.
- Resolved 2026-12-11 by the round-2 documentation audit (D43–D44): both rules
  now list `more_results = 41` and its reply contract, the behavior rule has a
  `SQLMoreResults`/batch `SQLRowCount` bullet, and the counts are 61 supported
  ids and 89 exported symbols.

## SQLColAttribute (Phase 1)

### 2026-12-02 — SQLColAttribute StringLengthPtr is wide bytes on truncation through the Driver Manager — resolved
- Found by: tester, while capturing `SQLColAttribute` (Phase 1)
- Observed: `col_attribute_name_truncated` (`SQL_DESC_NAME` `"customer_id"`,
  11 ASCII characters, `BufferLength` 4) returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with text `"cus"` and `StringLengthPtr` 22;
  `col_attribute_null_character_buffer` (null `CharacterAttributePtr`) returns
  `SQL_SUCCESS` with `StringLengthPtr` 22. The non-truncated `SQL_DESC_NAME`
  read in `col_attribute_character_integer` records 11.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  defines `StringLengthPtr` as the total number of bytes available (excluding
  the NUL) in the ANSI entrypoint, which is 11 here.
- Needed: the 22 is the Driver Manager's ANSI-to-Unicode thunk leaving the wide
  byte count behind on the truncation/null-buffer paths. The fixture records the
  captured values but matches only the return and the truncation SQLSTATE; the
  host should implement the reference's 11.
- Decision (architect): implement the reference's ANSI byte count (11) and the
  truncated text `"cus"`; the captured 22 is not pinned, and a conformance test
  asserts 11. Pinning 22 would require emulating the Driver Manager thunk.

### 2026-12-02 — SQL_BIT's SQL_DESC_NUM_PREC_RADIX is 10 in the capture — resolved
- Found by: tester, while capturing `SQLColAttribute` (Phase 1)
- Observed: `col_attribute_core_bit` records `SQL_DESC_NUM_PREC_RADIX` 10,
  `SQL_DESC_PRECISION` 1, and `SQL_DESC_UNSIGNED` 1 for `active BIT`.
- Expected: the reference defines 10 for exact numeric, 2 for approximate
  numeric, and 0 for non-numeric. SQL_BIT is described as "single bit binary
  data", but the column-size appendix groups it with the numeric types and gives
  it precision 1; SQL Server therefore treats it as exact numeric.
- Needed: confirm the reading before implementation. The fixture matches 10; if
  BIT is read as non-numeric, the value becomes 0 and the BIT step and outcome
  row must change.
- Decision (architect): follow the capture — SQL_BIT is treated as exact numeric
  (`SQL_DESC_NUM_PREC_RADIX` 10, precision 1, unsigned 1).

### 2026-12-02 — SQLColAttribute in the prepared state is deferred — resolved
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: the host reports descriptor fields only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot report an attribute. The capture
  catalog has no prepared-state scenario.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  allows the prepared state; ADR 0003 sequencing step 4 assigns it to the
  `SQLPrepare`/`SQLExecute` PR.
- Resolved: `col_attribute_after_prepare` (Phase 0 `SQLPrepare` fixture)
  captures a prepared SELECT: `SQL_DESC_CONCISE_TYPE` 4, `SQL_DESC_NAME`
  `"name"`, and `SQL_DESC_COUNT` 2. The host installs the IRD from the prepare
  reply; `docs/test-specs/phase-0/sql-prepare.md` pins it. `SQLExecute` remains
  a separate PR.

### 2026-12-02 — Null NumericAttributePtr and a negative BufferLength are not captured below the Driver Manager — resolved
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: the reference defines no behavior for a null
  `NumericAttributePtr`; the Windows Driver Manager screens a negative
  `BufferLength` as `HY090` before the driver sees it. Neither path was in the
  capture catalog, so replay could not pin them. The host guards the numeric
  output pointer, rejects a negative `BufferLength` with `HY090` for direct-FFI
  callers, and supports every reference field (no `HYC00` path).
- Expected: application errors, not portable driver behavior; the direct-FFI
  contract is covered by `test-harness/tests/statement_col_attribute.rs`.
- Resolved (task `2-sql-null-pointer-capture`): `col_attribute_negative_buffer_length`
  captures the Driver Manager's `SQL_ERROR`/`HY090`, and
  `col_attribute_null_numeric_output` captures `SQL_SUCCESS` for the
  reference-undefined null pointer. Both are `flex` / `dm`, reference-only, and
  never replay; the specs record the captures. The exercise also exposed an
  ANSI-only deviation: `SQLColAttribute` rejected a negative `BufferLength` on a
  numeric field, which the reference ignores. The ANSI branch now matches the
  wide form (reject only for a character field), pinned by
  `test-harness/tests/statement_col_attribute.rs` and
  `sdk/abi-tests/tests/statement.rs`. The character-field `HY090` path is
  unchanged.

### 2026-12-02 — SQLColAttribute for an unnamed expression is not captured — resolved
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: every captured column is named or aliased, so `SQL_DESC_UNNAMED`
  records 0 (`SQL_NAMED`). The host derives 1 (`SQL_UNNAMED`) from an empty
  wire name, but no capture pinned that path.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  defines `SQL_UNNAMED` for a column with no name or alias.
- Resolved 2026-12-11 by `col_attribute_unnamed_expression` (`select 1 + 1`):
  the capture records `SQL_DESC_UNNAMED` 1, empty `SQL_DESC_NAME` and
  `SQL_DESC_LABEL` (`StringLengthPtr` 0), `SQL_DESC_TYPE_NAME` `"int"`, the
  INTEGER type/display/octet fields (4/11/4), and `SQL_DESC_NULLABLE` 1. This
  confirms the host's empty-name derivation; no host change is needed. The
  mock sidecar and the three samples model the unnamed expression, so the
  scenario replays green and is pinned in the golden expected set. The
  re-capture also
  refreshed the unmatched `SQL_DRIVER_HDBC` pointer value in the pre-existing
  `get_info_default_driver_hdbc` (dm, never replayed).

### 2026-12-11 — `.claude/rules/odbc-behavior.md` SQLColAttribute bullet predates the numeric-field rule — open
- Found by: reviewer, while reviewing task `2-sql-null-pointer-capture`
- Observed: the rules bullet says "a negative `BufferLength` is `HY090`"
  without the character-field qualifier. After this task the ANSI form ignores
  `BufferLength` on a numeric field, matching the wide form and the reference;
  the spec records the same rule.
- Needed: a one-line rule update ("on a character field; numeric fields ignore
  it"). The `.claude/` tree is harness-guarded for agents, so the maintainer
  makes the edit; no code or spec change.
- Proposal (task `7-colattribute-bufferlength-rule`):
  `docs/agent-changes/colattribute-numeric-buffer-length.md` holds the exact
  verbatim before/after for the bullet's `HY090` sentence (currently lines
  268-269). Main-session apply step: replace those two lines with the
  proposal's "After" text and close this entry.

## Descriptor handles (Phase 1)

### 2026-12-02 — `disconnect_with_live_desc` can crash a full function capture — resolved
- Found by: tester, while capturing `SQLDescribeCol` (Phase 1)
- Observed: `dotnet run --project tools\sqlserver-baseline -c Release --
  functions --no-load` aborted with `0xC0000005` inside
  `SQLFreeHandle(SQL_HANDLE_DESC, ...)` for the pre-existing
  `disconnect_with_live_desc` scenario. The scenario allocated a descriptor,
  called `SQLDisconnect` (which the reference says frees explicitly allocated
  descriptors), then freed the now-stale descriptor handle; the Driver Manager
  usually returned `SQL_INVALID_HANDLE` (the old checked-in capture) but
  sometimes called into the driver and faulted. The crash reproduced with the
  catalog as it stood before the `SQLDescribeCol` fixture commit, so it was not
  caused by the new scenarios.
- Expected: the
  [SQLDisconnect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)
  states that disconnect frees explicitly allocated descriptors; using a freed
  handle afterwards is undefined application behavior, so a defined SQLSTATE
  cannot be relied on.
- Resolution: the scenario now captures only the defined behavior — allocate a
  descriptor, `SQLDisconnect` succeeds with it live — and no longer frees the
  dropped handle. `ScenarioContext.Disconnect` forgets its tracked descriptor so
  `Cleanup` does not free the dropped handle either. The host's own
  post-disconnect invalidation remains pinned by the direct-FFI descriptor
  conformance test (`test-harness/tests/descriptor_handles.rs`) and the
  reference. Two canonical full 116-scenario captures now complete without a
  crash and are byte-identical.

### 2026-12-02 — A freed connection handle as an SQL_HANDLE_DESC parent cannot be captured — open
- Found by: tester, while capturing `SQLAllocHandle(SQL_HANDLE_DESC, ...)`
  parent cases (Phase 1 descriptor foundation)
- Observed: `SQLAllocHandle(SQL_HANDLE_DESC, freed_dbc, ptr)` access-violates
  (`0xC0000005`) inside the Windows Driver Manager: the stale handle is
  dereferenced before the driver sees the call. The catalog therefore pins a
  valid environment handle and a null handle as the invalid-parent cases
  (`alloc_desc_from_env_parent`, `alloc_desc_from_null_parent`), both
  `SQL_INVALID_HANDLE`.
- Expected: the [SQLAllocHandle reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17)
  requires a connection handle as `InputHandle` and states that an application
  must not use a handle after it is freed; the Driver Manager does not validate
  handles, so this is undefined behavior rather than a defined SQLSTATE.
- Needed: no driver behavior change. Keep the defined invalid-parent cases; if
  the freed-connection path matters later, exercise it below the Driver Manager
  (direct FFI) and pin the host's `SQL_INVALID_HANDLE` result.

## SQLNumResultCols (Phase 1)

### 2026-12-02 — SQLNumResultCols in the prepared state is deferred — resolved
- Found by: coder, while implementing `SQLNumResultCols` (Phase 1)
- Observed: the host reports the IRD count only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot report a count. The capture
  catalog has no prepared-state scenario.
- Expected: the
  [SQLNumResultCols reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17)
  allows the prepared, executed, or positioned state (the prepared-state
  scenario belongs to the `SQLPrepare`/`SQLExecute` PR per ADR 0003 sequencing
  step 3).
- Resolved: `num_result_cols_after_prepare` and
  `num_result_cols_after_prepare_non_query` (Phase 0 `SQLPrepare` fixture)
  capture a prepared SELECT (count 2) and a prepared non-query (count 0). The
  host installs the IRD from the prepare reply;
  `docs/test-specs/phase-0/sql-prepare.md` pins both.

### 2026-12-02 — SQLNumResultCols with a null ColumnCountPtr is undefined — open
- Found by: coder, while implementing `SQLNumResultCols` (Phase 1)
- Observed: `num_result_cols_null_output` records `SQL_SUCCESS` with no write
  through the Windows Driver Manager; the reference defines no behavior for a
  null output pointer. The scenario is `dm` and never replayed.
- Expected: an application error, not driver behavior; the host leaves a null
  `ColumnCountPtr` untouched rather than inventing an error path.
- Needed: no behavior change. If a direct-FFI policy is ever wanted, capture it
  below the Driver Manager and pin it in a new scenario.

## SQLDescribeCol (Phase 1)

### 2026-12-02 — SQLDescribeCol in the prepared state is deferred — resolved
- Found by: coder, while implementing `SQLDescribeCol` (Phase 1)
- Observed: the host reports descriptor values only after a successful
  `SQLExecDirect`; `SQLPrepare`/`SQLExecute` do not exist yet, so a
  prepared-but-not-executed statement cannot be described. The capture catalog
  has no prepared-state scenario.
- Expected: the
  [SQLDescribeCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
  allows the prepared state; ADR 0003 sequencing step 4 assigns it to the
  `SQLPrepare`/`SQLExecute` PR.
- Resolved: `describe_col_after_prepare` (Phase 0 `SQLPrepare` fixture)
  captures column 2 of a prepared SELECT (`name`, `SQL_WVARCHAR`, size 64, not
  nullable). The host installs the IRD from the prepare reply;
  `docs/test-specs/phase-0/sql-prepare.md` pins it.

### 2026-12-02 — SQL_NULLABLE_UNKNOWN is not representable on the wire — resolved
- Found by: tester, while capturing `SQLDescribeCol` (Phase 1)
- Observed: the protocol `Column.nullable` is a `bool`, so the IRD cannot
  distinguish "known nullable" from `SQL_NULLABLE_UNKNOWN` (2) for a column whose
  nullability the driver does not know. SQL Server returns 0 or 1 for every
  captured column, so no scenario observes 2.
- Expected: the
  [SQLDescribeCol reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
  lists `SQL_NULLABLE_UNKNOWN`; a driver-side descriptor can report it when the
  source is unknown.
- Needed: no behavior change while the wire carries a bool. Extend the wire
  (or derive the value in the IRD) only if an unknown-nullability source
  appears; capture it first.
- Resolved (task `1-sql-nullable-unknown-wire`): the Java H2 arbitrary-SQL
  fallback (`ResultSetMetaData.columnNullableUnknown`) is the unknown source.
  `Column` gains the additive `optional int32 nullability = 6` with no
  `PROTOCOL_VERSION` bump; an absent field keeps the legacy `bool nullable = 5`
  meaning, so every captured column stays 0/1. The IRD carries the tri-state and
  the four readers report it verbatim. Frozen in
  `docs/test-specs/phase-1/sql-describe-col.md` (§ SQL_NULLABLE_UNKNOWN
  carriage); no capture observes 2, so no baseline changes.

### 2026-12-02 — Null output pointers and a negative BufferLength are not captured below the Driver Manager — resolved
- Found by: coder, while implementing `SQLDescribeCol` (Phase 1)
- Observed: the reference defines no behavior for a null `NameLengthPtr`,
  `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`, or `NullablePtr`; the
  Windows Driver Manager screens a negative `BufferLength` as `HY090` before the
  driver sees it. Neither path was in the capture catalog, so replay could not
  pin them. The host guards every output pointer and rejects a negative
  `BufferLength` with `HY090` for direct-FFI callers.
- Expected: application errors, not portable driver behavior; the direct-FFI
  contract is covered by `test-harness/tests/statement_describe_col.rs`.
- Resolved (task `2-sql-null-pointer-capture`): `describe_col_negative_buffer_length`
  captures the Driver Manager's `SQL_ERROR`/`HY090`, and
  `describe_col_null_outputs` captures `SQL_SUCCESS` with each output pointer
  null in turn. Both are `flex` / `dm`, reference-only, and never replay; the
  specs record the captures and the unchanged direct-FFI contract. No behavior
  change.

## SQLExecDirect (Phase 0)

### 2026-12-01 — OperationResponse cannot represent SQL_NO_DATA or success-with-info — resolved (wire shape)
- Found by: coder, while implementing `SQLExecDirect` (Phase 0)
- Observed: `OperationResponse` carries `success`, one SQLSTATE, and optional
  `Result`/`Page` payloads. A zero-row searched DML (reference `SQL_NO_DATA`) or
  a successful call with an informational SQLSTATE (`SQL_SUCCESS_WITH_INFO`,
  for example `01S02`) has no wire representation; `handle_operation` maps every
  `success = false` reply to `SQL_ERROR`.
- Expected: the [SQLExecDirect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  lists `SQL_SUCCESS_WITH_INFO` and `SQL_NO_DATA` among its return values; the
  capture catalog has no such scenario yet.
- Needed: extend the response shape (a status enum or an explicit return code)
  before `SQLExecute`, `SQLRowCount`, or searched-DML scenarios replay; settle
  the mapping with the architect.
- Resolution (task `0-sql-exec-direct-status`): `OperationResponse` carries
  `OperationStatus status = 8` (`UNSPECIFIED`/`SUCCESS`/`SUCCESS_WITH_INFO`/
  `NO_DATA`/`ERROR`), with `success` retained as the protocol-v1 fallback. The
  host maps the status in `handle_operation`, installs a `SUCCESS_WITH_INFO`
  payload like `SUCCESS`, and returns `SQL_NO_DATA` without a diagnostic for
  `NO_DATA`. The spec is `docs/test-specs/phase-0/sql-exec-direct.md`. Task
  `1-sql-row-count-searched-dml` added `OperationResponse.affected_rows`
  (field 9) and the `SQLRowCount` caching for searched DML, so the counts no
  longer wait on this item.

### 2026-12-01 — C# OdbcBackend consumes a lookahead row to set has_more — resolved (2026-12-11, task `2-csharp-odbc-backend-has-more`)
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` batch path calls
  `OdbcDataReader.Read()` once past the batch to set `HasMore`; that row is
  consumed and cannot be delivered until Phase 2 cursor state exists. The host
  now always requests `PAGE_SIZE` (100), so this is the default path for result
  sets larger than one page, and `OdbcBackend.Fetch` returns an empty page.
- Expected: `Page.has_more` reports that more rows exist without losing one;
  Phase 2 adds sidecar cursor state keyed by `(connection_id, statement_id)`
  that keeps the lookahead row.
- Needed: add cursor state (or a buffered lookahead row) in the C# sample
  before the SQLGetData/query-conformance work; the Rust/Java CSV backends
  implement cursor state and are not affected.
- Resolution: `OdbcBackend` keeps a `BufferedCursor` per
  `(connection_id, statement_id)`. A page reads at most `maxRows` rows and
  retains one lookahead row to set `has_more`; `Fetch` delivers that row first
  and recomputes `has_more` with its own lookahead; the final page disposes the
  reader. `FreeCursor`, `FreeStmt`, `Disconnect`, `FreeConnect`, `FreeEnv`,
  `Dispose`, and a replacement execute drop the reader and pending row. The
  xunit suite covers the page chain and release paths through an internal row
  source, without a DSN. Contract: `docs/test-specs/phase-2/query-tier.md`
  (“OdbcBackend cursor contract (`--odbc`)”).

### 2026-12-01 — C# OdbcBackend ExecDirect uses placeholder column metadata — resolved
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` fills `Column` with
  zero type/size/decimal digits and `nullable = true`, and encodes every value
  as UTF-8 text. The type code is now `SQL_VARCHAR` (12) so the typed-wire host
  keeps accepting the text cells; the size/scale/nullability placeholders
  remain. Nothing in Phase 0 consumes the metadata or cells.
- Expected: Phase 1 `SQLDescribeCol`/`SQLColAttribute` and Phase 2
  `SQLGetData` need real descriptors and typed values.
- Needed: map the reader schema/type information into the protocol in
  Phase 1-2; until then the sample is illustrative only.
- Resolved: task 2-csharp-odbc-backend-metadata maps the reader schema and
  typed cells per “OdbcBackend metadata contract (`--odbc`)” in
  `docs/test-specs/phase-2/query-tier.md`.

## SQLGetData (Phase 2)

### 2026-12-15 — Exact numeric to single-field interval C targets is declined by policy (HYC00) — resolved
- Found by: architect, while settling the `SQLGetData` exact-numeric-to-interval
  pair (Phase 2, host-local); project-owner policy.
- Observed: the SQL to C: Numeric table defines a supported conversion from the
  exact numeric SQL types (`SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`,
  `SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`) to the six single-field interval C
  targets (`SQL_C_INTERVAL_YEAR`, `_MONTH`, `_DAY`, `_HOUR`, `_MINUTE`,
  `_SECOND`), with `01S07` for fractional truncation and `22015` for
  leading-field loss.
- Expected: flex-odbc declines the conversion in every form by policy
  (2026-12-15): interval conversions are character-only, so each of the six
  single-field targets returns SQL_ERROR/`HYC00` with no output-buffer or
  indicator write for any exact numeric source. The `HYC00` SQLSTATE definition
  is qualified to "the SQL data type of the column was mapped to a
  driver-specific SQL data type", so this is a documented policy deviation, not
  a reference-mandated outcome. NULL handling and every other source family are
  unchanged: approximate (`SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE`), bit, timestamp,
  and binary sources stay `07006`; character interval literals keep the existing
  parser (`22018` failures) and are the only supported interval conversion.
- Needed: the host-local unit-test contract is the whole oracle. This supersedes
  the 2026-12-12 resolution (task `2-exact-numeric-interval-22015`) that had
  implemented `numeric_to_fixed` with success/`22015`/`01S07`. SQL Server has no
  interval column, so no scenario, capture, baseline, CSV, `REQUIRED_SCENARIOS`,
  or replay entry changes; see the "Exact numeric source → single-field interval
  C targets (Phase 2, host-local)" section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.

### 2026-12-02 — Query tier has a temporary timestamp tolerance — resolved
- Found by: coder, while implementing the `SQLGetData` C target types (Phase 2)
- Observed: the checked-in `query-baselines.json` timestamps were captured
  through .NET formatting (`YYYY-MM-DDTHH:MM:SSZ`), while the host now returns
  canonical ODBC text (`YYYY-MM-DD HH:MM:SS[.f...]`) for `SQL_C_CHAR`.
  `test-harness/src/query_baselines.rs::cells_equal` temporarily compares the
  two forms by timestamp component.
- Expected: the query oracle is re-captured through `SQLGetData(SQL_C_CHAR)`,
  which also turns BIT cells into `"0"`/`"1"` and timestamps into the canonical
  form.
- Needed: remove the temporary tolerance in the oracle-migration commit.
- Resolved: the `queries` command now captures through the raw ODBC API
  (`SQLGetData(SQL_C_CHAR)` part reads); the timestamps are canonical, BIT cells
  are `"0"`/`"1"`, and `cells_equal`'s timestamp tolerance was removed.

### 2026-12-02 — SQL_C_WCHAR indicators are bytes in the capture, characters in the reference — resolved
- Found by: tester, while capturing the `SQLGetData` C target types (Phase 2)
- Observed: `get_data_integer_targets` returns indicator 2 for `"1"`,
  `get_data_varchar_to_wchar` returns 4 for `"US"`, and
  `get_data_wvarchar_wchar_truncation` returns 10 for `"Alice"` in a 4-byte
  buffer. Those are UTF-16 byte counts; the SQL-to-C Character table lists the
  `SQL_C_WCHAR` indicator as "Length of data in characters" (1, 2, and 5
  respectively).
- Expected: [SQL to C: Character](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17)
  and [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  step 7 (length/indicator).
- Needed: decide whether the host reports bytes (SQL Server's behavior) or
  characters (the table's wording) for `SQL_C_WCHAR`. The fixture records the
  captured indicator and matches only the return for the wide steps.
- Decision (architect): bytes. `SQLGetData`'s `BufferLength` is defined in bytes
  and the SQL Server capture reports UTF-16 byte counts; the appendix table's
  "characters" wording is not adopted. The fixture's wide steps match only the
  return, so replay does not pin the unit.

### 2026-12-02 — Approximate-numeric-to-character text is driver-specific — resolved
- Found by: tester, while capturing the `SQLGetData` C target types (Phase 2)
- Observed: `get_data_double_targets` reads 4.5 with `SQL_C_CHAR` and captures
  `"4.5"`. During iteration, reading the second row (3.8) produced
  `"3.7999999999999998"`, so the SQL Server format is not the shortest
  round-trip form. The SQL-to-C Numeric table defines range and truncation but
  not the exact text format.
- Expected: [SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17)
  and the SQL Server capture.
- Decision (architect): the host renders `SQL_C_FLOAT`/`SQL_C_DOUBLE` with the
  shortest round-trip form (`4.5`, `3.8`). The fixture records the captured
  text but matches only the return, so the driver-specific text is not pinned.

### 2026-12-02 — SQLGetData step 8 versus the SQL-to-C matrix on truncation SQLSTATE — resolved
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: the SQLGetData reference step 8 example (`1.234` to `1`) names
  `01004`, while the SQL-to-C Numeric table and the capture
  (`FLOAT 4.5` to `SQL_C_SLONG`) return `01S07`.
- Decision (architect): follow the SQL-to-C matrix and the capture — `01S07`
  for fractional truncation, `01004` only for right truncation of character
  data. `get_data_double_targets` pins `01S07`.

### 2026-12-02 — SQL_C_WCHAR part reads can split a surrogate pair — resolved
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: `get_data` encodes to UTF-16LE and copies whole 2-byte units, so a
  non-BMP character can be split across calls. No capture covers one.
- Expected: truncate on whole code points, like the CP_ACP DBCS case below.
- Resolved: the `SQL_C_WCHAR` part-read path holds a high surrogate that would
  end the copied units when the value continues, so no lone surrogate is
  written; the next call completes the pair. `StrLen_or_IndPtr` (bytes remaining
  at the start of the call), the NUL terminator, and `01004` are unchanged. The
  reference truncates in bytes and is silent on surrogate boundaries, so the
  pair hold is the host's documented choice, not a capture. The one-shot
  bound-column (`SQLFetch`/`SQLBindCol`) truncation and ANSI/`CP_ACP` part reads
  keep their behavior. Pinned by
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md` ("SQL_C_WCHAR
  part-read pair safety") and the ABI tests `get_data_wchar_pair_part_read`,
  `get_data_wchar_pair_exact_fit`, and
  `get_data_wchar_pair_insufficient_buffer`. The ANSI/`CP_ACP` DBCS part-read
  item below remains open.

### 2026-12-02 — SQLGetData argument-validation deviations — resolved
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: NULL data with a null `StrLen_or_IndPtr` returned `SQL_SUCCESS`
  instead of the reference's `22002`, and a null `TargetValuePtr` with
  `BufferLength == 0` was accepted for character targets where the reference
  requires `HY009`. Both predated this slice and no capture covered them.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  arguments and the `22002`/`HY009` rows.
- Resolution (2026-12-08): captured `get_data_null_indicator` (SQL Server
  returns `SQL_ERROR`/`22002`) plus `get_data_null_target` and
  `get_data_null_target_zero_length` (the Driver Manager returns
  `SQL_ERROR`/`HY009` at `BufferLength` 64 and 0). The result-set read now
  returns `22002` after the consumed-column `SQL_NO_DATA` check and without
  consuming the cell, and rejects a null character target at every
  `BufferLength`; the harness's zero-length read path allocates a non-null
  buffer. `get_data_null_indicator` replays green and is in the golden set;
  the two (DM) captures stay reference-only. See
  `docs/test-specs/phase-2/sql-get-data.md`.

### 2026-12-08 — `.claude/rules/odbc-behavior.md` SQLGetData bullet omits 22002 — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing the SQLGetData argument-validation slice
- Observed: the `SQLGetData` bullet says "A NULL cell sets `SQL_NULL_DATA` and
  returns `SQL_SUCCESS`" and does not mention the null-indicator exception.
- Expected: append that a null `StrLen_or_IndPtr` on NULL data is
  `SQL_ERROR`/`22002` before the column is consumed, matching the reference and
  the host behavior.
- Needed: the task harness guards `.claude/`; update the rules bullet in a
  change permitted to write there.

### 2026-12-02 — Malformed typed cells have no transport-level test — resolved
- Found by: reviewer, while reviewing the typed result-value wire foundation
- Observed: `value_from_cell` maps a type-mismatched or malformed `Value` to
  `SQL_ERROR`/`HY000`, but the mock cannot emit one, so no conformance test
  exercises the path end to end.
- Expected: PR 2's conversion tests (or a mock failure mode) assert the
  `HY000` path without failing the fetch that produced the row.
- Resolution: the mock's `exec-malformed-cell` mode replaces the first cell of
  a modeled query with a text value under an integer column.
  `test-harness/tests/statement_get_data.rs` asserts that the fetch still
  succeeds and that `SQLGetData` returns `SQL_ERROR`/`HY000`.

### 2026-12-01 — Query tier and CSV backend are the next Phase 2 work — resolved
- Found by: coder, while implementing `SQLGetData` (Phase 2)
- Observed: `SQLGetData` now retrieves buffered cells, but the harness query
  fixtures (`query_cases()`/`compare_page()`) were not driven against
  implementations, and no sample backend read the fixture CSVs.
- Expected: the query tier compares full result pages against
  `test-data/expected/*.csv`, and a CSV-backed sample proves the
  execute/fetch/get-data path end to end.
- Resolution: the Rust, C#, and Java samples now load `customers.csv` and
  `orders.csv` from `FLEX_ODBC_SAMPLE_DATA`, and the harness `--queries` tier
  drives `query_cases()` through execute → fetch → `SQLGetData` and compares
  the rows with `query-baselines.json` (the CSVs are generated human-readable
  views). The same cases run against the mock in `test-harness/tests`. The mock
  hard-codes the captured rows; the SDK query tier is the drift guard.
  `SQLBindCol` and other target types remain separate work.

### 2026-12-01 — SQL Server reports source-byte indicators for NVARCHAR-to-SQL_C_CHAR partial reads — resolved
- Found by: tester, while capturing `SQLGetData` (Phase 2)
- Observed: in `get_data_truncation`, `select name` (NVARCHAR(64)) is read with
  `SQL_C_CHAR`. `BufferLength` 3 returns `SQL_SUCCESS_WITH_INFO`/`01004` with
  indicator 9 and text `"A"`; the follow-up `BufferLength` 64 call returns
  `SQL_SUCCESS` with indicator 4 and text `"lice"`. In
  `get_data_buffer_length_zero`, `BufferLength` 0 on the same column returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with indicator 10 and empty text. For
  `"Alice"` the reference says the indicator is "the length of the data after
  conversion and before truncation due to BufferLength" (5 as ANSI text), while
  the capture reports 9/10 (and 4 on the final call).
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData" step 7.
- Decision (architect): follow the reference, not the SQL Server values. The
  indicator is the converted length available before this call's truncation (5
  for `"Alice"`) and the remaining length on a continuation (3). The fixture
  leaves `result` unmatched on the truncation and zero-buffer steps, so replay
  passes with reference semantics.
- Needed: none; the host implements the reference semantics and the fixture
  stays unchanged.

### 2026-12-01 — Repeated SQLGetData on a NULL column returns SQL_NULL_DATA again — resolved
- Found by: reviewer, while reviewing `SQLGetData` (Phase 2)
- Observed: `SQLGetData` in `sdk/src/odbc/ffi/statement.rs` returns
  `SQL_SUCCESS`/`SQL_NULL_DATA` on every call for a NULL cell; the reference says
  `SQL_NO_DATA` once all data for the column has been returned. The 2026-12-02
  capture `get_data_null_repeated` (NULL integer column, `SQL_C_SLONG`) shows SQL
  Server returns `SQL_SUCCESS`/`SQL_NULL_DATA` on the first read and
  `SQL_NO_DATA` on the second, agreeing with the reference.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", steps 1-2.
- Resolution: the NULL path now installs a consumed read state for the column,
  so a second read with either the same or a different target type is
  `SQL_NO_DATA`, matching the reference's "all calls after the first". Per D18
  this was a separate fix, not part of the C-type conversion PR;
  `get_data_null_repeated` left `PENDING_REPLAY` and replays green.

### 2026-12-01 — SQLGetData partial reads use CP_ACP byte offsets — resolved
- Found by: reviewer, while reviewing `SQLGetData` (Phase 2)
- Observed: read offsets index encoded CP_ACP bytes, so on a DBCS active code
  page a buffer boundary can split a two-byte character across calls and
  continue mid-character. The captures are ASCII.
- Expected: `SQLGetData` should not split characters; truncation is
  character-aware for character data.
- Resolved: the ANSI `SQL_C_CHAR` part read now copies the longest whole
  character prefix that fits in `BufferLength - 1` bytes and resumes on that
  boundary, with `IsDBCSLeadByteEx(CP_ACP, _)` as the active-code-page
  predicate. The reference defines truncation in bytes and is silent on
  multibyte boundaries; the capture machine's active code page (1252) cannot
  exercise a DBCS split, so the rule is the task decision pinned by
  `docs/test-specs/phase-2/sql-get-data.md` and deterministic unit tests with a
  synthetic lead-byte predicate. `SQL_C_WCHAR` pair safety and the one-shot
  bound-column truncation are unchanged. No baseline or replay change.

### 2026-12-11 — SQL_C_DEFAULT for SQL_WVARCHAR: reference SQL_C_WCHAR vs capture SQL_C_CHAR — open (deviation)
- Found by: tester, while capturing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_default_wvarchar_deviation` reads a `SQL_WVARCHAR` column
  with `SQL_C_DEFAULT` and SQLSRV32 returns ANSI `"Alice"` (indicator 5);
  `bind_col_default_wvarchar_deviation` binds the same and the bound buffer
  holds ANSI bytes. The default C data type appendix maps `SQL_WVARCHAR` to
  `SQL_C_WCHAR`.
- Expected: [Default C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17),
  which the host follows (wide text).
- Needed: the two scenarios are `PENDING_REPLAY` with the deviation reason; the
  host expectation is the reference's wide result. Resolve by capturing a
  driver that follows the appendix, or keep the deviation permanently.

### 2026-12-11 — SQL_C_DEFAULT for SQL_UNIQUEIDENTIFIER: reference SQL_C_GUID vs capture SQL_C_CHAR — open (deviation)
- Found by: tester, while capturing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_default_guid_deviation` reads a `uniqueidentifier`
  column with `SQL_C_DEFAULT`; SQLSRV32 returns the 36-character text form
  (`6F9619FF-8B86-D011-B42D-00C04FC964FF`, indicator 36). The default C data
  type appendix maps `SQL_GUID` to `SQL_C_GUID`.
- Expected: [Default C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17),
  which the host follows (16-byte `SQLGUID`).
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; the host
  expectation is the reference's `SQL_C_GUID` result.

### 2026-12-11 — SQLSRV32 continues a character part read across C targets — open (deviation)
- Found by: tester, while capturing the SQLGetData read state (Phase 2)
- Observed: `get_data_read_state_character_targets` reads `"Alice"` as
  `SQL_C_CHAR` in a 4-byte buffer (`"Al"`, indicator 8), then reads the same
  column as `SQL_C_WCHAR`; SQLSRV32 continues the part and returns `"ice"`
  (indicator 6). The host restarts the part read for a different target, so the
  second call returns the wide text from the beginning.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", which keys the unread part by the call's
  `TargetType`; the host's per-(column, target) restart follows it.
- Needed: `PENDING_REPLAY` with the deviation reason; do not adopt the SQL
  Server continuation as the host expectation.

### 2026-12-11 — SQLSRV32 rejects returning to an earlier column with 07009 — open (deviation)
- Found by: tester, while capturing the SQLGetData read state (Phase 2)
- Observed: `get_data_read_state_column_switch` reads column 1, then column 2,
  then column 1 again; SQLSRV32 returns `SQL_ERROR`/`07009` on the return to
  column 1. It does not advertise `SQL_GD_ANY_ORDER`. The host advertises
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER` and, per the reference, switching
  columns resets the read so the earlier column starts again.
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData" and the `SQL_GD_ANY_ORDER` `SQLGetInfo`
  capability; the host follows the reference.
- Needed: `PENDING_REPLAY` with the deviation reason; do not drop
  `SQL_GD_ANY_ORDER` to match the capture.

### 2026-12-11 — SQLSRV32 rejects a GUID target on a NULL column — open (deviation)
- Found by: coder, implementing the remaining SQL-to-C targets (Phase 2)
- Observed: `get_data_null_new_targets` reads a NULL INTEGER column with
  `SQL_C_GUID`; SQLSRV32 returns `SQL_ERROR`/`07006`, validating the
  target/source pair before the NULL check. The same scenario's
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, and `SQL_C_INTERVAL_YEAR` reads return
  `SQL_SUCCESS` with `SQL_NULL_DATA`.
- Expected: [SQLGetData
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData", which handles NULL data first: the driver
  sets `*StrLen_or_IndPtr` to `SQL_NULL_DATA` and returns `SQL_SUCCESS` for
  every target. The host follows the reference.
- Needed: the scenario is `PENDING_REPLAY` with the deviation reason; do not
  validate the target/source pair before the NULL check.

### 2026-12-11 — GUID source truncation returns 01004 instead of 22003 — resolved
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `to_c.rs` converted a GUID source to `SQL_C_CHAR`/`SQL_C_WCHAR` with
  right truncation (`01004`) when `BufferLength < 37`, and to `SQL_C_BINARY`
  with `01004` when `BufferLength < 16`.
- Expected: the [SQL to C: GUID](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-guid?view=sql-server-ver17)
  table requires `22003` and leaves the target undefined when the full form
  does not fit.
- Resolved 2026-12-12 by `2-guid-truncation-22003`: the GUID-specific buffer
  rule returns `22003` for a character target below the 36-character form plus
  terminator (37 ANSI bytes, or 37 `SQLWCHAR` units / 74 bytes) and for
  `SQL_C_BINARY` below 16 bytes; a non-GUID binary source keeps the
  entrypoint's `01004` part read. No captured scenario exercises a short GUID
  buffer; the `sdk/src/odbc/convert/to_c.rs` unit tests are the coverage.

### 2026-12-11 — SQL_C_BINARY accepts only the binary source family — resolved (2026-12-15, task `2-sql-binary-target-layout`)
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `SQL_C_BINARY` converts only a `SqlValue::Binary` source; every
  other non-null source family (character, exact and approximate numeric, bit,
  timestamp/date/time, and interval) returns `HYC00`.
- Expected: the SQL-to-C Character, Numeric, Bit, Timestamp, Date, Time, and
  Interval tables all define `SQL_C_BINARY` for those sources, so the host
  should convert them to a defined byte layout.
- Needed: implement the conversion for those sources to a byte layout; no
  captured scenario exercises the pair. The deliberate interim scope is `HYC00`
  for every non-binary source family (character, exact and approximate numeric,
  bit, timestamp/date/time, and interval), because the appendix defines the
  pair and this driver implements no byte layout. The reference defines no
  `07006` case for `SQL_C_BINARY` on a standard SQL type, so `07006` no longer
  arises for this target on the representable families.
- Resolved (2026-12-15, task `2-sql-binary-target-layout`): `convert_binary`
  in `sdk/src/odbc/convert/to_c.rs` exposes the canonical little-endian image
  of every represented non-binary source family: character sources as ANSI or
  UTF-16LE text bytes (the entrypoint applies `BufferLength` with `01004`),
  `SQL_TINYINT`/`SMALLINT`/`INTEGER`/`BIGINT` at their natural 1/2/4/8 bytes,
  `SQL_DECIMAL`/`NUMERIC` as exact-scale text, `SQL_REAL`/`FLOAT`/`DOUBLE` as
  IEEE-754 LE, `SQL_BIT` as one byte, and `SQL_TYPE_DATE`/`TIME`/`TIMESTAMP` as
  the 6/6/16-byte `SQL_C_TYPE_*` struct. The non-character families reject an
  undersized buffer with `22003` and no part read, matching the reference's row
  split; the interval SQL source stays unreachable because `SqlValue` has no
  interval variant. The `to_c.rs` unit tests are the coverage.

### 2026-12-11 — Exact numeric to a single-field interval C type is 07006 — superseded (2026-12-15 policy: HYC00)
- Superseded (2026-12-15): interval conversions are character-only; an exact
  numeric source to a single-field interval C target is now SQL_ERROR/`HYC00`
  with no output (see the 2026-12-15 entry above). The 2026-12-12 resolution
  below is retained as history.
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: an exact numeric source to a single-field `SQL_C_INTERVAL_*` target
  returns `07006`.
- Expected: the SQL-to-C Numeric table defines the conversion with `22015` for
  leading-field loss and `01S07` for fractional truncation.
- Needed: implement the conversion; no captured scenario exercises it.
- Resolved (2026-12-12, task `2-exact-numeric-interval-22015`): `numeric_to_fixed`
  in `sdk/src/odbc/convert/interval.rs` converts `SqlValue::Integer` and
  `SqlValue::Decimal` to the six single-field interval targets. The magnitude is
  the source's absolute value in `i128` truncated toward zero (so `i64::MIN` is
  safe); a whole magnitude of 0 through 99 fits the default leading precision 2
  and 100 or more is `22015`, taking precedence over `01S07`. `SECOND` keeps the
  first six fractional digits as nanoseconds; every other single-field target
  discards a nonzero fraction with `01S07`. A negative source with a nonzero
  leading-field magnitude sets the sign byte. Multi-field targets stay `07006`
  (frozen 2026-12-15, task `2-sql-multifield-interval-targets`: the SQL to C:
  Numeric multi-field row lists only "Whole part of number truncated" with
  `22015` and no success outcome, so there is no defined scalar-to-field
  decomposition; `SQL_C_INTERVAL_MINUTE_TO_SECOND` is absent from the table
  entirely — see the "Exact numeric source → multi-field interval C targets"
  section of `docs/test-specs/phase-2/sql-get-data-c-data-types.md`);
  `SqlValue::Double`, and the
  bit, timestamp, and binary sources stay `07006`; character interval literals
  keep the existing parser and `22018`. The `convert_interval` dispatch in
  `sdk/src/odbc/convert/to_c.rs` routes the two exact numeric variants. SQL
  Server has no interval column, so the reference-only unit-test contract in the
  "Exact numeric source → single-field interval C targets (Phase 2, host-local)"
  section of `docs/test-specs/phase-2/sql-get-data-c-data-types.md` is the whole
  oracle: nine `#[test]` cases in the `interval.rs` `mod tests`, with no
  scenario, baseline, or replay change.

### 2026-12-11 — Mismatched date/time text to a temporal struct succeeds with defaults — resolved (2026-12-12, task `2-temporal-mismatch-22018`)
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: time-only text to `SQL_C_TYPE_DATE` and date-only text to
  `SQL_C_TYPE_TIME` succeed with default fields; time-only text to
  `SQL_C_TYPE_TIMESTAMP` uses 1970-01-01 for the date.
- Expected: the SQL-to-C Character table requires `22018` for a value that is
  not a valid literal of the target, and its timestamp footnote uses the
  current date for a time-only value.
- Needed: reject the mismatched values with `22018` and use the current date;
  no captured scenario exercises them.
- Resolved (2026-12-12, task `2-temporal-mismatch-22018`): `text_to_fixed` now
  classifies a trimmed literal as date-only, time-only, or full timestamp.
  Malformed or out-of-range text stays `22007`; a valid literal of the wrong
  target kind (time-only to `SQL_C_TYPE_DATE`, date-only to `SQL_C_TYPE_TIME`)
  is `22018`. Time-only text to `SQL_C_TYPE_TIMESTAMP` takes its time fields
  from the text and its date from the existing UTC `current_date()` helper in
  `parameter.rs`, now `pub(super)`; date-only to timestamp stays midnight, and
  the full-timestamp truncation warnings are unchanged. The unit-test contract
  is the mismatched-kinds section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.

### 2026-12-11 — Character to SQL_C_NUMERIC rejects more than 19 digits — resolved (2026-12-12, task `2-c-numeric-full-precision`)
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `numeric.rs` parses the character magnitude through `i64` and
  returns `22003` above 19 digits, though `SQL_NUMERIC_STRUCT`'s 16-byte
  magnitude holds up to 38 digits.
- Expected: the [SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17)
  table converts the full precision of the target.
- Needed: parse the numeric-struct magnitude into `u128`; no captured scenario
  exercises more than 19 digits.
- Resolved (2026-12-12, task `2-c-numeric-full-precision`): a `SQL_C_NUMERIC`
  character source now uses its own text parse into a `u128` magnitude (up to
  `10^38 - 1`, 38 digits); 39 or more digits stay `22003`, invalid text stays
  `22018`, and a discarded fraction stays `01S07` at target scale 0. The
  `i64`-bounded exact-decimal path remains for the integer and approximate
  targets. The unit-test contract is the character section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.

### 2026-12-11 — Invalid datetime text: SQLGetData 22007 vs SQL-to-C Character 22018 — open (reference conflict)
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: the SQLGetData SQLSTATE table's `22007` covers a character column
  returned to a date/time/timestamp structure with an invalid value; the SQL
  to C: Character appendix names `22018` for the same case. The spec and the
  host use `22007`.
- Expected: the two reference pages conflict; `22007` is the SQLGetData-specific
  answer and is kept.
- Needed: record the conflict in the spec's Conflicts / pending section; no
  behavior change unless the reference is clarified.

## SQLFreeStmt (Phase 0)

### 2026-12-01 — SQL_CLOSE and SQLCloseCursor do not release sidecar cursor state — resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`)
- Found by: reviewer, while reviewing `SQLFreeStmt` (Phase 0)
- Observed: `SQLFreeStmt(SQL_CLOSE)` clears the host's buffered `Cursor` and
  sends nothing to the sidecar. `SQLCloseCursor` does the same (D19). A
  sidecar-side pending page or cursor survives until the next execute,
  `SQL_DROP`/`SQLFreeHandle`, or disconnect.
- Expected: the
  [SQLFreeStmt reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17)
  and the
  [SQLCloseCursor reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17)
  say the close discards pending results. The host is the only thing that
  advances the sidecar cursor, so the retained state is unreachable and bounded
  to one page today, but a real backend's server-side cursor or locks could
  outlive the close.
- Needed: revisit if a sidecar-side cursor holds a server resource that must be
  released eagerly. D19 keeps `SQLCloseCursor` host-local for now (wire
  neutrality), so this PR adds no close-cursor wire message; the retention is
  the deliberate decision recorded here.
- Resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`): the D17
  follow-up adds the additive `FreeCursorRequest` (envelope `free_cursor = 40`).
  Both `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` send it only when a cursor
  is open, and the sidecar releases the active-cursor slot, pending fetch page,
  catalog cursor, and static snapshot while preserving prepared text, retained
  direct-execute text, and statement attributes.

## SQLSetCursorName (Phase 5)

### 2026-12-05 — `.claude/rules` are stale after SQLSetCursorNameW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLSetCursorNameW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, omits `SQLSetCursorName`/`SQLSetCursorNameW` from its
  entrypoint and `SQLGetFunctions` bullets, and says sixteen wide entrypoints.
  The landed branch has 42 supported ids, 61 exported symbols, and nineteen
  wide entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change.

### 2026-12-05 — Quoted cursor-name case sensitivity is not implemented — resolved (2026-12-08)
- Found by: reviewer, while reviewing `SQLSetCursorName` (Phase 5)
- Observed: `Statement::set_cursor_name` compares every duplicate with
  `eq_ignore_ascii_case`. The capture proves bare names are case-insensitive
  (`CursorCase` vs `cursorcase` -> `3C000`) but never exercises a quoted
  identifier. The reference's Comments say a cursor name that is a quoted
  identifier is treated case-sensitively, so `"Foo"` and `"foo"` should be
  distinct.
- Expected: [SQLSetCursorName Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetcursorname-function?view=sql-server-ver17)
  — quoted-identifier case sensitivity, with the delimiter as the first
  character.
- Needed: capture the delimited-name behavior (or decide it from the
  reference) before implementing a quoted-name comparison; until then the
  captured bare-name semantics are the whole contract. The wide form shares
  the same `eq_ignore_ascii_case` comparison, so the gap applies to
  `SQLSetCursorNameW` too.
- Decision (2026-12-08): reference wins. The capture added five scenarios
  (`set_cursor_name_quoted_*`, `set_cursor_name_w_quoted_case_variant`) to
  `docs/test-specs/phase-5/sql-set-cursor-name.md`. SQLSRV32 accepts delimited
  names but compares `"Foo"` and `"foo"` as a `3C000` duplicate, contradicting
  the reference's quoted-identifier rule. The host follows the reference
  (quoted names compare case-sensitively; bare names stay ASCII
  case-insensitive), the two case-variant capture scenarios are a documented
  deviation moved to `PENDING_REPLAY` in the implementation, and the capture
  stays in the baseline unchanged. `"Foo"` vs bare `Foo` succeed (the capture
  is the oracle there because the reference is silent), and identical quoted
  names stay `3C000`. Resolved by the implementation on
  `feat/sql-set-cursor-name-quoted-case`.

### 2026-12-05 — `.claude/rules` are stale after SQLSetCursorName — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLSetCursorName` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, and its `SQLGetFunctions` bullet does not list
  `SQLSetCursorName` as supported. The landed branch has 41 supported ids and
  59 exported symbols; `docs/conformance-matrix.md`, `docs/handoff.md`, and
  `DEVELOPMENT.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted. No code
  change.

## SQLGetCursorName (Phase 5)

### 2026-12-05 — `.claude/rules` are stale after SQLGetCursorNameW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLGetCursorNameW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and its `SQLGetFunctions`
  bullet does not list `SQLGetCursorName`/`SQLGetCursorNameW` as supported. The
  landed branch has 42 supported ids, 62 exported symbols, and twenty wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated (the git-ignored
  `docs/architecture/code-map.md` snapshot was refreshed locally).
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLGetCursorName item below.

### 2026-12-05 — Multibyte ANSI cursor-name truncation is uncaptured — open (capture blocked on a DBCS client)
- Found by: coder, while implementing `SQLGetCursorName` (Phase 5)
- Observed: every captured cursor name is ASCII, so the oracle cannot
  distinguish character-count from byte-count truncation. The host copies the
  longest whole-character ANSI prefix that fits in `BufferLength - 1` bytes
  and warns `01004` whenever the full encoded name does not fit; a unit test
  pins the no-split rule under any `CP_ACP`.
- Expected: [SQLGetCursorName
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17)
  — `BufferLength` and `NameLengthPtr` are described as character counts, and
  truncation leaves room for the NUL terminator.
- Capture attempt (2026-12-11): the capture environment is single-byte — the
  client `GetACP()` is 1252, the only installed SQL Server driver is the
  legacy `SQL Server` (SQLSRV32), and both `SERVERPROPERTY('Collation')` and
  the `flex_odbc_test` database collation are `SQL_Latin1_General_CP1_CI_AS`
  — so no multibyte name can cross the ANSI boundary. Changing the database
  collation does not help: the ANSI ABI converts with the client's
  per-process `CP_ACP`. The planned scenario
  `get_cursor_name_ansi_multibyte_truncation` is recorded in
  `docs/test-specs/phase-5/sql-get-cursor-name.md` but stays uncaptured; no
  baseline, scenario, or `REQUIRED_SCENARIOS` entry was fabricated.
- Needed: capture a non-ASCII (DBCS) cursor name on a client whose active code
  page is DBCS (for example CP936 with a `Chinese_PRC_CI_AS` database) before
  treating the byte-capacity convention as oracle-backed. A per-process
  alternative is a capture-tool manifest `activeCodePage=65001`, which changes
  the code page for every ANSI scenario and needs its own tooling review. The
  harness must also encode a captured non-ASCII ANSI name in `CP_ACP` before
  the scenario can replay (the mapping currently uses `str::as_bytes()`,
  UTF-8, while the host decodes `CP_ACP`).

### 2026-12-05 — `.claude/rules` are stale after SQLGetCursorName — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLGetCursorName` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols, and its `SQLGetFunctions` bullet does not list
  `SQLGetCursorName` as supported. The landed branch has 42 supported ids and
  60 exported symbols; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes to `.claude/`. No code change.

## SQLNativeSql (Phase 5)

### 2026-12-05 — `.claude/rules/odbc-behavior.md` is stale after SQLNativeSqlW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLNativeSqlW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and has no `SQLNativeSql` or
  `SQLNativeSqlW` bullet. The landed branch has 43 supported ids, 64 exported
  symbols, and twenty-one wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface (see the SQLForeignKeys
  item under "Statement and connection attributes").
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLGetCursorName items above.

### 2026-12-05 — ANSI SQLNativeSql lengths are bytes, not the reference's characters — resolved (2026-12-12)
- Found by: architect, while settling the passthrough contract
- Observed: the reference describes `TextLength1`, `BufferLength`, and
  `TextLength2Ptr` in characters. The ANSI entrypoint receives `SQLCHAR`, and
  the host and the SQL Server ANSI ABI treat ANSI lengths as active-code-page
  bytes. Every capture is ASCII, so bytes and characters coincide and the
  oracle cannot distinguish the two readings.
- Expected: [SQLNativeSql
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17)
  — the wide form is where `SQLWCHAR` unit counts matter; the ANSI byte
  convention is the host's.
- Resolved: the ODBC [Unicode Function
  Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  page defines the term — "Count-of-characters refers to the number of bytes
  (octets) for ANSI functions and the number of WCHAR (16-bit words) for
  UNICODE functions", with a DBCS or MBCS character composed of multiple
  counted bytes. The ANSI byte counts are the reference behavior, so the host
  needs no change; `docs/test-specs/phase-5/sql-native-sql.md` records the
  verbatim digest and the settled rule. A DBCS capture is no longer needed to
  settle the reading; the capture host runs a single-byte active code page, so
  no discriminating scenario was added.
- Needed: none. The wide unit counts stay pinned separately by the
  `SQLNativeSqlW` scenarios.

### 2026-12-05 — SQLNativeSqlW truncation splits a straddling surrogate pair — resolved
- Found by: task-tester, while capturing `SQLNativeSqlW` (Phase 5)
- Observed: the legacy SQL Server driver (SQLSRV32.DLL 10.00.26100) truncates
  `SELECT '😀'` (11 SQLWCHAR units) to `BufferLength` 10 by keeping the eight
  ASCII units plus the high surrogate, returning `01004` and 11 units; the lone
  surrogate decodes lossily to U+FFFD.
- Resolved: the architect decided the capture is the oracle. The reference only
  requires truncation to `BufferLength` minus the NUL unit and is silent on
  surrogate boundaries, and `SQLGetCursorNameW` already splits a straddling
  pair. The host mirrors the captured unit-boundary split, so
  `native_sql_w_truncated_surrogate_pair` is flex/portable and replays when the
  entrypoint lands; no `PENDING_REPLAY` entry.
- Needed: none in the fixture; the implementation copies `BufferLength - 1`
  SQLWCHAR units even when the last one is a lone high surrogate.

### 2026-12-05 — the wide DM path access-violates on a non-null invalid DBC — open
- Found by: task-tester, while capturing `SQLNativeSqlW`
- Observed: `SQLNativeSqlW` through `odbc32.dll` with a disconnected-then-freed
  DBC, or a token it never issued, crashes with `0xC0000005` during a full
  capture; the ANSI `SQLNativeSql` returns `SQL_INVALID_HANDLE` for the same
  sequence. A null handle is screened correctly.
- Expected: undefined behavior; the case is Driver-Manager-screened and
  reference-only.
- Needed: no wide after-free scenario; `native_sql_w_null_handle` pins
  `SQL_INVALID_HANDLE`. Revisit only if a direct-FFI assertion needs it.

## SQLGetDescField (Phase 5)

### 2026-12-05 — Binding an explicit descriptor as APP_ROW_DESC/APP_PARAM_DESC — resolved
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLSetStmtAttr(SQL_ATTR_APP_ROW_DESC/APP_PARAM_DESC)` with an
  explicitly allocated descriptor returns `SQL_SUCCESS` from SQLSRV32
  (`set_stmt_attr_app_descriptor_assignment`), but the host rejected the
  assignment with `HYC00` because explicit-descriptor binding was not
  implemented.
- Expected: the reference allows an explicit descriptor to be assigned as an
  application descriptor; ADR 0006 scoped that to the `SQLSetStmtAttr` /
  `SQLSetDescField` work. The scenario was in `PENDING_REPLAY` with this
  reason.
- Resolved 2026-12-08 by `5-sql-set-stmt-attr-app-desc`: the host associates an
  explicit descriptor on the statement's connection, reports it from
  `SQLGetStmtAttr`, routes the ARD/APD binds and header attributes through it,
  and reverts on `SQL_NULL_DESC`, the original implicit handle, or descriptor
  free. `set_stmt_attr_app_descriptor_assignment` replays green and is out of
  `PENDING_REPLAY`.

### 2026-12-05 — SQLSRV32 reports UTF-16 byte lengths from ANSI SQLGetDescField — open
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLGetDescField` for an IRD `SQL_DESC_TYPE_NAME` truncation
  (`get_desc_field_character_truncation`, BufferLength 4) writes the ANSI text
  `"nva"` but returns `StringLengthPtr` 16 for `"nvarchar"` (8 ANSI bytes).
  `SQLColAttribute` reports 8 for the same field.
- Expected: [SQLGetDescField
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17)
  — `StringLengthPtr` is the total number of bytes available excluding the
  NUL. This is a reference/capture conflict.
- Decision (architect): the host follows the reference and reports the ANSI
  byte count (8), consistent with its `SQLColAttribute`. The captured scenario
  stays in `PENDING_REPLAY`; the capture is not changed. Escalated to the user
  in the task handoff.
- Needed: none unless the user prefers mirroring SQLSRV32; then the host
  would double the ANSI length for `SQL_DESC_TYPE_NAME` only, which is not
  recommended.

### 2026-12-05 — Descriptor diagnostics are posted on the statement handle — resolved (reference-first)
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: SQLSRV32 posts `SQLGetDescField` SQLSTATEs on
  `SQL_HANDLE_DESC`/the descriptor handle; the reference says to read them with
  `SQL_HANDLE_STMT`/the statement.
- Decision (reference-first, `docs/spec-precedence-audit.md` A3): the host
  clears and posts `SQLGetDescField`/`SQLGetDescFieldW` diagnostics on the
  parent statement's sink for the four implicit descriptors (ARD/APD/IRD/IPD),
  and the ABI and replay tests read `SQL_HANDLE_STMT`. A standalone explicit
  descriptor that is not bound to a statement has no statement handle, so it
  keeps posting on `SQL_HANDLE_DESC`; that is the documented driver choice
  where the reference wording presumes an association.
- Needed: none; landed 2026-12-07 by `7-spec-fix-desc-diagnostics-handle`
  (shared ANSI/wide host body, ABI and replay tests, both Phase 5 specs). The
  SQLSRV32 capture stays frozen in the baseline as a documented deviation; the
  replay runner reads the live SQLSTATE from the owning statement, so no
  `PENDING_REPLAY` entry is added.

### 2026-12-05 — Header-field RecNumber is ignored for header fields — resolved in the reference's favor
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLGetDescField(ARD, 7, SQL_DESC_COUNT)` returns `SQL_NO_DATA`
  (`get_desc_field_header_with_rec_number` and the wide
  `get_desc_field_w_header_with_rec_number`) although the reference states that
  `RecNumber` is ignored for header fields; the same reference also returns
  `SQL_NO_DATA` when `RecNumber` exceeds the record count.
- Decision (reference-first, `docs/spec-precedence-audit.md` A2): the explicit
  header-field rule wins. The host ignores `RecNumber` for every header field,
  removes the application-descriptor positive out-of-range gate, and returns
  `SQL_SUCCESS` with the header value. The Returns out-of-range rule applies to
  record fields only. The negative-`RecNumber` 07009 check is explicit and
  stays. The SQLSRV32 `SQL_NO_DATA` capture stays frozen in the baseline as a
  documented deviation; both scenarios are `PENDING_REPLAY`.
- Needed: none; landed 2026-12-06 by `7-spec-fix-desc-header-recnum` (host
  read path, host unit test and ABI test; the capture stays frozen).

### 2026-12-05 — IRD reads before prepare or after close return SQL_NO_DATA with HY007 — resolved
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: SQLSRV32 returns `SQL_NO_DATA` and posts `HY007` for an IRD record
  read before prepare (`get_desc_field_ird_before_prepare`) and after a
  directly executed statement's cursor is closed
  (`get_desc_field_ird_after_close_cursor`); a prepared statement's IRD reads
  succeed. The reference's Returns prose and SQLSTATE table overlap.
- Decision (architect): follow the capture. The host's directly executed
  statement returns to idle on `SQLCloseCursor`, so `HY007` is accurate; the
  record is out of range, so `SQL_NO_DATA` is the return.
- Needed: none.

### 2026-12-05 — IPD rejects SQL_DESC_ROWS_PROCESSED_PTR and SET on IMP_* is HY017 — resolved (reference-first; capture is a deviation)
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5); corrected
  by task-reviewer
- Observed: SQLSRV32 returns `HY091` for `SQL_DESC_ROWS_PROCESSED_PTR` on the
  IPD and `HY017` for `SQLSetStmtAttr` on `SQL_ATTR_IMP_ROW_DESC` /
  `SQL_ATTR_IMP_PARAM_DESC`. ADR 0006 had expected a null pointer and
  `HY092`. The reference's field table classifies
  `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` with IRD/IPD R/W (default null)
  and ARD/APD Unused, so the captured IPD `HY091` is a capture/reference
  conflict, not a reference-consistent answer.
- Decision (architect): follow the capture for the IPD (the oracle); ADR 0006
  records the conflict. Superseded 2026-12-06: the reference decides, so the
  captured IPD `HY091` is a documented deviation, not the host expectation.
- Resolved 2026-12-06 by `7-spec-fix-desc-rows-processed-ipd`: the host reads
  `SQL_DESC_ROWS_PROCESSED_PTR` as a null pointer with `SQL_SUCCESS` on an
  unset IRD and IPD, and keeps the null-pointer success on the ARD, APD, and
  an explicit descriptor. `get_desc_field_header_defaults` and
  `get_desc_field_w_header_defaults` are explicit `PENDING_REPLAY` deviations;
  the baseline is unchanged. `HY017` for SET on the implicit descriptors is
  separate and stands.
- Needed: capture `SQL_DESC_ROWS_PROCESSED_PTR` on the IRD, ARD, APD, and an
  explicit descriptor. Only the IPD is captured; the IRD default is
  reference-derived and covered by a host unit test.

### 2026-12-05 — Unknown non-null descriptor handles cannot be captured — open
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: an unknown non-null `SQLHDESC` access-violates in `odbc32.dll`
  (`0xC0000005`), so only the null and wrong-type probes are captured
  (`get_desc_field_invalid_handle`, `get_desc_field_wrong_handle_type`, both
  `flex`/`dm`). Direct-FFI callers still get `SQL_INVALID_HANDLE` from the
  host.
- Expected: undefined behavior in the Driver Manager; the host contract is
  `SQL_INVALID_HANDLE` for a stale or bogus token.
- Needed: none.

### 2026-12-05 — `.claude/rules` are stale after SQLGetDescField — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLGetDescField` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still says 39 supported ids / 55
  exported symbols and sixteen wide entrypoints, and its descriptor bullet says
  field access is not implemented. The landed branch has 44 supported ids, 65
  exported symbols, and twenty-one wide entrypoints;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`, and
  `docs/roadmap.md` are updated. `.claude/rules/wire-protocol.md` is unchanged
  because this function is host-local.
- Expected: the rule files track the landed surface.
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness denies architect writes. No code change. This supersedes the counts
  in the SQLNativeSqlW item above.

### 2026-12-06 — SQLGetDescFieldW truncation splits a surrogate pair — resolved (follow the capture)
- Found by: task-tester, while capturing `SQLGetDescFieldW` (Phase 5)
- Observed: `SQLGetDescFieldW` for an IRD `SQL_DESC_NAME` whose alias is
  `"😀ab"` (first code point U+1F600) with `BufferLength` 4 writes only the
  high surrogate: `get_desc_field_w_truncation_across_surrogate` returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with `StringLengthPtr` 8 and text decoded as
  U+FFFD. The reference requires `01004` on truncation but says nothing about
  pair safety.
- Decision (architect): follow the capture. The reference is silent on
  surrogate boundaries, so the capture is the oracle, exactly as resolved for
  `SQLNativeSqlW` and `SQLGetCursorNameW`. The host copies
  `floor((BufferLength - 2) / 2)` whole units and mirrors the captured
  unit-boundary split even when the last unit is a lone high surrogate. The
  queue-goal "pair-safe" wording is superseded; the capture is unchanged and
  the scenario is a golden target with no `PENDING_REPLAY` entry.
- Needed: none.

### 2026-12-06 — SQLGetDescFieldW odd BufferLength: reference requires even, SQLSRV32 tolerates — resolved (follow the capture)
- Found by: task-tester, while capturing `SQLGetDescFieldW` (Phase 5)
- Observed: the reference says a Unicode value's `BufferLength` "must be an
  even number" but defines no error for an odd value; its SQLSTATE table
  defines `HY090` only for a negative `BufferLength`. SQLSRV32/odbc32 with
  `BufferLength` 7 on IRD `SQL_DESC_TYPE_NAME` return
  `SQL_SUCCESS_WITH_INFO`/`01004`, text `"nv"`, `StringLengthPtr` 16
  (`get_desc_field_w_odd_buffer_length`).
- Decision (architect): follow the capture. "Must be even" is a caller
  precondition and the SQLSTATE table defines no odd outcome, so the capture is
  the oracle. The host treats `BufferLength` as bytes and copies
  `floor((BufferLength - 2) / 2)` whole units. This deliberately diverges from
  the `SQLColAttributeW`/`SQLGetInfoW` HY090-on-odd rule because those
  functions' SQLSTATE tables cover an invalid buffer length and this one's does
  not. The scenario is a golden target with no `PENDING_REPLAY` entry; the
  capture is unchanged.
- Needed: none.

## SQLSetDescField (Phase 5)

### 2026-12-06 — SQLSetDescField reference/capture conflicts — resolved (follow the reference)
- Found by: task-tester, while capturing `SQLSetDescField` (Phase 5)
- Observed: three writes differ between the reference and SQLSRV32.
  (1) IPD `SQL_DESC_NAME`: the reference classifies it IPD R/W; SQLSRV32
  returns `SQL_ERROR`/`HY092` for every length, `SQL_NTS`, and state probed
  (`set_desc_field_ipd_name_character`), so no successful character-field
  `BufferLength` case can be captured. (2) IRD
  `SQL_DESC_ROWS_PROCESSED_PTR`: the reference classifies it IRD R/W and its
  `HY016` row excludes that field; SQLSRV32 returns `SQL_ERROR`/`HY016` at
  RecNumber 0 and 1 (`set_desc_field_rows_processed_ptr_ird`).
  (3) IPD `SQL_DESC_ROWS_PROCESSED_PTR` at RecNumber 0: SQLSRV32 returns
  `SQL_ERROR`/`07009` although the reference says `RecNumber` is ignored for
  header fields; record 1 is accepted and round-trips
  (`set_desc_field_rows_processed_ptr_ipd` uses record 1 and does not assert
  record 0).
- Expected: `docs/test-specs/phase-5/sql-set-desc-field.md` reference digest;
  ADR 0006 originally followed the capture for the descriptor API where the
  two differ.
- Decision (user, 2026-12-06): follow the ODBC 3.5 reference for all three
  conflicts. The SQL Server capture is a documented deviation and
  `test-data/expected/*` is unchanged. The host accepts and stores IPD
  `SQL_DESC_NAME` with the reference character `BufferLength` rules, accepts
  IRD `SQL_DESC_ROWS_PROCESSED_PTR`, and ignores `RecNumber` for header fields
  so IPD `SQL_DESC_ROWS_PROCESSED_PTR` at record 0 succeeds.
  `set_desc_field_ipd_name_character` and
  `set_desc_field_rows_processed_ptr_ird` are explicit `PENDING_REPLAY`
  entries whose reasons record the HY092 and HY016 captures;
  `set_desc_field_rows_processed_ptr_ipd` stays green and gets a host unit
  test for the record-0 rule. The fixture is frozen and coding proceeds.

### 2026-12-06 — SQLSetDescField does not enforce `22001` for an over-long IPD `SQL_DESC_NAME` — resolved (reference-derived)
- Found by: task-reviewer, while reviewing `SQLSetDescField` (Phase 5)
- Observed: the reference's SQLSTATE table returns `22001` when
  `FieldIdentifier` is `SQL_DESC_NAME` and `BufferLength` exceeds the driver's
  `SQL_MAX_IDENTIFIER_LEN`, but the host stored any accepted name and modeled
  no identifier length. No capture or scenario exercises the over-length case
  (SQLSRV32 returns `HY092` for every IPD `SQL_DESC_NAME` write).
- Resolved (task `5-sql-set-desc-field-22001`): the driver's declared maximum
  identifier length is 128 characters (`MAX_IDENTIFIER_LEN`, naming
  `SQL_MAX_IDENTIFIER_LEN`). The ANSI `SQLSetDescField` now returns
  `SQL_ERROR`/`22001` for an IPD `SQL_DESC_NAME` write with an explicit
  `BufferLength` above 128, checked before the text is read; 128 is accepted,
  `SQL_NTS` is exempt, and a negative length other than `SQL_NTS` stays
  `HY090`. Field-validity errors keep precedence (`HY091` on ARD/APD, `HY016`
  on the IRD, `07009` for `RecNumber <= 0`). `SQLSetDescFieldW` is unchanged.
  Spec: `docs/test-specs/phase-5/sql-set-desc-field.md`; the ABI test
  `set_desc_field_identifier_length_through_the_dll` covers the boundary.
- Residual: `SQLGetInfo` still answers `SQL_ERROR`/`HYC00` for the
  `SQL_MAX_IDENTIFIER_LEN` InfoType (D18 keeps that entrypoint out of this
  change); 128 is the value a later implementation must report.

### 2026-12-06 — SQLSetDescField writable record field set — resolved (2026-12-09)
- Found by: task-coder, while implementing `SQLSetDescField` (Phase 5)
- Observed: only `SQL_DESC_CONCISE_TYPE`/`TYPE`, `OCTET_LENGTH`, the
  data/indicator/octet-length pointers, IPD `SQL_DESC_NAME`, and the header
  fields are writable. Other reference R/W record fields (`SQL_DESC_PRECISION`,
  `SQL_DESC_SCALE`, `SQL_DESC_NUM_PREC_RADIX`, `SQL_DESC_LENGTH`,
  `SQL_DESC_DATETIME_INTERVAL_CODE`, and the IPD-only
  `SQL_DESC_PARAMETER_TYPE`/`SQL_DESC_UNNAMED`) return `HY091`.
  `SQL_DESC_NULLABLE` is **not** in this set: the reference marks it IRD: R,
  IPD: R and says an application cannot set it, so it stays read-only.
- Fixture added: the `feat/sql-set-desc-field-field-set` branch captures 10
  scenarios for the writable set, its `HY016`/`HY091`/`HY092`/`HY105`
  rejections, and the SQLSRV32 deviations. Spec:
  `docs/test-specs/phase-5/sql-set-desc-field.md`.
- Deferred: `SQL_DESC_DATETIME_INTERVAL_PRECISION` is removed from this set.
  Its numeric identifier is 26, the same as the `SQL_DESC_ROWS_PROCESSED_PTR`
  header. The host treats 26 as that header everywhere and this slice leaves the
  header rules unchanged; the ARD/APD/explicit-descriptor record field would
  require a kind-aware header rule, and the IPD is ambiguous because the
  reference marks both names R/W. No scenario captures it (spec conflict 18).
- Deviation: SQLSRV32 returns `SQL_ERROR`/`HY091` for
  `SQL_DESC_NUM_PREC_RADIX` on the ARD, APD, and IPD although the reference
  marks it R/W. The host follows the reference; the two capture scenarios
  become explicit `PENDING_REPLAY` entries (spec conflict 13).
- Resolved (task `5-sql-set-desc-field-field-set`, implementation commit
  `e129921`): the host stores and reads back PRECISION, SCALE, NUM_PREC_RADIX,
  LENGTH, and DATETIME_INTERVAL_CODE on explicit/ARD/APD/IPD records and
  PARAMETER_TYPE/UNNAMED on the IPD, with the documented GET widths. The six
  round-trip/rejection scenarios are golden; the two NUM_PREC_RADIX captures
  stay explicit `PENDING_REPLAY` entries because the capture is the deviation.

### 2026-12-08 — SQLSetDescField DATA_PTR consistency check (`HY021`) — resolved for SQLSetDescField and SQLSetDescRec; SQLCopyDesc reuse open
- Found by: task-coder, while implementing `SQLSetDescField` (Phase 5)
- Observed: the reference runs a descriptor consistency check when
  `SQL_DESC_DATA_PTR` is set on an APD, ARD, or IPD and returns `HY021` on an
  invalid type or inconsistent length; an IPD `DATA_PTR` only forces the check
  and is not stored, and an IRD never runs it. The host stored the pointer
  without a check.
- Captured (2026-12-08): SQLSRV32 accepts the mismatched writes with
  `SQL_SUCCESS` (`set_desc_field_data_ptr_inconsistent_length` on an explicit
  descriptor and `set_desc_field_ipd_data_ptr_inconsistent` on the IPD); an
  IPD `DATA_PTR` read is `HY091`, and an IRD `DATA_PTR` write is `HY016`.
  SQLSRV32 rejects an invalid `CONCISE_TYPE` 9999 with `HY021` at the type
  write itself, so the type-validity half of the `DATA_PTR` rule is
  uncapturable.
- Expected (follow the reference): the host returns `HY021` for a type/length
  mismatch, accepts an IPD `DATA_PTR` without storing it, and returns `HY016`
  for an IRD write. The two captured mismatch scenarios are explicit
  `PENDING_REPLAY` entries (the capture is the documented deviation); the IPD
  not-stored scenario is now golden. The type and negative-length rules are
  pinned by the host-only ABI test
  `set_desc_field_data_ptr_check_through_the_dll` and a shared-helper unit
  test. Spec: `docs/test-specs/phase-5/sql-set-desc-field.md`.
- Resolved (2026-12-08): `Descriptor::check_data_ptr_record` runs from the
  shared descriptor set path for `SQLSetDescField` and `SQLSetDescFieldW`
  pointer writes; the explicit mismatch capture moved to `PENDING_REPLAY`, the
  IPD not-stored capture is golden, and an ARD fixed-size binding derives its
  declared length from the C type size rather than the ignored
  `BufferLength`.
- Resolved for `SQLSetDescRec` (2026-12-08): the shared validation core
  (`check_data_ptr_index` + `check_data_ptr_values`) runs on every
  `SQLSetDescRec` call with the incoming `Type`/`Length`; a passing IPD write
  does not store `DATA_PTR`, and record 0/negative records stay `07009` with
  the IRD `HY016` first.
- Resolved for `SQLCopyDesc` (2026-12-11,
  `2-sql-copy-desc-usable-binding`): the copy runs the same
  `check_data_ptr_record` helper on each copied record that presents
  `SQL_DESC_DATA_PTR`, after the target IRD `HY016` and source IRD `HY007`
  gates.
- Resolved for the consistency bullets (2026-12-12): the shared value core
  implements the datetime/interval code, numeric precision/scale, and seconds
  precision rules for the record path and `SQLSetDescRec`, in the reference's
  listed order after the type and octet-length rules. The fourth bullet
  (interval leading precision) stays unenforceable: identifier 26 is the
  `SQL_DESC_ROWS_PROCESSED_PTR` header (conflict 18), no record stores a leading
  precision, and `SQLSetDescRec` has no such argument. Only that bullet is
  deferred.
- Deferred (2026-12-15, task `9-bookmark-descriptor-record`): the reference's
  "Sequence of Setting Descriptor Fields" rule that setting `SQL_DESC_TYPE` or
  a type attribute after `SQL_DESC_DATA_PTR` clears `SQL_DESC_DATA_PTR` and
  unbinds the record is not implemented. It is generic descriptor-wide
  behavior, applies to every ARD record (not only the bookmark record 0), and
  is unchanged by the bookmark descriptor-record slice. The bookmark record's
  own shape, gating, and unbind rule are implemented; the generic
  clear-on-type-change rule is a separate follow-up.

## SQLSetDescFieldW (Phase 5)

### 2026-12-06 — SQLSetDescFieldW BufferLength is a byte count and the page defines no even rule — resolved (follow the reference and the read precedent)
- Found by: task-tester, while capturing `SQLSetDescFieldW` (Phase 5)
- Observed: the SQLSetDescField page states "For character string data, this
  argument should contain the number of bytes in the string" and defines no
  `SQLWCHAR`-unit or even-length rule for a wide call, unlike
  `SQLGetDescFieldW` (which requires an even `BufferLength`). SQLSRV32 rejects
  the only writable character field, IPD `SQL_DESC_NAME`, with `HY092` for
  every length, so the capture cannot distinguish units from bytes.
- Expected: `docs/test-specs/phase-5/sql-set-desc-field-w.md` reference digest;
  `docs/test-specs/phase-5/sql-get-desc-field-w.md` conflict 3 (byte counts).
- Decision (architect): the wide form counts `BufferLength` in UTF-16LE bytes,
  consistent with the page's byte wording and `SQLGetDescFieldW`. An odd byte
  length is a caller-precondition gap the host accepts and floors to whole
  units, matching the `SQLGetDescFieldW` odd-`BufferLength` decision. The
  queue's "SQLWCHAR-unit lengths" wording is superseded. Host unit tests cover
  storage and terminator handling; no `PENDING_REPLAY` entry for this.

### 2026-12-06 — SQLSetDescFieldW rejects wide IPD SQL_DESC_NAME with HY092 — resolved (follow the reference; ANSI precedent)
- Found by: task-tester, while capturing `SQLSetDescFieldW` (Phase 5)
- Observed: SQLSRV32 returns `SQL_ERROR`/`HY092` for wide IPD
  `SQL_DESC_NAME` for BMP text, an astral surrogate pair, `SQL_NTS`, an odd
  byte length, and a length including the terminator. The captured negative
  `BufferLength` is `HY090`, unaffected.
- Expected: the reference classifies `SQL_DESC_NAME` as IPD R/W and says it is
  undefined only if the driver does not support named parameters.
- Decision (user, 2026-12-06, inherited from `SQLSetDescField`): follow the
  reference. The host accepts and stores the wide field.
  `set_desc_field_w_ipd_name_bmp_accent`,
  `set_desc_field_w_ipd_name_surrogate_pair`, `set_desc_field_w_ipd_name_nts`,
  `set_desc_field_w_odd_character_buffer_length`, and
  `set_desc_field_w_character_buffer_length_includes_terminator` are explicit
  `PENDING_REPLAY` entries whose reasons record the `HY092` capture;
  `test-data/expected/*` is unchanged. The captured negative-length `HY090`
  scenario is `flex`/`portable` and replays green under the direct-FFI rule.

## SQLCopyDesc (Phase 5)

### 2026-12-06 — SQLCopyDesc does not run the DATA_PTR consistency check (`HY021`) — resolved for SQLCopyDesc (capture deviation)
- Found by: task-tester, while capturing `SQLCopyDesc` (Phase 5)
- Observed: the reference runs a target descriptor consistency check when
  `SQL_DESC_DATA_PTR` is copied and returns `HY021` on a mismatch. No probe
  reproduced it: an APD-to-IPD copy of a bound parameter returns `SQL_SUCCESS`
  and copies the type fields, and an IPD `SQL_DESC_DATA_PTR` read is `HY091`.
  The host has no consistency-check model (`SQLSetDescField` has the same open
  item above).
- Update (2026-12-08): the shared helper contract is defined in
  `docs/test-specs/phase-5/sql-set-desc-field.md` (type and octet-length
  validation on the ARD, APD, explicit application descriptor, or IPD; no IRD
  check). `Descriptor::check_data_ptr_record` landed for `SQLSetDescField`.
- Captured (2026-12-08): `copy_desc_apd_to_ipd_data_ptr_inconsistent` copies an
  APD record (`SQL_C_SLONG` -16, `OCTET_LENGTH` 4, `DATA_PTR` set) into an IPD.
  The APD write is individually consistent, so the source state materializes;
  SQLSRV32 returns `SQL_SUCCESS` and leaves the IPD with `CONCISE_TYPE`/`TYPE`
  -16 and `OCTET_LENGTH` 4. The reference requires `HY021`. The clean positive
  `copy_desc_apd_to_ipd_data_ptr_consistent` (`SQL_C_BIT`/`SQL_BIT` -7,
  `OCTET_LENGTH` 1) returns `SQL_SUCCESS` in the capture.
- Expected (follow the reference): `SQLCopyDesc` runs the shared check on the
  target record when the copied record carries `SQL_DESC_DATA_PTR`; a mismatch
  is `SQL_ERROR`/`HY021` with the call aborted and diagnostics on the target.
  The target IRD `HY016` and source IRD `HY007` gates precede it, and
  `SQL_DESC_ALLOC_TYPE` is still not copied. Spec:
  `docs/test-specs/phase-5/sql-copy-desc.md` conflict 7.
- Fixture state: `copy_desc_apd_to_ipd_data_ptr_inconsistent` is an explicit
  `PENDING_REPLAY` entry with this deviation reason, and the consistent
  scenario stays golden. `SQLSetDescRec` runs the shared check on its incoming
  type and length; `SQLCopyDesc` runs it on each copied record that presents
  `SQL_DESC_DATA_PTR` (`2-sql-copy-desc-usable-binding`).

### 2026-12-06 — A copied ARD-to-APD descriptor is not usable for execution — resolved (2-sql-copy-desc-usable-binding)
- Found by: task-reviewer, while reviewing `SQLCopyDesc` (Phase 5)
- Observed: `Descriptor::copy_from` copies the source record state, but an
  ARD record carries a `ColumnBinding`, not the APD `ParameterBinding`. A copy
  from the ARD to the APD reads back the expected `SQL_DESC_*` fields (the
  captured contract), but `bound_parameters()` stays empty, so the reference's
  row-to-parameter use case (copy ARD bindings to an APD, then `SQLExecute`)
  sends no parameters.
- Decision (architect, 2026-12-06): the queue task is the host-local field
  copy, and no capture or scenario exercises execution after a copy. The field
  contract is delivered; the executable mapping is deferred rather than
  guessed.
- Needed: capture an execute-after-copy scenario, then map the copied binding
  into the APD's parameter state (and the reverse for IRD-to-IPD); deferred.
- Resolved (2026-12-11, `2-sql-copy-desc-usable-binding`): the captured
  `copy_desc_ard_to_apd_executes_parameter` defines the use case, and the host
  rule in `docs/test-specs/phase-5/sql-copy-desc.md` materializes each copied
  record that presents both `SQL_DESC_DATA_PTR` and `SQL_DESC_INDICATOR_PTR`
  on an APD target as a `SQL_PARAM_INPUT` binding. The C side is the copied
  record; the SQL side is a pre-copy `SQLBindParameter` binding when one
  exists, otherwise the copied effective `SQL_DESC_TYPE` with
  `SQL_PARAM_INPUT`, 0, and 0. The scenario is golden, with unit, SDK, and ABI
  coverage.

## SQLSetDescRecW (Phase 5)

### 2026-12-06 — `SQLSetDescRec` has no wide form; `SQLSetDescRecW` was a planner error — resolved
- Found by: architect, while correcting the Phase 5 ledger
  (`5-docs-desc-rec-w-ledger`)
- Observed: the Phase 5 roadmap ledger listed `SQLSetDescRecW` as a remaining
  reference W-list function. The ODBC reference defines only
  [SQLSetDescRec](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17);
  it has no character, name, or type-name arguments to widen. `odbc32.dll`
  exports no `SQLSetDescRecW`, while the `SQLGetDescRecW` control captured
  successfully in the same capture run.
- Expected: no wide form exists to implement, so no entrypoint is added.
- Decision (architect, 2026-12-06): `SQLSetDescRecW` is removed from the Phase 5
  ledger in `docs/roadmap.md`, and the queued task `5-sql-set-desc-rec-w` is
  dropped as a planner error. No flex-only alias export is added: the Driver
  Manager maps no `SQLSetDescRecW` and the reference defines none.
- Needed: nothing; the remaining reference W-list function is
  `SQLColumnPrivilegesW`.

## SQLSetDescRec (Phase 5)

### 2026-12-06 — SQLSetDescRec implicit-APD RecNumber 0 returns `07006`, not `07009` — resolved (follow the reference)
- Found by: task-tester, while capturing `SQLSetDescRec` (Phase 5)
- Observed: the reference's `07009` row says RecNumber 0 on an implicitly
  allocated APD is `SQL_ERROR`/`07009`, for every pointer combination. SQLSRV32
  returns `SQL_ERROR`/`07006` ("Restricted data type attribute violation") for
  a write with non-null data/indicator/octet-length pointers and `SQL_SUCCESS`
  when all three are null. `set_desc_rec_implicit_apd_rec_zero` keeps the 07006
  answer (non-null pointers).
- Decision (architect, 2026-12-06): follow the reference. The host returns
  `SQL_ERROR`/`07009` for RecNumber 0 on an implicitly allocated APD regardless
  of the pointers; an explicitly allocated application descriptor is not subject
  to this error. The capture is unchanged and the scenario is an explicit
  `PENDING_REPLAY` entry recording the captured `07006` as the documented
  deviation. The coder implements the rule and its unit tests; no host
  implementation is added by the fixture.

### 2026-12-06 — SQLSetDescRec SubType, bookmark records, and HY021 are uncaptured — captured 2026-12-08; models deferred
- Found by: task-tester (capture) and task-reviewer (implicit ARD), while
  delivering `SQLSetDescRec` (Phase 5)
- Observed (2026-12-06): the fixture covered Type, Length, Precision, Scale,
  the three deferred pointers, count growth, and the captured error paths. It
  did not capture the `SQL_DESC_DATETIME_INTERVAL_CODE` write (`Type`
  SQL_DATETIME/SQL_INTERVAL with a datetime/interval SubType), an explicit
  descriptor RecNumber 0 (the ADR 0006 record model has no bookmark record),
  an implicit ARD RecNumber 0, or the `HY021` consistency-check failure. The
  reference's `07009` row lists RecNumber 0 for an implicitly allocated APD and
  for an IPD, and a negative record; it does not list an implicit ARD record 0
  (an ARD bookmark binds the bookmark column) and exempts an explicitly
  allocated application descriptor.
- Captured (2026-12-08, `docs/test-specs/phase-5/sql-set-desc-rec.md`):
  - `set_desc_rec_datetime_subtype_timestamp` - Type SQL_DATETIME + SubType
    SQL_CODE_TIMESTAMP reads TYPE 9, CONCISE_TYPE 93,
    DATETIME_INTERVAL_CODE 3, OCTET_LENGTH 16. The host stores the verbose
    code as the concise type and its `SQLGetDescField` for
    `SQL_DESC_DATETIME_INTERVAL_CODE` does not exist yet, so the entry is
    `PENDING_REPLAY`.
  - `set_desc_rec_interval_subtype` - Type SQL_INTERVAL + SubType SQL_CODE_YEAR
    reads TYPE 10, CONCISE_TYPE 101, DATETIME_INTERVAL_CODE 1, OCTET_LENGTH 4;
    the host has no interval model, so the entry is `PENDING_REPLAY`.
  - `set_desc_rec_implicit_ard_bookmark_rec_number` and
    `set_desc_rec_explicit_bookmark_rec_number` - SQLSRV32 returns
    `SQL_ERROR`/`07006` for record 0 with bookmarks off; the host returns
    `07009` and has no bookmark record, so both are `PENDING_REPLAY`.
  - `set_desc_rec_inconsistent_length`, `set_desc_rec_negative_length`, and
    `set_desc_rec_ipd_inconsistent_length` - SQLSRV32 accepts the writes with
    `SQL_SUCCESS`; the host follows the reference's consistency check and
    returns `HY021`, so all three are `PENDING_REPLAY` (see the 2026-12-08
    `HY021` entry above).
- Needed: a SubType/verbose datetime/interval record model (the
  `SQL_DESC_DATETIME_INTERVAL_CODE` read and write path, including the
  interval codes) and a bookmark-record model (record 0 on an implicit ARD
  and on an explicitly allocated application descriptor). The precision/scale
  and datetime/interval-code consistency bullets also remain deferred. Both
  models are later slices; no expectation changes here.
- Resolved for SubType (task `5-sql-set-desc-rec-subtype`, implementation
  commit `aaa28e3`): `SQLSetDescRec` stores `SubType` as
  `SQL_DESC_DATETIME_INTERVAL_CODE` when `Type` is `SQL_DATETIME` or
  `SQL_INTERVAL`, derives `SQL_DESC_CONCISE_TYPE` from the pair
  (date/time/timestamp 91/92/93, interval codes 1-13 to 101-113), and the
  record reads `SQL_DESC_TYPE` as `SQL_DATETIME` (9) or `SQL_INTERVAL` (10).
  `set_desc_rec_datetime_subtype_timestamp` and
  `set_desc_rec_interval_subtype` became golden; the two captures match the
  host. The bookmark-record model was still deferred at that point (closed
  below); the invalid datetime/interval-code `HY021` consistency bullet remains
  deferred.
- Resolved (task `5-sql-set-desc-rec-consistency-followup`, 2026-12-15): a
  non-datetime/non-interval `Type` now clears `SQL_DESC_DATETIME_INTERVAL_CODE`
  to 0 (and `SQLGetDescRec` `SubTypePtr` reads 0), per the SQLSetDescField
  `SQL_DESC_TYPE` rule, so a record previously written as `SQL_DATETIME` or
  `SQL_INTERVAL` no longer keeps a stale `SubType`. A later direct
  `SQL_DESC_DATETIME_INTERVAL_CODE` field write still wins. Proven by unit test
  `set_desc_rec_clears_datetime_interval_code_on_a_non_datetime_rewrite` and
  the extended ABI test `set_desc_rec_through_the_dll`.
- Resolved (task `5-sql-set-desc-rec-consistency-followup`, 2026-12-15): the
  fixed-size consistency check now uses the record's effective concise type on
  both the IPD SQL-type and the application C-type paths, so an IPD
  `SQL_DATETIME` with `SQL_CODE_TIMESTAMP` and `Length` 16 passes instead of
  being read as `SQL_DATE`. Interval concise types have no fixed size, so any
  non-negative length passes. Proven by unit test
  `set_desc_rec_ipd_verbose_datetime_fixed_length_uses_the_concise_type` and
  the extended ABI test `set_desc_rec_through_the_dll`.
- Resolved (task `9-bookmark-descriptor-record`, 2026-12-15): the bookmark
  descriptor record is implemented and the ADR 0010 section 10 deferral is
  closed. Column 0 is a virtual record exposed through `SQLDescribeCol(0)`,
  `SQLColAttribute(0)`, `SQLGetDescField`/`SQLGetDescRec` (IRD record 0 and ARD
  record 0), and `SQLSetDescField`/`SQLSetDescRec` (implicit or explicit
  application descriptor record 0). It never changes `SQL_DESC_COUNT` or
  `SQLNumResultCols`; the IRD record is read-only (`HY016` on write) and the
  ARD record 0 is the same binding as `SQLBindCol(0)`. Variable mode is an
  8-byte `SQL_BINARY`/`SQL_C_VARBOOKMARK`; fixed mode is a 4-byte
  `SQL_INTEGER`/`SQL_C_BOOKMARK` (`SQL_C_ULONG`). APD/IPD record 0 stay
  `07009`. The `set_desc_rec_implicit_ard_bookmark_rec_number` and
  `set_desc_rec_explicit_bookmark_rec_number` captures (SQLSRV32
  `SQL_ERROR`/`07006`) now deviate from the host's `SQL_SUCCESS` and remain
  explicit `PENDING_REPLAY` entries; the capture is never the host
  expectation. The frozen values and host-only tests are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.

## SQLGetDescRec (Phase 5)

### 2026-12-06 — SQLGetDescRec `LengthPtr` returns SQL_DESC_LENGTH on the IRD — resolved
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the reference says `LengthPtr` returns SQL_DESC_OCTET_LENGTH, but
  SQLSRV32 returns SQL_DESC_LENGTH for IRD records (`get_desc_rec_ird_after_prepare`:
  10 for INT record 1, where SQLGetDescField reports LENGTH 10 and
  OCTET_LENGTH 4; `get_desc_rec_ird_datetime_subtype`: 23 for DATETIME record 6).
  On an explicit descriptor the same call returns the SQL_DESC_OCTET_LENGTH that
  was set (4; its LENGTH is 0), so SQLSRV32 disagrees with itself between IRD
  and explicit records.
- Decision (architect, 2026-12-06): follow the reference — the host returns
  SQL_DESC_OCTET_LENGTH on every descriptor type, matching SQLGetDescField
  (INT 4, DATETIME 16). The four IRD scenarios
  (`get_desc_rec_ird_after_prepare`, `get_desc_rec_ird_after_execute`,
  `get_desc_rec_ird_datetime_subtype`, and
  `get_desc_rec_ird_after_prepared_close_cursor`) are explicit
  `PENDING_REPLAY` entries recording the captured SQL_DESC_LENGTH values
  (10, 10, 23, 10). The capture is unchanged.

### 2026-12-06 — SQLGetDescRec posts no HY007 for an unpopulated IRD — resolved
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the reference's SQLSTATE table lists HY007 when the IRD's statement
  has not been prepared or executed. SQLSRV32 returns SQL_NO_DATA and posts no
  SQLSTATE for `get_desc_rec_ird_before_prepare` and
  `get_desc_rec_ird_after_close_cursor`; the analogous SQLGetDescField captures
  (`get_desc_field_ird_before_prepare`, `get_desc_field_ird_after_close_cursor`)
  return SQL_NO_DATA with HY007.
- Decision (architect, 2026-12-06): follow the reference and the established
  SQLGetDescField host rule — SQL_NO_DATA/`HY007` for an IRD whose statement is
  not prepared or executed. Both scenarios are explicit `PENDING_REPLAY`
  entries. A prepared statement's IRD read after its cursor is closed still
  succeeds (conflict 6 in the spec), consistent with SQLGetDescField.

### 2026-12-06 — SQLGetDescRec negative `BufferLength` is HY009 — resolved
- Found by: task-tester, while capturing `SQLGetDescRec` (Phase 5)
- Observed: the SQLGetDescRec page states no rule for a negative `BufferLength`
  and lists neither HY090 nor HY009. SQLSRV32/the Driver Manager returns
  SQL_ERROR/HY009 ("Invalid argument value") for `get_desc_rec_negative_buffer_length`
  (BufferLength -1 on NAME); the companion SQLGetDescField page and its capture
  use HY090 for the same character-buffer rule.
- Decision (architect, 2026-12-06): the reference gap is resolved by the
  SQLGetDescField parity rule — SQL_ERROR/`HY090` for a negative BufferLength on
  the character NAME. `get_desc_rec_negative_buffer_length` is an explicit
  `PENDING_REPLAY` entry recording the captured HY009.

### 2026-12-15 — SQLGetDescRec rejects populated implicit ARD record 0 with 07009 — capture deviation
- Found by: task-coder while reinterpreting the record model for task
  `9-bookmark-descriptor-record` (Phase 9)
- Observed: SQLSRV32 returns SQL_ERROR/`07009` for `SQLGetDescRec(ARD, 0)` and
  `SQLGetDescRecW(ARD, 0)` with bookmarks off
  (`get_desc_rec_bookmark_rec_number_application`,
  `get_desc_rec_w_bookmark_rec_number_application`), even though the ODBC 3.5
  reference makes record 0 the bookmark record and its `07009` text names only
  the IPD and the bookmarks-off IRD. The same scenarios' APD record 0 is
  `07009` and an explicitly allocated descriptor record 0 is `SQL_SUCCESS` in
  both the capture and the host.
- Decision (reference-first; ADR 0010 decision 14): the host exposes the
  bookmark record on the implicit and explicit ARD, so record 0 is
  `SQL_SUCCESS` with bookmarks off; the APD and IPD stay `07009`. Both
  `*_bookmark_rec_number_application` scenarios remain explicit
  `PENDING_REPLAY` entries recording the captured `07009`; the capture is never
  the host expectation. The host-only contract and its ABI coverage are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.

## Statement and connection attributes (Phase 5)

### 2026-12-11 — `.claude/rules` still say statement attributes are host-local — resolved
- Found by: architect, while landing the ADR 0012 statement-attribute sidecar
  pass-through (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr`/`SQLGetStmtAttr`
  bullet says both are host-local and send nothing to the sidecar, and lists
  `SQL_ATTR_NOSCAN`, bookmarks, async, keyset size, `SQL_ATTR_METADATA_ID`,
  `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, and the parameter-array
  group as host-owned substitutions or `HYC00`. The landed host answers only
  `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_RETRIEVE_DATA`, the
  cursor family, the ARD/IRD headers and output pointers, the descriptor
  attributes, and `SQL_ATTR_ROW_NUMBER` locally, and forwards every other
  statement attribute by raw id and value; the sidecar owns the forwarded
  policy. `.claude/rules/wire-protocol.md` omits `set_attribute = 38` /
  `get_attribute = 39` from its request envelope list and `attribute = 16` from
  its reply list.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change.
- Resolved 2026-12-11 by the round-2 documentation audit (D43, D45): both rules
  now state the host-owned statement set and gates, the raw-id
  `set_attribute`/`get_attribute` forward, and the sidecar-owned policy.

### 2026-12-11 — `.claude/rules` still say connection attributes are host-local — resolved
- Found by: task-tester while freezing the connection attribute pass-through
  (`5-sql-connect-attr-sidecar-passthrough`), Phase 5
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetConnectAttr`/
  `SQLGetConnectAttr` bullet says both are host-local and send nothing to the
  sidecar, and lists every record/read-back and error as host-produced. The
  landed surface splits them: the host owns only the `SQL_ATTR_CONNECTION_DEAD`
  report, the pending-result `24000`, the post-connect `SQL_ATTR_PACKET_SIZE`
  `HY011`, the handle/connection-state gate, the `SQL_ATTR_CURRENT_CATALOG`
  character ABI, and the `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT`
  deadline mirror. Every other connection attribute forwards by raw
  `SQL_ATTR_*` id and value to a per-connection sidecar store, which owns the
  `HY024`/`HYC00`/`HY092`/`HY009` policy and readback (ANSI and wide).
  `.claude/rules/wire-protocol.md` still omits `set_attribute = 38`,
  `get_attribute = 39`, and `attribute = 16`, the same residual as the
  2026-12-11 statement-attribute entry above; this entry extends that note to
  the connection scope.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change. No
  earlier connection-attribute entry was open; this records the residual.
- Resolved 2026-12-11 by the round-2 documentation audit (D43, D45): both rules
  now state the host-owned connection gates and deadline mirror, the raw-id
  forward, and the sidecar-owned policy and error mapping.

### 2026-12-11 — Connection spec overstates cross-implementation harness coverage — resolved (2026-12-12 closeout)
- Found by: task-reviewer while reviewing
  `5-sql-connect-attr-sidecar-passthrough` (Phase 5)
- Observed: `docs/test-specs/phase-5/sql-attributes.md` ("Conformance tests")
  says "Cross-implementation runs cover the connection forms against each
  sample." The `flex-odbc-test-harness --library` / `--dll` lifecycle does not
  call `SQLSetConnectAttr`/`SQLGetConnectAttr`; the per-sample policy is covered
  by the Rust unit tests and the new C# `ConnectionPolicyTests` / Java
  `ConnectionPolicyTest`, not by the harness tier.
- Expected: the spec says which tier exercises the connection forms.
- Needed: reword when the fixture may be edited again, or add a connection
  attribute round trip to the harness lifecycle as its own change. No
  implementation defect.
- Resolved 2026-12-12 by `fix/connection-spec-coverage`: the spec's
  `Conformance tests` section now names the SDK conformance tier
  (`test-harness/tests/connection_attributes.rs` against the mock), the ABI tier
  (`sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll`),
  and the per-sample unit tests (Rust `ConnectionHandler`, C#
  `ConnectionPolicyTests`, Java `ConnectionPolicyTest`), and states that the
  cross-implementation lifecycle and replay scenarios call no
  connection-attribute entrypoint.

### 2026-12-11 — Connection spec claims a rejected-set deadline-mirror test — resolved (2026-12-12 closeout)
- Found by: task-reviewer while reviewing
  `5-sql-connect-attr-sidecar-passthrough` (Phase 5)
- Observed: `docs/test-specs/phase-5/sql-attributes.md` ("Conformance tests")
  says the `attributes.rs` unit tests pin the deadline mirror "a rejected set
  leaves it unchanged". The unit tests pin that only
  `LOGIN_TIMEOUT`/`CONNECTION_TIMEOUT` update the mirror and that other
  identifiers leave it unchanged; the rejected-set path is the `connection.rs`
  success guard, which no test observes (the mirror is not directly
  observable).
- Expected: the spec claim matches the test surface.
- Needed: reword when the fixture may be edited again, or add a host-flow
  assertion that can observe the mirror. The shipped guard is correct; no
  implementation defect.
- Resolved 2026-12-12 by `fix/connection-spec-coverage`: the spec now names the
  two mirror unit tests (`connection_deadline_mirror_records_successful_timeout_sets`
  and `connection_deadline_mirror_ignores_other_attributes`) and states that
  the rejected-set guard in `sdk/src/odbc/ffi/connection.rs` is not observed
  because the mirror is not directly observable; the ABI rejected-value check
  reads the sidecar store. A timing-based host assertion was not added.

### 2026-12-08 — `.claude/rules/odbc-behavior.md` still says explicit descriptors are HYC00 — resolved (2026-12-09 closeout)

- Found by: task-tester, while capturing the explicit application-descriptor
  assignment (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr` bullet says the
  explicit-descriptor attributes are `HYC00` and that
  `SQL_ATTR_ROW_BIND_TYPE` above `SQL_BIND_BY_COLUMN` is rejected. The host now
  associates an explicitly allocated descriptor as
  `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` (HY017 for another implicit
  handle, HY024 off the connection) and row-wise binding has landed; only the
  implementation-descriptor attributes stay HY017 on set.
- Expected: the rule file tracks the landed surface.
- Needed: apply the update when writes under `.claude/` are permitted; the
  harness's sensitive-file guard denies architect writes. No code change.

### 2026-12-05 — `.claude/rules` are stale after SQLForeignKeys and SQLForeignKeysW — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `SQLForeignKeys` (Phase 5); extended by
  the architect while landing `SQLForeignKeysW`
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and its `SQLTables` bullet ends "Only `SQLForeignKeys`
  remains", with no `SQLForeignKeys`/`SQLForeignKeysW` bullet;
  `.claude/rules/wire-protocol.md` omits `get_foreign_keys = 28` and
  `GetForeignKeysRequest` from its envelope and optional-filter lists. The
  landed branch has 40 supported ids, 58 exported symbols, and eighteen wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated.
- Expected: the rule files track the landed surface; the spec's "Shared-file
  updates (coder)" section assigns the rule-file text to the architect.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denied every architect write to `.claude/` on
  this run. No code change. This supersedes the counts in the SQLPrimaryKeysW
  item below; both remain open.

### 2026-12-06 — `.claude/rules` are stale after SQLProcedureColumnsW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLProcedureColumnsW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows the pre-Phase-5
  counts (39 supported ids / 55 exported symbols, sixteen wide entrypoints) and
  has no `SQLProcedureColumns`/`SQLProcedureColumnsW` bullet; its `SQLTables`
  bullet still ends "Only `SQLForeignKeys` remains", and its `SQLPrimaryKeys`
  bullet says "`SQLPrimaryKeysW` is Phase 5".
  `.claude/rules/wire-protocol.md` omits the later catalog envelope entries
  (`get_foreign_keys = 28`, `get_statistics = 29`, `get_procedures = 31`,
  `get_procedure_columns = 32`) and their requests from its envelope and
  optional-filter lists. The landed branch has 78 exported symbols, 51 supported
  ids, and twenty-seven wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This
  supersedes the older counts in the SQLProceduresW and earlier entries; all
  remain open.
- Expected: the rule files track the landed surface; the spec's "Shared-file
  updates (coder)" section assigns the rule-file text to the architect.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.

### 2026-12-06 — `.claude/rules` are stale after SQLProceduresW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLProceduresW` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows the pre-Phase-5
  counts (39 supported ids / 55 exported symbols, sixteen wide entrypoints) and
  has no `SQLProcedures`/`SQLProceduresW` bullet; its `SQLTables` bullet still
  ends "Only `SQLForeignKeys` remains", and its `SQLPrimaryKeys` bullet says
  "`SQLPrimaryKeysW` is Phase 5". `.claude/rules/wire-protocol.md` omits
  `get_procedures = 31` / `GetProceduresRequest` from its envelope and
  optional-filter lists. The landed branch has 73 exported symbols, 48 supported
  ids, and twenty-five wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This
  supersedes the older counts in the SQLForeignKeys/SQLPrimaryKeysW entries;
  all remain open.
- Expected: the rule files track the landed surface; the spec's "Shared-file
  updates (coder)" section assigns the rule-file text to the architect.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.

### 2026-12-05 — `.claude/rules/odbc-behavior.md` is stale after SQLPrimaryKeysW — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLPrimaryKeysW` (Phase 5)
- Observed: the rule file still says "sixteen wide entrypoints" and "55 exported
  symbols", and its `SQLPrimaryKeys` bullet ends "`SQLPrimaryKeysW` is Phase 5".
  The landed branch has seventeen wide entrypoints and 56 exports;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`, and
  `docs/roadmap.md` are updated.
- Expected: `docs/test-specs/phase-5/sql-primary-keys-w.md` ("Shared-file
  updates (coder)", last bullet) assigns this update to the architect.
- Needed: apply the spec's planned text (seventeen wide entrypoints, 56 exports,
  and a landed-wide `SQLPrimaryKeysW` bullet) when writes under `.claude/` are
  permitted. The harness's sensitive-file guard denied every architect write to
  `.claude/` on this run, including `.claude/queue/tasks.json`. No code change.

### 2026-12-06 — `.claude/agents/queue-planner.md` names the wrong queue path — resolved
- Found by: architect, while landing `5-runner-check-conclusions` (Phase 5 tooling)
- Observed: `.claude/agents/queue-planner.md:3` says the durable queue is at
  `.claude/queue/tasks.json`; the queue runner, `CLAUDE.md`, and the roadmap
  use `target/queue/tasks.json`, and the body of the same agent file already
  uses `target/queue/`.
- Resolved (2026-12-10, `fix/queue-planner-lane-assignment`): the description
  names `target/queue/tasks.json`.
- Needed: nothing.

### 2026-12-03 — SQLGetStmtAttr SQL_ATTR_ROW_NUMBER returns 0 where the reference returns 24000 — resolved (reference-derived)
- Found by: reviewer, while reviewing the docs refresh (#86)
- Observed: `SQLGetStmtAttr(SQL_ATTR_ROW_NUMBER)` returned `SQL_SUCCESS` with 0
  when no row is positioned (no cursor open, or the cursor is before the start
  or past the end of the result set).
- Resolved (task `5-row-number-24000`): the reference is explicit, so no SQL
  Server capture was needed. `Statement::row_number` now reports the positioned
  row only, and the shared ANSI/wide get body returns `SQL_ERROR`/`24000` when
  no row is positioned. Spec:
  `docs/test-specs/phase-5/sql-get-stmt-attr.md`; the SDK and ABI conformance
  tests cover the seven states.
- Residual: `.claude/rules/odbc-behavior.md` still says
  `SQL_ATTR_ROW_NUMBER` "reports the current row or 0 before a row is
  positioned"; the sensitive-file guard denies that documentation write (see
  the entry below). No code change.

### 2026-12-07 — `.claude/rules/odbc-behavior.md` still describes 0 for SQL_ATTR_ROW_NUMBER — resolved (2026-12-09 closeout)
- Found by: reviewer, while landing `5-row-number-24000`
- Observed: the rule file says `SQL_ATTR_ROW_NUMBER` "reports the current row
  or 0 before a row is positioned"; the host now returns `SQL_ERROR`/`24000`
  when no cursor is open or the cursor is before the first row or past the end.
- Needed: replace that sentence with the positioned-row `SQL_SUCCESS` and
  `SQL_ERROR`/`24000` rule when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denied the coder's and the architect's writes
  to `.claude/`. No code change.

## Query baselines (Phase 0)

### 2026-12-14 — `scalar_edge_values` adapted to the SQL Server/H2 common dialect — resolved (2026-12-14, query-fixture-portable-sql)
- Found by: tester, while rewriting the query cases for H2 execution
- Observed: the checked-in `scalar_edge_values` SQL used the SQL Server type
  spelling `CAST(x AS DATETIME)`, which H2 2.3.232 in regular mode does not
  accept (H2 has `TIMESTAMP`; `DATETIME` is MSSQL/MySQL compatibility-mode
  only). `CAST(x AS FLOAT)` is accepted by both engines but was respelled as the
  explicit ANSI `DOUBLE PRECISION` so one text serves both. `CAST(x AS BIT)`
  stays: H2 treats `BIT` as a `BOOLEAN` alias, so both servers accept it.
- Expected: every cross-implementation case must execute verbatim against the
  H2 sidecar database as well as SQL Server, with one SQL text, not a second
  dialect.
- Resolution: `double_zero`/`double_null` now use `DOUBLE PRECISION` (a SQL
  Server synonym for `FLOAT(53)`, so the captured `SQL_FLOAT` type 6 / size 53
  is unchanged); `ts_value` uses the ODBC timestamp escape
  `{ts '2024-01-02 03:04:05.123'}` (the SQL Server ODBC driver translates it;
  the host normalizer rewrites it to `TIMESTAMP '...'`, which H2 accepts), and
  `ts_null` is `CASE WHEN 1 = 0 THEN {ts '...'} END` for a typed NULL. The only
  capture delta is `ts_value.nullable` true → false (a non-NULL constant); the
  type code 93, size 23, scale 3, and every cell value are unchanged. The
  capture is the oracle for the driver-defined metadata, so this is recorded,
  not contested.

### 2026-12-13 — No captured query fixture exercises the v2 `parameters` path — resolved (2026-12-15, task `0-query-fixture-parameter-case`)
- Found by: tester, while `0-query-fixture-cases`
- Observed: `test-data/expected/query-baselines.json` is now `schemaVersion: 2`
  and the loader/runner accept a case-level `parameters` array, but none of the
  eight checked-in cases carries one; only the inline `query_fixture_schema`
  tests exercise the parse path. The matrix (`country_revenue`,
  `customer_types`, `order_types`, `scalar_edge_values`, `wide_text`,
  `unicode_wchar`, `many_rows`, `empty_result`) covers `readAs`, typed
  metadata, NULL cells, a part read, and pagination, not binding.
- Expected: this is a deliberate scope cut for the fixture slice, not a
  behavior gap. The binding path is covered by the parameter tier
  (`test-data/expected/parameter-baselines.json`) for the functions it names;
  the query fixture's own `parameters` field has no capture.
- Resolution: task `0-query-fixture-parameter-case` adds `customer_lookup_by_id`
  (`select name from customers where customer_id = ?`) with one `# parameters:`
  input binding captured through `SQLBindParameter` + `SQLExecDirect`, and the
  capture tool now emits the case-level `parameters` array into
  `query-baselines.json`. The mock's existing parameterized fallback and the Java
  sample's `QueryCatalog.BY_ID_PREFIX` serve the case, so no host, mock, proto,
  or sample change was needed.

## Function baselines (Phase 0a)

- **Replay the captured scenarios against flex-odbc.** The JSON and matcher live
  in `test-harness/src/function_baselines.rs`, and replay lives in
  `test-harness/src/function_baseline_replay.rs`. The lifecycle,
  `SQLExecDirect`, `SQLFreeStmt`, `SQLFetch`, `SQLGetData`, `SQLCloseCursor`,
  prepare/execute, metadata, and free-handle scenarios replay green. The only
  pending scenarios are the explicit `PENDING_REPLAY` deviations below
  (`set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration`).
- **Reconcile captured deviations with the current connection surface.** The
  SQL Server driver differs from the host in two captured places:
  - `SQLDriverConnect` with an empty string: SQL Server returns `IM002`;
    the host returns `08001`.
  - `SQLSetEnvAttr` with an unknown attribute: SQL Server returns `HY011`;
    the host returns `HY092`. (The too-late case, after a connection is
    allocated, matches: both return `HY010`.)
  Both deviations are **expected and permanent for a host-local driver**, so
  they stay pending rather than being "fixed" (2026-12-05 review):
  - The unknown-attribute case is a Driver Manager behavior. The reference's
    [SQLSetEnvAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17)
    SQLSTATE table assigns an invalid attribute to `HY092` (marked "(DM)") and
    says connection attributes set through `SQLSetEnvAttr` also return `HY092`.
    The captured `HY011` comes from `sqlsrv32.dll`'s own handling; the host's
    `HY092` matches the reference, so the host must not change. `diag_rec_iteration`
    is pending for the same reason: its asserted `set_env_attr` step carries the
    `HY011` capture, and the dependent diagnostic steps are consequences of it.
  - The empty-connection-string case is likewise a Driver Manager behavior: a
    connection string with no `DRIVER`/`DSN`/`FILEDSN` keyword is a DSN lookup
    the DM performs and answers `IM002`; the host never sees the DM's lookup and
    reports `08001` (client unable to establish a connection), which the
    reference defines for a driver-level connect failure.
  Replaying these green would require the DM's behavior inside a driver, so the
  entries stay in `PENDING_REPLAY` with these reasons.
  - A sidecar transport failure during connect: the host returns `08001`
    (unable to establish). The reference also defines `08S01` for a link
    failure before completion; the host keeps `08001`.
  Resolve each in the phase that touches it, using the captured scenario; do not
  change behavior in the capture-only change.
- **Server-specific scenarios are capture-only.** SQL syntax and object errors
  (`42S02`), native errors, and message text depend on the SQL Server driver
  version. `captured_with` records the driver and DBMS versions used to produce
  the file; matched steps assert only the portable fields.
- **Capture tool credentials.** The SA password is read from
  `FLEX_ODBC_BASELINE_PASSWORD`/`MSSQL_SA_PASSWORD` and never written to the
  JSON; the harness schema test rejects credential markers.
- **Java toolchain parity.** The local `JAVA_HOME` points at JDK 17 while the
  docs and CI use 21; the POM targets 17. Unrelated to this work.

## IPC and concurrency (cross-cutting)

### 2026-12-11 — C# listener setup leaks TLS material when a pre-start step throws — resolved (2026-12-12, task `7-csharp-listener-tls-disposal`)
- Found by: task-reviewer, while reviewing `7-grpc-server-chain-loading` (Phase 7)
- Observed: `samples/csharp-sample/src/Server/GrpcServer.cs` `Bind` creates the
  leaf certificate, the intermediate chain, and the client-CA collection
  before the only catch, which wraps `app.StartAsync()`. A throw from
  `LoadClientCa`, `builder.Build()`, or `MapGrpcService` leaks those
  certificates; the intermediate chain joins a pre-existing window.
- Expected: every `X509Certificate2` the listener owns is disposed on every
  failure path before startup succeeds.
- Needed: widen the try/catch to cover material creation through startup, or
  hold the material in a disposable that owns all three collections. A small
  separate fix with no observable behavior change.
- Resolved (2026-12-12, task `7-csharp-listener-tls-disposal`): a private
  `ListenerMaterial` owner now holds the leaf, the intermediate chain, and the
  client-CA roots. `Bind` creates it immediately after `config.Validate()` and
  covers material creation, builder construction, `Build`, `MapGrpcService`,
  and `StartAsync` with one try/catch that disposes the material exactly once
  on failure. Success transfers ownership to `GrpcBoundServer`, whose `Stop`
  remains the only disposer on the normal path, so the failure path and the
  successful owner never overlap. The success path and TLS behavior are
  unchanged.

### 2026-12-09 — `SQLDisconnect` connection-timeout expiry posts `08S01`, not the reference's `HYT01` — resolved
- Found by: architect, while landing `arch-f1-teardown-deadline` (Phase 7,
  architecture finding F1)
- Observed: `SQLDisconnect` keeps DBC `SQL_ATTR_CONNECTION_TIMEOUT` (0 = no
  deadline), but an expired deadline takes the transport-failure path:
  `sdk/src/odbc/ffi/connection.rs` records `08S01` and calls
  `env.shutdown()` only when the transport did not apply its own fate. The
  `SQLDisconnect` reference lists `HYT01` ("The connection timeout period
  expired before the data source responded to the request, and the connection
  is still active").
- Expected: `HYT01` on the DBC for a connection-timeout expiry, per the
  reference's SQLSTATE table. `docs/test-specs/phase-7/teardown-deadline.md`
  deliberately pins today's `08S01` so a change stays visible.
- Needed: a separate change with its own test update; it alters a user-visible
  SQLSTATE and is outside F1's deadline-source fix.
- Resolution: `SQLDisconnect` now posts `HYT01` on an `IpcError::Timeout` and
  leaves the connection active — the DBC stays connected and its statements and
  explicit descriptors survive so the application can retry. `08S01` remains
  for a genuine link failure and `HY000` for a server-reported failure. The
  Phase 7 teardown-deadline fixture pins the rule
  (`test-harness/tests/teardown_deadline.rs`,
  `docs/test-specs/phase-7/teardown-deadline.md`).

### 2026-12-09 — `dropped_channel_fails_fast` can observe `Aborted` instead of `Closed` — resolved (2026-12-10, task `7-dropped-channel-fails-fast`)
- Found by: task-reviewer, while reviewing `arch-f3-server-panic` (Phase 7)
- Observed: `sdk/src/ipc/grpc.rs` `dropped_channel_fails_fast` failed once with
  `got Aborted` after `server.shutdown()` and passed on rerun; a shutting-down
  channel can surface `Code::Cancelled` rather than `Unavailable`, so the
  round trip that races the shutdown maps to `IpcError::Aborted`.
- Expected: a dropped channel is `Closed` (ADR 0007 §3); `Cancelled` is the
  per-request abort sentinel. The status mapping itself is unchanged and
  correct; the test races the server teardown.
- Needed: make the test synchronize with the channel shutdown, or pin the
  client's shutdown behavior so `Cancelled` cannot arrive after a deliberate
  shutdown. Pre-existing; not introduced by `arch-f3-server-panic`.
- Resolved (2026-12-10, task `7-dropped-channel-fails-fast`): the test now waits
  for the server to drop every accepted connection (`wait_for_live(&server, 0)`)
  and then retries the post-shutdown round trip while the client observes the
  close; each `Aborted` is a call that raced the teardown, and the final
  asserted outcome is `Closed`. `map_status` and the `Cancelled`-as-`Aborted`
  mapping are unchanged.

### 2026-12-09 — The Rust, C#, and Java CSV backends remain non-interruptible under statement cancel — resolved (2026-12-11, task `2-sample-cancel-interruptible`)
- Found by: task-coder, while implementing `7-sqlcancel-statement` (Phase 7)
- Observed: a matching statement cancel now sends `CancelRequest`. The gRPC
  server SDK intercepts it, answers the in-flight execute/fetch with `HY008`,
  and the CSV backends ran the whole query; the late result was discarded.
  The observable behavior was correct without a backend cancel hook.
- Expected: ADR 0002 §4/§5; the SDK owns cancel interception, so a backend that
  cannot interrupt is still conformant from the application's view.
- Resolved: the shared `flex_odbc_server` session now hands each blocking call a
  cloneable `CancelToken` (`SessionHandler::call_with_cancel`, defaulting to
  `call`), and `SessionSlot::cancel` trips it with the async signal. The Rust,
  C#, and Java sample dispatch passes the token to the CSV backend, which checks
  it in every source-row and page-row loop and returns `HY008` itself. A backend
  that ignores the token keeps today's observable behavior.

- **A second in-flight data request blocks on the server handler lock instead
  of returning `HY010` (2026-12-09) — resolved (2026-12-11, task
  `7-server-second-request-hy010`).** ADR 0002 §5 says a second data request
  is `HY010` and does not close the session; the server used to reject only a
  duplicate `request_id` and then wait on the handler mutex while the first
  call ran. The shared `flex_odbc_server` session now rejects a second data
  request while one is in flight with `HY010` in the second request's own
  reply shape, leaves the first call running, and keeps the session open; a
  server-crate concurrency test pins it with a blocked first handler. The host
  still serializes data requests per environment, so this remains unreachable
  from this driver. A low-severity follow-up from the architecture audit
  (`7-code-map-evaluation`), in the shared server crate rather than the host.
- **A client certificate/private-key mismatch is detected only at the TLS
  handshake (`7-grpc-client-auth`, 2026-12-07) — resolved by
  `7-grpc-auth-material-hardening`.** The plan builder now compares the leaf
  certificate's SubjectPublicKeyInfo with the configured key's public key, so a
  mismatch is a local `IM001` at `SQLAllocHandle(ENV)`, never an establish-time
  `08001`. Encrypted private keys and passphrase sourcing are not accepted in
  v1, certificate-store selection is not a host source, and provisioning,
  issuance, and rotation automation are operator tooling (ADR 0008 decision
  10).
- **#22 idle channel reuse and shutdown — resolved by `7-grpc-idle-reuse`
  (2026-12-11).** The per-environment channel now closes after
  `TransportIdleTimeoutMs` when no request is in flight and no connection is
  connected, and the next sidecar-backed call reopens it, reruns
  `hello`/`alloc_env`, and re-allocates each disconnected DBC (ADR 0007 §5).
  The close sends no `free_env`; a server-initiated close or transport failure
  still fails fast. Cross-environment reuse and `ipc.idle.timeout.ms` remain
  unimplemented: the host never reuses another environment's session, so the
  `free_env` full-reset contract the 2026-12-05 decision required is not
  needed, because each reopen starts a fresh session. The sidecar process path
  and its Job Object item stay closed (ADR 0007 §6); the setup-provider Job
  Object remains for the process the setup engine starts
  (`platform.rs::keep_child_on_host_exit`, used by `setup_engine/provider.rs`).
- **Sample-level cancellation is capability-gated (user decision, 2026-12-05;
  backends interrupt as of 2026-12-11).** The transport is out-of-band gRPC: the
  shared server SDK advertises `supports_cancel=true` and answers the in-flight
  call with `HY008`. Since task `2-sample-cancel-interruptible` it also passes a
  per-call `CancelToken` to `SessionHandler::call_with_cancel`; the Rust, C#,
  and Java CSV samples observe it between rows and stop early. A backend that
  ignores the token keeps today's observable behavior (the late result is
  discarded).
- **The Phase 4 `sql-get-functions` spec called id 1550 unsupported — resolved
  (2026-12-08).** `docs/test-specs/phase-4/sql-get-functions.md` and its
  `get_functions_unsupported` scenario (1550 = `SQL_API_SQLCANCELHANDLE`) predated
  the cancellation exports; slice 2a makes 1550 `true`. The scenario keeps its
  original name. The fixture re-records and re-verifies the 1550 capture
  (`SQL_FALSE`) through the baseline tool's single-scenario merge; that value
  stays reference-only (only the return code is matched). The host policy is
  `SQL_SUCCESS`/`SQL_TRUE` because the host exports both `SQLCancel` and
  `SQLCancelHandle`, pinned by `test-harness/tests/connection_get_functions.rs`.
- **The sidecar cannot observe a host-local cursor close — resolved
  (2026-12-11, task `2-sql-close-cursor-release-sidecar`).** Originally
  `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` were host-local (D19) and sent
  nothing, so the mock and the three CSV backends kept a connection's
  active-statement slot (D17, `SQL_MAX_CONCURRENT_ACTIVITIES = 1`) until
  `SQLFreeHandle(SQL_HANDLE_STMT)` or disconnect. The additive `free_cursor`
  now releases the slot (and the pending page, catalog cursor, and static
  snapshot) on both close paths when a cursor is open;
  `concurrency_limit_close_cursor_releases` and
  `concurrency_limit_free_stmt_close_releases` pin the close-then-execute
  release. An exhausted cursor with no close still stays active until
  free/disconnect, matching SQL Server's behavior.
- **General multiplexing and per-connection parallelism are not implemented.**
  The host serializes data requests per environment by choice; the Driver Manager
  permits out-of-band `SQLCancel` and does not require the host mutex. The first
  cancellation design is same-pipe and single-slot (ADR 0002, #1).
- **Remote/gRPC sidecars: the transport, server SDKs, and cross-language
  conformance run.** One ODBC environment opens one TLS channel to a server,
  connections share it, and `free_env` closes it (ADR 0007 §5); the unary
  `Sidecar.Call` carries the v1 envelope, and a missed deadline cancels the RPC
  without killing the session (ADR 0007 §3). The Rust, C#, and Java server SDKs
  are in `crates/flex-odbc-server` and the two samples. The harness runs the
  lifecycle, query, and function-replay tiers with the checked-in
  `function-baselines`/`query-baselines` oracles against an in-process Rust
  listener (`test-harness/tests/grpc_conformance.rs`), the compiled Rust
  sample, and the C# and Java sample servers through the start-once `--sidecar`
  fixture (`docs/test-specs/phase-7/grpc-cross-language-host-tiers.md`).
  `scripts/test.ps1` runs the base lifecycle through the DLL plus the library
  golden waves for all three samples; the `rust-sample`, `csharp-sample`, and
  `java-sample` CI jobs run the base lifecycle and both golden waves in DLL
  mode against each server. The full request matrix is explicit: the C# and
  Java router tests walk every protocol-v1 body, and the server suites mirror
  the Rust SDK's 64 MiB bound, TLS-only listener, token/mTLS auth, cancel, and
  bounded idle-close cases. The `grpc-conformance` and `grpc-mtls-conformance`
  jobs keep the in-process Rust tiers and the cross-language mutual-TLS cases
  green; the matrix exercises a configured client CA with no bearer token, a
  rejected handshake for a missing or untrusted client certificate, and a
  successful mTLS handshake/session in Rust, C#, and Java. The operator surface
  is in `docs/grpc-deployment.md`: registry keys, loopback/remote examples, the
  `IM001`/`08001`/`08S01` mapping, and the timeout and bounded idle-close
  policy. The credential lifecycle and its host/tooling boundary are settled
  in ADR 0008 decision 10 and the deployment guide; deployment automation
  (endpoint provisioning, certificate and token distribution, rotation) is
  operator-owned tooling outside this repository. The server-side authorization
  decision point landed (ADR 0007 §4a); remote audit shipping remains
  operator-owned. The C# and Java servers load the whole certificate chain from the
  PEM (leaf first) and present its intermediates, so only the root CA must be
  reachable through the platform trust store (2026-12-11, task
  `7-grpc-server-chain-loading`). The transport imposes an
  internal 1 s connect timeout so an unreachable endpoint fails fast.
- **The Rust sample's gRPC cancel is not an interruptible backend.** The
  server SDK advertises `supports_cancel` on the gRPC hello and answers the
  cancelled call with `HY008` as soon as a cancel arrives, but the sample's
  `CsvBackend` runs on a blocking handler that cannot be interrupted. The late
  handler result is discarded and the next call proceeds after it returns.
  This is the sample backend's limitation, not a protocol change; a backend
  that can stop work can use the same SDK surface.
- **ODBC asynchronous execution is out of scope.** `SQL_ATTR_ASYNC_ENABLE`,
  `SQL_STILL_EXECUTING`, `SQLCompleteAsync`, and polling are not implemented; the
  Driver Manager's per-handle rules are recorded in ADR 0002.
- **Parent teardown is not locally atomic.** `SQLFreeHandle` checks the child
  set and then tears down; the Driver Manager is expected to serialize that
  against child allocation. Direct-FFI callers must not race a parent free. A
  future transport-level close marker (gRPC or equivalent) will restore the
  local reservation before the RPC.
- **Idle channel reuse/shutdown is implemented (ADR 0007 §5).** The host
  closes a channel with no request in flight and no connected connection after
  `TransportIdleTimeoutMs`, and the next sidecar-backed call reopens it; an
  idle close sends no `free_env`, and `SQLFreeHandle(ENV)` sends `free_env`
  only when the channel is open. There is no cross-environment pool.
- **Fetch is pull/unary.** The host asks for rows only from `SQLFetch` and
  `SQLFetchScroll`; there is no server-initiated streaming.

## Statement surface (Phase 0+)

### 2026-12-01 — SQLFetch advances the cursor but cannot return column data — resolved
- Found by: coder, while implementing `SQLFetch` (Phase 2, early)
- Observed: `SQLFetch` returns `SQL_SUCCESS`/`SQL_NO_DATA` and advances the
  cursor over the `Page` buffered by `SQLExecDirect`, but no column value was
  exposed: there was no `SQLBindCol` binding and no `SQLGetData`.
- Expected: the
  [SQLFetch reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  says fetch returns no data when no columns are bound but still moves the
  cursor; column retrieval belongs to `SQLGetData`/`SQLBindCol`.
- Resolution: ANSI `SQLGetData` with `SQL_C_CHAR` now returns an unbound
  column's value, indicator, and part-read continuation. `SQLBindCol`, other C
  target types, and wide entrypoints remain future work.

### 2026-12-01 — SQLFetch/SQLGetData conflate never-executed and executed-without-result — resolved
- Found by: reviewer, while reviewing `SQLFetch` and `SQLGetData` (Phase 2)
- Observed: `sdk/src/odbc/ffi/statement.rs` returns `SQL_ERROR`/`HY010` for
  both `SQLFetch` and `SQLGetData` whenever the statement has no cursor. The
  captured `fetch_before_exec_direct` proves the never-executed case; there is
  no capture for a statement that executed successfully but produced no result
  set.
- Expected: the ODBC references return `24000` (invalid cursor state) when the
  statement is in an executed state but has no result set, and `HY010` when the
  statement was never executed.
- Resolved (2026-12-10, task `2-sql-fetch-executed-no-result`): the SQL Server
  capture of `SQLExecDirect("set nocount on")` followed by `SQLFetch` or
  `SQLGetData` is `SQL_ERROR`/`24000`, matching the reference. Both functions
  now read the statement's executed state (tracked independently of the result
  set) and return `24000` for executed-without-result while keeping `HY010`
  for never-executed and prepared-not-executed statements. Scenarios
  `fetch_executed_no_result` and `get_data_executed_no_result` replay green;
  specs `docs/test-specs/phase-2/sql-fetch.md` and
  `docs/test-specs/phase-2/sql-get-data.md`.
- Residual: `.claude/rules/odbc-behavior.md` still describes the `SQLFetch`
  and `SQLGetData` no-result cases as `HY010`, and its `SQLFreeStmt` bullet
  does not say that `SQL_CLOSE` with no cursor open has no effect (so an
  executed non-query stays `24000`). The sensitive-file guard denies writes
  under `.claude/`; update those three bullets when such writes are permitted.
  No code change.

- Typed and NULL cells: the fixture CSV format has no quoting and no NULL
  representation; comparison is textual with numeric/boolean normalization.
- Fetch is pull/unary: the host sends a fetch request only from `SQLFetch` or
  `SQLFetchScroll` when the buffered `Page` reports `has_more`, with no server
  streaming or prefetch.

## ODBC object model and host query pipeline (future)

### 2026-12-06 — Connection and connect-prompt orchestration lives in the thin FFI adapter — resolved (2026-12-11, task `7-ffi-orchestration-placement`)
- Found by: reviewer, while reviewing `6-setup-prompt-modes`
- Observed: `sdk/src/odbc/ffi/connection.rs` now holds `plan_connect`,
  `run_prompt`, and the phase-3a `connect`, `connect_precheck`, and
  `connect_forwarded` (roughly 250 lines of setup/DSN orchestration), not just
  the C-shaped buffer and handle work that ADR 0003 section 4 assigns to
  `sdk/src/odbc/ffi/`.
- Expected: ADR 0003 section 4 and the `CLAUDE.md` placement rule — behavior
  belongs on the owning object (a `Connection` method or a domain module); the
  FFI entrypoint stays thin.
- Needed: move the connection/connect-prompt behavior onto the connection
  object or a `sdk/src/odbc/` domain module in a focused refactor PR. No
  behavior change. Low; the phase-3a precedent is why this slice extends the
  pattern rather than moving it here.
- Resolved: `7-ffi-orchestration-placement`. The orchestration moved verbatim
  into `sdk/src/odbc/connect.rs` (`ConnectPlan`, `plan_connect`, `run_prompt`,
  `connect`, `connect_precheck`, `connect_forwarded`, and their helpers), and
  sidecar operation-reply mapping moved into `sdk/src/odbc/response.rs` so the
  domain layer does not depend on an `ffi/` module. `ffi/connection.rs` keeps
  the C-ABI entrypoints, handle/argument validation, echo writing, teardown,
  and the setup dialog Test harness. No behavior or wire change; the
  characterization suite in `connection_driver_connect_prompt.rs` and
  `docs/test-specs/phase-7/ffi-orchestration-placement.md` pin it.

### 2026-12-02 — Host SQL parsing, rewriting, and optimization — open
- Found by: architect, while designing the object model (ADR 0003)
- Observed: the host sends the SQL text verbatim to the sidecar; there is no
  parser, rewriter, or optimizer, and no `Query` object yet. The project owner
  has decided the host will eventually parse/rewrite/optimize and re-emit SQL
  text to the sidecar; a serialized protobuf plan/AST is a later alternative.
- Expected: ADR 0003 section 7. Parser errors must be retained in the `Query`
  and surfaced at `SQLExecute`, matching the captured prepare/execute timing.
- Needed: choose and pin a parser, define the rewrite rules and the dialect
  boundary, keep the protocol on SQL text for the first form, and treat the
  protobuf plan (with sidecar plan execution) as a separate future ADR.

### 2026-12-02 — Sidecar query catalogs must accept host-rewritten SQL — resolved (2026-12-13, tasks `0-starters-normalized`, `0-java-normalized-catalog`)
- Found by: architect, while designing the object model (ADR 0003)
- Observed: the Rust, C#, and Java samples normalize SQL and match exact
  catalog strings; host-side rewriting will change the text they receive.
- Expected: the golden `--queries` tier compares the samples against the SQL
  Server oracle, so a catalog mismatch fails immediately.
- Resolution: every sample catalog now stores the host normalizer's ANSI
  output. The Rust and C# starters were rekeyed in `0-starters-normalized`;
  the Java sample advertises `supports_normalized_sql` and rekeys the two
  wide bracket-alias keys in `0-java-normalized-catalog`
  (`docs/test-specs/phase-0/java-normalized-catalog.md`). A raw T-SQL
  spelling that reaches a backend misses the one catalog and is `HYC00`; no
  sample falls back to a raw lookup.

### 2026-12-02 — SQLRowCount for searched DML needs the response status shape — resolved (task `1-sql-row-count-searched-dml`)
- Found by: architect, while designing the metadata slice (ADR 0003)
- Observed: the interim `SQLRowCount` returns `-1` for a non-empty SELECT and a
  successful non-query, and `0` for a zero-row result set.
  Searched-DML counts need `SQL_NO_DATA`/`SQL_SUCCESS_WITH_INFO`, which
  `OperationResponse` cannot represent (see the existing SQLExecDirect item
  above).
- Expected: [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17).
- Resolution: `OperationResponse.affected_rows` (field 9, `optional uint64`)
  carries the count; `SQLExecDirect`/`SQLExecute` cache it, a `SQL_NO_DATA`
  reply caches its explicit `0`, and a success-with-info reply caches its
  count. The non-empty-SELECT and non-query fallbacks are unchanged. Six
  captured scenarios replay green; the spec is
  `docs/test-specs/phase-1/sql-row-count.md`.

### 2026-12-08 — Prepared searched DML under SET NOCOUNT ON reports 0 instead of -1 — resolved (2026-12-10, task `1-sql-row-count-nocount-prepared`)
- Found by: reviewer, while reviewing task `1-sql-row-count-searched-dml`
- Observed: a searched DML replied without `affected_rows` (the sidecar honored
  `SET NOCOUNT ON`) caches the page-less prepared fallback `0` when it was
  prepared and run through `SQLExecute`. The reference says an unavailable
  affected-row count is `-1`. The wire cannot distinguish this reply from the
  captured prepared non-query (`0`), because both are a success with no count.
- Expected: [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17) —
  "returns -1 if the number of rows affected is not available".
- Needed: a wire signal that separates a count that was suppressed from one
  that does not apply (for example an explicit status on the DML reply), then
  capture a prepared searched DML under NOCOUNT and replay it. The directly
  executed NOCOUNT scenario (`row_count_after_update_nocount`, `-1`) is
  captured and green; no scenario exercises the prepared form yet.
- Resolution: `OperationResponse.affected_rows_unavailable` (field 10,
  `optional bool`) separates a suppressed count from one that does not apply.
  The host caches `-1` when field 9 is absent and field 10 is true, for both
  `SQLExecDirect` and `SQLExecute`; the mock and the three CSV backends set it
  for a DML suppressed by connection-scoped `SET NOCOUNT ON`, and a DDL or
  other non-query whose count does not apply leaves it unset. The prepared
  scenario `row_count_after_execute_update_nocount` captured `-1` and replays
  green; the spec is `docs/test-specs/phase-1/sql-row-count.md`.

## Supply chain (Scorecard)

### 2026-12-11 — Scorecard CodeReviewID: `main` has no required approving review — resolved (accepted risk)
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #72 (`Scorecard/CodeReviewID`, `refs/heads/main`)
  reports `score is 0: Found 0/22 approved changesets`. The pin and
  token-permission findings were fixed in PR #432; this one is a repository
  setting, not code.
- Expected: branch protection on `main` should require an approving review
  before merge, so recent changesets record an approval.
- Resolution: accepted risk; required approvals stay off. They would gate every
  agent-driven PR on a human approver and slow the queue. Behavior is instead
  covered by the written specs, the SQL Server captures, the reviewer role, and
  the required status checks. Revisit if the maintainer count grows.

### 2026-12-11 — Scorecard SecurityPolicyID: policy detected but not linked — open
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #71 (`Scorecard/SecurityPolicyID`,
  `refs/heads/main`) reports `score is 4: security policy file detected:
  Warn: no linked content found`, although `SECURITY.md` exists at the
  repository root and `README.md` links it.
- Expected: the repository security policy should be detected and linked;
  private vulnerability reporting is already enabled.
- Needed: verify the "Security > Policy" repository setting and re-run
  Scorecard. If the warning persists, investigate the Scorecard
  `SecurityPolicy` check; the fix is a settings/URL change, not a source edit.

### 2026-12-11 — Scorecard CIIBestPracticesID: no OpenSSF Best Practices badge — open
- Found by: architect, while triaging the code-scanning alerts after PR #432
- Observed: code scanning alert #73 (`Scorecard/CIIBestPracticesID`,
  `refs/heads/main`) reports `score is 0: no effort to earn an OpenSSF best
  practices badge detected`.
- Expected: the project registers at <https://www.bestpractices.dev/> and links
  its badge from the README, as the README already does for the Scorecard badge.
- Needed: a maintainer registers `flex-connect/flex-odbc`, completes the
  self-assessment, and adds the badge. The action is external to this
  repository.

## CI conformance

### 2026-12-15 — Nightly perf job is report-only and cannot detect a regression — resolved (2026-12-16, `feat/nightly-perf-gate`)
- Found by: architect, while `fix/perf-ci-benchmark-step` (the benchmark
  smoke-test cost fix)
- Observed: `perf_dm_nightly` runs `perf.ps1 -Target mock -Dm` and
  `-Target java/h2 -Dm` and uploads `perf-dm-reports`, but checked in no
  baseline, passed no `-Compare`/`-Enforce`, and kept no history, so it
  published numbers nobody compared. The scheduled run was also cancelled
  within minutes by the next push to `main` because `concurrency.group`
  keyed only on the ref; the group now includes `github.event_name` and a
  scheduled run is never cancelled, so the job can complete.
- Expected: ADR 0016 §4/§5 staged gating — a reviewed machine-tagged
  baseline, `-Compare`/`-Enforce`, and the 20-consecutive-green promotion
  rule.
- Resolved: ADR 0016 decision 9 and `feat/nightly-perf-gate`. The job enforces
  the checked-in baselines `tools/perf/baselines/mock-dm.json` and
  `java-h2-dm.json` with `-Compare -Enforce -RequireMatch`: a regression exits
  `3` and a machine tag that does not match exits `4`, and either fails the
  scheduled run instead of publishing an uncompared report. The comparison is
  normalized by the target's `env.parallel` phase and the CPU model is
  recorded but not matched, because the `windows-latest` pool mixes CPU models
  whose absolute p95s differ by up to 1.7x while the normalized ratios agree
  within about 10%. A `workflow_dispatch` trigger captures or refreshes a
  baseline. Failure notification needs no workflow code: GitHub sends
  scheduled-workflow notifications to the user who last modified the cron
  lines, at that account's notification email, so the public repository
  carries no address, mail action, or SMTP secret.
- Remaining (owner): promote the job to a required check under the §5 evidence
  rule, and tighten the tolerance from the spread of matched runs.

### 2026-12-16 — The nightly ratio gate is blind to a machine-wide slowdown — open
- Found by: architect, while `feat/nightly-perf-gate` (the nightly DM gate)
- Observed: the nightly comparison divides each phase's p95 by the run's
  `env.parallel` phase, so a regression that slows the calibrator too — a
  slowdown confined to the parallel path, or one that slows every phase
  uniformly — leaves every ratio unchanged and is not gated. The absolute
  per-phase deltas stay in the report, so a reader sees it, but no run fails.
- Expected: a calibration measurement that does not run through the driver.
- Fix: add a host-side calibration phase to the mock and sidecar workloads
  (fixed CPU work in the benchmark process, no driver call) and normalize by
  it, so driver-wide slowdowns raise the ratios. It changes the phase tables,
  the baselines, and the phase-count assertions in the perf specs.

### 2026-12-16 — The checked-in mock Driver Manager baseline predates the two `mock.convert.*` phases — open
- Found by: reviewer, while reviewing `perf-p15-datatype-conversion` (P15)
- Observed: P15 grows the mock target from 16 to 18 phases, but the checked-in
  `tools/perf/baselines/mock-dm.json` still records 16 and
  `report.rs`'s `dm_baselines_are_valid` asserts 16, so the nightly DM
  comparison silently skips `mock.convert.query` and `mock.convert.page`; the
  absolute numbers still print, but no DM run is gated on them.
- Expected: the checked-in DM baseline and its phase-count assertion cover the
  target's phase list, so the nightly `-Compare -Enforce` gates the two new
  phases.
- Fix: regenerate `tools/perf/baselines/mock-dm.json` with an elevated
  `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup -Out
  target\perf\mock-dm.json`, commit it, and update the
  `dm_baselines_are_valid` expected count (16 → 18) with the corresponding
  `docs/test-specs/phase-0/perf-dm-nightly.md` rows. Operator-run because DM
  registration needs elevation; the P15 one-PR scope excludes the baseline.

### 2026-12-06 — Sample-job conformance quoting is not workspace-space-safe — resolved (2026-12-11, task `7-sample-conformance-quoting`)
- Found by: reviewer, while restructuring the sample conformance CI jobs
- Observed: `.github/workflows/ci.yml` pre-quoted each `--sidecar` command and
  passed it through `Start-Process -ArgumentList`, which joins arguments with
  spaces and does not escape them. The inner quotes were consumed by the
  harness's first argv parse, so each mode received the intended single
  `--sidecar` value only while `github.workspace` had no spaces (as on
  GitHub's `D:\a\<repo>\<repo>` runners). The sample jobs later moved to the
  `sample-conformance` composite action and `scripts/sample-conformance.ps1`,
  which used `& $harness`; the default-mode first parse was already safe, and
  the remaining latent defect was the Legacy mode (Windows PowerShell 5.1,
  pwsh 7.2 and earlier).
- Expected: the harness `--sidecar` value should survive both parses for any
  workspace path; backslash-escape the inner quotes or pass one pre-built
  argument string.
- Resolved: `scripts/sample-conformance.ps1` builds the value once and launches
  the harness through `ProcessStartInfo` with a CRT-escaped argument string,
  bypassing PowerShell's native `&` marshalling, so the value survives both
  parses under Legacy, Standard, and Windows modes. Its `-SelfTest` stages the
  mock under a path with spaces and `scripts/test.ps1` runs it in the D3 gate;
  roadmap D21 records the rule. Spec:
  `docs/test-specs/phase-7/sample-conformance-quoting.md`.

### 2026-12-11 — Local sample tiers still pre-quote `--sidecar` through native marshalling — resolved (2026-12-12, task `7-sample-conformance-sidecar-quoting`)
- Found by: reviewer, while reviewing `7-sample-conformance-quoting` (Phase 7)
- Observed: `scripts/test.ps1`'s local sample tiers still pass a pre-quoted
  value through PowerShell's native `&` marshalling: the sequential
  `cargo run ... --sidecar "\"$Sidecar\""` lines and the `Invoke-ParallelJobs`
  `Start-Job` script block that forwards `$Job.Args` (which carry a pre-quoted
  sample command) to `& $Job.FilePath @arguments`. On a workspace path that
  contains spaces under Legacy `$PSNativeCommandArgumentPassing` (Windows
  PowerShell 5.1, pwsh 7.2 and earlier) the first parse can split the value —
  the failure the CI sample jobs no longer have (roadmap D21). The default
  Windows/Standard mode is already safe, and GitHub's workspace has no spaces,
  so CI is unaffected.
- Expected: the local tiers should deliver the quoted `--sidecar` value through
  both parses on any workspace path, like `scripts/sample-conformance.ps1`.
- Resolved: the construction and launch helpers moved out of
  `scripts/sample-conformance.ps1` into a shared `scripts/harness-invocation.ps1`
  dot-sourced by both scripts. The local sequential tiers call
  `Invoke-SampleHarness` and the `Invoke-ParallelJobs` `Start-Job` runner calls
  `Invoke-Process`, both of which hand one CRT-escaped command line to
  `ProcessStartInfo`, so the quoted `--sidecar` value survives any workspace path
  under every `$PSNativeCommandArgumentPassing` mode. Tier names, arguments,
  ordering, and observable output are unchanged; no driver, wire, sample, or
  baseline change.

### 2026-12-06 — A failed mode hides the other mode's conformance log — resolved
- Found by: reviewer, while restructuring the sample conformance CI jobs
- Observed: in each sample job's conformance step the non-zero-exit `throw`
  sits inside the log-printing loop, so when one mode fails the other mode's
  log and its `replay against:` line are not printed.
- Expected: every mode's log should be printed before the step fails, so one
  failing mode does not hide the other's output.
- Resolution: the DLL-only step prints every wave's log first and runs all
  exit checks afterwards, so one failing wave cannot hide the other's output.

## SQLProcedureColumns (Phase 5)

### 2026-12-06 — `.claude/rules` are stale after SQLProcedureColumns — resolved (2026-12-09 closeout)
- Found by: coder, while implementing `SQLProcedureColumns` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLProcedureColumns` bullet;
  `.claude/rules/wire-protocol.md` omits `get_procedure_columns = 32` and
  `GetProcedureColumnsRequest` from its envelope and optional-filter lists. The
  landed branch has 74 exported symbols, 51 supported ids, and twenty-five wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This supersedes the
  older counts and remains open with the other rules-staleness items.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.

### 2026-12-06 — `SQLProcedureColumns` `CatalogName=""` semantics are uncaptured — resolved (2026-12-11)
- Found by: reviewer, while reviewing `SQLProcedureColumns` (Phase 5)
- Observed: `test-harness/tests/statement_procedure_columns.rs` asserts that
  `CatalogName=""` matches nothing, and the mock helper
  (`catalog_or_schema_matches`) and the three CSV samples treat an empty
  catalog filter the same way; this mirrors the existing `SQLTables`/
  `SQLColumns` catalog tier. No SQL Server scenario captured an empty
  `CatalogName`, and the reference says `""` denotes procedures that do not
  have catalogs while the samples report a NULL `PROCEDURE_CAT`.
- Expected: [SQLProcedureColumns reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17),
  Arguments: an empty `CatalogName` denotes procedures without catalogs; the
  `PROCEDURE_CAT` result column is NULL (or `""`) for procedures that do not
  have catalogs.
- Capture (2026-12-11): `sql_procedure_columns_catalog_empty` (`CatalogName`
  `""`, schema/proc/column null) returns `SQL_SUCCESS` with the 20 captured
  columns and 0 rows. SQL Server gives every procedure a catalog, so there are
  no catalog-less procedures there; row counts are reference-only and never
  matched.
- Decision (architect, 2026-12-11): `CatalogName` is an ordinary literal
  argument and `""` denotes procedures that do not have a catalog, so an empty
  filter matches a backend row whose `PROCEDURE_CAT` is absent (NULL or empty).
  Null is unconstrained; any other literal matches only an equal catalog name.
  The CSV sample catalog has no catalog (`PROCEDURE_CAT` NULL), so
  `CatalogName=""` must select both sample procedures, while
  `"flex_odbc_test"` and `"fl%"` still select none. `SchemaName` remains a
  search pattern: `""` matches only the empty schema, so it still returns no
  rows for the `"dbo"` sample schema.
- Needed: align the mock (`test-harness/src/bin/mock_sidecar.rs`) and the three
  sample backends in the implementation commit of the same PR. The host
  forwards the filter verbatim, so there is no host behavior change.
- Siblings: `SQLProcedures`, `SQLPrimaryKeys`, `SQLForeignKeys`,
  `SQLStatistics`, `SQLSpecialColumns`, `SQLTablePrivileges`, and
  `SQLColumnPrivileges` still treat an empty catalog as matching nothing; each
  is deferred to its own task (one function per PR, D18).

## SQLTablePrivileges (Phase 5)

### 2026-12-06 — `.claude/rules` are stale after SQLTablePrivileges — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `SQLTablePrivileges` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLTablePrivileges` bullet; its `SQLTables`
  bullet still says only `SQLForeignKeys` remains. `.claude/rules/wire-protocol.md`
  omits `get_table_privileges = 33` (and the earlier 29/31/32 entries) from its
  envelope list. The wide `SQLTablePrivilegesW` followed on the same branch
  (2026-12-06), so the branch now has 80 exported symbols, 52 supported ids,
  and twenty-eight wide entrypoints; `docs/conformance-matrix.md`,
  `docs/handoff.md`, `DEVELOPMENT.md`, and `docs/roadmap.md` are updated. This
  supersedes the older counts and remains open with the other rules-staleness
  items. The rules also need the `SQLTablePrivilegesW` wide-list entry beside
  the ANSI bullet recorded here.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.

## SQLColumnPrivileges (Phase 5)

### 2026-12-06 — `.claude/rules` are stale after SQLColumnPrivileges — resolved (2026-12-09 closeout)
- Found by: architect, while landing `SQLColumnPrivileges` (Phase 5)
- Observed: `.claude/rules/odbc-behavior.md` still shows 39 supported ids / 55
  exported symbols and has no `SQLColumnPrivileges` bullet; its `SQLTables`
  bullet still says only `SQLForeignKeys` remains. `.claude/rules/wire-protocol.md`
  omits `get_column_privileges = 34` (and the earlier catalog entries) from its
  envelope list. The ANSI slice adds one export, so the surface at that point
  was 81 exported symbols, 53 supported ids, and twenty-eight wide entrypoints;
  `docs/conformance-matrix.md`, `docs/handoff.md`, `DEVELOPMENT.md`,
  `README.md`, and `docs/roadmap.md` are updated. The wide
  `SQLColumnPrivilegesW` followed on the same branch (2026-12-06), so the
  branch now has 82 exported symbols, 53 supported ids, and twenty-nine wide
  entrypoints; `docs/conformance-matrix.md`, `docs/handoff.md`,
  `DEVELOPMENT.md`, and `docs/roadmap.md` are updated for the wide form. The
  rules also need the `SQLColumnPrivilegesW` wide-list entry beside the ANSI
  bullet recorded here. This supersedes the older counts and remains open with
  the other rules-staleness items.
- Expected: the rule files track the landed surface.
- Needed: apply the updates when writes under `.claude/` are permitted. The
  harness's sensitive-file guard denies architect writes to `.claude/`. No code
  change.

## Export gate (Phase 5)

### 2026-12-07 — `.claude/rules` still says to update the removed `EXPORTED` — resolved (2026-12-09 closeout)
- Found by: architect, while landing `5-export-check-bidirectional` (F7)
- Observed: `.claude/rules/odbc-behavior.md` ends its add-an-entrypoint
  instruction with "update `sdk/abi-tests`'s `EXPORTED`, `scripts/test.ps1`,
  and the docs". The private `EXPORTED` array was removed; an entrypoint now
  adds one line to `sdk/abi-tests/exported-symbols.txt`, which the ABI test and
  `scripts/test.ps1` both read. The rule file also carries the older
  supported-id/export-count staleness.
- Expected: the rule file names the shared list, not the removed array.
- Needed: apply the update when writes under `.claude/` are permitted. No code
  change.

### 2026-12-07 — Phase 5 function specs still describe the removed `EXPORTED` — resolved (2026-12-10 docs sweep)
- Found by: architect, while landing `5-export-check-bidirectional` (F7)
- Observed: the phase-5 per-function specs (for example
  `docs/test-specs/phase-5/wide-attributes.md` and the catalog specs) tell the
  coder to grow `EXPORTED` to a new `[&str; N]`. That array no longer exists;
  adding an entrypoint now adds one line to
  `sdk/abi-tests/exported-symbols.txt`, and the gates compare the actual table
  rather than a declared length.
- Expected: future coder briefs and specs name the shared list.
- Needed: updated the phase-4/phase-5 specs and coder instructions to name
  `sdk/abi-tests/exported-symbols.txt` and the actual-table comparison. No code
  change.

### 2026-12-10 — Phase 5 specs still name the deleted `sdk/abi-tests/tests/exports.rs` — resolved
- Found by: reviewer, during the `5-spec-exported-sweep` docs sweep
- Observed: the phase-4/phase-5 specs still name
  `sdk/abi-tests/tests/exports.rs::<test>` for per-function ABI tests. The ABI
  suite was split into domain files (`connect.rs`, `statement.rs`,
  `catalog.rs`, `diagnostics.rs`, `auth_abi.rs`, `export_table.rs`), so that
  path is stale. The `EXPORTED` sweep fixed the export-list references and the
  two catalog test paths it touched; the per-test references remain.
- Expected: specs name the domain test file that owns each test.
- Needed: a docs-only path sweep when those specs are next touched. No code
  change.
- Resolved: `5-docs-abi-test-paths` (`feat/docs-abi-test-paths`). Every
  `exports.rs` reference in the phase-2/4/5 specs now names the domain file that
  owns the test (`connect.rs`, `statement.rs`, `catalog.rs`, `diagnostics.rs`,
  or `auth_abi.rs`); the shared `wide`/`diagnostic_state` helpers name
  `common/mod.rs`; the renamed `unusable_config` fixture helper names
  `DriverConfigFixture::unusable()`. The one verbatim queue quote in
  `export-check-bidirectional.md` is historical and stays as written. No code
  change.

### 2026-12-10 — Stale ABI line numbers and out-of-scope spec paths remain — resolved (2026-12-11, task `7-stale-abi-line-numbers`)
- Found by: reviewer, during `5-docs-abi-test-paths`
- Observed: the phase-2/4/5 path sweep repointed every `exports.rs` reference
  at its owning domain file, but test-plan line numbers taken from the deleted
  file remain (for example `docs/test-specs/phase-5/sql-array-binding.md:972`,
  `sql-col-attribute-w.md:526`, `sql-column-privileges-w.md:603`,
  `sql-columns-w.md:496`, `sql-describe-col-w.md:412`,
  `sql-foreign-keys-w.md:568`), and the phase-6/phase-7 specs still name
  `sdk/abi-tests/tests/exports.rs` (`phase-6/config-bad-driver-diagnostic.md:245`;
  `phase-7/grpc-only-slice2-deadlines.md`, `grpc-only-slice3-fixtures.md`,
  `grpc-only-slice4-flip.md`, `sqlcancel-statement.md`). Those files were
  outside this task's phase-2/4/5 scope.
- Expected: line references name the current file's line or drop the number,
  and every spec names the owning domain file.
- Needed: a docs-only follow-up when the phase-6/phase-7 specs are next
  touched. No code change.
- Resolved: `7-stale-abi-line-numbers` (`fix/stale-abi-line-numbers`). Every
  stale ABI test-plan line reference in the phase-5 specs and the phase-6
  test-isolation spec now names the current test function's line in its owning
  ABI domain file (`statement.rs`, `catalog.rs`, `connect.rs`,
  `diagnostics.rs`, or `common/mod.rs` for a shared type alias or helper), and
  the stale inner line ranges are dropped. The phase-6/phase-7 specs name the
  owning domain file (`connect.rs`, `statement.rs`, `catalog.rs`,
  `diagnostics.rs`, `timeouts.rs`, or `auth_abi.rs`). Documentation-only; no
  code change.

## Test environment cleanup (F10)

### 2026-12-07 — Conformance test files still mutate the environment without a guard — resolved
- Found by: reviewer, while reviewing `5-test-env-raii` (F10)
- Observed: `sdk/abi-tests/tests/exports.rs` and `test-harness/src/lib.rs` now
  use the shared `EnvGuard`, but 15 files under `test-harness/tests/` still call
  `std::env::set_var`/`remove_var` directly (52 occurrences). For example,
  `statement_columns.rs:419-422` sets `MOCK_SIDECAR_SQLSTATE` and
  `MOCK_SIDECAR_MESSAGE` and removes them at `:445-448`, so a panic between the
  two leaks them into a later test.
- Expected: those files use `flex_odbc_test_support::EnvGuard`, as the ABI tests
  and the harness library now do.
- Needed: a follow-up test-only PR. F10's stated scope was the ABI tests and the
  harness library.
- Status (2026-12-08): resolved by `5-conformance-env-guard` (branch
  `feat/conformance-env-guard`). All 15 files and 52 sites now use
  `flex_odbc_test_support::EnvGuard`; the four test-local `EnvGuard` shadows are
  deleted. Test-only; no driver behavior change.

## Fetch loop bounds (F11)

### 2026-12-07 — Sibling catalog tests keep unbounded fetch loops — resolved
- Found by: coder, while implementing `5-fetch-loop-bounds` (F11)
- Observed: F11 listed four loops, which now cap at `MAX_FETCH_ROWS = 201`.
  Six more test files still loop on `SQLFetch` until `SQL_NO_DATA` with no cap:
  `test-harness/tests/statement_column_privileges.rs:89`,
  `statement_foreign_keys.rs:136`, `statement_procedure_columns.rs:111`,
  `statement_procedures.rs:83`, `statement_statistics.rs:108`, and
  `statement_table_privileges.rs:81`. They were added after F11 was written and
  are outside its listed scope.
- Expected: the same `MAX_FETCH_ROWS` bound and overflow panic as the four F11
  sites.
- Needed: a follow-up test-only PR.
- Status (2026-12-08): resolved by `5-catalog-fetch-bounds` (branch
  `feat/catalog-fetch-bounds`). All six files now cap at
  `MAX_FETCH_ROWS = 201` with the same overflow panic as the four F11 sites.
  Test-only; no driver behavior change.

## Scrollable cursors (Phase 9)

### 2026-12-07 — Keyset-driven, dynamic, and mixed cursors are out of v1 — open
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the ADR supports forward-only and static/insensitive cursors only.
  Keyset-driven, dynamic, and mixed cursors need row identity or row versions,
  delete/update detection, and a live re-fetch contract that neither the wire
  nor the CSV samples have. A keyset or dynamic request is substituted with a
  static cursor and `01S02`.
- Expected: [Scrollable Cursor
  Types](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrollable-cursor-types?view=sql-server-ver17)
  and [SQL_ATTR_CURSOR_TYPE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: a later ADR that adds row identity/version and change detection to
  the wire.

### 2026-12-07 — Bookmarks are out of v1 — resolved (2026-12-12, task `9-cursor-bookmarks`)
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQL_ATTR_USE_BOOKMARKS` accepts only `SQL_UB_OFF`,
  `SQL_ATTR_FETCH_BOOKMARK_PTR` is `HYC00`, and `SQL_FETCH_BOOKMARK` is
  `HY106`. Binding column 0 remains `07006`.
- Expected: [SQLFetchScroll
  SQLSTATEs](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
  (`HY106` for `SQL_FETCH_BOOKMARK` with `SQL_UB_OFF`).
- Resolved: ADR 0010 decision 12 enables bookmarks on a static/scrollable
  cursor with `SQL_UB_ON`/`SQL_UB_VARIABLE`, column-0 binding with
  `SQL_C_BOOKMARK`/`SQL_C_VARBOOKMARK`, `SQL_ATTR_FETCH_BOOKMARK_PTR`, and
  `SQL_FETCH_BOOKMARK`, capability-gated on a bookmark-capable sidecar. The
  bookmark capture deviations remain recorded in the 2026-12-12 entry.

### 2026-12-07 — Positioned update/delete and bulk operations are out of v1 — resolved in part (2026-12-12)
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLSetPos`, `SQLBulkOperations`, and `SQL_ATTR_ROW_OPERATION_PTR`
  remain unsupported. A static cursor is read-only, so there is no positioned
  update, delete, refresh, or bulk fetch path.
- Expected: [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17)
  and [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17).
- Resolved in part (2026-12-12, task `9-sqlsetpos-positioned-updates`): ADR
  0010 decision 13 adds `SQL_POSITION`, `SQL_REFRESH`, `SQL_UPDATE`, and
  `SQL_DELETE` over a static snapshot, capability-gated on
  `supports_set_pos` and at `SQL_CONCUR_LOCK` for the write operations.
- Still open: the bulk operations below.

### 2026-12-12 — Bulk operations are out of v1 — open
- Found by: architect, while settling ADR 0010 decision 13
  (`9-sqlsetpos-positioned-updates`)
- Observed: `SQLBulkOperations`, `SQL_ADD`, `SQL_ATTR_ROW_OPERATION_PTR`, and
  the `SQLSetPos` `RowNumber = 0` multirow form stay unsupported. A multirow
  `SQLSetPos` is `HYC00` in this slice; single-row positioned operations land
  in decision 13.
- Expected: [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17)
  and the `SQLSetPos` multirow rules in the
  [SQLSetPos reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17).
- Needed: a row-operation-array design and a multirow wire shape; data-at-execution
  columns and optimistic concurrency stay deferred separately.

### 2026-12-12 — SQLSetPos on an unpositioned forward-only cursor reports HY109 before 24000 — accepted deviation
- Found by: reviewer, while reviewing `9-sqlsetpos-positioned-updates`
- Observed: `sdk/src/odbc/ffi/statement.rs` checks the forward-only cursor type
  before the BeforeStart/AfterEnd `24000` check, so `SQLSetPos` on a
  forward-only cursor that has not yet fetched returns `HY109`. The phase-9
  spec step 3 and the `docs/conformance-matrix.md` row list `24000` first. The
  fixture `set_pos_forward_only_is_hy109` fetches one row first and pins
  `HY109` for the positioned case; a reverting hunk made that fixture return
  `24000`, so the frozen fixture rejected the reorder.
- Expected: [SQLSetPos
  SQLSTATEs](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17).
  The reference permits both `HY109` and `24000` for this cursor state and does
  not order them.
- Decision (2026-12-12): keep `HY109` for an unpositioned forward-only cursor;
  both SQLSTATEs are reference-permitted and the fixture is frozen. Aligning
  the order would first require a forward-only `SQLFetch` to record
  `Cursor::position` so the fetched case still returns `HY109`; that is a
  separate cursor-state change. The docs sweep reconciles the spec and matrix
  wording.
- Residual: no code change. `docs/conformance-matrix.md` notes the observed
  precedence in the `SQLSetPos` row.

### 2026-12-07 — `SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF` is accepted but not honored — resolved
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLSetStmtAttr` accepts and reads back `SQL_RD_OFF`, but
  `SQLFetch`/`SQLFetchScroll` still retrieve bound data. The reference lets an
  application position the cursor and inspect the row status without paying for
  data retrieval.
- Expected: [SQL_ATTR_RETRIEVE_DATA](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Resolved (2026-12-10, task `9-sql-retrieve-data-off`): `SQLFetch`,
  `SQLFetchScroll`, and `SQLExtendedFetch` now position the cursor and write
  the row status, rows-fetched, and `SQL_ATTR_ROW_NUMBER` outputs without
  writing bound-column buffers or posting per-row conversion diagnostics;
  `SQL_RD_ON` is unchanged. `SQLGetData` still reads the positioned row — the
  reference suppresses retrieval by the fetch entrypoints only and defines no
  error for a read on a `SQL_RD_OFF` row (reference-silent, host-defined; the
  earlier "suppress `SQLGetData` read state" note was a guess). Conformance
  coverage is in `statement_fetch.rs`, `statement_static_cursor.rs`,
  `statement_extended_fetch.rs`, and `statement_attributes.rs`; the spec is
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.

### 2026-12-07 — Static cursors do not detect their own changes — open
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: a static cursor reports `SQL_ROW_SUCCESS`/`SUCCESS_WITH_INFO`/
  `ERROR`/`NOROW` only; `SQL_ROW_UPDATED`, `SQL_ROW_DELETED`, and
  `SQL_ROW_ADDED` are never set because positioned updates are unsupported.
  `SQL_CA2_SENSITIVITY_ADDITIONS`/`DELETIONS`/`UPDATES` are `0`.
- Expected: [ODBC Static
  Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-static-cursors?view=sql-server-ver17).
- Needed: revisit with positioned updates.

### 2026-12-07 — The sidecar static snapshot is not released on cursor close — resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`)
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` stay host-local (D19)
  and send nothing, so a static snapshot survives until the next execute or
  prepare, or until `free_stmt`/`free_connect`/`free_env`. At most one snapshot
  exists per statement, so the retention is bounded.
- Expected: [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17).
- Needed: a close-cursor wire message if a real backend holds a server-side
  resource that must be released eagerly; this is the same follow-up as the
  existing sidecar cursor-state item.
- Resolved (2026-12-11, task `2-sql-close-cursor-release-sidecar`): the
  `free_cursor` close message releases the static snapshot (and the pending
  page, catalog cursor, and active-cursor slot) on both close paths.

### 2026-12-07 — The literal `SQLSetStmtOption`/`SQLSetScrollOptions` 2.x entrypoints are not exported — open
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the Driver Manager maps a 2.x `SQLSetStmtOption` call to
  `SQLSetStmtAttr` with the option value passed through, so `SQLSetStmtAttr`
  accepts the ODBC 2.x `SQL_ROWSET_SIZE` attribute as an alias for
  `SQL_ATTR_ROW_ARRAY_SIZE`. The literal `SQLSetStmtOption` and
  `SQLSetScrollOptions` entrypoints are not exported, so a direct-FFI 2.x
  caller must use `SQLSetStmtAttr` (with either name).
- Expected: [SQLSetStmtOption
  Mapping](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sqlsetstmtoption-mapping?view=sql-server-ver17)
  and [SQLExtendedFetch
  Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: only if a direct-FFI 2.x caller needs the literal entrypoints; the
  mapped path is the supported one.

### 2026-12-07 — Sensitive/updatable cursors and `SQL_ATTR_SIMULATE_CURSOR` are out of v1 — open
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the driver supports only read-only, insensitive cursors.
  `SQL_SENSITIVITY_SENSITIVE`, the updatable concurrencies
  (`SQL_CONCUR_LOCK`/`ROWVER`/`VALUES`), and `SQL_ATTR_SIMULATE_CURSOR` are
  substituted with `SQL_CONCUR_READ_ONLY`/`01S02` or rejected with `HYC00` as
  the reference allows. There is no positioned update/delete to simulate.
- Expected: [SQL_ATTR_CURSOR_SENSITIVITY and
  SQL_ATTR_SIMULATE_CURSOR](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: an updatable-cursor design (concurrency, row identity, simulation)
  before any of these can be supported.

### 2026-12-07 — An `01S02` substitute does not revert when the cursor closes — resolved for the cursor attributes (2026-12-12, task `5-concurrency-substitution-order`)
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: the reference makes an `01S02` substitute valid only until the
  cursor closes, then reverts the statement attribute to its previous value.
  The current statement-attribute store keeps the substituted value
  permanently (for example, a substituted cursor type stays forward-only).
- Expected: [SQLSetStmtAttr
  `01S02`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: track the requested and effective values and restore the requested
  value on cursor close; the Phase 9 cursor attributes do this, and the
  existing attributes follow in a later fix.
- Resolution: the host-owned cursor attributes (`SQL_ATTR_CURSOR_TYPE` and
  `SQL_ATTR_CONCURRENCY`) track the requested value and restore it on
  `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`; pinned by the concurrency
  substitution test and the existing cursor-type test. Attributes whose
  substitution the sidecar owns stay with the sidecar and are not restored by
  the host. Updated (2026-12-12, task `5-substitute-revert-on-close`):
  `SQL_ATTR_KEYSET_SIZE` moves from the forwarded set to the host-owned set for
  the same lifetime reason (the host observes its own cursor close), so its
  `01S02` substitute is restored on close; the wire messages and the
  substitution policy are unchanged.


### 2026-12-07 — `SQL_DIAG_CURSOR_ROW_COUNT` and the CRC bits are not implemented — resolved
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: a static snapshot knows its exact row count (`row_count`), but
  `SQL_DIAG_CURSOR_ROW_COUNT` is not exposed and `SQL_CA2_CRC_EXACT` is not
  set. `SQL_CA2_CRC_APPROXIMATE` is also `0`.
- Expected: [SQLGetInfo
  SQL_CA2_CRC_EXACT](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  and [SQLGetDiagField](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17).
- Resolved (2026-12-11, task `9-sql-diag-cursor-row-count`): `SQLGetDiagField`/
  `SQLGetDiagFieldW` answer the `SQL_DIAG_CURSOR_ROW_COUNT` header field from the
  open static cursor's effective count (clamped by `SQL_ATTR_MAX_ROWS`), with
  the captured driver-defined `-1` for a forward-only cursor, before execute,
  and after close; `SQL_STATIC_CURSOR_ATTRIBUTES2` sets `SQL_CA2_CRC_EXACT`
  when the sidecar advertises a static cursor. Conformance coverage is in
  `statement_diag_cursor_row_count.rs`; the spec is
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.

### 2026-12-07 — Per-row diagnostic ordering beyond `01S01` is bounded — open
- Found by: architect, while writing ADR 0010 (`9-scroll-fetch-adr`)
- Observed: `SQLExtendedFetch` must put `01S01` first in each row's diagnostic
  group. The diagnostic sink retains at most 16 records, so a large rowset with
  many per-row warnings or errors cannot carry every detail record. The status
  array still reports every row.
- Expected: [SQLFetchScroll Error
  Handling](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17).
- Needed: raise or redesign the record cap if a real application needs every
  per-row detail; the `01S01` first record and the status array are the v1
  contract.

### 2026-12-08 — SQLSRV32's default cursor sensitivity is 1, the reference says 0 — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: `SQLGetStmtAttr(SQL_ATTR_CURSOR_SENSITIVITY)` on a fresh statement
  returns 1 (`SQL_INSENSITIVE`) from SQLSRV32. The reference's default is
  `SQL_UNSPECIFIED` (0). The host follows the reference; the capture is the
  documented deviation (`get_cursor_attrs_defaults`).
- Expected: [SQL_ATTR_CURSOR_SENSITIVITY](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: nothing; the host behavior is correct and the scenario stays in
  `PENDING_REPLAY`.

### 2026-12-08 — SQLSRV32 leaves the rows-fetched count at its last value on `SQL_NO_DATA` — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: after a successful two-row fetch, a following `SQLFetchScroll`
  that reaches the end returns `SQL_NO_DATA` but SQLSRV32 leaves
  `SQL_ATTR_ROWS_FETCHED_PTR` at 2. The reference says it receives 0. The host
  follows the reference (`fetch_scroll_rows_fetched_zero_no_data`).
- Expected: [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
  (`SQL_NO_DATA` sets the rows-fetched count to 0).
- Needed: nothing; the capture is the documented deviation and the scenario is
  a permanent `PENDING_REPLAY` entry.

### 2026-12-08 — Block `SQLGetData` on a scrollable rowset is `HYC00` — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 supports block `SQLGetData` (`SQL_GD_BLOCK`) and returns
  `SQL_SUCCESS` for a scrollable cursor with a rowset size above 1. Flex keeps
  `SQL_GETDATA_EXTENSIONS` at `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`, so the
  same call is `SQL_ERROR`/`HYC00` (ADR 0010 decision 5). The forward-only
  case is `HY109` in both.
- Expected: [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  and ADR 0010 decision 5.
- Needed: nothing; flex follows ADR 0010 decision 5, and the scenario stays in
  `PENDING_REPLAY` as a permanent capture deviation
  (`fetch_scroll_get_data_scrollable_rowset_two`).

### 2026-12-08 — SQLSRV32 accepts native keyset/dynamic cursors, concurrency, bookmarks, and sensitivity — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 accepts `SQL_CURSOR_KEYSET_DRIVEN`/`SQL_CURSOR_DYNAMIC`,
  `SQL_CONCUR_VALUES`/`SQL_CONCUR_LOCK`, `SQL_UB_VARIABLE`, and both
  sensitivity values natively, and reads `SQL_ATTR_CURSOR_TYPE` back as 1
  (keyset-driven) after `SQL_SCROLLABLE` and 0 (forward-only) after
  `SQL_NONSCROLLABLE`. Flex supports only the read-only insensitive
  static cursor, so it substitutes with `01S02` or returns `HYC00` as ADR 0010
  requires (see the earlier keyset/dynamic, bookmark, and sensitive/updatable
  entries). The `set_cursor_scrollable_consistency` capture matches only the
  call return codes, so that scenario replays green; the keyset/dynamic,
  concurrency, bookmark, and sensitive scenarios remain `PENDING_REPLAY`.
- Expected: [SQL_ATTR_CURSOR_TYPE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: the keyset/dynamic and updatable-cursor designs recorded above.

### 2026-12-12 — Bookmark capture deviations: column 0, short buffers, forward-only, and the open-cursor gate — open
- Found by: tester, while capturing Phase 9 bookmarks (`9-cursor-bookmarks`)
- Observed (SQLSRV32, `function-baselines.json`):
  - `bind_bookmark_off` - `SQLBindCol(0)` with `SQL_UB_OFF` returns
    `SQL_SUCCESS`; the driver accepts the binding and reports the error at
    fetch. Decision 12, and the SQLGetData/SQLExtendedFetch SQLSTATE tables,
    return `07009`.
  - `bind_bookmark_variable_target_mismatch` and
    `bind_bookmark_fixed_target_mismatch` - a wrong column-0 C target returns
    SQLSRV32's `HY003`; decision 12 (and SQLFetchScroll's `07006` row) require
    `07006`.
  - `bind_bookmark_variable_short_length` - a 7-byte VARIABLE bookmark buffer
    binds with `SQL_SUCCESS` and fails at `SQLFetchScroll` with `22001`; the
    reference's SQLBindCol `HY090` covers a negative length only, and
    SQLFetchScroll's `HY090` is the "not equal to the maximum bookmark length"
    rule. Decision 12 applies it at bind, so flex returns `HY090` there.
  - `bind_bookmark_variable_forward_only` - a bound column 0 on a forward-only
    cursor returns `07009`; decision 12 writes `SQL_NULL_DATA` (a forward-only
    row has no bookmark).
  - `fetch_scroll_static_bookmark_forward_only` - SQLSRV32 validates the
    literal bookmark and returns `HY111` before the forward-only orientation
    gate; decision 12 returns `HY106`.
  - `get_data_bookmark_wrong_target` - `SQLGetData(0)` with `SQL_C_CHAR`
    returns `07006`; the reference's `HY003` row applies to a column-0
    non-bookmark target, so flex returns `HY003`.
  - `set_use_bookmarks_open_cursor` - the second set (an undefined value 99)
    returns `HY024` from the Driver Manager (the value check precedes the
    cursor gate); decision 12 returns `24000` before any value check.
  - `fetch_scroll_static_bookmark_offset` - the scenario uses a rowset of 2
    and then `SQLGetData(1)`; SQLSRV32 supports block `SQLGetData` on a
    scrollable rowset and succeeds, while flex keeps `SQL_GD_BLOCK`
    unadvertised and returns `HYC00` (ADR 0010 decision 5), the same gap as
    `fetch_scroll_get_data_scrollable_rowset_two`. The bookmark fetch itself
    matches.
  - `get_info_bookmark_support` - SQL Server's bookmark values are its own
    (`STATIC_CURSOR_ATTRIBUTES1` 528975, `FETCH_DIRECTION` 191,
    `BOOKMARK_PERSISTENCE` 82); flex reports the capability-gated ADR 0010
    section 8 values (static A1 `7` plus `SQL_CA1_BOOKMARK` = 8 with a
    bookmark-capable sidecar; `FETCH_DIRECTION` 0x3F plus
    `SQL_FD_FETCH_BOOKMARK` 0x80 = 0xBF/191, RESUME (0x40) clear; persistence
    0). The scenario matches only the call returns.
- Expected: [SQLBindCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17),
  [SQLGetData](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17),
  [SQLExtendedFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17),
  and ADR 0010 decision 12.
- Needed: nothing for the host's design; flex follows the reference and
  decision 12. The Phase 9 bookmark implementation has landed: the scenarios
  that match their host behavior replay green, and the listed deviations stay
  `PENDING_REPLAY` where the capture differs from the host (the capture is
  never the host expectation). The
  fixed-bookmark success path and the successful fixed-bookmark
  `SQLExtendedFetch` path have no capture: SQLSRV32 rejects every
  fixed-bookmark bind with `HY003` (both `SQL_C_ULONG` and `SQL_C_BINARY` in
  fixed mode); the fixed bind/fetch and `SQLExtendedFetch` success paths are
  covered host-only in `test-harness/tests/statement_bookmarks.rs`. The
  bookmark descriptor record (column 0 in the IRD, `SQLDescribeCol(0)`,
  `SQLColAttribute(0)`, and the ARD record 0) is implemented by task
  `9-bookmark-descriptor-record` (2026-12-15): the section 10 deferral is
  closed, and the frozen record shape plus the host-only tests are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.

### 2026-12-08 — SQLSRV32 keeps `SQL_ROWSET_SIZE` separate from `SQL_ATTR_ROW_ARRAY_SIZE` — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: setting the ODBC 2.x `SQL_ROWSET_SIZE` does not change
  `SQL_ATTR_ROW_ARRAY_SIZE` in SQLSRV32. ADR 0010 decision 7 aliases the two
  onto the same ARD header, so a direct-FFI 2.x caller sees the alias
  (`rows_size_alias`). The capture matches only the call return codes, so the
  scenario replays green; the value deviation is recorded here.
- Expected: [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
  and [SQLExtendedFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: nothing for the ADR model; the capture is the documented deviation.

### 2026-12-08 — `SQLGetInfo` cursor values are SQL Server's capabilities, not the ADR's — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 reports its own `SQL_SCROLL_OPTIONS` (23),
  `SQL_SCROLL_CONCURRENCY` (15), `SQL_FETCH_DIRECTION` (191),
  `SQL_STATIC_SENSITIVITY` (10517887), nonzero keyset/dynamic attribute
  masks, and `SQL_CB_CLOSE` (1) for commit/rollback. ADR 0010 section 8 makes
  flex report the connected sidecar's capability-gated values. The four
  `get_info_*` scenarios match only the call return codes, so they replay
  green; the value deviation is recorded here.
- Expected: [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  and ADR 0010 section 8.
- Needed: nothing; the Phase 9 `SQLGetInfo` implementation reports ADR 0010
  section 8 values and the capture stays the documented deviation.

### 2026-12-08 — `SQLExtendedFetch` does not alias `SQL_ATTR_ROW_ARRAY_SIZE` — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 keeps `SQL_ROWSET_SIZE` separate from
  `SQL_ATTR_ROW_ARRAY_SIZE`, so `extended_fetch_ard_array_size` fetches one row
  (`rowCount` 1) when the application set only the 3.x array size. ADR 0010
  decision 7 aliases the two onto one ARD header, so flex fetches two rows.
  The scenario is a permanent `PENDING_REPLAY` capture deviation.
- Expected: [SQLExtendedFetch rowset
  size](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17)
  and ADR 0010 decision 7.
- Needed: nothing for the ADR model; the capture is the documented deviation.

### 2026-12-08 — SQLSRV32 applies the bind offset on `SQLExtendedFetch` — open
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32 applies `SQL_ATTR_ROW_BIND_OFFSET_PTR` to
  `SQLExtendedFetch` data and indicator pointers, so
  `extended_fetch_bind_offset_ignored` captures the bound id at pointer + 4.
  The reference says `SQLExtendedFetch` does not support binding offsets; flex
  writes `customer_id` 1 at the binding pointer. The scenario is a permanent
  `PENDING_REPLAY` capture deviation.
- Expected: [SQLExtendedFetch
  Comments](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17).
- Needed: nothing; flex follows the reference.

### 2026-12-08 — `SQLExtendedFetch` per-row warning status is host-only coverage — resolved
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: SQLSRV32's row statuses for a per-row truncation warning are
  `[SQL_ROW_ERROR, SQL_ROW_SUCCESS]`, which is driver-defined. The reference
  requires `SQL_ROW_SUCCESS` (not `SQL_ROW_SUCCESS_WITH_INFO`) and `01S01` as
  the first record of the row's diagnostic group.
  `extended_fetch_row_warning_status_success` asserts only the return and
  SQLSTATE because no SQL Server capture can assert the reference rule.
- Expected: [SQLFetchScroll Error
  Handling](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17).
- Needed: none. Host-only conformance coverage landed with `SQLExtendedFetch`
  in `test-harness/tests/statement_extended_fetch.rs`: a per-row truncation
  warning is `SQL_ROW_SUCCESS` with the `01S01`/`01004` group, and an all-error
  rowset is `SQL_SUCCESS_WITH_INFO` with `SQL_ROW_ERROR` statuses and one
  `01S01`/`22002` group per row. No capture was invented.

### 2026-12-08 — `supports_static_cursor = false` has no capture — resolved
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: ADR 0010 decisions 1-2 make `SQL_ATTR_CURSOR_TYPE = static`
  substitute forward-only with `01S02` when the connected sidecar does not
  advertise `supports_static_cursor`, and make `SQL_ATTR_CURSOR_SCROLLABLE =
  SQL_SCROLLABLE`/`SQL_SENSITIVITY_INSENSITIVE` return `HYC00`. SQL Server
  always supports static cursors, so no capture can produce that environment.
- Expected: ADR 0010 decisions 1-2 and [SQLSetStmtAttr
  `01S02`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: none. Host-only conformance coverage landed with `SQLFetchScroll`
  in `test-harness/tests/statement_static_cursor.rs`: the capability-absent
  `01S02`/`HYC00` gating, the capability-gated `SQLGetInfo` values, and the
  effective forward-only `HY106` on a non-NEXT orientation. No capture was
  invented.

### 2026-12-08 — `.claude/rules/odbc-behavior.md` stays stale after `SQLExtendedFetch` — resolved (2026-12-09 closeout)
- Found by: coder, while implementing `9-sql-extended-fetch` (Phase 9)
- Observed: the rules file still reports 39 supported ids / 55 exported symbols.
  After this change `SQLExtendedFetch` is exported, `SQL_API_SQLEXTENDEDFETCH`
  (59) is supported (41 ids, 57 supported exported symbols, 88 exports), and
  the 2.x entrypoint alias/rowset rules are in `docs/odbc-support.md`.
- Expected: the `.claude/rules/odbc-behavior.md` `SQLGetFunctions` bullet and a
  `SQLExtendedFetch` bullet.
- Needed: a rules-file update. `.claude/` is guarded from agent writes
  (`CLAUDE.md`), so this is recorded here for a human edit.

### 2026-12-08 — `.claude/rules/odbc-behavior.md` is stale after `SQLFetchScroll` — resolved (2026-12-09 closeout)
- Found by: reviewer, while reviewing `9-sql-fetch-scroll` (Phase 9)
- Observed: the rule file still says the statement attributes substitute a
  scrollable/sensitive cursor and reject the remaining cursor settings with
  `HYC00`, and still reports 39 supported ids / 55 exported symbols / sixteen
  wide entrypoints. After this change `SQLFetchScroll` is exported,
  `SQL_API_SQLFETCHSCROLL` (1021) is supported (40 ids, 56 supported exported
  symbols), the cursor attributes and their gating follow ADR 0010 decisions
  1-2, and `SQLGetInfo` reports the ADR 0010 section 8 cursor values.
- Expected: `.claude/rules/odbc-behavior.md`'s `SQLSetStmtAttr`/`SQLGetStmtAttr`
  and `SQLGetInfo`/`SQLGetFunctions` bullets.
- Needed: a rules-file update. `.claude/` is guarded from agent writes
  (`CLAUDE.md`), so this is recorded here for a human edit.

### 2026-12-08 — `SQL_ATTR_CONCURRENCY` substitution order differs from the reference — resolved (2026-12-12, task `5-concurrency-substitution-order`)
- Found by: tester, while capturing Phase 9 (`9-scroll-fetch-spec`)
- Observed: the reference orders the substitution `SQL_CONCUR_VALUES` ->
  `SQL_CONCUR_ROWVER` and `SQL_CONCUR_LOCK` -> `SQL_CONCUR_ROWVER`/`VALUES`
  when the requested concurrency is unsupported. ADR 0010 substitutes
  `SQL_CONCUR_READ_ONLY` because flex supports neither row versions nor value
  comparison, and the capture (`set_concurrency_values`,
  `set_concurrency_lock`) records SQLSRV32's native values instead. This is
  flagged for the architect/user; the ADR and the spec expectation are
  unchanged pending that decision.
- Expected: [SQL_ATTR_CONCURRENCY](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17).
- Needed: an architect/user decision on whether to follow the reference's
  substitution order or keep ADR 0010's read-only substitute.
- Resolution: keep the read-only substitute as the driver-defined fallback,
  not a deviation. The reference's ordered alternatives
  (`SQL_CONCUR_ROWVER`/`SQL_CONCUR_VALUES`) are themselves unsupported by this
  driver, and the reference names no value for that case beyond "substitutes a
  different concurrency", so the driver falls back to the only concurrency it
  supports: `VALUES`, `ROWVER`, and `LOCK` each return
  `SQL_SUCCESS_WITH_INFO`/`01S02` and read back read-only. ADR 0010 decision 2
  records the ordered alternatives, the read-only fallback, and the
  temporary-substitute revert; the phase-5 spec pins the behavior in the SDK
  and ABI tiers. The SQLSRV32 native-value capture remains a permanent capture
  deviation in `PENDING_REPLAY`; no baseline or capture change.

## SQLGetEnvAttr (Phase 5)

### 2026-12-08 — `SQLSetEnvAttr` rejects `SQL_ATTR_OUTPUT_NTS = SQL_TRUE` — resolved (2026-12-10)
- Found by: architect, while implementing `SQLGetEnvAttr`
  (`5-sql-get-env-attr`)
- Observed: `SQLGetEnvAttr` reports the documented fixed
  `SQL_ATTR_OUTPUT_NTS` (`SQL_TRUE`), but the landed `SQLSetEnvAttr` accepts
  only `SQL_ATTR_ODBC_VERSION`; setting `SQL_ATTR_OUTPUT_NTS` to `SQL_TRUE`
  returns `HY092`. The reference's attribute table says that set returns
  `SQL_SUCCESS` and that `SQL_FALSE` is `HYC00`.
- Expected: [SQLSetEnvAttr
  `SQL_ATTR_OUTPUT_NTS`](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17).
- Resolved: `5-sql-set-env-attr-output-nts` adds the host-local setter arm.
  `SQL_TRUE` is `SQL_SUCCESS` with no sidecar frame or stored state, allowed
  before or after a connection; `SQL_FALSE` is `SQL_ERROR`/`HYC00`; any other
  integer is `SQL_ERROR`/`HY024`. Unit, SDK conformance, and ABI coverage pin
  it. Spec: `docs/test-specs/phase-5/sql-get-env-attr.md`.
- Residual: none. The `.claude/rules/odbc-behavior.md` `SQLSetEnvAttr` bullet
  was updated to the landed behavior (the `SQL_ATTR_OUTPUT_NTS` setter arm and
  the getter's fixed value) from the main session on 2026-12-10.

### 2026-12-10 — `SQLSetEnvAttr(SQL_ATTR_CP_MATCH)` is `HY092` while the getter's is `HYC00` — resolved (2026-12-10)
- Found by: reviewer, while reviewing `5-sql-set-env-attr-output-nts`
- Observed: `SQL_ATTR_CP_MATCH` (202) is a valid ODBC 3.0 environment attribute
  implemented by the Driver Manager. `SQLGetEnvAttr` reports `HYC00` for it,
  while `SQLSetEnvAttr` falls through to `HY092`. The behavior predates the
  `SQL_ATTR_OUTPUT_NTS` change and the new setter arm does not touch it.
- Expected: [SQLSetEnvAttr
  SQLSTATE](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17).
  The setter's `HYC00` row is marked (DM) and scoped to
  `SQL_ATTR_OUTPUT_NTS` `SQL_FALSE`, so `HY092` for `SQL_ATTR_CP_MATCH` is
  defensible, but the getter/setter asymmetry needs one decision.
- Resolved: `5-sql-set-env-attr-cp-match` settles one rule for both
  entrypoints: `SQL_ATTR_CP_MATCH` is a valid ODBC 3.0 environment attribute
  the driver does not implement (the Driver Manager performs the match), so
  `SQLSetEnvAttr` now returns `SQL_ERROR`/`HYC00` like the getter, matching the
  attribute id before the value and storing no state. The `HY092` fall-through
  stays for an undeclared id, a connection attribute, and the ODBC 3.8
  `SQL_ATTR_CONNECTION_POOLING` (above the 3.5 version, so "not valid for the
  version"). Unit, SDK conformance, and ABI coverage pin it. Spec:
  `docs/test-specs/phase-5/sql-get-env-attr.md`.
- Residual: `.claude/rules/odbc-behavior.md`'s `SQLSetEnvAttr` bullet still
  says the setter returns `HY092` for `SQL_ATTR_CP_MATCH`; the harness's
  sensitive-file guard denies writes under `.claude/`, so the one-line rule
  update rides with the other rules-staleness items. No code change.

## SQLSpecialColumns (Phase 5)

### 2026-12-08 — Review fallout: stale export counts/lists and the untested mock failure mode — resolved
- Found by: reviewer, while reviewing `SQLSpecialColumns`
  (`5-sql-special-columns`)
- Observed: the entrypoint is complete and the gate is green, but (1)
  `README.md` was updated to 85 exports while `docs/odbc-support.md:4`,
  `DEVELOPMENT.md:267`, `docs/conformance-matrix.md:1`, `docs/handoff.md:29`,
  and `docs/roadmap.md:11` still say 84; (2) the function/surface lists in
  `docs/conformance-matrix.md:88`, `docs/handoff.md:33`, `docs/roadmap.md:774`,
  and `DEVELOPMENT.md:125` omit `SQLSpecialColumns`; (3) the mock's
  `special-columns-fail` mode has no conformance test exercising the
  operation-reply mapping (the host path is the same code as the tested
  catalog functions).
- Resolved by `5-sql-special-columns-w` (`feat/sql-special-columns-w`): the
  wide slice performs the docs/count sweep (86 exports, 30 wide, both
  `SQLSpecialColumns` and `SQLSpecialColumnsW` in every list) and
  `sdk/abi-tests/tests/exports.rs::special_columns_w_through_the_dll` exercises
  the `special-columns-fail` mapping through the DLL. The ANSI host code path
  is unchanged.


## Power BI replay gaps (Phase 0)

### 2026-12-14 — Java sample decimal scale and SQL_ALL_CATALOGS; host-normalizer hypothesis ruled out — resolved (2026-12-15, task `java-decimal-aggregate-scale`)
- Found by: tester, while pinning the remaining gaps after `java-h2-arbitrary-sql`
  (#614) and `java-catalog-identity` (#618), task `java-power-bi-gaps`.
- Observed: DirectQuery replay against the Java sidecar reported four
  `SQLGetData(SQL_C_DOUBLE)` DIFFs on C2 (`HY000` decimal scale `-1`) and one
  catalog DIFF (`SQLTablesW("%", "", "", "")` returned `SQL_NO_DATA`); see
  `docs/test-specs/phase-0/java-power-bi-gaps.md`.
- Diagnosis: the C2 type difference was initially suspected to be a host
  normalizer gap, where `SQLExecDirectW` with
  `sum({ fn convert("quantity", SQL_FLOAT) })` would forward the nested escape
  unchanged. That is not the behavior on this branch:
  `sdk/src/odbc/sql_normalize/mappings.rs` maps `fn convert(expr, sql_float)`
  to `CAST(expr AS DOUBLE PRECISION)` recursively, and H2's `SUM` over that
  expression returns a `DECIMAL` column with `decimal_digits` 0 and a value
  scale of `-1`. The sample's decimal normalization is the fix.
- Decision: no host change and no lane-1 host-normalizer task. The sample
  normalizes every decimal cell to its column's `decimal_digits`, its
  `TableCatalog` returns the SQL_ALL_CATALOGS row, and the DirectQuery fixture
  unasserts the parameter-dependent `349-fetch` tail. No item is deferred.
- Resolved: `java-decimal-aggregate-scale` (`feat/java-decimal-aggregate-scale`).
  Rescaling each cell to the column's metadata digits alone did not cover a
  fractional aggregate: H2 reports `SUM` over a `DECIMAL(10,2)` column with
  scale 0, and `850.25` then fails the exact rescale. The arbitrary-SQL path
  now derives the DECIMAL digits from the values' actual scale before any cell
  is emitted (only a value with scale above 38 stays a sample error). See
  `docs/test-specs/phase-0/java-power-bi-gaps.md`.

## Type, binding, and capability conformance (Phase 10)

### 2026-12-17 — `SQLGetTypeInfo` is host-only; a backend's own types cannot be reported — open
- Found by: coder, task `10-type-binding-conformance` (F6).
- Observed: `SQLGetTypeInfo`/`SQLGetTypeInfoW` build the host's 18-row ANSI
  table in `sdk/src/odbc/type_info.rs` and send nothing to the sidecar. A
  backend whose SQL types, sizes, prefixes, or searchability differ from the
  host table cannot report them, so an application sees the driver's fallback
  catalog rather than the data source's.
- Needed: an additive type-info request (per-type or all-types, with `max_rows`
  and later pages through `fetch`) plus a capability bit, and an ADR for the
  reply shape. This slice deliberately changes no protocol and adds no request.

### 2026-12-17 — Parameter arrays are single-row; an APD array size above 1 is `HYC00` — open
- Found by: coder, task `10-type-binding-conformance` (B4/F2).
- Observed: `SQLBindCol` record overrides synthesize a fetch binding per record,
  but `SQLExecDirect`/`SQLExecute` reject an APD `SQL_DESC_ARRAY_SIZE` above 1
  with `SQL_ERROR`/`HYC00` before any request. The wire carries one
  `repeated Parameter { number, sql_type, value }` per bound number, so only a
  single parameter set can be sent; `SQL_ATTR_PARAMSET_SIZE` has no array
  execution path, status array, or processed-count output.
- Needed: an ADR and wire support for a value list per parameter number
  (`SQL_ATTR_PARAMS_PROCESSED_PTR`, the parameter status array, per-row
  diagnostics, and the `07002`/`HY000` rules for a partial array). Full array
  binding is outside this slice; the gate is deliberate, not a regression.
- Also: `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` above one with no bound
  parameter still returns `HYC00` from the forwarded sidecar policy (ADR 0012
  decision 3), so the reference's "ignored when no parameter is bound" rule is
  honored only for a descriptor-set `SQL_DESC_ARRAY_SIZE`.

### 2026-12-17 — `SQLBindCol` cannot keep an indicator-only binding — open
- Found by: reviewer, task `10-type-binding-conformance` (B4).
- Observed: the SQLBindCol reference says an application "can unbind the data
  buffer for a column but still have a length/indicator buffer bound for the
  column, if the *TargetValuePtr* argument in the call to **SQLBindCol** is a
  null pointer but the *StrLen_or_IndPtr* argument is a valid value." This host
  clears the whole record binding, including `SQL_DESC_INDICATOR_PTR` and
  `SQL_DESC_OCTET_LENGTH_PTR`, on a null-target `SQLBindCol`, so the next fetch
  writes neither the data buffer nor the indicator. The phase-2 test
  `test-harness/tests/statement_bind_col.rs` pins the indicator untouched after
  such an unbind.
- Needed: an indicator-only binding path (retain the length/indicator pointer,
  write the length or `SQL_NULL_DATA` with no data buffer) and a phase-2 test
  update. Outside this slice, which only releases the binding.

### 2026-12-17 — `SQL_TXN_CAPABLE` stays at the reference default and is not forwarded — open
- Found by: coder, task `10-type-binding-conformance` (F6).
- Observed: InfoType 26 has no override name and falls to the reference default
  (`Integer(0)` = `SQL_TC_NONE`). The samples' backends (H2, SQL Server) do
  support transactions, and `SQL_ATTR_AUTOCOMMIT`/`SQL_ATTR_TXN_ISOLATION` are
  forwarded, so the capability report understates the data source.
- Needed: a forwarding decision — a `get_info` extension or a capability bit in
  `HelloResponse` — with an ADR. This slice deliberately leaves the value
  unchanged (spec Part 3).

### 2026-12-17 — B1 residual: the statement-text cap and its SQLSTATE — open (partially resolved)
- Found by: audit finding B1, `docs/compliance/agreed-findings.md` (C4-14).
- Resolved in this slice: `SQL_MAX_STATEMENT_LEN` reports 524,288 (the honest
  encoding-independent maximum) instead of 0, for both the ANSI and wide
  entrypoints, so an application is no longer told there is no limit.
- Remaining: the cap itself is unchanged (`MAX_STRING_BYTES` 1 MiB,
  `MAX_STRING_UNITS` 524,288), and an over-cap `SQLExecDirect(W)`/
  `SQLPrepare(W)` text is still rejected before the round trip as `HY090`
  "Invalid string or buffer length" (`DriverError::StringTooLong`), while the
  reference's `HY090` row is about an invalid length value, not a
  valid-but-too-long statement.
- Needed: raise the statement-text cap toward the 64 MiB gRPC message bound
  minus headroom (or drop the cap when `TextLength` is explicit), and report
  `HY000`/`42000` for valid-but-too-long text. The cap also governs other input
  strings, but only statement text has the `SQL_MAX_STATEMENT_LEN` mismatch.

## Call lifetime (Phase 10)

### 2026-12-16 — Part 5 page retention has no SDK-conformance observation point — open
- Found by: tester, while writing `docs/test-specs/phase-10/call-lifetime.md`
  (task `10-call-lifetime`, Part 5).
- Observed: the Part 5 decision is that a failed `free_cursor` retains the
  buffered page only when the transport applied the error's fate
  (`transport_applied_fate`), never merely because the error is not a server
  failure. Every error that drops the page (`Closed`, `Protocol`,
  `Unauthenticated`) is fatal and shuts the sidecar down, and every error that
  keeps the session (`Timeout`, `Aborted`, `Server`, `Reestablish`) retains the
  page by design. No non-fatal drop case exists, so the SDK conformance tier
  cannot observe a retained-versus-dropped page.
- Expected: the ODBC reference is silent on a driver's internal buffer
  lifetime; the host's fate predicate governs it.
- Needed: keep the page-retention truth table as the unit test in
  `sdk/src/odbc/ffi/statement.rs`
  (`a_release_failure_keeps_the_page_only_when_the_transport_applied_fate`).
  The Part 5 conformance tests observe the *teardown* release instead
  (`free_stmt`/`free_connect` failure: the local handle is freed, `08S01` is
  recorded on the environment, and a second connection is unaffected). If a
  non-fatal page-dropping error is ever added to the transport, add the SDK
  conformance case then; the architect decides whether to file this as an
  issue.

### 2026-12-16 — `.claude/rules` call-lifetime statements are stale — open (operator)
- Found by: architect, after the `10-call-lifetime` implementation.
- Observed: the lane cannot write under `.claude/`, so two path-scoped rules
  still describe the pre-change behavior.
- `odbc-behavior.md`: (a) the `SQLFreeHandle(SQL_HANDLE_STMT)` bullet says the
  `free_stmt` reply and any IPC error are ignored; a failed notice now records
  `08S01` on the environment, and a statement in `SQL_NEED_DATA` is `HY010`
  with the handle valid. (b) The `SQLCancel`/`SQLCancelHandle` bullet lacks the
  queued-request `HY008` (no frame sent), the need-data sequence end, the
  diagnostics preservation, and the finished-first `SQL_SUCCESS`. (c) The
  `SQLDisconnect` bullet lacks the `01002`/`SQL_SUCCESS_WITH_INFO` result for a
  failed notice. (d) The need-data `HY010` gate matrix for the nine entrypoints
  is not stated.
- `wire-protocol.md`: the dispatch bullet should say the host attaches the
  remaining ODBC deadline as `grpc-timeout`, and the server keeps its data slot
  busy until the handler returns (a concurrent data call is `HY010`).
- Needed: an operator applies the rule edits outside the lane (a follow-up docs
  PR; the lane guard refuses `.claude/` writes).

### 2026-12-16 — Need-data `HY010` gate covers the nine listed entrypoints only — open
- Found by: reviewer, after the `10-call-lifetime` implementation.
- Observed: the task's Part 6 lists nine entrypoints to gate while
  `SQL_NEED_DATA` is open. The reference's `HY010` rows also cover
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLNumParams`,
  `SQLDescribeParam`, `SQLMoreResults`, `SQLFreeStmt`, and `SQLDisconnect`
  (and the other statement/connection calls), which still succeed in this
  slice.
- Expected: the reference requires `HY010` from every other statement or
  connection call during a data-at-execution sequence.
- Needed: a follow-up extends the gate matrix to the remaining entrypoints
  (fixture + coder), or the owner accepts the narrower matrix. This PR
  deliberately changes no behavior outside the nine listed.

### 2026-12-16 — A deferred teardown notice's failed write is not visible to the application — open
- Found by: reviewer, after the `10-call-lifetime` implementation.
- Observed: `Sidecar::notify` returns `Deferred` when the data slot is busy and
  writes the frame when the slot frees. The caller has already returned, so a
  failed write of the deferred frame cannot be reported on its handle; the
  sidecar may retain the cursor or connection until the session ends. The
  failure is logged to stderr.
- Expected: Part 5's "make a failed release observable" holds for a notice sent
  while the slot is free (`send_notice` returns `Failed` and the environment
  records `08S01`); the deferred path is best-effort by design.
- Needed: if a stronger guarantee is wanted, add a one-shot flush at slot
  release that records the failure on the environment, or a session-level
  teardown report.

### 2026-12-17 — Secrets/auth hardening accepted limitations — accepted
- Found by: security intake G6-1..G6-7, G6-20, G6-22; task `10-secrets-auth`.
- Accepted: the session-lifetime bearer `AsciiMetadataValue` has no `Zeroize`
  in tonic; it is marked `set_sensitive(true)` and the `String` it came from
  is wiped (#595). `PWD`, `ApiKey`, and `AccessToken` still cross the wire
  when no structured auth is sent (the sidecar does not advertise
  `supports_auth_material`, the config bit is absent, or the string does not
  parse); the family then fails `IM001` before `connect` or the legacy path
  needs the keys (ADR 0009 decision 9). The keys are dropped whenever
  structured auth is present; the always-drop keys (`OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`) are
  removed in every case. The server principal stays the fixed listener string
  (ADR 0007 §4a). The custom-scheme helper, the deterministic OAuth named
  pipe, and the sidecar-filled endpoint rule were removed with
  `8-remove-oauth-custom-scheme` and `3fdd0ef6`.

### 2026-12-17 — Launch executable signature pin — deferred
- Found by: security intake G6-20; task `10-secrets-auth`.
- Observed: the spawn path now checks the launch path's owner and DACL, but it
  does not verify an Authenticode signature or a `SidecarLaunchSha256` value.
- Needed: a separate change adds a signature or hash pin; the per-child SPKI
  pin and token are the current authentication (ADR 0021 §5, decision 9).

### 2026-12-17 — End-to-end 30x no-resend over a real HTTPS listener — deferred
- Found by: security intake G6-4; task `10-secrets-auth`.
- Observed: the default gate proves the 3xx status mapping and the
  `WINHTTP_DISABLE_REDIRECTS` option at the seam; it does not drive a real
  HTTPS listener.
- Needed: the GH-runner-only real-TLS tier already recorded (2026-12-07,
  2026-12-08) adds the listener that answers 307 and asserts one request and
  one body. Do not add a skip-verify or plaintext seam.

### 2026-12-17 — `.claude/rules/wire-protocol.md` still says the raw connection string crosses the wire — open
- Found by: architect, task `10-secrets-auth`.
- Observed: the rule file describes the `auth_config`/`connect` connection
  string as raw; the host now sends the redacted form (ADR 0009 decision 9).
- Needed: the operator updates the rule text; the lane cannot write `.claude/`.
