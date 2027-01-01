---
id: DP004-production-module-cycles
kind: issue
state: resolved
status_text: resolved (2026-12-30, task DP4, PR #1130; internal odbc SCC; odbc<->sidecar follow-up)
title: Production module cycles remain in the `odbc` SCC and `config <-> odbc`
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: Production module cycles remain in the `odbc` SCC and `config <-> odbc`
evidence: `sdk/src/config.rs`, `sdk/src/odbc/`
action: Break one cycle per PR. First: move `MAX_ROW_ARRAY_SIZE` from `attributes.rs:174` to `odbc/mod.rs` (or a neutral `limits` module) so `descriptor/mod.rs:26` no longer imports `attributes`; then move `SqlDialect`/`InfoValue`/`SQLUSMALLINT` to a neutral module so `config.rs:24-26` no longer imports `odbc`.
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-31
---

- **Evidence.** Production SCC `{odbc, config, oauth, platform, sidecar,
  session, ipc, transport, launcher, trace, setup_engine}` and internal `odbc`
  SCC `{attributes, convert, descriptor, error, handles, info, result_set}`
  (map DP-COUPLING). Concrete production edges: `sdk/src/config.rs:24-26` ->
  `odbc::{SQLUSMALLINT, info::InfoValue, sql_normalize::SqlDialect}` (callable
  at `config.rs:638,1061,1068`); `odbc/connect.rs:21`, `odbc/enumerate.rs:22`,
  `odbc/handles/env.rs:13`, `odbc/setup_glue.rs:23` -> `config`;
  `odbc/attributes.rs:29-30` -> `descriptor::Descriptor` (callable at `:29`),
  `result_set::{BookmarkMode, CursorType}`; `odbc/descriptor/mod.rs:26,39-40` ->
  `attributes::MAX_ROW_ARRAY_SIZE`, `handles::{Connection, DescriptorParent,
  StmtId, lock}`, `result_set::BookmarkMode`; `odbc/result_set.rs:24` ->
  `descriptor::{ColumnBinding, Descriptor}`; `odbc/error.rs:10,13,15` ->
  `attributes::AttributeError`, `descriptor::DescriptorSetError`,
  `handles::Environment`; `odbc/handles/connection.rs:17` ->
  `odbc::error::finish_dbc` (callable); `odbc/handles/env.rs:23` ->
  `info::InfoValue`; `odbc/info.rs:23` -> `handles::Connection`. Some edges
  (`descriptor/mod.rs:26,40`, `result_set.rs:24`, `handles/env.rs:23`) are
  const/type imports; the cycles are still production, not test-only.
- **Pattern / anti-pattern.** Module cycles / layering inversion.
- **Problem.** These are real production cycles, not test- or type-only edges.
  The architecture ledger's ARC057 fixed `odbc <-> setup_engine`; these remain. A
  change to `attributes` or `descriptor` can ripple through the SCC, and
  `config` (a lower layer) imports `odbc` types.
- **Smallest proposed fix.** Break one cycle per PR. First: move
  `MAX_ROW_ARRAY_SIZE` from `attributes.rs:174` to `odbc/mod.rs` (or a neutral
  `limits` module) so `descriptor/mod.rs:26` no longer imports `attributes`;
  then move `SqlDialect`/`InfoValue`/`SQLUSMALLINT` to a neutral module so
  `config.rs:24-26` no longer imports `odbc`.
- **Scope.** One reviewable PR per cycle.
- **Status.** partly fixed (2026-12-28, task refactor-dp4-module-cycles, PR #1025); the remaining cycles are the internal odbc SCC and odbc<->sidecar.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M5 (matched; same
  finding, Medium). Grok lists the same cycles plus `oauth`↔`odbc`,
  `platform`↔`oauth`, `launcher`↔`odbc`, `trace`→`odbc`, and `ffi` cycles;
  this ledger's DP4 evidence covers the `odbc` SCC and `config <-> odbc`.
- PR: #1130
- Resolved (2026-12-30, task DP4, PR #1130): broke the internal `odbc` SCC
  (`async_exec`/`attributes`/`convert`/`descriptor`/`error`/`handles`/`info`/
  `result_set`) by moving `AttributeError`, `DescriptorSetError`,
  `BookmarkMode`/`CursorType`, `ColumnBinding`/`ParameterBinding`, binding
  address arithmetic, SQL/C type identifiers, `EntryFunction`, and `InfoError`
  into neutral modules, moving `Descriptor`, `finish`/`finish_session`/
  `finish_dbc`, and `txn_capable_value`/`post_info_error` into `handles`, and
  moving the descriptor-header helpers, `ParameterArray::from_descriptors`, and
  `ard_interval_precision`/`BoundRowLayout` descriptor use out of `attributes`,
  `convert`, and `result_set`; the eight-module production graph is acyclic and
  the 13 cycle edges are absent. The `config`/`oauth`/`trace`/`launcher` edges
  were already broken in PR #1025; `odbc`↔`sidecar` (`functions`/`auth`
  refresh) and the separate `connect`↔`setup_glue` cycle remain follow-ups.
