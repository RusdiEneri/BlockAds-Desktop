//! Bounded O(1) LRU answer cache plus failure memory that shields the proxy
//! during upstream outages.
//!
//! Keys partition by canonical domain name, qtype, qclass, DO and CD bits.
//! NXDOMAIN without CNAME data is stored name-wide so a missing name costs
//! one upstream round trip rather than one per record type.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

struct LruNode {
    key: Key,
    entry: Entry,
    prev: Option<usize>,
    next: Option<usize>,
}

struct LruInner {
    map: HashMap<Key, usize>,
    nodes: Vec<Option<LruNode>>,
    free: Vec<usize>,
    head: Option<usize>, // least recently used
    tail: Option<usize>, // most recently used
    capacity: usize,
}

impl LruInner {
    fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::with_capacity(capacity),
            nodes: Vec::with_capacity(capacity),
            free: Vec::new(),
            head: None,
            tail: None,
            capacity,
        }
    }

    fn unlink(&mut self, idx: usize) {
        let (prev, next) = {
            let node = self.nodes[idx].as_ref().expect("active LRU node");
            (node.prev, node.next)
        };
        match prev {
            Some(p) => self.nodes[p].as_mut().expect("prev node").next = next,
            None => self.head = next,
        }
        match next {
            Some(n) => self.nodes[n].as_mut().expect("next node").prev = prev,
            None => self.tail = prev,
        }
        let node = self.nodes[idx].as_mut().expect("active LRU node");
        node.prev = None;
        node.next = None;
    }

    fn push_tail(&mut self, idx: usize) {
        let old_tail = self.tail;
        let node = self.nodes[idx].as_mut().expect("active LRU node");
        node.prev = old_tail;
        node.next = None;
        match old_tail {
            Some(t) => self.nodes[t].as_mut().expect("tail node").next = Some(idx),
            None => self.head = Some(idx),
        }
        self.tail = Some(idx);
    }

    fn remove_idx(&mut self, idx: usize) -> Key {
        self.unlink(idx);
        let node = self.nodes[idx].take().expect("active LRU node");
        self.free.push(idx);
        node.key
    }

    fn move_to_tail(&mut self, idx: usize) {
        if self.tail == Some(idx) {
            return;
        }
        self.unlink(idx);
        self.push_tail(idx);
    }

    fn insert(&mut self, key: Key, entry: Entry) {
        if let Some(&idx) = self.map.get(&key) {
            let node = self.nodes[idx].as_mut().expect("active LRU node");
            node.entry = entry;
            self.move_to_tail(idx);
            return;
        }
        if self.map.len() >= self.capacity {
            if let Some(oldest) = self.head {
                let evicted_key = self.remove_idx(oldest);
                self.map.remove(&evicted_key);
            }
        }
        let node = LruNode {
            key: key.clone(),
            entry,
            prev: None,
            next: None,
        };
        let idx = match self.free.pop() {
            Some(slot) => {
                self.nodes[slot] = Some(node);
                slot
            }
            None => {
                self.nodes.push(Some(node));
                self.nodes.len() - 1
            }
        };
        self.push_tail(idx);
        self.map.insert(key, idx);
    }

    fn clear(&mut self) {
        self.map.clear();
        self.nodes.clear();
        self.free.clear();
        self.head = None;
        self.tail = None;
    }
}

#[derive(Debug, Clone, Default)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub size: usize,
    pub capacity: usize,
}

pub struct DnsCache {
    inner: Mutex<LruInner>,
    capacity: usize,
    enabled: AtomicBool,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl DnsCache {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(64);
        Self {
            inner: Mutex::new(LruInner::new(capacity)),
            capacity,
            enabled: AtomicBool::new(true),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.flush();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn key(request: &Request, do_bit: bool) -> Option<Key> {
        if request.question.name.is_empty() {
            return None;
        }
        Some(Key {
            name: request.question.name.to_ascii_lowercase(),
            qtype: request.question.qtype,
            qclass: request.question.qclass,
            do_bit,
            cd_bit: request.header.flags & 0x0010 != 0,
        })
    }

    pub fn get(&self, request: &Request) -> Option<Vec<u8>> {
        if !self.is_enabled() {
            return None;
        }
        let edns = proto::edns_info(&request.raw);
        if edns.client_specific {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let key = Self::key(request, edns.do_bit)?;
        let mut inner = self.inner.lock();
        let (lookup_idx, matched_exact) = if let Some(&idx) = inner.map.get(&key) {
            (idx, true)
        } else {
            let name_key = Key::name_wide(&key.name, key.qclass, key.do_bit, key.cd_bit);
            match inner.map.get(&name_key) {
                Some(&idx) => (idx, false),
                None => {
                    self.misses.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
            }
        };

        let (elapsed, expired) = {
            let node = inner.nodes[lookup_idx].as_ref().expect("active LRU node");
            let elapsed = node.entry.stored.elapsed().as_secs();
            (elapsed, elapsed >= node.entry.ttl as u64)
        };
        if expired {
            let expired_key = inner.remove_idx(lookup_idx);
            inner.map.remove(&expired_key);
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }

        let mut message = {
            let node = inner.nodes[lookup_idx].as_ref().expect("active LRU node");
            let raw = &node.entry.message;
            let is_nxdomain = raw.len() > 3 && raw[3] & 0x0F == rcode::NXDOMAIN;
            if is_nxdomain && !matched_exact {
                // Name-wide NXDOMAIN must echo the caller's requested qtype.
                proto::error_reply(request, rcode::NXDOMAIN)
            } else {
                raw.clone()
            }
        };
        inner.move_to_tail(lookup_idx);
        drop(inner);

        proto::age_message(&mut message, elapsed);
        self.hits.fetch_add(1, Ordering::Relaxed);
        Some(message)
    }

    pub fn put(&self, request: &Request, response: &[u8]) {
        if !self.is_enabled() {
            return;
        }
        let edns = proto::edns_info(&request.raw);
        if edns.client_specific {
            return;
        }
        let Some(key) = Self::key(request, edns.do_bit) else {
            return;
        };
        if response.len() < 12 {
            return;
        }
        let rcode_value = response[3] & 0x0F;
        let answer_count = u16::from_be_bytes([response[6], response[7]]);
        let ttl = match rcode_value {
            rcode::NOERROR if answer_count > 0 => proto::answer_ttl(response),
            rcode::NOERROR | rcode::NXDOMAIN => {
                proto::negative_ttl(response).map(|t| t.min(MAX_NEGATIVE_TTL_SECS))
            }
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
        self.inner.lock().insert(
            store_key,
            Entry {
                message: stored,
                stored: Instant::now(),
                ttl,
            },
        );
    }

    pub fn flush(&self) {
        self.inner.lock().clear();
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            size: self.inner.lock().map.len(),
            capacity: self.capacity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamFailure {
    Transport,
    ServFail,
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
            Some(entry) if entry.at.elapsed() < FAILURE_TTL => Some(entry.kind),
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
        raw.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        raw.extend_from_slice(&encode_name(name));
        raw.extend_from_slice(&qtype_value.to_be_bytes());
        raw.extend_from_slice(&1u16.to_be_bytes());
        proto::parse_request(&raw).unwrap()
    }

    #[test]
    fn stores_and_serves_ageing_answers() {
        let cache = DnsCache::new(64);
        let req = request("a.example", qtype::A);
        let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 60);
        cache.put(&req, &reply);
        let hit = cache.get(&req).expect("cache hit");
        assert_eq!(cache.stats().hits, 1);
        assert_eq!(hit[0..2], [0x12, 0x34]);
    }

    #[test]
    fn zero_ttl_is_never_cached() {
        let cache = DnsCache::new(64);
        let req = request("b.example", qtype::A);
        let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 0);
        cache.put(&req, &reply);
        assert!(cache.get(&req).is_none());
    }

    #[test]
    fn lru_evicts_least_recently_used_entry() {
        let cache = DnsCache::new(64);
        for i in 0..64 {
            let req = request(&format!("h{i}.example"), qtype::A);
            let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 60);
            cache.put(&req, &reply);
        }
        // Touch h0 so h1 becomes the least recently used slot.
        let h0 = request("h0.example", qtype::A);
        assert!(cache.get(&h0).is_some());

        let h64 = request("h64.example", qtype::A);
        cache.put(
            &h64,
            &proto::address_reply(&h64, qtype::A, &[1, 2, 3, 4], 60),
        );

        assert_eq!(cache.stats().size, 64);
        assert!(cache.get(&h0).is_some(), "touched entry stays resident");
        assert!(
            cache.get(&request("h1.example", qtype::A)).is_none(),
            "oldest untouched entry is evicted"
        );
    }

    #[test]
    fn disabled_cache_skips_storage() {
        let cache = DnsCache::new(64);
        cache.set_enabled(false);
        let req = request("off.example", qtype::A);
        let reply = proto::address_reply(&req, qtype::A, &[1, 2, 3, 4], 60);
        cache.put(&req, &reply);
        assert!(cache.get(&req).is_none());
        assert_eq!(cache.stats().size, 0);
    }
}
