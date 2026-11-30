// SPDX-License-Identifier: Apache-2.0
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// Process-local counters. Snapshots are approximate during concurrent updates.
#[derive(Clone, Debug, Default)]
pub struct Metrics(pub(crate) Arc<Counters>);

#[derive(Debug, Default)]
pub(crate) struct Counters {
    pub accepted: AtomicU64,
    pub active: AtomicU64,
    pub rejected: AtomicU64,
    pub requests: AtomicU64,
    pub client_errors: AtomicU64,
    pub server_errors: AtomicU64,
    pub timeouts: AtomicU64,
    pub protocol_errors: AtomicU64,
}

/// A point-in-time view of HTTP activity.
#[derive(Debug, Clone, Copy)]
pub struct MetricsSnapshot {
    /// TCP accepts, including connections rejected by the cap.
    pub accepted_connections: u64,
    /// Currently admitted connections.
    pub active_connections: u64,
    /// Connections closed at admission because the cap was reached.
    pub rejected_connections: u64,
    /// Parsed requests, including requests whose body later fails to drain.
    pub requests: u64,
    /// Application responses with 4xx status.
    pub client_errors: u64,
    /// Application responses with 5xx status.
    pub server_errors: u64,
    /// Connections that hit a configured I/O deadline.
    pub timed_out_connections: u64,
    /// Connections closed with transport/protocol errors.
    pub protocol_errors: u64,
}

impl Metrics {
    /// Read counters without opening a management or metrics endpoint.
    pub fn snapshot(&self) -> MetricsSnapshot {
        let counters = &self.0;
        MetricsSnapshot {
            accepted_connections: counters.accepted.load(Ordering::Relaxed),
            active_connections: counters.active.load(Ordering::Relaxed),
            rejected_connections: counters.rejected.load(Ordering::Relaxed),
            requests: counters.requests.load(Ordering::Relaxed),
            client_errors: counters.client_errors.load(Ordering::Relaxed),
            server_errors: counters.server_errors.load(Ordering::Relaxed),
            timed_out_connections: counters.timeouts.load(Ordering::Relaxed),
            protocol_errors: counters.protocol_errors.load(Ordering::Relaxed),
        }
    }
}

pub(crate) struct ActiveConnection(pub Metrics);
impl ActiveConnection {
    pub fn new(metrics: Metrics) -> Self {
        metrics.0.active.fetch_add(1, Ordering::Relaxed);
        Self(metrics)
    }
}
impl Drop for ActiveConnection {
    fn drop(&mut self) {
        self.0.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}
