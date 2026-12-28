---
id: DEF-2026-12-06-explicit-driver-with-dsn-reference-says
kind: def
state: resolved
status_text: resolved
title: Explicit DRIVER with DSN: reference says no system-information lookup
date: 2026-12-06
track: tooling
order: 276
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-dsn-resolution`
- Observed: `setup_engine::dsn::complete_connection_string` merges the DSN entry even
  when the application supplies an explicit `DRIVER`, with the explicit
  `DRIVER` winning. The SQLDriverConnect reference's Driver Guidelines say:
  "If the connection string contains the DRIVER keyword, the driver cannot
  retrieve information about the data source from the system information."
- Expected: ADR 0005 §6 asks the host to resolve and merge `DSN=` at connect,
  and §9 says a connection uses "the `DRIVER` keyword or the resolved DSN's
  `Driver=` value"; the phase-6 spec freezes explicit values winning and the
  DSN filling the gaps.
- Resolved: `6-setup-explicit-driver-dsn` (queue decision). The driver-side
  Driver Guidelines govern. A `DRIVER` keyword present in the application
  connection string (ASCII case-insensitive, any position relative to `DSN`)
  suppresses the ODBC.INI lookup entirely: no DSN values merge, no DSN-driven
  prefill, and the raw input is forwarded and echoed unchanged. A
  schema-required value supplied only by the DSN is missing. `SQLConnect` has
  no `DRIVER` keyword and keeps merging. The reference's Comments line "If the
  DSN and DRIVER keywords are included in the same connection string, the
  Driver Manager and the driver use whichever keyword appears first" is in
  tension with the Driver Guidelines; the fixture records the tension and
  follows the Driver Guidelines. Not captured (not headlessly observable);
  host tests are frozen in `docs/test-specs/phase-6/connect-dsn-resolution.md`
  §G-§H.
