# Server-side authorization decision point (Phase 7)

Task: `7-grpc-authorization-policy`. Branch: `feat/grpc-authorization-policy`. Frozen contract for the coder; the architect owns this file. No ODBC entrypoint and no SQL Server capture exist: `task-tester` adds no `tools/sqlserver-baseline/` scenario, no `REQUIRED_SCENARIOS` entry, no replay assertion, and no `test-data/expected/*` change. Normative sources, committed at `0a869e09`: ADR 0007 §4a, ADR 0008 decision 9, `docs/developer/sidecar-guide.md` §5a. The oracle is the tests below.

## Reference

https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

## Reference digest

Verbatim from the page above. It is an SQLSTATE appendix, not a function page, so it has no Returns or argument table; its SQLSTATE rows and class rules are the applicable reference.

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| 28000 | Invalid authorization specification | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| 42000 | Syntax error or access violation | **SQLBulkOperations** **SQLExecDirect** **SQLExecute** **SQLParamData** **SQLPrepare** **SQLSetPos** |

"The character string value returned for an SQLSTATE consists of a two-character class value followed by a three-character subclass value. A class value of "01" indicates a warning and is accompanied by a return code of SQL_SUCCESS_WITH_INFO. Class values other than "01," except for the class "IM," indicate an error and are accompanied by a return value of SQL_ERROR. The class "IM" is specific to warnings and errors that derive from the implementation of ODBC itself. The subclass value "000" in any class indicates that there is no subclass for that SQLSTATE."

A denial uses `42000` and never `28000`: ADR 0007 §4a reserves `28000` because the host treats it as an OAuth2 access-token rejection.

## 1. Public SDK shapes

Rust (`crates/flex-odbc-server`):

```rust
pub enum AuthMethod { BearerToken, MutualTls, BearerTokenAndMutualTls } // as_str(): bearer_token | mutual_tls | bearer_token+mutual_tls
pub struct RequestContext<'a> { pub method: AuthMethod, pub principal: &'a str,
    pub operation: &'static str, pub connection_id: Option<u64>,
    pub statement_id: Option<u64>, pub connection_string: Option<&'a str> } // string only for "connect"
pub struct Decision { /* allow: bool; reason: Option<String> */ }
impl Decision { pub fn allow() -> Self; pub fn deny(reason: impl Into<String>) -> Self; }
pub trait AuthorizationPolicy: Send + Sync + 'static {
    fn decide(&self, context: &RequestContext<'_>) -> Decision; }
pub struct ServerConfig { pub principal: String /* default "sidecar" */,
    pub policy: Option<Arc<dyn AuthorizationPolicy>> /* None: allow all, no audit */,
    /* existing fields unchanged */ }
```

C# (`samples/csharp-sample`):

```csharp
internal enum AuthMethod { BearerToken, MutualTls, BearerTokenAndMutualTls }
internal sealed record RequestContext(AuthMethod Method, string Principal,
    string Operation, ulong? ConnectionId, ulong? StatementId, string? ConnectionString);
internal sealed record Decision(bool Allowed, string? Reason) { // dispatch reads decision.Allowed
    public static Decision Allow(); public static Decision Deny(string reason); }
internal interface IAuthorizationPolicy { Decision Decide(RequestContext context); }
// GrpcServerConfig gains: IAuthorizationPolicy? Policy; string Principal = "sidecar";
```

Java (`samples/java-sample`):

```java
public enum AuthMethod { BEARER_TOKEN, MUTUAL_TLS, BEARER_TOKEN_AND_MUTUAL_TLS;
    public String wireName(); } // bearer_token | mutual_tls | bearer_token+mutual_tls
public record RequestContext(AuthMethod method, String principal, String operation,
    Long connectionId, Long statementId, String connectionString) {}
public record Decision(boolean allowed, String reason) { // dispatch reads decision.allowed()
    public static Decision allow(); public static Decision deny(String reason); }
public interface AuthorizationPolicy { Decision decide(RequestContext context); }
// GrpcServerConfig gains: AuthorizationPolicy policy; String principal (default "sidecar");
```

`AuthMethod` is derived from the listener credentials: token only `bearer_token`, client CA only `mutual_tls`, both `bearer_token+mutual_tls`. Visibility follows each sample's convention (C# `internal` plus `InternalsVisibleTo("Sidecar.Tests")`; Java `public`). The policy attaches to the listener config, is never per session, and never touches the wire.

## 2. Governed and exempt operations

The policy is consulted after transport authentication and before the application session, keyed by the frozen proto entry name:

| Governed | Exempt (always dispatched) |
|---|---|
| `connect`, `prepare`, `execute`, `exec_direct`, `fetch`, `get_info`, `get_tables`, `get_columns`, `get_primary_keys`, `get_foreign_keys`, `get_statistics`, `get_procedures`, `get_procedure_columns`, `get_table_privileges`, `get_column_privileges`, `get_special_columns`, `describe_param`, `set_attribute`, `get_attribute`, `refresh_auth`, `set_pos`, `more_results`, `enumerate` | `hello`, `alloc_env`, `free_env`, `set_env_attr`, `alloc_connect`, `disconnect`, `free_connect`, `free_stmt`, `free_cursor`, `auth_config`, `cancel` |

The classification is exhaustive: every `Request` body variant is governed or exempt, with no catch-all arm, so a new variant is a compile error until it is classified. With a policy configured, a request whose body is unset (or otherwise unclassified) is rejected with gRPC `InvalidArgument` before the handler and writes no audit line; without a policy it dispatches as before.

No policy: every governed request is allowed and no audit line is written (pre-authorization behavior). `cancel` is exempt, so a deny cannot strand a session; lifecycle and teardown always run.

## 3. Expected outcomes (denial)

A deny is an ordinary `Response` (never a gRPC `Status`), echoes `request_id`, sets `protocol_version = 1`, and uses the fixed message `Request denied by the server authorization policy` with `sql_state = "42000"`. The policy reason is audit-only and never crosses the wire.

| Reply family | Entries | Required body |
|---|---|---|
| `OperationResponse` | `connect`, `prepare`, `execute`, `exec_direct`, `fetch`, all catalog, `set_pos`, `more_results` | `success=false`, `status=OPERATION_STATUS_ERROR`, `sql_state="42000"`, fixed `error_message`; no result/page/ids |
| `GetInfoResponse` | `get_info` | `success=false`, `sql_state="42000"`, fixed `error_message`, no `value` |
| `DescribeParamResponse` | `describe_param` | `success=false`, `sql_state="42000"`, fixed `error_message`, no `parameter` |
| `AttributeResponse` | `set_attribute`, `get_attribute` | `success=false`, `status=OPERATION_STATUS_ERROR`, `sql_state="42000"`, fixed `error_message`, no `value` |
| `RefreshAuthResponse` | `refresh_auth` | `success=false`, `sql_state="42000"`, fixed `error_message` (no `status` field) |
| `EnumerateResponse` | `enumerate` | `supported=true`, `success=false`, `sql_state="42000"`, fixed `error_message`, no names |

The session stays usable after a deny: no in-flight id is registered, no statement/cursor slot is consumed, and the next allowed governed call succeeds.

## 4. Audit line and dispatch order

With a policy configured, one stderr line per decision (allow and deny), exact field order:

```text
<prefix> authorization decision=<allow|deny> principal=<name> method=<method> operation=<name> connection_id=<id|-> statement_id=<id|-> reason=<text|->
```

Prefixes: Rust `flex-odbc-server`, C# `csharp-sidecar`, Java `java-sidecar`. Ids are decimal, `-` when the request carries none; allow has reason `-`. Sanitize principal and reason: replace control characters (U+0000–U+001F, U+007F) with `?`, replace ASCII space in `principal` with `?` (it sits mid-line), truncate each to 128 characters, render an empty value as `-`. The line never contains the bearer token, `authorization` metadata, PEM or key bytes, the connection string, or any credential. No policy: no line; exempt entries have no decision: no line. The dispatch path renders the line with an internal pure formatter (`format_audit_line` / `FormatAuditLine` / `formatAuditLine`) and writes that exact string to stderr.

Order: authenticate (existing) -> exempt or `cancel` -> dispatch; otherwise build `RequestContext` -> `policy.decide` -> audit -> allow: dispatch normally, or deny: synthesize §3. A policy is synchronous, in-process, cheap, non-blocking. A policy panic is contained and fails closed (deny, reason `policy panicked`).

## Test cases

Rust tests live in `#[cfg(test)] mod tests` in `crates/flex-odbc-server/src/tests.rs`; C# in `samples/csharp-sample/test/Server/GrpcServerTests.cs`; Java in `samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`.

| Contract | Rust | C# | Java |
|---|---|---|---|
| Allow dispatches; policy observes method, principal, operation, ids, connect-only connection string | `policy_allow_observes_identity_and_context` | `PolicyAllowObservesIdentityAndContext` | `policyAllowObservesIdentityAndContext` |
| Deny `connect` -> `OperationResponse` 42000 | `policy_deny_connect_returns_42000_operation_reply` | `PolicyDenyConnectReturns42000OperationReply` | `policyDenyConnectReturns42000OperationReply` |
| Deny `get_info` -> `GetInfoResponse` 42000 | `policy_deny_get_info_returns_42000_get_info_reply` | `PolicyDenyGetInfoReturns42000GetInfoReply` | `policyDenyGetInfoReturns42000GetInfoReply` |
| Deny `describe_param` -> `DescribeParamResponse` 42000 | `policy_deny_describe_param_returns_42000_describe_param_reply` | `PolicyDenyDescribeParamReturns42000DescribeParamReply` | `policyDenyDescribeParamReturns42000DescribeParamReply` |
| Deny `set_attribute` -> `AttributeResponse` 42000 | `policy_deny_set_attribute_returns_42000_attribute_reply` | `PolicyDenySetAttributeReturns42000AttributeReply` | `policyDenySetAttributeReturns42000AttributeReply` |
| Deny `refresh_auth` -> `RefreshAuthResponse` 42000 | `policy_deny_refresh_auth_returns_42000_refresh_auth_reply` | `PolicyDenyRefreshAuthReturns42000RefreshAuthReply` | `policyDenyRefreshAuthReturns42000RefreshAuthReply` |
| Deny `set_pos` -> `OperationResponse` 42000 | `policy_denies_set_pos_with_42000` | `PolicyDeniesSetPosWith42000` | `policyDeniesSetPosWith42000` |
| Deny `more_results` -> `OperationResponse` 42000 | `policy_denies_more_results_with_42000` | `PolicyDeniesMoreResultsWith42000` | `policyDeniesMoreResultsWith42000` |
| Deny `enumerate` -> `EnumerateResponse` 42000 | `policy_denies_enumerate_with_42000` | `PolicyDeniesEnumerateWith42000` | `policyDeniesEnumerateWith42000` |
| Policy configured, body unset -> `InvalidArgument` | `policy_rejects_a_none_body_with_invalid_argument` | `PolicyRejectsANoneBodyWithInvalidArgument` | `policyRejectsABodyNotSetWithInvalidArgument` |
| New governed operations carry their context | `new_governed_operations_carry_their_context` | `NewGovernedOperationsCarryTheirContext` | `newGovernedOperationsCarryTheirContext` |
| Deny leaves the session usable and consumes no slot | `policy_deny_leaves_the_session_usable` | `PolicyDenyLeavesTheSessionUsable` | `policyDenyLeavesTheSessionUsable` |
| Exempt/teardown/control entries dispatch without consulting the policy | `exempt_entries_dispatch_without_policy` | `ExemptEntriesDispatchWithoutPolicy` | `exemptEntriesDispatchWithoutPolicy` |
| No policy: governed requests allowed, no audit line | `without_policy_governed_requests_are_allowed` | `WithoutPolicyGovernedRequestsAreAllowed` | `withoutPolicyGovernedRequestsAreAllowed` |
| Audit line: fixed order/prefix, sanitized, secrets absent | `policy_audit_line_is_fixed_and_redacts_secrets` | `PolicyAuditLineIsFixedAndRedactsSecrets` | `policyAuditLineIsFixedAndRedactsSecrets` |
| Unauthenticated call rejected before the policy | `unauthenticated_call_never_reaches_the_policy` | `UnauthenticatedCallNeverReachesThePolicy` | `unauthenticatedCallNeverReachesThePolicy` |

The allow test records contexts and asserts `method` for token-only, CA-only, and both; a custom `principal` and the `sidecar` default; the proto operation name; decimal ids or none; and the redacted `connection_string` only for `connect`. The SDK exposes an internal pure formatter (`format_audit_line` / `FormatAuditLine` / `formatAuditLine`) returning the exact line; the dispatch path writes that string to stderr. The audit test asserts the formatter output for one allow and one deny: field order, language prefix, `-` id cases, principal/reason sanitization, and that sentinel token, connection-string, and PEM bytes never appear. The unauthenticated test sends a missing or wrong token and asserts the existing `Unauthenticated`/gRPC failure with the policy unconsulted.

## Replay plan

Not applicable: no ODBC entrypoint, SQL Server scenario, `PENDING_REPLAY` entry, or `test-data/expected/*` change; the oracle is the three suites above. Run with PowerShell: `cargo test -q -p flex-odbc-server -- --test-threads=1`; `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo`; `mvn -B -f samples\java-sample\pom.xml verify`.

## No-change assertions

- `PROTOCOL_VERSION` stays 1; no `proto/*.proto` field, message, enum, or capability bit is added; no `HelloResponse` change.
- No `sdk/` behavior change: the host forwards `42000` like any sidecar SQLSTATE; `28000` is untouched.
- Pipe sample stdin/stdout bytes and the existing gRPC tests stay green.

## Conflicts / pending

- ADR 0007 §4a listed four denial reply families; `refresh_auth` is governed but replies with `RefreshAuthResponse`. By the "ordinary reply shape" rule this spec denies it with `RefreshAuthResponse` (no `status`); the coder must not answer `refresh_auth` with an `OperationResponse`. Amended 2026-12-17 (`10-secrets-auth`): §4a now also names `EnumerateResponse`, the `set_pos`/`more_results`/`enumerate` governed entries, and the `body: None` `InvalidArgument` rule.
- `free_cursor` postdates ADR §4a's exempt list; it is teardown and is exempt.
- The `docs/archive/deferred.md` entry "Data-source authorization policy and audit are sidecar-owned" (2026-12-07) stays open until this task lands; no host change.
