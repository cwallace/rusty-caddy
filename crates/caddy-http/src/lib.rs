// SPDX-License-Identifier: Apache-2.0
//! HTTP/1 serving for the supported Caddy configuration subset.

use std::{future::Future, io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::HeaderMap,
    response::Response,
};
use rusty_caddy_core::{Config, Route, Server};
use thiserror::Error;
use tokio::{net::TcpListener, sync::watch, task::JoinSet};

/// Maximum time to drain connections after shutdown has been requested.
pub const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

/// Build a router from a provisioned server, without listening on a socket.
pub fn router(server: &Server) -> Router {
    Router::new()
        .fallback(respond)
        .with_state(Arc::new(server.routes().to_vec()))
}

async fn respond(State(routes): State<Arc<Vec<Route>>>, request: Request) -> Response {
    let mut response = Response::new(Body::empty());
    response.headers_mut().insert(
        "server",
        axum::http::HeaderValue::from_static("Rusty-Caddy"),
    );
    if let Some(route) = routes.iter().find(|route| route.matches(request.method())) {
        let prepared = route.response();
        *response.status_mut() = prepared.status();
        copy_headers(response.headers_mut(), prepared.headers());
        *response.body_mut() = Body::from(Bytes::copy_from_slice(prepared.body().as_bytes()));
    }
    response
}

fn copy_headers(target: &mut HeaderMap, source: &HeaderMap) {
    for name in source.keys() {
        target.remove(name);
        for value in source.get_all(name) {
            target.append(name.clone(), value.clone());
        }
    }
}

/// Listeners bound as a unit, before any server begins accepting requests.
#[derive(Debug)]
pub struct BoundServer {
    listeners: Vec<(TcpListener, Router)>,
    addresses: Vec<SocketAddr>,
}

impl BoundServer {
    /// Bind every listener; on any failure all previously bound listeners drop.
    ///
    /// # Errors
    /// Returns the failing address and operating system error.
    pub async fn bind(config: Config) -> Result<Self, ServerError> {
        let mut listeners = Vec::new();
        let mut addresses = Vec::new();
        for server in config.into_servers() {
            let app = router(&server);
            for &address in server.listen() {
                let listener = TcpListener::bind(address)
                    .await
                    .map_err(|source| ServerError::Bind { address, source })?;
                let actual = listener.local_addr()?;
                tracing::info!(server = server.name(), %actual, "bound HTTP listener");
                addresses.push(actual);
                listeners.push((listener, app.clone()));
            }
        }
        Ok(Self {
            listeners,
            addresses,
        })
    }

    /// Actual bound addresses, including OS-assigned ephemeral ports.
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    /// Serve until the supplied shutdown future completes, then drain connections.
    ///
    /// Dropping this future aborts its server tasks. Shutdown has a ten-second
    /// deadline so slow clients cannot keep the process alive indefinitely.
    ///
    /// # Errors
    /// Returns task, I/O, or shutdown timeout failures.
    pub async fn serve(self, shutdown: impl Future<Output = ()>) -> Result<(), ServerError> {
        let (stop, receiver) = watch::channel(false);
        let mut tasks = JoinSet::new();
        for (listener, app) in self.listeners {
            let mut receiver = receiver.clone();
            tasks.spawn(async move {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        let _ = receiver.wait_for(|stopped| *stopped).await;
                    })
                    .await
            });
        }
        tokio::pin!(shutdown);
        tokio::select! {
            () = &mut shutdown => {},
            result = tasks.join_next() => {
                if let Some(result) = result {
                    result??;
                }
                return Err(ServerError::Stopped);
            }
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
        Ok(())
    }
}

/// Runtime failures with enough context to diagnose listener startup.
#[derive(Debug, Error)]
pub enum ServerError {
    /// A configured listener could not be bound.
    #[error("cannot bind {address}: {source}")]
    Bind {
        address: SocketAddr,
        #[source]
        source: io::Error,
    },
    /// Other socket errors.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A serving task panicked or was cancelled unexpectedly.
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
    /// A serving task completed before shutdown.
    #[error("an HTTP listener stopped unexpectedly")]
    Stopped,
    /// Existing connections exceeded the drain deadline.
    #[error("connections did not drain within ten seconds")]
    ShutdownTimeout,
}
