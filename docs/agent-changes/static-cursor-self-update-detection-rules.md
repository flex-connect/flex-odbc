# Static cursor self-update detection rules — applyable proposal

- Targets: `.claude/rules/odbc-cursor.md` (`SQLSetPos`),
  `.claude/rules/odbc-fetch.md` (`SQLFetchScroll`, `SQLExtendedFetch`),
  `.claude/rules/odbc-info.md` (`SQLGetInfo`),
  `.claude/rules/wire-results.md` (the positioned-updates bullet), and
  `.claude/rules/wire-protocol.md` (the `set_pos` envelope entry).
- Status: proposal for the operator (the implementation lane cannot write
  `.claude/`).
- Scope: merged Phase 9 task `static-cursor-self-update-detection`
  (`DEF-2026-12-07-static-cursors-do-not-detect-their-own-c`,
  `DEF-2026-12-08-sqlgetinfo-cursor-values-are-sql-server`,
  `DEF-2026-12-22-sqlgetinfo-ca1-bit-values`,
  `DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests`). Also amend ADR
  0010 §8's GetInfo table and ADR 0041 §7 (architect owns ADR edits).

## Apply step 1 — `SQLSetPos` bullet (`odbc-cursor.md`)

Replace the lock and validation sentences:

- `SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK` are valid locks when the sidecar
  advertised `supports_set_pos`; they are `HYC00` without it. With the
  capability, an invalid lock value (outside 0/1/2) is still `HY092`. A lock
  applies to the targeted row after the operation; `SQL_LOCK_EXCLUSIVE` marks
  it locked, `SQL_LOCK_UNLOCK` clears the lock, `SQL_LOCK_NO_CHANGE` leaves it
  unchanged; deleting a row clears its lock. A lock-only `SQL_POSITION` still
  positions the cursor and preserves row statuses; `SQL_POSITION` with
  `SQL_LOCK_NO_CHANGE` stays host-local (no wire request), while any other
  lock crosses the wire. `SQL_ADD` still requires `SQL_LOCK_NO_CHANGE`, so in
  set-pos/bulk mode a non-NO_CHANGE lock on `SQL_ADD` is `HY092` (valid lock,
  wrong operation). A deleted, out-of-range, or unfetched target with a lock
  request is `HY109` before any request.
- Validation order: `HY010` (not executed) -> `HY092` (invalid
  operation/lock) -> `24000` (no rowset) / `HY109` (forward-only) -> `HY109`
  (`RowNumber` 0 with `SQL_POSITION`) / `HYC00` (multirow without the bulk
  capability) -> `HY107` -> `HY109` (deleted/not-fetched target) -> `HY092`
  (`SQL_UPDATE`/`SQL_DELETE` at `SQL_CONCUR_READ_ONLY`) -> `HYC00`
  (`SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` or a non-`SQL_LOCK_NO_CHANGE` lock
  without `supports_set_pos`).
- Cross-page `SQL_UPDATE`: when the updated row lies beyond the buffered
  page, the host follows up with a `SQL_REFRESH` request for that row. Its
  failure mapping is: empty page `HY000`, `NoData` `HY109`, error mapped
  through the reply SQLSTATE, unexpected reply `HY000`, transport `08S01` with
  the sidecar shut down, timeout `HYT00`, cursor closed `HY010`.

## Apply step 2 — fetch bullets (`odbc-fetch.md`)

- `SQLFetchScroll` / `SQLExtendedFetch`: a static fetch reports the cursor's
  own positioned changes: `SQL_ROW_UPDATED` for a row updated by this cursor
  (current cells written into the bound buffers), `SQL_ROW_DELETED` for a row
  deleted by this cursor (data buffers untouched, `SQLGetData` on the row is
  `HY109`, counted as fetched). A conversion warning or error keeps
  `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` precedence. `SQL_ROW_ADDED` remains
  call-status only because inserted rows do not join the snapshot (ADR 0040).
  A refresh or delete overrides a redisplayed stale update status.

## Apply step 3 — `SQLGetInfo` bullet (`odbc-info.md`)

- The cursor values use standard `um/sqlext.h` constants (`SQL_CA1_LOCK_NO_CHANGE`
  0x40, `LOCK_EXCLUSIVE` 0x80, `LOCK_UNLOCK` 0x100, `POS_POSITION` 0x200,
  `POS_UPDATE` 0x400, `POS_DELETE` 0x800, `POS_REFRESH` 0x1000; `SQL_CA2_CRC_EXACT`
  0x2000, `CRC_APPROXIMATE` 0x4000) replacing the non-standard host values.
- `SQL_STATIC_SENSITIVITY` is `SQL_SS_UPDATES | SQL_SS_DELETIONS` (`0x6`) when
  `supports_static_cursor` and `supports_set_pos` are advertised, else 0.
  `SQL_ROW_UPDATES` is `"Y"` under the same condition, else `"N"`.
- `SQL_STATIC_CURSOR_ATTRIBUTES1` adds `SQL_CA1_LOCK_EXCLUSIVE |
  SQL_CA1_LOCK_UNLOCK` under the same condition (set-pos static A1 `0x1FCF`,
  A2 `0x28E3` with `SQL_CA2_SENSITIVITY_UPDATES | SQL_CA2_SENSITIVITY_DELETIONS`).
  Default static A1 is `0x20F`, A2 `0x2881`; bulk A1 `0xF1FCF`, A2 `0x28E3`;
  bulk read-only `0x8020F` / `0x2881`; forward-only A1 `0x1`, A2 `0x881`.

## Apply step 4 — wire bullet (`wire-results.md`)

In `- Positioned updates are capability-gated...`, replace "`SQL_POSITION`
never crosses the wire" with: `SQL_POSITION` stays host-local for
`SQL_LOCK_NO_CHANGE`; a `SQL_POSITION` with `SQL_LOCK_EXCLUSIVE` or
`SQL_LOCK_UNLOCK` crosses the wire when `supports_set_pos` is advertised so
the sidecar records the lock. The reply is the existing `OperationResponse`;
a lock-only position carries no changed cell and the sidecar replies with a
success `OperationResponse` whose page is ignored (the host preserves row
statuses). The sidecar tracks per-row lock state in its static snapshot;
delete clears the lock, and a fresh snapshot after close/re-execute resets
locks.

## Apply step 5 — `set_pos` envelope entry (`wire-protocol.md`)

In the `set_pos` entry of the envelope list (`.claude/rules/wire-protocol.md:44-46`),
replace the parenthetical `(only when the sidecar advertised
`supports_set_pos`; `SQL_POSITION` never crosses the wire)` with `(only when
the sidecar advertised `supports_set_pos`; a plain `SQL_POSITION` with
`SQL_LOCK_NO_CHANGE` stays host-local, while a lock-changing `SQL_POSITION`
with `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` crosses as
`SET_POS_OPERATION_POSITION`)`.

ADR 0010 §13's **Wire** bullet (`docs/adr/0010-scroll-fetch.md:663`) carries
the same stale "`SQL_POSITION` never crosses the wire" sentence; the
architect-owned ADR amendment should state the same lock-changing distinction.
