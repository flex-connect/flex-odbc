use crate::*;

impl MockState {
    pub(crate) fn dispatch(&mut self, mut request: Request) -> Dispatch {
        let request_id = request.request_id;

        if request.protocol_version != PROTOCOL_VERSION {
            return Dispatch::exit_after(operation(
                request_id,
                false,
                "08001",
                "unsupported protocol version",
                0,
                None,
            ));
        }

        let Some(body) = request.body.take() else {
            return Dispatch::exit_after(operation(
                request_id,
                false,
                "08001",
                "request had no body",
                0,
                None,
            ));
        };

        // A conformance run can require the host's page bounds so a missing
        // `max_rows`/`max_bytes` fails the test instead of silently passing.
        if let Some(message) = page_bounds_violation(&body) {
            return Dispatch::new(operation(request_id, false, "HY000", message, 0, None));
        }

        // Take the mutable state out so the shared match can keep using the
        // same local names.
        let mode = self.mode;
        let mut session = std::mem::replace(&mut self.session, Session::new());
        let mut env_live = self.env_live;
        let mut held_connect = self.held_connect;
        let mut held_operation = self.held_operation;

        if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
            drop(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(report)
                    .and_then(|mut file| writeln!(file, "request {}", request_name(&body))),
            );
        }

        // A function the mock advertises as unimplemented answers its mapped
        // request with SQL_ERROR/HYC00 before the normal handling (ADR 0015).
        let declared_functions = env_list("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS");
        if !declared_functions.is_empty()
            && let Some(reply) = unimplemented_reply(request_id, &body, &declared_functions)
        {
            self.session = session;
            self.env_live = env_live;
            self.held_connect = held_connect;
            self.held_operation = held_operation;
            return Dispatch::new(reply);
        }

        if env_live && !matches!(&body, request::Body::AllocConnect(_)) {
            // `hang` holds every post-handshake request except `alloc_connect`
            // (the host must be able to set a connection attribute before
            // `connect`) and `free_env` (served so the host's shutdown can reap
            // the process). `hang-<operation>` holds only that operation, so a
            // test can reach a catalog or statement call before it stalls.
            let request_op = request_operation(&body);
            let hang_here = if mode.is_hang_all() {
                !matches!(
                    &body,
                    request::Body::AllocConnect(_)
                        | request::Body::SetEnvAttr(_)
                        | request::Body::FreeEnv(_)
                )
            } else {
                // The mode names use hyphens (`hang-get-tables`); the request
                // names use underscores.
                mode.hang_matches(request_op)
            };
            if hang_here {
                hold(self.hang);
                // Report the end of the bounded hold so a test can wait for the
                // held handler to finish instead of sleeping for its duration.
                report_line(&format!("hold released {}", request_op.wire_name()));
            } else if mode.is_async_hold() {
                // Hold an async-capable operation until the release file
                // appears or the bounded fallback elapses, observing the
                // call's cancellation token so a cancelled hold frees the
                // session promptly.
                if mode.async_hold_matches(request_op) {
                    let operation = request_op.wire_name();
                    held_operation = Some(request_id);
                    report_line(&async_hold_entered_line(operation));
                    let release_path =
                        env_var("MOCK_SIDECAR_ASYNC_RELEASE").map(std::path::PathBuf::from);
                    let configured_delay = env_var("MOCK_SIDECAR_ASYNC_DELAY_MS");
                    let delay = async_hold_delay(configured_delay.as_deref());
                    let cancelled = || {
                        self.cancel_token
                            .as_ref()
                            .is_some_and(CancelToken::is_cancelled)
                    };
                    wait_async_hold(release_path.as_deref(), delay, ASYNC_HOLD_CAP, &cancelled);
                    report_line(&async_hold_released_line(operation));
                }
            } else if let Some(target) = mode.cancel_operation() {
                // Hold the named operation so its cancel can arrive while it is
                // in flight. The server SDK acknowledges the cancel and answers
                // the held call with HY008; the mock only keeps it running.
                if target == request_op {
                    held_operation = Some(request_id);
                    hold(HangMode::Cancel);
                    // Report the end of the cancel hold so a follow-up request
                    // waits for the handler to finish instead of sleeping.
                    report_line(&format!("hold released {}", request_op.wire_name()));
                }
            }
        }
        if matches!(mode, Mode::Slow) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        // A token rejected after connect fails the next data operation. The
        // refresh modes reject a bounded number of operations so a correct host
        // retries once and succeeds.
        let data_operation = matches!(
            &body,
            request::Body::ExecDirect(_)
                | request::Body::Execute(_)
                | request::Body::Prepare(_)
                | request::Body::Fetch(_)
        );
        let rejection = if !data_operation {
            None
        } else if mode.is_refresh_mode() {
            if session.reject_remaining > 0 {
                session.reject_remaining -= 1;
                Some(late_rejection())
            } else {
                None
            }
        } else if matches!(mode, Mode::AuthRejectNoRefresh) {
            Some(late_rejection())
        } else {
            session.late_reject.take()
        };
        if let Some((state, message)) = rejection {
            self.session = session;
            self.env_live = env_live;
            self.held_connect = held_connect;
            return Dispatch::new(operation(request_id, false, &state, &message, 0, None));
        }

        let mut free_env = false;
        let mut die_after = false;
        let mut die_now = false;
        let mut skip_reply = false;
        let recorded_statement = statement_to_record(&body);
        let connect_connection_id = match &body {
            request::Body::Connect(connect) => Some(connect.connection_id),
            _ => None,
        };
        let mut reply = match body {
            request::Body::Hello(hello_request) => {
                session.host_supports_parameter_arrays = hello_request.supports_parameter_arrays;
                session.host_supports_transactions = hello_request.supports_transactions;
                let version = if matches!(mode, Mode::BadVersion) {
                    PROTOCOL_VERSION + 1
                } else {
                    PROTOCOL_VERSION
                };
                let advertise_get_info =
                    hello_request.supports_get_info_advertisement && get_info_advertised();
                let (mut supports_auth_material, supports_auth_config) = mode.auth_bits();
                // Every material-advertising auth mode advertises certificate
                // support unless a test withholds it (the same rule as the
                // integrated bit). The bit-without-material switch proves the
                // certificate bit alone changes nothing.
                let mut supports_certificate_auth = supports_auth_material
                    && mode.is_auth_mode()
                    && !env_flag("MOCK_SIDECAR_AUTH_WITHHOLD_CERTIFICATE_BIT");
                if env_flag("MOCK_SIDECAR_AUTH_CERTIFICATE_BIT_WITHOUT_MATERIAL") {
                    supports_auth_material = false;
                    supports_certificate_auth = true;
                }
                let supports_integrated_auth = supports_auth_material
                    && mode.is_auth_mode()
                    && !env_flag("MOCK_SIDECAR_AUTH_WITHHOLD_INTEGRATED_BIT");
                response(
                    request_id,
                    response::Body::Hello(HelloResponse {
                        version,
                        implementation: "mock-sidecar".to_owned(),
                        // Cancel is advertised by default in every mode; the
                        // server SDK overwrites this field from
                        // `ServerConfig.advertise_cancel`, which
                        // `MOCK_SIDECAR_WITHHOLD_CANCEL` maps to `false`.
                        supports_cancel: !env_flag("MOCK_SIDECAR_WITHHOLD_CANCEL"),
                        supports_auth_material,
                        supports_auth_config,
                        supports_integrated_auth,
                        supports_certificate_auth,
                        // `no-static-cursor` omits the capability so the
                        // unsupported path is testable.
                        supports_static_cursor: !matches!(mode, Mode::NoStaticCursor),
                        // Bookmarks ride on the static snapshot; both
                        // `no-static-cursor` and `no-bookmarks` omit them.
                        supports_bookmarks: !matches!(
                            mode,
                            Mode::NoStaticCursor | Mode::NoBookmarks
                        ),
                        supports_auth_refresh: mode.is_refresh_mode(),
                        // `no-output-parameters` omits the capability so the
                        // unsupported write-back path is testable.
                        supports_output_parameters: !matches!(mode, Mode::NoOutputParameters),
                        // Both `set-pos` and `bulk` mutate the static snapshot;
                        // `bulk` can withhold set-pos to test the read-only
                        // effective-bulk-write path (ADR 0040).
                        supports_set_pos: matches!(mode, Mode::SetPos)
                            || (matches!(mode, Mode::Bulk)
                                && !env_flag("MOCK_SIDECAR_BULK_NO_SET_POS")),
                        supports_bulk_operations: matches!(mode, Mode::Bulk),
                        // Advertised by default; `MOCK_SIDECAR_BROWSE_CONNECT=0`
                        // withholds it so the HYC00 gate stays testable.
                        supports_browse_connect: handlers::browse::browse_connect_advertised(),
                        // Advertised only when a fixture variable opts in.
                        supports_enumeration: enumeration_advertised(),
                        supports_wide_decimal: wide_decimal_advertised(),
                        // Only the `raw-sql` mode opts out of host
                        // normalization (ADR 0022 §4).
                        supports_raw_sql: mode.raw_sql_advertised(),
                        // Advertised by default; `MOCK_SIDECAR_TYPE_INFO=0`
                        // withholds it so the host-local fallback stays
                        // testable (ADR 0026).
                        supports_type_info: type_info_advertised(),
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1`
                        // withholds it so the host fallback stays testable
                        // (ADR 0027).
                        supports_txn_capable: txn_capable_advertised(),
                        // Transaction execution is advertised only when the
                        // fixture mode is on and the host advertised the
                        // request bit (ADR 0036).
                        supports_transactions: transactions_mode()
                            && hello_request.supports_transactions,
                        // Advertised by default with an empty list; the
                        // request bit and the withhold switch gate the list
                        // (ADR 0028).
                        supports_get_info_advertisement: advertise_get_info,
                        get_info_values: if advertise_get_info {
                            self.get_info_values.clone()
                        } else {
                            Vec::new()
                        },
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`
                        // withholds it so the host's HYC00 gate stays testable
                        // (ADR 0029).
                        supports_parameter_arrays: parameter_arrays_advertised(),
                        // Advertised by default; `MOCK_SIDECAR_WITHHOLD_USER_NAME=1`
                        // withholds it so the host fallback stays testable
                        // (ADR 0037).
                        supports_user_name: user_name_advertised(),
                        // Advertised only when a test opts in (ADR 0015).
                        unimplemented_functions: env_list("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS"),
                    }),
                )
            }
            request::Body::AllocEnv(_) => {
                if matches!(mode, Mode::AllocEnvFail) {
                    operation(
                        request_id,
                        false,
                        "HY001",
                        "mock alloc_env failure",
                        0,
                        None,
                    )
                } else {
                    if matches!(mode, Mode::DieAfterEnv) {
                        die_after = true;
                    }
                    env_live = true;
                    operation(request_id, true, "", "", 0, None)
                }
            }
            request::Body::FreeEnv(_) => {
                free_env = true;
                operation(request_id, true, "", "", 0, None)
            }
            request::Body::SetEnvAttr(attribute) => {
                if attribute.attribute != SQL_ATTR_ODBC_VERSION {
                    operation(
                        request_id,
                        false,
                        "HY092",
                        "unsupported environment attribute",
                        0,
                        None,
                    )
                } else if attribute.value != 2 && attribute.value != 3 {
                    operation(
                        request_id,
                        false,
                        "HY024",
                        "invalid SQL_ATTR_ODBC_VERSION value",
                        0,
                        None,
                    )
                } else {
                    session.odbc_version = attribute.value as i32;
                    operation(request_id, true, "", "", 0, None)
                }
            }
            request::Body::AllocConnect(_) => {
                let connection_id = session.next_connection_id;
                session.next_connection_id += 1;
                session.connections.insert(connection_id, false);
                session.init_statement_tracker(connection_id);
                session
                    .connection_attributes
                    .insert(connection_id, ConnectionAttributeStore::default());
                operation(request_id, true, "", "", connection_id, None)
            }
            request::Body::AuthConfig(auth_config) => {
                record_connection_string("auth_config", &auth_config.connection_string);
                if matches!(mode, Mode::AuthConfigHang) {
                    // The pipe's deadline kills the process; a gRPC session is
                    // kept, so bound the hold and answer the abandoned call.
                    hold(self.hang);
                    response(
                        request_id,
                        response::Body::AuthConfig(auth_config_reply(mode)),
                    )
                } else if matches!(mode, Mode::AuthConfigMalformed) {
                    unexpected_body(request_id)
                } else {
                    response(
                        request_id,
                        response::Body::AuthConfig(auth_config_reply(mode)),
                    )
                }
            }
            request::Body::RefreshAuth(refresh) => {
                if matches!(mode, Mode::AuthRefreshMalformed) {
                    unexpected_body(request_id)
                } else {
                    response(
                        request_id,
                        response::Body::RefreshAuth(refresh_reply(
                            mode, &refresh, &session, self.hang,
                        )),
                    )
                }
            }
            request::Body::Connect(connect) => {
                record_connection_string("connect", &connect.connection_string);
                if mode.is_cancel_hang() {
                    // Hold one connect without replying so the read loop stays
                    // free to take its cancel. A second connect is an
                    // in-flight conflict, not something to queue. The host
                    // serializes data requests, so this branch is defensive:
                    // only a direct-frame client can reach it.
                    if held_connect.is_some() {
                        operation(
                            request_id,
                            false,
                            "HY010",
                            "a data operation is already in flight",
                            connect.connection_id,
                            None,
                        )
                    } else {
                        held_connect = Some((request_id, connect.connection_id));
                        skip_reply = true;
                        operation(request_id, true, "", "", connect.connection_id, None)
                    }
                } else {
                    if matches!(mode, Mode::DieAfterConnect) {
                        die_after = true;
                    }
                    if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                        // Never record a password or token, whatever the mode.
                        let logged = redact_connection_string(&connect.connection_string);
                        drop(
                            std::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open(report)
                                .and_then(|mut file| writeln!(file, "{logged}")),
                        );
                    }

                    // Every mode validates and records received material. In
                    // auth modes it is authoritative (ADR 0009 decision 3);
                    // the default and other non-auth modes keep their existing
                    // connect behavior after recording it.
                    if let Some(material) = &connect.auth {
                        match validate_auth(material) {
                            Err(message) => operation(
                                request_id,
                                false,
                                "HY000",
                                &message,
                                connect.connection_id,
                                None,
                            ),
                            Ok(kind) => {
                                record_auth(material);
                                if mode.is_auth_mode() && !mode.is_auth_none() {
                                    let reject = env_var("MOCK_SIDECAR_AUTH_REJECT_FAMILY")
                                        .unwrap_or_else(|| "*".to_owned());
                                    let outcome = match kind {
                                        "integrated" => integrated_outcome(),
                                        "certificate" => certificate_outcome(),
                                        _ => String::new(),
                                    };
                                    if matches!(mode, Mode::AuthReject)
                                        && (reject == "*" || reject.eq_ignore_ascii_case(kind))
                                    {
                                        operation(
                                            request_id,
                                            false,
                                            "28000",
                                            "the sidecar rejected the authentication material",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate"
                                        && certificate_load_failure(&outcome)
                                    {
                                        // A store/file the sidecar cannot load is
                                        // a configuration defect (ADR 0011 §6).
                                        operation(
                                            request_id,
                                            false,
                                            "IM001",
                                            "the sidecar could not load the client certificate",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "malformed" {
                                        // A well-formed failure with no SQLSTATE:
                                        // the host maps it to HY000, the documented
                                        // state for a malformed certificate reply.
                                        operation(
                                            request_id,
                                            false,
                                            "",
                                            "malformed certificate reply",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "reject_28000" {
                                        operation(
                                            request_id,
                                            false,
                                            "28000",
                                            "the data source rejected the certificate principal",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "handshake_08001"
                                    {
                                        operation(
                                            request_id,
                                            false,
                                            "08001",
                                            "the data source rejected the client certificate",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "certificate" && outcome == "hold" {
                                        if held_connect.is_none() {
                                            held_connect =
                                                Some((request_id, connect.connection_id));
                                            skip_reply = true;
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "prompt_cancel" {
                                        // The user cancelled the scripted credential
                                        // prompt; the host maps NO_DATA to SQL_NO_DATA.
                                        operation_with_status(
                                            request_id,
                                            OperationStatus::NoData,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "cannot_prompt" {
                                        operation(
                                            request_id,
                                            false,
                                            "HY000",
                                            "the sidecar cannot display the allowed credential prompt",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "malformed" {
                                        // A well-formed failure with no SQLSTATE:
                                        // the host maps it to HY000, the documented
                                        // state for a malformed integrated reply.
                                        operation(
                                            request_id,
                                            false,
                                            "",
                                            "malformed integrated reply",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if kind == "integrated" && outcome == "hold" {
                                        if held_connect.is_none() {
                                            held_connect =
                                                Some((request_id, connect.connection_id));
                                            skip_reply = true;
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else if let Some(connected) =
                                        session.connections.get_mut(&connect.connection_id)
                                    {
                                        *connected = true;
                                        if kind == "integrated" {
                                            // The mock owns the scripted identity exchange;
                                            // the host never sends or sees this fixture.
                                            report_line(
                                                "integrated identity flex-test-integrated-identity",
                                            );
                                        }
                                        if kind == "certificate" {
                                            // The mock owns the scripted certificate
                                            // application; the host sends no identity.
                                            report_line(
                                                "certificate identity flex-test-certificate-identity",
                                            );
                                        }
                                        if mode.is_refresh_mode() {
                                            session.reject_remaining =
                                                env_var("MOCK_SIDECAR_AUTH_REJECT_COUNT")
                                                    .and_then(|value| value.parse().ok())
                                                    .unwrap_or(1);
                                        }
                                        if let Some(state) =
                                            env_var("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE")
                                        {
                                            let message = env_var("MOCK_SIDECAR_MESSAGE")
                                                .unwrap_or_else(|| {
                                                    "the data source rejected the token".to_owned()
                                                });
                                            session.late_reject = Some((state, message));
                                        }
                                        operation(
                                            request_id,
                                            true,
                                            "",
                                            "",
                                            connect.connection_id,
                                            None,
                                        )
                                    } else {
                                        operation(
                                            request_id,
                                            false,
                                            "HY000",
                                            "unknown connection id",
                                            connect.connection_id,
                                            None,
                                        )
                                    }
                                } else {
                                    legacy_connect(request_id, &connect, mode, &mut session)
                                }
                            }
                        }
                    } else {
                        legacy_connect(request_id, &connect, mode, &mut session)
                    }
                }
            }
            request::Body::BrowseConnect(browse) => {
                record_connection_string("browse_connect", &browse.in_connection_string);
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    let logged = redact_connection_string(&browse.in_connection_string);
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| writeln!(file, "{logged}")),
                    );
                }
                if matches!(mode, Mode::BrowseWrongBody) {
                    unexpected_body(request_id)
                } else if matches!(mode, Mode::BrowseDie) {
                    die_now = true;
                    unexpected_body(request_id)
                } else {
                    handlers::browse::browse_connect_reply(
                        request_id,
                        browse.connection_id,
                        &browse.in_connection_string,
                        browse.auth.as_ref(),
                        mode,
                        &session.connections,
                        &mut session.browse,
                    )
                }
            }
            request::Body::Disconnect(disconnect) => {
                if matches!(mode, Mode::DisconnectWrongBody) {
                    unexpected_body(request_id)
                } else if matches!(
                    mode,
                    Mode::DisconnectFail | Mode::DisconnectAndFreeConnectFail
                ) {
                    // A sidecar failure reply: the host still tears the
                    // connection down locally and reports 01002.
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock disconnect failure",
                        disconnect.connection_id,
                        None,
                    )
                } else {
                    match session.connections.get(&disconnect.connection_id).copied() {
                        Some(_) => {
                            // In transaction mode an incomplete transaction
                            // with autocommit OFF keeps the connection and its
                            // attribute store intact (ADR 0036). The
                            // `hang-disconnect` fixture is a slow normal
                            // disconnect: it holds the reply and then applies
                            // this same contract.
                            let incomplete = session.transactions_active()
                                && session
                                    .connection_attributes
                                    .get(&disconnect.connection_id)
                                    .is_some_and(
                                        ConnectionAttributeStore::in_incomplete_transaction,
                                    );
                            if incomplete {
                                operation(
                                    request_id,
                                    false,
                                    "25000",
                                    "An incomplete transaction is active",
                                    disconnect.connection_id,
                                    None,
                                )
                            } else {
                                session.connections.insert(disconnect.connection_id, false);
                                session.browse.remove(&disconnect.connection_id);
                                session.clear_prepared_connection(disconnect.connection_id);
                                session.clear_direct_executed_connection(disconnect.connection_id);
                                session.clear_batch_results_connection(disconnect.connection_id);
                                session.clear_catalog_cursors_connection(disconnect.connection_id);
                                session.clear_static_snapshots_connection(disconnect.connection_id);
                                session.clear_active_connection(disconnect.connection_id);
                                session.clear_statement_attributes_connection(
                                    disconnect.connection_id,
                                );
                                if let Some(store) = session
                                    .connection_attributes
                                    .get_mut(&disconnect.connection_id)
                                {
                                    store.reset_transaction();
                                }
                                // Test-only counter (G3-4): the host sends no
                                // per-statement free_stmt on disconnect, so
                                // every statement is released here.
                                let (opened, open) = session
                                    .release_statements_on_disconnect(disconnect.connection_id);
                                report_line(&format!(
                                    "statements {} opened={} open={}",
                                    disconnect.connection_id, opened, open
                                ));
                                operation(request_id, true, "", "", disconnect.connection_id, None)
                            }
                        }
                        None => operation(
                            request_id,
                            false,
                            "08003",
                            "connection not open",
                            disconnect.connection_id,
                            None,
                        ),
                    }
                }
            }
            request::Body::FreeConnect(free) => {
                session.connections.remove(&free.connection_id);
                session.browse.remove(&free.connection_id);
                session
                    .pending_fetch
                    .retain(|(connection_id, _), _| *connection_id != free.connection_id);
                session.clear_prepared_connection(free.connection_id);
                session.clear_direct_executed_connection(free.connection_id);
                session.clear_batch_results_connection(free.connection_id);
                session.clear_catalog_cursors_connection(free.connection_id);
                session.clear_static_snapshots_connection(free.connection_id);
                session.clear_active_connection(free.connection_id);
                session.clear_statement_attributes_connection(free.connection_id);
                session.clear_connection_attributes(free.connection_id);
                // Test-only counter (G3-4): drop the connection's tracker with
                // the connection record.
                let (opened, open) = session.release_statements_on_free_connect(free.connection_id);
                if matches!(
                    mode,
                    Mode::FreeConnectFail | Mode::DisconnectAndFreeConnectFail
                ) {
                    // A failed notification-only release: the host frees the
                    // DBC locally and leaves the environment usable.
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_connect failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    report_line(&format!(
                        "statements {} opened={} open={}",
                        free.connection_id, opened, open
                    ));
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::GetInfo(get_info) => {
                let txn_default = if session.transactions_active() { 1 } else { 0 };
                match session.connections.get(&get_info.connection_id) {
                    Some(true) if get_info.info_type == 46 && txn_capable_configured() => {
                        txn_capable_reply(request_id, txn_default)
                    }
                    Some(true) if get_info.info_type == 47 && user_name_configured() => {
                        user_name_reply(request_id)
                    }
                    Some(true) if matches!(mode, Mode::GetInfoFail) => {
                        info_failure(request_id, "HY000", "mock get_info failure")
                    }
                    Some(true) if matches!(mode, Mode::GetInfoMalformed) => {
                        info_malformed(request_id)
                    }
                    Some(true) => match get_info.info_type {
                        // Mirror the captured backend identity.
                        17 => info_text(request_id, "Microsoft SQL Server"),
                        18 => info_text(request_id, "16.00.4245"),
                        46 => txn_capable_reply(request_id, txn_default),
                        47 => user_name_reply(request_id),
                        _ => info_failure(request_id, "HYC00", "unsupported information type"),
                    },
                    _ => info_failure(request_id, "08003", "connection not open"),
                }
            }
            request::Body::GetTypeInfo(type_info) => {
                match session.connections.get(&type_info.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        type_info.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        type_info.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::TypeInfoFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_type_info failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            type_info.connection_id,
                            None,
                        )
                    }
                    Some(true) if matches!(mode, Mode::TypeInfoNoResult) => {
                        catalog_no_result(request_id, type_info.connection_id, false)
                    }
                    Some(true) if matches!(mode, Mode::TypeInfoNoPage) => {
                        catalog_no_page(request_id, type_info.connection_id, type_info_result())
                    }
                    Some(true) if matches!(mode, Mode::TypeInfoMalformedPage) => {
                        type_info_malformed_reply(request_id, type_info.connection_id)
                    }
                    Some(true) if matches!(mode, Mode::TypeInfoMalformedStaticPage) => {
                        type_info_malformed_static_reply(request_id, type_info.connection_id)
                    }
                    Some(true) if matches!(mode, Mode::TypeInfoWrongBody) => {
                        unexpected_body(request_id)
                    }
                    Some(true)
                        if session.is_busy(type_info.connection_id, type_info.statement_id) =>
                    {
                        busy_operation(request_id, type_info.connection_id)
                    }
                    Some(true) => {
                        let distinct = matches!(mode, Mode::TypeInfoDistinct);
                        // `type-info-static` uses the same static/bookmark
                        // catalog cursor as the default; the mode name records
                        // the test's intent.
                        let extra_column = matches!(mode, Mode::TypeInfoExtraColumn);
                        match filtered_type_info(
                            type_info.data_type,
                            session.odbc_version,
                            distinct,
                        ) {
                            Err(()) => operation(
                                request_id,
                                false,
                                "HY004",
                                "Invalid SQL data type",
                                type_info.connection_id,
                                None,
                            ),
                            Ok(mut rows) => {
                                let mut result = type_info_result();
                                if extra_column {
                                    // ADR 0026 decision 3: a driver may add
                                    // columns beyond column 19; the host passes
                                    // them through verbatim.
                                    result.columns.push(Column {
                                        name: "USERTYPE".to_owned(),
                                        type_code: SQL_INTEGER,
                                        column_size: 10,
                                        decimal_digits: 0,
                                        nullable: true,
                                        nullability: known_nullability(true),
                                        detail: None,
                                    });
                                    for row in &mut rows {
                                        row.cells.push(integer_cell(7));
                                    }
                                }
                                // A valid success replaces the statement's
                                // query state; a rejected request above leaves
                                // it unchanged.
                                let key = (type_info.connection_id, type_info.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(type_info.max_rows, type_info.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(type_info.connection_id, type_info.statement_id);
                                if matches!(mode, Mode::TypeInfoWarn) {
                                    operation_with_status(
                                        request_id,
                                        OperationStatus::SuccessWithInfo,
                                        "01000",
                                        "mock get_type_info warning",
                                        type_info.connection_id,
                                        Some(result),
                                        Some(page),
                                    )
                                } else {
                                    result_operation(
                                        request_id,
                                        type_info.connection_id,
                                        result,
                                        page,
                                    )
                                }
                            }
                        }
                    }
                }
            }
            request::Body::GetTables(tables) => {
                match session.connections.get(&tables.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        tables.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        tables.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::TablesFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_tables failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            tables.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if matches!(mode, Mode::TablesNoResult | Mode::TablesNoResultWithInfo) =>
                    {
                        catalog_no_result(
                            request_id,
                            tables.connection_id,
                            matches!(mode, Mode::TablesNoResultWithInfo),
                        )
                    }
                    Some(true) if matches!(mode, Mode::TablesNoPage) => {
                        catalog_no_page(request_id, tables.connection_id, tables_result())
                    }
                    Some(true) if session.is_busy(tables.connection_id, tables.statement_id) => {
                        busy_operation(request_id, tables.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(tables.connection_id, tables.statement_id);
                        match filtered_tables_mode(
                            &tables.catalog,
                            &tables.schema,
                            &tables.table,
                            &tables.table_type,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                tables.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (tables.connection_id, tables.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(tables.max_rows, tables.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(tables.connection_id, tables.statement_id);
                                result_operation(
                                    request_id,
                                    tables.connection_id,
                                    tables_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ColumnsFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if matches!(
                            mode,
                            Mode::ColumnsNoResult | Mode::ColumnsNoResultWithInfo
                        ) =>
                    {
                        catalog_no_result(
                            request_id,
                            columns.connection_id,
                            matches!(mode, Mode::ColumnsNoResultWithInfo),
                        )
                    }
                    Some(true) if matches!(mode, Mode::ColumnsNoPage) => {
                        catalog_no_page(request_id, columns.connection_id, columns_result())
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            &columns.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query and
                                // table-catalog state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let rows = if matches!(mode, Mode::ColumnsBatches) {
                                    batched_columns(rows)
                                } else {
                                    rows
                                };
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetPrimaryKeys(primary_keys) => {
                match session.connections.get(&primary_keys.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        primary_keys.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        primary_keys.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::PrimaryKeysFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_primary_keys failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            primary_keys.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session
                            .is_busy(primary_keys.connection_id, primary_keys.statement_id) =>
                    {
                        busy_operation(request_id, primary_keys.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            primary_keys.connection_id,
                            primary_keys.statement_id,
                        );
                        match filtered_primary_keys_mode(
                            &primary_keys.catalog,
                            &primary_keys.schema,
                            &primary_keys.table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                primary_keys.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (primary_keys.connection_id, primary_keys.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(primary_keys.max_rows, primary_keys.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(
                                    primary_keys.connection_id,
                                    primary_keys.statement_id,
                                );
                                result_operation(
                                    request_id,
                                    primary_keys.connection_id,
                                    primary_keys_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetForeignKeys(foreign_keys) => {
                match session.connections.get(&foreign_keys.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        foreign_keys.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        foreign_keys.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ForeignKeysFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_foreign_keys failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            foreign_keys.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session
                            .is_busy(foreign_keys.connection_id, foreign_keys.statement_id) =>
                    {
                        busy_operation(request_id, foreign_keys.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            foreign_keys.connection_id,
                            foreign_keys.statement_id,
                        );
                        match filtered_foreign_keys_mode(
                            &foreign_keys.pk_catalog,
                            &foreign_keys.pk_schema,
                            &foreign_keys.pk_table,
                            &foreign_keys.fk_catalog,
                            &foreign_keys.fk_schema,
                            &foreign_keys.fk_table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                foreign_keys.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (foreign_keys.connection_id, foreign_keys.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(foreign_keys.max_rows, foreign_keys.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(
                                    foreign_keys.connection_id,
                                    foreign_keys.statement_id,
                                );
                                result_operation(
                                    request_id,
                                    foreign_keys.connection_id,
                                    foreign_keys_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetStatistics(statistics) => {
                match session.connections.get(&statistics.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        statistics.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        statistics.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::StatisticsFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_statistics failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            statistics.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(statistics.connection_id, statistics.statement_id) =>
                    {
                        busy_operation(request_id, statistics.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            statistics.connection_id,
                            statistics.statement_id,
                        );
                        match filtered_statistics_mode(
                            &statistics.catalog,
                            &statistics.schema,
                            &statistics.table,
                            statistics.unique,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                statistics.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (statistics.connection_id, statistics.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(statistics.max_rows, statistics.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(statistics.connection_id, statistics.statement_id);
                                result_operation(
                                    request_id,
                                    statistics.connection_id,
                                    statistics_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetSpecialColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::SpecialColumnsFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_special_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_special_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.table,
                            columns.identifier_type,
                            columns.scope,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    special_columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetProcedures(procedures) => {
                match session.connections.get(&procedures.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        procedures.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        procedures.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ProceduresFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_procedures failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            procedures.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(procedures.connection_id, procedures.statement_id) =>
                    {
                        busy_operation(request_id, procedures.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            procedures.connection_id,
                            procedures.statement_id,
                        );
                        match filtered_procedures_mode(
                            &procedures.catalog,
                            &procedures.schema,
                            &procedures.proc,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                procedures.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (procedures.connection_id, procedures.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(procedures.max_rows, procedures.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(procedures.connection_id, procedures.statement_id);
                                result_operation(
                                    request_id,
                                    procedures.connection_id,
                                    procedures_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetTablePrivileges(privileges) => {
                match session.connections.get(&privileges.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        privileges.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        privileges.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::TablePrivilegesFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_table_privileges failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            privileges.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(privileges.connection_id, privileges.statement_id) =>
                    {
                        busy_operation(request_id, privileges.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            privileges.connection_id,
                            privileges.statement_id,
                        );
                        match filtered_table_privileges_mode(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                privileges.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (privileges.connection_id, privileges.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(privileges.max_rows, privileges.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(privileges.connection_id, privileges.statement_id);
                                result_operation(
                                    request_id,
                                    privileges.connection_id,
                                    table_privileges_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetColumnPrivileges(privileges) => {
                match session.connections.get(&privileges.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        privileges.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        privileges.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ColumnPrivilegesFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_column_privileges failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            privileges.connection_id,
                            None,
                        )
                    }
                    Some(true)
                        if session.is_busy(privileges.connection_id, privileges.statement_id) =>
                    {
                        busy_operation(request_id, privileges.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session.effective_metadata_id(
                            privileges.connection_id,
                            privileges.statement_id,
                        );
                        match filtered_column_privileges_mode(
                            &privileges.catalog,
                            &privileges.schema,
                            &privileges.table,
                            &privileges.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                privileges.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (privileges.connection_id, privileges.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page =
                                    cursor.take_page(privileges.max_rows, privileges.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(privileges.connection_id, privileges.statement_id);
                                result_operation(
                                    request_id,
                                    privileges.connection_id,
                                    column_privileges_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::GetProcedureColumns(columns) => {
                match session.connections.get(&columns.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        columns.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        columns.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ProcedureColumnsFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock get_procedure_columns failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            columns.connection_id,
                            None,
                        )
                    }
                    Some(true) if session.is_busy(columns.connection_id, columns.statement_id) => {
                        busy_operation(request_id, columns.connection_id)
                    }
                    Some(true) => {
                        let metadata_id = session
                            .effective_metadata_id(columns.connection_id, columns.statement_id);
                        match filtered_procedure_columns_mode(
                            &columns.catalog,
                            &columns.schema,
                            &columns.proc,
                            &columns.column,
                            metadata_id,
                        ) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                message,
                                columns.connection_id,
                                None,
                            ),
                            Ok(rows) => {
                                // A catalog call replaces the statement's query state.
                                let key = (columns.connection_id, columns.statement_id);
                                session.pending_fetch.remove(&key);
                                session.prepared.remove(&key);
                                let mut cursor = CatalogCursor { rows, next: 0 };
                                let page = cursor.take_page(columns.max_rows, columns.max_bytes);
                                session.catalog_cursors.insert(key, cursor);
                                session.activate(columns.connection_id, columns.statement_id);
                                result_operation(
                                    request_id,
                                    columns.connection_id,
                                    procedure_columns_result(),
                                    page,
                                )
                            }
                        }
                    }
                }
            }
            request::Body::ExecDirect(exec) => match session.connections.get(&exec.connection_id) {
                None => operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    exec.connection_id,
                    None,
                ),
                Some(false) => operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    exec.connection_id,
                    None,
                ),
                Some(true) if matches!(mode, Mode::ExecDirectWrongBody) => {
                    unexpected_body(request_id)
                }
                Some(true) => {
                    let reply = if let Some(reply) = parameter_array_response(
                        &mut session,
                        request_id,
                        exec.connection_id,
                        exec.statement_id,
                        &exec.query,
                        &exec.parameters,
                        MAX_MESSAGE_SIZE,
                        true,
                    ) {
                        let pre_execution = matches!(
                            reply.body.as_ref(),
                            Some(response::Body::Operation(operation))
                                if !operation.success && operation.parameter_rows.is_empty()
                        );
                        if !pre_execution {
                            session
                                .prepared
                                .remove(&(exec.connection_id, exec.statement_id));
                            session
                                .direct_executed
                                .remove(&(exec.connection_id, exec.statement_id));
                        }
                        if matches!(
                            reply.body.as_ref(),
                            Some(response::Body::Operation(operation)) if operation.success
                        ) {
                            session.direct_executed.insert(
                                (exec.connection_id, exec.statement_id),
                                exec.query.clone(),
                            );
                        }
                        reply
                    } else {
                        match substitute_parameters(&exec.query, &exec.parameters) {
                            Err((state, message)) => operation(
                                request_id,
                                false,
                                state,
                                &message,
                                exec.connection_id,
                                None,
                            ),
                            Ok(query) => {
                                // A new direct execution replaces the statement's
                                // prepared and retained text; only a successful reply
                                // retains the original query (before substitution).
                                session
                                    .prepared
                                    .remove(&(exec.connection_id, exec.statement_id));
                                session
                                    .direct_executed
                                    .remove(&(exec.connection_id, exec.statement_id));
                                session.clear_batch_results(exec.connection_id, exec.statement_id);
                                let reply = exec_direct_response(
                                    &mut session,
                                    request_id,
                                    &exec,
                                    &query,
                                    mode,
                                );
                                let reply =
                                    attach_output_parameters(reply, &exec.query, &exec.parameters);
                                let reply = attach_malformed_non_array_rows(reply);
                                if matches!(
                                    reply.body.as_ref(),
                                    Some(response::Body::Operation(operation)) if operation.success
                                ) {
                                    session.direct_executed.insert(
                                        (exec.connection_id, exec.statement_id),
                                        exec.query.clone(),
                                    );
                                }
                                reply
                            }
                        }
                    };
                    session.note_execution(exec.connection_id, &reply);
                    reply
                }
            },
            request::Body::Prepare(prepare) => {
                match session.connections.get(&prepare.connection_id) {
                    None | Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        prepare.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::PrepareFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock prepare failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            prepare.connection_id,
                            None,
                        )
                    }
                    Some(true) => {
                        if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                            drop(
                                std::fs::OpenOptions::new()
                                    .create(true)
                                    .append(true)
                                    .open(report)
                                    .and_then(|mut file| {
                                        writeln!(
                                            file,
                                            "prepare {} {} {}",
                                            prepare.connection_id,
                                            prepare.statement_id,
                                            prepare.query
                                        )
                                    }),
                            );
                        }
                        // `bench` returns the same metadata the cache holds; the
                        // null-result control carries none.
                        let result = if matches!(mode, Mode::BenchFloor) {
                            None
                        } else {
                            known_result(&prepare.query)
                        };
                        session.clear_catalog_cursor(prepare.connection_id, prepare.statement_id);
                        session.clear_batch_results(prepare.connection_id, prepare.statement_id);
                        session
                            .static_snapshots
                            .remove(&(prepare.connection_id, prepare.statement_id));
                        session
                            .prepared
                            .insert((prepare.connection_id, prepare.statement_id), prepare.query);
                        if matches!(mode, Mode::DieAfterPrepare) {
                            die_after = true;
                        }
                        prepared_operation(request_id, prepare.connection_id, result)
                    }
                }
            }
            request::Body::Execute(execute) => {
                match session.connections.get(&execute.connection_id) {
                    None | Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        execute.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::ExecuteFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock execute failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            execute.connection_id,
                            None,
                        )
                    }
                    Some(true) if matches!(mode, Mode::ExecuteNoData) => operation_with_status(
                        request_id,
                        OperationStatus::NoData,
                        "",
                        "",
                        execute.connection_id,
                        None,
                        None,
                    ),
                    Some(true) => {
                        let query = session
                            .prepared
                            .get(&(execute.connection_id, execute.statement_id))
                            .cloned();
                        let reply = match query {
                            // The prepared query is kept, so the statement can be
                            // executed again after its cursor is closed.
                            Some(query) => {
                                if let Some(reply) = parameter_array_response(
                                    &mut session,
                                    request_id,
                                    execute.connection_id,
                                    execute.statement_id,
                                    &query,
                                    &execute.parameters,
                                    MAX_MESSAGE_SIZE,
                                    false,
                                ) {
                                    if matches!(mode, Mode::DieAfterExecute) {
                                        die_after = true;
                                    }
                                    reply
                                } else {
                                    match substitute_parameters(&query, &execute.parameters) {
                                        Err((state, message)) => operation(
                                            request_id,
                                            false,
                                            state,
                                            &message,
                                            execute.connection_id,
                                            None,
                                        ),
                                        Ok(query) => {
                                            let reply = execute_prepared(
                                                &mut session,
                                                request_id,
                                                execute.connection_id,
                                                execute.statement_id,
                                                &query,
                                                execute.static_cursor,
                                                execute.row_limit,
                                                execute.max_rows,
                                                execute.max_bytes,
                                                mode,
                                            );
                                            let reply = attach_output_parameters(
                                                reply,
                                                &query,
                                                &execute.parameters,
                                            );
                                            let reply = attach_malformed_non_array_rows(reply);
                                            if matches!(mode, Mode::DieAfterExecute) {
                                                die_after = true;
                                            }
                                            reply
                                        }
                                    }
                                }
                            }
                            None => operation(
                                request_id,
                                false,
                                "HY010",
                                "statement is not prepared",
                                execute.connection_id,
                                None,
                            ),
                        };
                        session.note_execution(execute.connection_id, &reply);
                        reply
                    }
                }
            }
            request::Body::Fetch(fetch) => match session.connections.get(&fetch.connection_id) {
                None => operation(
                    request_id,
                    false,
                    "HY000",
                    "unknown connection id",
                    fetch.connection_id,
                    None,
                ),
                Some(false) => operation(
                    request_id,
                    false,
                    "08003",
                    "connection not open",
                    fetch.connection_id,
                    None,
                ),
                Some(true) if matches!(mode, Mode::BenchFloor) => {
                    // The null-result control has no cursor, so a fetch is the
                    // same empty success.
                    operation(request_id, true, "", "", fetch.connection_id, None)
                }
                Some(true) if matches!(mode, Mode::FetchWrongBody) => unexpected_body(request_id),
                Some(true) if matches!(mode, Mode::FetchSuccessNoPage) => {
                    operation(request_id, true, "", "", fetch.connection_id, None)
                }
                Some(true) => {
                    let key = (fetch.connection_id, fetch.statement_id);
                    report_line(&format!(
                        "fetch {} {} start_row={}",
                        fetch.connection_id, fetch.statement_id, fetch.start_row
                    ));
                    if env_var("MOCK_SIDECAR_OVERSIZE_REPLY").as_deref() == Some("1") {
                        // Ignore `max_bytes` and answer with a page over the
                        // 64 MiB transport bound: the host must report one
                        // per-request failure and keep the session usable.
                        return Dispatch::new(operation(
                            request_id,
                            true,
                            "",
                            "",
                            fetch.connection_id,
                            Some(oversize_page()),
                        ));
                    }
                    let page = if let Some(cursor) = session.catalog_cursors.get_mut(&key) {
                        if fetch.bookmark != 0 && fetch.bookmark > cursor.total() {
                            Err("invalid bookmark value")
                        } else {
                            Ok(cursor.take_page_request(
                                fetch.max_rows,
                                fetch.max_bytes,
                                fetch.start_row,
                                fetch.bookmark,
                                fetch.bookmark_offset,
                            ))
                        }
                    } else if let Some(snapshot) = session.static_snapshots.get(&key) {
                        let total = snapshot.rows.len() as u64;
                        if fetch.bookmark != 0 {
                            // A bookmark names a snapshot row; the offset
                            // moves the rowset start relative to it.
                            if fetch.bookmark > total {
                                Err("invalid bookmark value")
                            } else {
                                let target = i64::try_from(fetch.bookmark)
                                    .unwrap_or(i64::MAX)
                                    .saturating_add(fetch.bookmark_offset);
                                Ok(if target < 1 {
                                    Page {
                                        first_row: 0,
                                        row_count: total,
                                        ..Default::default()
                                    }
                                } else if target > total as i64 {
                                    Page {
                                        first_row: target as u64,
                                        row_count: total,
                                        ..Default::default()
                                    }
                                } else {
                                    static_page_from_rows(
                                        &snapshot.rows,
                                        target as u64,
                                        fetch.max_rows,
                                        fetch.max_bytes,
                                    )
                                })
                            }
                        } else {
                            Ok(static_page_from_rows(
                                &snapshot.rows,
                                fetch.start_row,
                                fetch.max_rows,
                                fetch.max_bytes,
                            ))
                        }
                    } else {
                        Ok(take_pending_page(
                            &mut session,
                            key,
                            fetch.max_rows,
                            fetch.max_bytes,
                        ))
                    };
                    match page {
                        Ok(page) => {
                            operation(request_id, true, "", "", fetch.connection_id, Some(page))
                        }
                        Err(message) => operation(
                            request_id,
                            false,
                            "HY111",
                            message,
                            fetch.connection_id,
                            None,
                        ),
                    }
                }
            },
            request::Body::SetPos(set) => {
                if matches!(mode, Mode::SetPos | Mode::Bulk) {
                    let (reply, set_pos_die) = set_pos_reply(request_id, &mut session, set);
                    if set_pos_die {
                        die_after = true;
                    }
                    reply
                } else {
                    operation(
                        request_id,
                        false,
                        "HYC00",
                        "SQLSetPos is not supported in this mode",
                        set.connection_id,
                        None,
                    )
                }
            }
            request::Body::Bulk(bulk) => {
                if matches!(mode, Mode::Bulk) {
                    bulk_reply(request_id, &mut session, bulk)
                } else {
                    operation(
                        request_id,
                        false,
                        "HYC00",
                        "SQLBulkOperations is not supported in this mode",
                        bulk.connection_id,
                        None,
                    )
                }
            }
            request::Body::Enumerate(enumerate) => enumerate_reply(request_id, &enumerate),
            request::Body::DescribeParam(describe) => {
                if matches!(mode, Mode::DescribeParamMalformed) {
                    describe_param_malformed(request_id)
                } else if session.connections.get(&describe.connection_id) != Some(&true) {
                    describe_param_failure(request_id, "08003", "connection not open")
                } else if let Some(query) = session
                    .prepared
                    .get(&(describe.connection_id, describe.statement_id))
                    .or_else(|| {
                        session
                            .direct_executed
                            .get(&(describe.connection_id, describe.statement_id))
                    })
                {
                    // The mock parses markers so the host's SQLDescribeParam
                    // path is exercised without a real data source. The
                    // prepared text wins; otherwise the retained direct
                    // execute text answers while its cursor is live.
                    let count = parameter_marker_count(query) as u32;
                    if describe.parameter_number == 0 || describe.parameter_number > count {
                        describe_param_failure(request_id, "07009", "invalid parameter number")
                    } else {
                        describe_param_success(request_id, describe.parameter_number)
                    }
                } else {
                    describe_param_failure(request_id, "HY010", "statement is not prepared")
                }
            }
            request::Body::EndTran(end_tran) => {
                end_tran_reply(request_id, mode, &mut session, end_tran)
            }
            request::Body::SetAttribute(set) => {
                set_attribute_reply(request_id, mode, &mut session, set)
            }
            request::Body::GetAttribute(get) => {
                get_attribute_reply(request_id, mode, &session, get)
            }
            request::Body::FreeStmt(free) => {
                session
                    .pending_fetch
                    .remove(&(free.connection_id, free.statement_id));
                session.clear_batch_results(free.connection_id, free.statement_id);
                session
                    .catalog_cursors
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .static_snapshots
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .prepared
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .direct_executed
                    .remove(&(free.connection_id, free.statement_id));
                session
                    .statement_attributes
                    .remove(&(free.connection_id, free.statement_id));
                session.deactivate(free.connection_id, free.statement_id);
                session.close_statement(free.connection_id, free.statement_id);
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| {
                                writeln!(
                                    file,
                                    "free_stmt {} {}",
                                    free.connection_id, free.statement_id
                                )
                            }),
                    );
                }
                if matches!(mode, Mode::FreeStmtFail) {
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_stmt failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::FreeCursor(free) => {
                if let Some(report) = env_var("MOCK_SIDECAR_REPORT") {
                    drop(
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(report)
                            .and_then(|mut file| {
                                writeln!(
                                    file,
                                    "free_cursor {} {}",
                                    free.connection_id, free.statement_id
                                )
                            }),
                    );
                }
                if matches!(mode, Mode::FreeCursorFail) {
                    operation(
                        request_id,
                        false,
                        "HY000",
                        "mock free_cursor failure",
                        free.connection_id,
                        None,
                    )
                } else {
                    // A cursor close releases the active-cursor state (the
                    // slot, pending page, catalog cursor, and static snapshot)
                    // but keeps the prepared text, retained direct-execute
                    // text, and statement attributes. It is idempotent.
                    let key = (free.connection_id, free.statement_id);
                    session.pending_fetch.remove(&key);
                    session.catalog_cursors.remove(&key);
                    session.static_snapshots.remove(&key);
                    session.clear_batch_results(free.connection_id, free.statement_id);
                    session.deactivate(free.connection_id, free.statement_id);
                    operation(request_id, true, "", "", free.connection_id, None)
                }
            }
            request::Body::MoreResults(more) => {
                match session.connections.get(&more.connection_id) {
                    None => operation(
                        request_id,
                        false,
                        "HY000",
                        "unknown connection id",
                        more.connection_id,
                        None,
                    ),
                    Some(false) => operation(
                        request_id,
                        false,
                        "08003",
                        "connection not open",
                        more.connection_id,
                        None,
                    ),
                    Some(true) if matches!(mode, Mode::MoreResultsFail) => {
                        let state =
                            env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "HY000".to_owned());
                        let message = env_var("MOCK_SIDECAR_MESSAGE")
                            .unwrap_or_else(|| "mock more_results failure".to_owned());
                        operation(
                            request_id,
                            false,
                            &state,
                            &message,
                            more.connection_id,
                            None,
                        )
                    }
                    Some(true) if matches!(mode, Mode::MoreResultsWrongBody) => {
                        unexpected_body(request_id)
                    }
                    Some(true) if matches!(mode, Mode::MoreResultsEmpty) => {
                        operation(request_id, true, "", "", more.connection_id, None)
                    }
                    Some(true) => {
                        let key = (more.connection_id, more.statement_id);
                        report_line(&format!(
                            "more_results {} {}",
                            more.connection_id, more.statement_id
                        ));
                        let item = match session.batch_results.get_mut(&key) {
                            Some(items) if !items.is_empty() => Some(items.remove(0)),
                            _ => None,
                        };
                        match item {
                            None => {
                                // No batch remains (a single-statement execute
                                // or an exhausted batch): NO_DATA. The
                                // statement no longer holds the connection slot.
                                session.batch_results.remove(&key);
                                session.pending_fetch.remove(&key);
                                session.deactivate(more.connection_id, more.statement_id);
                                operation_with_status(
                                    request_id,
                                    OperationStatus::NoData,
                                    "",
                                    "",
                                    more.connection_id,
                                    None,
                                    None,
                                )
                            }
                            Some(BatchResult::Result { result, page }) => {
                                // The next result set replaces the current
                                // cursor and its pending page.
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                result_operation(request_id, more.connection_id, result, page)
                            }
                            Some(BatchResult::Count {
                                affected,
                                unavailable,
                            }) => {
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                count_operation(
                                    request_id,
                                    more.connection_id,
                                    affected,
                                    unavailable,
                                )
                            }
                            Some(BatchResult::Error {
                                sql_state,
                                error_message,
                                diagnostics,
                            }) => {
                                session.pending_fetch.remove(&key);
                                if session.batch_results.get(&key).is_some_and(Vec::is_empty) {
                                    session.batch_results.remove(&key);
                                    session.deactivate(more.connection_id, more.statement_id);
                                }
                                error_operation(
                                    request_id,
                                    more.connection_id,
                                    &sql_state,
                                    &error_message,
                                    diagnostics,
                                )
                            }
                        }
                    }
                }
            }
            // The server SDK intercepts a matching cancel before this handler
            // and answers the held call with HY008. These branches cover a
            // direct-frame client: a non-matching cancel is acknowledged with
            // `success = true` and no SQLSTATE (ADR 0002 decision 5).
            request::Body::Cancel(cancel) => {
                if mode.is_cancel_hang() {
                    match held_connect {
                        Some((held_id, _)) if held_id == cancel.target_request_id => {
                            held_connect = None;
                            response(
                                request_id,
                                response::Body::Cancel(CancelResponse {
                                    target_request_id: cancel.target_request_id,
                                    accepted: true,
                                    success: true,
                                    sql_state: String::new(),
                                    error_message: String::new(),
                                    diagnostics: Vec::new(),
                                }),
                            )
                        }
                        // Defensive: the host validates the cancel target
                        // against its in-flight record before writing a frame.
                        _ => response(
                            request_id,
                            response::Body::Cancel(CancelResponse {
                                target_request_id: cancel.target_request_id,
                                accepted: true,
                                success: true,
                                sql_state: String::new(),
                                error_message: String::new(),
                                diagnostics: Vec::new(),
                            }),
                        ),
                    }
                } else if mode.is_cancel_mode() || mode.is_async_hold() {
                    response(
                        request_id,
                        response::Body::Cancel(CancelResponse {
                            target_request_id: cancel.target_request_id,
                            accepted: true,
                            success: true,
                            sql_state: String::new(),
                            error_message: String::new(),
                            diagnostics: Vec::new(),
                        }),
                    )
                } else {
                    response(
                        request_id,
                        response::Body::Cancel(CancelResponse {
                            target_request_id: cancel.target_request_id,
                            accepted: false,
                            success: false,
                            sql_state: "HYC00".to_owned(),
                            error_message: "mock sidecar does not support cancellation".to_owned(),
                            diagnostics: Vec::new(),
                        }),
                    )
                }
            }
        };

        // Test-only statement counter (G3-4): a successful connect resets the
        // connection's counts; a successful statement-scoped request records
        // its statement id while the connection is open.
        if reply_succeeded(&reply) {
            if let Some(connection_id) = connect_connection_id {
                session.reset_statement_tracker(connection_id);
            }
            if let Some((connection_id, statement_id)) = recorded_statement {
                session.record_statement(connection_id, statement_id);
            }
        }

        self.session = session;
        self.env_live = env_live;
        self.held_connect = held_connect;
        self.held_operation = held_operation;

        // Reply-level faults live in the transport-neutral dispatch.
        if matches!(mode, Mode::WrongRequestId) {
            reply.request_id = reply.request_id.wrapping_add(1);
        } else if matches!(mode, Mode::NoResponseBody) {
            reply.body = None;
        }

        Dispatch {
            reply,
            free_env,
            die_after,
            die_now,
            skip_reply,
        }
    }
}

/// The `(connection_id, statement_id)` a successful statement-scoped request
/// records in the test-only statement counter (G3-4). `free_stmt` and
/// `free_cursor` are handled separately.
fn statement_to_record(body: &request::Body) -> Option<(u64, u64)> {
    match body {
        request::Body::Prepare(r) => Some((r.connection_id, r.statement_id)),
        request::Body::Execute(r) => Some((r.connection_id, r.statement_id)),
        request::Body::ExecDirect(r) => Some((r.connection_id, r.statement_id)),
        request::Body::Fetch(r) => Some((r.connection_id, r.statement_id)),
        request::Body::DescribeParam(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetTables(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetColumns(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetPrimaryKeys(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetForeignKeys(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetStatistics(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetSpecialColumns(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetProcedures(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetProcedureColumns(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetTablePrivileges(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetColumnPrivileges(r) => Some((r.connection_id, r.statement_id)),
        request::Body::GetTypeInfo(r) => Some((r.connection_id, r.statement_id)),
        request::Body::MoreResults(r) => Some((r.connection_id, r.statement_id)),
        request::Body::SetPos(r) => Some((r.connection_id, r.statement_id)),
        request::Body::Bulk(r) => Some((r.connection_id, r.statement_id)),
        request::Body::SetAttribute(r) if r.scope == AttributeScope::Statement as i32 => {
            Some((r.connection_id, r.statement_id))
        }
        request::Body::GetAttribute(r) if r.scope == AttributeScope::Statement as i32 => {
            Some((r.connection_id, r.statement_id))
        }
        _ => None,
    }
}

/// Whether a reply reports success for the test-only statement counter.
fn reply_succeeded(reply: &Response) -> bool {
    match reply.body.as_ref() {
        Some(response::Body::Operation(reply)) => reply.success,
        Some(response::Body::DescribeParam(reply)) => reply.success,
        Some(response::Body::Attribute(reply)) => reply.success,
        _ => false,
    }
}
