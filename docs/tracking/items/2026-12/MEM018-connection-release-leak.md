---
id: MEM018-connection-release-leak
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task MEM016-stmt-free-teardown-cursor-leak, PR #1067)
title: `Connection::release` is a second fire-and-forget teardown that leaks a whole server connection
date: 2026-12-27
track: memory
priority: high
effort: M
rationale: `Connection::release` is a second fire-and-forget teardown that leaks a whole server connection
evidence: `sdk/src/odbc/handles/connection.rs:83-104` (both sends `let _`, `teardown_deadline`); called from `sdk/src/odbc/ffi/allocation.rs:129`. Same class as MEM016-stmt-free-teardown-cursor-leak and arguably worse; the review missed it (verifier B cross-cutting 1).
action: Same orphan list/resend as MEM016-stmt-free-teardown-cursor-leak; `Disconnect` frees all statements server-side (MEM017-disconnect-frees-statements-contract). Files: `handles/connection.rs`, `handles/env.rs`.
source: docs/memory/agreed-findings.md
plan: PT-08
updated: 2026-12-31
---

**Defect.** `Connection::release` sends `Disconnect` and `FreeConnect` under the
same fixed 1 s deadline and ignores both; the token is then freed. A lost pair
leaks the whole server connection and every statement under it until the
channel closes.

**Evidence.** `sdk/src/odbc/handles/connection.rs:83-104` (both sends `let _`,
`teardown_deadline`); called from `sdk/src/odbc/ffi/allocation.rs:129`. Same
class as MEM016-stmt-free-teardown-cursor-leak and arguably worse; the review missed it (verifier B
cross-cutting 1).

**Fix shape.** Same orphan list/resend as MEM016-stmt-free-teardown-cursor-leak; `Disconnect` frees all
statements server-side (MEM017-disconnect-frees-statements-contract). Files: `handles/connection.rs`,
`handles/env.rs`.

**Status (2026-12-26):** still open — `Connection::release` still sends
`disconnect`/`free_connect` fire-and-forget
(`sdk/src/odbc/handles/connection.rs:395-422`); `record_teardown_failure` only
records a diagnostic; no resend (grep).

**Grok cross-reference (2026-12-27):** Grok M2 (partly fixed; same
lost-teardown class).

- PR: #1067
- Resolved (2026-12-28, task MEM016-stmt-free-teardown-cursor-leak): failed `Connection::release` `disconnect`/`free_connect` notices are recorded on the session keyed by the released connection id and resent in order before the session's next request under `TEARDOWN_TIMEOUT`; a successful `free_connect` supersedes a failed `disconnect`, a successful resend clears the orphan, and the existing local success and `08S01` diagnostic are preserved. Unit tests in `sdk/src/odbc/handles/connection.rs` and `sdk/src/odbc/handles/env.rs`; fixture `test-harness/tests/teardown_orphan_resend.rs`.

- Task: MEM016-stmt-free-teardown-cursor-leak
