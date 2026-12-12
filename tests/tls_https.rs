//! HTTPS integration test: SNI selects a generated certificate, the client
//! trusts the local CA, and the request is routed to the upstream.

use bytes::Bytes;
use http::{Request, Response};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use portless::platform::Paths;
use portless::proxy::server::{ProxyConfig, ProxyServer};
use portless::routing::match_::Route;
use portless::routing::tld::Tld;
use portless::state::Registry;
use portless::tls::Ca;
use rustls_pki_types::{CertificateDer, ServerName};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsConnector;

#[tokio::test]
async fn https_handshake_routes_with_trusted_local_ca() {
    let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = upstream.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(|_req: Request<Incoming>| async move {
                    Ok::<_, Infallible>(
                        Response::builder()
                            .header("content-type", "text/plain")
                            .body(Full::new(Bytes::from("secure upstream")))
                            .unwrap(),
                    )
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(io, svc)
                    .await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::open(dir.path()).unwrap();
    let ca = Ca::open(&paths).await.unwrap();
    let registry = Registry::open(paths.clone()).await.unwrap();
    registry
        .insert(
            Route::new("myapp.localhost", upstream_port, 0, None, vec![]),
            true,
        )
        .await
        .unwrap();

    let proxy_port = portless::common::net::find_free_port(47_000, 48_000).unwrap();
    let bind: SocketAddr = format!("127.0.0.1:{proxy_port}").parse().unwrap();
    let cfg = ProxyConfig {
        bind,
        https: true,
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
    for _ in 0..100 {
        if TcpStream::connect(bind).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(ca.cert_der().unwrap()))
        .unwrap();
    let client = rustls::ClientConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(client));
    let tcp = TcpStream::connect(bind).await.unwrap();
    let name = ServerName::try_from("myapp.localhost").unwrap();
    let mut tls = connector.connect(name, tcp).await.unwrap();

    let request = "GET /secure HTTP/1.1\r\nHost: myapp.localhost\r\nConnection: close\r\n\r\n";
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tls.read_to_end(&mut response).await.unwrap();
    let text = String::from_utf8_lossy(&response);
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains("secure upstream"), "{text}");

    task.abort();
}
