//! Filter list parsing and the reversed-label domain index.
//!
//! A query is blocked when the longest label-suffix match in the index says
//! BLOCK. Allow rules at the same depth win over block rules, which is the
//! behaviour the previous Go engine relied on and the one written into the
//! architecture document.

use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::sync::Arc;

use crate::util::canonical_domain;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Allow,
    Block,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Allow => "ALLOW",
            Action::Block => "BLOCK",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Auto,
    Hosts,
    Plain,
    Adblock,
}

impl Format {
    pub fn parse(raw: &str) -> Format {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hosts" => Format::Hosts,
            "plain" | "domains" => Format::Plain,
            "adblock" => Format::Adblock,
            _ => Format::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedRule {
    pub domain: String,
    pub action: Action,
    pub source: &'static str,
    pub line: usize,
    pub enabled: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ParseStats {
    pub total_lines: usize,
    pub accepted: usize,
    pub duplicates: usize,
    pub skipped: usize,
    pub warnings: usize,
}

#[derive(Debug, Clone)]
pub struct ParseWarning {
    pub line: usize,
    pub content: String,
    pub reason: String,
}

#[derive(Debug, Default, Clone)]
pub struct ParseResult {
    pub rules: Vec<ParsedRule>,
    pub warnings: Vec<ParseWarning>,
    pub stats: ParseStats,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchResult {
    pub action: Option<Action>,
    pub matched_domain: String,
    pub source: String,
}

impl MatchResult {
    fn pass() -> Self {
        Self {
            action: None,
            matched_domain: String::new(),
            source: String::new(),
        }
    }

    pub fn is_block(&self) -> bool {
        self.action == Some(Action::Block)
    }
}

/// Node in the reversed-label trie. Cheap to build, cheap to walk, and
/// immutable once published behind an `Arc`, so readers never lock.
#[derive(Default)]
struct Node {
    children: HashMap<String, Node>,
    allow: Option<(String, String)>,
    block: Option<(String, String)>,
}

impl Node {
    fn verdict(&self) -> Option<(Action, &str, &str)> {
        // Same-depth tie break: allow wins.
        if let Some((domain, source)) = &self.allow {
            return Some((Action::Allow, domain, source));
        }
        if let Some((domain, source)) = &self.block {
            return Some((Action::Block, domain, source));
        }
        None
    }
}

#[derive(Default)]
pub struct Matcher {
    root: Node,
    rule_count: usize,
    domain_count: usize,
}

impl Matcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn rule_count(&self) -> usize {
        self.rule_count
    }

    /// Unique domains actually inserted, the number the UI reports as
    /// "covered domains" for the active index.
    pub fn domain_count(&self) -> usize {
        self.domain_count
    }

    pub fn insert(&mut self, domain: &str, action: Action, source: &str) {
        let canonical = canonical_domain(domain);
        if canonical.is_empty() {
            return;
        }
        let mut node = &mut self.root;
        for label in canonical.split('.').rev() {
            node = node.children.entry(label.to_string()).or_default();
        }
        let entry = (canonical, source.to_string());
        match action {
            Action::Allow => node.allow = Some(entry),
            Action::Block => node.block = Some(entry),
        }
        self.rule_count += 1;
    }

    pub fn from_rules<'a, I>(rules: I) -> Arc<Self>
    where
        I: IntoIterator<Item = (&'a str, Action, &'a str)>,
    {
        let mut matcher = Matcher::new();
        let mut seen: HashSet<(String, bool)> = HashSet::new();
        for (domain, action, source) in rules {
            let canonical = canonical_domain(domain);
            if canonical.is_empty() {
                continue;
            }
            let is_allow = action == Action::Allow;
            if seen.insert((canonical.clone(), is_allow)) {
                matcher.insert(&canonical, action, source);
            }
        }
        matcher.domain_count = seen.len();
        Arc::new(matcher)
    }

    pub fn match_domain(&self, domain: &str) -> MatchResult {
        let canonical = canonical_domain(domain);
        if canonical.is_empty() {
            return MatchResult::pass();
        }
        let labels: Vec<&str> = canonical.split('.').collect();
        let mut node = &self.root;
        let mut best: Option<(Action, String, String)> = None;
        for label in labels.iter().rev() {
            match node.children.get(*label) {
                Some(child) => node = child,
                None => break,
            }
            if let Some((action, domain, source)) = node.verdict() {
                best = Some((action, domain.to_string(), source.to_string()));
            }
        }
        match best {
            Some((action, matched_domain, source)) => MatchResult {
                action: Some(action),
                matched_domain,
                source,
            },
            None => MatchResult::pass(),
        }
    }
}

fn is_ignored_host(raw: &str) -> bool {
    matches!(
        raw,
        "localhost"
            | "localhost.localdomain"
            | "local"
            | "broadcasthost"
            | "ip6-localhost"
            | "ip6-loopback"
            | "0.0.0.0"
            | "127.0.0.1"
            | "::1"
            | "fe80::1"
    ) || raw.parse::<std::net::IpAddr>().is_ok()
}

fn syntactically_valid(domain: &str) -> std::result::Result<(), String> {
    if domain.is_empty() {
        return Err("empty domain".into());
    }
    if domain.len() > 253 {
        return Err("domain exceeds 253 characters".into());
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return Err("single-label domain without TLD".into());
    }
    for label in labels {
        if label.is_empty() {
            return Err("empty label in domain".into());
        }
        if label.len() > 63 {
            return Err("domain label exceeds 63 characters".into());
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("invalid characters in domain label".into());
        }
    }
    Ok(())
}

fn parse_adblock_line(raw: &str) -> (Option<(String, Action)>, Option<String>) {
    let s = raw.trim();
    if s.is_empty() {
        return (None, None);
    }
    if s.contains("##") || s.contains("#?#") || s.contains("#@#") || s.contains("$$") {
        return (None, None);
    }
    let (body, action) = if let Some(rest) = s.strip_prefix("@@||") {
        (rest, Action::Allow)
    } else if let Some(rest) = s.strip_prefix("@@") {
        (rest, Action::Allow)
    } else if let Some(rest) = s.strip_prefix("||") {
        (rest, Action::Block)
    } else {
        (s, Action::Block)
    };
    let body = match body.find('$') {
        Some(idx) => {
            if body[idx..].contains("badfilter") {
                return (None, None);
            }
            &body[..idx]
        }
        None => body,
    };
    let body = match body.find('^') {
        Some(idx) => {
            if idx + 1 < body.len() {
                return (None, None);
            }
            &body[..idx]
        }
        None => body,
    };
    if body.contains('/') || body.contains('*') || body.contains("://") {
        return (None, None);
    }
    let cleaned = canonical_domain(body);
    if cleaned.is_empty() || is_ignored_host(&cleaned) {
        return (None, None);
    }
    match syntactically_valid(&cleaned) {
        Ok(()) => (Some((cleaned, action)), None),
        Err(reason) => (None, Some(reason)),
    }
}

/// Parse a filter list. Accepts hosts, plain domain lists and DNS-relevant
/// Adblock syntax (`||domain^`). Cosmetic and path rules are skipped, never
/// silently turned into something that could block a whole TLD.
pub fn parse_filter_list<R: BufRead>(reader: R, format: Format) -> ParseResult {
    let mut result = ParseResult::default();
    let mut seen: HashSet<(String, Action)> = HashSet::new();

    for (line_idx, line) in reader.lines().enumerate() {
        let line_num = line_idx + 1;
        let Ok(raw_line) = line else { continue };
        result.stats.total_lines += 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            result.stats.skipped += 1;
            continue;
        }
        if trimmed.starts_with("##") || trimmed.starts_with("#?#") || trimmed.starts_with("#@#") {
            result.stats.skipped += 1;
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with('!') || trimmed.starts_with('[') {
            result.stats.skipped += 1;
            continue;
        }

        // Inline comment: "0.0.0.0 ads.example # tracker"
        let mut payload = trimmed;
        if let Some(idx) = payload.find(['#', '!']) {
            if idx > 0 && payload.as_bytes()[idx - 1] == b' ' {
                payload = payload[..idx].trim();
            }
        }
        if payload.is_empty() {
            result.stats.skipped += 1;
            continue;
        }

        let fields: Vec<&str> = payload.split_whitespace().collect();
        let mut active = format;
        if active == Format::Auto {
            let first = fields[0];
            active = if first.parse::<std::net::Ipv4Addr>().is_ok()
                || first.parse::<std::net::Ipv6Addr>().is_ok()
            {
                Format::Hosts
            } else if payload.starts_with("||")
                || payload.starts_with("@@")
                || payload.contains('^')
            {
                Format::Adblock
            } else {
                Format::Plain
            };
        }

        let mut accept = |domain: String, action: Action, source: &'static str| {
            if !seen.insert((domain.clone(), action)) {
                result.stats.duplicates += 1;
                return;
            }
            result.rules.push(ParsedRule {
                domain,
                action,
                source,
                line: line_num,
                enabled: true,
            });
            result.stats.accepted += 1;
        };

        match active {
            Format::Hosts => {
                if fields.len() < 2 {
                    if fields[0].parse::<std::net::IpAddr>().is_ok() {
                        result.stats.skipped += 1;
                    } else {
                        result.stats.warnings += 1;
                        result.warnings.push(ParseWarning {
                            line: line_num,
                            content: raw_line.clone(),
                            reason: "hosts line missing domain target".into(),
                        });
                    }
                    continue;
                }
                if fields[0].parse::<std::net::IpAddr>().is_err() {
                    result.stats.warnings += 1;
                    result.warnings.push(ParseWarning {
                        line: line_num,
                        content: raw_line.clone(),
                        reason: "invalid IP address in hosts line".into(),
                    });
                    continue;
                }
                for field in &fields[1..] {
                    let cleaned = canonical_domain(field);
                    if is_ignored_host(&cleaned) {
                        result.stats.skipped += 1;
                        continue;
                    }
                    match syntactically_valid(&cleaned) {
                        Ok(()) => accept(cleaned, Action::Block, "hosts"),
                        Err(reason) => {
                            result.stats.warnings += 1;
                            result.warnings.push(ParseWarning {
                                line: line_num,
                                content: (*field).to_string(),
                                reason,
                            });
                        }
                    }
                }
            }
            Format::Adblock => match parse_adblock_line(payload) {
                (Some((domain, action)), _) => accept(domain, action, "adblock"),
                (None, Some(reason)) => {
                    result.stats.warnings += 1;
                    result.warnings.push(ParseWarning {
                        line: line_num,
                        content: raw_line.clone(),
                        reason,
                    });
                }
                (None, None) => result.stats.skipped += 1,
            },
            _ => {
                if fields.len() > 1 {
                    result.stats.warnings += 1;
                    result.warnings.push(ParseWarning {
                        line: line_num,
                        content: raw_line.clone(),
                        reason: "multiple tokens on plain domain line".into(),
                    });
                    continue;
                }
                let cleaned = canonical_domain(fields[0]);
                if is_ignored_host(&cleaned) {
                    result.stats.skipped += 1;
                    continue;
                }
                match syntactically_valid(&cleaned) {
                    Ok(()) => accept(cleaned, Action::Block, "plain"),
                    Err(reason) => {
                        result.stats.warnings += 1;
                        result.warnings.push(ParseWarning {
                            line: line_num,
                            content: raw_line.clone(),
                            reason,
                        });
                    }
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> ParseResult {
        parse_filter_list(std::io::Cursor::new(text), Format::Auto)
    }

    #[test]
    fn hosts_and_plain_entries_are_collected() {
        let out = parse("0.0.0.0 ads.example.com\n127.0.0.1 localhost\n\ntracker.net\n");
        let domains: Vec<_> = out.rules.iter().map(|r| r.domain.as_str()).collect();
        assert_eq!(domains, vec!["ads.example.com", "tracker.net"]);
    }

    #[test]
    fn deepest_match_wins_and_allow_beats_block_at_same_depth() {
        let matcher = Matcher::from_rules([
            ("example.com", Action::Block, "list"),
            ("safe.example.com", Action::Allow, "custom"),
            ("deep.safe.example.com", Action::Block, "list"),
        ]);
        assert_eq!(
            matcher.match_domain("www.example.com").action,
            Some(Action::Block)
        );
        assert_eq!(
            matcher.match_domain("safe.example.com").action,
            Some(Action::Allow)
        );
        assert_eq!(
            matcher.match_domain("deep.safe.example.com").action,
            Some(Action::Block)
        );
        assert_eq!(matcher.match_domain("example.com.evil.org").action, None);
    }

    #[test]
    fn adblock_domain_anchors_work_and_paths_are_skipped() {
        let out = parse("||ads.example.com^\n||example.org^/banner.js\n@@||ok.example.com^\n");
        assert_eq!(out.rules.len(), 2);
        assert_eq!(out.rules[0].action, Action::Block);
        assert_eq!(out.rules[1].action, Action::Allow);
    }
}
