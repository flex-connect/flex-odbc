//! Pins the live envelope encoding so a file split cannot change the wire.

use flex_odbc_proto::{
    CancelRequest, CancelResponse, Cell, Column, ColumnDetail, ConnectRequest, DecimalValue,
    Diagnostic, EndTranOperation, EndTranRequest, EnumerateRequest, EnumerateResponse,
    EnumerateScope, ExecDirectRequest, ExecuteRequest, FetchRequest, FreeStmtRequest, GetInfoValue,
    GetTablesRequest, GetTypeInfoRequest, HelloRequest, HelloResponse, MoreResultsRequest,
    OperationResponse, OperationStatus, Page, Parameter, Request, Response, Result, Row,
    SetEnvAttrRequest, TimestampValue, Value, get_info_value, request, response, value,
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
            auth: None,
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
fn cancel_request_bytes_are_pinned() {
    // Field 30, wire type 2: tag = (30 << 3) | 2 = 242 -> varint 0xF2 0x01.
    let request = Request {
        protocol_version: 1,
        request_id: 9,
        body: Some(request::Body::Cancel(CancelRequest {
            target_request_id: 7,
        })),
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            0x08, 0x01, 0x10, 0x09, // protocol_version = 1, request_id = 9
            0xF2, 0x01, 0x02, // cancel: field 30, length 2
            0x08, 0x07, // target_request_id = 7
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
            parameters: Vec::new(),
            ..Default::default()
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
fn exec_direct_parameter_bytes_are_pinned() {
    // Field 5, wire type 2: tag = (5 << 3) | 2 = 42 (0x2A).
    let request = ExecDirectRequest {
        parameters: vec![Parameter {
            number: 1,
            sql_type: 4,
            value: Some(integer_cell(7)),
            input_output_type: 0,
            values: Vec::new(),
        }],
        ..Default::default()
    };
    assert_eq!(
        request.encode_to_vec(),
        [
            0x2A, 0x0A, // parameters: field 5, length 10
            0x08, 0x01, // number = 1
            0x10, 0x04, // sql_type = 4 (SQL_INTEGER)
            0x1A, 0x04, // value: field 3, length 4
            0x22, 0x02, // Cell.value: field 4, length 2
            0x08, 0x0E, // integer = 7 (zigzag)
        ]
    );
}

#[test]
fn execute_request_parameters_round_trip() {
    let parameters = vec![
        Parameter {
            number: 1,
            sql_type: 4,
            value: Some(integer_cell(7)),
            input_output_type: 0,
            values: Vec::new(),
        },
        Parameter {
            number: 2,
            sql_type: 12,
            value: Some(null_cell()),
            input_output_type: 0,
            values: Vec::new(),
        },
    ];
    let request = ExecuteRequest {
        connection_id: 42,
        statement_id: 7,
        max_rows: 100,
        parameters: parameters.clone(),
        ..Default::default()
    };
    let encoded = request.encode_to_vec();
    let decoded = ExecuteRequest::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded, request);
    assert_eq!(decoded.parameters, parameters);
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
            nullability: None,
            detail: None,
        }],
    };
    let encoded = result.encode_to_vec();
    assert_eq!(Result::decode(encoded.as_slice()).expect("decode"), result);
}

#[test]
fn column_detail_round_trips_with_every_field_present() {
    let detail = ColumnDetail {
        type_name: Some("uniqueidentifier".to_owned()),
        local_type_name: Some("uuid".to_owned()),
        base_catalog_name: Some("catalog".to_owned()),
        base_schema_name: Some("dbo".to_owned()),
        base_table_name: Some("customers".to_owned()),
        base_column_name: Some("customer_id".to_owned()),
        updatable: Some(1),
        searchable: Some(3),
        case_sensitive: Some(true),
        auto_unique_value: Some(true),
        fixed_prec_scale: Some(true),
        unsigned: Some(false),
        num_prec_radix: Some(10),
    };
    let column = Column {
        name: "customer_id".to_owned(),
        type_code: 4,
        column_size: 10,
        decimal_digits: 0,
        nullable: false,
        nullability: Some(0),
        detail: Some(detail.clone()),
    };
    let encoded = column.encode_to_vec();
    let decoded = Column::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded, column);
    assert_eq!(decoded.detail, Some(detail));
}

#[test]
fn column_detail_preserves_absent_and_present_fields() {
    // A column with no detail carries no field 7.
    let plain = Column {
        name: "a".to_owned(),
        ..Default::default()
    };
    assert_eq!(plain.encode_to_vec(), [0x0A, 0x01, b'a']);
    assert_eq!(
        Column::decode(plain.encode_to_vec().as_slice())
            .expect("decode")
            .detail,
        None
    );

    // A present empty detail is a present message, distinct from an absent one.
    let empty_detail = Column {
        name: "a".to_owned(),
        detail: Some(ColumnDetail::default()),
        ..Default::default()
    };
    assert_eq!(empty_detail.encode_to_vec(), [0x0A, 0x01, b'a', 0x3A, 0x00]);
    assert_eq!(
        Column::decode(empty_detail.encode_to_vec().as_slice())
            .expect("decode")
            .detail,
        Some(ColumnDetail::default())
    );

    // Presence is per field: a supplied empty string and a zero integer stay
    // present, and every other field stays absent.
    let partial = ColumnDetail {
        type_name: Some(String::new()),
        updatable: Some(0),
        case_sensitive: Some(false),
        ..Default::default()
    };
    let column = Column {
        name: "a".to_owned(),
        detail: Some(partial.clone()),
        ..Default::default()
    };
    let decoded = Column::decode(column.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded.detail, Some(partial));
}

#[test]
fn unknown_fields_from_a_newer_sidecar_decode_on_the_older_schema() {
    let column = Column {
        name: "a".to_owned(),
        detail: Some(ColumnDetail {
            type_name: Some("int".to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut encoded = column.encode_to_vec();
    // Append an unknown length-delimited field 8 and an unknown varint field 9.
    encoded.extend_from_slice(&[0x42, 0x04, b'f', b'u', b't', b'u']);
    encoded.extend_from_slice(&[0x48, 0x01]);
    let decoded = Column::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded, column);
}

#[test]
fn page_round_trips() {
    let page = Page {
        rows: vec![Row {
            cells: vec![integer_cell(1), null_cell()],
            bookmark: 0,
        }],
        has_more: true,
        ..Default::default()
    };
    let encoded = page.encode_to_vec();
    assert_eq!(Page::decode(encoded.as_slice()).expect("decode"), page);
}

#[test]
fn every_value_variant_round_trips() {
    let values = [
        Value {
            kind: Some(value::Kind::Integer(-42)),
        },
        Value {
            kind: Some(value::Kind::DecimalValue(DecimalValue {
                unscaled: 500_000,
                scale: 2,
                unscaled_be: Vec::new(),
            })),
        },
        Value {
            kind: Some(value::Kind::DoubleValue(4.5)),
        },
        Value {
            kind: Some(value::Kind::Bit(true)),
        },
        Value {
            kind: Some(value::Kind::Text("hello".to_owned())),
        },
        Value {
            kind: Some(value::Kind::Timestamp(TimestampValue {
                year: 2023,
                month: 1,
                day: 15,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })),
        },
        Value {
            kind: Some(value::Kind::Binary(vec![0x00, 0xFF])),
        },
    ];

    for value in values {
        let encoded = value.encode_to_vec();
        assert_eq!(Value::decode(encoded.as_slice()).expect("decode"), value);
    }
}

#[test]
fn decimal_and_timestamp_messages_round_trip() {
    let decimal = DecimalValue {
        unscaled: -12_345,
        scale: 3,
        unscaled_be: Vec::new(),
    };
    assert_eq!(
        DecimalValue::decode(decimal.encode_to_vec().as_slice()).expect("decode"),
        decimal
    );

    let timestamp = TimestampValue {
        year: 2024,
        month: 2,
        day: 29,
        hour: 23,
        minute: 59,
        second: 59,
        nanosecond: 999_999_999,
    };
    assert_eq!(
        TimestampValue::decode(timestamp.encode_to_vec().as_slice()).expect("decode"),
        timestamp
    );
}

#[test]
fn null_cells_carry_no_value() {
    let cell = Cell {
        null: true,
        value: None,
    };
    let encoded = cell.encode_to_vec();
    let decoded = Cell::decode(encoded.as_slice()).expect("decode");
    assert!(decoded.null);
    assert_eq!(decoded.value, None);
}

#[test]
fn field_four_decodes_as_a_nested_value_message() {
    // Field 4, wire type 2: tag = (4 << 3) | 2 = 0x22. The null field is
    // explicitly false and an integer value follows; the integer is
    // zigzag-encoded (1 -> 2).
    let encoded = [0x08, 0x00, 0x22, 0x02, 0x08, 0x02];
    let decoded = Cell::decode(encoded.as_slice()).expect("decode");
    assert!(!decoded.null);
    assert_eq!(
        decoded.value,
        Some(Value {
            kind: Some(value::Kind::Integer(1)),
        })
    );
}

#[test]
fn field_three_is_not_read_as_a_value() {
    // The old cell carried text bytes at field 3. Those bytes are ignored now,
    // so a stale producer cannot be mistaken for a typed value. Field 3, wire
    // type 2 is tag 0x1A; the payload is the same bytes as an integer value.
    let encoded = [0x08, 0x00, 0x1A, 0x02, 0x08, 0x02];
    let decoded = Cell::decode(encoded.as_slice()).expect("decode");
    assert!(!decoded.null);
    assert_eq!(decoded.value, None);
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
            0x0A, 0x06, // rows: field 1, length 6
            0x0A, 0x04, // one cell: field 1, length 4
            0x22, 0x02, // value: field 4 (message), length 2
            0x08, 0x02, // integer = 1 (zigzag)
            0x10, 0x01, // has_more = true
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
        status: OperationStatus::Unspecified as i32,
        affected_rows: None,
        affected_rows_unavailable: None,
        output_parameters: Vec::new(),
        diagnostics: Vec::new(),
        parameter_rows: Vec::new(),
        bulk_rows: Vec::new(),
    };
    assert_eq!(
        operation.encode_to_vec(),
        [
            // success = true, connection_id = 42
            0x08, 0x01, 0x20, 0x2A, // result: field 6, length 11
            0x32, 0x0B, 0x0A, 0x09, 0x0A, 0x01, b'a', 0x10, 0x08, 0x18, 0x02, 0x28, 0x01,
            // page: field 7, length 10
            0x3A, 0x0A, 0x0A, 0x06, 0x0A, 0x04, 0x22, 0x02, 0x08, 0x02, 0x10, 0x01,
        ]
    );
}

#[test]
fn operation_response_status_round_trips() {
    // A NO_DATA reply sets only field 8: tag 0x40 (field 8, varint), value 3.
    // `success = false` is a proto3 default and is omitted.
    let no_data = OperationResponse {
        status: OperationStatus::NoData as i32,
        ..Default::default()
    };
    assert_eq!(no_data.encode_to_vec(), [0x40, 0x03]);

    for status in [
        OperationStatus::Unspecified,
        OperationStatus::Success,
        OperationStatus::SuccessWithInfo,
        OperationStatus::NoData,
        OperationStatus::Error,
    ] {
        let operation = OperationResponse {
            success: status != OperationStatus::NoData && status != OperationStatus::Error,
            status: status as i32,
            ..Default::default()
        };
        let encoded = operation.encode_to_vec();
        let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
        assert_eq!(decoded, operation);
        assert_eq!(decoded.status, status as i32);
    }

    // An old-shape reply carries fields 1-3 only and decodes as UNSPECIFIED.
    let old_shape = OperationResponse {
        success: true,
        sql_state: "01000".to_owned(),
        error_message: "old".to_owned(),
        ..Default::default()
    };
    let encoded = old_shape.encode_to_vec();
    assert!(
        !encoded.contains(&0x40),
        "field 8 is absent from an old-shape reply"
    );
    let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded.status, OperationStatus::Unspecified as i32);
}

#[test]
fn operation_response_affected_rows_round_trips() {
    // Field 9 is an `optional uint64`: tag 0x48 (field 9, varint).
    let operation = OperationResponse {
        success: true,
        status: OperationStatus::Success as i32,
        affected_rows: Some(2),
        ..Default::default()
    };
    assert_eq!(
        operation.encode_to_vec(),
        [
            0x08, 0x01, // success = true
            0x40, 0x01, // status = SUCCESS
            0x48, 0x02, // affected_rows = 2
        ]
    );
    let decoded = OperationResponse::decode(operation.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded, operation);
    assert_eq!(decoded.affected_rows, Some(2));

    // Presence distinguishes zero rows affected from no count at all.
    let zero = OperationResponse {
        status: OperationStatus::NoData as i32,
        affected_rows: Some(0),
        ..Default::default()
    };
    assert_eq!(
        zero.encode_to_vec(),
        [0x40, 0x03, 0x48, 0x00],
        "an explicit zero still carries field 9"
    );
    let decoded = OperationResponse::decode(zero.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded.affected_rows, Some(0));

    // Absent adds no bytes, and an old-shape reply decodes with no count.
    let without = OperationResponse {
        status: OperationStatus::NoData as i32,
        ..Default::default()
    };
    let encoded = without.encode_to_vec();
    assert_eq!(encoded, [0x40, 0x03]);
    assert!(!encoded.contains(&0x48));
    let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded.affected_rows, None);
}

#[test]
fn operation_response_affected_rows_unavailable_round_trips() {
    // Field 10 is an `optional bool`: tag 0x50 (field 10, varint).
    let operation = OperationResponse {
        success: true,
        status: OperationStatus::Success as i32,
        affected_rows_unavailable: Some(true),
        ..Default::default()
    };
    assert_eq!(
        operation.encode_to_vec(),
        [
            0x08, 0x01, // success = true
            0x40, 0x01, // status = SUCCESS
            0x50, 0x01, // affected_rows_unavailable = true
        ]
    );
    let decoded = OperationResponse::decode(operation.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded, operation);
    assert_eq!(decoded.affected_rows_unavailable, Some(true));

    // Absent adds no bytes; a reply that carries no count and no flag decodes
    // with the flag unset, so the page-based fallback applies.
    let without = OperationResponse {
        status: OperationStatus::Success as i32,
        ..Default::default()
    };
    let encoded = without.encode_to_vec();
    assert_eq!(encoded, [0x40, 0x01]);
    assert!(!encoded.contains(&0x50));
    let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded.affected_rows_unavailable, None);

    // An old-shape reply (fields 1-3 only) still decodes with the flag unset.
    let old_shape = OperationResponse {
        success: true,
        sql_state: "01000".to_owned(),
        error_message: "old".to_owned(),
        ..Default::default()
    };
    let decoded = OperationResponse::decode(old_shape.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded.affected_rows_unavailable, None);
    assert_eq!(decoded.affected_rows, None);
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
            nullability: None,
            detail: None,
        }],
    }
}

/// The `Page` used by the pinned-bytes tests: one row, one integer cell, more
/// rows available.
fn pinned_page() -> Page {
    Page {
        rows: vec![Row {
            cells: vec![integer_cell(1)],
            bookmark: 0,
        }],
        has_more: true,
        ..Default::default()
    }
}

fn integer_cell(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

fn null_cell() -> Cell {
    Cell {
        null: true,
        value: None,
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
            nullability: None,
            detail: None,
        }],
    };
    let page = Page {
        rows: vec![Row {
            cells: vec![integer_cell(1)],
            bookmark: 0,
        }],
        has_more: false,
        ..Default::default()
    };
    let operation = OperationResponse {
        success: true,
        sql_state: String::new(),
        error_message: String::new(),
        connection_id: 42,
        result: Some(result),
        page: Some(page),
        status: OperationStatus::Unspecified as i32,
        affected_rows: None,
        affected_rows_unavailable: None,
        output_parameters: Vec::new(),
        diagnostics: Vec::new(),
        parameter_rows: Vec::new(),
        bulk_rows: Vec::new(),
    };
    let encoded = operation.encode_to_vec();
    let decoded = OperationResponse::decode(encoded.as_slice()).expect("decode");
    assert_eq!(decoded, operation);
    assert_eq!(decoded.result.expect("result").columns.len(), 1);
    assert_eq!(decoded.page.expect("page").rows.len(), 1);
}

#[test]
fn hello_request_supports_enumeration_bytes_are_pinned() {
    // Field 12, varint: tag = (12 << 3) | 0 = 96 (0x60).
    let request = HelloRequest {
        supports_enumeration: true,
        ..Default::default()
    };
    assert_eq!(request.encode_to_vec(), [0x60, 0x01]);
}

#[test]
fn hello_response_supports_enumeration_bytes_are_pinned() {
    // Field 15, varint: tag = (15 << 3) | 0 = 120 (0x78). Field 12 (0x60) stays
    // reserved (ADR 0017 §7) and field 14 (0x70) is certificate auth.
    let response = HelloResponse {
        supports_enumeration: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0x78, 0x01]);
    assert!(!encoded.contains(&0x60), "field 12 stays reserved");
    assert!(
        !encoded.contains(&0x70),
        "field 14 stays the certificate-auth bit"
    );
}

#[test]
fn enumerate_request_and_response_round_trip() {
    // Request.enumerate = 43: tag = (43 << 3) | 2 = 346 -> 0xDA 0x02. An empty
    // payload still carries the tag so the oneof number is pinned.
    let minimal = Request {
        protocol_version: 1,
        request_id: 1,
        body: Some(request::Body::Enumerate(EnumerateRequest::default())),
    };
    assert_eq!(
        minimal.encode_to_vec(),
        [0x08, 0x01, 0x10, 0x01, 0xDA, 0x02, 0x00]
    );

    // Response.enumerate = 17: tag = (17 << 3) | 2 = 138 -> 0x8A 0x01.
    let minimal = Response {
        protocol_version: 1,
        request_id: 1,
        body: Some(response::Body::Enumerate(EnumerateResponse::default())),
    };
    assert_eq!(
        minimal.encode_to_vec(),
        [0x08, 0x01, 0x10, 0x01, 0x8A, 0x01, 0x00]
    );

    let request = Request {
        protocol_version: 1,
        request_id: 5,
        body: Some(request::Body::Enumerate(EnumerateRequest {
            connection_id: 42,
            scope: EnumerateScope::Schemas as i32,
            max_items: 0,
        })),
    };
    assert_eq!(
        Request::decode(request.encode_to_vec().as_slice()).expect("decode"),
        request
    );

    let response = Response {
        protocol_version: 1,
        request_id: 5,
        body: Some(response::Body::Enumerate(EnumerateResponse {
            supported: true,
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            names: vec!["dbo".to_owned(), "sales".to_owned()],
            truncated: true,
        })),
    };
    assert_eq!(
        Response::decode(response.encode_to_vec().as_slice()).expect("decode"),
        response
    );
}

#[test]
fn hello_response_capability_bytes_are_pinned() {
    // Field 13, wire type 2: tag = (13 << 3) | 2 = 106 (0x6A). Field 12 is
    // reserved and must not appear.
    let hello = HelloResponse {
        version: 1,
        implementation: "x".to_owned(),
        unimplemented_functions: vec!["SQLColumns".to_owned(), "SQLGetData".to_owned()],
        ..Default::default()
    };
    let encoded = hello.encode_to_vec();
    assert!(!encoded.contains(&0x60), "field 12 is reserved");
    assert_eq!(
        encoded,
        [
            0x08, 0x01, // version = 1
            0x12, 0x01, b'x', // implementation = "x"
            0x6A, 0x0A, b'S', b'Q', b'L', b'C', b'o', b'l', b'u', b'm', b'n', b's', 0x6A, 0x0A,
            b'S', b'Q', b'L', b'G', b'e', b't', b'D', b'a', b't', b'a',
        ]
    );
}

#[test]
fn decimal_value_unscaled_be_bytes_are_pinned() {
    // Field 1 `unscaled` is sint64: tag 0x08, zigzag. Field 2 `scale` is
    // sint32: tag 0x10, zigzag, omitted at 0. Field 3 `unscaled_be` is bytes:
    // tag (3 << 3) | 2 = 0x1A. The bytes are the minimal two's-complement
    // big-endian integer.
    let positive = DecimalValue {
        unscaled: 1,
        scale: 0,
        unscaled_be: vec![0x01],
    };
    assert_eq!(positive.encode_to_vec(), [0x08, 0x02, 0x1A, 0x01, 0x01]);

    let negative = DecimalValue {
        unscaled: -1,
        scale: 0,
        unscaled_be: vec![0xFF],
    };
    assert_eq!(negative.encode_to_vec(), [0x08, 0x01, 0x1A, 0x01, 0xFF]);

    // 10^38 - 1 is 16 big-endian bytes; the leading 0x4B keeps it minimal.
    let wide = DecimalValue {
        unscaled: 0,
        scale: 0,
        unscaled_be: vec![
            0x4B, 0x3B, 0x4C, 0xA8, 0x5A, 0x86, 0xC4, 0x7A, 0x09, 0x8A, 0x22, 0x3F, 0xFF, 0xFF,
            0xFF, 0xFF,
        ],
    };
    assert_eq!(
        wide.encode_to_vec(),
        [
            0x1A, 0x10, 0x4B, 0x3B, 0x4C, 0xA8, 0x5A, 0x86, 0xC4, 0x7A, 0x09, 0x8A, 0x22, 0x3F,
            0xFF, 0xFF, 0xFF, 0xFF,
        ]
    );

    // Zero encodes as an empty byte string, so field 3 is absent.
    let zero = DecimalValue::default();
    assert_eq!(zero.encode_to_vec(), Vec::<u8>::new());

    // Field 1 alone still round-trips: the i64 fallback is unchanged.
    let fallback = DecimalValue {
        unscaled: -12_345,
        scale: 3,
        unscaled_be: Vec::new(),
    };
    let encoded = fallback.encode_to_vec();
    assert_eq!(
        DecimalValue::decode(encoded.as_slice()).expect("decode"),
        fallback
    );
    assert!(
        !encoded.contains(&0x1A),
        "an empty unscaled_be adds no field 3"
    );

    // A non-empty unscaled_be decodes.
    let decoded = DecimalValue::decode(wide.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded.unscaled_be, wide.unscaled_be);
}

#[test]
fn hello_response_supports_wide_decimal_bytes_are_pinned() {
    // Field 16, varint: tag = (16 << 3) | 0 = 128 -> varint 0x80 0x01.
    let response = HelloResponse {
        supports_wide_decimal: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0x80, 0x01, 0x01]);
    assert!(!encoded.contains(&0x60), "field 12 stays reserved");
    assert!(
        !encoded.contains(&0x70),
        "field 14 stays the certificate-auth bit"
    );
    assert!(!encoded.contains(&0x78), "field 15 stays enumeration");
    assert!(
        HelloResponse::decode(encoded.as_slice())
            .expect("decode")
            .supports_wide_decimal
    );

    // An absent field 16 decodes false, and a default reply adds no bytes.
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_wide_decimal);
    assert_eq!(HelloResponse::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn hello_response_supports_raw_sql_bytes_are_pinned() {
    // Field 17, varint: tag = (17 << 3) | 0 = 136 -> varint 0x88 0x01.
    let response = HelloResponse {
        supports_raw_sql: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0x88, 0x01, 0x01]);
    assert!(!encoded.contains(&0x60), "field 12 stays reserved");
    assert!(
        !encoded.contains(&0x70),
        "field 14 stays the certificate-auth bit"
    );
    assert!(!encoded.contains(&0x78), "field 15 stays enumeration");
    assert!(
        HelloResponse::decode(encoded.as_slice())
            .expect("decode")
            .supports_raw_sql
    );
}

#[test]
fn hello_response_absent_field_17_decodes_false() {
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_raw_sql);
    assert_eq!(HelloResponse::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn hello_request_supports_type_info_bytes_are_pinned() {
    // Field 13, varint: tag = (13 << 3) | 0 = 104 (0x68).
    let request = HelloRequest {
        supports_type_info: true,
        ..Default::default()
    };
    assert_eq!(request.encode_to_vec(), [0x68, 0x01]);
    assert!(
        HelloRequest::decode(&[0x68u8, 0x01][..])
            .expect("decode")
            .supports_type_info
    );
    assert!(
        !HelloRequest::decode(&[0x08u8, 0x01][..])
            .expect("decode")
            .supports_type_info
    );
    assert_eq!(HelloRequest::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn hello_response_supports_type_info_bytes_are_pinned() {
    // Field 18, varint: tag = (18 << 3) | 0 = 144 -> varint 0x90 0x01.
    let response = HelloResponse {
        supports_type_info: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0x90, 0x01, 0x01]);
    assert!(!encoded.contains(&0x60), "field 12 stays reserved");
    assert!(!encoded.contains(&0x78), "field 15 stays enumeration");
    assert!(
        HelloResponse::decode(encoded.as_slice())
            .expect("decode")
            .supports_type_info
    );

    // An absent field 18 decodes false, and a default reply adds no bytes.
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_type_info);
    assert!(!decoded.supports_raw_sql, "field 17 stays supports_raw_sql");
    assert_eq!(HelloResponse::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn hello_response_supports_txn_capable_bytes_are_pinned() {
    // Field 19, varint: tag = (19 << 3) | 0 = 152 -> varint 0x98 0x01.
    let response = HelloResponse {
        supports_txn_capable: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0x98, 0x01, 0x01]);
    assert!(
        HelloResponse::decode(encoded.as_slice())
            .expect("decode")
            .supports_txn_capable
    );

    // An absent field 19 decodes false, and a default reply adds no bytes.
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_txn_capable);
    assert!(
        !decoded.supports_type_info,
        "field 18 stays supports_type_info"
    );
    assert_eq!(HelloResponse::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn hello_response_supports_user_name_bytes_are_pinned() {
    // Field 24, varint: tag = (24 << 3) | 0 = 192 -> varint 0xC0 0x01. ADR
    // 0036 claims field 23 (`HelloResponse.supports_transactions`); field 24
    // was the next free field when this ADR landed.
    let response = HelloResponse {
        supports_user_name: true,
        ..Default::default()
    };
    let encoded = response.encode_to_vec();
    assert_eq!(encoded, [0xC0, 0x01, 0x01]);
    assert!(
        HelloResponse::decode(encoded.as_slice())
            .expect("decode")
            .supports_user_name
    );

    // An absent field 24 decodes false, and a default reply adds no bytes.
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_user_name);
    assert_eq!(HelloResponse::default().encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn get_type_info_request_bytes_are_pinned() {
    // Request.get_type_info = 44: tag = (44 << 3) | 2 = 354 -> 0xE2 0x02. An
    // empty payload still carries the tag so the oneof number is pinned.
    let minimal = Request {
        protocol_version: 1,
        request_id: 1,
        body: Some(request::Body::GetTypeInfo(GetTypeInfoRequest::default())),
    };
    assert_eq!(
        minimal.encode_to_vec(),
        [0x08, 0x01, 0x10, 0x01, 0xE2, 0x02, 0x00]
    );

    // GetTypeInfoRequest fields: connection_id = 1 (0x08), statement_id = 2
    // (0x10), data_type = 3 (0x18), max_rows = 4 (0x20), max_bytes = 5 (0x28).
    let request = Request {
        protocol_version: 1,
        request_id: 9,
        body: Some(request::Body::GetTypeInfo(GetTypeInfoRequest {
            connection_id: 42,
            statement_id: 7,
            data_type: -9,
            max_rows: 500,
            max_bytes: 4_194_304,
        })),
    };
    assert_eq!(
        Request::decode(request.encode_to_vec().as_slice()).expect("decode"),
        request
    );
    let body = GetTypeInfoRequest {
        connection_id: 42,
        statement_id: 7,
        data_type: 93,
        max_rows: 500,
        max_bytes: 4_194_304,
    };
    assert_eq!(
        body.encode_to_vec(),
        [
            0x08, 0x2A, // connection_id = 42
            0x10, 0x07, // statement_id = 7
            0x18, 0x5D, // data_type = 93
            0x20, 0xF4, 0x03, // max_rows = 500
            0x28, 0x80, 0x80, 0x80, 0x02, // max_bytes = 4,194,304
        ]
    );
    assert_eq!(
        GetTypeInfoRequest::decode(body.encode_to_vec().as_slice()).expect("decode"),
        body
    );
}

#[test]
fn get_type_info_request_absent_fields_decode_defaults() {
    let default = GetTypeInfoRequest::default();
    assert_eq!(default.encode_to_vec(), Vec::<u8>::new());
    let decoded = GetTypeInfoRequest::decode(&[][..]).expect("decode");
    assert_eq!(decoded.connection_id, 0);
    assert_eq!(decoded.statement_id, 0);
    assert_eq!(decoded.data_type, 0);
    assert_eq!(decoded.max_rows, 0);
    assert_eq!(decoded.max_bytes, 0);
}

#[test]
fn hello_request_supports_get_info_advertisement_bytes_are_pinned() {
    // Field 15, varint: tag = (15 << 3) | 0 = 120 (0x78).
    let request = HelloRequest {
        supports_get_info_advertisement: true,
        ..Default::default()
    };
    assert_eq!(request.encode_to_vec(), [0x78, 0x01]);
    assert!(
        HelloRequest::decode(&[0x78u8, 0x01][..])
            .expect("decode")
            .supports_get_info_advertisement
    );
    assert!(
        !HelloRequest::decode(&[0x08u8, 0x01][..])
            .expect("decode")
            .supports_get_info_advertisement
    );
}

#[test]
fn hello_response_get_info_advertisement_bytes_are_pinned() {
    // Field 20, varint: tag = (20 << 3) | 0 = 160 -> varint 0xA0 0x01.
    let response = HelloResponse {
        supports_get_info_advertisement: true,
        ..Default::default()
    };
    assert_eq!(response.encode_to_vec(), [0xA0, 0x01, 0x01]);

    // Field 21, length-delimited: tag = (21 << 3) | 2 = 170 -> 0xAA 0x01.
    // InfoType 88 (SQL_GROUP_BY) with text "1": field 1 varint 88 (0x08 0x58),
    // field 2 string "1" (0x12 0x01 0x31).
    let with_value = HelloResponse {
        get_info_values: vec![GetInfoValue {
            info_type: 88,
            value: Some(get_info_value::Value::Text("1".to_owned())),
        }],
        ..Default::default()
    };
    assert_eq!(
        with_value.encode_to_vec(),
        [0xAA, 0x01, 0x05, 0x08, 0x58, 0x12, 0x01, b'1']
    );
    assert_eq!(
        HelloResponse::decode(with_value.encode_to_vec().as_slice()).expect("decode"),
        with_value
    );

    // Field 17 (supports_raw_sql) and field 20 are distinct wire tags; field
    // 18 is supports_type_info (ADR 0026) and field 19 is
    // supports_txn_capable (ADR 0027 decision 1).
    let both = HelloResponse {
        supports_raw_sql: true,
        supports_get_info_advertisement: true,
        ..Default::default()
    };
    assert_eq!(both.encode_to_vec(), [0x88, 0x01, 0x01, 0xA0, 0x01, 0x01]);
}

#[test]
fn get_info_value_round_trips_text_number_and_absence() {
    // Presence is the oneof arm: empty text and zero are distinct from absent.
    let empty_text = GetInfoValue {
        info_type: 42,
        value: Some(get_info_value::Value::Text(String::new())),
    };
    assert_eq!(empty_text.encode_to_vec(), [0x08, 0x2A, 0x12, 0x00]);
    assert_eq!(
        GetInfoValue::decode(empty_text.encode_to_vec().as_slice()).expect("decode"),
        empty_text
    );

    let zero = GetInfoValue {
        info_type: 88,
        value: Some(get_info_value::Value::Number(0)),
    };
    assert_eq!(zero.encode_to_vec(), [0x08, 0x58, 0x18, 0x00]);
    assert_eq!(
        GetInfoValue::decode(zero.encode_to_vec().as_slice()).expect("decode"),
        zero
    );

    let large = GetInfoValue {
        info_type: 88,
        value: Some(get_info_value::Value::Number(u64::MAX)),
    };
    assert_eq!(
        GetInfoValue::decode(large.encode_to_vec().as_slice()).expect("decode"),
        large
    );

    let absent = GetInfoValue {
        info_type: 88,
        value: None,
    };
    assert_eq!(absent.encode_to_vec(), [0x08, 0x58]);
    let decoded = GetInfoValue::decode(absent.encode_to_vec().as_slice()).expect("decode");
    assert_eq!(decoded, absent);
    assert!(decoded.value.is_none());
}

#[test]
fn hello_response_absent_get_info_fields_decode_defaults() {
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(!decoded.supports_get_info_advertisement);
    assert!(decoded.get_info_values.is_empty());
}

#[test]
fn hello_response_absent_capability_fields_decode_defaults() {
    // The minimum version-1 reply: version only. The additive field is
    // absent, so a pre-capability sidecar keeps working.
    let decoded = HelloResponse::decode(&[0x08u8, 0x01][..]).expect("decode");
    assert_eq!(decoded.version, 1);
    assert!(decoded.unimplemented_functions.is_empty());

    // A default-valued capability response does not put field 13 on the wire,
    // so existing encodings are unchanged.
    let defaulted = HelloResponse {
        version: 1,
        implementation: "x".to_owned(),
        unimplemented_functions: Vec::new(),
        ..Default::default()
    };
    assert_eq!(
        defaulted.encode_to_vec(),
        [0x08, 0x01, 0x12, 0x01, b'x'],
        "an empty capability list must not add field 13"
    );
}

#[test]
fn fetch_request_max_bytes_bytes_are_pinned() {
    // max_rows = 3 (tag 0x18), max_bytes = 7 (tag 0x38). 500 = 0xF4 0x03;
    // 4,194,304 = 0x80 0x80 0x80 0x02.
    let request = FetchRequest {
        max_rows: 500,
        max_bytes: 4_194_304,
        ..Default::default()
    };
    assert_eq!(
        request.encode_to_vec(),
        [0x18, 0xF4, 0x03, 0x38, 0x80, 0x80, 0x80, 0x02]
    );

    // A zero max_bytes is absent, so an old request encoding is unchanged.
    let unbounded = FetchRequest {
        max_rows: 500,
        max_bytes: 0,
        ..Default::default()
    };
    assert_eq!(unbounded.encode_to_vec(), [0x18, 0xF4, 0x03]);
}

#[test]
fn get_tables_request_max_bytes_bytes_are_pinned() {
    // max_rows = 7 (tag 0x38), max_bytes = 8 (tag 0x40).
    let request = GetTablesRequest {
        max_rows: 500,
        max_bytes: 4_194_304,
        ..Default::default()
    };
    assert_eq!(
        request.encode_to_vec(),
        [0x38, 0xF4, 0x03, 0x40, 0x80, 0x80, 0x80, 0x02]
    );
}

#[test]
fn more_results_request_max_bytes_bytes_are_pinned() {
    // max_rows = 3 (tag 0x18), max_bytes = 4 (tag 0x20).
    let request = MoreResultsRequest {
        max_rows: 500,
        max_bytes: 4_194_304,
        ..Default::default()
    };
    assert_eq!(
        request.encode_to_vec(),
        [0x18, 0xF4, 0x03, 0x20, 0x80, 0x80, 0x80, 0x02]
    );
}

fn pinned_diagnostic() -> Diagnostic {
    Diagnostic {
        sql_state: "42S02".to_owned(),
        native_error: 208,
        message: "bad".to_owned(),
        row_number: 3,
        column_number: 2,
        class_origin: "ISO 9075".to_owned(),
    }
}

#[test]
fn diagnostic_bytes_are_pinned() {
    // Tags: 1 string 0x0A, 2 varint 0x10, 3 string 0x1A, 4 varint 0x20,
    // 5 varint 0x28, 6 string 0x32; 208 = 0xD0 0x01.
    assert_eq!(
        pinned_diagnostic().encode_to_vec(),
        [
            0x0A, 0x05, 0x34, 0x32, 0x53, 0x30, 0x32, 0x10, 0xD0, 0x01, 0x1A, 0x03, 0x62, 0x61,
            0x64, 0x20, 0x03, 0x28, 0x02, 0x32, 0x08, 0x49, 0x53, 0x4F, 0x20, 0x39, 0x30, 0x37,
            0x35,
        ]
    );
}

#[test]
fn operation_response_diagnostics_bytes_are_pinned() {
    let mut expected = vec![0x62, 0x1D];
    expected.extend(pinned_diagnostic().encode_to_vec());
    let response = OperationResponse {
        diagnostics: vec![pinned_diagnostic()],
        ..Default::default()
    };
    assert_eq!(response.encode_to_vec(), expected);

    // Empty diagnostics add no bytes, and a legacy-only reply is unchanged.
    assert_eq!(
        OperationResponse::default().encode_to_vec(),
        Vec::<u8>::new()
    );
    let legacy = OperationResponse {
        success: false,
        sql_state: "HY000".to_owned(),
        error_message: "x".to_owned(),
        ..Default::default()
    };
    assert_eq!(
        legacy.encode_to_vec(),
        [0x12, 0x05, b'H', b'Y', b'0', b'0', b'0', 0x1A, 0x01, b'x']
    );
}

#[test]
fn cancel_response_diagnostics_bytes_are_pinned() {
    let mut expected = vec![0x32, 0x1D];
    expected.extend(pinned_diagnostic().encode_to_vec());
    let response = CancelResponse {
        diagnostics: vec![pinned_diagnostic()],
        ..Default::default()
    };
    assert_eq!(response.encode_to_vec(), expected);
}

#[test]
fn end_tran_request_bytes_are_pinned() {
    // Request.end_tran = 45: tag = (45 << 3) | 2 = 362 -> 0xEA 0x02.
    let minimal = Request {
        protocol_version: 1,
        request_id: 1,
        body: Some(request::Body::EndTran(EndTranRequest::default())),
    };
    assert_eq!(
        minimal.encode_to_vec(),
        [0x08, 0x01, 0x10, 0x01, 0xEA, 0x02, 0x00]
    );

    // EndTranRequest fields: connection_id = 1 (0x08), operation = 2 (0x10).
    let request = Request {
        protocol_version: 1,
        request_id: 9,
        body: Some(request::Body::EndTran(EndTranRequest {
            connection_id: 42,
            operation: EndTranOperation::Rollback as i32,
        })),
    };
    assert_eq!(
        Request::decode(request.encode_to_vec().as_slice()).expect("decode"),
        request
    );
    let body = EndTranRequest {
        connection_id: 42,
        operation: EndTranOperation::Commit as i32,
    };
    assert_eq!(body.encode_to_vec(), [0x08, 0x2A, 0x10, 0x01]);
    assert_eq!(
        EndTranRequest::decode(body.encode_to_vec().as_slice()).expect("decode"),
        body
    );
    assert_eq!(EndTranOperation::Unspecified as i32, 0);
    assert_eq!(EndTranOperation::Commit as i32, 1);
    assert_eq!(EndTranOperation::Rollback as i32, 2);
}

#[test]
fn hello_transactions_capability_bytes_are_pinned() {
    // HelloRequest field 17: tag = (17 << 3) | 0 = 136 -> 0x88 0x01.
    let request = HelloRequest {
        supports_transactions: true,
        ..Default::default()
    };
    assert_eq!(request.encode_to_vec(), [0x88, 0x01, 0x01]);
    assert!(
        HelloRequest::decode(&[0x88u8, 0x01, 0x01][..])
            .expect("decode")
            .supports_transactions
    );

    // HelloResponse field 23: tag = (23 << 3) | 0 = 184 -> 0xB8 0x01.
    let response = HelloResponse {
        supports_transactions: true,
        ..Default::default()
    };
    assert_eq!(response.encode_to_vec(), [0xB8, 0x01, 0x01]);
    assert!(
        HelloResponse::decode(&[0xB8u8, 0x01, 0x01][..])
            .expect("decode")
            .supports_transactions
    );
    assert!(
        !HelloResponse::decode(&[0x08u8, 0x01][..])
            .expect("decode")
            .supports_transactions
    );
}
