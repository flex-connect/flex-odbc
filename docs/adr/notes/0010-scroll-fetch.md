# ADR 0010 notes — Scrollable cursors, SQLFetchScroll, and SQLExtendedFetch

Companion notes for [ADR 0010](../0010-scroll-fetch.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 11. Roadmap amendment

`docs/archive/roadmap.md` changes:

- The "Explicitly out of scope / future" bullet keeps `SQLBulkOperations`
  deferred; `SQLSetPos` lands with decision 13. Scrollable fetch
  (`SQLFetchScroll`, `SQLExtendedFetch`) moves to Phase 9. Bookmarks moved from
  out of scope to decision 12 (task `9-cursor-bookmarks`).
- The ledger gains a Phase 9 row pointing at this ADR and the queued slices.
- `docs/developer/odbc-support.md` records `SQLFetchScroll` and `SQLExtendedFetch` as
  designed but not yet exported, and notes that `SQLFetch` stays the
  forward-only default.
- `README.md` links this ADR from the documentation list.

## Implementation status

- **Design accepted (this ADR).**
- **Landed:**
  - `9-scroll-fetch-spec` froze `docs/test-specs/phase-9/sql-fetch-scroll.md`
    and `docs/test-specs/phase-9/sql-extended-fetch.md` with verbatim Reference
    digests, the orientation matrix, rowset/status semantics, and SQLSTATEs.
  - `9-scroll-cursor-wire` added the proto fields, the Rust codec, the host
    cursor state, the mock, and all three samples, including capability
    negotiation and conformance coverage for `start_row`/`row_count`. The
    static snapshot applies to query and catalog result sets; forward-only
    results keep the sequential page model. `SQLFetch` on a static cursor
    requests the next absolute page.
- **Landed, in order:**
  - `9-sql-fetch-scroll` exports `SQLFetchScroll`, wires the cursor
    attributes and `SQLGetInfo` values, updates the export table and
    `docs/developer/odbc-support.md`, and adds ABI/conformance tests.
  - `9-sql-extended-fetch` exports `SQLExtendedFetch` with the 2.x output
    buffers and error quirks, updates the export table, and adds tests.
- **Bookmarks (decision 12), task `9-cursor-bookmarks`:** landed the bookmark
  hello capability, `Row.bookmark`, `FetchRequest.bookmark`/
  `bookmark_offset`, host-owned `SQL_ATTR_USE_BOOKMARKS`/
  `SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQLBindCol(0)`/`SQLGetData(0)`,
  `SQL_FETCH_BOOKMARK` in both fetch entrypoints, the `SQLGetInfo` bookmark
  bits, and the mock/sample support. A host-local catalog result set
  (`SQLGetTypeInfo`) carries its 1-based row positions as bookmarks and
  resolves a bookmark fetch from its buffered page without a request. The
  fixed-bookmark and 2.x success paths that SQLSRV32 cannot capture are
  covered host-only in `test-harness/tests/statement_bookmarks.rs`.
- **Bookmark descriptor record (decision 14), task
  `9-bookmark-descriptor-record`:** column 0 in the IRD and record 0 in an
  implicit or explicitly allocated application descriptor are implemented
  host-locally for `SQLDescribeCol`, `SQLColAttribute`,
  `SQLGetDescField`/`SQLGetDescRec`, and `SQLSetDescField`/`SQLSetDescRec`;
  no wire change. The frozen shape and the host-only coverage are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- **Later fix (supersedes the deferred note in decisions 4 and 5):**
  `2-sql-fetch-executed-no-result` resolves the `SQLFetch` `HY010`/`24000`
  conflation. `SQLFetch` now reports `SQL_ERROR`/`24000` for an executed
  statement with no result set and keeps `HY010` for a never-executed or
  prepared-not-executed statement, matching the reference's rows.
- **Deferred:** see decision 10 and `docs/tracking/items/`.
