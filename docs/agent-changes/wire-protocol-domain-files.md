# wire-protocol domain-file list — applyable proposal

- Target: `.claude/rules/wire-protocol.md:170-175`
- Status: open (operator-applied).
- Finding: V6 in `docs/wire/agreed-findings.md`.
- Why: the domain-file list names `env`, `connection`, `statement`, `result`,
  `page`, and `row` but omits `auth.proto` and `diagnostic.proto`, which are
  part of the flat `proto/*.proto` schema set.

## `.claude/rules/wire-protocol.md:170-175` — before (verbatim)

```markdown
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
```

## `.claude/rules/wire-protocol.md:170-175` — after

```markdown
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row, auth, diagnostic), all in package
  `dev.flexconnect.odbc`. Every implementation generates its bindings at build
  time and none are checked in: Rust via `crates/flex-odbc-proto/build.rs`, C#
  via `Grpc.Tools`, Java via `protobuf-maven-plugin`.
```

## Other V6 list entries

The remaining V6 list corrections are already carried by existing drafts; apply
them together with this one:

- `get_type_info = 44` and `GetTypeInfoRequest` (envelope list, host-sends
  list, page-carrying list): `docs/agent-changes/type-info-request-rule.md`.
- `end_tran = 45` (envelope list, host-sends list):
  `docs/agent-changes/end-tran-forwarding-wire-rule.md`. Its before/after
  fragments predate `browse_connect = 47` (already applied to the rule), so
  rebase its list edits onto the current rule text instead of applying the
  fragments verbatim; do not drop `browse_connect = 47`.
- `bulk = 46` (envelope list, host-sends list):
  `docs/agent-changes/bulk-operations-wire-rule.md`.
- `browse_connect = 47` is already in the rule; the browse draft
  (`docs/agent-changes/browse-connect-wire-rule.md`) step 1 would duplicate it
  if applied after the end-tran draft, so apply only its capability bullet.

The `proto/service.proto` header comment is fixed in the same task commit: it
no longer says the channel carries the same envelope as the pipe transport;
gRPC is the only transport (ADR 0007 decision 6).

## Verification

- `proto/auth.proto` holds the auth domain messages (`AuthMaterial`,
  `IntegratedAuth`, `CertificateAuth`, `StoreCertificate`, `FileCertificate`,
  `AnonymousAuth`, `BasicAuth`, `UidOnlyAuth`, `BearerAuth`, `ApiKeyAuth`,
  `OAuth2Auth`, `AuthConfigRequest`, `AuthConfigResponse`, `OAuth2Provider`,
  `OAuth2TokenResponseFields`, `RefreshAuthRequest`, `RefreshAuthResponse`).
- `proto/diagnostic.proto` holds `Diagnostic` (`proto/diagnostic.proto:15`).
- `proto/service.proto` holds the unary `Sidecar.Call` binding, not a domain
  message; the list correction adds only `auth` and `diagnostic`.
- The other files in the list match the proto set: `env.proto`,
  `connection.proto`, `statement.proto`, `result.proto`, `page.proto`,
  `row.proto`.
