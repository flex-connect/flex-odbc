# SQLEndTran forwarding behavior rules — applyable proposal

- Targets: `.claude/rules/odbc-behavior.md` — the `SQLDisconnect`,
  `SQLSetConnectAttr`, and `SQLEndTran` bullets.
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: ADR 0036 Slice 1 (`end-tran-forwarding`). No other rule text changes;
  do not reflow or renumber surrounding text. No protocol version bump, no new
  exported symbol, no `SQLGetFunctions` change.

## Apply step 1 — `SQLDisconnect` bullet

Replace the **Before** fragment with the **After** fragment verbatim.

### Before (verbatim)

```markdown
- `SQLDisconnect` invalidates a connection's live statement and explicit
  descriptor handles (D1); a statement or descriptor call on one afterwards
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request. The `disconnect` notice
  is notification-only and never decides the host state: a sent or deferred
  notice tears the connection down locally and returns `SQL_SUCCESS`; a failed
  notice also tears down locally and returns `SQL_SUCCESS_WITH_INFO` with
  `01002` (the sidecar's own SQLSTATE is superseded by the warning); a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01` and keeps the
  connection active with its children for a retry.
```

### After (verbatim replacement)

```markdown
- `SQLDisconnect` invalidates a connection's live statement and explicit
  descriptor handles (D1); a statement or descriptor call on one afterwards
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request. The `disconnect` notice
  is notification-only and never decides the host state: a sent or deferred
  notice tears the connection down locally and returns `SQL_SUCCESS`; a failed
  notice also tears down locally and returns `SQL_SUCCESS_WITH_INFO` with
  `01002` (the sidecar's own SQLSTATE is superseded by the warning); a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01` and keeps the
  connection active with its children for a retry. On a transaction-capable
  connection (`HelloResponse.supports_transactions`, ADR 0036) whose autocommit
  mirror is `Off` or `Unknown`, the host instead sends `disconnect` on the
  connection-scoped request path (no `28000` refresh retry) under
  `SQL_ATTR_CONNECTION_TIMEOUT` to observe `25000`: a `25000` failure reply
  keeps the connection, its statements and descriptors, the open transaction,
  and the mirror intact and posts the sidecar's message on the DBC; any other
  failure reply tears down with `01002`; a transport failure tears down with
  `01002` and shuts the sidecar down; a timeout is `HYT01` and keeps the
  connection active. Other connections keep the notification-only path, where
  `25000` is `01002`.
```

## Apply step 2 — `SQLSetConnectAttr` bullet

In the `SQLSetConnectAttr` and `SQLGetConnectAttr` bullet, insert the new
sentences immediately after "updates the deadline mirror the host's own
requests use." (before "A forward rejection is mapped from the reply"):

```markdown
  `SQL_AUTOCOMMIT_OFF` is refused locally with `HYC00` when the effective
  session has a sidecar that did not advertise `supports_transactions` (bit
  23), and a host-only config-failed DBC skips that gate and keeps its existing
  `08S01`; a successful forwarded set updates the tri-state autocommit mirror
  (`On`/`Off`/`Unknown`, default `On`), a rejection leaves it unchanged, and a
  timeout/cancel/transport/malformed outcome sets it `Unknown` (ADR 0036).
```

## Apply step 3 — `SQLEndTran` bullet

Replace the **Before** fragment with the **After** fragment verbatim.

### Before (verbatim)

```markdown
- `SQLEndTran` is the autocommit-only no-op: a connected DBC returns
  `SQL_SUCCESS` for `SQL_COMMIT` or `SQL_ROLLBACK`, and an ENV always returns
  `SQL_SUCCESS` for a valid completion type. An unconnected or disconnected DBC
  is `SQL_ERROR`/`08003`; a bad `CompletionType` is `SQL_ERROR`/`HY012`; a valid
  handle of any other type is `SQL_ERROR`/`HY092`; a null, freed, or
  `HandleType`-mismatched token is `SQL_INVALID_HANDLE`. Cursor and prepared
  state are preserved, and the call sends nothing to the sidecar.
```

### After (verbatim replacement)

```markdown
- `SQLEndTran` validates in order: token, `HandleType`, token kind,
  `CompletionType`, connection state, then the `SQL_NEED_DATA` `HY010` gate. A
  bad `CompletionType` is `SQL_ERROR`/`HY012`; a valid handle of any other type
  is `SQL_ERROR`/`HY092`; a null, freed, or `HandleType`-mismatched token is
  `SQL_INVALID_HANDLE`; an unconnected or disconnected DBC is
  `SQL_ERROR`/`08003`. Without the sidecar's
  `HelloResponse.supports_transactions` (bit 23) the shipped autocommit-only
  no-op stands: a connected DBC returns `SQL_SUCCESS` for `SQL_COMMIT` or
  `SQL_ROLLBACK`, an ENV always returns `SQL_SUCCESS` for a valid completion
  type, and the call sends nothing to the sidecar. With the capability
  (ADR 0036): the host keeps a tri-state autocommit mirror
  (`On`/`Off`/`Unknown`, default `On`, updated on a successful forwarded set or
  connect replay, unchanged on a rejection, `Unknown` on a
  timeout/cancel/transport/malformed outcome, reset `On` on a successful
  disconnect, failed connect, release/free, and `restore_connections_on`; never
  read for `SQLGetConnectAttr`); a DBC with the mirror `On` is a local
  `SQL_SUCCESS` with no request, otherwise it sends `EndTranRequest {
  connection_id, operation }` (`Request.end_tran = 45`) under
  `SQL_ATTR_CONNECTION_TIMEOUT` and maps `SUCCESS` to `SQL_SUCCESS`,
  `SUCCESS_WITH_INFO` to a warning (default `01000`), a failure or
  `success = false` to `SQL_ERROR` with the sidecar SQLSTATE (empty becomes
  `HY000`), `NO_DATA`/unexpected/malformed to `HY000`, a timeout to `HYT01`, a
  cancel to `HY008`, and a transport failure to `08007` with the sidecar shut
  down. ENV scope snapshots the live connections in ascending handle order,
  skips freed/disconnected/unconnected/mirror-`On`/non-capable ones, forwards
  sequentially, continues after a per-connection failure, malformed reply,
  cancel, or `HY010`, stops on a timeout (recorded deviation), marks only the
  failed session's remaining connections `08007` on a transport failure, and
  aggregates `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` (first warning)/`SQL_ERROR`
  (first failure) on the ENV while each failed DBC keeps its own diagnostic.
  Cursor and prepared state are preserved. `SQL_TXN_CAPABLE` reporting stays
  gated on `HelloResponse.supports_txn_capable` (bit 19) alone; bit 23 is the
  execution gate.
```

## Apply checklist (main session)

1. Apply steps 1–3 to `.claude/rules/odbc-behavior.md`.
2. If the `txn-capable-forwarding-rule.md` draft has already been applied, the
   `SQL_TXN_CAPABLE` sentence in the `SQLGetInfo` bullet is unchanged: bit 19
   remains the reporting gate and bit 23 is the execution gate.
3. No other rule file changes: the wire change is in
   `end-tran-forwarding-wire-rule.md`.
