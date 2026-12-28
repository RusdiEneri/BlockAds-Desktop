//! Filter list parsing and the reversed-label domain index.
//!
//! Longest label-suffix match wins. At equal depth, custom rules override
//! subscription rules, and allow beats block within the same priority tier.

use std::borrow::Cow;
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

#[derive(Clone, Copy)]
struct RuleRef {
    source_id: u32,
    is_custom: bool,
}

/// Compact node storing only interned source indices instead of duplicating
/// domain and source strings across hundreds of thousands of entries.
#[derive(Default)]
struct Node {
    children: HashMap<Box<str>, Node>,
    allow: Option<RuleRef>,
    block: Option<RuleRef>,
}

impl Node {
    fn verdict(&self) -> Option<(Action, u32)> {
        match (self.allow, self.block) {
            (Some(allow), Some(block)) => {
                if block.is_custom && !allow.is_custom {
                    Some((Action::Block, block.source_id))
                } else {
                    Some((Action::Allow, allow.source_id))
                }
            }
            (Some(allow), None) => Some((Action::Allow, allow.source_id)),
            (None, Some(block)) => Some((Action::Block, block.source_id)),
            (None, None) => None,
        }
    }
}

#[derive(Default)]
pub struct Matcher {
    root: Node,
    sources: Vec<Box<str>>,
    source_ids: HashMap<Box<str>, u32>,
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

    pub fn domain_count(&self) -> usize {
        self.domain_count
    }

    fn intern_source(&mut self, source: &str) -> u32 {
        if let Some(&id) = self.source_ids.get(source) {
            return id;
        }
        let id = self.sources.len() as u32;
        let boxed: Box<str> = source.into();
        self.sources.push(boxed.clone());
        self.source_ids.insert(boxed, id);
        id
    }

    fn insert_canonical(&mut self, canonical: &str, action: Action, source: &str) -> bool {
        if canonical.is_empty() {
            return false;
        }
        let source_id = self.intern_source(source);
        let is_custom = source == "custom";
        let rule_ref = RuleRef {
            source_id,
            is_custom,
        };
        let mut node = &mut self.root;
        for label in canonical.rsplit('.') {
            if !node.children.contains_key(label) {
                node.children.insert(label.into(), Node::default());
            }
            node = node.children.get_mut(label).expect("child node inserted");
        }
        let slot = match action {
            Action::Allow => &mut node.allow,
            Action::Block => &mut node.block,
        };
        match slot {
            Some(existing) if existing.is_custom && !is_custom => false,
            Some(_) => false,
            None => {
                *slot = Some(rule_ref);
                self.rule_count += 1;
                true
            }
        }
    }

    pub fn insert(&mut self, domain: &str, action: Action, source: &str) {
        let canonical = canonical_domain(domain);
        if self.insert_canonical(&canonical, action, source) {
            self.domain_count += 1;
        }
    }

    pub fn from_rules<'a, I>(rules: I) -> Arc<Self>
    where
        I: IntoIterator<Item = (&'a str, Action, &'a str)>,
    {
        let mut matcher = Matcher::new();
        for (domain, action, source) in rules {
            let trimmed = domain.trim().trim_end_matches('.');
            if trimmed.is_empty() {
                continue;
            }
            let canonical: Cow<'_, str> = if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
                Cow::Owned(trimmed.to_ascii_lowercase())
            } else {
                Cow::Borrowed(trimmed)
            };
            if matcher.insert_canonical(&canonical, action, source) {
                matcher.domain_count += 1;
            }
        }
        Arc::new(matcher)
    }

    pub fn match_domain(&self, domain: &str) -> MatchResult {
        let trimmed = domain.trim().trim_end_matches('.');
        if trimmed.is_empty() {
            return MatchResult::pass();
        }
        let canonical: Cow<'_, str> = if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(trimmed.to_ascii_lowercase())
        } else {
            Cow::Borrowed(trimmed)
        };
        let mut node = &self.root;
        let mut best: Option<(Action, usize, u32)> = None;
        let mut suffix_start = canonical.len();
        for label in canonical.rsplit('.') {
            suffix_start = suffix_start.saturating_sub(label.len());
            match node.children.get(label) {
                Some(child) => node = child,
                None => break,
            }
            if let Some((action, source_id)) = node.verdict() {
                best = Some((action, suffix_start, source_id));
            }
            suffix_start = suffix_start.saturating_sub(1);
        }
        match best {
            Some((action, start, source_id)) => MatchResult {
                action: Some(action),
                matched_domain: canonical[start..].to_string(),
                source: self.sources[source_id as usize].to_string(),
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
    let mut label_count = 0usize;
    for label in domain.split('.') {
        label_count += 1;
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
    if label_count < 2 {
        return Err("single-label domain without TLD".into());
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

        // Inline comment preceded by whitespace: "0.0.0.0 ads.example # tracker"
        let mut payload = trimmed;
        if let Some(idx) = payload.find(['#', '!']) {
            if idx > 0 && payload.as_bytes()[idx - 1].is_ascii_whitespace() {
                payload = payload[..idx].trim();
            }
        }
        if payload.is_empty() {
            result.stats.skipped += 1;
            continue;
        }

        let mut tokens = payload.split_whitespace();
        let Some(first) = tokens.next() else {
            result.stats.skipped += 1;
            continue;
        };
        let active = if format == Format::Auto {
            if first.parse::<std::net::Ipv4Addr>().is_ok()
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
            }
        } else {
            format
        };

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
                if first.parse::<std::net::IpAddr>().is_err() {
                    result.stats.warnings += 1;
                    result.warnings.push(ParseWarning {
                        line: line_num,
                        content: raw_line.clone(),
                        reason: "invalid IP address in hosts line".into(),
                    });
                    continue;
                }
                let mut saw_target = false;
                for field in tokens {
                    saw_target = true;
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
                                content: field.to_string(),
                                reason,
                            });
                        }
                    }
                }
                if !saw_target {
                    result.stats.skipped += 1;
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
                if tokens.next().is_some() {
                    result.stats.warnings += 1;
                    result.warnings.push(ParseWarning {
                        line: line_num,
                        content: raw_line.clone(),
                        reason: "multiple tokens on plain domain line".into(),
                    });
                    continue;
                }
                let cleaned = canonical_domain(first);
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
        let out = parse("0.0.0.0 ads.example.com\t# inline\n127.0.0.1 localhost\n\ntracker.net\n");
        let domains: Vec<_> = out.rules.iter().map(|r| r.domain.as_str()).collect();
        assert_eq!(domains, vec!["ads.example.com", "tracker.net"]);
    }

    #[test]
    fn deepest_match_wins_and_allow_beats_block_at_same_depth() {
        let matcher = Matcher::from_rules([
            ("example.com", Action::Block, "list"),
            ("safe.example.com", Action::Allow, "list"),
            ("deep.safe.example.com", Action::Block, "list"),
        ]);
        let hit = matcher.match_domain("www.example.com");
        assert_eq!(hit.action, Some(Action::Block));
        assert_eq!(hit.matched_domain, "example.com");
        assert_eq!(hit.source, "list");

        let allow = matcher.match_domain("SAFE.example.com.");
        assert_eq!(allow.action, Some(Action::Allow));
        assert_eq!(allow.matched_domain, "safe.example.com");

        assert_eq!(
            matcher.match_domain("deep.safe.example.com").action,
            Some(Action::Block)
        );
        assert_eq!(matcher.match_domain("example.com.evil.org").action, None);
    }

    #[test]
    fn custom_block_overrides_subscription_allow_at_same_depth() {
        let matcher = Matcher::from_rules([
            ("override.example.com", Action::Block, "custom"),
            ("override.example.com", Action::Allow, "adblock-list"),
        ]);
        let hit = matcher.match_domain("override.example.com");
        assert_eq!(hit.action, Some(Action::Block));
        assert_eq!(hit.source, "custom");
    }

    #[test]
    fn adblock_domain_anchors_work_and_paths_are_skipped() {
        let out = parse("||ads.example.com^\n||example.org^/banner.js\n@@||ok.example.com^\n");
        assert_eq!(out.rules.len(), 2);
        assert_eq!(out.rules[0].action, Action::Block);
        assert_eq!(out.rules[1].action, Action::Allow);
    }
}
