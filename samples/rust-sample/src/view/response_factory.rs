use flex_odbc_proto::{
    AttributeResponse, AuthConfigResponse, AuthMethod, CancelResponse, DescribeParamResponse,
    GetInfoResponse, HelloResponse, OperationResponse, OperationStatus, Page, ParameterMetadata,
    RefreshAuthResponse, Response, Result as ResultMeta, attribute_response, get_info_response,
    response,
};

use crate::PROTOCOL_VERSION;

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

    pub fn success_with_result_only(connection_id: u64, result: ResultMeta) -> OperationResponse {
        Self::success_with(connection_id, Some(result), None)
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
        }
    }

    /// A searched-DML success that reports how many rows it affected.
    pub fn success_with_affected_rows(connection_id: u64, affected_rows: u64) -> OperationResponse {
        OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: Some(affected_rows),
            affected_rows_unavailable: None,
            output_parameters: Vec::new(),
        }
    }

    /// A searched-DML success whose affected-row count the backend suppressed
    /// (for example under `SET NOCOUNT ON`): the count is unavailable.
    pub fn success_with_unavailable_affected_rows(connection_id: u64) -> OperationResponse {
        OperationResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            connection_id,
            result: None,
            page: None,
            status: OperationStatus::Success as i32,
            affected_rows: None,
            affected_rows_unavailable: Some(true),
            output_parameters: Vec::new(),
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
        }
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
        }
    }

    pub fn info_failure(sql_state: &str, message: &str) -> GetInfoResponse {
        GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            value: None,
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
        }
    }

    /// A successful `describe_param` reply for one marker.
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
        }
    }

    pub fn describe_param_response(request_id: u64, parameter: DescribeParamResponse) -> Response {
        Self::response(request_id, response::Body::DescribeParam(parameter))
    }

    /// A successful `attribute` reply, carrying a get value when there is one.
    pub fn attribute_success(value: Option<u64>) -> AttributeResponse {
        AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value: value.map(attribute_response::Value::Integer),
        }
    }

    /// A successful `attribute` reply carrying a character get value.
    pub fn attribute_text_success(text: String) -> AttributeResponse {
        AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value: Some(attribute_response::Value::Text(text)),
        }
    }

    /// An `attribute` reply reporting that the attribute holds no value.
    pub fn attribute_no_data() -> AttributeResponse {
        AttributeResponse {
            success: false,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::NoData as i32,
            value: None,
        }
    }

    /// A successful `attribute` reply that substituted a value (`01S02`).
    pub fn attribute_warning(value: u64) -> AttributeResponse {
        AttributeResponse {
            success: true,
            sql_state: "01S02".to_owned(),
            error_message: "Option value changed: the keyset size is substituted with 0".to_owned(),
            status: OperationStatus::SuccessWithInfo as i32,
            value: Some(attribute_response::Value::Integer(value)),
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
            // The CSV backend can update, delete, and refresh a snapshot row.
            supports_set_pos: true,
            // The sample forwards raw SQL and advertises no function gaps.
            supports_normalized_sql: false,
            unimplemented_functions: Vec::new(),
        }
    }

    /// The sample's auth configuration: anonymous, Basic, and integrated.
    pub fn auth_config() -> AuthConfigResponse {
        AuthConfigResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            methods: vec![
                AuthMethod::Anonymous as i32,
                AuthMethod::Basic as i32,
                AuthMethod::Integrated as i32,
            ],
            required: AuthMethod::Unspecified as i32,
            oauth2: None,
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
        }
    }

    /// A refused access-token replacement: `08003` for a connection that is
    /// not open, `HY000` for malformed material or a backend without a token.
    pub fn refresh_auth_failure(sql_state: &str, message: &str) -> RefreshAuthResponse {
        RefreshAuthResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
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
}
