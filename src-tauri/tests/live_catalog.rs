//! Network-dependent test verifying every curated catalog list and HaGeZi Ultimate
//! download cleanly, auto-detect format, parse > 0 rules, and match blocked domains.
//! Run with: `cargo test --test live_catalog -- --ignored --nocapture`.

use std::time::Duration;

use blockads_desktop::catalog::{self, CATALOG};
use blockads_desktop::filter::{parse_filter_list, Action, Format, Matcher};
use blockads_desktop::upstream::{fetch_https_limited, FetchOutcome};

fn check_url(label: &str, url: &str, expected_format: &str) {
    let outcome = fetch_https_limited(url, None, None, Duration::from_secs(30))
        .unwrap_or_else(|e| panic!("{label} download failed: {e}"));
    let FetchOutcome::Body { body, .. } = outcome else {
        panic!("{label} returned NotModified");
    };
    let preview = catalog::extract_preview(url, &body);
    assert_eq!(
        preview.format, expected_format,
        "{label}: expected format {expected_format}, got {}",
        preview.format
    );
    let parsed = parse_filter_list(std::io::Cursor::new(&body), Format::parse(&preview.format));
    assert!(!parsed.rules.is_empty(), "{label}: parsed 0 rules");
    let first_block = parsed
        .rules
        .iter()
        .find(|r| r.action == Action::Block)
        .unwrap_or_else(|| panic!("{label}: no block rules found"));
    let matcher = Matcher::from_rules(
        parsed
            .rules
            .iter()
            .map(|r| (r.domain.as_str(), r.action, label)),
    );
    let sample = format!("sub.{}", first_block.domain);
    let hit = matcher.match_domain(&sample);
    assert!(
        hit.is_block(),
        "{label}: expected {sample} to be blocked by {}, got {:?}",
        first_block.domain,
        hit
    );
    println!(
        "OK {label}: format={} bytes={} rules={} sample_hit={}",
        preview.format,
        body.len(),
        parsed.rules.len(),
        first_block.domain
    );
}

#[test]
#[ignore]
fn all_catalog_lists_and_hagezi_ultimate_work_end_to_end() {
    for item in CATALOG {
        check_url(item.id, item.source_url, item.format);
    }
    check_url(
        "hagezi-ultimate",
        "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/ultimate.txt",
        "adblock",
    );
}
