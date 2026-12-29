//! Small helpers shared by every subsystem.

use std::time::{SystemTime, UNIX_EPOCH};

use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Current UTC timestamp in RFC 3339, the format used by every DB column.
pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

/// "HH:MM:SS" in local time for the live query feed, falling back to UTC.
pub fn clock_hms(unix_secs: i64) -> String {
    let Ok(utc) = OffsetDateTime::from_unix_timestamp(unix_secs) else {
        return "--:--:--".to_string();
    };
    let ts = time::UtcOffset::current_local_offset()
        .map(|offset| utc.to_offset(offset))
        .unwrap_or(utc);
    format!("{:02}:{:02}:{:02}", ts.hour(), ts.minute(), ts.second())
}

/// Seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Milliseconds since the Unix epoch, used as an event id and breaker clock.
pub fn unix_now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lowercase, strip the trailing root dot, trim spaces. The single
/// canonicalisation used by matcher, cache, rewrites and the query log.
pub fn canonical_domain(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('.');
    trimmed.to_ascii_lowercase()
}

/// Reject anything that is not a plain hostname: no scheme, no path, no port,
/// no wildcard, at most 253 bytes.
pub fn validate_domain(raw: &str) -> std::result::Result<String, String> {
    let d = canonical_domain(raw);
    if d.is_empty() {
        return Err("Domain cannot be empty.".into());
    }
    if d.contains("://") || d.contains('/') || d.contains(':') {
        return Err("Domain must not contain a scheme, path or port.".into());
    }
    if d.contains(' ') || d.contains('*') || d.contains('@') {
        return Err("Domain contains characters that are not allowed.".into());
    }
    if d.len() > 253 {
        return Err("Domain exceeds 253 characters.".into());
    }
    if d == "localhost" {
        return Ok(d);
    }
    let labels: Vec<&str> = d.split('.').collect();
    if labels.len() < 2 {
        return Err("Domain must be fully qualified, for example example.com.".into());
    }
    for label in &labels {
        if label.is_empty() || label.len() > 63 {
            return Err("Domain has an empty or oversized label.".into());
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err("Domain label cannot start or end with a hyphen.".into());
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("Domain contains an invalid character.".into());
        }
    }
    let tld = labels.last().copied().unwrap_or("");
    if tld.len() < 2 || tld.bytes().any(|b| b.is_ascii_digit()) {
        return Err("Domain must end with an alphabetic top level domain.".into());
    }
    Ok(d)
}

/// Accept only `https://` DoH endpoints that carry a query path.
pub fn validate_doh_url(raw: &str) -> std::result::Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Upstream DoH URL cannot be empty.".into());
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("DoH URL must use the https:// scheme.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("DoH URL must not contain embedded credentials.".into());
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err("DoH URL must contain a host name.".into());
    }
    if parsed.path().is_empty() || parsed.path() == "/" {
        return Err("DoH URL should point at a query path such as /dns-query.".into());
    }
    Ok(trimmed.to_string())
}

fn decode_base64url(input: &str) -> std::result::Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    if clean.is_empty() {
        return Err("DNS stamp payload is empty.".into());
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for byte in clean {
        let v = val(byte).ok_or_else(|| "Invalid base64url character in DNS stamp.".to_string())?;
        buf = (buf << 6) | (v as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn read_lp<'a>(bytes: &'a [u8], pos: &mut usize) -> std::result::Result<&'a [u8], String> {
    let len = *bytes
        .get(*pos)
        .ok_or_else(|| "Truncated DNS stamp.".to_string())? as usize;
    *pos += 1;
    let end = pos
        .checked_add(len)
        .ok_or_else(|| "Invalid DNS stamp length.".to_string())?;
    let slice = bytes
        .get(*pos..end)
        .ok_or_else(|| "Truncated DNS stamp field.".to_string())?;
    *pos = end;
    Ok(slice)
}

/// Parse a DNSCrypt v2 DoH DNS Stamp (`sdns://...`, protocol byte `0x02`) into
/// `(doh_url, optional_bootstrap_ip)`.
pub fn parse_doh_stamp(raw: &str) -> std::result::Result<(String, Option<String>), String> {
    let encoded = raw
        .trim()
        .strip_prefix("sdns://")
        .ok_or_else(|| "DNS stamp must start with sdns://.".to_string())?;
    let bytes = decode_base64url(encoded)?;
    if bytes.len() < 10 {
        return Err("DNS stamp is too short.".into());
    }
    if bytes[0] != 0x02 {
        return Err("Only DoH (protocol 0x02) sdns:// stamps are supported.".into());
    }
    let mut pos = 9usize; // 1 byte protocol + 8 bytes properties (LE u64)
    let addr_raw =
        std::str::from_utf8(read_lp(&bytes, &mut pos)?).map_err(|_| "Invalid stamp address.")?;

    // Skip one or more length-prefixed hashes (MSB 0x80 signals another hash follows).
    loop {
        let len = *bytes
            .get(pos)
            .ok_or_else(|| "Truncated DNS stamp hash list.".to_string())?;
        pos += 1;
        let actual = (len & 0x7F) as usize;
        pos = pos
            .checked_add(actual)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| "Truncated DNS stamp hash bytes.".to_string())?;
        if len & 0x80 == 0 {
            break;
        }
    }

    let host_raw =
        std::str::from_utf8(read_lp(&bytes, &mut pos)?).map_err(|_| "Invalid stamp hostname.")?;
    let path_raw =
        std::str::from_utf8(read_lp(&bytes, &mut pos)?).map_err(|_| "Invalid stamp path.")?;

    let host = host_raw.trim();
    if host.is_empty() {
        return Err("DoH DNS stamp is missing a hostname.".into());
    }
    let path = if path_raw.trim().is_empty() {
        "/dns-query".to_string()
    } else if path_raw.starts_with('/') {
        path_raw.to_string()
    } else {
        format!("/{path_raw}")
    };
    let url = validate_doh_url(&format!("https://{host}{path}"))?;

    let bootstrap = if addr_raw.trim().is_empty() {
        None
    } else if let Ok(sock) = addr_raw.trim().parse::<std::net::SocketAddr>() {
        Some(sock.ip().to_string())
    } else if let Ok(ip) = addr_raw
        .trim()
        .trim_matches(['[', ']'])
        .parse::<std::net::IpAddr>()
    {
        Some(ip.to_string())
    } else {
        None
    };

    Ok((url, bootstrap))
}

/// Accept either a plain `https://` DoH URL or an `sdns://` DoH stamp.
pub fn resolve_doh_input(raw: &str) -> std::result::Result<(String, Option<String>), String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("sdns://") {
        parse_doh_stamp(trimmed)
    } else {
        Ok((validate_doh_url(trimmed)?, None))
    }
}

/// Human readable byte size, used by the filter list rows.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalises_case_and_root_dot() {
        assert_eq!(canonical_domain("Ads.Example.COM."), "ads.example.com");
    }

    #[test]
    fn rejects_scheme_and_path() {
        assert!(validate_domain("https://example.com/x").is_err());
        assert!(validate_domain("example.com:53").is_err());
    }

    #[test]
    fn accepts_regular_hostnames() {
        assert_eq!(validate_domain("nas.home.arpa").unwrap(), "nas.home.arpa");
        assert!(validate_domain("localhost").is_ok());
    }

    #[test]
    fn doh_url_needs_https_and_path() {
        assert!(validate_doh_url("http://dns.example/dns-query").is_err());
        assert!(validate_doh_url("https://dns.example/").is_err());
        assert!(validate_doh_url("https://dns.example/dns-query").is_ok());
    }

    #[test]
    fn parses_doh_dns_stamp_and_rejects_other_protocols() {
        // Construct a valid protocol-0x02 DoH stamp: addr=1.1.1.1, no hash, host=dns.example, path=/dns-query
        let mut raw = vec![0x02];
        raw.extend_from_slice(&0u64.to_le_bytes());
        for part in ["1.1.1.1", "", "dns.example", "/dns-query"] {
            raw.push(part.len() as u8);
            raw.extend_from_slice(part.as_bytes());
        }
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut b64 = String::new();
        let mut acc: u32 = 0;
        let mut bits = 0;
        for b in raw {
            acc = (acc << 8) | (b as u32);
            bits += 8;
            while bits >= 6 {
                bits -= 6;
                b64.push(ALPHABET[((acc >> bits) & 0x3F) as usize] as char);
            }
        }
        if bits > 0 {
            b64.push(ALPHABET[((acc << (6 - bits)) & 0x3F) as usize] as char);
        }
        let stamp = format!("sdns://{b64}");
        let (url, bootstrap) = parse_doh_stamp(&stamp).expect("valid DoH stamp");
        assert_eq!(url, "https://dns.example/dns-query");
        assert_eq!(bootstrap.as_deref(), Some("1.1.1.1"));

        assert!(parse_doh_stamp("sdns://AQ").is_err());
    }
}
