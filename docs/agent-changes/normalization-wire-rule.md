# Normalization wire rule — applyable before/after proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol
  rule). The lane cannot write `.claude/` (`scripts/queue-runner.ps1`, architect
  brief), so the main session applies this file.
- Status: **already applied at `origin/main`; this file is the durable,
  applyable record.** Verified 2026-12-15 at `111a0122`. The two bullets landed
  in `fix/rules-drift-d54-d58` (#611, `4b2f09a0`, 2026-12-14) as audit finding
  D57. The operator step is therefore verification, not a fresh edit; the one
  outstanding action is closing the stale duplicate `docs/deferred.md` entry
  (see the apply checklist).
- Scope: two inserted bullets and no other rule text. Do not reflow or
  renumber the surrounding bullets.
- Provenance: covers the still-open 2026-12-12 "Wire rule for normalization is
  still unstated" entry (`docs/deferred.md:270-294`). That entry predates #611;
  its content is now in the rule, so the entry is a duplicate that should be
  marked resolved.

## Current rule lines (verbatim)

The rule already carries both bullets between the protobuf `string` bullet and
the gRPC-channel bullet. Quoted verbatim from
`.claude/rules/wire-protocol.md:144-162` at `origin/main`:

```markdown
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- SQL text is normalized host-side before it reaches the wire:
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/sidecar-guide.md` §5b, not the application's original
  text. There is no capability negotiation; `HelloResponse` field 12 (the
  former `supports_normalized_sql`) is reserved. `SQLNativeSql` returns that
  same normalized text host-locally, and text the normalizer does not
  recognize is forwarded unchanged. Normalized SQL stays a UTF-8 `string`:
  ANSI entrypoints normalize decoded `CP_ACP` characters, and wide entrypoints
  preserve lone surrogates.
- A starter declares its gaps in `HelloResponse.unimplemented_functions`. The
  harness skips only a declared function whose call returns `HYC00`/`IM001`,
  never attributes a host-generated `HYC00` to a backend, and fails an
  undeclared `HYC00` even under `--allow-unsupported`. The mock and Java
  declare nothing and reject the flag (ADR 0015).
- The gRPC channel is the only protocol path; sidecars must log to stderr, not
  stdout.
```

## The applyable change

Insert the two bullets immediately after the "Protobuf `string` fields are
UTF-8" bullet (`.claude/rules/wire-protocol.md:144-146`) and before "The gRPC
channel is the only protocol path" (`.claude/rules/wire-protocol.md:161`).

**Before** — a rule tree that predates #611 runs the protobuf bullet straight
into the gRPC-channel bullet, with no normalization text in between. The two
surrounding bullets are unchanged and must not be edited:

```markdown
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- The gRPC channel is the only protocol path; sidecars must log to stderr, not
  stdout.
```

**After** — insert exactly these two bullets between them:

```markdown
- SQL text is normalized host-side before it reaches the wire:
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/sidecar-guide.md` §5b, not the application's original
  text. There is no capability negotiation; `HelloResponse` field 12 (the
  former `supports_normalized_sql`) is reserved. `SQLNativeSql` returns that
  same normalized text host-locally, and text the normalizer does not
  recognize is forwarded unchanged. Normalized SQL stays a UTF-8 `string`:
  ANSI entrypoints normalize decoded `CP_ACP` characters, and wide entrypoints
  preserve lone surrogates.
- A starter declares its gaps in `HelloResponse.unimplemented_functions`. The
  harness skips only a declared function whose call returns `HYC00`/`IM001`,
  never attributes a host-generated `HYC00` to a backend, and fails an
  undeclared `HYC00` even under `--allow-unsupported`. The mock and Java
  declare nothing and reject the flag (ADR 0015).
```

## Requirement-to-rule mapping

Every clause of the 2026-12-12 deferred entry (`docs/deferred.md:279-292`)
appears in the After text:

| Requirement | Rule sentence (After) | Normative source |
|---|---|---|
| `ExecDirectRequest.query` and `PrepareRequest.query` always carry the normalized ANSI subset in `docs/sidecar-guide.md` §5b, not the application text | "…carry the normalized ANSI subset in `docs/sidecar-guide.md` §5b, not the application's original text." | ADR 0017 §1; guide §5b |
| No capability negotiation; `HelloResponse` field 12 is reserved | "There is no capability negotiation; `HelloResponse` field 12 … is reserved." | ADR 0017 §7 stage 2 |
| `SQLNativeSql` returns the same text host-locally | "`SQLNativeSql` returns that same normalized text host-locally…" | ADR 0017 §4 |
| Unrecognized text is forwarded unchanged | "…text the normalizer does not recognize is forwarded unchanged." | ADR 0017 §2 |
| Normalized SQL is a UTF-8 `string`; ANSI normalizes decoded `CP_ACP`; wide preserves lone surrogates | "Normalized SQL stays a UTF-8 `string`: ANSI entrypoints normalize decoded `CP_ACP` characters, and wide entrypoints preserve lone surrogates." | ADR 0017 §2; the rule's protobuf bullet |
| A starter declares gaps in `HelloResponse.unimplemented_functions`; the harness skips only a declared function whose call returns `HYC00`/`IM001`, never a host-generated `HYC00`; an undeclared `HYC00` fails even under `--allow-unsupported`; the mock and Java declare nothing and reject the flag | the whole second bullet | ADR 0015 §4 and §8 |

## Citations

- **ADR 0017 §7 stage 2** — `docs/adr/0017-host-sql-normalization.md:242-248`:
  the raw branch and the `HelloResponse.supports_normalized_sql` capability are
  removed, normalization is unconditional, and field 12 is reserved.
- **ADR 0017 §8** — ADR 0017 numbers decisions 1–7 and has no §8. The
  field-12 and protocol text is **§5 "Protocol contract"**
  (`docs/adr/0017-host-sql-normalization.md:188-196`); the unconditional and
  pass-through statements are **§1** (`:37-56`) and **§2** (`:58-84`), and
  `SQLNativeSql` is **§4** (`:180-186`).
- **ADR 0015 §8** — `docs/adr/0015-sample-implementations-and-conformance-tiers.md:233-237`
  ("Unsupported-function capability"): a starter advertises its gaps through
  `HelloResponse.unimplemented_functions`, and the mock and Java advertise
  nothing. This is the citation the brief's "section 8" points at.
- **ADR 0015 §4** — `docs/adr/0015-sample-implementations-and-conformance-tiers.md:127-147`
  (`--allow-unsupported`): the skip applies only to a declared function whose
  call returns `HYC00`/`IM001`; it never turns a wrong value/SQLSTATE/return
  code into a skip, and never attributes a host-generated `HYC00` to a backend.
  "§8 plus §4" are the two halves of the second bullet.
- **`docs/sidecar-guide.md` §5b** — `docs/sidecar-guide.md:330-444`: the
  normalized ANSI subset, the mapping tables, the pass-through list, and the
  exact-text rekey rule. The rule bullet cites this section rather than
  restating it, so the guide remains the single normative source for the
  subset.

## Verification against the code (checked, not copied)

- **Normalized text on the wire.** `sdk/src/odbc/ffi/statement.rs:530-537`
  (ANSI `SQLExecDirect`), `:600-607` (wide), `:758-765` (ANSI `SQLPrepare`),
  `:841-848` (wide) normalize before building the request; the wide path
  decodes with `String::from_utf16_lossy` only after the unit-sequence
  normalizer ran.
- **`SQLNativeSql` returns the same text.** `sdk/src/odbc/ffi/connection.rs:1203,1261-1265`
  (ANSI) and `:1309,1370-1374` (wide) normalize in place and return that text
  with no round trip.
- **Field 12 reserved, gaps at 13.** `proto/driver.proto:117` is
  `reserved 12;` and `:118` is `repeated string unimplemented_functions = 13;`
  in `HelloResponse`.
- **Skip never attributes a host-generated `HYC00`.** `skip_for_unsupported`
  (`test-harness/src/function_baseline_replay.rs:849-861`) requires all of:
  baseline expects success, live `SQL_ERROR`, SQLSTATE exactly `HYC00`/`IM001`,
  the call is `CallAttribution::Sidecar`, **and** the sidecar declared the
  function. `call_attribution` (`:813-837`) classifies host-local and
  pre-round-trip calls (for example `SQLExecDirect`, `SQLGetInfo`) as not
  `Sidecar`, so a host-generated `HYC00` can never satisfy the skip.
- **Already applied.** `git log -S 'SQL text is normalized host-side before it
  reaches the wire' -- .claude/rules/wire-protocol.md` resolves to
  `4b2f09a0` (#611, 2026-12-14), which also marked the doc-audit D54–D58 entry
  resolved (`docs/deferred.md:48`).

## Apply checklist (operator)

1. **Verify, do not re-add.** At `origin/main`, confirm
   `.claude/rules/wire-protocol.md:147-160` matches the **After** text above
   verbatim. If it matches, no rule edit is needed; a second copy would
   duplicate the bullets.
2. **Apply only on a tree that predates #611.** Insert the two **After**
   bullets between the protobuf `string` bullet and the gRPC-channel bullet.
   Do not edit either surrounding bullet, and do not renumber.
3. **Close the stale duplicate.** Mark the 2026-12-12 "Wire rule for
   normalization is still unstated" entry (`docs/deferred.md:270`) resolved,
   citing #611 / `4b2f09a0` (D57). #611 already resolved the audit-round-4
   duplicate at `docs/deferred.md:48`; the older entry is the only remaining
   open copy.
4. **No code, proto, harness, script, or baseline change.** This is
   documentation only. `docs/sidecar-guide.md` §5b remains the normative
   source and must not be copy-edited by this proposal.
