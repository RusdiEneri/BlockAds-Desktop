//! Local DNS VPN mode using WireGuard's signed Wintun driver (`wintun.dll`).
//!
//! Creates a virtual `BlockAds VPN` TUN adapter (`10.177.0.2/30`), routes DNS
//! for `10.177.0.1:53` into the TUN ring buffer, resolves raw IPv4/UDP DNS
//! packets through the existing Rust `Resolver`, and writes valid IPv4/UDP
//! responses back to Windows with recomputed checksums.
//!
//! Never bundles unsigned drivers: looks for a signed `wintun.dll` in the
//! executable directory or data directory, and provides an explicit user-invoked
//! installer that verifies the WireGuard LLC Authenticode signature.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;

use crate::dns::Resolver;

pub const ADAPTER_NAME: &str = "BlockAds VPN";
pub const TUN_CLIENT_IP: &str = "10.177.0.2";
pub const TUN_DNS_IP: &str = "10.177.0.1";
const TUN_RING_CAPACITY: u32 = 0x80000; // 512 KiB
const WINTUN_ZIP_URL: &str = "https://www.wintun.net/builds/wintun-0.14.1.zip";
const MAX_WINTUN_ZIP_BYTES: u64 = 5 * 1024 * 1024;
const TUN_WORKERS: usize = 8;
const TUN_QUEUE_CAP: usize = 128;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WintunStatus {
    pub dll_found: bool,
    pub dll_path: String,
    pub elevated: bool,
    pub running: bool,
    pub adapter_name: String,
    pub virtual_ip: String,
    pub dns_ip: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ipv4UdpPacket<'a> {
    pub src_ip: [u8; 4],
    pub dst_ip: [u8; 4],
    pub src_port: u16,
    pub dst_port: u16,
    pub payload: &'a [u8],
}

/// Extract a DNS query carried in an IPv4/UDP datagram targeting port 53.
pub fn parse_ipv4_udp_dns(packet: &[u8]) -> Option<Ipv4UdpPacket<'_>> {
    if packet.len() < 28 {
        return None;
    }
    if packet[0] >> 4 != 4 {
        return None;
    }
    let ihl = ((packet[0] & 0x0F) as usize) * 4;
    if ihl < 20 || packet.len() < ihl + 8 {
        return None;
    }
    let total_len = u16::from_be_bytes([packet[2], packet[3]]) as usize;
    if total_len < ihl + 8 || total_len > packet.len() {
        return None;
    }
    if packet[9] != 17 {
        // UDP only
        return None;
    }
    let udp = &packet[ihl..total_len];
    let src_port = u16::from_be_bytes([udp[0], udp[1]]);
    let dst_port = u16::from_be_bytes([udp[2], udp[3]]);
    if dst_port != 53 {
        return None;
    }
    let udp_len = u16::from_be_bytes([udp[4], udp[5]]) as usize;
    if udp_len < 8 || udp_len > udp.len() {
        return None;
    }
    let mut src_ip = [0u8; 4];
    let mut dst_ip = [0u8; 4];
    src_ip.copy_from_slice(&packet[12..16]);
    dst_ip.copy_from_slice(&packet[16..20]);
    Some(Ipv4UdpPacket {
        src_ip,
        dst_ip,
        src_port,
        dst_port,
        payload: &udp[8..udp_len],
    })
}

fn internet_checksum(mut sum: u32) -> u16 {
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

fn sum_bytes(bytes: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    let mut chunks = bytes.chunks_exact(2);
    for pair in &mut chunks {
        sum += u16::from_be_bytes([pair[0], pair[1]]) as u32;
    }
    if let Some(&last) = chunks.remainder().first() {
        sum += (last as u32) << 8;
    }
    sum
}

/// Build a valid IPv4/UDP DNS response packet swapping src/dst endpoints.
pub fn build_ipv4_udp_reply(
    src_ip: [u8; 4],
    dst_ip: [u8; 4],
    src_port: u16,
    dst_port: u16,
    payload: &[u8],
) -> Vec<u8> {
    let udp_len = (8 + payload.len()) as u16;
    let total_len = (20 + udp_len as usize) as u16;
    let mut out = vec![0u8; total_len as usize];

    // IPv4 header (20 bytes, DF unset, TTL 64, protocol UDP=17)
    out[0] = 0x45;
    out[1] = 0;
    out[2..4].copy_from_slice(&total_len.to_be_bytes());
    out[4..6].copy_from_slice(&0u16.to_be_bytes());
    out[6..8].copy_from_slice(&0u16.to_be_bytes());
    out[8] = 64;
    out[9] = 17;
    out[12..16].copy_from_slice(&src_ip);
    out[16..20].copy_from_slice(&dst_ip);
    let ip_csum = internet_checksum(sum_bytes(&out[..20]));
    out[10..12].copy_from_slice(&ip_csum.to_be_bytes());

    // UDP header + DNS payload
    out[20..22].copy_from_slice(&src_port.to_be_bytes());
    out[22..24].copy_from_slice(&dst_port.to_be_bytes());
    out[24..26].copy_from_slice(&udp_len.to_be_bytes());
    out[28..].copy_from_slice(payload);

    // UDP checksum over IPv4 pseudo-header + UDP header + payload
    let mut pseudo_sum = sum_bytes(&src_ip) + sum_bytes(&dst_ip);
    pseudo_sum += 17u32 + udp_len as u32;
    pseudo_sum += sum_bytes(&out[20..]);
    let udp_csum = internet_checksum(pseudo_sum);
    let final_csum = if udp_csum == 0 { 0xFFFF } else { udp_csum };
    out[26..28].copy_from_slice(&final_csum.to_be_bytes());
    out
}

pub fn find_wintun_dll() -> Option<PathBuf> {
    let exe_candidate = crate::platform::current_exe_dir().join("wintun.dll");
    if exe_candidate.is_file() {
        return Some(exe_candidate);
    }
    let data_candidate = crate::platform::data_dir().join("wintun.dll");
    if data_candidate.is_file() {
        return Some(data_candidate);
    }
    None
}

pub fn wintun_status(running: bool) -> WintunStatus {
    let dll = find_wintun_dll();
    let elevated = crate::platform::is_elevated();
    let message = if running {
        format!("Local VPN adapter {ADAPTER_NAME} is active ({TUN_CLIENT_IP} -> {TUN_DNS_IP}:53).")
    } else if dll.is_none() {
        "Signed wintun.dll is not installed yet. Click Install Wintun to download the official WireGuard signed driver into app data.".into()
    } else if !elevated {
        "wintun.dll is ready, but creating the virtual VPN adapter requires running BlockAds Desktop as administrator.".into()
    } else {
        "Wintun is ready. Switch Protection mode to Local VPN (TUN) and connect.".into()
    };
    WintunStatus {
        dll_found: dll.is_some(),
        dll_path: dll.map(|p| p.display().to_string()).unwrap_or_default(),
        elevated,
        running,
        adapter_name: ADAPTER_NAME.into(),
        virtual_ip: TUN_CLIENT_IP.into(),
        dns_ip: TUN_DNS_IP.into(),
        message,
    }
}

/// Explicitly download the official Wintun archive, extract the x64 DLL, and
/// verify its Authenticode signature belongs to WireGuard LLC before saving.
#[cfg(windows)]
pub fn install_wintun_dll() -> Result<PathBuf, String> {
    use std::io::Read;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTPS client failed: {e}"))?;
    let resp = client
        .get(WINTUN_ZIP_URL)
        .send()
        .map_err(|e| format!("Failed to download Wintun: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "wintun.net returned HTTP {}.",
            resp.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    resp.take(MAX_WINTUN_ZIP_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Wintun download failed: {e}"))?;
    if bytes.len() as u64 > MAX_WINTUN_ZIP_BYTES {
        return Err("Downloaded Wintun archive exceeded the 5 MB safety limit.".into());
    }

    let tmp_dir = std::env::temp_dir().join(format!(
        "blockads-wintun-{}",
        crate::util::unix_now_millis()
    ));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let zip_path = tmp_dir.join("wintun.zip");
    std::fs::write(&zip_path, &bytes).map_err(|e| e.to_string())?;

    let extract_cmd = format!(
        "Expand-Archive -Path '{}' -DestinationPath '{}' -Force; $sig = Get-AuthenticodeSignature -FilePath '{}'; if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'WireGuard LLC') {{ throw \"Invalid Wintun signature: $($sig.Status) / $($sig.SignerCertificate.Subject)\" }}",
        zip_path.display().to_string().replace('\'', "''"),
        tmp_dir.display().to_string().replace('\'', "''"),
        tmp_dir
            .join("wintun")
            .join("bin")
            .join("amd64")
            .join("wintun.dll")
            .display()
            .to_string()
            .replace('\'', "''")
    );
    let output = crate::platform::run_powershell(&extract_cmd);
    let extracted = tmp_dir
        .join("wintun")
        .join("bin")
        .join("amd64")
        .join("wintun.dll");
    let result = match output {
        Ok(_) if extracted.is_file() => {
            let dest_dir = crate::platform::data_dir();
            std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
            let dest = dest_dir.join("wintun.dll");
            std::fs::copy(&extracted, &dest)
                .map_err(|e| format!("Could not save wintun.dll: {e}"))?;
            Ok(dest)
        }
        Ok(_) => Err("wintun/bin/amd64/wintun.dll was missing from the archive.".into()),
        Err(err) => Err(format!("Wintun verification failed: {err}")),
    };
    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

#[cfg(not(windows))]
pub fn install_wintun_dll() -> Result<PathBuf, String> {
    Err("Wintun is only supported on Windows.".into())
}

#[cfg(windows)]
type WintunCreateAdapterFn =
    unsafe extern "system" fn(*const u16, *const u16, *const windows::core::GUID) -> isize;
#[cfg(windows)]
type WintunOpenAdapterFn = unsafe extern "system" fn(*const u16) -> isize;
#[cfg(windows)]
type WintunCloseAdapterFn = unsafe extern "system" fn(isize);
#[cfg(windows)]
type WintunStartSessionFn = unsafe extern "system" fn(isize, u32) -> isize;
#[cfg(windows)]
type WintunEndSessionFn = unsafe extern "system" fn(isize);
#[cfg(windows)]
type WintunGetReadWaitEventFn = unsafe extern "system" fn(isize) -> isize;
#[cfg(windows)]
type WintunReceivePacketFn = unsafe extern "system" fn(isize, *mut u32) -> *mut u8;
#[cfg(windows)]
type WintunReleaseReceivePacketFn = unsafe extern "system" fn(isize, *const u8);
#[cfg(windows)]
type WintunAllocateSendPacketFn = unsafe extern "system" fn(isize, u32) -> *mut u8;
#[cfg(windows)]
type WintunSendPacketFn = unsafe extern "system" fn(isize, *const u8);

#[cfg(windows)]
struct WintunApi {
    module: isize,
    create_adapter: WintunCreateAdapterFn,
    open_adapter: WintunOpenAdapterFn,
    close_adapter: WintunCloseAdapterFn,
    start_session: WintunStartSessionFn,
    end_session: WintunEndSessionFn,
    get_read_wait_event: WintunGetReadWaitEventFn,
    receive_packet: WintunReceivePacketFn,
    release_receive_packet: WintunReleaseReceivePacketFn,
    allocate_send_packet: WintunAllocateSendPacketFn,
    send_packet: WintunSendPacketFn,
}

#[cfg(windows)]
impl WintunApi {
    unsafe fn load(path: &std::path::Path) -> Result<Self, String> {
        use windows::core::{PCSTR, PCWSTR};
        use windows::Win32::Foundation::FreeLibrary;
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        let wide: Vec<u16> = path
            .display()
            .to_string()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let module = LoadLibraryW(PCWSTR(wide.as_ptr()))
            .map_err(|e| format!("LoadLibraryW(wintun.dll) failed: {e}"))?;

        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let ptr = GetProcAddress(module, PCSTR(concat!($name, "\0").as_ptr()));
                let Some(func) = ptr else {
                    let _ = FreeLibrary(module);
                    return Err(format!("wintun.dll is missing symbol {}", $name));
                };
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(func)
            }};
        }

        Ok(Self {
            module: module.0 as isize,
            create_adapter: sym!("WintunCreateAdapter", WintunCreateAdapterFn),
            open_adapter: sym!("WintunOpenAdapter", WintunOpenAdapterFn),
            close_adapter: sym!("WintunCloseAdapter", WintunCloseAdapterFn),
            start_session: sym!("WintunStartSession", WintunStartSessionFn),
            end_session: sym!("WintunEndSession", WintunEndSessionFn),
            get_read_wait_event: sym!("WintunGetReadWaitEvent", WintunGetReadWaitEventFn),
            receive_packet: sym!("WintunReceivePacket", WintunReceivePacketFn),
            release_receive_packet: sym!(
                "WintunReleaseReceivePacket",
                WintunReleaseReceivePacketFn
            ),
            allocate_send_packet: sym!("WintunAllocateSendPacket", WintunAllocateSendPacketFn),
            send_packet: sym!("WintunSendPacket", WintunSendPacketFn),
        })
    }
}

#[cfg(windows)]
impl Drop for WintunApi {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::FreeLibrary(windows::Win32::Foundation::HMODULE(
                self.module as *mut core::ffi::c_void,
            ));
        }
    }
}

#[cfg(windows)]
struct SendJob {
    src_ip: [u8; 4],
    dst_ip: [u8; 4],
    src_port: u16,
    dst_port: u16,
    query: Vec<u8>,
}

pub struct WintunTunnel {
    running: Arc<AtomicBool>,
    threads: Vec<thread::JoinHandle<()>>,
    #[cfg(windows)]
    api: Arc<WintunApi>,
    #[cfg(windows)]
    session: isize,
    #[cfg(windows)]
    adapter: isize,
}

#[cfg(windows)]
unsafe impl Send for WintunTunnel {}
#[cfg(windows)]
unsafe impl Sync for WintunTunnel {}

impl WintunTunnel {
    #[cfg(windows)]
    pub fn start(resolver: Arc<Resolver>) -> Result<Self, String> {
        if !crate::platform::is_elevated() {
            return Err(
                "Local VPN (Wintun) requires running BlockAds Desktop as administrator.".into(),
            );
        }
        let dll = find_wintun_dll().ok_or_else(|| {
            "Signed wintun.dll not found. Install Wintun from Settings first.".to_string()
        })?;
        let api = Arc::new(unsafe { WintunApi::load(&dll)? });
        let name_w: Vec<u16> = ADAPTER_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let type_w: Vec<u16> = "BlockAds"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let guid = windows::core::GUID::from_u128(0x6e8a_1b3f_4d92_4120_91a7_3c18_5422_f002);

        let mut adapter = unsafe { (api.open_adapter)(name_w.as_ptr()) };
        if adapter == 0 {
            adapter = unsafe { (api.create_adapter)(name_w.as_ptr(), type_w.as_ptr(), &guid) };
        }
        if adapter == 0 {
            return Err("WintunCreateAdapter failed. Confirm antivirus is not blocking the signed Wintun driver.".into());
        }

        let session = unsafe { (api.start_session)(adapter, TUN_RING_CAPACITY) };
        if session == 0 {
            unsafe { (api.close_adapter)(adapter) };
            return Err("WintunStartSession failed.".into());
        }

        // Configure adapter IPv4 and point the /32 route for the virtual DNS server into TUN.
        if let Err(err) = configure_tun_interface() {
            unsafe {
                (api.end_session)(session);
                (api.close_adapter)(adapter);
            }
            return Err(err);
        }

        let running = Arc::new(AtomicBool::new(true));
        let send_lock = Arc::new(Mutex::new(()));
        let (tx, rx) = mpsc::sync_channel::<SendJob>(TUN_QUEUE_CAP);
        let rx = Arc::new(Mutex::new(rx));
        let mut threads = Vec::with_capacity(TUN_WORKERS + 1);

        for _ in 0..TUN_WORKERS {
            let worker_rx = Arc::clone(&rx);
            let worker_resolver = Arc::clone(&resolver);
            let worker_api = Arc::clone(&api);
            let worker_lock = Arc::clone(&send_lock);
            let worker_running = Arc::clone(&running);
            let worker_session = session;
            threads.push(thread::spawn(move || loop {
                if !worker_running.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(job) = worker_rx.lock().recv() else {
                    break;
                };
                let src_ip_str = std::net::Ipv4Addr::from(job.src_ip).to_string();
                let reply_dns =
                    worker_resolver.handle_with_port(&job.query, &src_ip_str, job.src_port, "TUN");
                if reply_dns.is_empty() {
                    continue;
                }
                let packet = build_ipv4_udp_reply(
                    job.dst_ip,
                    job.src_ip,
                    job.dst_port,
                    job.src_port,
                    &reply_dns,
                );
                send_tun_packet(&worker_api, worker_session, &worker_lock, &packet);
            }));
        }

        let pump_api = Arc::clone(&api);
        let pump_running = Arc::clone(&running);
        let pump_lock = Arc::clone(&send_lock);
        let pump_session = session;
        threads.push(thread::spawn(move || {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::System::Threading::WaitForSingleObject;

            let event =
                HANDLE(unsafe { (pump_api.get_read_wait_event)(pump_session) }
                    as *mut core::ffi::c_void);
            while pump_running.load(Ordering::Relaxed) {
                let mut pkt_size = 0u32;
                let ptr = unsafe { (pump_api.receive_packet)(pump_session, &mut pkt_size) };
                if ptr.is_null() {
                    unsafe {
                        let _ = WaitForSingleObject(event, 200);
                    }
                    continue;
                }
                let slice = unsafe { std::slice::from_raw_parts(ptr, pkt_size as usize) };
                if let Some(parsed) = parse_ipv4_udp_dns(slice) {
                    let job = SendJob {
                        src_ip: parsed.src_ip,
                        dst_ip: parsed.dst_ip,
                        src_port: parsed.src_port,
                        dst_port: parsed.dst_port,
                        query: parsed.payload.to_vec(),
                    };
                    if tx.try_send(job).is_err() {
                        // Drop on queue saturation instead of stalling the TUN ring.
                        let _ = &pump_lock;
                    }
                }
                unsafe { (pump_api.release_receive_packet)(pump_session, ptr) };
            }
        }));

        Ok(Self {
            running,
            threads,
            api,
            session,
            adapter,
        })
    }

    #[cfg(not(windows))]
    pub fn start(_resolver: Arc<Resolver>) -> Result<Self, String> {
        Err("Local VPN (Wintun) is only supported on Windows.".into())
    }

    fn shutdown(&mut self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        #[cfg(windows)]
        {
            for handle in self.threads.drain(..) {
                let _ = handle.join();
            }
            unsafe {
                (self.api.end_session)(self.session);
                (self.api.close_adapter)(self.adapter);
            }
        }
    }
}

impl Drop for WintunTunnel {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
fn send_tun_packet(api: &WintunApi, session: isize, lock: &Mutex<()>, packet: &[u8]) {
    let _guard = lock.lock();
    let dst = unsafe { (api.allocate_send_packet)(session, packet.len() as u32) };
    if dst.is_null() {
        return;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(packet.as_ptr(), dst, packet.len());
        (api.send_packet)(session, dst);
    }
}

#[cfg(windows)]
fn configure_tun_interface() -> Result<(), String> {
    // Disable DAD (DadTransmits=0) before assigning the address on the L3 TUN
    // interface so Windows promotes 10.177.0.2 to Preferred immediately instead
    // of lingering in Tentative state (which causes WSAEHOSTUNREACH / 10065).
    let cmd = format!(
        "$ErrorActionPreference = 'Stop'; \
         $alias = '{ADAPTER_NAME}'; \
         for ($i = 0; $i -lt 20; $i++) {{ \
           $ad = Get-NetAdapter -Name $alias -ErrorAction SilentlyContinue; \
           if ($ad) {{ break }}; \
           Start-Sleep -Milliseconds 100; \
         }}; \
         if (-not $ad) {{ throw 'Wintun adapter did not appear in Windows.' }}; \
         Set-NetIPInterface -InterfaceIndex $ad.ifIndex -AddressFamily IPv4 -DadTransmits 0 -RouterDiscovery Disabled -InterfaceMetric 5 -PolicyStore ActiveStore | Out-Null; \
         Get-NetIPAddress -InterfaceIndex $ad.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Remove-NetIPAddress -Confirm:$false -ErrorAction SilentlyContinue; \
         Get-NetRoute -InterfaceIndex $ad.ifIndex -DestinationPrefix '{TUN_DNS_IP}/32' -ErrorAction SilentlyContinue | Remove-NetRoute -Confirm:$false -ErrorAction SilentlyContinue; \
         New-NetIPAddress -InterfaceIndex $ad.ifIndex -IPAddress '{TUN_CLIENT_IP}' -PrefixLength 30 -PolicyStore ActiveStore | Out-Null; \
         New-NetRoute -InterfaceIndex $ad.ifIndex -DestinationPrefix '{TUN_DNS_IP}/32' -NextHop '0.0.0.0' -RouteMetric 1 -PolicyStore ActiveStore | Out-Null"
    );
    crate::platform::run_powershell(&cmd).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_builds_ipv4_udp_dns_packets() {
        let query = [0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let pkt = build_ipv4_udp_reply([10, 177, 0, 2], [10, 177, 0, 1], 53000, 53, &query);
        let parsed = parse_ipv4_udp_dns(&pkt).expect("valid IPv4/UDP DNS query");
        assert_eq!(parsed.src_ip, [10, 177, 0, 2]);
        assert_eq!(parsed.dst_ip, [10, 177, 0, 1]);
        assert_eq!(parsed.src_port, 53000);
        assert_eq!(parsed.dst_port, 53);
        assert_eq!(parsed.payload, &query);

        // Non-53 packets must be ignored.
        let non_dns = build_ipv4_udp_reply([10, 177, 0, 2], [10, 177, 0, 1], 53000, 443, &query);
        assert!(parse_ipv4_udp_dns(&non_dns).is_none());

        // IPv4 header checksum validates to zero when summing the full 20-byte header.
        assert_eq!(internet_checksum(sum_bytes(&pkt[..20])), 0);
    }
}
