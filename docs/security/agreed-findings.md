# Agreed security findings

Current state (2026-12-14): the first security audit run is complete. It audited
`origin/main` @ `b86ae758` and accepted **five new low findings — S1–S5** — with
**0 rejected, 0 disputed, 0 withdrawn** this round. There were no prior findings
to carry; the ledger was seeded empty on 2026-12-13.

- Counts: **0 carried open, 0 closed this run, 5 new, 0 disputed, 0 withdrawn,
  0 rejected.** Cumulative: 5 findings, all accepted-open and all low. Header
  form: **5 accepted, 0 rejected, 0 disputed, 0 withdrawn.**
- Audit date: 2026-12-14. Base commit: `b86ae758` (`origin/main` at run start).
  Branch `feat/security-audit-20261214`. Base for the previous (seeded) ledger:
  `e5a2c97f`; it recorded no findings.
- Inputs: `docs/security/security-map.md` (cartographer refresh) and
  `docs/security/security-review.md` (evaluator, findings S1–S5). Both are
  git-ignored snapshots; this file is the tracked deliverable. Policy source:
  `docs/security-review.md` including its five-point checklist, automated
  checks, and approved-false-positive table (2026-12-12 test-only rows and the
  2026-12-13 perf-tool row), plus the `CodeQL test-only alerts` section of
  `docs/queue-lanes.md`.
- Dismissed-alert evidence: `.\scripts\codeql-alerts.ps1 -State dismissed
  -Format Json -OutFile target\codeql-dismissed.json` returned **48** dismissed
  alerts, numbers `1`–`33` and `89`–`103` (27
  `rust/cleartext-logging`, 21 `rust/hard-coded-cryptographic-value`). Every
  one was named and re-read at its current location; #103 is present
  (`tools/perf/src/lib.rs:60`, the approved perf-tool row). No alert was
  dismissed or un-dismissed by this audit.
- Reconciliation: one cartographer counter-round re-verified every finding and
  the requested policy claims in code (`file:line`). It **accepted S1–S5**,
  upheld the evaluator's correction that the "45 dismissed before 2026-12-12"
  claim is not a dismissal-date count, and corrected two imprecise map
  statements. Nothing remained disputed, so the optional second counter-round
  was not used.
- Role note: the queue brief permits only `task-tester` children. The
  cartographer and evaluator stages therefore ran as read-only `task-tester`
  instances against the same briefs (sonnet and opus respectively), and the
  architect performed the reconciliation and wrote this deliverable. No
  implementation code, test, spec, baseline, or configuration changed.
- Line numbers below are at base `b86ae758`.

These are findings, not a rewrite plan. Each is scoped to one reviewable change
through the normal roles.

## Queue intake (2026-12-14)

- Re-verified every accepted finding at current `origin/main` `6c09ec2f`: all
  five still reproduce, so none is `not-reproduced` and none was already
  covered by a queued task. `#588` shifted `scripts/queue-runner.ps1` line
  numbers, so the queued goals cite the current lines.
- Counts: **3 queued, 2 skipped (both operator-owned), 0 not-reproduced, 0
  already queued.** Each queued finding is one task, one PR, one reviewable
  change.
- Queued: **S2** (test coverage), **S3** (token zeroization), **S4**
  (constant-time compare), all on lane 1. Skipped: **S1** (an alert
  re-triage or documented-deviation decision) and **S5** (a policy
  prose-versus-CI-scope decision); both stay with the operator.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| S1 | low | policy / audit-trail coverage | Dismissed alerts #6 and #26 fall outside every approved-false-positive class; the current classifier would refuse both | `scripts/queue-runner.ps1` dismissal policy, alert triage trail |
| S2 | low | test coverage | Two `Get-CodeQlAlertLocationClass` refusal paths (line past EOF, unresolved braces) have no `delivery-codeql-dismissal` self-test | `scripts/queue-runner.ps1` self-tests |
| S3 | low | token zeroization | The bearer token is copied into a plain heap `String` and session-lifetime `AsciiMetadataValue`, neither zeroized | `sdk/src/ipc/grpc.rs` |
| S4 | low | authentication / timing | The Rust shared server compares the bearer token with ordinary `str` equality, unlike the constant-time C#/Java peers | `crates/flex-odbc-server/src/config.rs` |
| S5 | low | documentation / CI drift | The policy says CI runs "the same scan", but CI's `cargo deny check` omits `bans` | `.github/workflows/ci.yml`, `docs/security-review.md` |

### S1 — low — two dismissed alerts fall outside every approved class

- Evidence: `docs/security-review.md:69-75` (approved table plus "Any other
  rule or location is not covered"); classifier
  `scripts/queue-runner.ps1:2803-2826`. Alert #6 at
  `sdk/src/odbc/auth.rs:1620` classifies `shipped` (line 1620 precedes the
  file's single `#[cfg(test)]` at `:1784`). Alert #26 at
  `test-harness/src/bin/mock_sidecar.rs:7727` classifies `ambiguous`
  (`test-harness/src/bin/**` is not `test-harness/tests/**`,
  `sdk/abi-tests/tests/**`, `sdk/**`, or the perf-tool file). The current
  decision code refuses both and empties the dismissal set
  (`scripts/queue-runner.ps1:2906-2915`; self-tests `:6702-6709`, `:6737`).
- Problem: both alerts were created 2026-12-11, before the 2026-12-12
  approval (their dismissal dates are unverified), and neither sits in an
  approved rule/path class. The code at both
  locations is benign: #6's recorded line is a function parameter and the file
  has no logging macro; #26 is a usage/IO `eprintln!` carrying no credential.
  This is a governance and audit-trail gap, not a live secret leak. Whether an
  earlier undocumented approval existed is not recoverable from the artifacts.
- Smallest proposed fix: re-triage #6 and #26 through the runner (the only
  alert mutator) under the current policy, or record them as documented
  deviations with this evidence once `docs/deferred.md` is free again; do not
  widen the policy.
- Scope: operator/runner alert triage plus one docs note. No source change.
  Status: **open**.
- Skipped (operator): the fix is an alert re-triage under the current policy
  or a documented-deviation decision, and an alert/standing-approval change is
  not a lane deliverable.

### S2 — low — two refusal paths have no self-test

- Evidence: `scripts/queue-runner.ps1:2822` (`line` greater than the line
  count returns `ambiguous`), `:2823-2824` with
  `Test-RustLineInCfgTestModule` returning `$null` for an unbalanced brace
  (`:2780`) or an unclosed string/comment (`:2796`). The
  `delivery-codeql-dismissal` ambiguous loop `:6733-6742` covers line 0, an
  unreadable file, not-inside-`cfg(test)`, neither test path, and another ref,
  but not line-past-EOF and not the `$null` path. The `braces.rs` fixture
  `:6667-6674` is a positive string-brace case, not a null case.
- Problem: a regression that dismissed a stale-line or brace-unresolved
  `sdk/**` alert would not be caught by the self-test.
- Smallest proposed fix: add two cases to `delivery-codeql-dismissal` — an
  alert on a readable `sdk/src/*.rs` at `line > line count`, and an alert whose
  file has an unbalanced brace or open string — asserting `Dismiss` 0 and
  `Refusals` 1.
- Scope: one test-only PR to `scripts/queue-runner.ps1` (self-tests). Status:
  **open**.
- Queued as `sec-s2-codeql-refusal-selftests`, branch
  `fix/codeql-refusal-selftests`, lane 1.

### S3 — low — bearer token copied into a non-zeroized String and session metadata

- Evidence: `sdk/src/ipc/grpc.rs:191`
  (`format!("Bearer {}", token.expose())`), `:244` (stored as
  `token: Option<AsciiMetadataValue>`), `:406` (inserted per request). Policy:
  `docs/security-review.md:14-17` requires bearer metadata in
  `Secret`/`Zeroize` types wiped on drop.
- Problem: after the plan token's `Secret<String>` zeroizes, the bearer value
  lives in a plain heap `String` dropped un-zeroized and in the transport
  state's `AsciiMetadataValue` for the session, neither wiped. The value is
  never logged or emitted; this is a narrow memory-residue gap.
- Smallest proposed fix: zeroize the intermediate `String` immediately after
  `AsciiMetadataValue::from_str`, and document the residual
  `AsciiMetadataValue` (a third-party type with no `Zeroize`) as an accepted
  limitation.
- Scope: one PR in `sdk/src/ipc/` with a unit test where practical. Status:
  **open**.
- Queued as `sec-s3-bearer-token-zeroize`, branch
  `feat/bearer-token-zeroize`, lane 1.
- **Status update (2026-12-16): closed by #595; task merged.** `token_metadata`
  now zeroizes the intermediate bearer `String` immediately after parsing
  (`sdk/src/ipc/grpc.rs:274-289`). The session-lifetime `AsciiMetadataValue`
  remains the documented accepted limitation; `set_sensitive(true)` on it and
  the other residue sites are folded into G6-5 of the Grok intake below.
- **Status update (2026-12-24, OOB fix):** the session-lifetime
  `AsciiMetadataValue` is now backed by a `Bytes` whose `Zeroizing` owner wipes
  the header bytes when the last clone drops (`sdk/src/ipc/grpc.rs`,
  `token_metadata`); `set_sensitive(true)` stays set.

### S4 — low — Rust shared server bearer compare is not constant-time

- Evidence: `crates/flex-odbc-server/src/config.rs:97-101` (`token == self.0`)
  versus C# `samples/csharp-sample/src/Server/GrpcConfig.cs:93`
  (`CryptographicOperations.FixedTimeEquals`) and Java
  `samples/java-sample/.../server/GrpcConfig.java:121`
  (`MessageDigest.isEqual`).
- Problem: the Rust sidecar server validates the bearer token with a
  short-circuiting comparison, exposing a token-comparison timing channel,
  unlike its constant-time peers. Scope excludes the shipped
  `flex_odbc.dll`: `crates/flex-odbc-server` is used by
  `samples/rust-sample`, `test-harness`, and `tools/perf`.
- Smallest proposed fix: compare through a constant-time primitive (for
  example a fixed-length digest compare) inside `AuthToken::authorizes`.
- Scope: one PR in `crates/flex-odbc-server` plus a unit test. Status:
  **open**.
- Queued as `sec-s4-constant-time-bearer-compare`, branch
  `feat/constant-time-bearer-compare`, lane 1.
- **Status update (2026-12-16): closed by #604; task merged.**
  `constant_time_eq` folds every byte of an equal-length pair into one
  accumulator and tests once at the end (`crates/flex-odbc-server/src/config.rs:129-151`).
  The length early-return that remains is deliberate and documented in the doc
  comment; minted tokens are fixed 32 characters, so the review's 1.6 length
  item is Info, not a finding (G6-8).

### S5 — low — policy prose versus CI `cargo deny` scope

- Evidence: `docs/security-review.md:46-48` ("CI runs the same scan"); local
  gate `scripts/gate.ps1:82` runs bare `cargo deny check` (advisories, bans,
  licenses, sources); CI `.github/workflows/ci.yml:114` runs `cargo deny check
  advisories licenses sources`, omitting `bans`; `deny.toml` has no `[bans]`
  table.
- Problem: the policy statement is inaccurate. Practical impact is small
  because there is no `[bans]` configuration, so only the default bans lints
  differ, but the claim overstates CI coverage.
- Smallest proposed fix: run bare `cargo deny check` in CI, or narrow the
  prose to the explicit set; do not weaken the check.
- Scope: one PR touching either `ci.yml` or the policy sentence. Status:
  **open**.
- Skipped (operator): the resolution is a policy/CI-scope decision (run bare
  `cargo deny check` in CI or narrow the policy prose); either changes the
  security policy or CI scope and stays with the operator.

## Prior findings status

None. The seeded ledger recorded no findings; this run establishes the ledger
with S1–S5.

## Disputed — human decision required

None. Every finding was settled from code and artifacts in one counter-round;
all five were accepted, so no second counter-round was needed.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

## Accepted by design (not findings)

- The 45 test-only dismissed alerts (#1–#33 excluding #6 and #26, 31 in all,
  plus #89–#102, 14 in all) and #103 (`tools/perf/src/lib.rs:60`) are accepted
  under the 2026-12-12 test-only and 2026-12-13 perf-tool rows; the code at
  each sink confirms no real secret, credential, token, password, connection
  string, or unredacted error.
- The release-DLL test-seam export check is skipped when `dumpbin.exe` is
  missing (`scripts/test.ps1:478-480`). This is a gate robustness note, not a
  code defect; the release DLL carries no `test-trust-roots` seam.
- Bearer metadata is not logged, echoed in a SQLSTATE message, or placed in a
  diagnostic record; the only token finding is the memory-residue gap S3.

## Unverified evidence (not findings)

- Per-alert dismissal reason, comment, dismissed-by, and dismissed-at:
  `scripts/codeql-alerts.ps1:74-88` does not project them and direct `gh` is
  denied in this lane. No dismissal comment was invented.
- Per-alert PR attribution: the projection omits `most_recent_instance.ref`.
- The prior map's "45 dismissed before the 2026-12-12 approval" claim is not a
  dismissal-date count: dismissal timestamps are unreadable. By creation date,
  33 alerts predate 2026-12-12 (#1–#33) and 15 are dated 2026-12-13 (#89–#103).
  45 is the test-only class count, not a date count.

## Suggested order

Ranked by security impact:

1. **S3** — a live residue of the bearer credential in the shipped DLL's TLS
   transport is the only finding that changes a security property in shipped
   code; the fix is small and local.
2. **S4** — a token-comparison timing channel, cheap to close and already
   closed in the C#/Java peers; defense-in-depth outside the shipped DLL.
3. **S1** — no live leak, but two dismissed alerts outside the standing policy
   weaken the audit trail the alert process depends on; resolve before the next
   code-scanning sweep.
4. **S2** — test coverage for two reachable refusal paths; prevents a future
   governance regression.
5. **S5** — documentation/CI accuracy; lowest impact, no behavior change.

## Deferred (operator)

Rule and agent-definition drift found this run, recorded here because queue
briefs cannot write under `.claude/` and the architecture audit owns
`docs/deferred.md` this round:

- `.claude/skills/security-audit/SKILL.md` and the `security-cartographer` /
  `security-evaluator` agent definitions describe spawning those two agents
  directly, but the queue brief permits only `task-tester` children. This run
  reused the briefs through read-only `task-tester` instances (sonnet for the
  cartographer, opus for the evaluator). An interactive session should
  reconcile the skill text and the queue role constraint, or add the two
  security agents to the permitted set.
- The skill's guardrail says to record `.claude/` drift in `docs/deferred.md`;
  the task brief directs it into this deliverable so the lanes stay disjoint.
  Reconcile the two instructions.
- `scripts/codeql-alerts.ps1` does not project `dismissed_reason`,
  `dismissed_comment`, `dismissed_by`, `dismissed_at`, or the instance `ref`,
  and direct `gh` is denied in the lane, so the policy's per-alert audit trail
  (the GitHub dismissal comment plus the `codeql-dismissed` progress event)
  cannot be verified from a lane. Extend the projection, or provide an
  allow-listed read for dismissal metadata.

## Cumulative rule

A repeated or scheduled run reads this ledger first, re-verifies every prior
finding against the current tree, carries every unresolved finding forward with
refreshed `file:line` evidence, adds new findings with the next unused IDs, and
never drops, renumbers, or reuses an ID. After writing, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/security/agreed-findings.md -Prefix S`.
The audit never edits source, tests, specs, baselines, configuration, or policy,
and never dismisses or un-dismisses a CodeQL alert.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/06-security-resilience-review.md` is a
  third-party Grok pass read 2026-12-16 against `9c9444dd` (its own HEAD
  `446b28e`), reconciled at `81f8b949` in worktree `.worktrees/grok-findings`
  (branch `feat/grok-review-findings`); `9c9444dd..81f8b949` is #740–#743.
  Verifiers: `target/grok-reviews/verified/06-a.md` (1.1–1.6, 2.1–2.2),
  `06-b.md` (2.3–2.5, 3.1–3.4), `06-c.md` (4.1–4.5 and the ranking).
- **Method.** ACCEPTED only when the verifier's `file:line` evidence was
  reopened here. ADRs 0001/0002/0007/0009/0017/0021 decide design; the Microsoft
  ODBC reference decides ODBC behavior; Microsoft's WinHTTP option-flags page
  decides the redirect default. No source, test, spec, baseline, or
  configuration changed. `G6-*` is intake-scoped; the S-series rule still
  governs S1–S5.
- **Dedupe and counts.** `docs/deferred.md` (grepped), the four other ledgers,
  and the pending `10-*` tasks; topic 05's FFI/ABI/panic items are not absorbed.
  22 findings: 10 accepted, 7 accepted-partial, 2 by-design, 1 already-fixed,
  2 already-queued; two new lane-2 tasks plus four extensions. Line numbers are
  current `81f8b949`.

### G6-1 — accepted-partial — High — raw connection string crosses the wire twice
- **Evidence.** `auth_config_request` copies the string
  (`sdk/src/odbc/auth.rs:904-908`); `connect.rs:440` sends it before the family
  is chosen and `:597` again; `forwarded` is DSN-completed
  (`connect.rs:242-244`); only the echo is redacted (`auth.rs:1226`).
- **Correction.** `:206-208` forbids secrets on the wire, but `:209-211` and
  decision 4 (`:245-248`) require the raw string, so the ADR contradicts itself
  and the code follows decision 4. High stands for a logging sidecar.
- **Disposition.** `10-secrets-auth` Part 1: `wire_connection_string()` at
  `connect.rs:440,597`; ADR 0009 amendment; sentinel ABI test.
- **Status update (2026-12-24, `structured-auth-mandatory`):** the legacy
  connection-string credential path is resolved. `wire_connection_string`
  drops all seven secret keys (`OAuth2ClientSecret`, `OAuth2RefreshToken`,
  `OAuth2AccessToken`, `CertificatePassword`, `PWD`, `ApiKey`, `AccessToken`)
  unconditionally at the `auth_config` and `connect` send sites, and Basic
  (`UID`/`PWD`) requires `supports_auth_material` (else `IM001` before
  `auth_config` or `connect`); a UID-only or anonymous connect carries no
  secret. `browse_connect` keeps `PWD`, `ApiKey`, and `AccessToken` in
  `in_connection_string` because `BrowseConnectRequest` has no auth material
  field; that residual is `DEF-2026-12-24-browse-connect-pwd-residual` (ADR
  0009 decision 9).

### G6-2 — resolved by contract — High — sidecar can remap token-response field names
- **Evidence.** `from_provider` adopts the sidecar's names
  (`sdk/src/oauth/config.rs:82-115`); `validate` (`:117-143`) rejects only
  empty, >128 bytes, control characters, `"error"`, and duplicates, so
  `access_token = "refresh_token"` passes and `token.rs:219-234` sends the IdP
  refresh token as `OAuth2Auth.access_token`.
- **Correction.** None material; the review is correct.
- **Disposition.** Resolved by contract in `8-oauth-sidecar-config` (owner
  decision 2026-12-17): the sidecar is the only source of
  `token_response_fields`, and an effective name may not reuse another slot's
  reserved RFC 6749 default name (`access_token`, `token_type`, `expires_in`,
  `refresh_token`, `scope`), so `access_token="refresh_token"` is `IM001`
  before any token request (ADR 0009 decision 4; `oauth-flows.md` §1/§3;
  `auth-wire.md` §4). Implemented by `3fdd0ef6`: the reserved cross-name check
  in `TokenResponseFields::validate` (`sdk/src/oauth/config.rs`), its unit
  matrix, and the end-to-end conformance tests.

### G6-3 — by-design — Medium — sidecar-chosen endpoints, scope, and discovery URL (SSRF)
- **Evidence.** `merge_provider_defaults` fills endpoints, client id,
  `OAuth2Scope` (`sdk/src/odbc/auth.rs:1009-1050,1030`), and `discovery_url`
  (`:1041-1044`) when the app omitted them; the only check is `require_https`
  (`sdk/src/oauth/config.rs:479-484`). `discovery.rs:288-306` fetches a sidecar
  URL verbatim and `:501-507` adopts its issuer with no match.
- **Correction.** ADR 0009 decision 4 (`:304-309`) and `:324-336` bless
  sidecar-filled endpoints when the app leaves them absent, so endpoint fill is
  by design. The unrecorded gaps are SSRF (the host GETs/POSTs to a
  sidecar-chosen host from inside the BI process), scope widening, and POSTing
  an app client secret to a sidecar-chosen URL. Medium; the review's High
  over-rates a recorded decision.
- **Disposition.** Accepted by design under the sidecar-authoritative owner
  decision (2026-12-17, `8-oauth-sidecar-config`): the sidecar is the
  admin-configured source of truth for OAuth2 provider and client
  configuration, so the host must use its endpoints, discovery URL, scope, and
  client id. The connection-string/DSN provider keys are rejected `IM001` by
  presence, so an application cannot override or widen the admin configuration;
  every provided provider value is validated fail-closed (`IM001`), endpoints
  and `discovery_url` must be `https`, the fetched document's endpoints must be
  `https` (`HY000`), and the issuer must match (`IM001`). Secrets stay
  host-side: the sidecar never supplies a client secret, refresh token, or
  access token, and the host posts the application's `OAuth2ClientSecret` only
  to the admin-configured token endpoint. The residual SSRF surface is the
  admin-configured sidecar itself, which is the trust boundary (ADR 0009
  decision 4; `docs/sidecar-guide.md` §5).

### G6-4 — accepted — Medium — WinHTTP redirect policy is not pinned
- **Evidence.** `sdk/src/platform/winhttp.rs:126-136` sets only
  `WINHTTP_OPTION_PROXY`; the file has no `WINHTTP_OPTION_REDIRECT_POLICY` or
  `WINHTTP_OPTION_DISABLE_FEATURE`, and `WinHttpReceiveResponse` (`:215`)
  follows redirects before `query_status` (`:379`). Microsoft documents
  `DISALLOW_HTTPS_TO_HTTP` as the default, so https→https is followed and a
  307/308 can re-POST the form body.
- **Correction.** The default is correctly flagged; the 307 body-resend is
  unverified without a test (the review says so). Medium because with G6-2/G6-3
  it is an exfiltration chain.
- **Disposition.** `10-secrets-auth` Part 3:
  `WINHTTP_OPTION_DISABLE_FEATURE` + `WINHTTP_DISABLE_REDIRECTS` after
  `WinHttpOpenRequest` (`:157`); 3xx is `AuthError::protocol`; 307 test.

### G6-5 — accepted-partial — Low — secrets in non-zeroized buffers
- **Evidence.** `grpc.rs:377` clones the whole `Request`; the bearer
  `AsciiMetadataValue` lives for the session with no `set_sensitive`
  (`:330-339`); `read_material`/`read_token_file` return plain buffers
  (`transport.rs:614-618,701-716`); the WinHTTP body holds the token JSON
  (`winhttp.rs:400-426`); prost auth messages derive `Debug` with no
  `skip_debug` (`crates/flex-odbc-proto/build.rs:43-46`). The unlisted fifth
  site is the OAuth form (`token.rs:79,139`; `oauth/http.rs:134-140`).
- **Correction.** Two of the review's four items are already fixed: the bearer
  `String` is zeroized (`grpc.rs:274-289`, #595/S3) and the token file is
  `Secret`-wrapped (`transport.rs:701-716`, #740). Medium over-rates the rest;
  S3 rated it low.
- **Disposition.** `10-secrets-auth` Part 4: send by value (already landed in
  `fdbaccda`), `set_sensitive`, `Zeroizing` buffers, `skip_debug` plus
  redacting `Debug`, zeroize form fields.
- **Status update (2026-12-24, OOB fix):** the tonic `AsciiMetadataValue`
  Zeroize limitation is resolved (PR #987, commit `e74447dc`): `token_metadata`
  backs the bearer metadata with a `Zeroizing<Vec<u8>>` owner via
  `Bytes::from_owner`, so the header bytes are wiped when the last clone drops;
  `set_sensitive(true)` stays set. The other Part 4 items landed:
  `set_sensitive(true)` (`sdk/src/ipc/grpc.rs`), `Zeroizing` buffers and form
  fields (`sdk/src/oauth/http.rs`), and `skip_debug` plus redacting `Debug`
  for the auth messages (`crates/flex-odbc-proto/build.rs`).

### G6-6 — accepted — Low–Medium — `RequestContext` Debug carries the raw connection string
- **Evidence.** `#[derive(Debug, Clone, Copy)]` with
  `pub connection_string: Option<&'a str>`
  (`crates/flex-odbc-server/src/authorization.rs:34-44`), filled at `:136-141`;
  `format_audit_line` (`:231-248`) omits it, but a policy can still log Debug.
- **Correction.** No policy ships and the samples install `None`, so this is
  third-party-policy risk only. Low–Medium, not Medium.
- **Disposition.** `10-secrets-auth` Part 1: hand-written `Debug` printing
  `Some("<redacted>")`; one redactor serves G6-1 and G6-6.

### G6-7 — accepted (mint, echo) / by-design (argv) — Low — launch token and launch-arg diagnostics
- **Evidence.** `TOKEN_FIRST + byte % 94` (`sdk/src/launcher.rs:63-64,84-88`) is
  a real bias (256 mod 94 = 68) and `token_bytes` is never wiped;
  `InvalidLaunchArgs`/`InvalidLaunchPath` render the full registry text
  (`sdk/src/error.rs:49,57`). The custom-scheme callback helper that received
  the callback URI with `code`/`state` on argv
  (`crates/flex-odbc-oauth-callback/src/main.rs:18-28`) was removed by
  `8-remove-oauth-custom-scheme` (owner decision 2026-12-17).
- **Correction.** Entropy is ~209 bits, so the bias is not a practical break.
  The helper argv finding no longer applies: the helper is removed.
- **Disposition.** `10-secrets-auth` Part 5: rejection sampling or base64url,
  `token_bytes.zeroize()`, echo only the reason or redact `=`-values. The
  helper argv item is superseded by `8-remove-oauth-custom-scheme`.

### G6-8 — already-fixed / by-design — Info — constant-time length and `PWD` echo
- **Evidence.** `constant_time_eq` folds every byte with one final test
  (`crates/flex-odbc-server/src/config.rs:129-151`, #604/S4); the length
  early-return is deliberate and documented, and tokens are fixed 32 chars.
  `echo_connection_string` (`sdk/src/odbc/auth.rs:1212-1260`) echoes `PWD` by
  ADR 0009 decision 9 and ADR 0011 decision 9; OAuth keys are masked.
- **Correction.** The review rates both Low; the length leak is Info and the
  echo is documented. S4's status is updated in place above.
- **Disposition.** No task.

### G6-9 — already-queued — Medium — auth after a 64 MiB decode, no connection cap, session before TLS
- **Evidence.** `service.rs:176-180` authorizes after decode; `server.rs:174-176`
  sets `max_decoding_message_size`; `server.rs:85-97` creates a session on
  accept and only increments `live`; `server.rs:192-201` sets only `tls_config`;
  `idle_watch` (`:298-316`) never fires while connected.
- **Correction.** Medium, not High: nothing deploys a network-exposed sidecar
  and the default bind is loopback. Already queued verbatim.
- **Disposition.** `10-server-resource-bounds` (no new task).

### G6-10 — accepted — Medium — no h2/TCP keepalive; `None` deadlines wait forever (host)
- **Evidence.** `tls_endpoint` sets only `.connect_timeout(CONNECT_TIMEOUT)`
  (`sdk/src/ipc/grpc.rs:133-146`; plaintext `:80-82`); no
  `http2_keep_alive_*`/`tcp_keepalive`. `sidecar.rs:218-232` documents "`None`
  waits without a deadline" and `session.rs:417-431` calls `recv()` with no
  bound. `SQL_ATTR_QUERY_TIMEOUT = 0` maps to `None`
  (`sdk/src/odbc/attributes.rs:250,313-315`); `login_deadline` is also `None` by
  default.
- **Correction.** The review is right; the server half is already in
  `10-server-resource-bounds`, the host half is unrecorded. Medium
  (availability).
- **Disposition.** `10-transport-runtime` (extend): host keepalive plus a
  transport backstop deadline.

### G6-11 — already-queued — Medium — hello/cancel bypass the busy rule; cancelled work keeps running
- **Evidence.** `service.rs:80,91` `begin_call(id, !is_hello)`; `:111-113`
  `spawn_blocking`; `:121` drops the guard; `session.rs:158` skips `Busy` for a
  non-data call; `session.rs:194-225` holds `lock(&self.handler)` for the call.
- **Correction.** Already queued twice (`10-server-resource-bounds` hello;
  `10-call-lifetime` Part 2/3 slot). The review missed the RPC-drop path: the
  guard is a local of `dispatch`, so it drops when the RPC future is dropped
  with no `CancelRequest`; `Cancel` also runs before the policy (`:75-77`).
  Medium, not High.
- **Disposition.** Extend `10-server-resource-bounds` (hello cap) and
  `10-call-lifetime` Part 3 (RPC-drop path, per-call deadline). No new task.

### G6-12 — accepted — Low — server does not check `Request.protocol_version`
- **Evidence.** `service.rs:70-147` never reads `request.protocol_version`; the
  only uses write the constant into replies (`:161,255`). The host checks at
  `grpc.rs:516` and `sidecar.rs:299`; ADR 0001 §3 requires a protocol error.
- **Correction.** None; the review is right.
- **Disposition.** `10-server-resource-bounds` (extend): one check at the top of
  `dispatch`, a sidecar-guide bullet, and a server unit test.

### G6-13 — accepted — Low–Medium — diagnostic text has no length bound
- **Evidence.** `DiagSink::set`/`push` store `message.into()` with no cap
  (`sdk/src/odbc/diag.rs:69-105`; `MAX_RECORDS = 16` bounds count only).
  `response.rs:51` formats a second `String`; `diag.rs:120-122` clones every
  message per `SQLGetDiagRec` (`ffi/diagnostics.rs:32,82,128,238`);
  `grpc.rs:562-568` copies `status.message()`.
- **Correction.** Worse than the review states: a 64 MiB message is held twice
  per failed call and copied per diagnostic call.
- **Disposition.** `10-wire-evolution` (extend): 4 KiB truncation on a char
  boundary, control-character stripping except `\n`/`\t`, and a borrow/copy of
  only the requested record.

### G6-14 — accepted — High — unbounded normalizer recursion and quadratic rescans
- **Evidence.** Five recursion sites: `mappings.rs:256` (`rewrite_count_big`),
  `:365`, `:374`, `:396`, `:414`; `map_escape` rescans at `:320`; `escape_span`
  (`:286-315`) and `find_matching_paren` (`:454-477`) walk to the end on no
  match. Six entrypoints: `statement.rs:551,614,772,848` and
  `connection.rs:1263,1365`; no depth cap and no fuzz target.
- **Correction.** The review's scale is wrong in both directions: measured
  overflow at ~3,000 nested `{fn` levels (~24 KB, 8 units per level), not tens
  of thousands; it omits `SQLNativeSql[W]` and the unterminated-`COUNT_BIG(`
  quadratic trigger. High stands and is more exploitable.
- **Disposition.** `10-sql-rewrite-safety` Part 2: `MAX_ESCAPE_DEPTH` with
  pass-through, an O(n) brace/paren match table, a fuzz target, and a
  10k-nesting regression.

### G6-15 — accepted-partial — Medium — bracket subscript corruption; dialect gaps by design
- **Evidence.** `engine.rs:64-109,78-81` starts a `BracketIdentifier` at any
  `[`; `mappings.rs:188-192` rewrites every terminated bracket, so
  `ARRAY[1,2]` → `ARRAY"1,2"` and `m['k']` → `m"'k'"`. `skip_quoted`
  (`:130-144`) has no backslash escape; `$tag$` and MySQL `#` are unknown.
- **Correction.** The review misquotes ADR 0017: §2 passes only unrecognized
  text through and §3 maps `[identifier]` → `"identifier"`; the defect is a
  subscript wrongly recognized as an identifier. The dollar-quote/backslash gaps
  need a PG/MySQL backend, excluded by the ODBC-only corpus
  (`docs/deferred.md:477-478`); a framework limitation, not a corpus defect.
- **Disposition.** `10-sql-rewrite-safety` Part 1 (absorbs the held
  `10-normalizer-bracket-context`): context-aware bracket recognition, goldens,
  and an ADR 0017 §3 plus sidecar-guide amendment. No dialect opt-in (reverses
  ADR 0017 §7).

### G6-16 — accepted-partial — Low — ANSI double decode and lone-surrogate loss
- **Evidence.** `mappings.rs:74-80` decodes, normalizes, converts with
  `String::from_utf16_lossy`, and re-encodes; `statement.rs:551-552` decodes
  again. `platform.rs:1353-1386` uses flags 0; `:1398-1445` encodes with
  best-fit. The wide path runs `from_utf16_lossy` at `statement.rs:615`.
- **Correction.** The second decode cannot lose bytes (it decodes valid ACP
  output); the first round trip loses only invalid CP_ACP input. The reachable
  loss the review missed is the wide path: a lone surrogate becomes U+FFFD,
  contradicting ADR 0017 §2 and `docs/deferred.md:431`.
- **Disposition.** `10-sql-rewrite-safety` Part 3: normalize once;
  `MB_ERR_INVALID_CHARS` + `22018`; correct ADR 0017 §2 and the deferred text.

### G6-17 — by-design — Low — `{fn <any>(…)}` drops braces with no allowlist
- **Evidence.** `mappings.rs:392-397` drops the braces, but ADR 0017 §3 line 93
  mandates it and `mappings.rs:819-832` pins `{fn UCASE([a])}` → `UCASE("a")`.
  Braces are validated by `escape_span`; only the name has no allowlist, which
  is the ADR's "any other function" rule.
- **Correction.** The review frames a documented decision as a defect. An ODBC
  scalar map (`UCASE→UPPER`, `IFNULL→COALESCE`) is a new ADR decision.
- **Disposition.** No task.

### G6-18 — accepted — Medium — TOP rewrite duplicates OFFSET/FETCH/LIMIT
- **Evidence.** `top_rewrite` calls `has_top_level_disqualifier`
  (`mappings.rs:152-156`), which checks only `;`, `UNION`/`EXCEPT`/`INTERSECT`,
  `OPTION`, `FOR` (`:509-539`) and a trailing line comment; it does not
  disqualify an existing `OFFSET`/`FETCH`/`LIMIT` or a second `TOP`. `SELECT TOP
  5 … OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY` becomes invalid SQL with two FETCH
  clauses.
- **Correction.** The review missed this; a correctness bug (invalid SQL).
- **Disposition.** `10-sql-rewrite-safety` Part 4: disqualify on a top-level
  `OFFSET`/`FETCH`/`LIMIT`/second `TOP`; golden.

### G6-19 — accepted-partial — Low — env-var seams compiled into release
- **Evidence.** Three path-moving variables, not two: `FLEX_ODBC_ODBCINST_ROOT`
  (`sdk/src/config.rs:35,275-283`), `FLEX_ODBC_OAUTH_CACHE_ROOT`
  (`sdk/src/platform.rs:49,139-156`), and `FLEX_ODBC_ODBCINI_ROOT`
  (`sdk/src/setup_engine/registry.rs:23,92-95`). `FLEX_ODBC_SCHEME_ROOT` was
  removed with the custom-scheme redirect removal
  (`8-remove-oauth-custom-scheme`, owner decision 2026-12-17).
- **Correction.** The code matches the documented deployment/test seam
  (ADR 0007:141, ADR 0021:86, CLAUDE.md; ADR 0005:234 calls `ODBCINI_ROOT`
  test-only). The cache-swap detail is refuted: DPAPI user-scope blobs
  cannot be decrypted by another user; only deletion/DoS is possible.
- **Disposition.** No task (documented seam). Ledger note: `ODBCINI_ROOT` is
  broader than its ADR; a future consistency change. `FLEX_ODBC_SCHEME_ROOT`
  is removed with the custom-scheme redirect removal.

### G6-20 — accepted — Low–Medium — launch and pipe trust hardening
- **Evidence.** `validate_launch_path` checks absolute/exists/is_file only
  (`sdk/src/config.rs:570-587`); the spawn path (`launcher.rs:666-704` →
  `platform.rs:1595-1621`) does no owner/DACL/signature check.
  `validate_launch_args` checks only for `{port}` (`config.rs:589-604`), so
  `--bind 0.0.0.0:{port}` passes. The OAuth pipe
  (`platform/oauth_pipe.rs:84-98`, `oauth/scheme.rs:31-38`) was removed by
  `8-remove-oauth-custom-scheme` (owner decision 2026-12-17).
- **Correction.** The review's "default DACL gives Everyone read" is false: the
  default admits the token user, SYSTEM, and Administrators, and a remote client
  has no local PID. The OAuth pipe findings are superseded by
  `8-remove-oauth-custom-scheme`; the launch-path findings remain.
- **Disposition.** `10-secrets-auth` Part 6: spawn-time owner/DACL check
  rechecked on relaunch; reject a non-loopback `--bind`. The OAuth pipe
  DACL/flags and deterministic-name items are superseded by
  `8-remove-oauth-custom-scheme`.

### G6-21 — by-design — Low — loopback listener first-connection-wins
- **Evidence.** `serve_one` accepts one socket and drops the listener
  (`sdk/src/oauth/interactive.rs:216-248`); `handle_callback` (`:250-294`)
  validates path/state and errors on mismatch.
- **Correction.** ADR 0009:879-881 and the phase-8 spec `:326-327` freeze the
  one-shot listener; "keep listening" reverses a recorded decision. Low DoS.
- **Disposition.** No task.

### G6-22 — accepted-partial — Medium — authorization policy fails open on ungoverned operations
- **Evidence.** `governed_operation` ends `_ => return None`
  (`crates/flex-odbc-server/src/authorization.rs:103-127`); `dispatch` runs the
  policy only `if let (Some(operation), Some(policy))` (`service.rs:82-89`);
  `Cancel` returns before the gate (`:75-77`); `body: None`/unknown reaches the
  handler. The same `_ => null` list is in C# `GrpcService.cs:244-270` and Java
  `GrpcService.java:224-269`.
- **Correction.** `free_cursor`, `auth_config`, and the fixed principal are
  recorded exemptions (ADR 0007 §4a `:320-326`; phase-7 spec `:73,136`), not
  fail-open defects. Genuine gaps: `set_pos` (a positioned UPDATE/DELETE
  bypasses a write-deny policy), `more_results`, `enumerate`, and `body:
  None`/unknown (no policy and no audit). Medium for `set_pos`/`enumerate`/
  unknown, Low otherwise; the mTLS-principal change needs an ADR amendment.
- **Disposition.** `10-secrets-auth` Part 7: add the three operations in Rust,
  C#, and Java; make the match exhaustive; reject `body: None` when a policy is
  configured; amend ADR 0007 §4a and the phase-7 spec first.

### Queue mapping
| G6 | Task |
|---|---|
| G6-1, G6-4, G6-5, G6-6, G6-7, G6-20, G6-22 | `10-secrets-auth` (new, lane 2) |
| G6-2, G6-3 | `8-oauth-sidecar-config` (owner decision 2026-12-17: G6-2 resolved by the reserved cross-name check contract; G6-3 accepted by design under sidecar-authoritative provider configuration) |
| G6-14, G6-15, G6-16, G6-18 | `10-sql-rewrite-safety` (new, lane 2; absorbs the held `10-normalizer-bracket-context`) |
| G6-9, G6-11, G6-12 | `10-server-resource-bounds` (extend: hello repeat, RPC-drop guard, per-call deadline, envelope version) |
| G6-10 | `10-transport-runtime` (extend) and `10-server-resource-bounds` (server half) |
| G6-13 | `10-read-path-cost` (extend Part 6) |

The RPC-drop and diagnostic-cap extensions were placed on pending tasks
(`10-server-resource-bounds`, `10-read-path-cost`) instead of the already
claimed `10-call-lifetime` and `10-wire-evolution`, because the runner builds
the PR body from the goal it read at claim time; an in-flight goal edit would
claim unimplemented scope. Both pending tasks run after the claimed ones.
| G6-8, G6-17, G6-19, G6-21 | No task (ledger only: fixed/by-design/documented seam) |

The custom-scheme parts of G6-7, G6-19, and G6-20 are superseded by
`8-remove-oauth-custom-scheme` (owner decision 2026-12-17).

Counts: **9 accepted** (G6-4, 6, 7, 10, 12, 13, 14, 18, 20), **1 resolved by
contract** (G6-2, `8-oauth-sidecar-config`), **6 accepted-partial** (G6-1, 5,
15, 16, 19, 22), **3 by-design** (G6-3, 17, 21), **1 already-fixed** (G6-8),
**2 already-queued** (G6-9, 11).

**`10-secrets-auth` implementation scope.** After `3fdd0ef6` and
`8-remove-oauth-custom-scheme`, the task lands Part 1 (wire and
`RequestContext` redaction), Part 3 (WinHTTP redirect refusal at the token,
discovery, and device consumers), Part 4 (zeroize on token paths,
`skip_debug` and redacting `Debug`, form-field zeroization including
`device_code`; send-by-value already landed in `fdbaccda`), Part 5 (launch-token
mint and `InvalidLaunchArgs` diagnostics), Part 6 (spawn-time launch-path DACL
and non-loopback `--bind` rejection), and Part 7 (governed `set_pos`,
`more_results`, and `enumerate`, `EnumerateResponse` denial, and `body: None`
rejection in Rust, C#, and Java). Part 2(a) is already satisfied on main by
`3fdd0ef6`; Part 2(b) is removed under the sidecar-authoritative model (G6-3 by
design). The custom-scheme helper and OAuth named pipe are removed and are not
part of the task.

**`10-sql-rewrite-safety` implementation scope.** The task closes G6-14, G6-15,
G6-16, and G6-18 to the extent frozen in
`docs/test-specs/phase-10/sql-rewrite-safety.md`:
- G6-15 (bracket context): a `[` starts a bracketed identifier only when the
  immediately preceding code unit is start-of-input, whitespace, or one of
  `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and
  passes through unchanged. `ARRAY[1,2]`, `arr[1]`, `m['k']`, and nested
  subscripts stay unchanged; existing bracket goldens stay green.
- G6-14 (recursion and rescans): `MAX_ESCAPE_DEPTH` (64) with verbatim
  pass-through at depth 64 and deeper; one O(n) brace/paren match table so
  `escape_span` and `find_matching_paren` are O(1); no `scan_units(content)`
  rescan in `map_escape`; an unterminated-`COUNT_BIG(` guard; a 10,000-nesting
  regression, an unterminated-`{fn` timing bound, and a `sql_normalize` fuzz
  target wired into `fuzz/Cargo.toml` and the fuzz workflow.
- G6-16 (encoding): ANSI entrypoints decode `CP_ACP` once with
  `MB_ERR_INVALID_CHARS` and post `SQL_ERROR`/`22018` on invalid input with no
  request; `SQLExecDirect`/`SQLPrepare` send the normalized `String` directly;
  `SQLNativeSql` re-encodes `CP_ACP`; wide wire entrypoints convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request; `SQLNativeSqlW` stays host-local and preserves lone surrogates.
- G6-18 (TOP disqualifiers): the `TOP` rewrite is disqualified by a top-level
  `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP`, in addition to the
  existing disqualifiers; `SELECT TOP 5 ... OFFSET 10 ROWS FETCH NEXT 5 ROWS
  ONLY` passes through unchanged.
The `.claude/rules/wire-protocol.md` edit is operator-owned and recorded in
`docs/deferred.md` (2026-12-18).
