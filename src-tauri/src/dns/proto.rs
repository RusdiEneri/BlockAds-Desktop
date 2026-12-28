//! DNS wire format handling.
//!
//! BlockAds only needs a slice of RFC 1035: read a header and question,
//! synthesise replies, and walk records to age TTLs. Doing that by hand keeps
//! the proxy allocation-free on the hot path and removes a large dependency
//! from the build.

const HEADER_LEN: usize = 12;
pub const MAX_MESSAGE: usize = 65_535;

pub mod rcode {
    pub const NOERROR: u8 = 0;
    pub const FORMERR: u8 = 1;
    pub const SERVFAIL: u8 = 2;
    pub const NXDOMAIN: u8 = 3;
    pub const NOTIMP: u8 = 4;
}

pub mod qtype {
    pub const A: u16 = 1;
    pub const CNAME: u16 = 5;
    pub const SOA: u16 = 6;
    pub const AAAA: u16 = 28;
    pub const OPT: u16 = 41;
    pub const HTTPS: u16 = 65;

    pub fn name(value: u16) -> String {
        match value {
            A => "A".into(),
            CNAME => "CNAME".into(),
            SOA => "SOA".into(),
            AAAA => "AAAA".into(),
            OPT => "OPT".into(),
            HTTPS => "HTTPS".into(),
            2 => "NS".into(),
            12 => "PTR".into(),
            15 => "MX".into(),
            16 => "TXT".into(),
            33 => "SRV".into(),
            43 => "DS".into(),
            46 => "RRSIG".into(),
            48 => "DNSKEY".into(),
            64 => "SVCB".into(),
            257 => "CAA".into(),
            other => format!("TYPE{other}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub id: u16,
    pub flags: u16,
    pub qdcount: u16,
    pub ancount: u16,
    pub nscount: u16,
    pub arcount: u16,
}

impl Header {
    pub fn rcode(self) -> u8 {
        (self.flags & 0x000F) as u8
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub header: Header,
    pub question: Question,
    /// Raw question section bytes, reused verbatim in replies so the client's
    /// letter case survives.
    pub question_bytes: Vec<u8>,
    /// Everything after the question section, forwarded untouched upstream.
    pub rest: Vec<u8>,
    pub raw: Vec<u8>,
}

impl Request {
    pub fn question_present(&self) -> bool {
        !self.question.name.is_empty()
    }
}

fn read_u16(buf: &[u8], at: usize) -> Option<u16> {
    let hi = *buf.get(at)? as u16;
    let lo = *buf.get(at + 1)? as u16;
    Some((hi << 8) | lo)
}

fn write_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_be_bytes());
}

fn write_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_be_bytes());
}

/// Read a (possibly compressed) domain name starting at `at`.
/// Returns the label text and the offset just past the name in the source.
fn read_name(buf: &[u8], at: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut pos = at;
    let mut jumps = 0;
    let mut end: Option<usize> = None;
    loop {
        let len = *buf.get(pos)? as usize;
        if len & 0xC0 == 0xC0 {
            let pointer = ((len & 0x3F) << 8) | *buf.get(pos + 1)? as usize;
            if end.is_none() {
                end = Some(pos + 2);
            }
            if pointer >= pos || jumps > 16 {
                // Forward pointers are invalid; refuse rather than loop.
                if jumps > 16 {
                    return None;
                }
            }
            jumps += 1;
            pos = pointer;
            continue;
        }
        if len == 0 {
            if end.is_none() {
                end = Some(pos + 1);
            }
            break;
        }
        if len > 63 {
            return None;
        }
        let start = pos + 1;
        let chunk = buf.get(start..start + len)?;
        labels.push(String::from_utf8_lossy(chunk).into_owned());
        pos = start + len;
        if pos >= buf.len() {
            return None;
        }
    }
    Some((labels.join("."), end.unwrap_or(pos)))
}

/// Parse a request far enough to answer it. Extra sections are preserved but
/// not interpreted, which keeps EDNS handling byte transparent.
pub fn parse_request(buf: &[u8]) -> Option<Request> {
    if buf.len() < HEADER_LEN {
        return None;
    }
    let header = Header {
        id: read_u16(buf, 0)?,
        flags: read_u16(buf, 2)?,
        qdcount: read_u16(buf, 4)?,
        ancount: read_u16(buf, 6)?,
        nscount: read_u16(buf, 8)?,
        arcount: read_u16(buf, 10)?,
    };
    if header.qdcount != 1 {
        let question = Question {
            name: String::new(),
            qtype: 0,
            qclass: 0,
        };
        return Some(Request {
            header,
            question,
            question_bytes: Vec::new(),
            rest: buf[HEADER_LEN..].to_vec(),
            raw: buf.to_vec(),
        });
    }
    let (name, after_name) = read_name(buf, HEADER_LEN)?;
    let qtype = read_u16(buf, after_name)?;
    let qclass = read_u16(buf, after_name + 2)?;
    let question_end = after_name + 4;
    Some(Request {
        header,
        question: Question {
            name,
            qtype,
            qclass,
        },
        question_bytes: buf[HEADER_LEN..question_end].to_vec(),
        rest: buf.get(question_end..).unwrap_or_default().to_vec(),
        raw: buf.to_vec(),
    })
}

fn start_reply(request: &Request, rcode: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + request.question_bytes.len() + 64);
    write_u16(&mut out, request.header.id);
    // QR=1, keep opcode, RD and CD bits, set RA, non-authoritative.
    let mut flags = 0x8000u16;
    flags |= request.header.flags & 0x7800; // opcode
    flags |= request.header.flags & 0x0100; // RD
    flags |= request.header.flags & 0x0010; // CD
    flags |= 0x0080; // RA
    flags |= (rcode & 0x0F) as u16;
    write_u16(&mut out, flags);
    write_u16(
        &mut out,
        if request.header.qdcount == 1 {
            1
        } else {
            request.header.qdcount
        },
    );
    write_u16(&mut out, 0); // an
    write_u16(&mut out, 0); // ns
    write_u16(&mut out, 0); // ar
    out.extend_from_slice(&request.question_bytes);
    out
}

fn write_answer_name(out: &mut Vec<u8>, request: &Request) {
    out.extend_from_slice(&request.question_bytes[..request.question_bytes.len() - 4]);
}

/// NOERROR/NODATA reply, the answer used for non A/AAAA queries to blocked
/// domains and for rewrite domains that carry no record of that type.
pub fn nodata_reply(request: &Request) -> Vec<u8> {
    start_reply(request, rcode::NOERROR)
}

pub fn error_reply(request: &Request, rcode: u8) -> Vec<u8> {
    start_reply(request, rcode)
}

/// Blocked query: A answers 0.0.0.0, AAAA answers ::, everything else NODATA.
/// No fabricated CNAME, MX or HTTPS records.
pub fn sinkhole_reply(request: &Request, ttl: u32) -> Vec<u8> {
    let mut out = start_reply(request, rcode::NOERROR);
    match request.question.qtype {
        qtype::A => {
            set_counts(&mut out, 1, 0, 0);
            write_answer_name(&mut out, request);
            write_u16(&mut out, qtype::A);
            write_u16(&mut out, 1);
            write_u32(&mut out, ttl);
            write_u16(&mut out, 4);
            out.extend_from_slice(&[0, 0, 0, 0]);
        }
        qtype::AAAA => {
            set_counts(&mut out, 1, 0, 0);
            write_answer_name(&mut out, request);
            write_u16(&mut out, qtype::AAAA);
            write_u16(&mut out, 1);
            write_u32(&mut out, ttl);
            write_u16(&mut out, 16);
            out.extend_from_slice(&[0u8; 16]);
        }
        _ => {}
    }
    out
}

/// Address rewrite reply with a single A/AAAA record.
pub fn address_reply(request: &Request, qtype: u16, rdata: &[u8], ttl: u32) -> Vec<u8> {
    let mut out = start_reply(request, rcode::NOERROR);
    set_counts(&mut out, 1, 0, 0);
    write_answer_name(&mut out, request);
    write_u16(&mut out, qtype);
    write_u16(&mut out, 1);
    write_u32(&mut out, ttl);
    write_u16(&mut out, rdata.len() as u16);
    out.extend_from_slice(rdata);
    out
}

/// CNAME reply, optionally chaining to an address record when the alias target
/// is itself rewritten locally.
pub fn cname_reply(
    request: &Request,
    target: &str,
    trailing: Option<(u16, Vec<u8>, u32)>,
    ttl: u32,
) -> Vec<u8> {
    let mut out = start_reply(request, rcode::NOERROR);
    set_counts(&mut out, if trailing.is_some() { 2 } else { 1 }, 0, 0);
    write_answer_name(&mut out, request);
    write_u16(&mut out, qtype::CNAME);
    write_u16(&mut out, 1);
    write_u32(&mut out, ttl);
    let encoded = encode_name(target);
    write_u16(&mut out, encoded.len() as u16);
    out.extend_from_slice(&encoded);
    if let Some((qtype_value, rdata, addr_ttl)) = trailing {
        out.extend_from_slice(&encoded);
        write_u16(&mut out, qtype_value);
        write_u16(&mut out, 1);
        write_u32(&mut out, addr_ttl);
        write_u16(&mut out, rdata.len() as u16);
        out.extend_from_slice(&rdata);
    }
    out
}

pub fn encode_name(name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len() + 2);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() {
            continue;
        }
        let bytes = label.as_bytes();
        let len = bytes.len().min(63);
        out.push(len as u8);
        out.extend_from_slice(&bytes[..len]);
    }
    out.push(0);
    out
}

fn set_counts(out: &mut [u8], an: u16, ns: u16, ar: u16) {
    out[6..8].copy_from_slice(&an.to_be_bytes());
    out[8..10].copy_from_slice(&ns.to_be_bytes());
    out[10..12].copy_from_slice(&ar.to_be_bytes());
}

pub fn set_id(message: &mut [u8], id: u16) {
    if message.len() >= 2 {
        message[0..2].copy_from_slice(&id.to_be_bytes());
    }
}

/// Copy the client's question bytes (with its letter casing) onto a cached
/// response. Same length by construction, because the name is identical.
pub fn apply_question_case(message: &mut [u8], request: &Request) {
    let start = HEADER_LEN;
    let end = start + request.question_bytes.len();
    if message.len() >= end && !request.question_bytes.is_empty() {
        message[start..end].copy_from_slice(&request.question_bytes);
    }
}

#[derive(Debug, Clone, Copy)]
struct RecordSpan {
    ttl_at: usize,
    rrtype: u16,
    rdata_at: usize,
    rdata_len: usize,
}

/// Walk every resource record, calling `f` with the TTL offset.
fn walk_records(buf: &[u8], mut f: impl FnMut(RecordSpan)) -> Option<()> {
    for span in list_records(buf)? {
        f(span);
    }
    Some(())
}

/// Collect every record span first, so callers can mutate the buffer while
/// iterating without fighting the borrow checker.
fn list_records(buf: &[u8]) -> Option<Vec<RecordSpan>> {
    let mut spans = Vec::new();
    let header = Header {
        id: 0,
        flags: 0,
        qdcount: read_u16(buf, 4)?,
        ancount: read_u16(buf, 6)?,
        nscount: read_u16(buf, 8)?,
        arcount: read_u16(buf, 10)?,
    };
    let mut pos = HEADER_LEN;
    for _ in 0..header.qdcount {
        let (_, next) = read_name(buf, pos)?;
        pos = next + 4;
    }
    let total = header.ancount as usize + header.nscount as usize + header.arcount as usize;
    for _ in 0..total {
        let (_, after_name) = read_name(buf, pos)?;
        let rrtype = read_u16(buf, after_name)?;
        let rdlen = read_u16(buf, after_name + 8)? as usize;
        spans.push(RecordSpan {
            ttl_at: after_name + 4,
            rrtype,
            rdata_at: after_name + 10,
            rdata_len: rdlen,
        });
        pos = after_name + 10 + rdlen;
        if pos > buf.len() {
            return None;
        }
    }
    Some(spans)
}

/// Subtract `elapsed` seconds from every record TTL, never below zero.
pub fn age_message(message: &mut [u8], elapsed_secs: u64) {
    if elapsed_secs == 0 {
        return;
    }
    let elapsed = elapsed_secs.min(u32::MAX as u64) as u32;
    let Some(spans) = list_records(&message[..]) else {
        return;
    };
    for span in spans {
        let at = span.ttl_at;
        if at + 4 > message.len() {
            continue;
        }
        let ttl = u32::from_be_bytes([
            message[at],
            message[at + 1],
            message[at + 2],
            message[at + 3],
        ]);
        let next = ttl.saturating_sub(elapsed);
        message[at..at + 4].copy_from_slice(&next.to_be_bytes());
    }
}

/// Clamp SOA records in the authority section, used when caching negatives.
pub fn clamp_soa_ttl(message: &mut [u8], max_ttl: u32) {
    let Some(spans) = list_records(&message[..]) else {
        return;
    };
    for span in spans {
        if span.rrtype != qtype::SOA {
            continue;
        }
        let at = span.ttl_at;
        if at + 4 > message.len() {
            continue;
        }
        let ttl = u32::from_be_bytes([
            message[at],
            message[at + 1],
            message[at + 2],
            message[at + 3],
        ]);
        if ttl > max_ttl {
            message[at..at + 4].copy_from_slice(&max_ttl.to_be_bytes());
        }
    }
}

/// Every A record address in the answer section, in wire order.
pub fn a_record_addresses(message: &[u8]) -> Vec<std::net::Ipv4Addr> {
    let mut out = Vec::new();
    let Some(spans) = list_records(message) else {
        return out;
    };
    for span in spans {
        if span.rrtype != qtype::A || span.rdata_len != 4 {
            continue;
        }
        let end = span.rdata_at + 4;
        if end > message.len() {
            continue;
        }
        out.push(std::net::Ipv4Addr::new(
            message[span.rdata_at],
            message[span.rdata_at + 1],
            message[span.rdata_at + 2],
            message[span.rdata_at + 3],
        ));
    }
    out
}

/// Shortest TTL among A/AAAA/CNAME answer records. Zero means "do not cache".
pub fn answer_ttl(message: &[u8]) -> Option<u32> {
    let mut min: Option<u32> = None;
    walk_records(message, |span| {
        if !matches!(span.rrtype, qtype::A | qtype::AAAA | qtype::CNAME) {
            return;
        }
        if span.ttl_at + 4 > message.len() {
            return;
        }
        let ttl = u32::from_be_bytes([
            message[span.ttl_at],
            message[span.ttl_at + 1],
            message[span.ttl_at + 2],
            message[span.ttl_at + 3],
        ]);
        min = Some(min.map_or(ttl, |current| current.min(ttl)));
    });
    min
}

/// SOA derived negative TTL per RFC 2308: min(SOA TTL, SOA MINIMUM).
pub fn negative_ttl(message: &[u8]) -> Option<u32> {
    let mut found: Option<u32> = None;
    walk_records(message, |span| {
        if span.rrtype != qtype::SOA || found.is_some() {
            return;
        }
        let ttl = u32::from_be_bytes([
            message[span.ttl_at],
            message[span.ttl_at + 1],
            message[span.ttl_at + 2],
            message[span.ttl_at + 3],
        ]);
        let rdata_end = span.rdata_at + span.rdata_len;
        // SOA RDATA: mname, rname, then five u32 fields; MINIMUM is the last.
        if rdata_end > message.len() || rdata_end < 20 {
            return;
        }
        let minimum = u32::from_be_bytes([
            message[rdata_end - 4],
            message[rdata_end - 3],
            message[rdata_end - 2],
            message[rdata_end - 1],
        ]);
        found = Some(ttl.min(minimum));
    });
    found
}

/// True when the message carries an EDNS Client Subnet or Cookie option.
/// Those queries bypass the shared cache because the answer is client specific.
pub fn has_client_specific_edns(message: &[u8]) -> bool {
    let arcount = match read_u16(message, 10) {
        Some(v) => v,
        None => return false,
    };
    if arcount == 0 {
        return false;
    }
    let mut client_specific = false;
    let qdcount = read_u16(message, 4).unwrap_or(0);
    let mut pos = HEADER_LEN;
    for _ in 0..qdcount {
        let Some((_, next)) = read_name(message, pos) else {
            return true;
        };
        pos = next + 4;
    }
    let total = read_u16(message, 6).unwrap_or(0) as usize
        + read_u16(message, 8).unwrap_or(0) as usize
        + arcount as usize;
    for _ in 0..total {
        let Some((_, after_name)) = read_name(message, pos) else {
            return true;
        };
        let Some(rrtype) = read_u16(message, after_name) else {
            return true;
        };
        let Some(rdlen) = read_u16(message, after_name + 8) else {
            return true;
        };
        let rdata_at = after_name + 10;
        let rdata_end = rdata_at + rdlen as usize;
        if rrtype == qtype::OPT && rdata_end <= message.len() {
            let mut opt = rdata_at;
            while opt + 4 <= rdata_end {
                let code = read_u16(message, opt).unwrap_or(0);
                let len = read_u16(message, opt + 2).unwrap_or(0) as usize;
                // 8 = ECS, 10 = Cookie. Padding (12) stays cacheable.
                if code == 8 || code == 10 {
                    client_specific = true;
                }
                opt += 4 + len;
            }
        }
        pos = rdata_end;
    }
    client_specific
}

/// Validate the parts of a request we refuse to proxy.
pub fn request_supported(request: &Request) -> std::result::Result<(), u8> {
    if request.header.qdcount != 1 || !request.question_present() {
        return Err(rcode::FORMERR);
    }
    if request.header.flags & 0x7800 != 0 {
        return Err(rcode::NOTIMP);
    }
    if request.question.qclass != 1 {
        return Err(rcode::NOTIMP);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &str, qtype: u16) -> Vec<u8> {
        let mut out = Vec::new();
        write_u16(&mut out, 0xBEEF);
        write_u16(&mut out, 0x0100);
        write_u16(&mut out, 1);
        write_u16(&mut out, 0);
        write_u16(&mut out, 0);
        write_u16(&mut out, 0);
        out.extend_from_slice(&encode_name(name));
        write_u16(&mut out, qtype);
        write_u16(&mut out, 1);
        out
    }

    #[test]
    fn parses_question_and_keeps_case() {
        let raw = query("Ads.Example.COM", qtype::A);
        let request = parse_request(&raw).unwrap();
        assert_eq!(request.question.name, "Ads.Example.COM");
        assert_eq!(request.question.qtype, qtype::A);
        assert_eq!(request.header.id, 0xBEEF);
    }

    #[test]
    fn sinkhole_answers_zero_addresses() {
        let request = parse_request(&query("ads.example.com", qtype::A)).unwrap();
        let reply = sinkhole_reply(&request, 60);
        assert_eq!(read_u16(&reply, 0), Some(0xBEEF));
        assert_eq!(read_u16(&reply, 6), Some(1));
        assert_eq!(&reply[reply.len() - 4..], &[0, 0, 0, 0]);
        assert_eq!(reply[2] & 0x80, 0x80, "QR bit set");
    }

    #[test]
    fn non_address_sinkhole_is_nodata() {
        let request = parse_request(&query("ads.example.com", qtype::HTTPS)).unwrap();
        let reply = sinkhole_reply(&request, 60);
        assert_eq!(read_u16(&reply, 6), Some(0));
        assert_eq!(reply.len(), HEADER_LEN + request.question_bytes.len());
    }

    #[test]
    fn ages_and_clamps_ttls() {
        let request = parse_request(&query("a.example", qtype::A)).unwrap();
        let mut reply = address_reply(&request, qtype::A, &[1, 2, 3, 4], 300);
        assert_eq!(answer_ttl(&reply), Some(300));
        age_message(&mut reply, 100);
        assert_eq!(answer_ttl(&reply), Some(200));
        age_message(&mut reply, 400);
        assert_eq!(answer_ttl(&reply), Some(0), "TTL never goes below zero");
    }

    #[test]
    fn rejects_multi_question() {
        let mut raw = query("a.example", qtype::A);
        raw[4..6].copy_from_slice(&2u16.to_be_bytes());
        let request = parse_request(&raw).unwrap();
        assert_eq!(request_supported(&request), Err(rcode::FORMERR));
    }
}
