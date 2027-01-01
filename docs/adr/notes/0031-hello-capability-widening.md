# ADR 0031 notes — Widen the hello capability advertisement to SQL_SUBQUERIES, SQL_UNION, and SQL_KEYWORDS

Companion notes for [ADR 0031](../0031-hello-capability-widening.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 5. Mock, tests, and docs impact

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/handlers/info.rs`):
  - `GET_INFO_FIXTURE` grows from 61 to 64 entries: `("SQL_KEYWORDS", 89,
    GetInfoFixtureFormat::Text)`, `("SQL_SUBQUERIES", 95,
    GetInfoFixtureFormat::Integer)`, `("SQL_UNION", 96,
    GetInfoFixtureFormat::Integer)`.
  - `MOCK_SIDECAR_GET_INFO_VALUES` keeps its comma-separated
    `<InfoTypeName>=<payload>` grammar; `SQL_SUBQUERIES`/`SQL_UNION` use the
    existing `Integer` decimal payload (0-4294967295). A comma-free
    `SQL_KEYWORDS` value (for example `SELECT`) is expressible there; a
    comma-containing keyword list is not, because the grammar splits on
    commas. Add a dedicated `MOCK_SIDECAR_GET_INFO_KEYWORDS=<text>` variable
    whose value is the literal keyword list (commas allowed), emitted as
    `GetInfoValue { info_type: 89, text: <value> }` when set (including the
    empty string). The mock reads it with `std::env::var` directly, not the
    `env_var` helper (`test-harness/src/bin/mock_sidecar/mod.rs:1852-1854`),
    which filters empty values, so an empty value is distinguishable from
    unset. If both variables supply `SQL_KEYWORDS`, the mock emits two entries
    for id 89 and the host's existing duplicate-id rule treats it as
    malformed-as-absent (no new mock check). The variable joins the removal
    list in `SidecarConfig::with_config` (`test-harness/src/lib.rs:186-188`),
    which grows from three to four fixed names. No `flex-odbc-test-support`
    change.
  - `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED` gains `long-keywords` (8193 bytes
    of `SQL_KEYWORDS` text; malformed-as-absent, host default empty string
    applies), `integer-out-of-width` (4294967296 for `SQL_SUBQUERIES`;
    malformed-as-absent, host default 0 applies), `keywords-number` (89 with
    the `Number` variant), `subqueries-text` (95 with the `Text` variant), and
    `union-text` (96 with the `Text` variant). The existing `wrong-variant`
    case is InfoType 88 (`SQL_GROUP_BY`) with `Text` and does not cover
    89/95/96; the existing `long-text` (129 bytes for `SQL_CATALOG_TERM`)
    still covers the 128-byte cap for the other `Text` ids.
  - The mock's hello handler, response bit, and `get_info` dispatch are
    unchanged; the mock advertises the three ids only through the fixture
    variables.
- **Tests (implementation follow-up):**
  - Host unit tests (`sdk/src/odbc/info.rs`): the advertisable set is 64 ids
    (the 61 plus 89, 95, 96; the 4 excluded capability ids and the
    identity/ABI/cursor/forwarded/H2-owned ids rejected);
    `SQL_SUBQUERIES`/`SQL_UNION` accept `Number` 0, 31/3, 4294967295 and
    reject 4294967296 and `Text`; `SQL_KEYWORDS` accepts `Text` `""` and a
    comma-separated list of 8192 bytes and rejects 8193 bytes and `Number`; the
    128-byte cap still rejects 129 bytes for `SQL_CATALOG_TERM`; precedence
    (override beats advertisement; advertisement beats built-in default
    0/0/empty; malformed advertisement falls through to the built-in default);
    `is_host_owned` true for 89/95/96; `INFO_OVERRIDE_NAMES` is 80 spellings /
    75 distinct ids and parses the three new names; a never-connected DBC
    returns the advertised value (or built-in default) for the three ids and
    `08003` after disconnect. The existing count assertions are updated:
    `host_owned.len()` 71 -> 74 (`info.rs:1386`), `capability.len()` 65 -> 68
    (`:1517`), `advertisable.len()` 61 -> 64 (`:1518`), and `expected.len()`
    65 -> 68 in `capability_values_replace_the_inapplicable_default` (`:1131`,
    plus the three new capability rows).
  - SDK conformance (`test-harness/tests/connection_get_info.rs`): advertised
    `SQL_SUBQUERIES=31`, `SQL_UNION=3`, `SQL_KEYWORDS=SELECT,FROM,WHERE` are
    returned; an empty `MOCK_SIDECAR_GET_INFO_KEYWORDS` advertises the empty
    string; `SqlGetInfo.SQL_SUBQUERIES=1` beats the advertised 31;
    `SqlGetInfo.SQL_KEYWORDS=...` beats the advertised list; `long-keywords`,
    `integer-out-of-width`, `keywords-number`, `subqueries-text`, and
    `union-text` are ignored with the host defaults (empty string / 0) and
    `SQL_SUCCESS`; `SQLGetInfoW` returns UTF-16LE text for `SQL_KEYWORDS` and
    4-byte numeric for 95/96; a never-connected DBC returns the advertised
    values; `08003` after disconnect.
  - ABI (`sdk/abi-tests/tests/connect.rs`): an advertised value and the
    override-over-advertisement precedence for the three ids at the C ABI (via
    `DriverConfigFixture::set`).
  - Proto: no change; the existing wire pins and schema compatibility guard are
    unchanged.
  - Baseline: no scenario, capture, `REQUIRED_SCENARIOS`, or
    `test-data/expected` change; the advertised values are host/sidecar
    contract values, not SQL Server captures.
- **Docs (implementation follow-up):** `docs/developer/sidecar-guide.md` §5
  (advertisable set 61 -> 64; `SQL_KEYWORDS` 8192-byte cap; the three ids) and
  §6 (hello table unchanged); `docs/developer/conformance-matrix.md`
  (SQLGetInfo row: 64 advertisable ids, `SQL_KEYWORDS` cap); `BUILD.md`
  §`SQLGetInfo` overrides (the three new override names and
  `SQL_TXN_CAPABLE`); `sdk/src/odbc/info.rs` doc comments. No wire-protocol
  rule change (the wire is unchanged); no `docs/tracking/items/` or archive
  edit in this task (lane 2 owns them).

## 6. Staged implementation slices

- **Slice 0 — this task (docs only).** ADR 0031, its grill notes, and the
  phase-4 spec revision (the fixture commit lands before the ADR commit; the
  amended sections are marked "effective with Slice 1 (ADR 0031)"). The spec
  revision amends every section listed in Amends: the 61-id set, the 128-byte
  cap, the 95/96 stay-at-0 rule, the override table counts, the mock fixture
  table and malformed cases, the test plan, and "Conflicts / pending" (the
  95/96 Entry implication and the host-owned pre-connect deviation extension).
  No proto, SDK, mock, sample, server-crate, or baseline change.
- **Slice 1 — implementation follow-up (one task and PR).**
  `sdk/src/odbc/info.rs` (the three `capability_value` entries with
  inapplicable defaults, the three `INFO_OVERRIDE_NAMES` entries, the
  per-InfoType text cap, the advertisable set 64, the doc comments),
  `sdk/src/odbc/mod.rs` (the `SQL_KEYWORDS`/`SQL_SUBQUERIES`/`SQL_UNION`
  constants), the mock (`GET_INFO_FIXTURE` 64 entries,
  `MOCK_SIDECAR_GET_INFO_KEYWORDS`, the five new malformed cases, the
  `with_config` removal list), the tests above, and the docs
  (`sidecar-guide.md`, `conformance-matrix.md`, `BUILD.md`). No proto change,
  no wire change, no sample change, no server-crate change, no baseline change.
- **Slice 2 — sample and real-sidecar adoption (later).** Real sidecars and
  samples advertise `SQL_SUBQUERIES`, `SQL_UNION`, and `SQL_KEYWORDS` where
  their backend verifies them (for example the Java H2 sample's subquery/UNION
  support and keyword list).

## Follow-ups

- The owner approves this ADR and moves Status to `Accepted`; any grill
  challenge left `open` is reported with its owner question.
- The Slice 1 implementation task is queued separately; it is not part of this
  docs-only task. It includes the doc-comment fix in `sdk/src/odbc/info.rs`
  and `BUILD.md`.
- The H2 transaction-policy ADR (CMP002-autocommit-endtran-txn-capable) still owns `SQL_SQL_CONFORMANCE`,
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72), and the
  final transaction capability shape; it may also decide the host built-in
  defaults for `SQL_SUBQUERIES`/`SQL_UNION` under the SQL-92 Entry claim.
- A later widening ADR may add the remaining named candidates
  (`SQL_PROCEDURES` 21, `SQL_CONCAT_NULL_BEHAVIOR` 22, `SQL_BATCH_SUPPORT` 121,
  `SQL_ASYNC_MODE` 10021, `SQL_DESCRIBE_PARAMETER` 10002) without a wire change.
