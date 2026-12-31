#[cfg(test)]
mod inner {
    use super::super::*;
    use crate::session::CallDeadline;

    #[test]
    fn restore_connections_upgrades_weak_children() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let live_id = handles::alloc_dbc(env_id, WireConnId::new(7)).expect("live dbc");
        let freed_id = handles::alloc_dbc(env_id, WireConnId::new(8)).expect("freed dbc");
        let live = handles::get_dbc(live_id).expect("live object");
        let (alt, requests) = stub_session(false);
        live.bind_session(Some(Arc::clone(&alt)));
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(freed_id.get())),
            SQL_SUCCESS
        );
        let sidecar = alt.sidecar_handle().expect("alt sidecar");
        let responder_sidecar = Arc::clone(&sidecar);
        let responder = std::thread::spawn(move || {
            let request = requests
                .recv_timeout(Duration::from_secs(5))
                .expect("alloc_connect");
            assert!(matches!(request.body, Some(request::Body::AllocConnect(_))));
            responder_sidecar.dispatch_for_test(response(
                request.request_id,
                response::Body::Operation(OperationResponse {
                    success: true,
                    connection_id: 77,
                    ..Default::default()
                }),
            ));
        });
        env.restore_connections_on(
            &alt,
            sidecar.as_ref(),
            0,
            CallDeadline::after(Duration::from_secs(2)),
        )
        .expect("restore");
        responder.join().expect("responder");
        assert_eq!(live.connection_id().get(), 77);
        assert!(!handles::is_live(freed_id.get()));
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(live_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }
}
