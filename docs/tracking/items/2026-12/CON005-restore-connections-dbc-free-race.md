---
id: CON005-restore-connections-dbc-free-race
kind: issue
state: resolved
status_text: resolved (2026-12-30, task refactor-t5-restore-connections-free-race, PR #1146)
title: `restore_connections_on` vs concurrent DBC free leaks a sidecar connection
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: `restore_connections_on` vs concurrent DBC free leaks a sidecar connection
evidence: `sdk/src/odbc/handles/env.rs`
action: Re-check `is_live` after `AllocConnect` and send `free_connect` for the new id if the DBC was freed, or hold a per-connection free/restore gate.
source: docs/concurrency/agreed-findings.md
plan: PT-19
updated: 2026-12-31
---

- **Evidence.** `sdk/src/odbc/handles/env.rs:902,914,922`;
  `sdk/src/odbc/ffi/allocation.rs:217`; `sdk/src/odbc/handles/channel.rs:163-177`;
  `sdk/src/odbc/handles/registry.rs:330-331`.
- **Interleaving.** A reopen's `restore_connections_on` snapshots connections,
  upgrades a DBC, and checks `registry::is_live(id)` (`env.rs:902`). A
  concurrent `SQLFreeHandle(DBC)` runs `dbc.release()` (`allocation.rs:217`;
  the channel is IdleClosed/reopening, so `notify_on` → `reserve_notice`
  returns `NoSession` and sends no `free_connect`) and removes the token from
  the registry (`registry.rs:330-331`). `restore_connections_on` then sends
  `AllocConnect` on the new sidecar (`env.rs:914`) and sets the new connection
  id (`env.rs:922`); the new sidecar connection is never freed.
- **Consequence.** A sidecar connection leaks until the session closes (the
  DBC is gone; no `free_connect` is sent for the new id).
- **Problem.** The `is_live` check is not atomic with the subsequent
  `AllocConnect`/`set_connection_id`.
- **Smallest proposed fix.** Re-check `is_live` after `AllocConnect` and send
  `free_connect` for the new id if the DBC was freed, or hold a
  per-connection free/restore gate.
- **Scope.** One reviewable PR (`sdk/src/odbc/handles/env.rs`).
- **Status.** open.

- PR: #1146
- Resolved (2026-12-30, task refactor-t5-restore-connections-free-race): `restore_connections_on` re-checks `registry::is_live` after a successful `AllocConnect` reply and sends `free_connect` for the new connection id on the new sidecar when the DBC was freed concurrently, without failing the restore (`sdk/src/odbc/handles/env.rs:1074-1105`); tests `restore_connections_on_frees_the_new_connection_when_the_dbc_is_freed_concurrently` (`:3293`) and `restore_connections_on_restores_a_live_dbc_without_free_connect` (`:3382`).

- Task: refactor-t5-restore-connections-free-race
