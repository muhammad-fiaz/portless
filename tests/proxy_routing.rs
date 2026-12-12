//! End-to-end proxy routing tests against a real loopback upstream.

use bytes::Bytes;
use http::{Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::client::legacy::Client;
use hyper_util::rt::{TokioExecutor, TokioIo};
use portless::platform::Paths;
use portless::proxy::server::{ProxyConfig, ProxyServer};
use portless::routing::match_::Route;
use portless::routing::tld::Tld;
use portless::state::Registry;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

async fn start_upstream() -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(|req: Request<Incoming>| async move {
                    let host = req
                        .headers()
                        .get("host")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let proto = req
                        .headers()
                        .get("x-forwarded-proto")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let body = format!("host={host};path={};proto={proto}", req.uri().path());
                    Ok::<_, Infallible>(
                        Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "text/plain")
                            .body(Full::new(Bytes::from(body)))
                            .unwrap(),
                    )
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });
    (port, handle)
}

async fn wait_ready(addr: SocketAddr) {
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(addr).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("proxy did not start on {addr}");
}

#[tokio::test]
async fn routes_by_host_and_forwards_headers() {
    let (upstream_port, upstream) = start_upstream().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::open(dir.path()).unwrap();
    let registry = Registry::open(paths.clone()).await.unwrap();
    registry
        .insert(
            Route::new("myapp.localhost", upstream_port, 0, None, vec![]),
            true,
        )
        .await
        .unwrap();

    let proxy_port = portless::common::net::find_free_port(45_000, 46_000).unwrap();
    let bind: SocketAddr = format!("127.0.0.1:{proxy_port}").parse().unwrap();
    let cfg = ProxyConfig {
        bind,
        https: false,
        tld: Tld::new("localhost").unwrap(),
        wildcard: false,
        lan: false,
        lan_ip: None,
        cert: None,
        key: None,
        dashboard: None,
    };
    let server = ProxyServer::new(cfg, paths, Arc::new(Default::default()))
        .await
        .unwrap();
    let task = tokio::spawn(server.run());
    wait_ready(bind).await;

    let client: Client<_, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let req = Request::builder()
        .uri(format!("http://127.0.0.1:{proxy_port}/hello?x=1"))
        .header("host", "myapp.localhost")
        .body(Full::new(Bytes::new()))
        .unwrap();
    let resp = client.request(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("host=myapp.localhost"), "{text}");
    assert!(text.contains("path=/hello"), "{text}");
    assert!(text.contains("proto=http"), "{text}");

    task.abort();
    upstream.abort();
}

#[tokio::test]
async fn unknown_host_returns_404() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::open(dir.path()).unwrap();
    let _registry = Registry::open(paths.clone()).await.unwrap();

    let proxy_port = portless::common::net::find_free_port(46_000, 47_000).unwrap();
    let bind: SocketAddr = format!("127.0.0.1:{proxy_port}").parse().unwrap();
    let cfg = ProxyConfig {
        bind,
        https: false,
        tld: Tld::new("localhost").unwrap(),
        wildcard: false,
        lan: false,
        lan_ip: None,
        cert: None,
        key: None,
        dashboard: None,
    };
    let server = ProxyServer::new(cfg, paths, Arc::new(Default::default()))
        .await
        .unwrap();
    let task = tokio::spawn(server.run());
    wait_ready(bind).await;

    let client: Client<_, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let req = Request::builder()
        .uri(format!("http://127.0.0.1:{proxy_port}/"))
        .header("host", "missing.localhost")
        .body(Full::new(Bytes::new()))
        .unwrap();
    let resp = client.request(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    task.abort();
}
