# Host-local 07002 rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md` — the `SQLExecDirect` and
  `SQLExecute` bullets; `.claude/rules/wire-protocol.md` — the parameter
  sentence in the envelope bullet.
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: task `sqlprepare-deferred-closeout`
  (`DEF-2026-12-02-parameter-markers-are-captured-bind-exec`): the host now
  enforces the reference's fewer-bound-than-markers `07002` locally before any
  round trip.

## Apply step 1 — `SQLExecDirect` bullet

In `.claude/rules/odbc-behavior.md`, in the `- SQLExecDirect validates the text
pointer...` bullet, replace the sentence fragment

> The request carries the query, `max_rows = PAGE_SIZE`, and the current APD
> bindings as `repeated Parameter`;

with

> The request carries the query, `max_rows = PAGE_SIZE`, and the current APD
> bindings as `repeated Parameter`; a fewer-bound-than-markers count mismatch
> is `SQL_ERROR`/`07002` before any round trip (markers are counted in the
> normalized query with the connection's `ScanRules`, like `SQLNumParams`, and
> every distinct APD parameter number counts — input, input/output,
> output-only, and data-at-execution bindings; an output-only binding occupies
> a marker position, and a DAE binding counts as bound, so 1 marker + 1 DAE
> binding still returns `SQL_NEED_DATA` while 2 markers + 1 DAE binding is
> `07002` before the DAE sequence starts; a parameter array writes processed
> count 0 and no status entries). The host does not implement the greater-than
> direction, numbering/order alignment, or contiguity checks; those stay
> sidecar-owned, and an output-only binding on a marker-free query still
> succeeds;

## Apply step 2 — `SQLExecute` bullet

In the `- SQLExecute executes the query a successful SQLPrepare stored...`
bullet, replace

> The `ExecuteRequest { connection_id, statement_id, max_rows: PAGE_SIZE,
> parameters }` re-runs the prepared query with the current APD bindings (empty
> when nothing is bound); the host conversion errors are the same SQLSTATEs as
> `SQLExecDirect` and leave the statement unchanged.

with

> The `ExecuteRequest { connection_id, statement_id, max_rows: PAGE_SIZE,
> parameters }` re-runs the prepared query with the current APD bindings (empty
> when nothing is bound); the host enforces the same fewer-bound-than-markers
> `SQL_ERROR`/`07002` rule before the request, counting markers in the stored
> prepared query, and the host conversion errors are the same SQLSTATEs as
> `SQLExecDirect` and leave the statement unchanged.

## Apply step 3 — `wire-protocol.md` parameter sentence

In `.claude/rules/wire-protocol.md`, in the envelope bullet, replace

> The host snapshots the APD at execution and omits unbound numbers; a sidecar
> that counts markers may reject a count mismatch with `07002`.

with

> The host snapshots the APD at execution and omits unbound numbers; the host
> rejects a fewer-bound-than-markers count mismatch with `07002` before the
> request (every distinct APD parameter number counts, including
> data-at-execution and output-only bindings), and a sidecar that counts
> markers may reject the remaining ordering or greater-than count mismatches
> with `07002`.
