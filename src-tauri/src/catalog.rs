//! Curated filter catalog and SafeSearch providers.
//!
//! Both lists are hand-checked definitions rather than scraped data: a wrong
//! entry here becomes a wrong DNS answer on the user's machine.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub source_url: &'static str,
    pub format: &'static str,
    pub homepage: &'static str,
    pub maintainer: &'static str,
    pub license: &'static str,
}

pub const CATALOG: &[CatalogItem] = &[
    CatalogItem {
        id: "stevenblack",
        name: "StevenBlack Unified",
        description:
            "Ads, trackers and malware from one merged hosts file. The usual starting point.",
        category: "General",
        source_url: "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts",
        format: "hosts",
        homepage: "https://github.com/StevenBlack/hosts",
        maintainer: "Steven Black",
        license: "MIT",
    },
    CatalogItem {
        id: "adaway",
        name: "AdAway",
        description: "Mobile and desktop ad networks plus telemetry endpoints.",
        category: "Advertising",
        source_url: "https://adaway.org/hosts.txt",
        format: "hosts",
        homepage: "https://adaway.org/",
        maintainer: "AdAway Team",
        license: "CC BY 3.0",
    },
    CatalogItem {
        id: "oisd-small",
        name: "OISD Small",
        description: "Large but carefully curated list with a low false positive rate.",
        category: "General",
        source_url: "https://small.oisd.nl/",
        format: "adblock",
        homepage: "https://oisd.nl/",
        maintainer: "Stephan van Ruth",
        license: "Free for personal use",
    },
    CatalogItem {
        id: "urlhaus",
        name: "URLhaus (Malware Filter)",
        description: "Hostnames currently serving malware, mirrored from abuse.ch URLhaus.",
        category: "Security",
        source_url: "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-hosts.txt",
        format: "hosts",
        homepage: "https://gitlab.com/malware-filter/urlhaus-filter",
        maintainer: "abuse.ch / malware-filter",
        license: "CC0 / MIT",
    },
    CatalogItem {
        id: "dan-pollock",
        name: "Dan Pollock",
        description: "Long running hosts list aimed at advertising and shock sites.",
        category: "Advertising",
        source_url: "https://someonewhocares.org/hosts/hosts",
        format: "hosts",
        homepage: "https://someonewhocares.org/hosts/",
        maintainer: "Dan Pollock",
        license: "Free",
    },
    CatalogItem {
        id: "peter-lowe",
        name: "Peter Lowe Ad & Tracking",
        description: "Adservers and tracking domains with almost no collateral blocks.",
        category: "Tracking",
        source_url:
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&mimetype=plaintext",
        format: "hosts",
        homepage: "https://pgl.yoyo.org/adservers/",
        maintainer: "Peter Lowe",
        license: "Free for personal use",
    },
    CatalogItem {
        id: "adguard-dns",
        name: "AdGuard DNS Filter",
        description: "Comprehensive ad, tracker and mobile telemetry rules in Adblock DNS syntax.",
        category: "Advertising",
        source_url: "https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt",
        format: "adblock",
        homepage: "https://adguard.com/en/adguard-dns/overview.html",
        maintainer: "AdGuard",
        license: "GPLv3",
    },
    CatalogItem {
        id: "easyprivacy",
        name: "EasyPrivacy (Firebog)",
        description: "Tracker and analytics domains curated from EasyPrivacy for DNS blocking.",
        category: "Tracking",
        source_url: "https://v.firebog.net/hosts/Easyprivacy.txt",
        format: "domains",
        homepage: "https://easylist.to/",
        maintainer: "EasyList / Firebog",
        license: "GPLv3 / CC BY-SA 3.0",
    },
    CatalogItem {
        id: "hagezi-multi",
        name: "HaGeZi Multi Normal",
        description:
            "Balanced all-round ad, tracker, telemetry, and scam protection in Adblock syntax.",
        category: "General",
        source_url: "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/multi.txt",
        format: "adblock",
        homepage: "https://github.com/hagezi/dns-blocklists",
        maintainer: "HaGeZi",
        license: "GPLv3",
    },
    CatalogItem {
        id: "abpvn",
        name: "ABPVN",
        description:
            "Regional advertising and tracker filter list maintained for Vietnamese sites.",
        category: "Regional",
        source_url: "https://abpvn.com/android/abpvn.txt",
        format: "hosts",
        homepage: "https://abpvn.com/",
        maintainer: "ABPVN",
        license: "Free",
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeSearchProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub domains: &'static [&'static str],
    pub target: &'static str,
    pub doc_url: &'static str,
    pub supported: bool,
    pub warning: &'static str,
}

pub const SAFESEARCH_PROVIDERS: &[SafeSearchProvider] = &[
    SafeSearchProvider {
        id: "google",
        name: "Google Search",
        domains: &[
            "www.google.com",
            "www.google.co.uk",
            "www.google.ca",
            "www.google.de",
            "www.google.fr",
            "www.google.co.jp",
            "www.google.com.au",
            "www.google.co.id",
            "www.google.co.in",
            "www.google.es",
            "www.google.it",
            "www.google.nl",
            "www.google.pl",
        ],
        target: "forcesafesearch.google.com",
        doc_url: "https://support.google.com/websearch/answer/186669",
        supported: true,
        warning: "",
    },
    SafeSearchProvider {
        id: "bing",
        name: "Microsoft Bing",
        domains: &["www.bing.com", "edgeservices.bing.com"],
        target: "strict.bing.com",
        doc_url: "https://support.microsoft.com/en-us/bing/blocking-explicit-content-with-safesearch",
        supported: true,
        warning: "",
    },
    SafeSearchProvider {
        id: "duckduckgo",
        name: "DuckDuckGo",
        domains: &["duckduckgo.com", "www.duckduckgo.com"],
        target: "safe.duckduckgo.com",
        doc_url: "https://duckduckgo.com/duckduckgo-help-pages/features/safe-search",
        supported: true,
        warning: "",
    },
    SafeSearchProvider {
        id: "youtube",
        name: "YouTube Restricted",
        domains: &[
            "www.youtube.com",
            "m.youtube.com",
            "youtubei.googleapis.com",
            "youtube.googleapis.com",
            "www.youtube-nocookie.com",
        ],
        target: "restrict.youtube.com",
        doc_url: "https://support.google.com/a/answer/6214622",
        supported: true,
        warning: "",
    },
    SafeSearchProvider {
        id: "yandex",
        name: "Yandex",
        domains: &["yandex.ru", "www.yandex.ru", "yandex.com", "www.yandex.com"],
        target: "",
        doc_url: "https://yandex.com/support/search/settings/family-search.html",
        supported: false,
        warning: "Yandex Family Search needs its own resolvers (77.88.8.7 / 77.88.8.3). A CNAME rewrite to family.yandex.ru is not supported by Yandex, so BlockAds leaves it off.",
    },
];

pub fn providers_to_rules(enabled: &[String]) -> Vec<crate::dns::rewrite::Rule> {
    let mut rules = Vec::new();
    for provider in SAFESEARCH_PROVIDERS {
        if !provider.supported || !enabled.iter().any(|id| id == provider.id) {
            continue;
        }
        for domain in provider.domains {
            rules.push(crate::dns::rewrite::Rule {
                domain: (*domain).to_string(),
                record_type: "CNAME".into(),
                target: provider.target.to_string(),
                ttl: 60,
                enabled: true,
            });
        }
    }
    rules
}

/// Metadata pulled from a filter list header before it is subscribed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub source_url: String,
    pub normalized_url: String,
    pub detected_name: String,
    pub description: String,
    pub homepage: String,
    pub format: String,
    pub rule_count: usize,
    pub is_already_subscribed: bool,
    pub existing_subscription: String,
}

pub fn sanitize(text: &str, limit: usize) -> String {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > limit {
        trimmed.chars().take(limit).collect()
    } else {
        trimmed.to_string()
    }
}

pub fn extract_preview(source_url: &str, body: &str) -> Preview {
    let parsed = url::Url::parse(source_url).ok();
    let mut name = String::new();
    let mut description = String::new();
    let mut homepage = String::new();
    for line in body.lines().take(400) {
        let trimmed = line.trim();
        if let Some(title) = trimmed
            .strip_prefix("! Title:")
            .or_else(|| trimmed.strip_prefix("! Name:"))
        {
            if name.is_empty() {
                name = sanitize(title, 80);
            }
        } else if let Some(desc) = trimmed.strip_prefix("! Description:") {
            if description.is_empty() {
                description = sanitize(desc, 220);
            }
        } else if let Some(site) = trimmed
            .strip_prefix("! Homepage:")
            .or_else(|| trimmed.strip_prefix("! Home:"))
        {
            if homepage.is_empty() {
                homepage = sanitize(site, 160);
            }
        }
    }
    if name.is_empty() {
        name = parsed
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or("Custom filter")
            .to_string();
    }
    let parsed_list =
        crate::filter::parse_filter_list(std::io::Cursor::new(body), crate::filter::Format::Auto);
    let format = detect_format_from_rules(&parsed_list.rules, body);
    Preview {
        source_url: source_url.to_string(),
        normalized_url: normalize_url(source_url),
        detected_name: name,
        description,
        homepage,
        format: format.to_string(),
        rule_count: parsed_list.rules.len(),
        is_already_subscribed: false,
        existing_subscription: String::new(),
    }
}

pub fn detect_format_from_rules(
    rules: &[crate::filter::ParsedRule],
    raw_body: &str,
) -> &'static str {
    let mut adblock = 0usize;
    let mut hosts = 0usize;
    let mut plain = 0usize;
    for rule in rules {
        match rule.source {
            "adblock" => adblock += 1,
            "hosts" => hosts += 1,
            "plain" => plain += 1,
            _ => {}
        }
    }
    if adblock == 0 && hosts == 0 && plain == 0 {
        let mut lines = raw_body.lines().take(200);
        if lines.any(|l| {
            let t = l.trim_start();
            t.starts_with("[Adblock") || t.starts_with("||") || t.starts_with("@@||")
        }) {
            return "adblock";
        }
        return "auto";
    }
    let total = adblock + hosts + plain;
    if adblock * 2 >= total {
        "adblock"
    } else if hosts * 2 >= total {
        "hosts"
    } else if plain * 2 >= total {
        "domains"
    } else {
        "auto"
    }
}

/// Lowercase scheme and host, drop fragments and default ports so the same
/// list cannot be subscribed twice through URL cosmetics.
pub fn normalize_url(raw: &str) -> String {
    let Ok(mut url) = url::Url::parse(raw.trim()) else {
        return raw.trim().to_string();
    };
    url.set_fragment(None);
    let default_port = (url.scheme() == "https" && url.port() == Some(443))
        || (url.scheme() == "http" && url.port() == Some(80));
    if default_port {
        let _ = url.set_port(None);
    }
    let mut out = url.to_string();
    if url.path().is_empty() {
        out.push('/');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_equivalent_urls() {
        assert_eq!(
            normalize_url("HTTPS://Example.com:443/hosts#frag"),
            "https://example.com/hosts"
        );
    }

    #[test]
    fn extracts_header_metadata() {
        let body = "! Title: My List\n! Description: Blocks stuff\n0.0.0.0 ads.example.com\n";
        let preview = extract_preview("https://example.com/hosts.txt", body);
        assert_eq!(preview.detected_name, "My List");
        assert_eq!(preview.rule_count, 1);
        assert_eq!(preview.format, "hosts");
    }

    #[test]
    fn detects_adblock_and_127_hosts_formats() {
        let adblock =
            "[Adblock Plus]\n! Title: HaGeZi Test\n||telemetry.example.com^\n||ads.example.org^\n";
        let p_ab = extract_preview("https://cdn.example/ultimate.txt", adblock);
        assert_eq!(p_ab.format, "adblock");
        assert_eq!(p_ab.rule_count, 2);

        let hosts_127 = "127.0.0.1 tracker.example.com\n127.0.0.1 ads.example.net\n";
        let p_h = extract_preview("https://example.com/hosts", hosts_127);
        assert_eq!(p_h.format, "hosts");
        assert_eq!(p_h.rule_count, 2);

        let domains = "ads.example.com\ntracker.example.org\n";
        let p_d = extract_preview("https://example.com/domains.txt", domains);
        assert_eq!(p_d.format, "domains");
        assert_eq!(p_d.rule_count, 2);
    }

    #[test]
    fn unsupported_provider_produces_no_rules() {
        assert!(providers_to_rules(&["yandex".to_string()]).is_empty());
        assert!(!providers_to_rules(&["google".to_string()]).is_empty());
    }
}
