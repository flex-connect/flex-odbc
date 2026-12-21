# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

[Unreleased]: https://github.com/flex-connect/flex-odbc/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/flex-connect/flex-odbc/releases/tag/v0.1.0
