---
id: CON010-enumerate-establish-guard
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-t10-enumerate-establishing, PR #1053)
title: `enumerate::establish` lacks the launcher `establishing` guard
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: `enumerate::establish` lacks the launcher `establishing` guard
evidence: `sdk/src/odbc/enumerate.rs`
action: Hold `launcher::establishing` across `connect_sidecar` + handshake + `install_probe_session` in `enumerate::establish`.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `sdk/src/odbc/enumerate.rs:131-194` (`connect_sidecar` at
  `:144`, handshake at `:166`, install at `:168`);
  `sdk/src/launcher.rs:1440-1524` (`idle_loop` gates stop on `establishing` at
  `:1447`); guards exist at `sdk/src/odbc/handles/env.rs:495,541,816`.
- **Interleaving.** `enumerate::establish` calls `env.connect_sidecar(&plan)`,
  runs the handshake, then `env.install_probe_session` (which registers the
  channel). It does not hold `launcher::establishing`. With
  `SidecarIdleTimeoutMs` configured, the launcher idle loop can see
  `connected == 0`, `establishing == 0`, and an expired `idle_deadline` during
  the handshake, and stop the child before the channel is registered.
- **Consequence.** The probe's handshake fails with a transport error (or the
  probe installs a sidecar whose child was terminated).
- **Problem.** The setup-engine establish path lacks the `establishing` guard
  used by `establish_sidecar`/`establish_session`/`reopen`.
- **Smallest proposed fix.** Hold `launcher::establishing` across
  `connect_sidecar` + handshake + `install_probe_session` in
  `enumerate::establish`.
- **Scope.** One reviewable PR (`sdk/src/odbc/enumerate.rs`).
- **Status.** open.

- PR: #1053
- Resolved (2026-12-28, task refactor-t10-enumerate-establishing): `enumerate::establish` holds the launcher `establishing` guard from `plan.launch` before `connect_sidecar` through `install_probe_session`.

- Task: refactor-t10-enumerate-establishing
