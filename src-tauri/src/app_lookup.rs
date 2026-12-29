//! Read-only Windows socket-to-process attribution using IpHelper tables.
//! Works without elevation or drivers for both loopback DNS and Wintun TUN traffic.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCandidate {
    pub app_name: String,
    pub app_path: String,
}

type PidCacheEntry = (String, String, Instant);
static PID_CACHE: Mutex<Option<HashMap<u32, PidCacheEntry>>> = Mutex::new(None);
const PID_TTL: Duration = Duration::from_secs(15);

/// Resolve `(exe_name, exe_path)` for the local socket matching `(client_ip, client_port, protocol)`.
/// Returns empty strings when the owner cannot be determined (for example short-lived probes).
#[cfg(windows)]
pub fn resolve_owner(client_ip: &str, client_port: u16, protocol: &str) -> (String, String) {
    if client_port == 0 {
        return (String::new(), String::new());
    }
    let ip: IpAddr = match client_ip.split_whitespace().next().unwrap_or("").parse() {
        Ok(addr) => addr,
        Err(_) => return (String::new(), String::new()),
    };
    let is_tcp = protocol.eq_ignore_ascii_case("TCP");
    let pid = match (is_tcp, ip) {
        (false, IpAddr::V4(v4)) => find_udp4_pid(v4.octets(), client_port),
        (false, IpAddr::V6(v6)) => find_udp6_pid(v6.octets(), client_port),
        (true, IpAddr::V4(v4)) => find_tcp4_pid(v4.octets(), client_port),
        (true, IpAddr::V6(v6)) => find_tcp6_pid(v6.octets(), client_port),
    };
    match pid {
        Some(pid) if pid > 4 => pid_to_app(pid),
        _ => (String::new(), String::new()),
    }
}

#[cfg(not(windows))]
pub fn resolve_owner(_client_ip: &str, _client_port: u16, _protocol: &str) -> (String, String) {
    (String::new(), String::new())
}

/// Return active applications that currently own UDP or TCP sockets on Windows.
#[cfg(windows)]
pub fn list_running_apps() -> Vec<AppCandidate> {
    let self_path = std::env::current_exe()
        .map(|p| p.display().to_string().to_ascii_lowercase())
        .unwrap_or_default();
    let mut pids = HashSet::new();
    collect_socket_pids(&mut pids);

    let mut seen_paths = HashSet::new();
    let mut apps = Vec::new();
    for pid in pids {
        if pid <= 4 {
            continue;
        }
        let (name, path) = pid_to_app(pid);
        if name.is_empty() || path.is_empty() {
            continue;
        }
        let key = path.to_ascii_lowercase();
        if key == self_path || !seen_paths.insert(key) {
            continue;
        }
        apps.push(AppCandidate {
            app_name: name,
            app_path: path,
        });
    }
    apps.sort_by(|a, b| {
        a.app_name
            .to_ascii_lowercase()
            .cmp(&b.app_name.to_ascii_lowercase())
    });
    apps
}

#[cfg(not(windows))]
pub fn list_running_apps() -> Vec<AppCandidate> {
    Vec::new()
}

#[cfg(windows)]
fn pid_to_app(pid: u32) -> (String, String) {
    {
        let mut guard = PID_CACHE.lock();
        let map = guard.get_or_insert_with(HashMap::new);
        if let Some((name, path, at)) = map.get(&pid) {
            if at.elapsed() < PID_TTL {
                return (name.clone(), path.clone());
            }
        }
    }

    let path = query_process_path(pid).unwrap_or_default();
    let name = if path.is_empty() {
        String::new()
    } else {
        Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    };

    if !name.is_empty() {
        let mut guard = PID_CACHE.lock();
        let map = guard.get_or_insert_with(HashMap::new);
        if map.len() > 1024 {
            map.retain(|_, (_, _, at)| at.elapsed() < PID_TTL);
        }
        map.insert(pid, (name.clone(), path.clone(), Instant::now()));
    }
    (name, path)
}

#[cfg(windows)]
fn query_process_path(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        res.ok()?;
        Some(String::from_utf16_lossy(&buf[..size as usize]))
    }
}

#[cfg(windows)]
fn port_from_network_dword(raw: u32) -> u16 {
    u16::from_be((raw & 0xFFFF) as u16)
}

#[cfg(windows)]
fn find_udp4_pid(ip: [u8; 4], port: u16) -> Option<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedUdpTable, MIB_UDPTABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let buf = fetch_table(|ptr, size| unsafe {
        GetExtendedUdpTable(ptr, size, false, AF_INET.0 as u32, UDP_TABLE_OWNER_PID, 0)
    })?;
    let target_addr = u32::from_ne_bytes(ip);
    let mut wildcard_pid = None;
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if port_from_network_dword(row.dwLocalPort) != port {
                continue;
            }
            if row.dwLocalAddr == target_addr {
                return Some(row.dwOwningPid);
            }
            if row.dwLocalAddr == 0 {
                wildcard_pid = Some(row.dwOwningPid);
            }
        }
    }
    wildcard_pid
}

#[cfg(windows)]
fn find_udp6_pid(ip: [u8; 16], port: u16) -> Option<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedUdpTable, MIB_UDP6TABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
    };
    use windows::Win32::Networking::WinSock::AF_INET6;

    let buf = fetch_table(|ptr, size| unsafe {
        GetExtendedUdpTable(ptr, size, false, AF_INET6.0 as u32, UDP_TABLE_OWNER_PID, 0)
    })?;
    let mut wildcard_pid = None;
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if port_from_network_dword(row.dwLocalPort) != port {
                continue;
            }
            if row.ucLocalAddr == ip {
                return Some(row.dwOwningPid);
            }
            if row.ucLocalAddr == [0u8; 16] {
                wildcard_pid = Some(row.dwOwningPid);
            }
        }
    }
    wildcard_pid
}

#[cfg(windows)]
fn find_tcp4_pid(ip: [u8; 4], port: u16) -> Option<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let buf = fetch_table(|ptr, size| unsafe {
        GetExtendedTcpTable(
            ptr,
            size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    })?;
    let target_addr = u32::from_ne_bytes(ip);
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if port_from_network_dword(row.dwLocalPort) == port && row.dwLocalAddr == target_addr {
                return Some(row.dwOwningPid);
            }
        }
    }
    None
}

#[cfg(windows)]
fn find_tcp6_pid(ip: [u8; 16], port: u16) -> Option<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    };
    use windows::Win32::Networking::WinSock::AF_INET6;

    let buf = fetch_table(|ptr, size| unsafe {
        GetExtendedTcpTable(
            ptr,
            size,
            false,
            AF_INET6.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    })?;
    unsafe {
        let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if port_from_network_dword(row.dwLocalPort) == port && row.ucLocalAddr == ip {
                return Some(row.dwOwningPid);
            }
        }
    }
    None
}

#[cfg(windows)]
fn collect_socket_pids(out: &mut HashSet<u32>) {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        MIB_UDP6TABLE_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
        UDP_TABLE_OWNER_PID,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    if let Some(buf) = fetch_table(|ptr, size| unsafe {
        GetExtendedUdpTable(ptr, size, false, AF_INET.0 as u32, UDP_TABLE_OWNER_PID, 0)
    }) {
        unsafe {
            let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
            let rows =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.insert(row.dwOwningPid);
            }
        }
    }
    if let Some(buf) = fetch_table(|ptr, size| unsafe {
        GetExtendedUdpTable(ptr, size, false, AF_INET6.0 as u32, UDP_TABLE_OWNER_PID, 0)
    }) {
        unsafe {
            let table = &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
            let rows =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.insert(row.dwOwningPid);
            }
        }
    }
    if let Some(buf) = fetch_table(|ptr, size| unsafe {
        GetExtendedTcpTable(
            ptr,
            size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    }) {
        unsafe {
            let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let rows =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.insert(row.dwOwningPid);
            }
        }
    }
    if let Some(buf) = fetch_table(|ptr, size| unsafe {
        GetExtendedTcpTable(
            ptr,
            size,
            false,
            AF_INET6.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    }) {
        unsafe {
            let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
            let rows =
                std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            for row in rows {
                out.insert(row.dwOwningPid);
            }
        }
    }
}

#[cfg(windows)]
fn fetch_table(
    mut call: impl FnMut(Option<*mut core::ffi::c_void>, *mut u32) -> u32,
) -> Option<Vec<u8>> {
    let mut size: u32 = 0;
    let _ = call(None, &mut size);
    if size == 0 {
        return None;
    }
    // Allocate a small buffer margin because socket tables change continuously.
    let mut buf = vec![0u64; (size as usize + 1024).div_ceil(8)];
    for _ in 0..3 {
        let mut needed = (buf.len() * 8) as u32;
        let rc = call(
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            &mut needed,
        );
        if rc == 0 {
            let bytes = buf.len() * 8;
            let mut out = Vec::with_capacity(bytes);
            unsafe {
                std::ptr::copy_nonoverlapping(buf.as_ptr() as *const u8, out.as_mut_ptr(), bytes);
                out.set_len(bytes);
            }
            return Some(out);
        }
        if rc == 122 {
            // ERROR_INSUFFICIENT_BUFFER
            buf.resize((needed as usize + 1024).div_ceil(8), 0);
            continue;
        }
        return None;
    }
    None
}
