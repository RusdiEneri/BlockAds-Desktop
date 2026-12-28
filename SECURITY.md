# Security Policy

## Supported Versions

Security updates are provided for the current active release on the default branch:

| Version | Supported |
| ------- | --------- |
| 0.5.x   | Yes       |
| < 0.5.0 | No        |

## Reporting a Vulnerability

If you discover a security vulnerability in BlockAds Desktop, do not open a public issue.

Send a report via email to: **nuruddinrusydiilham@gmail.com**

Include:
- A description of the vulnerability and potential impact.
- Affected components or functions.
- Reproduction steps or proof of concept.
- Suggested mitigations, if any.

We will acknowledge receipt within 48 hours and coordinate remediation before public disclosure.

## Security Architecture and Boundaries

1. **Encrypted upstream DNS**: User queries are resolved exclusively over DNS-over-HTTPS (RFC 8484) via `reqwest` and `rustls` using system root CAs. Plaintext DNS fallback is never used for user queries; bootstrap lookup is scoped only to the DoH endpoint hostname.
2. **Loopback listener isolation**: UDP and TCP listeners bind strictly to `127.0.0.1` (and `[::1]` when available), never `0.0.0.0`.
3. **Filter download and SSRF protection**: Remote filter fetches require `https://`, reject embedded credentials, manually validate redirects (max 5 hops, blocking HTTPS-to-HTTP downgrades), reject private/loopback/link-local/CGNAT/metadata IPs (pinned per request), cap responses at 25 MB, and reject HTML error pages.
4. **Input sanitization**: Filter metadata comments (`! Title:`, `! Description:`, `! Homepage:`) are stripped of control characters, length-bounded, and rendered strictly as plain text.
5. **Storage safety**: All SQLite statements in `src-tauri/src/storage.rs` are parameterized. Data lives under `%LOCALAPPDATA%\BlockAds Desktop` or the sibling `data/` directory in portable mode.
6. **Privilege boundaries**: Startup registration touches only `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. System-wide adapter DNS changes require explicit user action with administrator privileges; previous static DNS values are backed up and restored on disconnect or quit.
