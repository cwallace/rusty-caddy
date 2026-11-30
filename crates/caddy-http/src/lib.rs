// SPDX-License-Identifier: Apache-2.0
//! HTTP/1 serving for the supported Caddy configuration subset.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::HeaderMap,
    response::Response,
};
use rusty_caddy_core::{Route, Server, valid_path};
use thiserror::Error;
mod io;
mod metrics;
mod runtime;
pub use metrics::{Metrics, MetricsSnapshot};
pub use runtime::{BoundServer, RuntimeOptions, SHUTDOWN_TIMEOUT};

#[derive(Clone, Debug)]
struct CompiledRoute {
    route: Route,
    body: Bytes,
}

/// Build a router from a provisioned server, without listening on a socket.
pub fn router(server: &Server) -> Router {
    Router::new().fallback(respond).with_state(Arc::new(
        server
            .routes()
            .iter()
            .map(|route| CompiledRoute {
                body: Bytes::copy_from_slice(route.response().body().as_bytes()),
                route: route.clone(),
            })
            .collect::<Vec<_>>(),
    ))
}

async fn respond(State(routes): State<Arc<Vec<CompiledRoute>>>, request: Request) -> Response {
    let mut response = Response::new(Body::empty());
    response.headers_mut().insert(
        "server",
        axum::http::HeaderValue::from_static("Rusty-Caddy"),
    );
    if !valid_path(request.uri()) {
        *response.status_mut() = axum::http::StatusCode::BAD_REQUEST;
        return response;
    }
    let host = request
        .uri()
        .authority()
        .map(|host| host.as_str())
        .or_else(|| {
            request
                .headers()
                .get("host")
                .and_then(|host| host.to_str().ok())
        })
        .unwrap_or("");
    if let Some(route) = routes.iter().find(|route| {
        route
            .route
            .matches_request(request.method(), request.uri(), host)
    }) {
        let prepared = route.route.response();
        *response.status_mut() = prepared.status();
        copy_headers(response.headers_mut(), prepared.headers());
        *response.body_mut() = Body::from(route.body.clone());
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

/// Runtime failures with enough context to diagnose listener startup.
#[derive(Debug, Error)]
pub enum ServerError {
    /// A Rust-specific runtime option is out of range.
    #[error("{0}")]
    Options(&'static str),
    /// A configured listener could not be bound.
    #[error("cannot bind {address}: {source}")]
    Bind {
        address: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    /// Other socket errors.
    #[error(transparent)]
    Io(#[from] std::io::Error),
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
