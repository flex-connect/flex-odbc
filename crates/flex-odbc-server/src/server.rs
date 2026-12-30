//! The TLS accept loop, per-connection server task, idle policy, and shutdown.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use flex_odbc_proto::grpc::sidecar_server::SidecarServer;
use flex_odbc_proto::tonic::transport::Server;
use flex_odbc_proto::tonic::transport::server::Connected;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio_stream::StreamExt;

use crate::config::{MAX_DECODING_MESSAGE_SIZE, MAX_MESSAGE_SIZE, ServerConfig, ServerError};
use crate::service::{AuthService, SidecarService};
use crate::session::{DynSessionFactory, SessionFactory, SessionLauncher, SessionSlot};

/// A validated configuration bound to a listener.
///
/// `local_addr` and `live_connections` stay available while [`serve`] runs.
///
/// [`serve`]: BoundServer::serve
pub struct BoundServer {
    listener: Mutex<Option<std::net::TcpListener>>,
    addr: SocketAddr,
    config: Arc<ServerConfig>,
    /// The tonic server builder, including the TLS acceptor built once from
    /// the configuration. Cloning it per connection shares the TLS material.
    server: Server,
    launcher: Arc<SessionLauncher>,
}

/// Bind the listener synchronously and validate before binding, so a local
/// configuration defect never starts a listener.
pub fn bind(
    config: ServerConfig,
    factory: impl SessionFactory,
) -> Result<BoundServer, ServerError> {
    config.validate()?;
    let tls = config.tls.server_tls()?;
    let server = Server::builder()
        .tls_config(tls)
        .map_err(|error| ServerError::Config(error.to_string()))?;
    let server = apply_limits(server, &config);
    let listener = std::net::TcpListener::bind(config.bind)?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let config = Arc::new(config);
    let live = Arc::new(AtomicUsize::new(0));
    let factory: Arc<dyn DynSessionFactory> = Arc::new(factory);
    let launcher = Arc::new(SessionLauncher::new(factory, live, config.max_connections));
    Ok(BoundServer {
        listener: Mutex::new(Some(listener)),
        addr,
        config,
        server,
        launcher,
    })
}

/// Apply the stream, concurrency, and HTTP/2 keepalive limits to the tonic
/// builder. A zero value disables the corresponding limit. TCP keepalive is
/// applied per accepted socket in [`BoundServer::serve`] because tonic ignores
/// its builder setting when serving a custom incoming stream. Tonic's
/// `http2_keepalive_timeout` setter ignores `None`, so a zero timeout leaves
/// tonic's 20-second default, effective only while the interval is enabled.
fn apply_limits(mut server: Server, config: &ServerConfig) -> Server {
    if config.max_concurrent_streams != 0 {
        server = server.max_concurrent_streams(Some(config.max_concurrent_streams));
    }
    if config.concurrency_limit_per_connection != 0 {
        server = server.concurrency_limit_per_connection(config.concurrency_limit_per_connection);
    }
    server = server.http2_keepalive_interval(nonzero(config.http2_keepalive_interval));
    server = server.http2_keepalive_timeout(nonzero(config.http2_keepalive_timeout));
    server
}

fn nonzero(duration: Duration) -> Option<Duration> {
    if duration.is_zero() {
        None
    } else {
        Some(duration)
    }
}

/// Apply the configured TCP keepalive to an accepted socket. `Duration::ZERO`
/// leaves the socket's keepalive disabled.
fn apply_tcp_keepalive(stream: &TcpStream, keepalive: Duration) -> io::Result<()> {
    if keepalive.is_zero() {
        return Ok(());
    }
    let socket = socket2::SockRef::from(stream);
    socket.set_tcp_keepalive(&socket2::TcpKeepalive::new().with_time(keepalive))
}

impl BoundServer {
    /// The bound address, including an ephemeral port chosen by the OS.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Live authenticated sessions: created on the first authorized call and
    /// released on cleanup.
    pub fn live_connections(&self) -> usize {
        self.launcher.live_count()
    }

    /// Accept channels until `shutdown` completes, then close every live
    /// session and wait for the per-connection tasks to finish.
    pub async fn serve(&self, shutdown: impl Future<Output = ()>) -> Result<(), ServerError> {
        let listener = self
            .listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            .ok_or_else(|| ServerError::Config("the server is already serving".to_owned()))?;
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let (shutdown_tx, _) = watch::channel(false);
        let mut tasks = JoinSet::new();
        tokio::pin!(shutdown);

        loop {
            reap_finished_tasks(&mut tasks);
            tokio::select! {
                _ = &mut shutdown => break,
                Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _peer)) => {
                            if let Err(error) =
                                apply_tcp_keepalive(&stream, self.config.tcp_keepalive)
                            {
                                eprintln!(
                                    "flex-odbc-server: setting TCP keepalive failed: {error}"
                                );
                                continue;
                            }
                            if !self.launcher.reserve_pre_auth() {
                                // At the pre-auth cap: drop the accepted stream
                                // and keep accepting. No task or session is
                                // created.
                                continue;
                            }
                            let slot = Arc::new(SessionSlot::lazy(Arc::clone(&self.launcher)));
                            tasks.spawn(serve_connection(
                                stream,
                                slot,
                                Arc::clone(&self.config),
                                self.server.clone(),
                                shutdown_tx.subscribe(),
                            ));
                        }
                        Err(error) => {
                            eprintln!("flex-odbc-server: accept failed: {error}");
                        }
                    }
                }
            }
        }

        shutdown_tx.send(true).unwrap_or(());
        while tasks.join_next().await.is_some() {}
        Ok(())
    }

    /// Own a runtime and serve until the process ends.
    pub fn serve_blocking(self) -> Result<(), ServerError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| ServerError::Io(std::io::Error::other(error)))?;
        runtime.block_on(self.serve(std::future::pending::<()>()))
    }
}

/// Join every finished connection task without waiting for live ones.
pub(crate) fn reap_finished_tasks(tasks: &mut JoinSet<()>) {
    while tasks.try_join_next().is_some() {}
}

/// Bind, then own a runtime and serve until the process ends.
pub fn serve_blocking(
    config: ServerConfig,
    factory: impl SessionFactory,
) -> Result<(), ServerError> {
    bind(config, factory)?.serve_blocking()
}

async fn serve_connection(
    stream: TcpStream,
    slot: Arc<SessionSlot>,
    config: Arc<ServerConfig>,
    server: Server,
    shutdown: watch::Receiver<bool>,
) {
    // The connection's one-shot server is driven by an incoming stream that
    // yields exactly this TCP stream. A wrapper reports the channel ending to
    // the cleanup guard and to the server's shutdown signal, because the
    // incoming stream itself stays pending.
    let (close_tx, mut close_rx) = watch::channel(false);
    let cleanup = Arc::new(ConnectionCleanup {
        done: AtomicBool::new(false),
        close: close_tx,
        slot: Arc::clone(&slot),
    });
    let idle = tokio::spawn(idle_watch(
        Arc::clone(&slot),
        config.idle_timeout,
        config.connected_idle_timeout,
        Arc::clone(&cleanup),
    ));

    let service = SidecarService::new(Arc::clone(&slot), Arc::clone(&config));
    let generated = SidecarServer::new(service)
        .max_encoding_message_size(MAX_MESSAGE_SIZE)
        .max_decoding_message_size(MAX_DECODING_MESSAGE_SIZE);
    let authed = AuthService::new(generated, Arc::clone(&config));

    let mut global = shutdown;
    let signal = async move {
        tokio::select! {
            _ = wait_true(&mut close_rx) => {}
            _ = wait_true(&mut global) => {}
        }
    };

    let tracked = TrackedStream {
        inner: stream,
        cleanup: Arc::clone(&cleanup),
    };
    let incoming = tokio_stream::once(Ok::<_, io::Error>(tracked))
        .chain(tokio_stream::pending::<Result<TrackedStream, io::Error>>());
    let mut server = server;
    let router = server.add_service(authed);
    let result = router
        .serve_with_incoming_shutdown(incoming, signal)
        .await
        .map_err(|error| error.to_string());

    idle.abort();
    drop(idle.await);
    let final_cleanup = Arc::clone(&cleanup);
    drop(tokio::task::spawn_blocking(move || final_cleanup.run()).await);
    if let Err(error) = result {
        eprintln!("flex-odbc-server: connection ended: {error}");
    }
}

/// Runs a channel's cleanup exactly once, on the blocking task that follows
/// the generated server, whichever trigger signalled the shutdown first.
struct ConnectionCleanup {
    done: AtomicBool,
    close: watch::Sender<bool>,
    slot: Arc<SessionSlot>,
}

impl ConnectionCleanup {
    fn run(&self) {
        if self.done.swap(true, Ordering::AcqRel) {
            return;
        }
        self.close.send(true).unwrap_or(());
        self.slot.close_once();
    }
}

/// The TCP stream handed to the generated server, reporting when the channel
/// ends so its session can be cleaned up.
struct TrackedStream {
    inner: TcpStream,
    cleanup: std::sync::Arc<ConnectionCleanup>,
}

impl Drop for TrackedStream {
    fn drop(&mut self) {
        // Only signal the connection's shutdown. The blocking cleanup (the
        // session's close and the live-count decrement) runs on a blocking
        // task after the generated server returns, so dropping this stream on
        // an async worker never takes the handler mutex.
        self.cleanup.close.send(true).unwrap_or(());
    }
}

impl AsyncRead for TrackedStream {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_read(context, buffer)
    }
}

impl AsyncWrite for TrackedStream {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(context)
    }
}

impl Connected for TrackedStream {
    type ConnectInfo = ();

    fn connect_info(&self) -> Self::ConnectInfo {}
}

/// Wait until the watch flag is true or every sender is gone.
async fn wait_true(receiver: &mut watch::Receiver<bool>) {
    loop {
        if *receiver.borrow() {
            return;
        }
        if receiver.changed().await.is_err() {
            return;
        }
    }
}

/// Close a quiet channel after `timeout`, and a connected session after the
/// hard `connected_timeout` cap. Never closes while a call is in flight.
async fn idle_watch(
    slot: Arc<SessionSlot>,
    timeout: Duration,
    connected_timeout: Duration,
    cleanup: Arc<ConnectionCleanup>,
) {
    if timeout.is_zero() && connected_timeout.is_zero() {
        return;
    }
    loop {
        let notified = slot.activity_notified();
        tokio::pin!(notified);
        let limit = if slot.connected_count() > 0 {
            connected_timeout
        } else {
            timeout
        };
        if limit.is_zero() {
            notified.await;
            continue;
        }
        let idle = slot.time_since_activity();
        if idle >= limit {
            if slot.begin_idle_close(timeout, connected_timeout) {
                cleanup.close.send(true).unwrap_or(());
                return;
            }
            // A call is in flight or the slot is already closing; wait for the
            // next activity notification.
            notified.await;
            continue;
        }
        let remaining = limit - idle;
        tokio::select! {
            _ = &mut notified => {}
            _ = tokio::time::sleep(remaining) => {}
        }
    }
}
