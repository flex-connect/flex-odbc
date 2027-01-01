# Architecture decision records

Each ADR is `NNNN-<slug>.md`; numbers are never reused. The process rule is
`.claude/rules/adr-process.md`; the grill procedure is
`.claude/skills/adr-grill/SKILL.md`.

## Conventions

- **Status** is owner-set: `Proposed` until the owner approves it, then
  `Accepted`. A changed decision is a new ADR that supersedes the old one.
- **Implementation** records the code state, not the decision state.
- **Grill notes** live in [`grill-notes/`](./grill-notes/); a group file
  `NNNN-MMMM-grill-notes.md` covers a range of ADRs.
- **Companion notes** live in [`notes/`](./notes/); non-decision material
  (implementation status, staged slices, effect lists, follow-ups, migration,
  roadmap amendment, tests and documentation) is extracted there, and the ADR
  keeps a pointer heading. The ADR is the decision record.
- Decisions D1–D21 are in [ADR 0045](./0045-development-decisions.md).
- Checks: `scripts/check-adr-grill.ps1 -BaselineRef origin/main` and
  `scripts/check-adr-status.ps1`.
- 17 ADRs are `Proposed` with `Implementation: implemented` (0023, 0024, 0025,
  0026, 0027, 0028, 0030, 0031, 0032, 0033, 0034, 0036, 0037, 0039, 0040, 0043,
  0044); owner approval is the only missing piece.

## Index

| # | Title | Status | Date | Implementation |
|---|---|---|---|---|
| [0001](./0001-sidecar-per-environment.md) | One sidecar per environment, versioned envelope | Accepted (part superseded by ADR 0007) | 2026-11-30 | implemented |
| [0002](./0002-ipc-concurrency-cancellation.md) | IPC concurrency, timeouts, and cancellation | Accepted (part superseded by ADR 0007) | 2026-11-30 | partial |
| [0003](./0003-odbc-object-model.md) | ODBC object model, descriptors, and the host query pipeline | Accepted | 2026-12-02 | implemented |
| [0004](./0004-parameter-values-on-the-wire.md) | Parameter values on execute requests | Accepted | 2026-12-03 | implemented |
| [0005](./0005-dsn-setup-dialog.md) | Setup dialog and SQLDriverConnect prompting | Accepted | 2026-12-05 | implemented |
| [0006](./0006-descriptor-field-api.md) | Descriptor field API, tranche 1 — SQLGetDescField and implicit descriptor handles | Accepted | 2026-12-05 | implemented |
| [0007](./0007-grpc-transport.md) | gRPC/remote transport — selection, framing contract, and session fate | Accepted | 2026-12-07 | partial |
| [0008](./0008-grpc-auth.md) | gRPC authentication material and configuration shape | Accepted | 2026-12-07 | partial |
| [0009](./0009-data-source-auth.md) | Data-source authentication | Accepted | 2026-12-07 | implemented |
| [0010](./0010-scroll-fetch.md) | Scrollable cursors, SQLFetchScroll, and SQLExtendedFetch | Accepted | 2026-12-07 | implemented |
| [0011](./0011-data-source-integrated-auth.md) | Windows integrated and certificate data-source authentication | Accepted | 2026-12-09 | implemented |
| [0012](./0012-attribute-passthrough.md) | Attribute pass-through to the sidecar | Accepted | 2026-12-11 | implemented |
| [0013](./0013-protected-credential-storage.md) | Protected credential storage and encrypted client secrets | Accepted | 2026-12-11 | implemented |
| [0014](./0014-file-dsns-savefile.md) | File DSNs, SAVEFILE, and save-password | Accepted | 2026-12-11 | implemented |
| [0015](./0015-sample-implementations-and-conformance-tiers.md) | Sample implementations and conformance tiers | Accepted | 2026-12-12 | implemented |
| [0016](./0016-performance-benchmarking.md) | Performance benchmarking | Accepted | 2026-12-12 | implemented |
| [0017](./0017-host-sql-normalization.md) | Host SQL normalization to ANSI | Accepted | 2026-12-12 | implemented |
| [0018](./0018-connection-factory-seam.md) | Sample connection seam (`ConnectionFactory` → `Connection` → `Statement`) | Accepted | 2026-12-13 | implemented |
| [0019](./0019-schema-enumeration.md) | Optional sidecar-backed database and schema enumeration | Accepted | 2026-12-14 | implemented |
| [0020](./0020-config-driver.md) | ConfigDriver install/uninstall contract for the setup DLL | Proposed | 2026-12-14 | no code |
| [0021](./0021-sidecar-launch.md) | Optional host-side sidecar launch (“auto-spin”) | Accepted | 2026-12-15 | implemented |
| [0022](./0022-sql-normalization-seam.md) | SQL normalization extension seam and sidecar opt-out | Superseded in part by ADR 0043 | 2026-12-18 | partial |
| [0023](./0023-server-sdk-router.md) | Typed server SDK router and capability-split backend traits | Proposed | 2026-12-18 | implemented |
| [0024](./0024-sidecar-client-seam.md) | Sidecar client seam and explicit handle parents | Proposed | 2026-12-18 | implemented |
| [0025](./0025-windows-installer.md) | Windows installer for the flex-odbc driver framework | Proposed | 2026-12-19 | implemented |
| [0026](./0026-type-info-request.md) | Additive sidecar type-info request and capability bit | Proposed | 2026-12-20 | implemented |
| [0027](./0027-sql-txn-capable-forwarding.md) | Forward SQL_TXN_CAPABLE through a capability-gated get_info request | Proposed | 2026-12-20 | implemented |
| [0028](./0028-hello-capability-advertisement.md) | Advertise environment-scoped SQLGetInfo capability values in the hello handshake | Proposed | 2026-12-20 | implemented |
| [0029](./0029-parameter-arrays.md) | Parameter arrays and the multi-row execute wire shape | Accepted | 2026-12-21 | implemented |
| [0030](./0030-driver-owned-call-trace-log.md) | Driver-owned ODBC call trace log | Proposed | 2026-12-21 | implemented |
| [0031](./0031-hello-capability-widening.md) | Widen the hello capability advertisement to SQL_SUBQUERIES, SQL_UNION, and SQL_KEYWORDS | Proposed | 2026-12-21 | implemented |
| [0032](./0032-sidecar-launch-stderr-diagnostics.md) | Sidecar launch stderr diagnostics | Proposed | 2026-12-20 | implemented |
| [0033](./0033-column-detail-metadata.md) | Additive column detail metadata on the result wire | Proposed | 2026-12-21 | implemented |
| [0034](./0034-multi-driver-key.md) | Per-connection driver-key resolution for multiple registered driver names | Proposed | 2026-12-21 | implemented |
| [0035](./0035-sql-diag-class-origin.md) | `SQL_DIAG_CLASS_ORIGIN` for SQLSTATE class `HY` | Accepted | 2026-12-22 | implemented |
| [0036](./0036-end-tran-forwarding.md) | `SQLEndTran` commit/rollback forwarding | Proposed | 2026-12-22 | implemented |
| [0037](./0037-sql-user-name-forwarding.md) | Forward SQL_USER_NAME through a capability-gated get_info request | Proposed | 2026-12-22 | implemented |
| [0038](./0038-connection-metadata-prefetch.md) | Connection metadata prefetch and change notifications | Proposed | 2026-12-22 | not implemented |
| [0039](./0039-driver-connect-credential-prompt.md) | SQLDriverConnect COMPLETE/COMPLETE_REQUIRED credential prompting | Proposed | 2026-12-22 | implemented |
| [0040](./0040-bulk-operations.md) | `SQLBulkOperations` and multirow `SQLSetPos` | Proposed | 2026-12-22 | implemented |
| [0041](./0041-scrollable-cursor-concurrency.md) | Scrollable cursor concurrency: keyset-driven, dynamic, and mixed cursors, row identity/version, and updatable-cursor simulation | Proposed | 2026-12-23 | not implemented |
| [0042](./0042-launch-path-parent-dacl.md) | Launch path trust: parent and ancestor directory DACLs, held handles through spawn | Accepted | 2026-12-27 | implemented |
| [0043](./0043-dialect-neutral-sql-normalizer.md) | Dialect-neutral host SQL normalizer | Proposed | 2026-12-29 | implemented |
| [0044](./0044-odbc-deadlines-only.md) | ODBC deadlines only: remove the transport backstop | Proposed | 2026-12-30 | implemented |
| [0045](./0045-development-decisions.md) | Development decisions register (D1–D21) | Proposed | 2026-12-31 | no code |
