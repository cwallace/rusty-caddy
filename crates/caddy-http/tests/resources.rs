use rusty_caddy_core::Config;
use rusty_caddy_http::{BoundServer, Metrics, RuntimeOptions, ServerError};
use serde_json::{Value, json};
use std::num::NonZeroUsize;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::oneshot,
    task::JoinHandle,
    time::{Duration, timeout},
};

async fn start(
    settings: Value,
    cap: usize,
) -> (
    Vec<std::net::SocketAddr>,
    Metrics,
    oneshot::Sender<()>,
    JoinHandle<Result<(), ServerError>>,
) {
    let mut server = json!({"listen":["127.0.0.1:0","127.0.0.1:0"],"automatic_https":{"disable":true},"routes":[{"handle":[{"handler":"static_response","body":"ok"}]}]});
    server
        .as_object_mut()
        .unwrap()
        .extend(settings.as_object().unwrap().clone());
    let config = Config::from_json(
        &json!({"admin":{"disabled":true},"apps":{"http":{"servers":{"test":server}}}}).to_string(),
    )
    .unwrap();
    let server = BoundServer::bind_with_options(
        config,
        RuntimeOptions {
            max_connections: NonZeroUsize::new(cap).unwrap(),
            access_log: false,
        },
    )
    .await
    .unwrap();
    let addresses = server.addresses().to_vec();
    let metrics = server.metrics();
    let (stop, receiver) = oneshot::channel();
    let task = tokio::spawn(server.serve(async move {
        let _ = receiver.await;
    }));
    (addresses, metrics, stop, task)
}

async fn get(stream: &mut TcpStream) {
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: test\r\n\r\n")
        .await
        .unwrap();
    let mut response = Vec::new();
    timeout(Duration::from_secs(3), async {
        while !response.ends_with(b"\r\n\r\nok") {
            let mut buffer = [0; 1024];
            let count = stream.read(&mut buffer).await.unwrap();
            assert_ne!(count, 0);
            response.extend_from_slice(&buffer[..count]);
        }
    })
    .await
    .unwrap();
    assert!(response.starts_with(b"HTTP/1.1 200"));
}

async fn wait_for(
    metrics: &Metrics,
    condition: impl Fn(rusty_caddy_http::MetricsSnapshot) -> bool,
) {
    timeout(Duration::from_secs(3), async {
        while !condition(metrics.snapshot()) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

async fn assert_closed(stream: &mut TcpStream) {
    let mut buffer = [0; 1024];
    let result = timeout(Duration::from_secs(3), stream.read(&mut buffer))
        .await
        .unwrap();
    assert!(matches!(result, Ok(0)) || result.is_err());
}

#[tokio::test]
async fn cap_is_shared_across_listeners_and_permits_return_after_disconnect() {
    let (addresses, metrics, stop, task) = start(json!({}), 1).await;
    let mut first = TcpStream::connect(addresses[0]).await.unwrap();
    get(&mut first).await;
    let mut rejected = TcpStream::connect(addresses[1]).await.unwrap();
    assert_closed(&mut rejected).await;
    assert_eq!(metrics.snapshot().active_connections, 1);
    assert_eq!(metrics.snapshot().rejected_connections, 1);
    drop(first);
    wait_for(&metrics, |snapshot| snapshot.active_connections == 0).await;
    let mut next = TcpStream::connect(addresses[1]).await.unwrap();
    get(&mut next).await;
    stop.send(()).unwrap();
    timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(metrics.snapshot().active_connections, 0);
    assert_eq!(metrics.snapshot().requests, 2);
}

#[tokio::test]
async fn aborting_serve_aborts_owned_connections_and_releases_listeners() {
    let (addresses, metrics, _stop, task) = start(json!({"read_header_timeout":"-1s"}), 2).await;
    let mut stream = TcpStream::connect(addresses[0]).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nX-Incomplete:")
        .await
        .unwrap();
    wait_for(&metrics, |snapshot| snapshot.active_connections == 1).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_closed(&mut stream).await;
    wait_for(&metrics, |snapshot| snapshot.active_connections == 0).await;
    assert!(TcpStream::connect(addresses[0]).await.is_err());
}

#[tokio::test]
async fn timed_out_headers_release_capacity_and_increment_metrics() {
    let (addresses, metrics, stop, task) = start(json!({"read_header_timeout":"100ms"}), 1).await;
    let mut stream = TcpStream::connect(addresses[0]).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: test\r\nX-Incomplete:")
        .await
        .unwrap();
    assert_closed(&mut stream).await;
    wait_for(&metrics, |snapshot| snapshot.active_connections == 0).await;
    assert_eq!(metrics.snapshot().timed_out_connections, 1);
    let mut next = TcpStream::connect(addresses[0]).await.unwrap();
    get(&mut next).await;
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn shutdown_deadline_aborts_a_stalled_upload_even_with_read_timeouts_disabled() {
    let (addresses, metrics, stop, task) =
        start(json!({"read_timeout":"-1s", "read_idle_timeout":"-1s"}), 1).await;
    let mut stream = TcpStream::connect(addresses[0]).await.unwrap();
    stream
        .write_all(b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 10\r\n\r\nx")
        .await
        .unwrap();
    wait_for(&metrics, |snapshot| snapshot.requests == 1).await;
    stop.send(()).unwrap();
    let result = timeout(Duration::from_secs(12), task)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Err(ServerError::ShutdownTimeout)));
    assert_closed(&mut stream).await;
    wait_for(&metrics, |snapshot| snapshot.active_connections == 0).await;
}
