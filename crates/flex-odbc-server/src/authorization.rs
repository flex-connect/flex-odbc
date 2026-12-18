//! The server-side authorization decision point (ADR 0007 §4a).
//!
//! The transport authenticates a channel; this module answers whether the
//! authenticated caller may make one governed request. A policy is
//! synchronous, in-process, and never touches the wire.

use std::panic::{AssertUnwindSafe, catch_unwind};

use flex_odbc_proto::{Request, request};

/// How the listener authenticated the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    /// A bearer token only.
    BearerToken,
    /// A client certificate signed by the configured client CA only.
    MutualTls,
    /// Both a bearer token and a client certificate.
    BearerTokenAndMutualTls,
}

impl AuthMethod {
    /// The frozen audit-line spelling.
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthMethod::BearerToken => "bearer_token",
            AuthMethod::MutualTls => "mutual_tls",
            AuthMethod::BearerTokenAndMutualTls => "bearer_token+mutual_tls",
        }
    }
}

/// The authenticated identity and the governed request a policy decides.
#[derive(Clone, Copy)]
pub struct RequestContext<'a> {
    /// How the listener authenticated the channel.
    pub method: AuthMethod,
    /// The authenticated principal's name.
    pub principal: &'a str,
    /// The frozen `driver.proto` entry name.
    pub operation: &'static str,
    /// The connection the request targets, when it names one.
    pub connection_id: Option<u64>,
    /// The statement the request targets, when it names one.
    pub statement_id: Option<u64>,
    /// The redacted connection string; present for `connect` only.
    pub connection_string: Option<&'a str>,
}

impl std::fmt::Debug for RequestContext<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RequestContext")
            .field("method", &self.method)
            .field("principal", &self.principal)
            .field("operation", &self.operation)
            .field("connection_id", &self.connection_id)
            .field("statement_id", &self.statement_id)
            .field(
                "connection_string",
                &self.connection_string.map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// A policy's verdict. The reason is audit-only and never crosses the wire.
#[derive(Debug, Clone)]
pub struct Decision {
    allow: bool,
    reason: Option<String>,
}

impl Decision {
    /// Allow the request and dispatch it normally.
    pub fn allow() -> Self {
        Self {
            allow: true,
            reason: None,
        }
    }

    /// Deny the request with an audit-only reason.
    pub fn deny(reason: impl Into<String>) -> Self {
        Self {
            allow: false,
            reason: Some(reason.into()),
        }
    }

    pub(crate) fn is_allow(&self) -> bool {
        self.allow
    }

    fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// One listener's authorization policy. It must be cheap and non-blocking.
pub trait AuthorizationPolicy: Send + Sync + 'static {
    /// Decide whether the authenticated caller may make the governed request.
    fn decide(&self, context: &RequestContext<'_>) -> Decision;
}

/// Derive the method from the credentials the listener requires.
pub(crate) fn auth_method(has_token: bool, has_client_ca: bool) -> AuthMethod {
    match (has_token, has_client_ca) {
        (true, true) => AuthMethod::BearerTokenAndMutualTls,
        (true, false) => AuthMethod::BearerToken,
        (false, true) => AuthMethod::MutualTls,
        (false, false) => AuthMethod::BearerToken,
    }
}

/// Run the policy, containing a panic and failing closed.
pub(crate) fn decide(policy: &dyn AuthorizationPolicy, context: &RequestContext<'_>) -> Decision {
    match catch_unwind(AssertUnwindSafe(|| policy.decide(context))) {
        Ok(decision) => decision,
        Err(_) => Decision::deny("policy panicked"),
    }
}

/// Whether a request body is governed, exempt, or absent.
pub(crate) enum Operation {
    /// A governed request with its frozen `driver.proto` entry name.
    Governed(&'static str),
    /// A lifecycle, handshake, or control frame the policy does not decide.
    Exempt,
    /// A request with no body.
    Unknown,
}

/// Classify every `driver.proto` request body.
pub(crate) fn governed_operation(request: &Request) -> Operation {
    let Some(body) = request.body.as_ref() else {
        return Operation::Unknown;
    };
    match body {
        request::Body::Connect(_) => Operation::Governed("connect"),
        request::Body::Prepare(_) => Operation::Governed("prepare"),
        request::Body::Execute(_) => Operation::Governed("execute"),
        request::Body::ExecDirect(_) => Operation::Governed("exec_direct"),
        request::Body::Fetch(_) => Operation::Governed("fetch"),
        request::Body::GetInfo(_) => Operation::Governed("get_info"),
        request::Body::GetTables(_) => Operation::Governed("get_tables"),
        request::Body::GetColumns(_) => Operation::Governed("get_columns"),
        request::Body::GetPrimaryKeys(_) => Operation::Governed("get_primary_keys"),
        request::Body::GetForeignKeys(_) => Operation::Governed("get_foreign_keys"),
        request::Body::GetStatistics(_) => Operation::Governed("get_statistics"),
        request::Body::GetProcedures(_) => Operation::Governed("get_procedures"),
        request::Body::GetProcedureColumns(_) => Operation::Governed("get_procedure_columns"),
        request::Body::GetTablePrivileges(_) => Operation::Governed("get_table_privileges"),
        request::Body::GetColumnPrivileges(_) => Operation::Governed("get_column_privileges"),
        request::Body::GetSpecialColumns(_) => Operation::Governed("get_special_columns"),
        request::Body::DescribeParam(_) => Operation::Governed("describe_param"),
        request::Body::SetAttribute(_) => Operation::Governed("set_attribute"),
        request::Body::GetAttribute(_) => Operation::Governed("get_attribute"),
        request::Body::RefreshAuth(_) => Operation::Governed("refresh_auth"),
        request::Body::SetPos(_) => Operation::Governed("set_pos"),
        request::Body::MoreResults(_) => Operation::Governed("more_results"),
        request::Body::Enumerate(_) => Operation::Governed("enumerate"),
        request::Body::Hello(_)
        | request::Body::AllocEnv(_)
        | request::Body::FreeEnv(_)
        | request::Body::SetEnvAttr(_)
        | request::Body::AllocConnect(_)
        | request::Body::Disconnect(_)
        | request::Body::FreeConnect(_)
        | request::Body::FreeStmt(_)
        | request::Body::FreeCursor(_)
        | request::Body::AuthConfig(_)
        | request::Body::Cancel(_) => Operation::Exempt,
    }
}

/// Build the context for one governed request.
pub(crate) fn request_context<'a>(
    method: AuthMethod,
    principal: &'a str,
    operation: &'static str,
    request: &'a Request,
) -> RequestContext<'a> {
    let (connection_id, statement_id, connection_string) = match request.body.as_ref() {
        Some(request::Body::Connect(connect)) => (
            id(connect.connection_id),
            None,
            Some(connect.connection_string.as_str()),
        ),
        Some(request::Body::Prepare(prepare)) => {
            (id(prepare.connection_id), id(prepare.statement_id), None)
        }
        Some(request::Body::Execute(execute)) => {
            (id(execute.connection_id), id(execute.statement_id), None)
        }
        Some(request::Body::ExecDirect(exec_direct)) => (
            id(exec_direct.connection_id),
            id(exec_direct.statement_id),
            None,
        ),
        Some(request::Body::Fetch(fetch)) => {
            (id(fetch.connection_id), id(fetch.statement_id), None)
        }
        Some(request::Body::GetInfo(info)) => (id(info.connection_id), None, None),
        Some(request::Body::GetTables(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetColumns(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetPrimaryKeys(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetForeignKeys(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetStatistics(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetProcedures(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetProcedureColumns(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetTablePrivileges(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetColumnPrivileges(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::GetSpecialColumns(catalog)) => {
            (id(catalog.connection_id), id(catalog.statement_id), None)
        }
        Some(request::Body::DescribeParam(describe)) => {
            (id(describe.connection_id), id(describe.statement_id), None)
        }
        Some(request::Body::SetAttribute(attribute)) => (
            id(attribute.connection_id),
            id(attribute.statement_id),
            None,
        ),
        Some(request::Body::GetAttribute(attribute)) => (
            id(attribute.connection_id),
            id(attribute.statement_id),
            None,
        ),
        Some(request::Body::RefreshAuth(refresh)) => (id(refresh.connection_id), None, None),
        Some(request::Body::SetPos(set_pos)) => {
            (id(set_pos.connection_id), id(set_pos.statement_id), None)
        }
        Some(request::Body::MoreResults(more_results)) => (
            id(more_results.connection_id),
            id(more_results.statement_id),
            None,
        ),
        Some(request::Body::Enumerate(enumerate)) => (id(enumerate.connection_id), None, None),
        _ => (None, None, None),
    };
    RequestContext {
        method,
        principal,
        operation,
        connection_id,
        statement_id,
        connection_string,
    }
}

fn id(value: u64) -> Option<u64> {
    (value != 0).then_some(value)
}

/// The audit line's fixed prefix.
const AUDIT_PREFIX: &str = "flex-odbc-server";

/// The longest rendered principal or reason, in characters.
const AUDIT_VALUE_LIMIT: usize = 128;

/// Test-only count of rendered audit lines, so the dispatch path can be
/// observed to write none without a policy.
#[cfg(test)]
pub(crate) static AUDIT_FORMAT_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Render one decision's audit line. The dispatch path writes this exact
/// string to stderr; it never contains a credential or the connection string.
pub(crate) fn format_audit_line(decision: &Decision, context: &RequestContext<'_>) -> String {
    #[cfg(test)]
    AUDIT_FORMAT_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    let verdict = if decision.is_allow() { "allow" } else { "deny" };
    let principal = sanitize(context.principal, true);
    let reason = decision
        .reason()
        .map(|reason| sanitize(reason, false))
        .unwrap_or_else(|| "-".to_owned());
    format!(
        "{AUDIT_PREFIX} authorization decision={verdict} principal={principal} method={} operation={} connection_id={} statement_id={} reason={reason}",
        context.method.as_str(),
        context.operation,
        format_id(context.connection_id),
        format_id(context.statement_id),
    )
}

fn format_id(id: Option<u64>) -> String {
    match id {
        Some(id) => id.to_string(),
        None => "-".to_owned(),
    }
}

/// Replace control characters (and, for a principal, ASCII spaces) with `?`,
/// truncate to 128 characters, and render an empty value as `-`.
fn sanitize(value: &str, replace_space: bool) -> String {
    let mut rendered = String::with_capacity(value.len().min(AUDIT_VALUE_LIMIT));
    for (count, character) in value.chars().enumerate() {
        if count >= AUDIT_VALUE_LIMIT {
            break;
        }
        let replacement = match character {
            '\u{0000}'..='\u{001f}' | '\u{007f}' => '?',
            ' ' if replace_space => '?',
            other => other,
        };
        rendered.push(replacement);
    }
    if rendered.is_empty() {
        "-".to_owned()
    } else {
        rendered
    }
}
