# Agreed architecture findings

Current state (2026-12-10): the architecture audit was re-run against
`origin/main` @ `d6904bb`. It accepted five findings — **F7 (medium)** and
**F8, F9, F10, F11 (low)** — with **0 rejected, 0 disputed, 0 withdrawn**. The
prior audit's five accepted findings (F1, F2, F3, F5, F6) remain fixed and
merged; F4 remains withdrawn. Each prior fix was re-verified in code at
`d6904bb` with no regression.

- Audit date: 2026-12-10. Base commit: `d6904bb` (origin/main), branch
  `feat/architecture-audit-refresh`. Prior audit base: `5b13492` (2026-12-09).
- Inputs: `docs/architecture/code-map.md` (cartographer refresh) and
  `docs/architecture/design-review.md` (evaluator, findings F7–F11). Both are
  git-ignored snapshots; this file is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified every finding in
  code (file:line). It accepted all five, corrected several citations, and
  found no dispute. Because nothing remained disputed, the optional second
  counter-round was not used and no finding required a human decision.
- Role note: the 2026-12-10 scheduler brief allowed only `odbc-tester`,
  `odbc-coder`, and `odbc-reviewer` agents. The cartographer and evaluator
  stages therefore ran as read-only `odbc-tester` instances against the same
  briefs, and the architect wrote this deliverable; no implementation code
  changed. The previous 2026-12-09 round used the dedicated
  `code-cartographer` and `architecture-evaluator` agents.
- The task record's note about a stale `.claude/agents/architecture-evaluator.md`
  OS-code rule is obsolete: the definition now carries the ADR 0005 decision 13
  setup-surface exception at `.claude/agents/architecture-evaluator.md:27-28`.
  No `.claude/` edit is needed.
- No source code, test, spec, baseline, or configuration changed in this task.
  Each accepted finding maps to one reviewable follow-up PR through the normal
  roles; the follow-up set is also recorded in `docs/deferred.md`.
- Pre-existing documentation drift remains tracked separately in
  `docs/architecture/doc-code-audit.md` (D1–D21) and is not re-filed here. One
  new instance found this round — `.claude/rules/wire-protocol.md` does not yet
  describe `refresh_auth` — is in `docs/deferred.md`, because queue briefs
  cannot write under `.claude/`.

These are findings, not a rewrite plan. Each is scoped to one reviewable PR.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F7 | medium | concurrency / cancellation | Host-side OAuth2 token HTTP runs on the application thread, ignores a DBC cancel, and uses per-phase rather than whole-request timeouts | `sdk/src/odbc/auth.rs`, `sdk/src/oauth/{http,config}.rs`, `sdk/src/sidecar.rs`, `sdk/src/odbc/ffi/cancel.rs` |
| F8 | low | ownership / memory | Process-global OAuth token and discovery caches grow without eviction, unlike the bounded persistent tier | `sdk/src/oauth/cache.rs`, `discovery.rs` |
| F9 | low | lint hygiene / dead code | A module-wide `allow(dead_code)` on `oauth` already hides an uncalled method | `sdk/src/oauth/` |
| F10 | low | test tooling / duplication | `test-dm.ps1` has two drifted provision/cleanup paths, and `SetupSmoke` leaks `HKCU:\SOFTWARE\ODBC\ODBC.INI` | `scripts/test-dm.ps1` |
| F11 | low | CI duplication | CI stage and cross-implementation blocks are copied across jobs | `.github/workflows/ci.yml` |

### F7 — medium — host-side OAuth2 token HTTP is not cancel-aware and is not one deadline

- Evidence: `sdk/src/sidecar.rs:248-257` — on a `28000` refresh trigger the host
  calls `auth::refresh_oauth2(context)` synchronously on the operation thread,
  before any refresh frame exists on the wire.
  `sdk/src/odbc/auth.rs:893-900` — `RefreshContext` carries config, endpoint,
  cache key, issuer, and tokens, but no cancellation handle.
  `sdk/src/odbc/auth.rs:983-991` — the refresh closure calls
  `token::exchange(..., context.config.http_timeout)`; the only bound is
  `OAuth2HttpTimeoutMs` (`sdk/src/oauth/config.rs:15`, default 30 000 ms).
  `sdk/src/platform/winhttp.rs:91-93` — `WinHttpSetTimeouts` applies that value
  to resolve, connect, send, and receive as four independent phase timeouts, so
  one request can consume roughly their sum. `sdk/src/odbc/ffi/cancel.rs:66-86`
  — a DBC cancel signals only the host-side connect window; otherwise an
  unmatched cancel is advisory `SQL_SUCCESS` (`:150`). The refresh frame and
  retry are registered with `internal_in_flight` only after the HTTP exchange
  returns (`sdk/src/sidecar.rs:270-275`, `:292-297`), so a cancel cannot target
  the pre-frame window. Call sites that can reach the path include
  `sdk/src/odbc/ffi/statement.rs:187,405,708,1472,1940`, the catalog block at
  `:2987`–`:5085`, and `sdk/src/odbc/info.rs:257`. Connect-time acquisition
  uses the same blocking exchange; the doc comment at `sdk/src/oauth/mod.rs:51-53`
  says a consent or token wait wakes on the signal and abandons the acquisition,
  but only the device-code poll actually waits on the condition variable.
- Problem: ADR 0009 decision 6 (`docs/adr/0009-data-source-auth.md:839-849`)
  and `docs/test-specs/phase-8/auth-refresh-wire.md:198-213` require a
  connection-level `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` to win anywhere in the
  rejection, acquisition, refresh, and retry span and to suppress the retry.
  The refresh spec also states that cancellation is advisory when no request is
  in flight (`:209-210`), so the mid-session acquisition window is a
  documented-intent gap rather than an unambiguous contradiction. The
  unambiguous rule is ADR 0009 decision 11
  (`docs/adr/0009-data-source-auth.md:1052-1054`), which says the cancel wakes
  the acquisition and abandons it; the connect-time token POST fails that,
  because a WinHTTP call does not observe the signal until it returns. A broken
  token endpoint can also hold the application thread for up to the sum of the
  four WinHTTP phase timeouts instead of one configured deadline.
- Smallest fix: give the acquisition an abortable, single-deadline exchange.
  Pass the connection's cancellation window into `refresh_oauth2` (reuse
  `ConnectCancel` or add a sibling host-side-work window that `cancel.rs`
  signals), check it before the POST and before the refresh/retry, and make the
  WinHTTP adapter abortable per request (a watchdog or cancel thread that
  closes the request handle, since `WinHttpSetTimeouts` has no whole-request
  timeout). On cancel, synthesize `HY008` on the original operation and send
  neither the refresh frame nor the retry. Add a stalled-token-endpoint test
  that cancels and asserts `HY008` within a bound.
- Scope: one PR in `sdk/src/odbc/auth.rs`, `sdk/src/oauth/{http,config}.rs`,
  the refresh path in `sdk/src/sidecar.rs`, `sdk/src/odbc/ffi/cancel.rs`, and
  tests. No wire-protocol change.
- Classification: documented-intent gap (ADR 0009 decisions 6 and 11; phase-8
  refresh spec), with a judgment call on how to abort a blocking WinHTTP call.

### F8 — low — process-global OAuth caches grow without eviction

- Evidence: `sdk/src/oauth/cache.rs:158-162` — `TokenCache` holds `entries` and
  `flights` as unbounded `HashMap`s; `:420-429` — `flight()` inserts one
  `Arc<Mutex<()>>` per distinct `CacheKey` and never removes it. There is no
  expiry sweep: a key is evicted on its next use when it is expired with no
  usable refresh token, has unknown expiry (`:237-264`), or its refresh returns
  `invalid_grant` (`:413-418`).
  `:101-112` — a `CacheEntry`'s secret fields zeroize on drop, but the map slot
  and flight lock outlive the token. `sdk/src/oauth/discovery.rs:89-91` —
  `DiscoveryCache.entries` is unbounded per issuer; its `flights` map is
  cleaned by `LeaderGuard::drop` (`:78-82`). Contrast the persistent store's
  `MAX_ENTRIES = 64` (`sdk/src/oauth/protected_store.rs:30`), so only the
  in-memory tier is unbounded.
- Problem: the cache is process-global and intended to live for the process
  (ADR 0009 §6). A long-lived host that connects with many distinct
  issuer/scope/client partitions accumulates one entry and one flight lock per
  partition for the process lifetime, even after tokens expire or connections
  close. Nothing in the design requires unbounded retention, and the persistent
  tier already chose a bound.
- Smallest fix: prune expired entries and idle flight locks on insert (or cap
  each map at the persistent store's 64 entries, evicting the oldest) for
  `TokenCache.entries`, `TokenCache.flights`, and `DiscoveryCache.entries`. Add
  a unit test that inserts past the cap and asserts eviction.
- Scope: one PR in `sdk/src/oauth/cache.rs` and `discovery.rs` plus tests.
- Classification: judgment call; the concrete inconsistency is the asymmetry
  with the bounded persistent tier.

### F9 — low — module-wide `allow(dead_code)` on `oauth` hides dead code

- Evidence: `sdk/src/oauth/mod.rs:9` — `#![allow(dead_code)]` for the whole
  module with no explanatory comment. `sdk/src/oauth/config.rs:197-199` —
  `OAuth2Config::is_confidential` is `pub(crate)` with no caller tree-wide
  (verified by search). Contrast the commented module-wide suppression at
  `sdk/src/platform/winhttp.rs:8-11` (test builds may not reach every item)
  and the item-scoped one at `sdk/src/transport.rs:296`.
- Problem: a module-wide suppression removes the compiler's dead-code signal
  for every `oauth` submodule at once, and it is already hiding an unused
  method in the credential engine — exactly where future refactors need the
  signal.
- Smallest fix: remove the blanket attribute; delete `is_confidential`; add a
  scoped, commented `#[allow(dead_code)]` only on items that must exist for the
  non-Windows or test seams, following `platform/winhttp.rs`.
- Scope: one small PR in `sdk/src/oauth/`.
- Classification: judgment call; aligns with the clean-lint and
  "comments describe current behavior" conventions.

### F10 — low — `test-dm.ps1` provisioning paths drifted; `SetupSmoke` leaks a registry key

- Evidence: `scripts/test-dm.ps1:396-398` — `Invoke-Lifecycle` records
  `$existedBefore` for each `$IniRoot` child and `:578` removes only keys this
  run created. `:678-680` — `Invoke-SetupSmoke` creates
  `HKCU:\SOFTWARE\ODBC\ODBC.INI` when absent, but its `finally` block
  (`:716-733`) removes only the created driver-list value, driver-list key, and
  driver key — not `$IniRoot` (nor any `HKCU:\SOFTWARE\ODBC`/`SOFTWARE` parent
  this run created). The two functions otherwise duplicate the same
  provision/cleanup sequence: `Invoke-Lifecycle` at `:401-448`/`:546-585`
  versus `Invoke-SetupSmoke` at `:649-681`/`:716-733`.
- Problem: `-SetupSmoke -Provision` permanently creates a user-profile registry
  key it did not track, unlike the lifecycle path — the drift the copy-paste
  invited. It also leaves two implementations to keep aligned as driver
  registration and TLS staging change.
- Smallest fix: factor provision/cleanup into one helper with an explicit
  tracked-key set (including `$IniRoot` and any parent created) and call it from
  both functions; remove the duplicated blocks.
- Scope: one PR in `scripts/test-dm.ps1`; the CI invocation is unchanged.
- Classification: judgment call (test tooling); the leaked key is a real side
  effect of a test-only script.

### F11 — low — CI stage and conformance steps copied across jobs

- Evidence: `.github/workflows/ci.yml:208-218` and `:258-268` — the "Stage
  downloaded binaries" `pwsh` block is byte-identical in the `client-simulator`
  and `abi_test` jobs. `:405-418`, `:449-462`, and `:487-500` — the
  cross-implementation host-tier steps repeat in the Rust, C#, and Java sample
  jobs; they differ only in the `$sidecar` assignment, so they are near-identical
  rather than byte-identical.
- Problem: the artifact layout is stated twice and the conformance invocation
  three times. A change to the staged file set or harness arguments must be
  made in every copy, and a missed copy fails only in the job that was not
  updated — the expensive failure mode for a CI-only change.
- Smallest fix: move the stage block into a composite action (or one job that
  exports the workspace) and run the three conformance tiers from one matrix
  job.
- Scope: one PR in `.github/workflows/ci.yml` plus one small action file.
- Classification: judgment call (duplication; no behavior bug today).

## Disputed — human decision required

None this round. All five accepted findings were accepted by both agents; no
high or medium finding was disputed, rejected, or proposed for withdrawal.

## Withdrawn (low, with evidence)

None this round. F4 (2026-12-09) remains withdrawn; the withdrawal and its ADR
evidence are recorded in the history section below.

## Rejected (non-actionable)

None this round.

## Accepted by design (not findings)

- **Advisory cancellation** — ADR 0002 §5 and the phase-7 implementation-status
  note; the host's statement-cancel no-op and the server's late-result discard
  follow it (F4). F7 concerns the separate host-side acquisition window.
- **Setup Win32 adapters beside the engine** — `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` are the accepted
  exception to the `platform.rs` rule (ADR 0005 decision 13).
- **Cross-language sample duplication** — accepted by the prior audit; the
  shared `crates/flex-odbc-server` prevents a second server implementation.
- **`sdk/src/odbc/ffi/statement.rs` as one domain module** — ADR 0003/D16 allow
  a per-domain module; prior F12 was rejected. F6 concerned the ABI *test*
  file, not this module.
- **Registry/locking invariants** — re-verified: the registry is never held
  across an object lock or I/O, and fetch releases the result lock across the
  round trip.
- **Documentation drift** — stale prose and the export-count text (88 exports /
  30 wide; D2, D16–D17) are tracked in
  `docs/architecture/doc-code-audit.md`, where D1–D21 are closed and D22–D23
  are current; they are not re-filed as findings.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; the
  `Internal`-status consequence was resolved by F3.

## Prior audit resolution (history)

The 2026-12-09 audit (`5b13492`) accepted F1, F2, F3, F5, and F6; F4 was
withdrawn by the evaluator in the one counter-round on ADR 0002 §5 evidence.
All five accepted findings were fixed and merged, and all fixes were re-verified
in code at `d6904bb` with no regression.

| ID | Status | Resolution and current evidence |
|---|---|---|
| F1 | fixed — PR #307 (`58f664d`) | Notification-only frees take the fixed 1 s `TEARDOWN_TIMEOUT`: `sdk/src/odbc/ffi/env.rs:32`, shared `notify_free_stmt` at `sdk/src/odbc/ffi/statement.rs:75`, and `release_connection` at `sdk/src/odbc/ffi/connection.rs:1438`. `SQLDisconnect` deliberately keeps the DBC `SQL_ATTR_CONNECTION_TIMEOUT` (0 may block), per the resolution. `test-harness/tests/teardown_deadline.rs` covers the hung cases. |
| F2 | fixed — PR #310 (`260c269`) | `DiagSink::set_warning` stores `SQL_SUCCESS_WITH_INFO` (`sdk/src/odbc/diag.rs:82-91`); error `set` still stores `SQL_ERROR` (`:72-78`); record-return tests are present. |
| F3 | fixed — PR #308 (`8f06b58`) | `IpcError::Server` (`sdk/src/error.rs:161-167`) is in `transport_applied_fate` (`:202-206`); the connection path maps it to `HY000` without shutdown; `crates/flex-odbc-server/src/service.rs:94-96` answers the contained panic, and `sdk/src/ipc/grpc.rs:446-448` maps only that exact `Internal` message to `Server`. |
| F4 | withdrawn (2026-12-09) | The advertised `supports_cancel` means the sidecar processes a `CancelRequest`, not that backend work stops; ADR 0002 §5 (`docs/adr/0002-ipc-concurrency-cancellation.md:219-224`) defines cancellation as advisory and lets the original operation finish with `HY008`. Not re-opened. |
| F5 | fixed — PR #309 (`131787f`) | Only `CommandSpec::parse_absolute` remains (`sdk/src/platform.rs:1111-1115`); `resolve_program` and relative parsing are gone; `setup_engine/provider.rs` is the caller. |
| F6 | fixed — PR #315 (`aaae092`) | `sdk/abi-tests/tests/` is split into `export_table.rs`, `connect.rs`, `timeouts.rs`, `catalog.rs`, `diagnostics.rs`, `statement.rs`, `auth_abi.rs`, `oauth_abi.rs`, and `setup_exports.rs`, with the shared loader in `tests/common/mod.rs`. Per-test symbol rebinding remains (about 999 `Symbol<` binds); the accepted resolution was the file split, so it is not re-filed. |

## Suggested order

Ranked by structural impact, not effort:

1. **F7** (medium) — liveness and the documented cancel contract for the
   credential exchange; the only finding that can strand an application thread.
2. **F8** (low) — unbounded process-lifetime memory in the credential engine,
   with a bound already chosen by the persistent tier.
3. **F10** (low) — a real registry side effect plus two drifted cleanup paths
   in the Driver Manager test script.
4. **F11** (low) — CI duplication that fails in the one job a change missed.
5. **F9** (low) — lint hygiene; small and isolated, do it last.
