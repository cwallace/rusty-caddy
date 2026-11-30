// SPDX-License-Identifier: Apache-2.0
//! Deadline enforcement around a socket. Hyper remains the only HTTP parser.

use crate::Metrics;
use rusty_caddy_core::Limits;
use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, atomic::Ordering},
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    time::{Instant, Sleep},
};

#[derive(Debug)]
enum Phase {
    Header(Instant),
    Body(Instant),
    Idle { since: Instant, peeked: usize },
}

#[derive(Debug)]
pub(crate) struct State {
    phase: Phase,
    limits: Limits,
    last_body_read: Instant,
    write_started: Option<Instant>,
    last_write: Option<Instant>,
    response_ready: bool,
}

impl State {
    pub fn new(limits: Limits) -> Self {
        let now = Instant::now();
        Self {
            phase: Phase::Header(now),
            limits,
            last_body_read: now,
            write_started: None,
            last_write: None,
            response_ready: false,
        }
    }
    pub fn begin_request(&mut self) {
        let now = Instant::now();
        let start = match self.phase {
            Phase::Header(start) => start,
            _ => now,
        };
        self.phase = Phase::Body(start);
        self.last_body_read = now;
        self.write_started = Some(now);
        self.last_write = None;
    }
    pub fn response_ready(&mut self) {
        self.response_ready = true;
    }
    fn after_flush(&mut self) {
        if self.response_ready {
            self.phase = Phase::Idle {
                since: Instant::now(),
                peeked: 0,
            };
            self.response_ready = false;
            self.write_started = None;
            self.last_write = None;
        }
    }
    fn read_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Header(start) => minimum(
                deadline(start, self.limits.read_header_timeout),
                deadline(start, self.limits.read_timeout),
            ),
            Phase::Body(start) => minimum(
                deadline(start, self.limits.read_timeout),
                deadline(self.last_body_read, self.limits.read_idle_timeout),
            ),
            Phase::Idle { since, .. } => deadline(since, self.limits.idle_timeout),
        }
    }
    fn on_read(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        let now = Instant::now();
        match &mut self.phase {
            Phase::Idle { peeked, .. } => {
                *peeked += count;
                // net/http waits for four bytes before resetting IdleTimeout
                // and beginning the next request's header/read deadline.
                if *peeked >= 4 {
                    self.phase = Phase::Header(now);
                }
            }
            Phase::Body(_) => self.last_body_read = now,
            Phase::Header(_) => {}
        }
    }
    fn write_deadline(&mut self) -> Option<Instant> {
        let last = *self.last_write.get_or_insert_with(Instant::now);
        minimum(
            self.write_started
                .and_then(|start| deadline(start, self.limits.write_timeout)),
            deadline(last, self.limits.write_idle_timeout),
        )
    }

    fn flush_deadline(&mut self) -> Option<Instant> {
        if self.last_write.is_some() {
            self.write_deadline()
        } else {
            None
        }
    }
}

fn deadline(start: Instant, duration: Option<std::time::Duration>) -> Option<Instant> {
    duration.and_then(|duration| start.checked_add(duration))
}
fn minimum(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

pub(crate) fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug)]
pub(crate) struct DeadlineIo {
    stream: TcpStream,
    pub state: Arc<Mutex<State>>,
    read_timer: Option<Pin<Box<Sleep>>>,
    write_timer: Option<Pin<Box<Sleep>>>,
    metrics: Metrics,
    timed_out: bool,
}

impl DeadlineIo {
    pub fn new(stream: TcpStream, limits: Limits, metrics: Metrics) -> Self {
        Self {
            stream,
            state: Arc::new(Mutex::new(State::new(limits))),
            read_timer: None,
            write_timer: None,
            metrics,
            timed_out: false,
        }
    }
    fn check(
        &mut self,
        cx: &mut Context<'_>,
        deadline: Option<Instant>,
        write: bool,
    ) -> io::Result<()> {
        let timer = if write {
            &mut self.write_timer
        } else {
            &mut self.read_timer
        };
        let Some(deadline) = deadline else {
            *timer = None;
            return Ok(());
        };
        let timer = timer.get_or_insert_with(|| Box::pin(tokio::time::sleep_until(deadline)));
        if timer.deadline() != deadline {
            timer.as_mut().reset(deadline);
        }
        if std::future::Future::poll(timer.as_mut(), cx).is_ready() {
            if !self.timed_out {
                self.metrics.0.timeouts.fetch_add(1, Ordering::Relaxed);
                self.timed_out = true;
            }
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "HTTP I/O deadline exceeded",
            ));
        }
        Ok(())
    }
}

impl AsyncRead for DeadlineIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let deadline = lock(&self.state).read_deadline();
        self.check(cx, deadline, false)?;
        let before = buffer.filled().len();
        let result = Pin::new(&mut self.stream).poll_read(cx, buffer);
        if let Poll::Ready(Ok(())) = &result {
            lock(&self.state).on_read(buffer.filled().len() - before);
        }
        result
    }
}

impl AsyncWrite for DeadlineIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let deadline = lock(&self.state).write_deadline();
        self.check(cx, deadline, true)?;
        // Keep individual writes bounded so stall timers get polled between chunks.
        let result =
            Pin::new(&mut self.stream).poll_write(cx, &buffer[..buffer.len().min(64 * 1024)]);
        if let Poll::Ready(Ok(count)) = result
            && count > 0
        {
            lock(&self.state).last_write = Some(Instant::now());
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let deadline = lock(&self.state).flush_deadline();
        self.check(cx, deadline, true)?;
        let result = Pin::new(&mut self.stream).poll_flush(cx);
        if let Poll::Ready(Ok(())) = result {
            lock(&self.state).after_flush();
        }
        result
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
