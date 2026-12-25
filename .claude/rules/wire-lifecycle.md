---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "crates/flex-odbc-server/**"
  - "crates/flex-odbc-server/**/*"
  - "samples/**"
  - "samples/**/*"
---

## Wire lifecycle, SQL text, and samples

- Enumeration is negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_enumeration = 12` says the host can send a probe and
  `HelloResponse.supports_enumeration = 15` says the sidecar answers one. The
  host sends `enumerate = 43` (`EnumerateRequest { connection_id, scope,
  max_items }`) only when the sidecar advertised the bit, and only from the
  setup engine's explicit probe, never from the connect path, rendering, or
  save. `max_items` bounds the reply (`0` means the host default, 1,024) and
  `truncated` says more names exist; there is no paging. `EnumerateResponse
  { supported, success, sql_state, error_message, names, truncated }`
  (`enumerate = 17`) answers one scope: `supported = false` is a normal
  per-scope refusal and `success = false` is a failed attempt. Names are unique
  in case-insensitive ascending order and the host preserves that order
  (dropping exact duplicates and capping at `max_items`, setting `truncated`
  when it drops any). A sidecar that does not advertise the bit never receives
  a probe.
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
- SQL text is normalized host-side before it reaches the wire by the
  connection's `SqlDialect` profile (`tsql` default; `postgres` and `ansi`
  are registered profiles, stage-1 pass-through with no rewrites):
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/developer/sidecar-guide.md` §5b, not the application's
  original text. `HelloResponse.supports_raw_sql = 17` is the sidecar opt-out:
  when advertised, the host sends the application text unchanged (no rewrites,
  no translator) while still validating encoding (ANSI entrypoints decode
  `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post `SQL_ERROR`/`22018` on
  invalid input with no request; wide wire entrypoints convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request). Absent/false (the proto3 default) means normalized; field 12 stays
  reserved; there is no `PROTOCOL_VERSION` bump. `SQLNativeSql`/`SQLNativeSqlW`
  return the text the host would put on the wire in both modes;
  `SQLNativeSqlW` stays host-local and preserves lone surrogates. The
  `SqlDialect` driver key, with a connection-string/DSN override, selects the
  profile; an unknown value is a configuration error (`SQL_ERROR`/`IM001` on
  connect with no request). `SQLNumParams` counts `?` markers with the
  connection profile's preserved-construct rules. Normalized and raw SQL stay
  a UTF-8 `string`. For the `tsql` profile, text the normalizer does not
  recognize is forwarded unchanged; a `[` starts a bracketed identifier only
  when the immediately preceding code unit is start-of-input, whitespace, or
  one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript
  and passes through unchanged (non-T-SQL profiles treat `[` as ordinary
  text); recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64): the
  outermost 64 apply and the 65th and deeper pass through verbatim; the TOP
  rewrite is disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a
  second top-level `TOP` (and by a top-level `;`, `UNION`/`EXCEPT`/`INTERSECT`,
  `OPTION`, or `FOR`).
- A starter declares its gaps in `HelloResponse.unimplemented_functions`. The
  harness skips only a declared function whose call returns `HYC00`/`IM001`,
  never attributes a host-generated `HYC00` to a backend, and fails an
  undeclared `HYC00` even under `--allow-unsupported`. The mock and Java
  declare nothing and reject the flag (ADR 0015).
- The Rust and C# samples are CSV-backed: they read `customers.csv` and
  `orders.csv` from the directory named by `FLEX_ODBC_SAMPLE_DATA` at startup
  and fail with a stderr message and non-zero exit if it is unset, missing, or
  malformed. The Java sample ships H2 by default and loads the same CSV
  fixture to seed it.
  `test-harness` sets the variable for every sidecar it spawns. The harness
  `--queries` tier drives execute → fetch → `SQLGetData` for
  `query_baselines::query_cases()` and compares the rows with
  `expected/query-baselines.json`. The function replay (`--replay`) and the
  query tier are the golden suite: the same scenarios run against the mock in
  `test-harness/tests` and against the samples here.
