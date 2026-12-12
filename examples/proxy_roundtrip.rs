//! End-to-end demo: start an upstream, register a route, start the proxy on a
//! free port, make one request with a custom `Host` header, and print the
//! result.
//!
//! ```text
//! cargo run --example proxy_roundtrip
//! ```

use bytes::Bytes;
use http::{Request, Response};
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
use std::sync::Arc;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let upstream = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let upstream_port = upstream.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = upstream.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(|req: Request<Incoming>| async move {
                    let body = format!("upstream saw {}\n", req.uri().path());
                    Ok::<_, Infallible>(
                        Response::builder()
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

    let state_dir = tempfile::tempdir()?;
    let paths = Paths::open(state_dir.path())?;
    let registry = Registry::open(paths.clone()).await?;
    registry
        .insert(
            Route::new("demo.localhost", upstream_port, 0, None, vec![]),
            true,
        )
        .await?;

    let port = portless::common::net::find_free_port(48_000, 49_000)?;
    let bind = format!("127.0.0.1:{port}").parse()?;
    let server = ProxyServer::new(
        ProxyConfig {
            bind,
            https: false,
            tld: Tld::new("localhost")?,
            wildcard: false,
            lan: false,
            lan_ip: None,
            cert: None,
            key: None,
            dashboard: None,
        },
        paths,
        Arc::new(Default::default()),
    )
    .await?;
    tokio::spawn(server.run());

    for _ in 0..100 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let client: Client<_, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let req = Request::builder()
        .uri(format!("http://127.0.0.1:{port}/hello"))
        .header("host", "demo.localhost")
        .body(Full::new(Bytes::new()))?;
    let resp = client.request(req).await?;
    let status = resp.status();
    let body = resp.into_body().collect().await?.to_bytes();
    println!("status: {status}");
    println!("{}", String::from_utf8_lossy(&body));
    Ok(())
}
