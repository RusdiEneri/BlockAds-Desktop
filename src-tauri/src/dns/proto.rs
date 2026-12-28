//! DNS wire format handling.
//!
//! BlockAds only needs a slice of RFC 1035: read a header and question,
//! synthesise replies, and walk records to age TTLs or inspect EDNS options.

const HEADER_LEN: usize = 12;
pub const MAX_MESSAGE: usize = 65_535;
const COMPRESSION_PTR_QNAME: [u8; 2] = [0xC0, 0x0C];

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Answer,
    Authority,
    Additional,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdnsInfo {
    pub has_opt: bool,
    pub do_bit: bool,
    /// True when the query carries ECS (option 8), Cookie (option 10), or a
    /// malformed OPT record that must bypass the shared cache.
    pub client_specific: bool,
}

#[derive(Debug, Clone, Copy)]
struct RecordSpan {
    section: Section,
    ttl_at: usize,
    rrtype: u16,
    rdata_at: usize,
    rdata_len: usize,
}

#[inline]
fn read_u16(buf: &[u8], at: usize) -> Option<u16> {
    let hi = *buf.get(at)? as u16;
    let lo = *buf.get(at.checked_add(1)?)? as u16;
    Some((hi << 8) | lo)
}

#[inline]
fn read_u32(buf: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    let bytes = buf.get(at..end)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[inline]
fn write_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_be_bytes());
}

#[inline]
fn write_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_be_bytes());
}

/// Skip a (possibly compressed) domain name without allocating.
fn skip_name(buf: &[u8], at: usize) -> Option<usize> {
    let mut pos = at;
    let mut walked = 0usize;
    loop {
        let len = *buf.get(pos)? as usize;
        if len & 0xC0 == 0xC0 {
            let lo = *buf.get(pos.checked_add(1)?)? as usize;
            let pointer = ((len & 0x3F) << 8) | lo;
            // Reject forward/self pointers; skip ends immediately at the pointer bytes.
            if pointer >= pos {
                return None;
            }
            return Some(pos + 2);
        }
        if len == 0 {
            return Some(pos + 1);
        }
        if len > 63 || len & 0xC0 != 0 {
            return None;
        }
        let next = pos.checked_add(1)?.checked_add(len)?;
        if next >= buf.len() {
            return None;
        }
        walked += 1 + len;
        if walked > 255 {
            return None;
        }
        pos = next;
    }
}

/// Read a (possibly compressed) domain name into a single `String`.
fn read_name(buf: &[u8], at: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut pos = at;
    let mut jumps = 0u8;
    let mut end: Option<usize> = None;
    let mut total_wire = 0usize;
    loop {
        let len = *buf.get(pos)? as usize;
        if len & 0xC0 == 0xC0 {
            let lo = *buf.get(pos.checked_add(1)?)? as usize;
            let pointer = ((len & 0x3F) << 8) | lo;
            if end.is_none() {
                end = Some(pos + 2);
            }
            // RFC 1035 pointers must point backwards to prevent cycles and forward tricks.
            if pointer >= pos || jumps >= 16 {
                return None;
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
        if len > 63 || len & 0xC0 != 0 {
            return None;
        }
        total_wire = total_wire.checked_add(len + 1)?;
        if total_wire > 255 {
            return None;
        }
        let start = pos.checked_add(1)?;
        let finish = start.checked_add(len)?;
        let chunk = buf.get(start..finish)?;
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&String::from_utf8_lossy(chunk));
        pos = finish;
        if pos >= buf.len() {
            return None;
        }
    }
    Some((out, end.unwrap_or(pos)))
}

/// Parse a request far enough to answer it. Extra sections are preserved
/// byte-for-byte so EDNS handling stays transparent.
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
    let qclass = read_u16(buf, after_name.checked_add(2)?)?;
    let question_end = after_name.checked_add(4)?;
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
    let mut out = Vec::with_capacity(HEADER_LEN + request.question_bytes.len() + 32);
    write_u16(&mut out, request.header.id);
    // QR=1, keep opcode, RD and CD bits, set RA, clear AA and AD.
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
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    out.extend_from_slice(&request.question_bytes);
    out
}

/// NOERROR/NODATA reply, used for non A/AAAA queries to blocked domains and
/// for rewrite domains that carry no record of that type.
pub fn nodata_reply(request: &Request) -> Vec<u8> {
    start_reply(request, rcode::NOERROR)
}

pub fn error_reply(request: &Request, rcode: u8) -> Vec<u8> {
    start_reply(request, rcode)
}

/// Blocked query: A answers 0.0.0.0, AAAA answers ::, everything else NODATA.
pub fn sinkhole_reply(request: &Request, ttl: u32) -> Vec<u8> {
    let mut out = start_reply(request, rcode::NOERROR);
    match request.question.qtype {
        qtype::A => {
            set_counts(&mut out, 1, 0, 0);
            out.extend_from_slice(&COMPRESSION_PTR_QNAME);
            write_u16(&mut out, qtype::A);
            write_u16(&mut out, 1);
            write_u32(&mut out, ttl);
            write_u16(&mut out, 4);
            out.extend_from_slice(&[0, 0, 0, 0]);
        }
        qtype::AAAA => {
            set_counts(&mut out, 1, 0, 0);
            out.extend_from_slice(&COMPRESSION_PTR_QNAME);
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
    out.extend_from_slice(&COMPRESSION_PTR_QNAME);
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
    out.extend_from_slice(&COMPRESSION_PTR_QNAME);
    write_u16(&mut out, qtype::CNAME);
    write_u16(&mut out, 1);
    write_u32(&mut out, ttl);
    let encoded = encode_name(target);
    write_u16(&mut out, encoded.len() as u16);
    let target_offset = out.len();
    out.extend_from_slice(&encoded);
    if let Some((qtype_value, rdata, addr_ttl)) = trailing {
        if target_offset <= 0x3FFF {
            let ptr = 0xC000u16 | (target_offset as u16);
            write_u16(&mut out, ptr);
        } else {
            out.extend_from_slice(&encoded);
        }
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
/// response when the question section matches in length.
pub fn apply_question_case(message: &mut [u8], request: &Request) {
    if request.question_bytes.is_empty() || read_u16(message, 4) != Some(1) {
        return;
    }
    let start = HEADER_LEN;
    let end = start + request.question_bytes.len();
    if message.len() >= end {
        message[start..end].copy_from_slice(&request.question_bytes);
    }
}

/// Walk every resource record without heap allocation, passing section and
/// offsets to `f`. Stops cleanly on truncation or malformed names.
fn for_each_record(buf: &[u8], mut f: impl FnMut(RecordSpan) -> bool) -> Option<()> {
    let qdcount = read_u16(buf, 4)? as usize;
    let ancount = read_u16(buf, 6)? as usize;
    let nscount = read_u16(buf, 8)? as usize;
    let arcount = read_u16(buf, 10)? as usize;
    let mut pos = HEADER_LEN;
    for _ in 0..qdcount {
        let next = skip_name(buf, pos)?;
        pos = next.checked_add(4)?;
        if pos > buf.len() {
            return None;
        }
    }
    let sections = [
        (Section::Answer, ancount),
        (Section::Authority, nscount),
        (Section::Additional, arcount),
    ];
    for (section, count) in sections {
        for _ in 0..count {
            let after_name = skip_name(buf, pos)?;
            let rrtype = read_u16(buf, after_name)?;
            let ttl_at = after_name.checked_add(4)?;
            let rdlen = read_u16(buf, after_name.checked_add(8)?)? as usize;
            let rdata_at = after_name.checked_add(10)?;
            let next = rdata_at.checked_add(rdlen)?;
            if next > buf.len() {
                return None;
            }
            let keep_going = f(RecordSpan {
                section,
                ttl_at,
                rrtype,
                rdata_at,
                rdata_len: rdlen,
            });
            if !keep_going {
                return Some(());
            }
            pos = next;
        }
    }
    Some(())
}

/// Subtract `elapsed_secs` from every non-OPT record TTL without going below zero.
pub fn age_message(message: &mut [u8], elapsed_secs: u64) {
    if elapsed_secs == 0 || message.len() < HEADER_LEN {
        return;
    }
    let elapsed = elapsed_secs.min(u32::MAX as u64) as u32;
    let Some(qdcount) = read_u16(message, 4).map(|v| v as usize) else {
        return;
    };
    let Some(ancount) = read_u16(message, 6).map(|v| v as usize) else {
        return;
    };
    let Some(nscount) = read_u16(message, 8).map(|v| v as usize) else {
        return;
    };
    let Some(arcount) = read_u16(message, 10).map(|v| v as usize) else {
        return;
    };
    let mut pos = HEADER_LEN;
    for _ in 0..qdcount {
        let Some(next) = skip_name(message, pos).and_then(|n| n.checked_add(4)) else {
            return;
        };
        if next > message.len() {
            return;
        }
        pos = next;
    }
    let total = ancount + nscount + arcount;
    for _ in 0..total {
        let Some(after_name) = skip_name(message, pos) else {
            return;
        };
        let Some(rrtype) = read_u16(message, after_name) else {
            return;
        };
        let Some(ttl_at) = after_name.checked_add(4) else {
            return;
        };
        let Some(rdlen) = after_name
            .checked_add(8)
            .and_then(|at| read_u16(message, at))
            .map(|v| v as usize)
        else {
            return;
        };
        let Some(next) = after_name
            .checked_add(10)
            .and_then(|at| at.checked_add(rdlen))
        else {
            return;
        };
        if next > message.len() {
            return;
        }
        if rrtype != qtype::OPT {
            if let Some(ttl) = read_u32(message, ttl_at) {
                let updated = ttl.saturating_sub(elapsed);
                message[ttl_at..ttl_at + 4].copy_from_slice(&updated.to_be_bytes());
            }
        }
        pos = next;
    }
}

/// Clamp SOA records in the authority section, used when caching negatives.
pub fn clamp_soa_ttl(message: &mut [u8], max_ttl: u32) {
    let mut patches: [usize; 8] = [0; 8];
    let mut patch_count = 0usize;
    let _ = for_each_record(message, |span| {
        if span.section == Section::Authority && span.rrtype == qtype::SOA {
            if let Some(ttl) = read_u32(message, span.ttl_at) {
                if ttl > max_ttl && patch_count < patches.len() {
                    patches[patch_count] = span.ttl_at;
                    patch_count += 1;
                }
            }
        }
        true
    });
    for &at in &patches[..patch_count] {
        message[at..at + 4].copy_from_slice(&max_ttl.to_be_bytes());
    }
}

/// Every A record address in the answer section, in wire order.
pub fn a_record_addresses(message: &[u8]) -> Vec<std::net::Ipv4Addr> {
    let mut out = Vec::new();
    let _ = for_each_record(message, |span| {
        if span.section == Section::Answer && span.rrtype == qtype::A && span.rdata_len == 4 {
            let at = span.rdata_at;
            out.push(std::net::Ipv4Addr::new(
                message[at],
                message[at + 1],
                message[at + 2],
                message[at + 3],
            ));
        }
        span.section == Section::Answer
    });
    out
}

/// Shortest TTL among A/AAAA/CNAME records in the answer section.
pub fn answer_ttl(message: &[u8]) -> Option<u32> {
    let mut min: Option<u32> = None;
    for_each_record(message, |span| {
        if span.section != Section::Answer {
            return false;
        }
        if matches!(span.rrtype, qtype::A | qtype::AAAA | qtype::CNAME) {
            if let Some(ttl) = read_u32(message, span.ttl_at) {
                min = Some(min.map_or(ttl, |current| current.min(ttl)));
            }
        }
        true
    })?;
    min
}

/// SOA derived negative TTL per RFC 2308: min(SOA TTL, SOA MINIMUM) from the
/// authority section.
pub fn negative_ttl(message: &[u8]) -> Option<u32> {
    let mut found: Option<u32> = None;
    for_each_record(message, |span| {
        if span.section != Section::Authority || span.rrtype != qtype::SOA {
            return span.section != Section::Additional;
        }
        // SOA RDATA ends with five u32 fields (20 bytes); MINIMUM is the last.
        if span.rdata_len < 20 {
            return true;
        }
        let Some(ttl) = read_u32(message, span.ttl_at) else {
            return true;
        };
        let rdata_end = span.rdata_at + span.rdata_len;
        if let Some(minimum) = read_u32(message, rdata_end - 4) {
            found = Some(ttl.min(minimum));
            return false;
        }
        true
    })?;
    found
}

/// Inspect EDNS OPT records in the additional section in one zero-allocation pass.
pub fn edns_info(message: &[u8]) -> EdnsInfo {
    let arcount = match read_u16(message, 10) {
        Some(v) => v,
        None => return EdnsInfo::default(),
    };
    if arcount == 0 {
        return EdnsInfo::default();
    }
    let mut info = EdnsInfo::default();
    let parsed = for_each_record(message, |span| {
        if span.section != Section::Additional || span.rrtype != qtype::OPT {
            return true;
        }
        info.has_opt = true;
        // RFC 6891: DO bit is bit 15 of the extended RCODE/flags TTL field.
        if let Some(ext_flags) = read_u16(message, span.ttl_at + 2) {
            if ext_flags & 0x8000 != 0 {
                info.do_bit = true;
            }
        }
        let rdata_end = span.rdata_at + span.rdata_len;
        let mut opt = span.rdata_at;
        while opt < rdata_end {
            let (Some(code), Some(len)) = (read_u16(message, opt), read_u16(message, opt + 2))
            else {
                info.client_specific = true;
                return false;
            };
            let next = match opt.checked_add(4).and_then(|v| v.checked_add(len as usize)) {
                Some(n) if n <= rdata_end => n,
                _ => {
                    info.client_specific = true;
                    return false;
                }
            };
            // 8 = ECS, 10 = Cookie. Padding (12) stays cacheable.
            if code == 8 || code == 10 {
                info.client_specific = true;
            }
            opt = next;
        }
        true
    });
    if parsed.is_none() {
        info.client_specific = true;
    }
    info
}

pub fn has_client_specific_edns(message: &[u8]) -> bool {
    edns_info(message).client_specific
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
    fn rejects_forward_and_self_compression_pointers() {
        let mut raw = vec![0u8; 16];
        raw[4..6].copy_from_slice(&1u16.to_be_bytes());
        raw[12] = 0xC0;
        raw[13] = 0x0C; // points to itself
        assert!(parse_request(&raw).is_none());

        raw[13] = 0x0E; // forward pointer
        assert!(parse_request(&raw).is_none());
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
    fn answer_helpers_ignore_authority_and_additional_glue() {
        let request = parse_request(&query("a.example", qtype::A)).unwrap();
        let mut reply = address_reply(&request, qtype::A, &[1, 2, 3, 4], 300);
        set_counts(&mut reply, 1, 0, 1);
        reply.extend_from_slice(&encode_name("ns1.example"));
        write_u16(&mut reply, qtype::A);
        write_u16(&mut reply, 1);
        write_u32(&mut reply, 0); // additional glue TTL=0 must not affect answer_ttl
        write_u16(&mut reply, 4);
        reply.extend_from_slice(&[9, 9, 9, 9]);
        assert_eq!(answer_ttl(&reply), Some(300));
        assert_eq!(
            a_record_addresses(&reply),
            vec![std::net::Ipv4Addr::new(1, 2, 3, 4)]
        );
    }

    #[test]
    fn negative_ttl_rejects_short_soa_rdata() {
        let request = parse_request(&query("missing.example", qtype::A)).unwrap();
        let mut reply = error_reply(&request, rcode::NXDOMAIN);
        set_counts(&mut reply, 0, 1, 0);
        reply.extend_from_slice(&COMPRESSION_PTR_QNAME);
        write_u16(&mut reply, qtype::SOA);
        write_u16(&mut reply, 1);
        write_u32(&mut reply, 120);
        write_u16(&mut reply, 8); // invalid: shorter than 20 bytes
        reply.extend_from_slice(&[0u8; 8]);
        assert_eq!(negative_ttl(&reply), None);
    }

    #[test]
    fn edns_info_parses_do_bit_and_ecs() {
        let mut raw = query("example.com", qtype::A);
        raw[10..12].copy_from_slice(&1u16.to_be_bytes());
        raw.push(0); // root owner
        write_u16(&mut raw, qtype::OPT);
        write_u16(&mut raw, 4096);
        write_u32(&mut raw, 0x0000_8000); // DO=1
        write_u16(&mut raw, 8);
        write_u16(&mut raw, 8); // ECS option code
        write_u16(&mut raw, 4);
        raw.extend_from_slice(&[0, 1, 24, 0]);
        let info = edns_info(&raw);
        assert!(info.has_opt);
        assert!(info.do_bit);
        assert!(info.client_specific);
    }

    #[test]
    fn rejects_multi_question() {
        let mut raw = query("a.example", qtype::A);
        raw[4..6].copy_from_slice(&2u16.to_be_bytes());
        let request = parse_request(&raw).unwrap();
        assert_eq!(request_supported(&request), Err(rcode::FORMERR));
    }
}
