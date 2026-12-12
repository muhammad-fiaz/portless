//! Proxy request handler: route by Host header, stream the request body to
//! the upstream, and stream the response back to the client.

use crate::common::{Error, Result, X_PORTLESS_HOPS, X_PORTLESS_HOST, X_PORTLESS_PROXIED};
use crate::metrics::Metrics;
use crate::routing::hostname::Host;
use crate::routing::match_::Router;
use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::body::Incoming;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use std::sync::Arc;

/// The boxed body type used for client responses.
pub type HandlerBody = BoxBody<Bytes, std::io::Error>;

const MAX_HOPS: u32 = 5;

/// A proxied request handler.
#[derive(Clone)]
pub struct Handler {
    /// The router used to resolve hostnames.
    pub(crate) router: Arc<Router>,
    /// The HTTP client used to forward requests to upstreams.
    pub(crate) client: Arc<Client<HttpConnector, Incoming>>,
    /// Proxy metrics.
    pub(crate) metrics: Arc<Metrics>,
}

impl std::fmt::Debug for Handler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handler").finish()
    }
}

impl Handler {
    /// Create a new handler.
    pub fn new(router: Arc<Router>, metrics: Arc<Metrics>) -> Self {
        let mut connector = HttpConnector::new();
        connector.set_nodelay(true);
        connector.enforce_http(true);
        let client =
            Client::builder(hyper_util::rt::TokioExecutor::new()).build::<_, Incoming>(connector);
        Self {
            router,
            client: Arc::new(client),
            metrics,
        }
    }

    /// Resolve the host header of a request to a route.
    pub fn resolve(&self, req: &Request<Incoming>) -> Result<(String, String, u16)> {
        let host_hdr = req
            .headers()
            .get(http::header::HOST)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| Error::proxy("missing Host header"))?
            .to_string();
        let host_no_port = host_without_port(&host_hdr);
        let host = Host::new(&host_no_port).map_err(|e| Error::proxy(e.to_string()))?;
        let matched = self
            .router
            .resolve(&host)
            .ok_or_else(|| Error::RouteNotFound(host.to_string()))?;
        Ok((host_no_port, host_hdr, matched.port()))
    }

    /// Handle a single request: returns the upstream response.
    pub async fn handle(
        &self,
        req: Request<Incoming>,
        peer: SocketAddr,
        scheme: &'static str,
    ) -> Result<Response<HandlerBody>> {
        let start = std::time::Instant::now();
        self.metrics.requests_total.inc1();
        self.metrics
            .in_flight
            .set(self.metrics.in_flight.get() + 1.0);
        let result = self.handle_inner(req, peer, scheme).await;
        self.metrics
            .in_flight
            .set(self.metrics.in_flight.get() - 1.0);
        self.metrics
            .request_duration
            .observe(start.elapsed().as_secs_f64());
        if let Ok(resp) = &result {
            let status = resp.status().as_u16();
            if (200..400).contains(&status) {
                self.metrics.responses_2xx_3xx.inc1();
            } else if (400..500).contains(&status) {
                self.metrics.responses_4xx.inc1();
            } else if status >= 500 {
                self.metrics.responses_5xx.inc1();
            }
        }
        result
    }

    async fn handle_inner(
        &self,
        mut req: Request<Incoming>,
        peer: SocketAddr,
        scheme: &'static str,
    ) -> Result<Response<HandlerBody>> {
        let is_upgrade = is_upgrade_request(req.headers());
        // Register the client-side upgrade *before* the request is consumed.
        let client_upgrade = if is_upgrade {
            Some(hyper::upgrade::on(&mut req))
        } else {
            None
        };

        let (host_no_port, host_hdr, port) = self.resolve(&req)?;

        // Hop counter.
        let hops = req
            .headers()
            .get(X_PORTLESS_HOPS)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        if hops > MAX_HOPS {
            return Ok(error_response(
                StatusCode::LOOP_DETECTED,
                "Loop Detected",
                "The request appears to be looping through the Portless proxy.",
            ));
        }

        let path_and_query = req
            .uri()
            .path_and_query()
            .map(|p| p.as_str().to_string())
            .unwrap_or_else(|| "/".to_string());
        let upstream_uri: http::Uri = format!("http://127.0.0.1:{port}{path_and_query}")
            .parse()
            .map_err(|e| Error::proxy(format!("uri: {e}")))?;

        let upgrade_header = parts_upgrade_header(&req);
        let (parts, body) = req.into_parts();
        let mut headers = filter_headers(parts.headers, !is_upgrade);
        // Preserve the original Host so framework dev servers see the public
        // hostname; add the conventional forwarding headers.
        if let Ok(v) = HeaderValue::from_str(&host_hdr) {
            headers.insert(http::header::HOST, v);
        }
        set_forwarded_headers(&mut headers, peer, scheme, &host_hdr);
        headers.insert(
            X_PORTLESS_HOST,
            HeaderValue::from_str(&host_no_port)
                .map_err(|e| Error::proxy(format!("host header: {e}")))?,
        );
        headers.insert(
            X_PORTLESS_HOPS,
            HeaderValue::from_str(&(hops + 1).to_string())
                .map_err(|e| Error::proxy(format!("hop header: {e}")))?,
        );
        headers.insert(X_PORTLESS_PROXIED, HeaderValue::from_static("true"));

        let mut upstream_req = Request::builder()
            .method(parts.method)
            .uri(upstream_uri)
            .body(body)
            .map_err(|e| Error::proxy(format!("build upstream: {e}")))?;
        *upstream_req.headers_mut() = headers;
        if is_upgrade {
            upstream_req.headers_mut().insert(
                http::header::CONNECTION,
                HeaderValue::from_static("Upgrade"),
            );
            if let Some(upgrade) = upgrade_header {
                upstream_req
                    .headers_mut()
                    .insert(http::header::UPGRADE, upgrade);
            }
        }

        let upstream_start = std::time::Instant::now();
        let mut resp = self
            .client
            .request(upstream_req)
            .await
            .map_err(|e| Error::proxy(format!("upstream: {e}")))?;
        self.metrics
            .upstream_connect_duration
            .observe(upstream_start.elapsed().as_secs_f64());

        // WebSocket / protocol upgrade: hand both halves to a raw TCP tunnel.
        if let Some(client_upgrade) = client_upgrade
            && resp.status() == StatusCode::SWITCHING_PROTOCOLS
        {
            let upstream_upgrade = hyper::upgrade::on(&mut resp);
            tokio::spawn(async move {
                let (client, upstream) = tokio::join!(client_upgrade, upstream_upgrade);
                match (client, upstream) {
                    (Ok(client), Ok(upstream)) => {
                        let mut client = TokioIo::new(client);
                        let mut upstream = TokioIo::new(upstream);
                        if let Err(e) =
                            tokio::io::copy_bidirectional(&mut client, &mut upstream).await
                        {
                            tracing::debug!("upgrade tunnel ended: {e}");
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        tracing::debug!("upgrade failed: {e}");
                    }
                }
            });
            let (parts, _) = resp.into_parts();
            let mut out = Response::builder().status(parts.status);
            for (k, v) in parts.headers.iter() {
                out = out.header(k, v);
            }
            return out
                .body(empty_body())
                .map_err(|e| Error::proxy(format!("build upgrade response: {e}")));
        }

        let status = resp.status();
        let mut headers = resp.headers().clone();
        strip_response_hop_by_hop(&mut headers);
        rewrite_location(&mut headers, port, scheme, &host_hdr);
        let mut out = Response::builder().status(status);
        for (k, v) in headers.iter() {
            out = out.header(k, v);
        }
        let streamed = resp.into_body().map_err(std::io::Error::other).boxed();
        out.body(streamed)
            .map_err(|e| Error::proxy(format!("build response: {e}")))
    }
}

fn parts_upgrade_header(req: &Request<Incoming>) -> Option<HeaderValue> {
    req.headers().get(http::header::UPGRADE).cloned()
}

/// Returns true if the request headers describe a protocol upgrade.
pub fn is_upgrade_request(headers: &HeaderMap) -> bool {
    let connection = headers
        .get(http::header::CONNECTION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let upgrade = headers
        .get(http::header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    connection
        .split(',')
        .any(|t| t.trim().eq_ignore_ascii_case("upgrade"))
        && !upgrade.is_empty()
}

/// Extract the hostname from a `Host` header (`name:port`).
pub fn host_without_port(host: &str) -> String {
    // IPv6 literals look like `[::1]:443`; leave the brackets in place.
    if host.starts_with('[') {
        if let Some(end) = host.find(']') {
            return host[..=end].to_string();
        }
        return host.to_string();
    }
    host.split(':').next().unwrap_or(host).to_string()
}

fn set_forwarded_headers(
    headers: &mut HeaderMap,
    peer: SocketAddr,
    scheme: &'static str,
    host_hdr: &str,
) {
    let peer_ip = peer.ip().to_string();
    let forwarded_for = match headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        Some(existing) if !existing.is_empty() => format!("{existing}, {peer_ip}"),
        _ => peer_ip,
    };
    if let Ok(v) = HeaderValue::from_str(&forwarded_for) {
        headers.insert("x-forwarded-for", v);
    }
    headers.insert("x-forwarded-proto", HeaderValue::from_static(scheme));
    if let Ok(v) = HeaderValue::from_str(host_hdr) {
        headers.insert("x-forwarded-host", v);
    }
    let port = host_hdr
        .rsplit_once(':')
        .map(|(_, p)| p)
        .filter(|p| p.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(if scheme == "https" { "443" } else { "80" });
    if let Ok(v) = HeaderValue::from_str(port) {
        headers.insert("x-forwarded-port", v);
    }
}

/// Strip hop-by-hop headers (RFC 7230 §6.1), optionally keeping upgrade
/// headers for WebSocket requests.
fn filter_headers(incoming: HeaderMap, strip_upgrade: bool) -> HeaderMap {
    const HOP_BY_HOP: &[&str] = &[
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailers",
        "transfer-encoding",
        "upgrade",
    ];
    let mut out = HeaderMap::with_capacity(incoming.len());
    for (k, v) in incoming.iter() {
        let lk = k.as_str().to_ascii_lowercase();
        if lk == "host" {
            continue;
        }
        if HOP_BY_HOP.contains(&lk.as_str())
            && (strip_upgrade || (lk != "connection" && lk != "upgrade"))
        {
            continue;
        }
        out.insert(k.clone(), v.clone());
    }
    out
}

/// Remove response hop-by-hop headers that must not be forwarded to clients.
fn strip_response_hop_by_hop(headers: &mut HeaderMap) {
    const HOP_BY_HOP: &[&str] = &[
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
    ];
    for name in HOP_BY_HOP {
        headers.remove(*name);
    }
}

/// Rewrite an upstream `Location` header that points at the loopback backend
/// so browser redirects stay on the public portless URL.
fn rewrite_location(headers: &mut HeaderMap, port: u16, scheme: &str, host: &str) {
    let Some(location) = headers
        .get(http::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
    else {
        return;
    };
    let prefixes = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ];
    for prefix in prefixes {
        if let Some(rest) = location.strip_prefix(&prefix) {
            let rewritten = format!("{scheme}://{host}{rest}");
            if let Ok(v) = HeaderValue::from_str(&rewritten) {
                headers.insert(http::header::LOCATION, v);
            }
            return;
        }
    }
}

/// An empty boxed body.
pub fn empty_body() -> HandlerBody {
    Full::new(Bytes::new())
        .map_err(|never| match never {})
        .boxed()
}

/// Render a static HTML error page.
pub fn error_response(status: StatusCode, title: &str, body: &str) -> Response<HandlerBody> {
    let html = format!(
        r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>{title}</title>
<style>
body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; padding: 4rem; max-width: 640px; margin: 0 auto; color: #1f2937; }}
h1 {{ font-size: 1.5rem; margin-bottom: 1rem; }}
p {{ line-height: 1.5; }}
code {{ background: #f3f4f6; padding: 0.1rem 0.3rem; border-radius: 0.25rem; }}
</style></head>
<body><h1>{title}</h1><p>{body}</p></body></html>"#
    );
    Response::builder()
        .status(status)
        .header("content-type", "text/html; charset=utf-8")
        .body(
            Full::new(Bytes::from(html))
                .map_err(|never| match never {})
                .boxed(),
        )
        .expect("static error response is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hop_by_hop_stripped() {
        let mut h = HeaderMap::new();
        h.insert("connection", "close".parse().unwrap());
        h.insert("host", "myapp.localhost".parse().unwrap());
        h.insert("x-custom", "value".parse().unwrap());
        let out = filter_headers(h, true);
        assert!(out.get("connection").is_none());
        assert!(out.get("host").is_none());
        assert_eq!(out.get("x-custom").unwrap(), "value");
    }

    #[test]
    fn upgrade_headers_kept_when_requested() {
        let mut h = HeaderMap::new();
        h.insert("connection", "Upgrade".parse().unwrap());
        h.insert("upgrade", "websocket".parse().unwrap());
        let out = filter_headers(h, false);
        assert!(out.get("connection").is_some());
        assert!(out.get("upgrade").is_some());
    }

    #[test]
    fn host_port_is_stripped() {
        assert_eq!(host_without_port("myapp.localhost:443"), "myapp.localhost");
        assert_eq!(host_without_port("[::1]:443"), "[::1]");
        assert_eq!(host_without_port("myapp.localhost"), "myapp.localhost");
    }

    #[test]
    fn upgrade_detection() {
        let mut h = HeaderMap::new();
        assert!(!is_upgrade_request(&h));
        h.insert("connection", "keep-alive, Upgrade".parse().unwrap());
        h.insert("upgrade", "websocket".parse().unwrap());
        assert!(is_upgrade_request(&h));
    }

    #[test]
    fn location_is_rewritten() {
        let mut h = HeaderMap::new();
        h.insert(
            "location",
            "http://127.0.0.1:4100/login?next=%2F".parse().unwrap(),
        );
        rewrite_location(&mut h, 4100, "https", "myapp.localhost");
        assert_eq!(
            h.get("location").unwrap(),
            "https://myapp.localhost/login?next=%2F"
        );
    }

    #[test]
    fn response_hop_by_hop_stripped() {
        let mut h = HeaderMap::new();
        h.insert("connection", "keep-alive".parse().unwrap());
        h.insert("transfer-encoding", "chunked".parse().unwrap());
        h.insert("content-type", "text/event-stream".parse().unwrap());
        strip_response_hop_by_hop(&mut h);
        assert!(h.get("connection").is_none());
        assert!(h.get("transfer-encoding").is_none());
        assert_eq!(h.get("content-type").unwrap(), "text/event-stream");
    }
}
