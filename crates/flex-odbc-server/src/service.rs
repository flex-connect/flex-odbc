//! The generated `Sidecar` implementation: auth, cancel, and dispatch.

use std::sync::Arc;

use flex_odbc_proto::grpc::sidecar_server::Sidecar;
use flex_odbc_proto::tonic::codegen::async_trait;
use flex_odbc_proto::tonic::metadata::MetadataMap;
use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
use flex_odbc_proto::{
    AttributeResponse, CancelResponse, DescribeParamResponse, GetInfoResponse, OperationResponse,
    OperationStatus, RefreshAuthResponse, Request, Response, request, response,
};

use crate::AuthToken;
use crate::authorization::{
    AuthMethod, AuthorizationPolicy, format_audit_line, governed_operation, request_context,
};
use crate::session::{CallOutcome, SessionSlot};

/// The protocol version the server answers with when it synthesizes a reply.
const PROTOCOL_VERSION: u32 = 1;

/// The fixed message a policy denial returns on the wire.
const DENIED_MESSAGE: &str = "Request denied by the server authorization policy";

/// One channel's generated service. The slot holds exactly one session.
pub(crate) struct SidecarService {
    slot: Arc<SessionSlot>,
    token: Option<AuthToken>,
    method: AuthMethod,
    principal: String,
    policy: Option<Arc<dyn AuthorizationPolicy>>,
}

impl SidecarService {
    pub(crate) fn new(
        slot: Arc<SessionSlot>,
        token: Option<AuthToken>,
        method: AuthMethod,
        principal: String,
        policy: Option<Arc<dyn AuthorizationPolicy>>,
    ) -> Self {
        Self {
            slot,
            token,
            method,
            principal,
            policy,
        }
    }

    fn authorize(&self, metadata: &MetadataMap) -> Result<(), Status> {
        let Some(expected) = &self.token else {
            return Ok(());
        };
        match metadata
            .get("authorization")
            .and_then(|value| value.to_str().ok())
        {
            Some(presented) if expected.authorizes(presented) => Ok(()),
            _ => Err(Status::unauthenticated(
                "missing or invalid authorization token",
            )),
        }
    }

    async fn dispatch(&self, request: Request) -> Result<Response, Status> {
        if self.slot.is_closed() {
            return Err(Status::failed_precondition("the sidecar session is closed"));
        }

        if let Some(request::Body::Cancel(cancel)) = &request.body {
            return Ok(self.cancel(request.request_id, cancel.target_request_id));
        }

        let request_id = request.request_id;
        let is_hello = matches!(request.body, Some(request::Body::Hello(_)));
        let shape = reply_shape(&request);

        if let (Some(operation), Some(policy)) = (governed_operation(&request), &self.policy) {
            let context = request_context(self.method, &self.principal, operation, &request);
            let decision = crate::authorization::decide(policy.as_ref(), &context);
            eprintln!("{}", format_audit_line(&decision, &context));
            if !decision.is_allow() {
                return Ok(denied_response(request_id, shape));
            }
        }

        let Some((guard, signal, token)) = self.slot.begin_call(request_id) else {
            return Err(Status::failed_precondition(
                "the request id is already in flight",
            ));
        };
        self.slot.touch();

        let slot = Arc::clone(&self.slot);
        let (result_tx, result_rx) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let _ = result_tx.send(slot.run_call(request, token));
        });

        let outcome = tokio::select! {
            biased;
            _ = signal.cancelled() => None,
            result = result_rx => Some(result),
        };

        drop(guard);
        self.slot.touch();

        match outcome {
            None => Ok(cancelled_response(request_id, shape)),
            Some(Ok(CallOutcome::Reply(reply))) => {
                let mut response = reply.response;
                if is_hello {
                    if let Some(response::Body::Hello(hello)) = &mut response.body {
                        hello.supports_cancel = true;
                    }
                }
                Ok(response)
            }
            Some(Ok(CallOutcome::Closed)) => {
                Err(Status::failed_precondition("the sidecar session is closed"))
            }
            Some(Ok(CallOutcome::Panicked)) | Some(Err(_)) => {
                Err(Status::internal("sidecar handler panicked"))
            }
        }
    }

    fn cancel(&self, request_id: u64, target_request_id: u64) -> Response {
        let cancelled = self.slot.cancel(target_request_id);
        let (success, sql_state, error_message) = if cancelled {
            (true, String::new(), String::new())
        } else {
            (
                false,
                "HY008".to_owned(),
                "the operation completed before the cancel arrived".to_owned(),
            )
        };
        Response {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            body: Some(response::Body::Cancel(CancelResponse {
                target_request_id,
                accepted: true,
                success,
                sql_state,
                error_message,
            })),
        }
    }
}

#[async_trait]
impl Sidecar for SidecarService {
    async fn call(
        &self,
        request: TonicRequest<Request>,
    ) -> Result<TonicResponse<Response>, Status> {
        self.authorize(request.metadata())?;
        self.dispatch(request.into_inner())
            .await
            .map(TonicResponse::new)
    }
}

/// The reply family a call belongs to, used to shape a cancelled or denied
/// reply.
#[derive(Clone, Copy)]
enum ReplyShape {
    Operation,
    GetInfo,
    DescribeParam,
    Attribute,
    RefreshAuth,
}

fn reply_shape(request: &Request) -> ReplyShape {
    match &request.body {
        Some(request::Body::GetInfo(_)) => ReplyShape::GetInfo,
        Some(request::Body::DescribeParam(_)) => ReplyShape::DescribeParam,
        Some(request::Body::SetAttribute(_)) | Some(request::Body::GetAttribute(_)) => {
            ReplyShape::Attribute
        }
        Some(request::Body::RefreshAuth(_)) => ReplyShape::RefreshAuth,
        _ => ReplyShape::Operation,
    }
}

/// The reply shape for a call whose cancellation won the race.
fn cancelled_response(request_id: u64, shape: ReplyShape) -> Response {
    let body = match shape {
        ReplyShape::GetInfo => response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: "HY008".to_owned(),
            error_message: "the operation was cancelled".to_owned(),
            value: None,
        }),
        ReplyShape::DescribeParam => response::Body::DescribeParam(DescribeParamResponse {
            success: false,
            sql_state: "HY008".to_owned(),
            error_message: "the operation was cancelled".to_owned(),
            parameter: None,
        }),
        ReplyShape::Attribute => response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: "HY008".to_owned(),
            error_message: "the operation was cancelled".to_owned(),
            status: OperationStatus::Error as i32,
            value: None,
        }),
        ReplyShape::RefreshAuth => response::Body::RefreshAuth(RefreshAuthResponse {
            success: false,
            sql_state: "HY008".to_owned(),
            error_message: "the operation was cancelled".to_owned(),
        }),
        ReplyShape::Operation => response::Body::Operation(OperationResponse {
            success: false,
            sql_state: "HY008".to_owned(),
            error_message: "the operation was cancelled".to_owned(),
            status: OperationStatus::Error as i32,
            ..OperationResponse::default()
        }),
    };
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}

/// The ordinary reply shape for a policy denial (ADR 0007 §4a).
fn denied_response(request_id: u64, shape: ReplyShape) -> Response {
    let body = match shape {
        ReplyShape::GetInfo => response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: DENIED_MESSAGE.to_owned(),
            value: None,
        }),
        ReplyShape::DescribeParam => response::Body::DescribeParam(DescribeParamResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: DENIED_MESSAGE.to_owned(),
            parameter: None,
        }),
        ReplyShape::Attribute => response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: DENIED_MESSAGE.to_owned(),
            status: OperationStatus::Error as i32,
            value: None,
        }),
        ReplyShape::RefreshAuth => response::Body::RefreshAuth(RefreshAuthResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: DENIED_MESSAGE.to_owned(),
        }),
        ReplyShape::Operation => response::Body::Operation(OperationResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: DENIED_MESSAGE.to_owned(),
            status: OperationStatus::Error as i32,
            ..OperationResponse::default()
        }),
    };
    Response {
        protocol_version: PROTOCOL_VERSION,
        request_id,
        body: Some(body),
    }
}
