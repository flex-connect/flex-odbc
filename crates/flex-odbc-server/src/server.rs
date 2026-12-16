//! The TLS accept loop, per-connection server task, idle policy, and shutdown.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

use crate::config::{MAX_MESSAGE_SIZE, ServerConfig, ServerError};
use crate::service::SidecarService;
use crate::session::{DynSessionFactory, SessionFactory, SessionSlot};

/// A validated configuration bound to a listener.
///
/// `local_addr` and `live_connections` stay available while [`serve`] runs.
///
/// [`serve`]: BoundServer::serve
pub struct BoundServer {
    listener: Mutex<Option<std::net::TcpListener>>,
    addr: SocketAddr,
    config: ServerConfig,
    factory: Box<dyn DynSessionFactory>,
    live: std::sync::Arc<AtomicUsize>,
}

/// Bind the listener synchronously and validate before binding, so a local
/// configuration defect never starts a listener.
pub fn bind(
    config: ServerConfig,
    factory: impl SessionFactory,
) -> Result<BoundServer, ServerError> {
    config.validate()?;
    let listener = std::net::TcpListener::bind(config.bind)?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    Ok(BoundServer {
        listener: Mutex::new(Some(listener)),
        addr,
        config,
        factory: Box::new(factory),
        live: std::sync::Arc::new(AtomicUsize::new(0)),
    })
}

impl BoundServer {
    /// The bound address, including an ephemeral port chosen by the OS.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Accepted channels that are still open.
    pub fn live_connections(&self) -> usize {
        self.live.load(Ordering::SeqCst)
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
            tokio::select! {
                _ = &mut shutdown => break,
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _peer)) => {
                            let session = match self.factory.create_session() {
                                Ok(session) => session,
                                Err(error) => {
                                    eprintln!(
                                        "flex-odbc-server: session creation failed: {error}"
                                    );
                                    continue;
                                }
                            };
                            self.live.fetch_add(1, Ordering::SeqCst);
                            let slot = std::sync::Arc::new(SessionSlot::new(session));
                            tasks.spawn(serve_connection(
                                stream,
                                slot,
                                self.config.clone(),
                                shutdown_tx.subscribe(),
                                std::sync::Arc::clone(&self.live),
                            ));
                        }
                        Err(error) => {
                            eprintln!("flex-odbc-server: accept failed: {error}");
                        }
                    }
                }
            }
        }

        let _ = shutdown_tx.send(true);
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

/// Bind, then own a runtime and serve until the process ends.
pub fn serve_blocking(
    config: ServerConfig,
    factory: impl SessionFactory,
) -> Result<(), ServerError> {
    bind(config, factory)?.serve_blocking()
}

async fn serve_connection(
    stream: TcpStream,
    slot: std::sync::Arc<SessionSlot>,
    config: ServerConfig,
    shutdown: watch::Receiver<bool>,
    live: std::sync::Arc<AtomicUsize>,
) {
    // The connection's one-shot server is driven by an incoming stream that
    // yields exactly this TCP stream. A wrapper reports the channel ending to
    // the cleanup guard and to the server's shutdown signal, because the
    // incoming stream itself stays pending.
    let (close_tx, mut close_rx) = watch::channel(false);
    let cleanup = std::sync::Arc::new(ConnectionCleanup {
        done: AtomicBool::new(false),
        close: close_tx,
        slot: std::sync::Arc::clone(&slot),
        live,
    });
    let idle = tokio::spawn(idle_watch(
        std::sync::Arc::clone(&slot),
        config.idle_timeout,
        std::sync::Arc::clone(&cleanup),
    ));

    let method = crate::authorization::auth_method(
        config.token.is_some(),
        config.tls.client_ca_pem.is_some(),
    );
    let service = SidecarService::new(
        std::sync::Arc::clone(&slot),
        config.token.clone(),
        method,
        config.principal.clone(),
        config.policy.clone(),
        config.advertise_cancel,
    );
    let generated = SidecarServer::new(service)
        .max_encoding_message_size(MAX_MESSAGE_SIZE)
        .max_decoding_message_size(MAX_MESSAGE_SIZE);

    let mut global = shutdown;
    let signal = async move {
        tokio::select! {
            _ = wait_true(&mut close_rx) => {}
            _ = wait_true(&mut global) => {}
        }
    };

    let tracked = TrackedStream {
        inner: stream,
        cleanup: std::sync::Arc::clone(&cleanup),
    };
    let incoming = tokio_stream::once(Ok::<_, io::Error>(tracked))
        .chain(tokio_stream::pending::<Result<TrackedStream, io::Error>>());
    let result = match config.tls.server_tls() {
        Ok(tls) => match Server::builder().tls_config(tls) {
            Ok(mut builder) => builder
                .add_service(generated)
                .serve_with_incoming_shutdown(incoming, signal)
                .await
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        },
        Err(error) => Err(error.to_string()),
    };

    idle.abort();
    let _ = idle.await;
    let final_cleanup = std::sync::Arc::clone(&cleanup);
    let _ = tokio::task::spawn_blocking(move || final_cleanup.run()).await;
    if let Err(error) = result {
        eprintln!("flex-odbc-server: connection ended: {error}");
    }
}

/// Runs a channel's cleanup exactly once, on the blocking task that follows
/// the generated server, whichever trigger signalled the shutdown first.
struct ConnectionCleanup {
    done: AtomicBool,
    close: watch::Sender<bool>,
    slot: std::sync::Arc<SessionSlot>,
    live: std::sync::Arc<AtomicUsize>,
}

impl ConnectionCleanup {
    fn run(&self) {
        if self.done.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.close.send(true);
        self.slot.close_once();
        self.live.fetch_sub(1, Ordering::SeqCst);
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
        let _ = self.cleanup.close.send(true);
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

/// Close a quiet channel after `timeout`, but never while a call is in flight
/// or a connection under the session is connected.
async fn idle_watch(
    slot: std::sync::Arc<SessionSlot>,
    timeout: Duration,
    cleanup: std::sync::Arc<ConnectionCleanup>,
) {
    if timeout.is_zero() {
        return;
    }
    loop {
        if slot.in_flight_count() > 0 || slot.connected_count() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
            continue;
        }
        let idle = slot.time_since_activity();
        if idle >= timeout {
            let _ = cleanup.close.send(true);
            return;
        }
        tokio::time::sleep(timeout - idle).await;
    }
}
