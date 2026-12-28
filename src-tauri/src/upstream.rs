//! Encrypted upstream resolution (RFC 8484 DoH) with a bootstrap path that
//! never asks the local proxy to resolve its own endpoint.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use sha2::{Digest, Sha256};

use crate::dns::proto;

const DNS_MESSAGE: &str = "application/dns-message";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamFailure {
    Transport,
    ServFail,
    Negative,
}

pub struct DoHResolver {
    url: String,
    client: Client,
    latency_ms: Mutex<u32>,
    last_error: Mutex<Option<String>>,
}

impl DoHResolver {
    pub fn new(
        endpoint: &str,
        bootstrap_dns: &str,
        timeout: Duration,
    ) -> Result<Arc<Self>, String> {
        let url = crate::util::validate_doh_url(endpoint)?;
        let parsed = url::Url::parse(&url).map_err(|e| e.to_string())?;
        let host = parsed.host_str().unwrap_or_default().to_string();
        let port = parsed.port_or_known_default().unwrap_or(443);

        // Pin the endpoint through the bootstrap resolver. The mapping is
        // passed to the client so TLS still verifies the hostname and SNI stays
        // correct; only the socket target changes.
        let address = bootstrap_lookup(&host, bootstrap_dns, port).ok();

        let mut builder = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .http2_adaptive_window(true);
        if let Some(addr) = address {
            builder = builder.resolve(&host, addr);
        }
        let client = builder
            .build()
            .map_err(|e| format!("Could not build the HTTPS client: {e}"))?;

        Ok(Arc::new(Self {
            url,
            client,
            latency_ms: Mutex::new(0),
            last_error: Mutex::new(None),
        }))
    }

    pub fn endpoint(&self) -> &str {
        &self.url
    }

    /// Last measured round trip, in milliseconds. 0 means "not measured yet".
    pub fn latency_ms(&self) -> u32 {
        *self.latency_ms.lock()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().clone()
    }

    /// Send a DNS query. The transaction ID is zeroed so HTTP caches in front
    /// of the resolver can collapse duplicate questions.
    pub fn resolve(&self, request: &[u8]) -> Result<(Vec<u8>, u8), String> {
        let mut wire = request.to_vec();
        proto::set_id(&mut wire, 0);
        let started = Instant::now();
        let response = self
            .client
            .post(&self.url)
            .header(CONTENT_TYPE, DNS_MESSAGE)
            .header(ACCEPT, DNS_MESSAGE)
            .body(wire)
            .send()
            .map_err(|e| {
                *self.last_error.lock() = Some(e.to_string());
                format!("DoH request failed: {e}")
            })?;
        *self.latency_ms.lock() = started.elapsed().as_millis() as u32;

        if !response.status().is_success() {
            let message = format!("upstream returned HTTP {}", response.status().as_u16());
            *self.last_error.lock() = Some(message.clone());
            return Err(message);
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !content_type.starts_with(DNS_MESSAGE) {
            let message = format!("unexpected content type {content_type:?}");
            *self.last_error.lock() = Some(message.clone());
            return Err(message);
        }
        let body = response.bytes().map_err(|e| e.to_string())?;
        if body.len() < 12 || body.len() > proto::MAX_MESSAGE {
            return Err("upstream reply was not a DNS message".into());
        }
        *self.last_error.lock() = None;
        let rcode = body[3] & 0x0F;
        Ok((body.to_vec(), rcode))
    }

    /// Round trip health check used by the diagnostics screen.
    pub fn probe(&self) -> Result<u32, String> {
        let mut query = Vec::new();
        query.extend_from_slice(&0x1111u16.to_be_bytes());
        query.extend_from_slice(&0x0100u16.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        query.extend_from_slice(&proto::encode_name("example.com"));
        query.extend_from_slice(&proto::qtype::A.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        let started = Instant::now();
        self.resolve(&query)?;
        Ok(started.elapsed().as_millis() as u32)
    }
}

/// Resolve `host` through an explicit bootstrap resolver over plain UDP.
///
/// This is the only plaintext lookup in the product and it is scoped to the
/// DoH endpoint's own hostname. If it fails, the client falls back to the
/// platform resolver file, which never points at our loopback listener because
/// that listener does not exist yet at construction time.
fn bootstrap_lookup(host: &str, bootstrap_dns: &str, port: u16) -> Result<SocketAddr, String> {
    let literal: Option<IpAddr> = host.parse().ok();
    let ip = match literal {
        Some(ip) => ip,
        None => {
            let target = if bootstrap_dns.is_empty() {
                "1.1.1.1:53".to_string()
            } else if bootstrap_dns.contains(':') {
                bootstrap_dns.to_string()
            } else {
                format!("{bootstrap_dns}:53")
            };
            let socket = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .map_err(|e| e.to_string())?;
            let mut query = Vec::new();
            query.extend_from_slice(&0x4242u16.to_be_bytes());
            query.extend_from_slice(&0x0100u16.to_be_bytes());
            query.extend_from_slice(&1u16.to_be_bytes());
            query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
            query.extend_from_slice(&proto::encode_name(host));
            query.extend_from_slice(&proto::qtype::A.to_be_bytes());
            query.extend_from_slice(&1u16.to_be_bytes());
            socket.send_to(&query, &target).map_err(|e| e.to_string())?;
            let mut buf = [0u8; 1500];
            let (len, _) = socket.recv_from(&mut buf).map_err(|e| e.to_string())?;
            let addresses = proto::a_record_addresses(&buf[..len]);
            match addresses.first() {
                Some(ip) => IpAddr::V4(*ip),
                None => return Err(format!("bootstrap DNS could not resolve {host}")),
            }
        }
    };
    Ok(SocketAddr::new(ip, port))
}

/// SHA-256 of filter list content, used to detect "unchanged" downloads.
pub fn sha256_hex(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
