//! Elevated Windows integration test exercising real IpHelper attribution,
//! WFP dynamic firewall sessions, and Wintun TUN packet round-trips.
//! Run explicitly with:
//! `cargo test --test live_windows_features -- --ignored --nocapture`

#[cfg(windows)]
mod win {
    use std::net::UdpSocket;
    use std::sync::Arc;
    use std::time::Duration;

    use blockads_desktop::app_lookup;
    use blockads_desktop::dns::proto::{encode_name, qtype};
    use blockads_desktop::dns::Resolver;
    use blockads_desktop::filter::{Action, Matcher};
    use blockads_desktop::firewall::{FirewallRule, WfpController};
    use blockads_desktop::wintun_vpn::{self, WintunTunnel, TUN_DNS_IP};

    #[test]
    #[ignore]
    fn real_iphelper_wfp_and_wintun_roundtrip() {
        // 1. IpHelper app attribution on a real bound UDP socket owned by this test process.
        let sock = UdpSocket::bind("127.0.0.1:0").expect("bind UDP");
        let port = sock.local_addr().unwrap().port();
        let (name, path) = app_lookup::resolve_owner("127.0.0.1", port, "UDP");
        println!("APP_LOOKUP port={port} name={name:?} path={path:?}");
        assert!(
            !name.is_empty(),
            "expected non-empty exe name from IpHelper"
        );
        assert!(path.to_ascii_lowercase().ends_with(".exe"));

        let apps = app_lookup::list_running_apps();
        println!("RUNNING_APPS count={}", apps.len());
        assert!(!apps.is_empty(), "expected active socket-owning apps");

        // 2. WFP dynamic session test against a harmless system file (ping.exe never blocks our own app).
        let wfp = WfpController::new();
        let rule = FirewallRule {
            id: "test-fw-1".into(),
            app_name: "notepad.exe".into(),
            app_path: r"C:\Windows\System32\notepad.exe".into(),
            enabled: true,
            notes: "transient test".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        let status = wfp.sync(true, &[rule]);
        println!("WFP_ENABLE {:?}", status);
        assert!(status.elevated, "must run elevated for live WFP test");
        assert!(status.enforced, "WFP sync failed: {}", status.message);
        assert_eq!(status.active_filters, 2, "expected IPv4 + IPv6 filters");
        wfp.clear();
        assert_eq!(wfp.active_filter_count(), 0);
        println!("WFP_CLEAN ok");

        // 3. Real Wintun local DNS VPN round-trip (only if wintun.dll is installed).
        let wt = wintun_vpn::wintun_status(false);
        println!("WINTUN_STATUS {:?}", wt);
        assert!(wt.dll_found, "wintun.dll must be installed first");

        let resolver = Arc::new(Resolver::new(256));
        resolver.set_matcher(Matcher::from_rules([(
            "tun-probe.example",
            Action::Block,
            "live-test",
        )]));
        let tunnel = WintunTunnel::start(resolver).expect("start WintunTunnel");
        // Give Windows a moment to settle the newly configured interface and route.
        std::thread::sleep(Duration::from_millis(500));

        let client = UdpSocket::bind("0.0.0.0:0").expect("bind client UDP");
        client
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut query = Vec::new();
        query.extend_from_slice(&0x4242u16.to_be_bytes());
        query.extend_from_slice(&0x0100u16.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        query.extend_from_slice(&encode_name("tun-probe.example"));
        query.extend_from_slice(&qtype::A.to_be_bytes());
        query.extend_from_slice(&1u16.to_be_bytes());
        client
            .send_to(&query, format!("{TUN_DNS_IP}:53"))
            .expect("send DNS query into Wintun TUN");

        let mut buf = [0u8; 1500];
        let (len, from) = client
            .recv_from(&mut buf)
            .expect("expected DNS reply from Wintun TUN");
        println!("WINTUN_REPLY len={len} from={from} rcode={}", buf[3] & 0x0F);
        assert_eq!(u16::from_be_bytes([buf[0], buf[1]]), 0x4242);
        assert_eq!(
            u16::from_be_bytes([buf[6], buf[7]]),
            1,
            "expected 1 sinkhole A record"
        );
        assert_eq!(
            &buf[len - 4..len],
            &[0, 0, 0, 0],
            "expected 0.0.0.0 sinkhole"
        );

        drop(tunnel);
        println!("WINTUN_CLEAN ok");
    }
}
