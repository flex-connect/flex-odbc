use flex_odbc_proto::{
    AttributeResponse, AuthConfigResponse, AuthMethod, CancelResponse, DescribeParamResponse,
    Diagnostic, GetInfoResponse, HelloResponse, OperationResponse, OperationStatus, Page,
    ParameterMetadata, RefreshAuthResponse, Response, Result as ResultMeta, get_info_response,
    response,
};

use crate::PROTOCOL_VERSION;

/// The sidecar-attributed calls the reduced starter does not implement
/// (ADR 0015). Every name is a pure sidecar forward; a host-local or
/// pre-round-trip call must never appear here.
pub const UNIMPLEMENTED_FUNCTIONS: [&str; 14] = [
    "SQLColumnPrivileges",
    "SQLColumns",
    "SQLForeignKeys",
    "SQLGetConnectAttr",
    "SQLGetStmtAttr",
    "SQLPrimaryKeys",
    "SQLProcedureColumns",
    "SQLProcedures",
    "SQLSetConnectAttr",
    "SQLSetStmtAttr",
    "SQLSpecialColumns",
    "SQLStatistics",
    "SQLTablePrivileges",
    "SQLTables",
];

/// Builds operation responses and response envelopes.
pub struct ResponseFactory;

impl ResponseFactory {
    pub fn success(connection_id: u64) -> OperationResponse {
        Self::success_with(connection_id, None, None)
    }

    pub fn success_with_page(connection_id: u64, page: Page) -> OperationResponse {
        Self::success_with(connection_id, None, Some(page))
    }

    pub fn success_with_result(
        connection_id: u64,
        result: ResultMeta,
        page: Page,
    ) -> OperationResponse {
        Self::success_with(connection_id, Some(result), Some(page))
    }

    fn success_with(
        connection_id: u64,
        result: Option<ResultMeta>,
        page: Option<Page>,
    ) -> OperationResponse {
        OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result,
            page,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
        }
    }

    /// A searched DML that matched no rows: no diagnostic and no payload.
    pub fn no_data(connection_id: u64) -> OperationResponse {
        OperationResponse {
            success: false,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::NoData as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
        }
    }

    pub fn failure(sql_state: &str, message: &str) -> OperationResponse {
        OperationResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            connection_id: 0,
            result: None,
            page: None,
            status: OperationStatus::Error as i32,
            affected_rows: None,
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
            diagnostics: Vec::new(),
            parameter_rows: Vec::new(),
        }
    }

    /// A failure that carries one full diagnostic record, so a native error,
    /// row, and column cross the reply instead of only the legacy pair.
    pub fn failure_with_record(
        sql_state: &str,
        message: &str,
        native_error: i32,
        row_number: i64,
        column_number: i32,
        class_origin: &str,
    ) -> OperationResponse {
        let mut response = Self::failure(sql_state, message);
        response.diagnostics.push(Diagnostic {
            sql_state: sql_state.to_owned(),
            native_error,
            message: message.to_owned(),
            row_number,
            column_number,
            class_origin: class_origin.to_owned(),
        });
        response
    }

    /// The reply for an operation stopped by a statement cancel: no result, no
    /// page, and the reference's `HY008` diagnostic.
    pub fn cancelled() -> OperationResponse {
        Self::failure("HY008", "the operation was cancelled")
    }

    pub fn response(request_id: u64, body: response::Body) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    pub fn info_text(text: &str) -> GetInfoResponse {
        GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: Some(get_info_response::Value::Text(text.to_owned())),
            diagnostics: Vec::new(),
        }
    }

    pub fn info_failure(sql_state: &str, message: &str) -> GetInfoResponse {
        GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            value: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn info_response(request_id: u64, info: GetInfoResponse) -> Response {
        Self::response(request_id, response::Body::GetInfo(info))
    }

    /// A failed `describe_param` reply: no prepared statement (`HY010`), an
    /// out-of-range parameter (`07009`), or a backend that cannot describe
    /// parameters (`HYC00`).
    pub fn describe_param_failure(sql_state: &str, message: &str) -> DescribeParamResponse {
        DescribeParamResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            parameter: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn describe_param_response(request_id: u64, parameter: DescribeParamResponse) -> Response {
        Self::response(request_id, response::Body::DescribeParam(parameter))
    }

    /// A successful `describe_param` reply with one parameter record.
    pub fn describe_param_metadata(
        data_type: i32,
        column_size: u64,
        decimal_digits: i32,
        nullable: i32,
    ) -> DescribeParamResponse {
        DescribeParamResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            parameter: Some(ParameterMetadata {
                data_type,
                column_size,
                decimal_digits,
                nullable,
            }),
            diagnostics: Vec::new(),
        }
    }

    /// A failed `attribute` reply.
    pub fn attribute_failure(sql_state: &str, message: &str) -> AttributeResponse {
        AttributeResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            status: OperationStatus::Error as i32,
            value: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn attribute_response(request_id: u64, reply: AttributeResponse) -> Response {
        Self::response(request_id, response::Body::Attribute(reply))
    }

    pub fn hello(implementation: &str) -> HelloResponse {
        HelloResponse {
            version: PROTOCOL_VERSION,
            implementation: implementation.to_owned(),
            // The backend observes the SDK's per-call token between rows and
            // stops a cancelled scan with HY008 (ADR 0002).
            supports_cancel: true,
            // The sample validates received material and answers auth_config.
            supports_auth_material: true,
            supports_auth_config: true,
            // The CSV sample retains rows per statement and can serve a static
            // snapshot, with its 1-based row positions as bookmarks.
            supports_static_cursor: true,
            supports_bookmarks: true,
            // The backend holds and replaces one access token per connection.
            supports_auth_refresh: true,
            // The backend returns output values for output-capable bindings.
            supports_output_parameters: true,
            // The CSV backend acknowledges the integrated marker; it does not
            // run real SSPI (ADR 0011 decision 2).
            supports_integrated_auth: true,
            // The CSV backend acknowledges the certificate marker; it loads no
            // real store, file, or TLS client certificate.
            supports_certificate_auth: true,
            // The CSV backend can update, delete, and refresh a snapshot row.
            supports_set_pos: true,
            // The sample does not serve schema enumeration (ADR 0019).
            supports_enumeration: false,
            // The CSV backend accepts and emits the 128-bit decimal wire form.
            supports_wide_decimal: true,
            // The sample stays on the host-normalized path (ADR 0022 §8).
            supports_raw_sql: false,
            // The CSV backend serves its own SQL type catalog (ADR 0026).
            supports_type_info: true,
            // The CSV backend does not answer SQL_TXN_CAPABLE (ADR 0027).
            supports_txn_capable: false,
            // The sample does not advertise SQLGetInfo capability values
            // (ADR 0028 Slice 2 adopts).
            supports_get_info_advertisement: false,
            supports_parameter_arrays: false,
            // The CSV backend does not implement transaction control (ADR 0036).
            supports_transactions: false,
            // The CSV backend has no database user to report (ADR 0037).
            supports_user_name: false,
            get_info_values: Vec::new(),
            unimplemented_functions: UNIMPLEMENTED_FUNCTIONS
                .iter()
                .map(|function| (*function).to_owned())
                .collect(),
        }
    }

    /// The sample's auth configuration: anonymous, Basic, integrated, and
    /// certificate.
    pub fn auth_config() -> AuthConfigResponse {
        AuthConfigResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            methods: vec![
                AuthMethod::Anonymous as i32,
                AuthMethod::Basic as i32,
                AuthMethod::Integrated as i32,
                AuthMethod::Certificate as i32,
            ],
            required: AuthMethod::Unspecified as i32,
            oauth2: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn auth_config_response(request_id: u64, reply: AuthConfigResponse) -> Response {
        Self::response(request_id, response::Body::AuthConfig(reply))
    }

    /// A successful access-token replacement.
    pub fn refresh_auth_success() -> RefreshAuthResponse {
        RefreshAuthResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            diagnostics: Vec::new(),
        }
    }

    /// A refused access-token replacement: `08003` for a connection that is
    /// not open, `HY000` for malformed material or a backend without a token.
    pub fn refresh_auth_failure(sql_state: &str, message: &str) -> RefreshAuthResponse {
        RefreshAuthResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            diagnostics: Vec::new(),
        }
    }

    pub fn refresh_auth_response(request_id: u64, reply: RefreshAuthResponse) -> Response {
        Self::response(request_id, response::Body::RefreshAuth(reply))
    }

    /// A refusal for a `CancelRequest` that arrived despite the handshake
    /// advertising no support.
    pub fn cancel(request_id: u64, target_request_id: u64) -> Response {
        Self::response(
            request_id,
            response::Body::Cancel(CancelResponse {
                target_request_id,
                accepted: false,
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "the sidecar does not support cancellation".to_owned(),
                diagnostics: Vec::new(),
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_replies_carry_an_explicit_status() {
        assert_eq!(
            ResponseFactory::success(7).status,
            OperationStatus::Success as i32
        );
        assert_eq!(
            ResponseFactory::success_with_page(7, Page::default()).status,
            OperationStatus::Success as i32
        );
        assert_eq!(
            ResponseFactory::success_with_result(
                7,
                ResultMeta {
                    columns: Vec::new()
                },
                Page::default()
            )
            .status,
            OperationStatus::Success as i32
        );
        assert_eq!(
            ResponseFactory::failure("HY000", "boom").status,
            OperationStatus::Error as i32
        );
    }

    #[test]
    fn a_synthesized_failure_carries_a_full_record() {
        let response =
            ResponseFactory::failure_with_record("HY111", "invalid bookmark value", 111, 9, 0, "");
        assert_eq!(response.status, OperationStatus::Error as i32);
        assert_eq!(response.diagnostics.len(), 1);
        let record = &response.diagnostics[0];
        assert_eq!(record.sql_state, "HY111");
        assert_eq!(record.native_error, 111);
        assert_eq!(record.row_number, 9);
        assert_eq!(record.column_number, 0);
        assert!(record.class_origin.is_empty());
        // The legacy pair stays the fallback for an older host.
        assert_eq!(response.sql_state, "HY111");
        assert_eq!(response.error_message, "invalid bookmark value");
    }
}
