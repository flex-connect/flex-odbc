# wire-protocol proto guard command — applyable proposal

- Target: `.claude/rules/wire-protocol.md`
- Status: applied 2026-12-20 by the main session (`docs/rules-sweep`).
- Contract: `crates/flex-odbc-proto/tests/schema_compat.rs`,
  `scripts/gate.ps1`, `.github/workflows/ci.yml`.
- Why: the schema compatibility guard is skipped unless `PROTO_COMPAT_BASE` is
  set; the rule should name the local command and the gate/CI values.

## `.claude/rules/wire-protocol.md:163-168` — before (verbatim)

```markdown
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
```

## `.claude/rules/wire-protocol.md:163-168` — after

```markdown
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
- Run the proto schema compatibility guard with
  `PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test schema_compat`.
  The gate sets `PROTO_COMPAT_BASE` to the merge base and CI sets `origin/main`;
  without the variable the test prints a skip note and passes.
```
