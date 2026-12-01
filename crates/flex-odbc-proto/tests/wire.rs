//! Pins the live envelope encoding so a file split cannot change the wire.

use flex_odbc_proto::{
    ConnectRequest, FreeStmtRequest, Request, Row, RowSet, SetEnvAttrRequest, request,
};
use prost::Message;

#[test]
fn connect_request_bytes_are_unchanged() {
    let request = Request {
        protocol_version: 1,
        request_id: 7,
        body: Some(request::Body::Connect(ConnectRequest {
            connection_string: "DSN=mock;".to_owned(),
            connection_id: 42,
        })),
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            0x08, 0x01, 0x10, 0x07, 0x7A, 0x0D, 0x0A, 0x09, b'D', b'S', b'N', b'=', b'm', b'o',
            b'c', b'k', b';', 0x10, 0x2A,
        ]
    );
}

#[test]
fn set_env_attr_request_bytes_are_unchanged() {
    let request = Request {
        protocol_version: 1,
        request_id: 1,
        body: Some(request::Body::SetEnvAttr(SetEnvAttrRequest {
            attribute: 200,
            value: 3,
        })),
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            0x08, 0x01, 0x10, 0x01, 0x6A, 0x05, 0x08, 0xC8, 0x01, 0x10, 0x03
        ]
    );
}

#[test]
fn free_stmt_request_bytes_are_unchanged() {
    let request = Request {
        protocol_version: 1,
        request_id: 7,
        body: Some(request::Body::FreeStmt(FreeStmtRequest {
            connection_id: 42,
            statement_id: 7,
        })),
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            // protocol_version = 1, request_id = 7
            0x08, 0x01, 0x10, 0x07, // field 22 (0xB2 0x01), length 4
            0xB2, 0x01, 0x04, // connection_id = 42, statement_id = 7
            0x08, 0x2A, 0x10, 0x07,
        ]
    );
}

#[test]
fn row_set_round_trips() {
    let row_set = RowSet {
        rows: vec![Row {
            columns: vec![b"1".to_vec(), b"alice".to_vec()],
        }],
        has_more: true,
        sql_state: String::new(),
        error_message: String::new(),
    };
    let encoded = row_set.encode_to_vec();
    assert_eq!(RowSet::decode(encoded.as_slice()).expect("decode"), row_set);
}
