use crate::*;

/// The sidecar's forwarded-attribute policy outcome (ADR 0012 decision 3).
pub(crate) enum AttributeOutcome {
    /// The set was stored or the get was read; the option carries a get value.
    Ok(Option<u64>),
    /// A set whose value was substituted; the call warns `01S02`.
    Substituted(u64),
    /// The set or get failed with a SQLSTATE and message.
    Failed(&'static str, &'static str),
}

/// Apply the forwarded set policy to one stored statement attribute.
pub(crate) fn set_attribute_value(
    store: &mut HashMap<i32, u64>,
    attribute: i32,
    value: u64,
) -> AttributeOutcome {
    match attribute {
        SQL_ATTR_NOSCAN => match value {
            SQL_NOSCAN_OFF | SQL_NOSCAN_ON => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_NOSCAN value"),
        },
        SQL_ATTR_USE_BOOKMARKS => match value {
            SQL_UB_OFF | SQL_UB_ON | SQL_UB_VARIABLE => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_USE_BOOKMARKS value"),
        },
        SQL_ATTR_ASYNC_ENABLE => match value {
            SQL_ASYNC_ENABLE_OFF => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            SQL_ASYNC_ENABLE_ON => {
                AttributeOutcome::Failed("HYC00", "asynchronous execution is not implemented")
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_KEYSET_SIZE => {
            let signed = value as i64;
            if signed < 0 {
                AttributeOutcome::Failed("HY024", "SQL_ATTR_KEYSET_SIZE must not be negative")
            } else {
                // A positive keyset size is substituted with 0 (the only
                // supported value) and warns `01S02`.
                store.insert(attribute, 0);
                if signed == 0 {
                    AttributeOutcome::Ok(None)
                } else {
                    AttributeOutcome::Substituted(0)
                }
            }
        }
        SQL_ATTR_ENABLE_AUTO_IPD => match value {
            0 => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            1 => AttributeOutcome::Failed("HYC00", "automatic IPD population is not implemented"),
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ENABLE_AUTO_IPD value"),
        },
        SQL_ATTR_METADATA_ID => match value {
            SQL_METADATA_ID_OFF | SQL_METADATA_ID_ON => {
                store.insert(attribute, value);
                AttributeOutcome::Ok(None)
            }
            _ => AttributeOutcome::Failed("HY024", "invalid SQL_ATTR_METADATA_ID value"),
        },
        SQL_ATTR_MAX_LENGTH => {
            AttributeOutcome::Failed("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            AttributeOutcome::Failed("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE => AttributeOutcome::Failed(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => AttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored statement attribute.
/// `connection_metadata_id` is the connection's stored `SQL_ATTR_METADATA_ID`
/// value, which a statement with no statement-level override inherits.
pub(crate) fn get_attribute_value(
    store: &HashMap<i32, u64>,
    attribute: i32,
    connection_metadata_id: u64,
) -> AttributeOutcome {
    match attribute {
        SQL_ATTR_NOSCAN => AttributeOutcome::Ok(Some(
            store.get(&attribute).copied().unwrap_or(SQL_NOSCAN_OFF),
        )),
        SQL_ATTR_USE_BOOKMARKS => {
            AttributeOutcome::Ok(Some(store.get(&attribute).copied().unwrap_or(SQL_UB_OFF)))
        }
        SQL_ATTR_ASYNC_ENABLE => AttributeOutcome::Ok(Some(SQL_ASYNC_ENABLE_OFF)),
        SQL_ATTR_KEYSET_SIZE | SQL_ATTR_ENABLE_AUTO_IPD => AttributeOutcome::Ok(Some(0)),
        SQL_ATTR_METADATA_ID => AttributeOutcome::Ok(Some(
            store
                .get(&attribute)
                .copied()
                .unwrap_or(connection_metadata_id),
        )),
        SQL_ATTR_MAX_LENGTH => {
            AttributeOutcome::Failed("HYC00", "SQL_ATTR_MAX_LENGTH is not implemented")
        }
        SQL_ATTR_SIMULATE_CURSOR => {
            AttributeOutcome::Failed("HYC00", "cursor simulation is not implemented")
        }
        SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR
        | SQL_ATTR_PARAMSET_SIZE => AttributeOutcome::Failed(
            "HYC00",
            "parameter arrays and bookmark pointers are not implemented",
        ),
        _ => AttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// A successful `attribute` reply, carrying a get value when there is one.
pub(crate) fn attribute_success(request_id: u64, value: Option<u64>) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value: value.map(attribute_response::Value::Integer),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `attribute` reply carrying any get value oneof.
pub(crate) fn attribute_value_success(
    request_id: u64,
    value: Option<attribute_response::Value>,
) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::Success as i32,
            value,
            diagnostics: Vec::new(),
        }),
    )
}

/// An `attribute` reply reporting that the attribute holds no value.
pub(crate) fn attribute_no_data(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: String::new(),
            error_message: String::new(),
            status: OperationStatus::NoData as i32,
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `attribute` reply that substituted a value (`01S02`).
pub(crate) fn attribute_warning(request_id: u64, value: u64) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: true,
            sql_state: "01S02".to_owned(),
            error_message: "Option value changed: the keyset size is substituted with 0".to_owned(),
            status: OperationStatus::SuccessWithInfo as i32,
            value: Some(attribute_response::Value::Integer(value)),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `attribute` reply.
pub(crate) fn attribute_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::Attribute(AttributeResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            status: OperationStatus::Error as i32,
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// The sidecar's forwarded-connection-attribute policy outcome (ADR 0012
/// decision 3). Connection scope does not require the `connected` flag; the
/// store lives from `alloc_connect` to `free_connect`.
pub(crate) enum ConnectionAttributeOutcome {
    /// The set was stored or the get was read.
    Ok(Option<attribute_response::Value>),
    /// The catalog was never set; the get is `SQL_NO_DATA`.
    NoData,
    /// The set or get failed with a SQLSTATE and message.
    Failed(&'static str, &'static str),
}

/// Apply the forwarded set policy to one stored connection attribute.
/// `transactions` is whether transaction mode is active for the session
/// (ADR 0036 decision 3).
pub(crate) fn set_connection_attribute_value(
    store: &mut ConnectionAttributeStore,
    attribute: i32,
    value: set_attribute_request::Value,
    transactions: bool,
) -> ConnectionAttributeOutcome {
    if attribute == SQL_ATTR_CURRENT_CATALOG {
        return match value {
            set_attribute_request::Value::Text(text) => {
                store.catalog = Some(text);
                ConnectionAttributeOutcome::Ok(None)
            }
            set_attribute_request::Value::Null(_) => {
                ConnectionAttributeOutcome::Failed("HY009", "Invalid use of null pointer")
            }
            set_attribute_request::Value::Integer(_) => {
                ConnectionAttributeOutcome::Failed("HY024", "invalid attribute value")
            }
        };
    }
    let integer = match value {
        set_attribute_request::Value::Integer(value) => value,
        _ => return ConnectionAttributeOutcome::Failed("HY024", "invalid attribute value"),
    };
    let signed = integer as i64;
    match attribute {
        SQL_ATTR_ACCESS_MODE => match integer {
            SQL_MODE_READ_WRITE | SQL_MODE_READ_ONLY => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ACCESS_MODE value"),
        },
        SQL_ATTR_AUTOCOMMIT => match integer {
            SQL_AUTOCOMMIT_ON => {
                // Switching ON while OFF commits the open transaction.
                if transactions {
                    store.in_transaction = false;
                }
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_AUTOCOMMIT_OFF if transactions => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_AUTOCOMMIT_OFF => ConnectionAttributeOutcome::Failed(
                "HYC00",
                "transaction support is not implemented",
            ),
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_AUTOCOMMIT value"),
        },
        SQL_ATTR_LOGIN_TIMEOUT | SQL_ATTR_CONNECTION_TIMEOUT | SQL_ATTR_PACKET_SIZE => {
            if signed < 0 {
                ConnectionAttributeOutcome::Failed("HY024", "the attribute must not be negative")
            } else {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
        }
        SQL_ATTR_QUIET_MODE => {
            store.integers.insert(attribute, integer);
            ConnectionAttributeOutcome::Ok(None)
        }
        SQL_ATTR_TXN_ISOLATION => {
            if transactions && store.in_transaction {
                ConnectionAttributeOutcome::Failed(
                    "HY011",
                    "Attribute cannot be set now: a transaction is open",
                )
            } else {
                match integer {
                    SQL_TXN_READ_COMMITTED => {
                        store.integers.insert(attribute, integer);
                        ConnectionAttributeOutcome::Ok(None)
                    }
                    SQL_TXN_READ_UNCOMMITTED | SQL_TXN_REPEATABLE_READ | SQL_TXN_SERIALIZABLE => {
                        ConnectionAttributeOutcome::Failed(
                            "HYC00",
                            "transaction isolation levels are not implemented",
                        )
                    }
                    _ => ConnectionAttributeOutcome::Failed(
                        "HY024",
                        "invalid SQL_ATTR_TXN_ISOLATION value",
                    ),
                }
            }
        }
        SQL_ATTR_ASYNC_ENABLE => match integer {
            SQL_ASYNC_ENABLE_OFF => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_ASYNC_ENABLE_ON => ConnectionAttributeOutcome::Failed(
                "HYC00",
                "asynchronous execution is not implemented",
            ),
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_ASYNC_ENABLE value"),
        },
        SQL_ATTR_DISCONNECT_BEHAVIOR => match integer {
            SQL_DRIVER_NOPROMPT => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            SQL_DRIVER_COMPLETE | SQL_DRIVER_PROMPT | SQL_DRIVER_COMPLETE_REQUIRED => {
                ConnectionAttributeOutcome::Failed(
                    "HYC00",
                    "disconnect prompting is not implemented",
                )
            }
            _ => ConnectionAttributeOutcome::Failed(
                "HY024",
                "invalid SQL_ATTR_DISCONNECT_BEHAVIOR value",
            ),
        },
        SQL_ATTR_AUTO_IPD => ConnectionAttributeOutcome::Failed(
            "HY092",
            "invalid attribute/option identifier: the attribute is read-only",
        ),
        SQL_ATTR_METADATA_ID => match integer {
            SQL_METADATA_ID_OFF | SQL_METADATA_ID_ON => {
                store.integers.insert(attribute, integer);
                ConnectionAttributeOutcome::Ok(None)
            }
            _ => ConnectionAttributeOutcome::Failed("HY024", "invalid SQL_ATTR_METADATA_ID value"),
        },
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ConnectionAttributeOutcome::Failed(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ConnectionAttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Apply the forwarded get policy to one stored connection attribute.
pub(crate) fn get_connection_attribute_value(
    store: &ConnectionAttributeStore,
    attribute: i32,
) -> ConnectionAttributeOutcome {
    let integer = |value: u64| {
        ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(value)))
    };
    match attribute {
        SQL_ATTR_ACCESS_MODE => integer(
            store
                .integers
                .get(&attribute)
                .copied()
                .unwrap_or(SQL_MODE_READ_WRITE),
        ),
        SQL_ATTR_LOGIN_TIMEOUT
        | SQL_ATTR_CONNECTION_TIMEOUT
        | SQL_ATTR_PACKET_SIZE
        | SQL_ATTR_QUIET_MODE => integer(store.integers.get(&attribute).copied().unwrap_or(0)),
        SQL_ATTR_CURRENT_CATALOG => match &store.catalog {
            Some(text) => {
                ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Text(text.clone())))
            }
            None => ConnectionAttributeOutcome::NoData,
        },
        SQL_ATTR_AUTOCOMMIT => integer(store.autocommit()),
        SQL_ATTR_TXN_ISOLATION => integer(
            store
                .integers
                .get(&attribute)
                .copied()
                .unwrap_or(SQL_TXN_READ_COMMITTED),
        ),
        SQL_ATTR_ASYNC_ENABLE => integer(SQL_ASYNC_ENABLE_OFF),
        SQL_ATTR_DISCONNECT_BEHAVIOR => integer(SQL_DRIVER_NOPROMPT),
        SQL_ATTR_AUTO_IPD => integer(0),
        SQL_ATTR_METADATA_ID => integer(
            store
                .integers
                .get(&attribute)
                .copied()
                .unwrap_or(SQL_METADATA_ID_OFF),
        ),
        SQL_ATTR_TRACE
        | SQL_ATTR_TRACEFILE
        | SQL_ATTR_TRANSLATE_LIB
        | SQL_ATTR_TRANSLATE_OPTION
        | SQL_ATTR_ODBC_CURSORS
        | SQL_ATTR_ENLIST_IN_DTC
        | SQL_ATTR_ENLIST_IN_XA => ConnectionAttributeOutcome::Failed(
            "HYC00",
            "this attribute is managed by the Driver Manager or the environment",
        ),
        _ => ConnectionAttributeOutcome::Failed("HY092", "invalid attribute/option identifier"),
    }
}

/// Answer one `set_attribute` request under the forwarded policy.
pub(crate) fn set_attribute_reply(
    request_id: u64,
    mode: Mode,
    session: &mut Session,
    set: SetAttributeRequest,
) -> Response {
    if set.scope == AttributeScope::Connection as i32 {
        let transactions = session.transactions_active();
        let Some(store) = session.connection_attributes.get_mut(&set.connection_id) else {
            return attribute_failure(request_id, "HY000", "unknown connection id");
        };
        if matches!(mode, Mode::SetAttributeFail) {
            let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            let message = env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock set_attribute failure".to_owned());
            return attribute_failure(request_id, &state, &message);
        }
        let value = set
            .value
            .unwrap_or(set_attribute_request::Value::Null(true));
        return match set_connection_attribute_value(store, set.attribute, value, transactions) {
            ConnectionAttributeOutcome::Ok(_) => attribute_success(request_id, None),
            ConnectionAttributeOutcome::NoData => attribute_no_data(request_id),
            ConnectionAttributeOutcome::Failed(state, message) => {
                attribute_failure(request_id, state, message)
            }
        };
    }
    if set.scope != AttributeScope::Statement as i32 {
        return attribute_failure(request_id, "HY092", "unsupported attribute scope");
    }
    match session.connections.get(&set.connection_id) {
        None => return attribute_failure(request_id, "HY000", "unknown connection id"),
        Some(false) => return attribute_failure(request_id, "08003", "connection not open"),
        Some(true) => {}
    }
    if matches!(mode, Mode::SetAttributeFail) {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message = env_var("MOCK_SIDECAR_MESSAGE")
            .unwrap_or_else(|| "mock set_attribute failure".to_owned());
        return attribute_failure(request_id, &state, &message);
    }
    let value = match set.value {
        Some(set_attribute_request::Value::Integer(value)) => value,
        Some(set_attribute_request::Value::Text(_))
        | Some(set_attribute_request::Value::Null(_))
        | None => return attribute_failure(request_id, "HY024", "invalid attribute value"),
    };
    let store = session
        .statement_attributes
        .entry((set.connection_id, set.statement_id))
        .or_default();
    match set_attribute_value(store, set.attribute, value) {
        AttributeOutcome::Ok(_) => attribute_success(request_id, None),
        AttributeOutcome::Substituted(value) => attribute_warning(request_id, value),
        AttributeOutcome::Failed(state, message) => attribute_failure(request_id, state, message),
    }
}

/// Answer one `get_attribute` request under the forwarded policy.
pub(crate) fn get_attribute_reply(
    request_id: u64,
    mode: Mode,
    session: &Session,
    get: GetAttributeRequest,
) -> Response {
    if get.scope == AttributeScope::Connection as i32 {
        let Some(store) = session.connection_attributes.get(&get.connection_id) else {
            return attribute_failure(request_id, "HY000", "unknown connection id");
        };
        if matches!(mode, Mode::GetAttributeFail) {
            let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
            let message = env_var("MOCK_SIDECAR_MESSAGE")
                .unwrap_or_else(|| "mock get_attribute failure".to_owned());
            return attribute_failure(request_id, &state, &message);
        }
        return match get_connection_attribute_value(store, get.attribute) {
            ConnectionAttributeOutcome::Ok(value) => attribute_value_success(request_id, value),
            ConnectionAttributeOutcome::NoData => attribute_no_data(request_id),
            ConnectionAttributeOutcome::Failed(state, message) => {
                attribute_failure(request_id, state, message)
            }
        };
    }
    if get.scope != AttributeScope::Statement as i32 {
        return attribute_failure(request_id, "HY092", "unsupported attribute scope");
    }
    match session.connections.get(&get.connection_id) {
        None => return attribute_failure(request_id, "HY000", "unknown connection id"),
        Some(false) => return attribute_failure(request_id, "08003", "connection not open"),
        Some(true) => {}
    }
    if matches!(mode, Mode::GetAttributeFail) {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message = env_var("MOCK_SIDECAR_MESSAGE")
            .unwrap_or_else(|| "mock get_attribute failure".to_owned());
        return attribute_failure(request_id, &state, &message);
    }
    let connection_metadata = session
        .connection_attributes
        .get(&get.connection_id)
        .and_then(|connection| connection.integers.get(&SQL_ATTR_METADATA_ID).copied())
        .unwrap_or(SQL_METADATA_ID_OFF);
    let store = session
        .statement_attributes
        .get(&(get.connection_id, get.statement_id));
    let empty = HashMap::new();
    let store = store.unwrap_or(&empty);
    match get_attribute_value(store, get.attribute, connection_metadata) {
        AttributeOutcome::Ok(value) => attribute_success(request_id, value),
        AttributeOutcome::Substituted(value) => attribute_warning(request_id, value),
        AttributeOutcome::Failed(state, message) => attribute_failure(request_id, state, message),
    }
}

/// Answer one `end_tran` request (ADR 0036 decision 2).
pub(crate) fn end_tran_reply(
    request_id: u64,
    mode: Mode,
    session: &mut Session,
    end_tran: EndTranRequest,
) -> Response {
    match session.connections.get(&end_tran.connection_id) {
        None => {
            return operation(
                request_id,
                false,
                "HY000",
                "unknown connection id",
                end_tran.connection_id,
                None,
            );
        }
        Some(false) => {
            return operation(
                request_id,
                false,
                "08003",
                "connection not open",
                end_tran.connection_id,
                None,
            );
        }
        Some(true) => {}
    }
    match EndTranOperation::try_from(end_tran.operation) {
        Ok(EndTranOperation::Commit) | Ok(EndTranOperation::Rollback) => {}
        _ => {
            return operation(
                request_id,
                false,
                "HY012",
                "Invalid transaction operation code",
                end_tran.connection_id,
                None,
            );
        }
    }
    if !session.transactions_active() {
        return operation(
            request_id,
            false,
            "HYC00",
            "transaction support is not implemented",
            end_tran.connection_id,
            None,
        );
    }
    if matches!(mode, Mode::EndTranFail) {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock end_tran failure".to_owned());
        return operation(
            request_id,
            false,
            &state,
            &message,
            end_tran.connection_id,
            None,
        );
    }
    if env_flag("MOCK_SIDECAR_END_TRAN_NO_DATA") {
        return operation_with_status(
            request_id,
            OperationStatus::NoData,
            "",
            "",
            end_tran.connection_id,
            None,
            None,
        );
    }
    if env_flag("MOCK_SIDECAR_END_TRAN_UNEXPECTED") {
        return unexpected_body(request_id);
    }
    if let Some(store) = session
        .connection_attributes
        .get_mut(&end_tran.connection_id)
    {
        store.in_transaction = false;
    }
    operation(request_id, true, "", "", end_tran.connection_id, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statement_metadata_id_policy_defaults_and_values() {
        let mut store = HashMap::new();
        assert!(matches!(
            get_attribute_value(&store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_OFF),
            AttributeOutcome::Ok(Some(SQL_METADATA_ID_OFF))
        ));
        assert!(matches!(
            set_attribute_value(&mut store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_ON),
            AttributeOutcome::Ok(None)
        ));
        assert_eq!(store.get(&SQL_ATTR_METADATA_ID), Some(&SQL_METADATA_ID_ON));
        assert!(matches!(
            get_attribute_value(&store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_OFF),
            AttributeOutcome::Ok(Some(SQL_METADATA_ID_ON))
        ));
        assert!(matches!(
            set_attribute_value(&mut store, SQL_ATTR_METADATA_ID, 2),
            AttributeOutcome::Failed("HY024", _)
        ));
        assert_eq!(store.get(&SQL_ATTR_METADATA_ID), Some(&SQL_METADATA_ID_ON));
        assert!(matches!(
            set_attribute_value(&mut store, SQL_ATTR_METADATA_ID, u64::MAX),
            AttributeOutcome::Failed("HY024", _)
        ));
        assert_eq!(store.get(&SQL_ATTR_METADATA_ID), Some(&SQL_METADATA_ID_ON));
        assert!(matches!(
            set_attribute_value(&mut store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_OFF),
            AttributeOutcome::Ok(None)
        ));
        assert_eq!(store.get(&SQL_ATTR_METADATA_ID), Some(&SQL_METADATA_ID_OFF));
    }

    #[test]
    fn statement_metadata_id_get_inherits_connection_value() {
        let store = HashMap::new();
        assert!(matches!(
            get_attribute_value(&store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_ON),
            AttributeOutcome::Ok(Some(SQL_METADATA_ID_ON))
        ));
        let mut store = HashMap::new();
        assert!(matches!(
            set_attribute_value(&mut store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_OFF),
            AttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            get_attribute_value(&store, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_ON),
            AttributeOutcome::Ok(Some(SQL_METADATA_ID_OFF))
        ));
    }

    #[test]
    fn connection_metadata_id_policy_defaults_and_values() {
        let mut store = ConnectionAttributeStore::default();
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_METADATA_ID),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_METADATA_ID_OFF
            )))
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(SQL_METADATA_ID_ON),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_METADATA_ID),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_METADATA_ID_ON
            )))
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(2),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HY024", _)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_METADATA_ID),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_METADATA_ID_ON
            )))
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(u64::MAX),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HY024", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Text("1".to_owned()),
                false,
            ),
            ConnectionAttributeOutcome::Failed("HY024", _)
        ));
        assert!(matches!(
            set_connection_attribute_value(
                &mut store,
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(SQL_METADATA_ID_OFF),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(matches!(
            get_connection_attribute_value(&store, SQL_ATTR_METADATA_ID),
            ConnectionAttributeOutcome::Ok(Some(attribute_response::Value::Integer(
                SQL_METADATA_ID_OFF
            )))
        ));
    }

    #[test]
    fn session_resolves_statement_metadata_id_scope() {
        let mut session = Session::new();
        session.connections.insert(1, true);
        session
            .connection_attributes
            .insert(1, ConnectionAttributeStore::default());
        assert!(!session.effective_metadata_id(1, 1));

        assert!(matches!(
            set_connection_attribute_value(
                session
                    .connection_attributes
                    .get_mut(&1)
                    .expect("connection store exists"),
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(SQL_METADATA_ID_ON),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(session.effective_metadata_id(1, 1));
        assert!(session.effective_metadata_id(1, 2));

        let statement = session.statement_attributes.entry((1, 1)).or_default();
        assert!(matches!(
            set_attribute_value(statement, SQL_ATTR_METADATA_ID, SQL_METADATA_ID_OFF),
            AttributeOutcome::Ok(None)
        ));
        assert!(!session.effective_metadata_id(1, 1));
        assert!(session.effective_metadata_id(1, 2));

        assert!(matches!(
            set_connection_attribute_value(
                session
                    .connection_attributes
                    .get_mut(&1)
                    .expect("connection store exists"),
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(SQL_METADATA_ID_OFF),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(!session.effective_metadata_id(1, 1));
        assert!(!session.effective_metadata_id(1, 2));

        assert!(matches!(
            set_attribute_value(
                session.statement_attributes.entry((1, 2)).or_default(),
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON,
            ),
            AttributeOutcome::Ok(None)
        ));
        assert!(session.effective_metadata_id(1, 2));

        assert!(matches!(
            set_connection_attribute_value(
                session
                    .connection_attributes
                    .get_mut(&1)
                    .expect("connection store exists"),
                SQL_ATTR_METADATA_ID,
                set_attribute_request::Value::Integer(SQL_METADATA_ID_ON),
                false,
            ),
            ConnectionAttributeOutcome::Ok(None)
        ));
        assert!(session.effective_metadata_id(1, 2));
        assert!(!session.effective_metadata_id(1, 1));
    }
}
