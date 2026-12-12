//! Proxy server: ties together TLS, HTTP/1.1, HTTP/2, and graceful shutdown.

use crate::common::{Error, Result};
use crate::config::Env;
use crate::metrics::Metrics;
use crate::platform::Paths;
use crate::proxy::acceptor::Acceptor;
use crate::proxy::handler::{Handler, HandlerBody, empty_body};
use crate::routing::match_::Router;
use crate::routing::tld::Tld;
use crate::state::Registry;
use crate::state::proxy_state::ProxyState;
use crate::tls::Ca;
use crate::tls::CertLoader;
use http_body_util::BodyExt;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::signal;

/// Configuration for the proxy server.
#[derive(Debug, Clone)]
pub struct ProxyConfig {
    /// Bind address.
    pub bind: SocketAddr,
    /// Whether to enable HTTPS.
    pub https: bool,
    /// TLD in use.
    pub tld: Tld,
    /// Wildcard routing.
    pub wildcard: bool,
    /// LAN mode (binds on all interfaces and records the LAN IP).
    pub lan: bool,
    /// Optional pinned LAN IP.
    pub lan_ip: Option<String>,
    /// Custom cert path (overrides CA).
    pub cert: Option<std::path::PathBuf>,
    /// Custom key path (overrides CA).
    pub key: Option<std::path::PathBuf>,
    /// Optional dashboard port (enables the admin dashboard on loopback).
    pub dashboard: Option<u16>,
}

impl ProxyConfig {
    /// Construct from environment variables.
    pub fn from_env() -> Result<Self> {
        let env = Env::load();
        let port = env
            .port()
            .unwrap_or(if env.https_disabled() { 80 } else { 443 });
        let https = !env.https_disabled();
        let tld = Tld::new(env.tld().unwrap_or("localhost"))?;
        let host = if env.lan() { "0.0.0.0" } else { "127.0.0.1" };
        let bind: SocketAddr = format!("{host}:{port}")
            .parse()
            .map_err(|e: std::net::AddrParseError| Error::proxy(e.to_string()))?;
        Ok(Self {
            bind,
            https,
            tld,
            wildcard: env.wildcard(),
            lan: env.lan(),
            lan_ip: env.lan_ip().map(|ip| ip.to_string()),
            cert: env.cert(),
            key: env.key(),
            dashboard: None,
        })
    }
}

/// The proxy server.
pub struct ProxyServer {
    config: ProxyConfig,
    #[allow(dead_code)]
    paths: Paths,
    router: Arc<Router>,
    handler: Handler,
    acceptor: Option<Acceptor>,
    metrics: Arc<Metrics>,
}

impl std::fmt::Debug for ProxyServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyServer")
            .field("config", &self.config)
            .finish()
    }
}

impl ProxyServer {
    /// Construct a new proxy server.
    pub async fn new(config: ProxyConfig, paths: Paths, router: Arc<Router>) -> Result<Self> {
        let metrics = Metrics::new();
        let handler = Handler::new(router.clone(), metrics.clone());
        let mut acceptor = None;
        if config.https {
            let ca = Arc::new(Ca::open(&paths).await?);
            let loader = Arc::new(CertLoader::new(ca, paths.clone()));
            acceptor = Some(Acceptor::with_http2(loader)?);
        }
        router.set_tld(config.tld.clone());
        router.set_wildcard(config.wildcard);

        // Load the current routes and keep the in-memory router in sync with
        // changes made by other `portless` processes.
        let registry = Registry::open(paths.clone()).await?;
        let routes = registry.list();
        metrics.routes.set(routes.len() as f64);
        router.replace_all(routes);
        crate::state::registry::spawn_watcher(paths.clone(), router.clone());

        Ok(Self {
            config,
            paths,
            router,
            handler,
            acceptor,
            metrics,
        })
    }

    /// The router used by this server.
    pub fn router(&self) -> &Arc<Router> {
        &self.router
    }

    /// Run the server until a shutdown signal is received.
    pub async fn run(self) -> Result<()> {
        let listener = TcpListener::bind(self.config.bind).await?;
        tracing::info!("portless proxy listening on {}", self.config.bind);
        if self.config.lan {
            let ip = self
                .config
                .lan_ip
                .as_deref()
                .and_then(|s| s.parse::<Ipv4Addr>().ok())
                .or_else(crate::common::net::detect_local_ipv4)
                .unwrap_or(Ipv4Addr::LOCALHOST);
            if let Err(e) = crate::proxy::mdns::start(self.router.clone(), ip) {
                tracing::warn!("LAN mode: mDNS responder unavailable: {e}");
            }
        }
        if let Some(port) = self.config.dashboard {
            let bind: SocketAddr = format!("127.0.0.1:{port}")
                .parse()
                .map_err(|e: std::net::AddrParseError| Error::proxy(e.to_string()))?;
            let dashboard = crate::dashboard::DashboardServer::new(
                crate::dashboard::server::DashboardConfig { bind },
                self.router.clone(),
                self.metrics.clone(),
                Some(self.state()),
            );
            tokio::spawn(async move {
                if let Err(e) = dashboard.run().await {
                    tracing::warn!("dashboard stopped: {e}");
                }
            });
        }
        let shutdown = shutdown_signal();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = &mut shutdown => {
                    tracing::info!("shutdown signal received; stopping proxy");
                    return Ok(());
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, peer)) => {
                            let handler = self.handler.clone();
                            let acceptor = self.acceptor.clone();
                            let metrics = self.metrics.clone();
                            tokio::spawn(async move {
                                if let Err(e) = handle_conn(stream, peer, handler, acceptor, metrics).await {
                                    tracing::debug!("conn from {peer} ended: {e}");
                                }
                            });
                        }
                        Err(e) => {
                            tracing::warn!("accept error: {e}");
                        }
                    }
                }
            }
        }
    }

    /// Persist a snapshot of the proxy state.
    pub fn state(&self) -> ProxyState {
        ProxyState {
            https: self.config.https,
            port: self.config.bind.port(),
            tld: self.config.tld.clone(),
            lan: self.config.lan,
            wildcard: self.config.wildcard,
            lan_ip: self.config.lan_ip.clone(),
            cert: self.config.cert.clone(),
            key: self.config.key.clone(),
        }
    }
}

async fn handle_conn(
    stream: tokio::net::TcpStream,
    peer: SocketAddr,
    handler: Handler,
    acceptor: Option<Acceptor>,
    metrics: Arc<Metrics>,
) -> Result<()> {
    let mut peek = [0u8; 1];
    let n = stream.peek(&mut peek).await.unwrap_or(0);
    let is_tls = n >= 1 && peek[0] == 0x16;
    if is_tls {
        let Some(acc) = acceptor else {
            return Err(Error::proxy(
                "TLS connection received but HTTPS is disabled",
            ));
        };
        let conn = tokio_rustls::TlsAcceptor::from(acc.config)
            .accept(stream)
            .await?;
        metrics.tls_handshakes.inc1();
        let alpn = conn
            .get_ref()
            .1
            .alpn_protocol()
            .map(|p| p.to_vec())
            .unwrap_or_default();
        let io = hyper_util::rt::TokioIo::new(conn);
        if alpn == b"h2" {
            serve_h2(io, peer, handler, "https").await;
        } else {
            serve_h1(io, peer, handler, "https").await;
        }
    } else {
        let io = hyper_util::rt::TokioIo::new(stream);
        serve_h1(io, peer, handler, "http").await;
    }
    Ok(())
}

async fn serve_h1<I>(io: I, peer: SocketAddr, handler: Handler, scheme: &'static str)
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let svc = hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
        let h = handler.clone();
        async move {
            let resp = match h.handle(req, peer, scheme).await {
                Ok(resp) => resp,
                Err(e) => error_page(&e),
            };
            Ok::<_, std::convert::Infallible>(resp)
        }
    });
    if let Err(e) = hyper::server::conn::http1::Builder::new()
        .serve_connection(io, svc)
        .with_upgrades()
        .await
    {
        tracing::debug!("http1 conn ended: {e}");
    }
}

async fn serve_h2<I>(io: I, peer: SocketAddr, handler: Handler, scheme: &'static str)
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let svc = hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
        let h = handler.clone();
        async move {
            let resp = match h.handle(req, peer, scheme).await {
                Ok(resp) => resp,
                Err(e) => error_page(&e),
            };
            Ok::<_, std::convert::Infallible>(resp)
        }
    });
    if let Err(e) = hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
        .serve_connection(io, svc)
        .await
    {
        tracing::debug!("http2 conn ended: {e}");
    }
}

fn error_page(e: &Error) -> http::Response<HandlerBody> {
    let status = e.http_status();
    let reason = status.canonical_reason().unwrap_or("Error");
    let safe_msg = sanitize_error_message(e);
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>{reason}</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
  body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
          padding: 4rem 1.5rem; max-width: 640px; margin: 0 auto; color: #1f2937;
          line-height: 1.5; }}
  h1 {{ font-size: 1.5rem; margin: 0 0 1rem; font-weight: 600; }}
  p {{ margin: 0 0 1rem; }}
  code {{ background: #f3f4f6; padding: 0.1rem 0.35rem; border-radius: 0.25rem;
          font-size: 0.9em; }}
  .hint {{ background: #f9fafb; border-left: 3px solid #d1d5db; padding: 0.75rem 1rem;
           border-radius: 0.25rem; font-size: 0.9em; color: #4b5563; }}
</style></head>
<body>
<h1>{reason}</h1>
<p>{safe_msg}</p>
<div class="hint">
  If you are the developer: the dev server backing this route may be down, the
  route may not be registered, or this proxy may be misconfigured.
  Run <code>portless list</code> to inspect registered routes.
</div>
</body></html>"#
    );
    let body: HandlerBody = http_body_util::Full::new(bytes::Bytes::from(html))
        .map_err(|never| match never {})
        .boxed();
    http::Response::builder()
        .status(status)
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-store")
        .body(body)
        .unwrap_or_else(|_| http::Response::new(empty_body()))
}

fn sanitize_error_message(e: &Error) -> String {
    let raw = e.to_string();
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term =
            signal::unix::signal(signal::unix::SignalKind::terminate()).expect("install SIGTERM");
        let mut int =
            signal::unix::signal(signal::unix::SignalKind::interrupt()).expect("install SIGINT");
        tokio::select! {
            _ = term.recv() => {},
            _ = int.recv() => {},
        }
    }
    #[cfg(windows)]
    {
        let _ = signal::ctrl_c().await;
    }
}
