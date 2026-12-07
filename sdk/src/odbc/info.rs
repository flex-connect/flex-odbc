//! Connection information types (`SQLGetInfo`).
//!
//! This is the connection-information domain — the value table, the
//! forwarding policy, and the error mapping — not a per-entrypoint object;
//! the FFI adapter and the `Connection` handle stay thin (ADR 0003).
//!
//! Host-owned values are answered without IPC. `SQL_DBMS_NAME` and
//! `SQL_DBMS_VER` are backend-specific and cross the process boundary through
//! the versioned `get_info` request. Every other information type is
//! unsupported in this slice and answered `HYC00`.

use flex_odbc_proto::{GetInfoRequest, get_info_response, request, response};

use crate::error::IpcError;
use crate::odbc::handles::{self, Connection};
use crate::odbc::*;

/// A resolved information value. The numeric variants carry the C width the
/// InfoType names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InfoValue {
    /// A null-terminated character string.
    Text(String),
    /// A `SQLUSMALLINT` value.
    SmallInt(SQLUSMALLINT),
    /// A `SQLUINTEGER` value.
    Integer(SQLUINTEGER),
}

impl InfoValue {
    /// The byte width of a numeric value, or `None` for character output.
    pub fn numeric_width(&self) -> Option<usize> {
        match self {
            Self::SmallInt(_) => Some(std::mem::size_of::<SQLUSMALLINT>()),
            Self::Integer(_) => Some(std::mem::size_of::<SQLUINTEGER>()),
            Self::Text(_) => None,
        }
    }
}

/// A failure resolving an information type.
#[derive(Debug)]
pub enum InfoError {
    /// The driver does not implement this InfoType (`HYC00`).
    Unsupported,
    /// The connection's environment is unavailable (`08001`).
    NoEnvironment,
    /// The sidecar answered with a failure record.
    Sidecar { state: String, message: String },
    /// The sidecar's reply did not carry the value shape the InfoType needs
    /// (`HY000`).
    Malformed,
    /// The transport failed (`08S01`); whether the environment shuts down
    /// depends on the transport's own session fate.
    Transport(IpcError),
}

/// Resolve one information type for a connection.
pub fn get_info(dbc: &Connection, info_type: SQLUSMALLINT) -> Result<InfoValue, InfoError> {
    if let Some(value) = host_value(info_type) {
        return Ok(value);
    }
    match info_type {
        SQL_DBMS_NAME | SQL_DBMS_VER => forward(dbc, info_type),
        _ => Err(InfoError::Unsupported),
    }
}

/// True for values the driver owns and answers without a sidecar session.
/// The FFI adapter allows these on an allocated-but-unconnected DBC so the
/// Windows DM can classify the driver before `SQLConnect`.
pub fn is_host_owned(info_type: SQLUSMALLINT) -> bool {
    host_value(info_type).is_some()
}

/// The values the driver owns; these never cross the process boundary.
fn host_value(info_type: SQLUSMALLINT) -> Option<InfoValue> {
    Some(match info_type {
        // Roadmap D17: one activity, also reported under its ODBC 2.0 alias
        // `SQL_ACTIVE_STATEMENTS` (the same ABI value).
        SQL_MAX_CONCURRENT_ACTIVITIES => InfoValue::SmallInt(1),
        SQL_DRIVER_NAME => InfoValue::Text("flex_odbc.dll".to_owned()),
        SQL_DRIVER_VER => InfoValue::Text(driver_version()),
        SQL_DRIVER_ODBC_VER => InfoValue::Text("03.52".to_owned()),
        // `SQLGetData` may read any column in any order.
        SQL_GETDATA_EXTENSIONS => InfoValue::Integer(SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER),
        _ => return None,
    })
}

/// The crate version in the `##.##.####` form ODBC specifies.
fn driver_version() -> String {
    let mut parts = env!("CARGO_PKG_VERSION").split('.');
    let major: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let minor: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let patch: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    format!("{major:02}.{minor:02}.{patch:04}")
}

/// Ask the sidecar for a backend-specific value (`DBMS name/version`).
fn forward(dbc: &Connection, info_type: SQLUSMALLINT) -> Result<InfoValue, InfoError> {
    let env = handles::get_env(dbc.env).ok_or(InfoError::NoEnvironment)?;
    let request = request::Body::GetInfo(GetInfoRequest {
        connection_id: dbc.connection_id,
        info_type: u32::from(info_type),
    });
    match env.request(request) {
        Ok(response::Body::GetInfo(reply)) if reply.success => match reply.value {
            Some(get_info_response::Value::Text(text)) => Ok(InfoValue::Text(text)),
            // Both values the host forwards are character strings; a numeric
            // value is a protocol mismatch.
            Some(get_info_response::Value::Number(_)) | None => Err(InfoError::Malformed),
        },
        Ok(response::Body::GetInfo(reply)) => Err(InfoError::Sidecar {
            state: reply.sql_state,
            message: reply.error_message,
        }),
        Ok(_) => Err(InfoError::Malformed),
        Err(error) => Err(InfoError::Transport(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_version_uses_the_odbc_field_widths() {
        assert_eq!(driver_version(), "00.01.0000");
    }

    #[test]
    fn host_values_cover_the_implemented_information_types() {
        assert_eq!(
            host_value(SQL_DRIVER_NAME),
            Some(InfoValue::Text("flex_odbc.dll".to_owned()))
        );
        assert_eq!(
            host_value(SQL_DRIVER_ODBC_VER),
            Some(InfoValue::Text("03.52".to_owned()))
        );
        assert_eq!(
            host_value(SQL_MAX_CONCURRENT_ACTIVITIES),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            host_value(SQL_ACTIVE_STATEMENTS),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            host_value(SQL_GETDATA_EXTENSIONS),
            Some(InfoValue::Integer(3))
        );
        assert_eq!(host_value(SQL_DBMS_NAME), None);
        assert_eq!(host_value(9999), None);
    }

    #[test]
    fn numeric_widths_follow_the_information_type() {
        assert_eq!(InfoValue::SmallInt(1).numeric_width(), Some(2));
        assert_eq!(InfoValue::Integer(3).numeric_width(), Some(4));
        assert_eq!(InfoValue::Text(String::new()).numeric_width(), None);
    }
}
