# ADR 0009 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-24. Scope: the 2026-12-24 amendment (structured authentication is
mandatory; decisions 3, 4, 8, and 9 and the Alternatives/Consequences
compatibility sentences); no implementation was assessed beyond verifying the
amendment against the tree.

## Method

Three independent read-only reviewers, one per lens:
- reference — checked the amendment against the ODBC 3.5 reference
  (`SQLDriverConnect`, `SQLConnect`, `SQLBrowseConnect`, `IM001`),
  `.claude/rules/wire-protocol.md`, `.claude/rules/odbc-behavior.md`,
  `.claude/rules/adr-process.md`, ADR 0009 decisions 3, 4, 8, and 9, ADR 0011
  §4, and the phase-8/phase-10 specs.
- code-impact — checked the amendment against `sdk/src/odbc/auth/infer.rs`,
  `sdk/src/odbc/auth/echo.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/auth/material.rs`, `test-harness/tests/auth_wire.rs`,
  `sdk/abi-tests/tests/auth_abi.rs`, `test-harness/src/lib.rs`, and the
  docs/deferred ledgers.
- adversarial — attacked the in-place amendment, the header claims, the
  UID-only carve-out, the browse residual, the DEF closure, the
  unparseable-string case, and the "no wire change" claim.

One counter-round; the architect resolved every challenge. The amendment is an
owner-directed in-place amendment of ADR 0009 (the owner-queued task
`structured-auth-mandatory` directs amending decision 9 and running the grill);
the Status line records the amendment and the amended sections.

## Outcome

18 challenges: 17 resolved, 1 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference, adversarial | In-place amendment of accepted decisions 3, 4, and 9 violates the ADR process rule that a changed decision is a new superseding ADR. | resolved — the owner-queued task `structured-auth-mandatory` explicitly directs amending ADR 0009 decision 9 in place and running the grill; ADR 0002 was amended in place the same way for an owner-directed task, and the Status/Amended-by lines record the owner direction. | Status; Amended by; Method |
| G2 | reference, adversarial | The Grill line links `0009-data-source-auth-grill-notes.md`, which does not exist yet, so the check fails. | resolved — this notes file is written after the counter-round as part of the task; the link is intentional. | Grill line; this file |
| G3 | reference, adversarial | "No other section changes" is false: decision 8's SQLSTATE row, Alternatives, Consequences, and Implementation status still describe the legacy path. | resolved — decision 8's capability row, the Alternatives/Consequences compatibility sentences, and Implementation status are updated; Status lists the amended sections and drops "no other section changes". | Status; decision 8; Alternatives; Consequences; Implementation status |
| G4 | adversarial, reference | "Wire impact: no wire change" is misleading: the amendment changes wire content and compatibility. | resolved — the header says "no schema change" (no proto field, request name, capability bit, or RPC) and states the wire-content and compatibility change. | Wire impact |
| G5 | adversarial | Status says "Accepted and implemented" while the amendment's behavior is not yet in the tree. | resolved — Status names `structured-auth-mandatory` as the implementing task; the fixture commit precedes the coder commit in the same PR (D2). | Status |
| G6 | adversarial, reference | The UID-only carve-out contradicts "the sidecar must not parse credential keys" and "structured auth is mandatory". | resolved — decisions 3 and 4 say "secret credential keys"; UID-only sends `UidOnlyAuth` when `supports_auth_material` is advertised and otherwise the sidecar may read `UID` from the redacted string; anonymous carries no credential; the task scopes `requires_auth_material()` to add Basic only. | Decisions 3, 4 |
| G7 | adversarial, reference, code-impact | The browse residual is not recorded in the deferred log, the DEF name mentions only PWD while the residual keeps `PWD`, `ApiKey`, and `AccessToken`, and browse is a third send site. | resolved — decision 9 says "the `auth_config` and `connect` send sites" and names `browse_wire_connection_string(completed)` as the residual; `SEC046-browse-connect-pwd-residual` is added to `open.md`, the archive, and `backlog-audit.md` covering all three keys with a removal criterion. | Decision 9; deferred log |
| G8 | adversarial, reference, code-impact | Closing `SEC043-secrets-auth-hardening-accepted-limitati` overclaims; the unparseable-string case remains and the tonic disposition is ambiguous. | resolved — the archive status is resolved, the entry is removed from `open.md`, and the audit row is updated; the unparseable-string rule is stated (strict parse fails → Anonymous, no auth material; lenient wire string still redacted, so the keys are dropped and no secret crosses the wire); the tonic `AsciiMetadataValue` Zeroize limitation is resolved by the 2026-12-24 OOB fix (PR #987, commit `e74447dc`) and is not reopened. | Decision 9; Status; deferred log |
| G9 | adversarial | "Fails IM001 before any request" is false because `alloc_connect` and pre-connect attribute replay precede the capability check. | resolved — decisions 3 and 4 say "before `auth_config` or `connect`" (the credential-bearing frames); `alloc_connect` and attribute replay may already have run. | Decisions 3, 4 |
| G10 | reference | Decision 4 says "Structured auth requires both bits", but `ConnectRequest.auth` is gated by `supports_auth_material` alone. | resolved — decision 4 distinguishes the full structured path (both bits) from `ConnectRequest.auth` (material bit alone) and OAuth2 (both bits). | Decision 4 |
| G11 | reference | Decision 4's family list omits the second capability bit for integrated and certificate. | resolved — decision 4 states integrated also requires `supports_integrated_auth` and certificate `supports_certificate_auth` (ADR 0011 §4); a bit without `supports_auth_material` is ignored. | Decision 4 |
| G12 | reference | Decision 8's capability row omits Basic, integrated, and certificate, and the IM001 rationale is unstated. | resolved — the row lists Basic, bearer, API key, OAuth2, integrated, and certificate with their bits; the paragraph notes the repo reuses IM001 for host config defects and sidecar capability gaps (documented deviation; the reference defines IM001 as a DM state). | Decision 8 |
| G13 | reference, code-impact | The frozen phase-8 and phase-10 fixtures and tests still assert the legacy Basic path and conditional redaction. | resolved — the tester fixture revision updates `secrets-auth.md`, `oauth-flows.md`, and the stale `auth-wire.md` legacy statements, flips `legacy_sidecar_without_bits_uses_the_connection_string` and `legacy_sidecar_still_connects_with_uid_pwd` to `SQL_ERROR`/`IM001` with no `connect`, and adds the UID-only/anonymous carve-out case; the coder updates the `material.rs`/`echo.rs` unit tests and the `test-harness/src/lib.rs` ripple. | Test specs; tests |
| G14 | reference, code-impact | `.claude/rules/wire-protocol.md` still states the conditional redaction and omits the Basic IM001 rule. | partial — the lane cannot write `.claude/`; the ADR header and docs are amended, and the operator-applied rule update is recorded as a draft in `docs/agent-changes/structured-auth-wire-rule.md` (the existing `secrets-auth.md` accepted-limitation row 5 tracks the operator action). | Wire impact; `docs/agent-changes/structured-auth-wire-rule.md` |
| G15 | code-impact, adversarial | The sidecar guide and the security findings still describe the conditional drop, the legacy parse, and stale line numbers. | resolved — `sidecar-guide.md` §5 items 1 and 4 and the checklist, and `agreed-findings.md` SEC049/SEC015-secrets-non-zeroized-buffers dispositions are updated. | Docs |
| G16 | code-impact | Removing the `auth_is_structured` parameter ripples to `test-harness/src/lib.rs` and the frozen specs. | resolved — the coder updates `run_ok_path` to `wire_connection_string(&parsed)`; the tester updates the specs; `browse_connect` calls the new `browse_wire_connection_string`. | Code; specs |
| G17 | code-impact | The audit ledger's trigger ("revisit if structured auth becomes mandatory") has fired and the row still says accepted. | resolved — the `SEC043-secrets-auth-hardening-accepted-limitati` row is closed and the new browse residual row is added. | `docs/deferred/backlog-audit.md` |
| G18 | code-impact | The `Basic` row and capability paragraph in `docs/developer/odbc-support.md` do not say Basic requires `supports_auth_material`. | resolved — the Basic row and the capability paragraph are updated, including the UID-only/anonymous carve-out. | `docs/developer/odbc-support.md` |
