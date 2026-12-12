//! Minimal mDNS (Bonjour) responder for LAN mode.
//!
//! When the proxy runs with `--lan`, browsers and devices on the same network
//! should be able to reach `<name>.local`. Rather than depending on an
//! external mDNS daemon, Portless answers A-record queries for registered
//! route names on the standard multicast group.
//!
//! This is intentionally small: it parses the first question in each query and
//! replies only when the requested `<label>.local` matches a registered route.
//! It does not implement service discovery, IPv6, or caching.

use crate::common::{Error, Result};
use crate::routing::match_::Router;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;

const MDNS_ADDR: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;

/// Start the mDNS responder. Returns once the socket is bound; the responder
/// runs on a background task.
pub fn start(router: Arc<Router>, ip: Ipv4Addr) -> Result<()> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| Error::Network(format!("mdns socket: {e}")))?;
    socket
        .set_reuse_address(true)
        .map_err(|e| Error::Network(format!("mdns reuse-address: {e}")))?;
    #[cfg(unix)]
    socket
        .set_reuse_port(true)
        .map_err(|e| Error::Network(format!("mdns reuse-port: {e}")))?;
    socket
        .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, MDNS_PORT)).into())
        .map_err(|e| Error::Network(format!("mdns bind: {e}")))?;
    socket
        .join_multicast_v4(&MDNS_ADDR, &Ipv4Addr::UNSPECIFIED)
        .map_err(|e| Error::Network(format!("mdns join: {e}")))?;
    socket
        .set_multicast_loop_v4(true)
        .map_err(|e| Error::Network(format!("mdns loop: {e}")))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| Error::Network(format!("mdns nonblocking: {e}")))?;

    let std_socket: std::net::UdpSocket = socket.into();
    let socket = tokio::net::UdpSocket::from_std(std_socket)?;
    tracing::info!("mDNS responder advertising routes as <name>.local on {ip}");
    tokio::spawn(async move {
        let mut buf = [0u8; 1500];
        loop {
            let Ok((n, _peer)) = socket.recv_from(&mut buf).await else {
                continue;
            };
            let Some(query) = parse_question(&buf[..n]) else {
                continue;
            };
            if !route_matches(&router, &query.labels) {
                continue;
            }
            let response = build_answer(&buf[..n], query.question_end, ip);
            let _ = socket
                .send_to(&response, SocketAddrV4::new(MDNS_ADDR, MDNS_PORT))
                .await;
        }
    });
    Ok(())
}

struct Question {
    /// Lowercased labels of the queried name.
    labels: Vec<String>,
    /// Byte offset just past the question section.
    question_end: usize,
}

fn parse_question(pkt: &[u8]) -> Option<Question> {
    if pkt.len() < 12 {
        return None;
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]);
    if qdcount == 0 {
        return None;
    }
    let mut pos = 12usize;
    let mut labels = Vec::new();
    loop {
        let len = *pkt.get(pos)? as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        // Compression pointers are not expected in a question; bail out.
        if len & 0xC0 != 0 {
            return None;
        }
        let end = pos.checked_add(len)?;
        let raw = pkt.get(pos..end)?;
        labels.push(String::from_utf8_lossy(raw).to_ascii_lowercase());
        pos = end;
    }
    // Skip QTYPE and QCLASS.
    let question_end = pos.checked_add(4)?;
    if question_end > pkt.len() {
        return None;
    }
    Some(Question {
        labels,
        question_end,
    })
}

fn route_matches(router: &Router, labels: &[String]) -> bool {
    let Some(tld) = labels.last() else {
        return false;
    };
    if tld != "local" {
        return false;
    }
    let Some(label) = labels.len().checked_sub(2).map(|i| labels[i].as_str()) else {
        return false;
    };
    router.list().iter().any(|route| {
        route
            .hostname
            .split('.')
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case(label))
    })
}

fn build_answer(query: &[u8], question_end: usize, ip: Ipv4Addr) -> Vec<u8> {
    let mut out = Vec::with_capacity(question_end + 16);
    out.extend_from_slice(&query[0..2]); // transaction ID
    out.extend_from_slice(&[0x84, 0x00]); // authoritative response
    out.extend_from_slice(&[0x00, 0x01]); // QDCOUNT
    out.extend_from_slice(&[0x00, 0x01]); // ANCOUNT
    out.extend_from_slice(&[0x00, 0x00]); // NSCOUNT
    out.extend_from_slice(&[0x00, 0x00]); // ARCOUNT
    out.extend_from_slice(&query[12..question_end]);
    out.extend_from_slice(&[0xC0, 0x0C]); // name pointer to offset 12
    out.extend_from_slice(&[0x00, 0x01]); // TYPE A
    out.extend_from_slice(&[0x80, 0x01]); // CLASS IN, cache-flush
    out.extend_from_slice(&120u32.to_be_bytes()); // TTL
    out.extend_from_slice(&[0x00, 0x04]); // RDLENGTH
    out.extend_from_slice(&ip.octets());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::match_::Route;

    fn query(name: &str) -> Vec<u8> {
        let mut out = vec![0u8; 12];
        out[5] = 1; // QDCOUNT
        for label in name.split('.') {
            out.push(label.len() as u8);
            out.extend_from_slice(label.as_bytes());
        }
        out.push(0);
        out.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
        out
    }

    #[test]
    fn parses_question() {
        let q = query("myapp.local");
        let parsed = parse_question(&q).unwrap();
        assert_eq!(parsed.labels, ["myapp", "local"]);
        assert_eq!(parsed.question_end, q.len());
    }

    #[test]
    fn matches_registered_route() {
        let router = Router::new();
        router.insert(Route::new("myapp.localhost", 3000, 1, None, vec![]));
        let q = parse_question(&query("myapp.local")).unwrap();
        assert!(route_matches(&router, &q.labels));
        let other = parse_question(&query("other.local")).unwrap();
        assert!(!route_matches(&router, &other.labels));
    }

    #[test]
    fn builds_a_record() {
        let q = query("myapp.local");
        let end = q.len();
        let answer = build_answer(&q, end, Ipv4Addr::new(192, 168, 1, 10));
        assert_eq!(&answer[answer.len() - 4..], &[192, 168, 1, 10]);
        assert_eq!(u16::from_be_bytes([answer[6], answer[7]]), 1);
    }
}
