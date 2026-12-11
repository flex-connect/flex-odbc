use flex_odbc_proto::{
    AttributeResponse, AuthMaterial, GetInfoResponse, OAuth2Auth, OperationResponse,
    RefreshAuthResponse, set_attribute_request,
};

use crate::backend::Backend;

/// Connection-level operations.
pub struct ConnectionHandler;

impl ConnectionHandler {
    pub fn alloc_connect<B: Backend>(backend: &mut B) -> OperationResponse {
        backend.alloc_connect()
    }

    pub fn connect<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        connection_string: &str,
        auth: Option<&AuthMaterial>,
    ) -> OperationResponse {
        backend.connect(connection_id, connection_string, auth)
    }

    pub fn disconnect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.disconnect(connection_id)
    }

    pub fn free_connect<B: Backend>(backend: &mut B, connection_id: u64) -> OperationResponse {
        backend.free_connect(connection_id)
    }

    pub fn refresh_auth<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        auth: Option<&OAuth2Auth>,
    ) -> RefreshAuthResponse {
        backend.refresh_auth(connection_id, auth)
    }

    pub fn get_info<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        info_type: u32,
    ) -> GetInfoResponse {
        backend.get_info(connection_id, info_type)
    }

    pub fn set_attribute<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        attribute: i32,
        value: Option<set_attribute_request::Value>,
    ) -> AttributeResponse {
        backend.set_connection_attribute(connection_id, attribute, value)
    }

    pub fn get_attribute<B: Backend>(
        backend: &mut B,
        connection_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        backend.get_connection_attribute(connection_id, attribute)
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{AttributeResponse, attribute_response, set_attribute_request};

    use super::ConnectionHandler;
    use crate::backend::Backend;
    use crate::test_support::{backend, connected};

    const SQL_ATTR_ACCESS_MODE: i32 = 101;
    const SQL_ATTR_AUTOCOMMIT: i32 = 102;
    const SQL_ATTR_LOGIN_TIMEOUT: i32 = 103;
    const SQL_ATTR_TRACE: i32 = 104;
    const SQL_ATTR_TXN_ISOLATION: i32 = 108;
    const SQL_ATTR_CURRENT_CATALOG: i32 = 109;
    const SQL_ATTR_QUIET_MODE: i32 = 111;
    const SQL_ATTR_PACKET_SIZE: i32 = 112;
    const SQL_ATTR_CONNECTION_TIMEOUT: i32 = 113;
    const SQL_ATTR_AUTO_IPD: i32 = 10001;
    const SQL_ATTR_METADATA_ID: i32 = 10014;

    fn set(
        backend: &mut impl crate::backend::Backend,
        connection_id: u64,
        attribute: i32,
        value: u64,
    ) -> AttributeResponse {
        ConnectionHandler::set_attribute(
            backend,
            connection_id,
            attribute,
            Some(set_attribute_request::Value::Integer(value)),
        )
    }

    fn get(
        backend: &mut impl crate::backend::Backend,
        connection_id: u64,
        attribute: i32,
    ) -> AttributeResponse {
        ConnectionHandler::get_attribute(backend, connection_id, attribute)
    }

    fn integer_value(reply: &AttributeResponse) -> u64 {
        match &reply.value {
            Some(attribute_response::Value::Integer(value)) => *value,
            _ => panic!("expected an integer attribute value"),
        }
    }

    #[test]
    fn connection_attribute_policy_matches_the_reference_table() {
        let (mut backend, id) = connected();

        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_ACCESS_MODE)),
            0
        );
        assert!(set(&mut backend, id, SQL_ATTR_ACCESS_MODE, 1).success);
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_ACCESS_MODE)),
            1
        );
        let reply = set(&mut backend, id, SQL_ATTR_ACCESS_MODE, 99);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY024");

        assert!(set(&mut backend, id, SQL_ATTR_LOGIN_TIMEOUT, 30).success);
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_LOGIN_TIMEOUT)),
            30
        );
        let reply = set(&mut backend, id, SQL_ATTR_CONNECTION_TIMEOUT, u64::MAX);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY024");
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_CONNECTION_TIMEOUT)),
            0
        );

        assert!(set(&mut backend, id, SQL_ATTR_PACKET_SIZE, 4096).success);
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_PACKET_SIZE)),
            4096
        );
        assert!(set(&mut backend, id, SQL_ATTR_QUIET_MODE, 0x1234).success);
        assert_eq!(
            integer_value(&get(&mut backend, id, SQL_ATTR_QUIET_MODE)),
            0x1234
        );

        let reply = set(&mut backend, id, SQL_ATTR_AUTOCOMMIT, 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        let reply = set(&mut backend, id, SQL_ATTR_TXN_ISOLATION, 8);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HYC00");
        let reply = set(&mut backend, id, SQL_ATTR_AUTO_IPD, 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY092");
        assert_eq!(integer_value(&get(&mut backend, id, SQL_ATTR_AUTO_IPD)), 0);

        for attribute in [SQL_ATTR_METADATA_ID, SQL_ATTR_TRACE] {
            let reply = set(&mut backend, id, attribute, 0);
            assert!(!reply.success);
            assert_eq!(reply.sql_state, "HYC00");
            assert_eq!(get(&mut backend, id, attribute).sql_state, "HYC00");
        }

        let reply = set(&mut backend, id, 9999, 0);
        assert!(!reply.success);
        assert_eq!(reply.sql_state, "HY092");
        assert_eq!(get(&mut backend, id, 9999).sql_state, "HY092");
    }

    #[test]
    fn connection_catalog_round_trips_and_reports_no_data() {
        let (mut backend, id) = connected();
        let reply = get(&mut backend, id, SQL_ATTR_CURRENT_CATALOG);
        assert!(!reply.success);
        assert_eq!(
            reply.status,
            flex_odbc_proto::OperationStatus::NoData as i32
        );

        let reply = ConnectionHandler::set_attribute(
            &mut backend,
            id,
            SQL_ATTR_CURRENT_CATALOG,
            Some(set_attribute_request::Value::Text("sales".to_owned())),
        );
        assert!(reply.success);
        let reply = get(&mut backend, id, SQL_ATTR_CURRENT_CATALOG);
        match reply.value {
            Some(attribute_response::Value::Text(text)) => assert_eq!(text, "sales"),
            _ => panic!("expected a text attribute value"),
        }

        let reply = ConnectionHandler::set_attribute(
            &mut backend,
            id,
            SQL_ATTR_CURRENT_CATALOG,
            Some(set_attribute_request::Value::Null(true)),
        );
        assert_eq!(reply.sql_state, "HY009");
    }

    #[test]
    fn connection_store_is_per_connection_and_survives_disconnect() {
        let mut backend = backend();
        let first = backend.alloc_connect().connection_id;
        let second = backend.alloc_connect().connection_id;

        assert!(set(&mut backend, first, SQL_ATTR_ACCESS_MODE, 1).success);
        assert_eq!(
            integer_value(&get(&mut backend, second, SQL_ATTR_ACCESS_MODE)),
            0
        );

        assert!(backend.connect(first, "DSN=mock", None).success);
        assert!(backend.disconnect(first).success);
        assert_eq!(
            integer_value(&get(&mut backend, first, SQL_ATTR_ACCESS_MODE)),
            1
        );

        backend.free_connect(first);
        assert_eq!(
            get(&mut backend, first, SQL_ATTR_ACCESS_MODE).sql_state,
            "HY000"
        );
    }
}
