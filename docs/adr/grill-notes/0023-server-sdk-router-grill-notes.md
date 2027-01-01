# ADR 0023 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-18. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the Microsoft ODBC
  reference pages, the repository rules, and the existing ADRs;
- code-impact — verified every claim about current code (file:line), the
  affected call sites, tests, samples, and wire/proto impact;
- adversarial — attacked the decision itself: alternatives, failure modes,
  migration and rollback, the dual-path and removal criterion, security, cost,
  and what the ADR leaves open.

One counter-round; the architect resolved every challenge. All three lenses
conceded every first-pass challenge in the counter-round; no new challenge was
raised.

## Outcome

32 challenges: 32 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | The ADR cites ADR 0015 §4 for the "HYC00, never IM001" rule; §4 is the harness skip (which accepts either), and §6 is the rule. | resolved — both citations now point to ADR 0015 §6, noting §4's harness skip accepts either `HYC00` or `IM001`. | §1, §6 |
| G2 | reference | The header `Amends` names ADR 0007 decision 2, but the body says the decision is unchanged; the header and body disagree. | resolved — `Amends` names ADR 0015 §6 only; §6 states ADR 0007 decision 2 is unchanged (the Router is an additional surface on the `SessionHandler` boundary). | Header, §6 |
| G3 | reference | The ADR says the Router uses `Operation::of` for the authorization context and audit, but authorization runs in `service.rs`/`authorization.rs`, not the Router. | resolved — the Router does not authorize and does not call `Operation::of`; `service.rs`/`authorization.rs` keep the authorization context and audit, and the Router's exhaustive `request::Body` match is the dispatch drift guard. | §2, §4, §6 |
| G4 | reference | `ConnectionBackend::connected_count` defaults to 0, which violates ADR 0021 decision 7 (a connected session counts as activity). | resolved — `connected_count` is a required method (no default); the Router delegates to it and an idle-watcher test is added. | §1, §5, Consequences |
| G5 | reference | The ADR does not distinguish the server's `HYT00` call-timeout reply from the host's `HYT01` connection-timeout mapping. | resolved — §4 states the server's `call_timeout` reply is `HYT00`, the host maps connection-timeout deadlines to `HYT01` (`sdk/src/odbc/response.rs:33`), and the server SDK does not generate `HYT01`. | §4 |
| G6 | reference | `HY092` for a malformed attribute scope is the sample's behavior, not reference-derived; the reference defines `HY092` as an invalid attribute/option identifier and the wire rule treats a malformed value as `HY000`. | resolved — §2 states `HY092` is the sample's existing behavior (not reference-derived), notes the reference and wire-rule definitions, and keeps it in stage 1. | §2 |
| G7 | reference | The `08001` reply for protocol version and missing body lacks an authority citation. | resolved — §2 cites the wire rule / ADR 0007 §3 (`08001` for channel, authentication, protocol, or malformed-reply failures) and the sample's existing behavior. | §2 |
| G8 | reference | An absent `EnumerationBackend` should answer `EnumerateResponse { supported: false, ... }` (the normal "not offered" answer per ADR 0019 §2/§4), not a `HYC00` error. | resolved — §2 specifies `EnumerateResponse { supported: false, success: false, sql_state: "", error_message: "", ... }`; the host maps it to Unsupported. | §2, §6 |
| G9 | reference | The Context omits several anchors required by the contract spec §2.1 (`session.rs:504`, `service.rs:61`, `:110-126`, `:99-108`, `server.rs:30/42/177`, `build.rs:101`, `proto/driver.proto:82-93/112-131`, `grpc.rs:239/253/268/292`, C# `:15`/`:102-105`, Java `:28`/`:116-124`, docs sub-anchors). | resolved — the omitted anchors are added to the Context. | Context |
| G10 | reference | The Consequences omit the compatibility shim cost. | resolved — Consequences and §3 state the SDK carries both surfaces and `Router` must keep implementing `SessionHandler`; no adapter is needed for old handlers. | §3, Consequences |
| G11 | code-impact | Deriving `supports_set_pos` from `SetPosBackend` flips the sample's hello bit: the sample advertises `supports_set_pos: true` (`response_factory.rs:242`) but `CsvBackend` does not implement `set_pos`. | resolved — the sample does not register `SetPosBackend`, so `supports_set_pos` becomes false and `SQLSetPos` is derived into `unimplemented_functions`; the hello test is updated. This is an intentional correction of a false advertisement; the wire protocol is unchanged. | §5, Consequences, Follow-ups |
| G12 | code-impact | The Router's `Cancel` arm as drafted returns `accepted: true, success: true`, changing the sample's direct-path refusal (`accepted: false, success: false, sql_state: "HYC00"`). | resolved — the Router preserves the sample's refusal for direct `SessionHandler` callers; on the gRPC path `service.rs:85-87`/`:214-231` intercepts cancel and answers `accepted: true, success: true` (ADR 0002 decision 5). No direct-path behavior change; a test is added. | §2, §5 |
| G13 | code-impact | The ADR says the Router uses `Operation::of` for authorization, which is false. | resolved — same as G3: authorization stays in `service.rs`/`authorization.rs`; the Router's exhaustive match is the dispatch drift guard. | §2, §4, §6 |
| G14 | code-impact | `free_env` is called on the `free_env` request and again from `SessionHandler::close`, so the backend method is called twice. | resolved — §1 states `free_env` must be idempotent (the current sample's `free_env` clears tokens and is idempotent); a test is added. | §1, §5, Consequences |
| G15 | code-impact | The Router's protocol-version and missing-body `08001` replies are unreachable on gRPC: `service.rs:62-64` handles protocol version and `:111-114` handles missing body when a policy is configured. | resolved — §2 states `service.rs` is authoritative for protocol version and, with a policy, missing body before authorization; the Router's arms are for direct `SessionHandler` callers (and missing body on gRPC only when no policy is configured). | §2 |
| G16 | code-impact | The C# and Java router line ranges are off. | resolved — corrected to `:30-393` (C#) and `:45-427` (Java). | Context |
| G17 | code-impact | `RouterSessionFactory<F>` needs `Send + Sync + 'static` bounds and a defined error type. | resolved — `F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static`; `RouterError` is defined (`Display + Error`); `SessionFactory::create` maps it to `String` via `to_string()`. | §2 |
| G18 | adversarial | The authorization claim is false: the Router does not authorize. | resolved — same as G3/G13. | §2, §4, §6 |
| G19 | adversarial | The `supports_set_pos` flip is an unannounced behavior change. | resolved — same as G11; the ADR states the intentional correction and the alternative (implement `SetPosBackend` to keep the bit). | §5, Consequences |
| G20 | adversarial | An absent optional capability's `HYC00` is not derived or validated against `unimplemented_functions`; the harness fails an undeclared `HYC00`. | resolved — §1 derives the ODBC function names for absent `CatalogBackend` (10), `AttributeBackend` (4), `InfoBackend` (`SQLGetInfo`), and `SetPosBackend` (`SQLSetPos`) into `unimplemented_functions`, merged and deduplicated with `Capabilities.unimplemented_functions`; the other optional capabilities are capability-bit-gated. | §1, §2 |
| G21 | adversarial | `RouterSessionFactory` takes `Result<Router, String>` while `RouterBuilder::build` returns `RouterError`; `RouterError` is undefined. | resolved — same as G17; `RouterError` is defined and the factory takes `Result<Router, RouterError>`. | §2 |
| G22 | adversarial | `Shared<B>`'s mutex can be poisoned and is not re-entrant. | resolved — `Shared<B>` recovers from poisoning like `session::lock` (`unwrap_or_else(|poisoned| poisoned.into_inner())`); it is not re-entrant; the application must not clone it outside the Router or hold the lock across calls; the SDK runs one call at a time per session. | §1, Consequences |
| G23 | adversarial | The protocol-version and missing-body layer authority is ambiguous between `service.rs` and the Router. | resolved — same as G15: `service.rs` is authoritative; the Router's arms are for direct callers. | §2 |
| G24 | adversarial | `free_env` is called twice (request and `close`). | resolved — same as G14: idempotency is required and tested. | §1, §5, Consequences |
| G25 | adversarial | The `Enumerate` shape fix and the direct-call cancel change are intentional behavior changes that must be listed. | resolved — the `Enumerate` shape fix is listed as intentional (the test is updated); the direct-call cancel refusal is preserved (G12), so no cancel behavior change. | §5, Consequences |
| G26 | adversarial | An absent-capability `HYC00` bypasses the sample's `08003` connection-state gate. | resolved — §1 states the absent-capability `HYC00` is unconditional (the Router does not know the connection state); a backend wanting the `08003` gate implements the capability trait and returns `08003` itself; the sample implements `CatalogBackend`/`AttributeBackend`/`InfoBackend`, so its gate is unchanged. | §1 |
| G27 | adversarial | Scope validation order versus the absent-`AttributeBackend` `HYC00` is unspecified. | resolved — §2 puts scope validation before the absent-`AttributeBackend` check: an invalid scope is `HY092` regardless of registration. | §2 |
| G28 | adversarial | The behavior bits are unverified, and `supports_cancel` is a free field while the cancel arm does not check it. | resolved — §2 states the behavior bits and `unimplemented_functions` are unverified application declarations; `supports_cancel` is only the hello advertisement (overwritten by `ServerConfig.advertise_cancel` on gRPC); the Router's cancel arm does not check it. | §2 |
| G29 | adversarial | The test corpus omits `connected_count`/idle-watcher, `close`/`free_env` idempotency, and `Shared<B>` poisoning/re-entrancy. | resolved — §5 adds tests for `connected_count` delegation and the ADR 0021 idle-watcher behavior, `Router::close`/`free_env` idempotency, and `Shared<B>` poisoning and re-entrancy. | §5 |
| G30 | adversarial | The sample's hardcoded `auth_config` and `refresh_auth` mapping are unspecified. | resolved — §5 gives the sample's trait mapping: the hardcoded `auth_config` moves into an `AuthConfigBackend` implementation returning `ResponseFactory::auth_config()`; `CsvBackend::refresh_auth` implements `AuthRefreshBackend`; `CsvBackend`'s catalog/attribute/info methods implement `CatalogBackend`/`AttributeBackend`/`InfoBackend`; no `SetPosBackend`/`EnumerationBackend`. | §5 |
| G31 | adversarial | The removal criterion is conditional and the end state of `SessionHandler`/`SessionFactory` is unclear. | resolved — §5 states `SessionHandler`/`SessionFactory` are the permanent low-level extension point unless a future ADR deprecates them; the one-release window is dropped; the removal criterion applies to the sample `Backend`/`RequestRouter` (stage 1) and the C#/Java surfaces (stage 2). | §5 |
| G32 | adversarial | The hello mapping omits `version = PROTOCOL_VERSION` and the full `Capabilities`-to-`HelloResponse` field list. | resolved — §2 gives the complete mapping, including `version = PROTOCOL_VERSION` (the SDK constant; `Capabilities` has no version field). | §2 |
