//! Bounded LRU answer cache plus the failure memory that shields the proxy
//! during an upstream outage.
//!
//! Keys mirror the Go engine: name, qtype, qclass, DO and CD. NXDOMAIN without
//! CNAME data is stored name-wide so a missing name costs one upstream round
//! trip, not one per record type.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use parking_lot::Mutex;

use super::proto::{self, qtype, rcode, Request};

const MAX_TTL_SECS: u32 = 86_400;
const MIN_TTL_SECS: u32 = 1;
const MAX_NEGATIVE_TTL_SECS: u32 = 300;
const FAILURE_TTL: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    name: String,
    qtype: u16,
    qclass: u16,
    do_bit: bool,
    cd_bit: bool,
}

impl Key {
    fn name_wide(name: &str, qclass: u16, do_bit: bool, cd_bit: bool) -> Self {
        Self {
            name: name.to_string(),
            qtype: 0,
            qclass,
            do_bit,
            cd_bit,
        }
    }
}

struct Entry {
    message: Vec<u8>,
    stored: Instant,
    ttl: u32,
}

#[derive(Debug, Clone, Default)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub size: usize,
    pub capacity: usize,
}

pub struct DnsCache {
    map: Mutex<HashMap<Key, Entry>>,
    order: Mutex<Vec<Key>>,
    capacity: usize,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl DnsCache {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(64);
        Self {
            map: Mutex::new(HashMap::with_capacity(capacity)),
            order: Mutex::new(Vec::with_capacity(capacity)),
            capacity,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    fn key(request: &Request) -> Option<Key> {
        if request.question.name.is_empty() {
            return None;
        }
        // Any additional section is treated as DO=1 and kept in its own slot,
        // because the OPT flags are not parsed out of the raw tail.
        Some(Key {
            name: request.question.name.to_ascii_lowercase(),
            qtype: request.question.qtype,
            qclass: request.question.qclass,
            do_bit: request.header.arcount > 0,
            cd_bit: request.header.flags & 0x0010 != 0,
        })
    }

    pub fn get(&self, request: &Request) -> Option<Vec<u8>> {
        if proto::has_client_specific_edns(&request.raw) {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let key = Self::key(request)?;
        let mut map = self.map.lock();
        let name_key = Key::name_wide(&key.name, key.qclass, key.do_bit, key.cd_bit);
        let lookup = if map.contains_key(&key) {
            key.clone()
        } else {
            name_key
        };
        let Some(entry) = map.get(&lookup) else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let elapsed = entry.stored.elapsed().as_secs();
        if elapsed >= entry.ttl as u64 {
            map.remove(&lookup);
            drop(map);
            self.touch(&lookup, true);
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let mut message = entry.message.clone();
        let ttl = entry.ttl;
        let is_nxdomain = message.len() > 3 && message[3] & 0x0F == rcode::NXDOMAIN;
        if is_nxdomain && lookup.qtype != key.qtype {
            // Name-wide NXDOMAIN still needs the requested question echoed.
            message = proto::error_reply(request, rcode::NXDOMAIN);
        }
        drop(map);
        proto::age_message(&mut message, elapsed);
        let _ = ttl;
        self.touch(&lookup, false);
        self.hits.fetch_add(1, Ordering::Relaxed);
        Some(message)
    }

    pub fn put(&self, request: &Request, response: &[u8]) {
        if proto::has_client_specific_edns(&request.raw) {
            return;
        }
        let Some(key) = Self::key(request) else {
            return;
        };
        if response.len() < 12 {
            return;
        }
        let rcode_value = response[3] & 0x0F;
        let answer_count = u16::from_be_bytes([response[6], response[7]]);
        let ttl = match rcode_value {
            rcode::NOERROR if answer_count > 0 => proto::answer_ttl(response),
            rcode::NOERROR => proto::negative_ttl(response).map(|t| t.min(MAX_NEGATIVE_TTL_SECS)),
            rcode::NXDOMAIN => proto::negative_ttl(response).map(|t| t.min(MAX_NEGATIVE_TTL_SECS)),
            _ => None,
        };
        let Some(ttl) = ttl else { return };
        if ttl == 0 {
            return; // RFC 2181: zero TTL means do not cache.
        }
        let ttl = ttl.clamp(MIN_TTL_SECS, MAX_TTL_SECS);
        let mut stored = response.to_vec();
        if rcode_value != rcode::NOERROR || answer_count == 0 {
            proto::clamp_soa_ttl(&mut stored, ttl);
        }
        let store_key = if rcode_value == rcode::NXDOMAIN && answer_count == 0 {
            Key::name_wide(&key.name, key.qclass, key.do_bit, key.cd_bit)
        } else {
            key
        };
        let mut map = self.map.lock();
        let insert_new = !map.contains_key(&store_key);
        map.insert(
            store_key.clone(),
            Entry {
                message: stored,
                stored: Instant::now(),
                ttl,
            },
        );
        if insert_new {
            drop(map);
            let mut order = self.order.lock();
            if order.len() >= self.capacity {
                if let Some(oldest) = order.first().cloned() {
                    let mut map = self.map.lock();
                    map.remove(&oldest);
                    drop(map);
                    order.remove(0);
                }
            }
            order.push(store_key);
        }
    }

    fn touch(&self, key: &Key, remove: bool) {
        let mut order = self.order.lock();
        if let Some(pos) = order.iter().position(|k| k == key) {
            order.remove(pos);
            if !remove {
                order.push(key.clone());
            }
        }
    }

    pub fn flush(&self) {
        self.map.lock().clear();
        self.order.lock().clear();
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            size: self.map.lock().len(),
            capacity: self.capacity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamFailure {
    Transport,
    ServFail,
    Negative,
}

struct FailureEntry {
    at: Instant,
    kind: UpstreamFailure,
}

pub struct FailureCache {
    map: Mutex<HashMap<(String, u16), FailureEntry>>,
}

impl Default for FailureCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FailureCache {
    pub fn new() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, request: &Request) -> Option<UpstreamFailure> {
        let key = (
            request.question.name.to_ascii_lowercase(),
            request.question.qtype,
        );
        let mut map = self.map.lock();
        match map.get(&key) {
            Some(entry)
                if entry.at.elapsed() < FAILURE_TTL && entry.kind != UpstreamFailure::Negative =>
            {
                Some(entry.kind)
            }
            Some(_) => {
                map.remove(&key);
                None
            }
            None => None,
        }
    }

    pub fn set(&self, request: &Request, kind: UpstreamFailure) {
        let key = (
            request.question.name.to_ascii_lowercase(),
            request.question.qtype,
        );
        let mut map = self.map.lock();
        if map.len() > 4_096 {
            map.retain(|_, entry| entry.at.elapsed() < FAILURE_TTL);
        }
        map.insert(
            key,
            FailureEntry {
                at: Instant::now(),
                kind,
            },
        );
    }

    pub fn flush(&self) {
        self.map.lock().clear();
    }
}

/// Parse an address literal for rewrite targets.
pub fn parse_address(text: &str) -> Option<IpAddr> {
    text.trim().parse::<IpAddr>().ok()
}

pub fn qtype_code(name: &str) -> u16 {
    match name.trim().to_ascii_uppercase().as_str() {
        "A" => qtype::A,
        "AAAA" => qtype::AAAA,
        "CNAME" => qtype::CNAME,
        other => other.parse::<u16>().unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dns::proto::{self, encode_name, qtype};

    fn request(name: &str, qtype_value: u16) -> Request {
        let mut raw = Vec::new();
        raw.extend_from_slice(&0x1234u16.to_be_bytes());
        raw.extend_from_slice(&0x0100u16.to_be_bytes());
        raw.extend_from_slice(&1u16.to_be_bytes());
        raw.extend_from_slice(&0u16.to_be_bytes());
        raw.extend_from_slice(&0u16.to_be_bytes());
        raw.extend_from_slice(&0u16.to_be_bytes());
        raw.extend_from_slice(&encode_name(name));
        raw.extend_from_slice(&qtype_value.to_be_bytes());
        raw.extend_from_slice(&1u16.to_be_bytes());
        proto::parse_request(&raw).unwrap()
    }

    #[test]
    fn stores_and_serves_ageing_answers() {
        let cache = DnsCache::new(4);
        let req = request("a.example", qtype::A);
        let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 60);
        cache.put(&req, &reply);
        let hit = cache.get(&req).expect("cache hit");
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(hit[0..2], [0x12, 0x34]);
    }

    #[test]
    fn zero_ttl_is_never_cached() {
        let cache = DnsCache::new(4);
        let req = request("b.example", qtype::A);
        let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 0);
        cache.put(&req, &reply);
        assert!(cache.get(&req).is_none());
    }
}
