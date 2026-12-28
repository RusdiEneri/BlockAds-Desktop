//! End to end check over a real UDP socket: bind the listener, send wire
//! format queries, and assert the bytes that come back.

use std::io::Read;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::Duration;

use blockads_desktop::dns::proto::{self, encode_name, qtype, rcode};
use blockads_desktop::dns::rewrite::{Rewriter, Rule};
use blockads_desktop::dns::server::Listener;
use blockads_desktop::dns::Resolver;
use blockads_desktop::filter::{Action, Matcher};

fn build_query(name: &str, value: u16) -> Vec<u8> {
    let mut query = Vec::new();
    query.extend_from_slice(&0xABCDu16.to_be_bytes());
    query.extend_from_slice(&0x0100u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    query.extend_from_slice(&encode_name(name));
    query.extend_from_slice(&value.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());
    query
}

fn ask(port: u16, query: &[u8]) -> Vec<u8> {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("client socket");
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    socket
        .send_to(query, ("127.0.0.1", port))
        .expect("send query");
    let mut buf = [0u8; 4096];
    let (len, _) = socket.recv_from(&mut buf).expect("receive reply");
    buf[..len].to_vec()
}

#[test]
fn blocked_rewritten_and_unresolvable_queries() {
    let resolver = Arc::new(Resolver::new(256));
    resolver.set_matcher(Matcher::from_rules([
        ("ads.example.com", Action::Block, "test-list"),
        ("safe.example.com", Action::Allow, "custom"),
    ]));
    resolver.set_rewriter(Arc::new(Rewriter::build(&[Rule {
        domain: "nas.home.arpa".to_string(),
        record_type: "A".to_string(),
        target: "192.168.1.10".to_string(),
        ttl: 60,
        enabled: true,
    }])));

    let listener = Listener::bind(Arc::clone(&resolver), false, 0).expect("bind loopback");
    let port = listener.port();

    // 1. Blocked domain answers 0.0.0.0 with the client's transaction id.
    let reply = ask(port, &build_query("double.ads.example.com", qtype::A));
    let parsed = proto::parse_request(&reply).expect("reply parses");
    assert_eq!(parsed.header.id, 0xABCD);
    assert_eq!(parsed.header.rcode(), rcode::NOERROR);
    assert_eq!(parsed.header.ancount, 1);
    assert_eq!(&reply[reply.len() - 4..], &[0, 0, 0, 0]);

    // 2. Local rewrite wins and returns the configured address.
    let reply = ask(port, &build_query("nas.home.arpa", qtype::A));
    let parsed = proto::parse_request(&reply).expect("reply parses");
    assert_eq!(parsed.header.ancount, 1);
    assert_eq!(&reply[reply.len() - 4..], &[192, 168, 1, 10]);

    // 3. Allowed domain with no upstream: SERVFAIL, never a plaintext lookup.
    let reply = ask(port, &build_query("safe.example.com", qtype::A));
    let parsed = proto::parse_request(&reply).expect("reply parses");
    assert_eq!(parsed.header.rcode(), rcode::SERVFAIL);
}

#[test]
fn tcp_listener_answers_framed_queries() {
    use std::io::Write;
    use std::net::TcpStream;

    let resolver = Arc::new(Resolver::new(64));
    resolver.set_matcher(Matcher::from_rules([(
        "tracker.example",
        Action::Block,
        "test-list",
    )]));
    let listener = Listener::bind(Arc::clone(&resolver), false, 0).expect("bind loopback");
    let port = listener.port();

    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("tcp connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    let query = build_query("tracker.example", qtype::A);
    let mut framed = Vec::new();
    framed.extend_from_slice(&(query.len() as u16).to_be_bytes());
    framed.extend_from_slice(&query);
    stream.write_all(&framed).expect("write query");

    let mut len_buf = [0u8; 2];
    stream.read_exact(&mut len_buf).expect("read length");
    let len = u16::from_be_bytes(len_buf) as usize;
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).expect("read reply");
    let parsed = proto::parse_request(&body).expect("reply parses");
    assert_eq!(parsed.header.ancount, 1);
    assert_eq!(&body[body.len() - 4..], &[0, 0, 0, 0]);
}
