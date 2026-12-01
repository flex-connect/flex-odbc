//! Pins the live envelope encoding so a file split cannot change the wire.

use flex_odbc_proto::{
    Cell, Column, ConnectRequest, ExecDirectRequest, FreeStmtRequest, OperationResponse, Page,
    Request, Result, Row, SetEnvAttrRequest, request,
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
fn exec_direct_request_bytes_are_pinned() {
    // Field 20, wire type 2: tag = (20 << 3) | 2 = 162 -> varint 0xA2 0x01.
    let request = Request {
        protocol_version: 1,
        request_id: 9,
        body: Some(request::Body::ExecDirect(ExecDirectRequest {
            connection_id: 42,
            statement_id: 7,
            query: "select 1".to_owned(),
            max_rows: 0,
        })),
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            0x08, 0x01, 0x10, 0x09, 0xA2, 0x01, 0x0E, 0x08, 0x2A, 0x10, 0x07, 0x1A, 0x08, b's',
            b'e', b'l', b'e', b'c', b't', b' ', b'1',
        ]
    );
}

#[test]
fn result_round_trips() {
    let result = Result {
        columns: vec![Column {
            name: "customer_id".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
        }],
    };
    let encoded = result.encode_to_vec();
    assert_eq!(Result::decode(encoded.as_slice()).expect("decode"), result);
}

#[test]
fn page_round_trips() {
    let page = Page {
        rows: vec![Row {
            cells: vec![
                Cell {
                    null: false,
                    indicator: 1,
                    value: b"1".to_vec(),
                },
                Cell {
                    null: true,
                    indicator: 0,
                    value: Vec::new(),
                },
            ],
        }],
        has_more: true,
    };
    let encoded = page.encode_to_vec();
    assert_eq!(Page::decode(encoded.as_slice()).expect("decode"), page);
}

#[test]
fn result_bytes_are_pinned() {
    assert_eq!(
        pinned_result().encode_to_vec(),
        [
            0x0A, 0x09, 0x0A, 0x01, b'a', 0x10, 0x08, 0x18, 0x02, 0x28, 0x01,
        ]
    );
}

#[test]
fn page_bytes_are_pinned() {
    assert_eq!(
        pinned_page().encode_to_vec(),
        [
            0x0A, 0x07, 0x0A, 0x05, 0x10, 0x02, 0x1A, 0x01, b'1', 0x10, 0x01,
        ]
    );
}

#[test]
fn operation_response_result_and_page_bytes_are_pinned() {
    let operation = OperationResponse {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        connection_id: 42,
        result: Some(pinned_result()),
        page: Some(pinned_page()),
    };
    assert_eq!(
        operation.encode_to_vec(),
        [
            // success = true, connection_id = 42
            0x08, 0x01, 0x20, 0x2A, // result: field 6, length 11
            0x32, 0x0B, 0x0A, 0x09, 0x0A, 0x01, b'a', 0x10, 0x08, 0x18, 0x02, 0x28, 0x01,
            // page: field 7, length 11
            0x3A, 0x0B, 0x0A, 0x07, 0x0A, 0x05, 0x10, 0x02, 0x1A, 0x01, b'1', 0x10, 0x01,
        ]
    );
}

/// The `Result` used by the pinned-bytes tests: one column.
fn pinned_result() -> Result {
    Result {
        columns: vec![Column {
            name: "a".to_owned(),
            type_code: 4,
            column_size: 2,
            decimal_digits: 0,
            nullable: true,
        }],
    }
}

/// The `Page` used by the pinned-bytes tests: one row, one cell, more rows
/// available.
fn pinned_page() -> Page {
    Page {
        rows: vec![Row {
            cells: vec![Cell {
                null: false,
                indicator: 1,
                value: b"1".to_vec(),
            }],
        }],
        has_more: true,
    }
}

#[test]
fn operation_response_carries_result_and_page() {
    let result = Result {
        columns: vec![Column {
            name: "answer".to_owned(),
            type_code: 4,
            column_size: 2,
            decimal_digits: 0,
            nullable: true,
        }],
    };
    let page = Page {
        rows: vec![Row {
            cells: vec![Cell {
                null: false,
                indicator: 1,
                value: b"1".to_vec(),
            }],
        }],
        has_more: false,
    };
    let operation = OperationResponse {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        connection_id: 42,
        result: Some(result),
        page: Some(page),
    };
    let encoded = operation.encode_to_vec();
    let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded, operation);
    assert_eq!(decoded.result.expect("result").columns.len(), 1);
    assert_eq!(decoded.page.expect("page").rows.len(), 1);
}
