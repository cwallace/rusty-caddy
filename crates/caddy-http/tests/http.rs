use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use rusty_caddy_core::Config;
use rusty_caddy_http::{BoundServer, router};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{Duration, timeout},
};
use tower::ServiceExt;

fn config(listen: Value, routes: Value) -> Config {
    Config::from_json(
        &json!({
            "admin": {"disabled": true},
            "apps": {"http": {"servers": {"test": {
                "listen": listen, "automatic_https": {"disable": true}, "routes": routes
            }}}}
        })
        .to_string(),
    )
    .unwrap()
}

#[tokio::test]
async fn preserves_route_order_status_body_and_repeated_headers() {
    let config = config(
        json!(["127.0.0.1:0"]),
        json!([
            {"match": [{"method": ["POST"]}], "handle": [{"handler": "static_response", "body": "post"}]},
            {"handle": [{"handler": "static_response", "status_code": 201, "body": "first", "headers": {"X-Tag": ["one", "two"]}}]},
            {"handle": [{"handler": "static_response", "body": "unreachable"}]}
        ]),
    );
    let app = router(&config.servers()[0]);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/any/path?q=1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.headers().get_all("x-tag").iter().count(), 2);
    assert_eq!(to_bytes(response.into_body(), 100).await.unwrap(), "first");
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(to_bytes(response.into_body(), 100).await.unwrap(), "post");
}

#[tokio::test]
async fn suppresses_head_and_bodyless_status_bodies() {
    for (method, status) in [("HEAD", 200), ("GET", 204), ("GET", 304)] {
        let config = config(
            json!(["127.0.0.1:0"]),
            json!([
                {"handle": [{"handler": "static_response", "status_code": status, "body": "hidden"}]}
            ]),
        );
        let response = router(&config.servers()[0])
            .oneshot(
                Request::builder()
                    .method(method)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        assert!(
            to_bytes(response.into_body(), 100)
                .await
                .unwrap()
                .is_empty()
        );
    }
}

#[tokio::test]
async fn unmatched_routes_return_caddys_empty_200() {
    let config = config(
        json!(["127.0.0.1:0"]),
        json!([
            {"match": [{"method": ["POST"]}], "handle": [{"handler": "static_response", "body": "post"}]}
        ]),
    );
    let response = router(&config.servers()[0])
        .oneshot(Request::new(Body::empty()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        to_bytes(response.into_body(), 100)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn serves_multiple_listeners_and_shuts_down() {
    let config = config(
        json!(["127.0.0.1:0", "127.0.0.1:0"]),
        json!([
            {"handle": [{"handler": "static_response", "body": "network test"}]}
        ]),
    );
    let server = BoundServer::bind(config).await.unwrap();
    let addresses = server.addresses().to_vec();
    let (shutdown, receiver) = oneshot::channel();
    let task = tokio::spawn(server.serve(async {
        let _ = receiver.await;
    }));
    for address in &addresses {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut response = String::new();
        timeout(Duration::from_secs(3), stream.read_to_string(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.ends_with("network test"));
    }
    shutdown.send(()).unwrap();
    timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    for address in addresses {
        assert!(TcpStream::connect(address).await.is_err());
    }
}

#[tokio::test]
async fn bind_failure_releases_earlier_listeners() {
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let free = reservation.local_addr().unwrap();
    drop(reservation);
    let config = config(
        json!([free.to_string(), occupied.local_addr().unwrap().to_string()]),
        json!([]),
    );
    assert!(BoundServer::bind(config).await.is_err());
    let _rebound = TcpListener::bind(free).await.unwrap();
}
