# ADR 0034 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-21. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:
- reference — checked the ADR's claims against the Microsoft ODBC Programmer's
  Reference and the existing ADRs and phase-6/phase-10 specs.
- code-impact — checked the ADR's design against the current host code
  (`sdk/src/config.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/`, `sdk/src/odbc/setup_glue.rs`, `sdk/src/launcher.rs`,
  `crates/flex-odbc-test-support/src/driver_config.rs`).
- adversarial — attacked the design for state-machine gaps, races, rollback,
  and compatibility regressions.

One counter-round; the architect resolved every challenge. All three reviewers
conceded every challenge in the counter-round.

## Outcome

44 challenges: 44 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | Config-failure order: "resolve key first, then report stored default failure" conflicts with the phase-6 frozen precedence (stored failure before `08002` and empty-input checks) and the "unchanged" claim. | resolved — amended order: resolve key first; if the default key, report the stored default failure before `08002` and the empty-input checks (phase-6 preserved); if non-default, skip the stored default failure; default-key observable behavior unchanged. | Decision 5 amended; "unchanged" claim dropped for the non-default case. |
| G2 | reference | Missing second key `IM002` contradicts `resolve_driver_key`'s `flex-odbc` fallback; there is no "missing second key" path. | resolved — an unregistered identifier falls back to `flex-odbc`; `IM002` only for an absent/unusable resolved key (default key or setup-only key); spec tests revised. | Decisions 1 and 5 amended; Decision 7 test list revised. |
| G3 | reference | "First occurrence wins per the reference" for explicit `DRIVER` vs DSN `Driver` is wrong; phase-6 §G is presence-based. | resolved — cite the phase-6 §G presence-based suppression; explicit value wins when non-blank; blank falls back; repeated keywords use the first occurrence. | Decision 5 amended. |
| G4 | reference | Replay rejection fails connect, but the reference says a pre-connect attribute persists even if `SQLSetConnectAttr` fails in the driver when connecting (DM `IM006`/`SQL_SUCCESS_WITH_INFO`). | resolved — keep replay-rejection-fails-connect, state the deviation explicitly, and cite the spec's Conflicts/pending. | Decision 3 amended. |
| G5 | reference | Unregistered identifier fallback vs the reference DM's `IM003`. | resolved — the `flex-odbc` fallback is a direct-FFI host compatibility choice, not the DM's `IM003`. | Decision 5 amended. |
| G6 | reference | Missing/unregistered DSN fallback vs the reference Default data source. | resolved — the Default data source fallback is DM-owned (ADR 0005 §6); the host fallback is a direct-FFI deviation; `DSN=DEFAULT` is an ordinary DSN name. | Decision 5 amended; ADR 0005 §6 added to Related. |
| G7 | reference | `IM001`/`IM002`/`08001`/`HY000` mappings are host-chosen, not reference definitions. | resolved — cite the phase-6 frozen `IM001`/`IM002` mappings and ADR 0001 §4 / ADR 0007 transport mappings as host-chosen. | Decision 5 amended. |
| G8 | reference | The idle-stop sentence conflates the process idle stop (ADR 0021 decision 3) with the channel idle close (ADR 0007 decision 5). | resolved — separate the two mechanisms. | Decision 2 amended. |
| G9 | reference | `SqlDialect` is ADR 0022, not ADR 0017. | resolved — name ADR 0022 in Amends and Related; ADR 0017 remains the normalization rules. | Header Amends/Related amended. |
| G10 | reference | Amends omits ADR 0008 (material read once at ENV allocation). | resolved — add ADR 0008 decisions 2/3: material is read once per session at session establishment. | Header Amends and Decision 2 amended. |
| G11 | reference | ADR 0001 decision 5 description is inaccurate. | resolved — reword: decision 5's single environment-wide resolved driver key becomes a per-connection driver key with the default session on `flex-odbc`. | Header Amends amended. |
| G12 | reference | ADR 0012 has no pre-connect replay decision. | resolved — cite ADR 0012 decision 3 as the pass-through basis; pre-connect record/replay is an extension, not a rewrite. | Header Amends amended. |
| G13 | reference | The DM's `DRIVER` is the description, not a DLL path. | resolved — state `DRIVER` is the description (ODBCINST.INI subkey name); DLL-path matching is a host compatibility extension. | Constraints and Decision 1 amended. |
| G14 | reference | `SQLAllocHandle(ENV)` timing is a host model deviation. | resolved — cite ADR 0001 and the spec's Conflicts/pending; not presented as reference behavior. | Constraints amended. |
| G15 | reference | Immediate pre-connect forwarding vs the DM deferring `SQLSetConnectAttr` to connect. | resolved — note immediate forwarding is existing direct-FFI host behavior; the DM defers. | Constraints amended. |
| G16 | reference | FILEDSN resolution is DM-owned (ADR 0014). | resolved — state FILEDSN is DM-owned; the host does not resolve file DSNs; a `FILEDSN=`-only string falls back to `flex-odbc`. | Constraints and Decisions 1/5 amended; ADR 0014 added to Related. |
| G17 | code-impact | Capability reads still use the environment's single channel (`SQLGetFunctions`, `SQLNativeSql` raw mode, cursor values, `SQL_TXN_CAPABLE`, statement/catalog gates, cancel, connect); need bound-session routing and a two-sidecar capability ABI test. | resolved — route every capability read through the bound session; add the two-sidecar capability ABI test. | Decision 4, Decision 7, slice 4 amended. |
| G18 | code-impact | Same config-failure order issue. | resolved — amended order resolves the key first; the default key reports the stored failure before `08002`/empty-input; non-default skips it; move `report_config_failure` and `connect_precheck_error` after resolution; add tests. | Decision 5, Decision 7, slice 5 amended. |
| G19 | code-impact | A non-default session never receives `set_env_attr` ODBC version; `SQLSetEnvAttr` sends on the env channel gated on `env.connections()` empty. | resolved — the non-default session sends `set_env_attr` with the stored ODBC version after `alloc_env` and before `alloc_connect`/`connect`; add a wire test. | Decision 2, Decision 7, slice 2 amended. |
| G20 | code-impact | DBC bound to default before connect; `SQLDisconnect` leaves `connection_id`/bound session intact; reconnect to default/another key not covered; record lifetime undefined. | resolved — full binding state machine, `SQLDisconnect` binding retention, reconnect/rebind rules, record lifetime defined. | Decision 3, slice 3 amended. |
| G21 | code-impact | `launcher_released: AtomicBool` short-circuits after the first release and reads only `self.channel.launch_key()`; cannot release every session's key. | resolved — per-session release flag (or released-key set); `release_launcher` iterates every session. | Decision 2, slice 2 amended. |
| G22 | code-impact | `SqlDialect` is ADR 0022, not ADR 0017. | resolved — ADR 0022 named in Amends and Related. | Header amended. |
| G23 | code-impact | Registry edit timing for a non-default key established at connect; ADR 0008 not in Amends. | resolved — snapshot timing stated per key; ADR 0008 added to Amends. | Decision 1, header amended. |
| G24 | code-impact | `setup_glue.rs:370` is `pub struct HostEnumerator;`; the load is at 388-389. | resolved — citation corrected to `setup_glue.rs:388-389`. | Context Today amended. |
| G25 | code-impact | `DriverConfigFixture` creates only `flex-odbc`, has no public second-key helper, and `sdk/abi-tests` has no `windows-sys`; "may extend" should be "extends" and the file named in touches. | resolved — the fixture extends `DriverConfigFixture`; `crates/flex-odbc-test-support/src/driver_config.rs` named in touches; the spec alternative is not implementable. | Decision 7, slice 6, Alternatives amended. |
| G26 | adversarial | Same config-failure order; names the frozen tests `connect_empty_server_on_config_failed_dbc_returns_stored_state`, `driver_connect_empty_string_on_config_failed_dbc_is_im002`, `config_failure_precedes_empty_connection_string`. | resolved — the amended order preserves the phase-6 frozen tests for a config-failed default environment; add config-failed empty-input and second-key tests. | Decision 5, Decision 7 amended. |
| G27 | adversarial | `SQLConnect`/`SQLConnectW` call `report_config_failure` before building the string and `plan_connect` calls `connect_precheck_error` before parsing/resolving identity, so `SQLDriverConnect` and the Test button on a host-only default environment with a valid second key still fail with the default stored `IM002`/`IM001`. | resolved — move both prechecks after driver-key resolution (or take the resolved key); the stored default failure is reported only when the resolved key is the default key. | Decision 5, slice 5 amended. |
| G28 | adversarial | `resolve_driver_key` returns the full registry path `base.subkey(name)` and `DriverConfig.driver_key` is the full display path; passing the resolved key back to `load_for_driver(Some(key))` re-enters `resolve_driver_key` and falls back to `flex-odbc`. | resolved — define the canonical resolved location; add a load-by-resolved-location function; the session map is keyed by the canonical resolved location path; the launcher key remains `DriverConfig.driver_key`; never re-resolve. | Decision 1, slice 1, Alternatives amended. |
| G29 | adversarial | The direct-subkey branch returns the caller's casing; `DRIVER=FLEX-ODBC-ALT` vs `flex-odbc-alt` would create two sessions/processes. | resolved — canonicalize to the registry's actual subkey name by case-insensitive enumeration. | Decision 1 amended. |
| G30 | adversarial | Rollback on replay/connect failure after binding to non-default; reconnect to the default key after disconnect; the default connection object was freed. | resolved — full binding state machine: rollback on a failed `alloc_connect`; replay/connect failure leaves the DBC bound to the resolved session; a later connect to the default rebinds; `SQLDisconnect` retains the binding. | Decision 3 amended. |
| G31 | adversarial | Record lifetime for pre-connect forwarded sets; post-connect sets; disconnect/reconnect on another key. | resolved — record only successful pre-connect sets; post-connect sets are not recorded; the record is cleared on `SQLFreeHandle(DBC)`; a rebind replays; a reconnect to the same session reuses. | Decision 3 amended. |
| G32 | adversarial | A pre-connect forwarded set on a host-only default session fails as today; exact SQLSTATE and whether to record locally for replay on a non-default connect. | resolved — fails with the existing `request_attribute` mapping (`IpcError::Closed` -> the existing transport SQLSTATE), is not recorded, and is not replayed; no new local-record path. | Decision 3 amended. |
| G33 | adversarial | Shared request-id counter; `reopen` loads `start` from the shared `AtomicU64` and stores `next` back; per-session concurrency can move the counter backwards and duplicate an in-flight request id on another session. | resolved — per-session counter (or `fetch_max`, never storing a lower value). | Decision 2, slice 2 amended. |
| G34 | adversarial | `connection_connected`/`connection_disconnected` delegate to the single `self.channel`; a non-default connection's idle-stop count is applied to the default key's launcher entry. | resolved — route to the bound session's channel and launcher key. | Decision 2, slice 2 amended. |
| G35 | adversarial | Same capability-reads issue. | resolved — route every capability read through the bound session; call sites added. | Decision 4, slice 4 amended. |
| G36 | adversarial | Same registry-edit timing issue. | resolved — snapshot timing stated: default at ENV allocation, non-default at first session establishment. | Decision 1 amended. |
| G37 | adversarial | A default-key launch failure makes `SQLAllocHandle(ENV)` return `SQL_ERROR`, so no second-key connection can be made. | resolved — state: a default launch failure still fails ENV allocation; a default discovery/config-defect/transport/handshake failure leaves the environment host-only and does not block a non-default key. | Decision 2 amended. |
| G38 | adversarial | A setup-only key is present but `has_any_connection_value()` is false -> `ConfigError::NotFound` -> `IM002`. | resolved — state: a setup-only key is treated as absent for connection configuration and reports `IM002`; unusable connection values report `IM001`. | Decisions 2 and 5 amended. |
| G39 | adversarial | DSN registry read error; `SQLConnect` `ServerName="DEFAULT"`; a `FILEDSN=`-only string whose `.dsn` names a second key silently uses the default key. | resolved — a DSN read error yields no identifier; `DEFAULT` is an ordinary DSN name with no driver-side Default fallback; a `FILEDSN=`-only string yields no identifier and falls back to `flex-odbc`. | Decisions 1 and 5 amended. |
| G40 | adversarial | Same as G3 (explicit `DRIVER` vs DSN `Driver`). | resolved — the phase-6 §G presence-based rule is stated; the parenthetical is dropped. | Decision 5 amended. |
| G41 | adversarial | `dissolve` uses one `env_handshake_deadline()` for one channel; with N sessions, sequential `free_env` under one shared deadline can time out later sessions. | resolved — each session gets its own `env_handshake_deadline()` for its best-effort `free_env`; a failed/timed-out `free_env` does not block closing the others. | Decision 2, slice 2 amended. |
| G42 | adversarial | A non-default key's `SqlGetInfo.SQL_DRIVER_ODBC_VER` override is not visible to the DM's pre-connect probe. | resolved — acknowledge the limitation: the DM's pre-connect probe sees the default session's overrides/advertisement; the DM classifies the driver DLL. | Decision 4 amended. |
| G43 | adversarial | Per-key hello advertisement requires a second mock sidecar; one mock cannot advertise different hello values per key. | resolved — require a second mock sidecar for the per-key hello advertisement test. | Decision 7 amended. |
| G44 | adversarial | Amends omits ADR 0008 and ADR 0031. | resolved — add ADR 0008 and ADR 0031 to Amends (material read once per session; the hello widening applies per session). | Header Amends amended. |
