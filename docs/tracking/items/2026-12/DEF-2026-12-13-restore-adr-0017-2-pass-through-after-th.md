---
id: DEF-2026-12-13-restore-adr-0017-2-pass-through-after-th
kind: def
state: resolved
status_text: resolved (2026-12-15, task `0-restore-passthrough`)
title: Restore ADR 0017 §2 pass-through after the normalized-SQL epic
date: 2026-12-13
track: docs
order: 112
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-drop-normalized-capability`
- Observed: normalization is now unconditional, and ADR 0017 §2 has the host
  forward every construct it does not recognize byte for byte. Task
  `0-host-reject-vendor-syntax` adds the interim host-side rejection (`HYC00`)
  for recognized T-SQL-only constructs so no recognized T-SQL reaches a sidecar
  while the epic is in flight: statement-initial `SET` directives, standalone
  `GO`, `#`/`##` temp tables, `0x` literals, `uniqueidentifier`, non-plain
  `TOP`, and `ISNULL`/`GETDATE` calls.
- Coverage cost of the interim: 26 flex/portable captured scenarios whose
  statements use those constructs cannot replay through the host; 25 are newly
  listed in `PENDING_REPLAY`, and `get_data_default_guid_deviation` was already
  pending for its capture deviation (non-query metadata and row-count scenarios
  that use
  `set nocount on`, binary/GUID `SQLGetData`/`SQLBindCol` scenarios that use
  `0x`/`uniqueidentifier`, and temp-table row-count DML). The mock's binary and
  GUID replay catalog entries are removed with them. That coverage returns when
  the rejection is deleted; it is not re-captured in the interim.
- Expected: once the normalized-SQL epic completes and every sidecar handles
  the normalized subset, delete the interim rejection and restore the §2
  pass-through: unrecognized or unsupported constructs are forwarded, and the
  sidecar owns its target-dialect handling or rejection. The goal is that no
  construct is ever rejected on the basis of a partial T-SQL recognizer.
- Needed: the epic end (`0-host-reject-vendor-syntax` landed and the catalog
  consumers stable). Not queued separately; tracked by this entry.
- Resolved (2026-12-15, task `0-restore-passthrough`): the interim rejection is
  deleted from the normalizer, the six FFI call sites, and `SQLNativeSql`; the
  normalizer is infallible and forwards every construct it does not rewrite.
  The rejection goldens and the 25 `PENDING_REPLAY` entries are removed, and the
  mock's binary and GUID replay catalog entries are restored. The formerly
  excluded scenarios are re-captured in ANSI where an ANSI form exists, and the
  ODBC-only constructs with no ANSI form are dropped and covered by unit and
  mock wire pass-through tests (ODBC-only corpus rule).
