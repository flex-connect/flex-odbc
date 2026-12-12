# Reviewer security checklist wiring — applyable proposal

- Target: `.claude/agents/odbc-reviewer.md`
- Status: proposal only; not applied. The queue brief forbids writes under
  `.claude/`, so a main session applies it.
- Source of the checklist: `docs/security-review.md` (the five points and the
  automated checks). The `docs/roadmap.md` reviewer brief already requires
  them; this file carries the agent-file edit that makes the requirement part
  of every review.
- Scope: one inserted bullet. No other agent text changes; do not reflow the
  existing bullets.

## Apply step

In `.claude/agents/odbc-reviewer.md`, find the bullet that begins "Check wire
neutrality when proto files move or change." and insert the bullet below
immediately after it, before the bullet that begins "Verify placement and
object ownership against ADR 0003 and `CLAUDE.md`."

## Exact text to insert

```markdown
- Read `docs/security-review.md` and apply its five-point checklist when the
  diff touches the FFI boundary, authentication, TLS, token handling,
  diagnostics, configuration or registry parsing, samples that carry
  credentials, or dependencies: no secrets in logs, SQLSTATE text, or error
  strings; zeroize on token paths; TLS verification never disabled; validate
  lengths before allocating or reading; registry and configuration values
  untrusted. Report a security finding as its own line,
  `security: <severity> <file:line> — <one-line fix>`; it blocks approval
  until the architect fixes it or records an explicit deferral in
  `docs/deferred.md`. For a dependency addition, confirm
  `cargo deny check`/`.\scripts\gate.ps1 -Security` passes against
  `deny.toml`.
```

## Before (verbatim, for context)

The bullet above the insertion point is unchanged:

```markdown
- Check wire neutrality when proto files move or change.
```

The bullet below the insertion point is unchanged:

```markdown
- Verify placement and object ownership against ADR 0003 and `CLAUDE.md`.
```

## Which checklist point applies to which driver diff

The five points are numbered as in `docs/security-review.md`. A slice gets
only the rows its diff actually touches; a docs-only or test-only slice with
no security surface reports no security finding.

| Driver-diff surface | Checklist points | What the reviewer checks |
|---|---|---|
| FFI / `unsafe` | 1, 4 | Every C length and pointer is validated before a slice or `Vec` is built; the allocation is bounded (`MAX_MESSAGE_SIZE`, `MAX_ROOT_BUNDLE`, `MAX_SCHEMA_BYTES`, and the entrypoint's own limit); no size is derived from an untrusted `BufferLength`, `TextLength`, or protobuf length prefix; no unsanitized input reaches a diagnostic, log, or SQLSTATE message. |
| Credentials and token logging | 1, 2 | A sentinel token never reaches stderr, a diagnostic record, a SQLSTATE message, a `Debug` implementation, or a sidecar request that does not need it; tokens and bearer metadata live in `Secret`/`Zeroize` types and are wiped on drop, not copied into a `String` that outlives the request. |
| Transport / TLS material | 1, 2, 3 | Hostname verification and the TLS floor stay on and the Windows system store is the only production trust source; the `test-trust-roots` seam is feature-gated and absent from the release DLL and its export table; PEM key material and transport TLS values are zeroized and never logged. |
| Registry and configuration parsing | 1, 5 | The driver key, `ODBCINST.INI` values, the DSN/connection string, the setup schema, and the transport endpoint are validated before use, never interpolated into a command line or a log, and an unusable configuration still fails closed (`IM002`/`IM001`). |
| Secret handling in samples | 1, 2 | The Rust, C#, and Java samples read a password or token without echoing it to the console, a log, or a committed file, and do not put it in a connection string that is printed. |
| Dependency additions | automated checks | `cargo deny check`/`.\scripts\gate.ps1 -Security` passes; a new crate is inside the `deny.toml` allow list, has no copyleft license, no unignored advisory, and no non-crates.io source. This is not one of the five reading points; it is the checklist's automated companion. |

## Verification

- `docs/security-review.md:10-31` lists exactly the five points the inserted
  bullet names, and `docs/security-review.md:33-56` records the automated
  checks (`cargo deny`, `gate.ps1 -Security`, CodeQL, fuzz targets).
- `.claude/agents/odbc-reviewer.md:23` is "Check wire neutrality when proto
  files move or change." and `:24` is "Verify placement and object ownership
  against ADR 0003 and `CLAUDE.md`." The inserted bullet sits between them and
  adds reporting requirements only; the agent stays read/test-only, so its
  `tools:` list and "never edit" rule are unchanged.
- `docs/roadmap.md` "Agent briefs (spawn prompts)" now carries the same five
  points, the `security: <severity> <file:line> — <one-line fix>` reporting
  line, the blocking/deferral rule, and the dependency check; the orchestration
  protocol's reviewer step points at the same checklist.
- `docs/deferred.md` entry 2026-12-10 "Security reviewer checklist is not
  wired into the reviewer agent" now names this proposal and the main-session
  apply step.
