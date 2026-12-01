use flex_odbc_proto::{
    HelloResponse, OperationResponse, Page, Response, Result as ResultMeta, response,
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
        }
    }

    pub fn response(request_id: u64, body: response::Body) -> Response {
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    pub fn hello(implementation: &str) -> HelloResponse {
        HelloResponse {
            version: PROTOCOL_VERSION,
            implementation: implementation.to_owned(),
        }
    }
}
