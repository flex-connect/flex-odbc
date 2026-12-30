//! Connection-handle information helpers shared by `SQLGetInfo`, autocommit,
//! `SQLEndTran`, and connect-time autocommit replay.

use flex_odbc_proto::{GetInfoRequest, get_info_response, request, response};

use crate::odbc::diag::{DiagRecord, SqlState};
use crate::odbc::handles::Connection;
use crate::odbc::info_error::InfoError;
use crate::odbc::{
    SQL_ERROR, SQL_TC_DDL_IGNORE, SQL_TC_NONE, SQL_TXN_CAPABLE, SQLRETURN, SQLUSMALLINT,
};
use crate::odbc_info::InfoValue;

/// Resolve the numeric `SQL_TXN_CAPABLE` value shared by `SQLGetInfo`, the
/// autocommit attribute path, `SQLEndTran`, and connect-time autocommit
/// replay. The override, advertisement, cache, and validation rules are the
/// same as `SQLGetInfo`'s.
pub(crate) fn txn_capable_value(dbc: &Connection) -> Result<SQLUSMALLINT, InfoError> {
    if let Some(value) = dbc.info_override(SQL_TXN_CAPABLE) {
        return match value {
            InfoValue::SmallInt(value) => Ok(value),
            _ => Err(InfoError::Malformed),
        };
    }
    if !dbc.capabilities().supports_txn_capable {
        return Ok(SQL_TC_NONE);
    }
    if let Some(value) = dbc.cached_txn_capable() {
        return Ok(value);
    }
    let env = dbc.env();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_TXN_CAPABLE),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::GetInfo(reply)) if reply.success => match reply.value {
            Some(get_info_response::Value::Number(number)) => {
                let value = SQLUSMALLINT::try_from(number)
                    .ok()
                    .filter(|value| *value <= SQL_TC_DDL_IGNORE)
                    .ok_or(InfoError::Malformed)?;
                dbc.cache_txn_capable(value);
                Ok(value)
            }
            Some(get_info_response::Value::Text(_)) | None => Err(InfoError::Malformed),
        },
        Ok(response::Body::GetInfo(reply)) => Err(InfoError::Sidecar {
            state: reply.sql_state,
            message: reply.error_message,
            diagnostics: reply.diagnostics,
        }),
        Ok(_) => Err(InfoError::Malformed),
        Err(error) => Err(InfoError::Transport(error)),
    }
}

/// Post an [`InfoError`] on a connection's diagnostics and return the
/// SQLGetInfo-style return code (`SQL_ERROR`). Shared by `SQLGetInfo`, the
/// transaction-capable gate on autocommit and `SQLEndTran`, and connect-time
/// autocommit replay.
pub(crate) fn post_info_error(dbc: &Connection, error: InfoError) -> SQLRETURN {
    match error {
        InfoError::Unsupported => {
            dbc.diags().set(
                SqlState::OptionalFeatureNotImplemented,
                0,
                "Optional feature not implemented",
            );
            SQL_ERROR
        }
        InfoError::Reserved => {
            dbc.diags().set(
                SqlState::InvalidInformationType,
                0,
                "Information type out of range for the supported ODBC version",
            );
            SQL_ERROR
        }
        InfoError::NoEnvironment => {
            dbc.diags().set(
                SqlState::CommunicationLinkFailure,
                0,
                "The environment is not available",
            );
            SQL_ERROR
        }
        InfoError::Sidecar {
            state,
            message,
            diagnostics,
        } => {
            let state = if state.is_empty() { "HY000" } else { &state };
            let message = if message.is_empty() {
                "The sidecar rejected the information request"
            } else {
                &message
            };
            dbc.diags()
                .set_reply(&diagnostics, DiagRecord::new(state, 0, message), SQL_ERROR);
            SQL_ERROR
        }
        InfoError::Malformed => {
            dbc.diags().set(
                SqlState::GeneralError,
                0,
                "The sidecar returned a malformed information response",
            );
            SQL_ERROR
        }
        InfoError::Transport(error) => {
            let state = if error.is_server_failure() {
                SqlState::GeneralError
            } else if matches!(error, crate::error::IpcError::Timeout { .. }) {
                SqlState::ConnectionTimeoutExpired
            } else {
                SqlState::CommunicationLinkFailure
            };
            dbc.diags().transport(state, "", &error);
            if !error.transport_applied_fate() {
                let env = dbc.env();
                let session = env.session_for_dbc(dbc);
                env.shutdown_on(&session);
            }
            SQL_ERROR
        }
    }
}
