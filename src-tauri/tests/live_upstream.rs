//! Live upstream check. Ignored by default because it needs network access:
//!   cargo test --test live_upstream -- --ignored --nocapture

use blockads_desktop::dns::proto::{self, encode_name, qtype};
use blockads_desktop::upstream::DoHResolver;

fn build_query(name: &str) -> Vec<u8> {
    let mut query = Vec::new();
    query.extend_from_slice(&0x1234u16.to_be_bytes());
    query.extend_from_slice(&0x0100u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    query.extend_from_slice(&encode_name(name));
    query.extend_from_slice(&qtype::A.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query
}

#[test]
#[ignore]
fn resolves_through_encrypted_upstream() {
    let resolver = DoHResolver::new(
        "https://dns.caliph.dev/dns-query",
        "1.1.1.1",
        std::time::Duration::from_secs(15),
    )
    .expect("resolver");

    let (reply, rcode) = resolver
        .resolve(&build_query("example.com"))
        .expect("doh query");
    let parsed = proto::parse_request(&reply).expect("reply parses");
    println!(
        "rcode={rcode} answers={} latency={}ms",
        parsed.header.ancount,
        resolver.latency_ms()
    );
    assert_eq!(rcode, proto::rcode::NOERROR);
    assert!(parsed.header.ancount >= 1);
}

#[test]
#[ignore]
fn plaintext_http_endpoint_is_rejected() {
    let outcome = DoHResolver::new(
        "http://dns.example.com/dns-query",
        "1.1.1.1",
        std::time::Duration::from_secs(5),
    );
    assert!(outcome.is_err(), "http endpoints must never be accepted");
}
