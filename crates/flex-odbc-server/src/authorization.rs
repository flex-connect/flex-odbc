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
#[derive(Debug, Clone, Copy)]
pub struct RequestContext<'a> {
    pub method: AuthMethod,
    pub principal: &'a str,
    /// The frozen `driver.proto` entry name.
    pub operation: &'static str,
    pub connection_id: Option<u64>,
    pub statement_id: Option<u64>,
    /// The raw connection string; present for `connect` only.
    pub connection_string: Option<&'a str>,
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

/// The `driver.proto` entry name when the request is governed, else `None`.
pub(crate) fn governed_operation(request: &Request) -> Option<&'static str> {
    Some(match request.body.as_ref()? {
        request::Body::Connect(_) => "connect",
        request::Body::Prepare(_) => "prepare",
        request::Body::Execute(_) => "execute",
        request::Body::ExecDirect(_) => "exec_direct",
        request::Body::Fetch(_) => "fetch",
        request::Body::GetInfo(_) => "get_info",
        request::Body::GetTables(_) => "get_tables",
        request::Body::GetColumns(_) => "get_columns",
        request::Body::GetPrimaryKeys(_) => "get_primary_keys",
        request::Body::GetForeignKeys(_) => "get_foreign_keys",
        request::Body::GetStatistics(_) => "get_statistics",
        request::Body::GetProcedures(_) => "get_procedures",
        request::Body::GetProcedureColumns(_) => "get_procedure_columns",
        request::Body::GetTablePrivileges(_) => "get_table_privileges",
        request::Body::GetColumnPrivileges(_) => "get_column_privileges",
        request::Body::GetSpecialColumns(_) => "get_special_columns",
        request::Body::DescribeParam(_) => "describe_param",
        request::Body::SetAttribute(_) => "set_attribute",
        request::Body::GetAttribute(_) => "get_attribute",
        request::Body::RefreshAuth(_) => "refresh_auth",
        _ => return None,
    })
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
