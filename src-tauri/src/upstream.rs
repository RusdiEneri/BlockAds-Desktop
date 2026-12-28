//! Encrypted upstream resolution (RFC 8484 DoH) with a bootstrap path that
//! never asks the local proxy to resolve its own endpoint, plus an SSRF-safe
//! HTTPS downloader for filter lists.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use sha2::{Digest, Sha256};

use crate::dns::proto;

const DNS_MESSAGE: &str = "application/dns-message";
const MAX_REDIRECTS: usize = 5;
pub const MAX_FILTER_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamFailure {
    Transport,
    ServFail,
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

        // Pin the endpoint through the bootstrap resolver while keeping the
        // original hostname for TLS SNI and certificate verification.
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

    /// Send a DNS query with transaction ID zeroed so upstream HTTP caches can
    /// collapse duplicate questions.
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

fn parse_bootstrap_addr(raw: &str) -> Result<SocketAddr, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 53));
    }
    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        return Ok(sock);
    }
    let ip = trimmed
        .parse::<IpAddr>()
        .map_err(|_| format!("Invalid bootstrap resolver address: {trimmed}"))?;
    Ok(SocketAddr::new(ip, 53))
}

/// Resolve `host` through an explicit bootstrap resolver over plain UDP.
/// Scoped strictly to the DoH endpoint hostname.
fn bootstrap_lookup(host: &str, bootstrap_dns: &str, port: u16) -> Result<SocketAddr, String> {
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let target = parse_bootstrap_addr(bootstrap_dns)?;
    let bind_addr: SocketAddr = if target.is_ipv6() {
        SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 0)
    } else {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)
    };
    let socket = std::net::UdpSocket::bind(bind_addr).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    let tx_id = (crate::util::unix_now_millis() & 0xFFFF) as u16;
    let mut query = Vec::new();
    query.extend_from_slice(&tx_id.to_be_bytes());
    query.extend_from_slice(&0x0100u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    query.extend_from_slice(&proto::encode_name(host));
    query.extend_from_slice(&proto::qtype::A.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    socket.send_to(&query, target).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 1500];
    let (len, from) = socket.recv_from(&mut buf).map_err(|e| e.to_string())?;
    if from.ip() != target.ip() || len < 12 || u16::from_be_bytes([buf[0], buf[1]]) != tx_id {
        return Err("bootstrap DNS reply failed validation".into());
    }
    let addresses = proto::a_record_addresses(&buf[..len]);
    match addresses.first() {
        Some(ip) => Ok(SocketAddr::new(IpAddr::V4(*ip), port)),
        None => Err(format!("bootstrap DNS could not resolve {host}")),
    }
}

pub enum FetchOutcome {
    NotModified,
    Body {
        body: String,
        etag: String,
        last_modified: String,
    },
}

/// True for loopback, private, link-local, multicast, unspecified, and CGNAT
/// addresses that a remote filter list URL must never reach.
pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_documentation()
                || (octets[0] == 100 && (octets[1] & 0b1100_0000) == 64)
        }
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(mapped));
            }
            v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unspecified()
                || (segs[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (segs[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (segs[0] == 0x2001 && segs[1] == 0x0db8) // documentation
        }
    }
}

fn validate_and_resolve_public(raw_url: &str) -> Result<(url::Url, String, SocketAddr), String> {
    let parsed = url::Url::parse(raw_url).map_err(|e| format!("Invalid URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Filter URLs must use https:// (downgrades are blocked).".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Filter URLs must not contain embedded credentials.".into());
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "Filter URL must contain a host name.".to_string())?
        .to_string();
    let bare_host = host.trim_matches(['[', ']']);
    let port = parsed.port_or_known_default().unwrap_or(443);

    if let Ok(ip) = bare_host.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            return Err("Blocked private or loopback destination.".into());
        }
        return Ok((parsed, bare_host.to_string(), SocketAddr::new(ip, port)));
    }

    let addrs: Vec<SocketAddr> = (bare_host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve {bare_host}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("Could not resolve {bare_host}."));
    }
    for addr in &addrs {
        if is_blocked_ip(addr.ip()) {
            return Err("Blocked private or loopback destination.".into());
        }
    }
    Ok((parsed, bare_host.to_string(), addrs[0]))
}

/// Fetch a filter list over HTTPS with SSRF protection, manual redirect
/// validation (blocking HTTPS->HTTP downgrades), and a 25 MB response cap.
pub fn fetch_https_limited(
    initial_url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    timeout: Duration,
) -> Result<FetchOutcome, String> {
    let mut current = initial_url.trim().to_string();

    for _hop in 0..=MAX_REDIRECTS {
        let (parsed, host, pinned) = validate_and_resolve_public(&current)?;
        let client = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, pinned)
            .build()
            .map_err(|e| e.to_string())?;

        let mut req = client.get(parsed.as_str());
        if let Some(tag) = etag.filter(|s| !s.is_empty()) {
            req = req.header("If-None-Match", tag);
        }
        if let Some(lm) = last_modified.filter(|s| !s.is_empty()) {
            req = req.header("If-Modified-Since", lm);
        }

        let response = req.send().map_err(|e| format!("Download failed: {e}"))?;
        let status = response.status();

        if status.is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Redirect response missing Location header.".to_string())?;
            let next = parsed
                .join(location)
                .map_err(|e| format!("Invalid redirect URL: {e}"))?;
            current = next.to_string();
            continue;
        }

        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchOutcome::NotModified);
        }
        if !status.is_success() {
            return Err(format!("The server answered HTTP {}.", status.as_u16()));
        }

        if let Some(len) = response.content_length() {
            if len > MAX_FILTER_BYTES {
                return Err("Filter list exceeds the 25 MB size limit.".into());
            }
        }

        let new_etag = response
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let new_last_modified = response
            .headers()
            .get("Last-Modified")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let mut bytes = Vec::new();
        response
            .take(MAX_FILTER_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Download failed: {e}"))?;
        if bytes.len() as u64 > MAX_FILTER_BYTES {
            return Err("Filter list exceeds the 25 MB size limit.".into());
        }

        let body = String::from_utf8(bytes)
            .map_err(|_| "The downloaded list was not valid UTF-8 text.".to_string())?;
        let lowered = body.trim_start().to_ascii_lowercase();
        if lowered.starts_with("<!doctype html") || lowered.starts_with("<html") {
            return Err("The source returned an HTML page, not a filter list.".into());
        }

        return Ok(FetchOutcome::Body {
            body,
            etag: new_etag,
            last_modified: new_last_modified,
        });
    }

    Err("Too many redirects while fetching the filter list.".into())
}

/// SHA-256 of filter list content, used to detect unchanged downloads.
pub fn sha256_hex(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_loopback_and_metadata_ips() {
        assert!(is_blocked_ip("127.0.0.1".parse().unwrap()));
        assert!(is_blocked_ip("10.0.0.1".parse().unwrap()));
        assert!(is_blocked_ip("172.16.5.1".parse().unwrap()));
        assert!(is_blocked_ip("192.168.1.1".parse().unwrap()));
        assert!(is_blocked_ip("169.254.169.254".parse().unwrap()));
        assert!(is_blocked_ip("100.64.0.1".parse().unwrap()));
        assert!(is_blocked_ip("::1".parse().unwrap()));
        assert!(is_blocked_ip("fe80::1".parse().unwrap()));
        assert!(is_blocked_ip("fc00::1".parse().unwrap()));
        assert!(is_blocked_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_blocked_ip("1.1.1.1".parse().unwrap()));
        assert!(!is_blocked_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn parses_ipv4_and_ipv6_bootstrap_addresses() {
        assert_eq!(
            parse_bootstrap_addr("1.1.1.1").unwrap(),
            "1.1.1.1:53".parse().unwrap()
        );
        assert_eq!(
            parse_bootstrap_addr("2606:4700:4700::1111").unwrap(),
            "[2606:4700:4700::1111]:53".parse().unwrap()
        );
    }

    #[test]
    fn fetch_rejects_http_credentials_and_loopback() {
        assert!(fetch_https_limited(
            "http://example.com/list",
            None,
            None,
            Duration::from_secs(1)
        )
        .is_err());
        assert!(fetch_https_limited(
            "https://user:pass@example.com/list",
            None,
            None,
            Duration::from_secs(1)
        )
        .is_err());
        assert!(
            fetch_https_limited("https://127.0.0.1/list", None, None, Duration::from_secs(1))
                .is_err()
        );
        assert!(fetch_https_limited(
            "https://169.254.169.254/latest",
            None,
            None,
            Duration::from_secs(1)
        )
        .is_err());
    }
}
