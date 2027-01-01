---
id: SEC016-auth-decode-cap-tls-order
kind: grooming
state: resolved
status_text: resolved (2026-12-29, task SEC016-auth-decode-cap-tls-order, PR #1105)
title: auth after a 64 MiB decode, no connection cap, session before TLS
date: 2026-12-27
track: security
priority: medium
effort: M
rationale: auth after a 64 MiB decode, no connection cap, session before TLS
evidence: `service.rs:176-180` authorizes after decode; `server.rs:174-176` sets `max_decoding_message_size`; `server.rs:85-97` creates a session on accept and only increments `live`; `server.rs:192-201` sets only `tls_config`; `idle_watch` (`:298-316`) never fires while connected.
action: `10-server-resource-bounds` (no new task).
source: docs/security/agreed-findings.md
plan: PT-11
updated: 2026-12-31
---

- **Evidence.** `service.rs:176-180` authorizes after decode; `server.rs:174-176`
  sets `max_decoding_message_size`; `server.rs:85-97` creates a session on
  accept and only increments `live`; `server.rs:192-201` sets only `tls_config`;
  `idle_watch` (`:298-316`) never fires while connected.
- **Correction.** Medium, not High: nothing deploys a network-exposed sidecar
  and the default bind is loopback. Already queued verbatim.
- **Disposition.** `10-server-resource-bounds` (no new task).
- **Status update (2026-12-26): still open (partially fixed).** Fixed: lazy
  session `crates/flex-odbc-server/src/session.rs:218-233,246-271`;
  `server.rs:144`. Still open: auth after tonic decode
  `service.rs:251-259`; `server.rs:210-211` allows 64 MiB decode; no
  accepted-connection cap `server.rs:130-159`; `max_connections` caps live
  sessions only `session.rs:141-159`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M1 (matched; partly
  fixed; Grok adds no TLS handshake timeout).
- PR: #1105
- Resolved (2026-12-29, task SEC016-auth-decode-cap-tls-order): authorization runs before the tonic decode
  (`AuthService` in `crates/flex-odbc-server/src/service.rs`); the server
  decode bound is 16 MiB (`MAX_DECODING_MESSAGE_SIZE` in `config.rs`, below
  the 64 MiB wire bound); the accepted/pre-auth connection cap is fixed by M14
  (#1016); no TLS handshake timeout was added.
