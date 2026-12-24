# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-21

The supported build is 64-bit Windows (MSVC). The protobuf contract and the
exported ODBC surface can still change before 1.0. Security fixes for 0.1.x
are made on `main`.

This release is a development baseline. It adds the Windows installer, the
tag-triggered release workflow, the developer bundle, and host-spawned sidecar
launch mode, and extends the v1 wire protocol additively. The exported ODBC
surface is unchanged (92 entrypoints). Transactions remain autocommit-only;
bulk operations, `SQLBrowseConnect`, and asynchronous execution are outside
0.1.1. The entrypoint matrix is
[docs/developer/odbc-support.md](docs/developer/odbc-support.md).

### Added

- Windows installer (`flex-odbc-<version>-x64.msi`) built with WiX: a guided
  configuration UI (local launch mode by default, remote mode optional),
  driver registration under `HKLM\SOFTWARE\ODBC\ODBCINST.INI`, major-upgrade
  and uninstall cleanup, and a CI smoke test. The MSI is unsigned unless the
  operator configures the signing secrets.
- Release workflow `.github/workflows/release.yml`: a `v<version>` tag builds
  the release DLLs, the MSI, and the developer bundle from the same commit,
  runs the installer and bundle tests, and publishes four assets with
  `.sha256` files. `workflow_dispatch` is a dry run that uploads the
  `flex-odbc-release` artifact without creating a release.
- Developer bundle (`flex-odbc-<version>-dev-x64.zip`): a prebuilt, no-MSI
  environment with the debug host DLL (`flex_odbc_debug.dll`, the
  `test-trust-roots` build), the debug setup DLL
  (`flex_odbc_setup_debug.dll`) and `config/setup-schema.json`, the
  conformance harness and mock sidecar, the Driver Manager call tracer
  (`flex_odbc_dm_proxy.dll`), the sanitized fixtures, the protocol
  definitions, the sidecar guide, the dm-proxy guide, and Java/C#/Rust
  `samples/` reference source. No release driver/setup DLLs, no registration
  scripts, no crates or workspace manifest, and no project/build files are
  shipped.
- Host-spawned sidecar launch mode (ADR 0021): the driver starts the sidecar
  executable, passes launch material over an inherited stdin channel, mints a
  per-launch token and ephemeral pinned certificate, chooses a random loopback
  port, hides the child console window, stops the sidecar after an idle period
  with no connected connection, and reports the child's exit code and stderr
  tail when readiness fails. `build-sdk.ps1 -Register` registers a driver key
  in launch mode; an optional Authenticode signature or SHA-256 pin can be
  required for the launch executable.
- SQL normalization seam (ADR 0022 stage 1): a `Rewrite`/`Normalizer` seam
  with a `SqlDialect` key (`tsql` default, `postgres`, `ansi`), the existing
  T-SQL profile kept byte-identical, and a sidecar `supports_raw_sql` opt-out
  that receives the application's SQL verbatim. The ANSI/ODBC profile trims
  ODBC escape sequences to ANSI forms and applies no T-SQL rewrites.
- Backend-owned `SQLGetTypeInfo` catalog through the capability-gated
  `get_type_info` request (ADR 0026 Slice 1), with the host-local catalog as
  the fallback when the sidecar does not advertise `supports_type_info`.
- Sidecar hello capability advertisement for environment-scoped `SQLGetInfo`
  values (ADR 0028 Slice 1), and capability-gated forwarding of
  `SQL_TXN_CAPABLE` through `get_info` (ADR 0027 Slice 1).
- Additive column detail metadata on the result wire (ADR 0033): a sidecar
  can supply type name, local type name, base catalog/schema/table/column
  names, and column attributes; absent fields keep the host-derived defaults.
- `SQLGetFunctions` reports functions the sidecar lists in
  `HelloResponse.unimplemented_functions` as `SQL_FALSE`.
- `SQLBindParameter` accepts the ODBC 3.8 streamed parameter kinds (binding
  them; the streaming slice remains `HYC00` at execute), interval C-source
  conversion, character-to-binary input conversion, `SQL_C_GUID` and
  `SQL_C_NUMERIC` C-struct input, and the ODBC 2.x numeric C identifiers.
- `SQLGetData` reads the positioned row of a scrollable block rowset and
  advertises `SQL_GD_BLOCK`; `SQLSetPos(SQL_POSITION)` positions the cursor
  within the rowset without moving the rowset start.
- `flex-odbc-dm-proxy` (`flex_odbc_dm_proxy.dll`), a Driver Manager call
  tracer for diagnosing DM-only failures (`tools/dm-proxy/`).

### Changed

- Wire protocol v1 remains at `PROTOCOL_VERSION` 1; the delta since 0.1.0 is
  additive across seven proto files (one new, `diagnostic.proto`; +136/-1
  lines). New fields and messages: multi-record `Diagnostic` replies on
  operation, attribute, auth, cancel, describe-param, and info responses; a
  page byte budget (`max_bytes`) on execute, fetch, more-results, type-info,
  and catalog requests; `DecimalValue.unscaled_be` for wide decimals;
  `GetTypeInfoRequest`; `ColumnDetail`; `GetInfoValue` and the new
  `HelloRequest`/`HelloResponse` capability bits; and OAuth2 provider
  configuration fields (`default_flow`, `client_auth`, `redirect_uri`,
  `http_timeout_ms`, `interactive_timeout_ms`, `OAUTH2_FLOW_DEVICE_CODE`,
  `OAuth2ClientAuth`). Existing fields keep their meaning; a sidecar that
  omits the new fields keeps the 0.1.0 behavior.
- The result page size is raised from 100 to 500 rows; the host caches
  encoded values across chunked `SQLGetData` calls and caches `SQLGetInfo`
  replies.
- The OAuth2 provider configuration is sidecar-authoritative; OAuth2
  redirects are loopback-only, and custom-scheme redirect support and the
  `flex-odbc-oauth-callback` helper crate are removed.
- The workspace MSRV is Rust 1.100.1.
- The statement state machine follows ODBC Appendix B more closely, and the
  host crate is split into domain modules with a curated public surface.

### Fixed

- `SQLDriverConnect` accepts a negative `BufferLength` (`SQL_NTS`) as no
  output buffer, matching ODBC Test.
- `SQLFetch`/`SQLExtendedFetch` set the fetch-family diagnostics on a failed
  call; `SQLFetch` leaves the separate octet-length buffer unmodified on NULL
  data.
- `SQLFreeStmt(SQL_UNBIND)` keeps the bookmark record; `SQLBindCol` keeps an
  indicator-only binding when `TargetValuePtr` is null.
- `SQLSetDescField` rejects a concise datetime/interval type write with
  `HY021`, re-derives the concise type on a datetime/interval code write, and
  clears `DATA_PTR` when a type is set after it.
- `SQLSetConnectAttr` gates on a statement in `SQL_NEED_DATA`.
- `SQLExecDirect`/`SQLPrepare` raise the statement-text cap and report
  `HY000`/`42000` over it.
- `SQLBindParameter` validates `DecimalDigits` for the ODBC 2.x
  time/timestamp types and reports `ColumnSize`/`DecimalDigits` as IPD
  `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION`.
- `SQLGetData` refuses exact numeric to interval C targets with `HYC00`.
- Conversion diagnostics no longer echo the source value; `SQLBindParameter`
  redacts the bound value from conversion diagnostics.
- Sidecar launch surfaces the child's exit code and stderr tail when
  readiness fails.

### Security

- OAuth token, device-response, Basic-header, and consent-code buffers are
  zeroized; the DPAPI token-store entry read is capped; the device-code
  prompt thread is dismissed on drop.
- Data-at-execution accumulation is bounded by the 64 MiB request cap; the
  descriptor record index is capped at `SQLSMALLINT::MAX`; the rowset size is
  validated before the fetch status-array allocation; server connections,
  streams, and sessions are bounded.
- SQL rewrite safety checks depth, brackets, encoding, and `TOP`; FFI/ABI
  safety adds setup panic containment and export-surface checks.
- Report a vulnerability in private at
  <https://github.com/flex-connect/flex-odbc/security/advisories/new>.
  [SECURITY.md](SECURITY.md) describes what to include.

### Proposed ADRs

ADRs 0022, 0023, 0024, 0025, 0026, 0027, 0028, 0029, 0031, 0032, and 0033
remain `Proposed` pending owner acceptance. Slices of 0022 (stage 1 seam and
ANSI profile), 0025 (installer and release workflow), 0026 (Slice 1), 0027
(Slice 1), 0028 (Slice 1), 0032 (launch stderr diagnostics), and 0033 (column
detail metadata) are implemented in 0.1.1; 0023 (typed server SDK router),
0024 (sidecar client seam), 0029 (parameter arrays), and 0031 (hello
capability widening) are not implemented.

### Known issues

- The MSI is unsigned unless the operator configures `SIGNING_PFX_BASE64`.
- No GitHub release exists for v0.1.0 (the tag exists); 0.1.1 is the first
  published GitHub release.
- Transactions are autocommit-only; bulk operations, `SQLBrowseConnect`, and
  asynchronous execution are not implemented.
- The session-lifetime `authorization: Bearer` metadata copy in
  `sdk/src/ipc/grpc.rs` (`Shared.token`) is not wiped on drop because tonic
  0.14.11's `AsciiMetadataValue` has no `Zeroize` implementation; the source
  `String` is zeroized and `set_sensitive(true)` is set. Tracked upstream at
  <https://github.com/grpc/grpc-rust/issues/3170>; revisit when tonic adds
  `Zeroize`.
- Open deferred items are tracked in
  [docs/deferred/open.md](docs/deferred/open.md).

## [0.1.0] - 2026-12-15

The supported build is 64-bit Windows (MSVC). The protobuf contract and the
exported ODBC surface can still change before 1.0. Security fixes for 0.1.x
are made on `main`.

This version is an ODBC driver host. A sidecar process implements the database.
Transactions are autocommit-only; bulk operations, `SQLBrowseConnect`, and
asynchronous execution are outside 0.1.0.
The entrypoint matrix is [docs/developer/odbc-support.md](docs/developer/odbc-support.md).

### Added

- `flex_odbc.dll`, a Rust library that exports the ODBC C ABI and forwards
  database work to one sidecar per environment. Handles are opaque tokens. A
  panic at the FFI boundary is returned as `SQL_ERROR` / `HY000`.
- An ODBC 3.5 conformance target. `SQL_ATTR_ODBC_VERSION` accepts
  `SQL_OV_ODBC2` and `SQL_OV_ODBC3`. The DLL exports 92 entrypoints, including
  connection lifecycle, diagnostics, direct and prepared execution,
  forward-only and scrollable fetch (`SQLFetch`, `SQLFetchScroll`,
  `SQLExtendedFetch`), multiple result sets (`SQLMoreResults`), `SQLGetData`
  conversion, catalog functions, descriptors, statement and connection
  attributes, row-wise and array binding, and 30 wide `SQL...W` forms.
  `SQLBindParameter` accepts input parameters. `SQLEndTran` accepts commit
  and rollback while the connection remains in autocommit.
- A version-1 protobuf contract in `proto/*.proto`. The host is a TLS gRPC
  client. Each call is the `Request` / `Response` envelope on the unary
  `Sidecar.Call` method. Server trust comes from the Windows system store. A
  loopback endpoint uses a client certificate or a bearer-token file. A remote
  endpoint uses a client certificate. Configuration comes from the
  `ODBCINST.INI` driver key: `ProtocolType=protobuf`,
  `TransportEndpoint=https://host[:port]`, optional TLS material,
  `TransportTokenFile`, and `TransportIdleTimeoutMs`.
- Deadlines from `SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_QUERY_TIMEOUT`, and
  `SQL_ATTR_CONNECTION_TIMEOUT`. A missed deadline cancels that call and keeps
  the session. `SQLCancel` and `SQLCancelHandle` run when the sidecar
  advertises cancel support. With no request in flight and no connected
  connection, the channel closes after `TransportIdleTimeoutMs` (five minutes
  when the value is absent; `0` leaves the channel up) and the next call
  reopens it. The host keeps the attributes its cursor, binding, and deadline
  machinery needs, and forwards every other statement and connection attribute
  to the sidecar by ODBC identifier and value.
- Data-source authentication on the host, separate from the transport.
  Connection strings select anonymous, Basic, UID-only, bearer, API key, or
  OAuth2 (authorization code with PKCE, device code, client credentials, and
  OpenID Connect discovery). Diagnostics name the key and omit the secret.
  Refresh-token cache entries on Windows are protected with DPAPI.
- `flex_odbc_setup.dll`, with `ConfigDSN` and `ConfigDSNW`, and the
  schema-driven DSN dialog in `config/setup-schema.json`.
- Sample sidecars in Rust, C#, and Java that speak protocol v1. Each has a
  CSV backend for the bundled customer and order tables. The C# sample can
  also open another ODBC data source. The three server SDKs can install an
  authorization policy. A denial is SQLSTATE `42000`. With no policy
  installed, the server allows the request.
- A conformance harness, a mock sidecar, ABI tests that load the DLL, SQL
  Server baseline capture, a Driver Manager trace replayer, and a query tier
  that compares sample rows with those baselines. The lifecycle, replay, and
  query tiers also run against the C# and Java sample servers. A Power BI
  Import fixture is included, and the driver has been validated with the
  Microsoft Power BI connector.
- GitHub Actions checks: formatting, Clippy, the Windows build and tests,
  `cargo deny` for advisories, licenses, and sources, CodeQL for Rust,
  OpenSSF Scorecard, Dependabot, and a weekly fuzz run of the protobuf
  envelope and the configuration parsers.

### Security

- Report a vulnerability in private at
  <https://github.com/flex-connect/flex-odbc/security/advisories/new>.
  [SECURITY.md](SECURITY.md) describes what to include. The driver uses TLS
  for every sidecar connection. CI rejects known-vulnerable dependencies and
  checks licenses and crate sources.

[Unreleased]: https://github.com/flex-connect/flex-odbc/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/flex-connect/flex-odbc/releases/tag/v0.1.1
[0.1.0]: https://github.com/flex-connect/flex-odbc/tree/v0.1.0
