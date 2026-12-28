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
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err("DoH URL must contain a host name.".into());
    }
    if parsed.path().is_empty() || parsed.path() == "/" {
        return Err("DoH URL should point at a query path such as /dns-query.".into());
    }
    Ok(trimmed.to_string())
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
}
