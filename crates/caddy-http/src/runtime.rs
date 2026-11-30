// SPDX-License-Identifier: Apache-2.0
use crate::{
    Metrics, ServerError,
    io::{DeadlineIo, lock},
    metrics::ActiveConnection,
    router,
};
use axum::{
    Router,
    body::Body,
    http::{HeaderValue, Request, header},
};
use http_body_util::BodyExt;
use hyper::{body::Body as _, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use rusty_caddy_core::{Config, Limits};
use std::{
    future::Future,
    io,
    net::SocketAddr,
    num::NonZeroUsize,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, watch},
    task::JoinSet,
};
use tower::ServiceExt;

/// Maximum time to drain admitted connections after shutdown.
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

/// Rust-specific admission and observability controls, separate from Caddy JSON.
#[derive(Clone, Copy, Debug)]
pub struct RuntimeOptions {
    /// Shared connection cap across all listeners/servers. Saturation closes new accepts.
    pub max_connections: NonZeroUsize,
    /// Emit structured request-completion events through tracing.
    pub access_log: bool,
}
impl Default for RuntimeOptions {
    fn default() -> Self {
        Self {
            max_connections: NonZeroUsize::new(256).expect("nonzero constant"),
            access_log: false,
        }
    }
}

#[derive(Debug)]
struct Listener {
    socket: TcpListener,
    app: Router,
    limits: Limits,
    name: String,
}

/// All listeners provisioned and bound before any connection is accepted.
#[derive(Debug)]
pub struct BoundServer {
    listeners: Vec<Listener>,
    addresses: Vec<SocketAddr>,
    options: RuntimeOptions,
    metrics: Metrics,
}
impl BoundServer {
    /// Bind using the default Rust connection cap.
    /// # Errors
    /// Returns socket or configuration errors without leaving listeners active.
    pub async fn bind(config: Config) -> Result<Self, ServerError> {
        Self::bind_with_options(config, RuntimeOptions::default()).await
    }

    /// Bind with explicit process-wide connection and access-log settings.
    /// # Errors
    /// Returns invalid-option or bind errors. All acquired listeners drop on failure.
    pub async fn bind_with_options(
        config: Config,
        options: RuntimeOptions,
    ) -> Result<Self, ServerError> {
        if options.max_connections.get() > 65535 {
            return Err(ServerError::Options(
                "max_connections must be between 1 and 65535",
            ));
        }
        let mut listeners = Vec::new();
        let mut addresses = Vec::new();
        for server in config.into_servers() {
            let app = router(&server);
            for &address in server.listen() {
                let socket = TcpListener::bind(address)
                    .await
                    .map_err(|source| ServerError::Bind { address, source })?;
                addresses.push(socket.local_addr()?);
                listeners.push(Listener {
                    socket,
                    app: app.clone(),
                    limits: server.limits().clone(),
                    name: server.name().to_string(),
                });
            }
        }
        Ok(Self {
            listeners,
            addresses,
            options,
            metrics: Metrics::default(),
        })
    }
    /// Bound socket addresses, including assigned ephemeral ports.
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }
    /// Retain a metrics handle while serving or after shutdown.
    pub fn metrics(&self) -> Metrics {
        self.metrics.clone()
    }

    /// Serve until shutdown, then drain all owned connection tasks with a deadline.
    /// Dropping this future aborts accept loops and their connection tasks.
    /// # Errors
    /// Returns listener, task, or bounded-drain errors.
    pub async fn serve(self, shutdown: impl Future<Output = ()>) -> Result<(), ServerError> {
        let permits = Arc::new(Semaphore::new(self.options.max_connections.get()));
        let (stop, receiver) = watch::channel(false);
        let mut tasks = JoinSet::new();
        for listener in self.listeners {
            tasks.spawn(serve_listener(
                listener,
                permits.clone(),
                self.options,
                self.metrics.clone(),
                receiver.clone(),
            ));
        }
        tokio::pin!(shutdown);
        tokio::select! {
            () = &mut shutdown => {},
            result = tasks.join_next() => { if let Some(result) = result { result??; } return Err(ServerError::Stopped); }
        }
        let _ = stop.send(true);
        tokio::time::timeout(SHUTDOWN_TIMEOUT, async {
            while let Some(result) = tasks.join_next().await {
                result??;
            }
            Ok::<_, ServerError>(())
        })
        .await
        .map_err(|_| ServerError::ShutdownTimeout)??;
        let metrics = self.metrics.snapshot();
        tracing::info!(
            accepted_connections = metrics.accepted_connections,
            active_connections = metrics.active_connections,
            rejected_connections = metrics.rejected_connections,
            requests = metrics.requests,
            client_errors = metrics.client_errors,
            server_errors = metrics.server_errors,
            timed_out_connections = metrics.timed_out_connections,
            protocol_errors = metrics.protocol_errors,
            "HTTP runtime stopped"
        );
        Ok(())
    }
}

async fn stopping(receiver: &mut watch::Receiver<bool>) {
    let _ = receiver.wait_for(|stopped| *stopped).await;
}

async fn serve_listener(
    listener: Listener,
    permits: Arc<Semaphore>,
    options: RuntimeOptions,
    metrics: Metrics,
    mut stop: watch::Receiver<bool>,
) -> Result<(), ServerError> {
    let mut connections = JoinSet::new();
    loop {
        while let Some(result) = connections.try_join_next() {
            result?;
        }
        tokio::select! {
            biased;
            () = stopping(&mut stop) => break,
            accepted = listener.socket.accept() => {
                let (stream, peer) = match accepted {
                    Ok(accepted) => accepted,
                    Err(error) if matches!(error.kind(), io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset | io::ErrorKind::Interrupted) => continue,
                    Err(error) => return Err(error.into()),
                };
                metrics.0.accepted.fetch_add(1, Ordering::Relaxed);
                let Ok(permit) = permits.clone().try_acquire_owned() else {
                    metrics.0.rejected.fetch_add(1, Ordering::Relaxed);
                    drop(stream);
                    continue;
                };
                if let Err(error) = stream.set_nodelay(true) { tracing::debug!(%peer, %error, "socket setup failed"); continue; }
                let guard = ActiveConnection::new(metrics.clone());
                let io = DeadlineIo::new(stream, listener.limits.clone(), metrics.clone());
                let app = ConnectionApp { app: listener.app.clone(), name: listener.name.clone().into(), peer, options, metrics: metrics.clone(), state: io.state.clone() };
                connections.spawn(serve_connection(io, app, listener.limits.clone(), stop.clone(), permit, guard));
            },
        }
    }
    drop(listener);
    while let Some(result) = connections.join_next().await {
        result?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct ConnectionApp {
    app: Router,
    name: Arc<str>,
    peer: SocketAddr,
    options: RuntimeOptions,
    metrics: Metrics,
    state: Arc<std::sync::Mutex<crate::io::State>>,
}

impl ConnectionApp {
    async fn handle(
        self,
        request: hyper::Request<hyper::body::Incoming>,
    ) -> Result<axum::response::Response, io::Error> {
        lock(&self.state).begin_request();
        self.metrics.0.requests.fetch_add(1, Ordering::Relaxed);
        let started = std::time::Instant::now();
        let method = request.method().clone();
        let path = request.uri().path().to_string();
        let effective_host = request
            .uri()
            .authority()
            .map(|host| host.as_str().as_bytes())
            .or_else(|| {
                request
                    .headers()
                    .get(header::HOST)
                    .map(|host| host.as_bytes())
            });
        let invalid_request = request.headers().get_all(header::HOST).iter().count() > 1
            || (request.version() == axum::http::Version::HTTP_11
                && effective_host.is_none_or(|host| host.is_empty()))
            || effective_host.is_some_and(|host| host.iter().any(|byte| !valid_host_byte(*byte)))
            || !rusty_caddy_core::valid_path(request.uri());
        let (parts, mut body) = request.into_parts();
        // net/http drains up to 256 KiB of unread request data before reuse.
        // Never buffer the upload, and never reinterpret unread data as a request.
        // A handler that does not read the upload must send its final response
        // without soliciting an Expect: 100-continue body (net/http behavior).
        let expect_continue = parts
            .headers
            .get(header::EXPECT)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"100-continue"))
            && !body.is_end_stream();
        let mut close = invalid_request || expect_continue || body.size_hint().lower() > 256 * 1024;
        let mut drained = 0;
        while !close {
            let Some(frame) = body.frame().await else {
                break;
            };
            match frame {
                Ok(frame) => {
                    drained += frame.data_ref().map_or(0, |data| data.len());
                    close = drained > 256 * 1024;
                }
                Err(error) => {
                    // Like net/http's post-handler drain, preserve the static
                    // response while preventing reuse after an upload failure.
                    self.metrics
                        .0
                        .protocol_errors
                        .fetch_add(1, Ordering::Relaxed);
                    tracing::debug!(%error, "unread upload could not be drained");
                    close = true;
                }
            }
        }
        let mut response = if invalid_request {
            let mut response = axum::response::Response::new(Body::empty());
            *response.status_mut() = axum::http::StatusCode::BAD_REQUEST;
            response
        } else {
            self.app
                .oneshot(Request::from_parts(parts, Body::empty()))
                .await
                .expect("Router is infallible")
        };
        if close {
            response
                .headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
        }
        if response.status().is_client_error() {
            self.metrics.0.client_errors.fetch_add(1, Ordering::Relaxed);
        }
        if response.status().is_server_error() {
            self.metrics.0.server_errors.fetch_add(1, Ordering::Relaxed);
        }
        if self.options.access_log {
            tracing::info!(target: "rusty_caddy::access", server = %self.name, remote_addr = %self.peer, method = %method, path, status = response.status().as_u16(), handler_duration_us = started.elapsed().as_micros() as u64, "request completed");
        }
        lock(&self.state).response_ready();
        Ok(response)
    }
}

fn valid_host_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b'-'
                | b'.'
                | b':'
                | b';'
                | b'='
                | b'['
                | b']'
                | b'_'
                | b'~'
        )
}

async fn serve_connection(
    io: DeadlineIo,
    app: ConnectionApp,
    limits: Limits,
    mut stop: watch::Receiver<bool>,
    _permit: tokio::sync::OwnedSemaphorePermit,
    _guard: ActiveConnection,
) {
    let metrics = app.metrics.clone();
    let peer = app.peer;
    let service = service_fn(move |request| app.clone().handle(request));
    let header_limit = limits.max_header_bytes + 4096;
    let mut builder = http1::Builder::new();
    builder
        .header_read_timeout(None)
        .max_header_size(header_limit)
        .max_headers(header_limit / 4)
        .max_buf_size((header_limit + 8192).max(8192));
    let connection = builder.serve_connection(TokioIo::new(io), service);
    tokio::pin!(connection);
    let result = tokio::select! {
        result = &mut connection => result,
        () = stopping(&mut stop) => { connection.as_mut().graceful_shutdown(); connection.await }
    };
    if let Err(error) = result {
        metrics.0.protocol_errors.fetch_add(1, Ordering::Relaxed);
        tracing::debug!(%peer, %error, "HTTP connection closed");
    }
}
