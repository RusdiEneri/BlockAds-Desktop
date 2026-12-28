//! Local DNS rewrites: exact records, wildcard suffixes and CNAME chains with
//! loop detection. Local names never leak to the upstream resolver.

use std::collections::HashMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use super::proto::{self, qtype, rcode, Request};

const MAX_CNAME_HOPS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub domain: String,
    #[serde(rename = "type")]
    pub record_type: String,
    pub target: String,
    #[serde(default = "default_ttl")]
    pub ttl: u32,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_ttl() -> u32 {
    60
}

fn default_enabled() -> bool {
    true
}

impl Rule {
    pub fn canonical_domain(&self) -> String {
        crate::util::canonical_domain(&self.domain)
    }

    pub fn qtype(&self) -> u16 {
        super::cache::qtype_code(&self.record_type)
    }

    pub fn validate(&self) -> Result<(), String> {
        let domain = self.canonical_domain();
        let bare = domain.trim_start_matches("*.");
        if bare.is_empty() || bare.contains(' ') {
            return Err("Rewrite domain must be a hostname.".into());
        }
        match self.record_type.to_ascii_uppercase().as_str() {
            "A" | "AAAA" => {
                let ip: IpAddr = self
                    .target
                    .trim()
                    .parse()
                    .map_err(|_| format!("{} is not a valid IP address.", self.target))?;
                let matches_family = match ip {
                    IpAddr::V4(_) => self.record_type.eq_ignore_ascii_case("A"),
                    IpAddr::V6(_) => self.record_type.eq_ignore_ascii_case("AAAA"),
                };
                if !matches_family {
                    return Err("Record type does not match the address family.".into());
                }
            }
            "CNAME" => {
                let target = crate::util::canonical_domain(&self.target);
                if target.is_empty() {
                    return Err("CNAME target cannot be empty.".into());
                }
            }
            _ => return Err("Only A, AAAA and CNAME rewrites are supported.".into()),
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Rewriter {
    exact: HashMap<String, HashMap<u16, Rule>>,
    wildcards: Vec<(String, Rule)>,
}

impl Rewriter {
    pub fn build(rules: &[Rule]) -> Self {
        let mut rewriter = Rewriter::default();
        for rule in rules.iter().filter(|r| r.enabled) {
            if rule.validate().is_err() {
                continue;
            }
            let mut rule = rule.clone();
            if rule.ttl == 0 {
                rule.ttl = 60;
            }
            let domain = rule.canonical_domain();
            if let Some(suffix) = domain.strip_prefix("*.") {
                rewriter.wildcards.push((suffix.to_string(), rule));
            } else {
                rewriter
                    .exact
                    .entry(domain)
                    .or_default()
                    .insert(rule.qtype(), rule);
            }
        }
        // Most specific wildcard first.
        rewriter
            .wildcards
            .sort_by_key(|(suffix, _)| std::cmp::Reverse(suffix.matches('.').count() + 1));
        rewriter
    }

    pub fn len(&self) -> usize {
        self.exact.values().map(|m| m.len()).sum::<usize>() + self.wildcards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.wildcards.is_empty()
    }

    pub fn rewrite(&self, request: &Request) -> Option<Vec<u8>> {
        let name = crate::util::canonical_domain(&request.question.name);
        if name.is_empty() {
            return None;
        }
        let qtype_value = request.question.qtype;

        if let Some(records) = self.exact.get(&name) {
            if let Some(rule) = records.get(&qtype_value) {
                return self.answer(request, rule);
            }
            if let Some(rule) = records.get(&qtype::CNAME) {
                return self.cname_chain(request, rule);
            }
            // The name exists locally but not for this type: NODATA beats a leak.
            return Some(proto::nodata_reply(request));
        }

        for (suffix, rule) in &self.wildcards {
            if name == *suffix || name.ends_with(&format!(".{suffix}")) {
                if rule.qtype() == qtype_value {
                    return self.answer(request, rule);
                }
                if rule.qtype() == qtype::CNAME {
                    return self.cname_chain(request, rule);
                }
                return Some(proto::nodata_reply(request));
            }
        }
        None
    }

    fn answer(&self, request: &Request, rule: &Rule) -> Option<Vec<u8>> {
        let ttl = rule.ttl.max(1);
        match rule.qtype() {
            qtype::A => {
                let ip: IpAddr = rule.target.trim().parse().ok()?;
                let IpAddr::V4(v4) = ip else { return None };
                Some(proto::address_reply(request, qtype::A, &v4.octets(), ttl))
            }
            qtype::AAAA => {
                let ip: IpAddr = rule.target.trim().parse().ok()?;
                let IpAddr::V6(v6) = ip else { return None };
                Some(proto::address_reply(
                    request,
                    qtype::AAAA,
                    &v6.octets(),
                    ttl,
                ))
            }
            _ => Some(proto::nodata_reply(request)),
        }
    }

    fn cname_chain(&self, request: &Request, first: &Rule) -> Option<Vec<u8>> {
        let mut visited: Vec<String> = Vec::new();
        let mut current = first.clone();
        for _ in 0..MAX_CNAME_HOPS {
            let target = crate::util::canonical_domain(&current.target);
            let host = crate::util::canonical_domain(&request.question.name);
            if visited.contains(&target) || target == host {
                return Some(proto::error_reply(request, rcode::SERVFAIL));
            }
            visited.push(target.clone());
            let ttl = current.ttl.max(1);
            if let Some(records) = self.exact.get(&target) {
                if let Some(next) = records.get(&request.question.qtype) {
                    let trailing = match (request.question.qtype, next.target.parse::<IpAddr>()) {
                        (qtype::A, Ok(IpAddr::V4(v4))) => {
                            Some((qtype::A, v4.octets().to_vec(), next.ttl.max(1)))
                        }
                        (qtype::AAAA, Ok(IpAddr::V6(v6))) => {
                            Some((qtype::AAAA, v6.octets().to_vec(), next.ttl.max(1)))
                        }
                        _ => None,
                    };
                    return Some(proto::cname_reply(request, &target, trailing, ttl));
                }
                if let Some(chained) = records.get(&qtype::CNAME) {
                    current = chained.clone();
                    continue;
                }
            }
            return Some(proto::cname_reply(request, &target, None, ttl));
        }
        Some(proto::error_reply(request, rcode::SERVFAIL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dns::proto::encode_name;

    fn request(name: &str, qtype_value: u16) -> Request {
        let mut raw = Vec::new();
        raw.extend_from_slice(&1u16.to_be_bytes());
        raw.extend_from_slice(&0x0100u16.to_be_bytes());
        raw.extend_from_slice(&1u16.to_be_bytes());
        raw.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        raw.extend_from_slice(&encode_name(name));
        raw.extend_from_slice(&qtype_value.to_be_bytes());
        raw.extend_from_slice(&1u16.to_be_bytes());
        proto::parse_request(&raw).unwrap()
    }

    #[test]
    fn exact_address_and_nodata() {
        let rewriter = Rewriter::build(&[Rule {
            domain: "nas.home.arpa".into(),
            record_type: "A".into(),
            target: "192.168.1.10".into(),
            ttl: 30,
            enabled: true,
        }]);
        let hit = rewriter
            .rewrite(&request("nas.home.arpa", qtype::A))
            .unwrap();
        assert_eq!(u16::from_be_bytes([hit[6], hit[7]]), 1);
        let miss_type = rewriter
            .rewrite(&request("nas.home.arpa", qtype::AAAA))
            .unwrap();
        assert_eq!(u16::from_be_bytes([miss_type[6], miss_type[7]]), 0);
        assert!(rewriter
            .rewrite(&request("other.home.arpa", qtype::A))
            .is_none());
    }

    #[test]
    fn cname_chain_resolves_local_target() {
        let rewriter = Rewriter::build(&[
            Rule {
                domain: "memos.home.arpa".into(),
                record_type: "CNAME".into(),
                target: "nas.home.arpa".into(),
                ttl: 60,
                enabled: true,
            },
            Rule {
                domain: "nas.home.arpa".into(),
                record_type: "A".into(),
                target: "192.168.1.10".into(),
                ttl: 60,
                enabled: true,
            },
        ]);
        let reply = rewriter
            .rewrite(&request("memos.home.arpa", qtype::A))
            .unwrap();
        assert_eq!(u16::from_be_bytes([reply[6], reply[7]]), 2);
    }

    #[test]
    fn cname_loop_returns_servfail() {
        let rewriter = Rewriter::build(&[
            Rule {
                domain: "a.home".into(),
                record_type: "CNAME".into(),
                target: "b.home".into(),
                ttl: 60,
                enabled: true,
            },
            Rule {
                domain: "b.home".into(),
                record_type: "CNAME".into(),
                target: "a.home".into(),
                ttl: 60,
                enabled: true,
            },
        ]);
        let reply = rewriter.rewrite(&request("a.home", qtype::A)).unwrap();
        assert_eq!(reply[3] & 0x0F, rcode::SERVFAIL);
    }
}
