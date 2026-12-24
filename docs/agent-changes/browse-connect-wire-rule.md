# SQLBrowseConnect browse wire rules — applyable proposal

- Target: `.claude/rules/wire-protocol.md` — the envelope-entry list and one
  new capability bullet.
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: Phase 6 `SQLBrowseConnect`/`SQLBrowseConnectW` (`sql-browse-connect`).
  No `PROTOCOL_VERSION` bump; the change is additive and capability-gated:
  `BrowseConnectRequest { connection_id = 1, in_connection_string = 2 }` and
  `BrowseConnectResponse { success = 1, sql_state = 2, error_message = 3,
  complete = 4, out_connection_string = 5, diagnostics = 6 }` in
  `proto/connection.proto`; `Request.browse_connect = 47`,
  `Response.browse_connect = 18`,
  `HelloRequest.supports_browse_connect = 19`,
  `HelloResponse.supports_browse_connect = 26` in `proto/driver.proto`.
  Existing enum field numbers are unchanged and the schema compatibility guard
  stays green.

## Apply step 1 — envelope-entry list

In the bullet that begins "The envelope carries `hello`, `alloc_env`,":

1. In the request list, after the last capability-gated entry (currently
   `bulk = 46`, or after `enumerate = 43` if the pending bump/normalization
   drafts are not yet applied), add "the capability-gated `browse_connect =
   47`," before the statement entries.
2. In the "The host sends every envelope entry today" sentence, after the
   `enumerate` clause (and after any later capability clauses already applied)
   add ", and `browse_connect` (only when the sidecar advertised
   `supports_browse_connect`)".
3. In the response sentence, after `enumerate = 17`, add `browse_connect = 18`
   before `and cancel = 30`.

## Apply step 2 — new capability bullet

Insert the bullet below immediately after the bullet that begins
"Enumeration is negotiated by capability, not a protocol version bump:" (or
after the pending end-tran capability bullet if that draft is applied).

```markdown
- Browse connection sequences are negotiated by capability, not a protocol
  version bump: `HelloRequest.supports_browse_connect = 19` says the host can
  send the browse request and `HelloResponse.supports_browse_connect = 26` says
  the sidecar serves an iterative browse sequence. `Request.browse_connect =
  47` carries `BrowseConnectRequest { connection_id, in_connection_string }`;
  the reply is `BrowseConnectResponse { success, sql_state, error_message,
  complete, out_connection_string, diagnostics }` (`browse_connect = 18`). The
  host sends it only when the sidecar advertised the response bit; without the
  bit `SQLBrowseConnect`/`SQLBrowseConnectW` return `HYC00` before any browse
  request while remaining exported and reported supported by `SQLGetFunctions`.
  The first valid call binds a sidecar connection with `alloc_connect` (plus
  the recorded pre-connect attribute replay) and sends the merged DSN/explicit
  browse string; continuation calls reuse the same `connection_id` and send no
  additional `alloc_connect`. A `success = false` reply maps through its
  diagnostics (reply records when non-empty, else the `sql_state`/`error_message`
  fallback), terminates the sequence, releases the sidecar binding, and writes
  no output string. `success = true, complete = false` returns `SQL_NEED_DATA`
  and carries the next browse result string; `success = true, complete = true`
  connects the DBC and carries the completed connection string. A malformed
  or unexpected reply is `HY000`. A sidecar that does not advertise the bit
  never receives `browse_connect`.
```

## Apply checklist (main session)

1. Apply steps 1–2 to `.claude/rules/wire-protocol.md`.
2. No `PROTOCOL_VERSION` bump and no `ServerConfig` change.
3. Keep the mock sidecar (`MOCK_SIDECAR_BROWSE_CONNECT=0` sets the hello bit
   false) and the Rust/C#/Java sample dispatchers' capability-gated refusal
   aligned with the rule.
