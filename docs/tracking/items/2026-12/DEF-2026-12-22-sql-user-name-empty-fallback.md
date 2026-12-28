---
id: DEF-2026-12-22-sql-user-name-empty-fallback
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-user-name-forwarding)
title: `SQL_USER_NAME` returns the empty string when the sidecar does not advertise `supports_user_name`
date: 2026-12-22
track: odbc
order: 24
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: architect, while `sql-user-name-forwarding` (ADR 0037).
- Observed: the reference defines `SQL_USER_NAME` (InfoType 47) as "a
  character string with the name used in a particular database, which can be
  different from the login name". The host cannot derive it from the
  connection string, and the hello `get_info_values` advertisement is
  environment-scoped only (ADR 0028), so the value is forwarded through the
  connection-scoped `get_info` request only when the sidecar advertises
  `HelloResponse.supports_user_name = 24` (ADR 0037). A connected sidecar that
  does not advertise the bit leaves the host at the reference's
  inapplicable-default empty string, which is not a truthful value for a
  connected data source.
- Expected: a sidecar that knows the connection's database user advertises
  `supports_user_name = true` and answers every connected connection's
  `get_info` InfoType 47 with `success = true` and `Text` (the database user,
  or the empty string when the connection has none); it never answers `HYC00`
  for a connected connection. The host treats any failure reply, including
  `HYC00`, as `InfoError::Sidecar` -> `SQL_ERROR` with the reply's SQLSTATE.
- Needed: the originating flex-odbc-trino sidecar advertises
  `supports_user_name = 24` and answers InfoType 47 with its database user
  (for example `SELECT current_user`); the host change alone leaves the
  empty-string fallback in place. No SQL Server baseline scenario is added
  because a capture would record the capture login, not a portable expectation.
- Resolved (2026-12-23): the host side landed in task
  `sql-user-name-forwarding` (#917, commit `da1e8fab`, ADR 0037): `SQL_USER_NAME`
  is forwarded through the connection-scoped `get_info` request when
  `HelloResponse.supports_user_name` is advertised, with the per-driver
  override, reply-error mapping, malformed-reply `HY000`, and caching rules.
  The trino sidecar advertisement is outside this repository and remains the
  connector's requirement.
