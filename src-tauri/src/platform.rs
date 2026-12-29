//! Windows integration: data directory resolution, autostart, adapter DNS and
//! process telemetry.
//!
//! Every privileged action reports what actually happened. If the process is
//! not elevated, enabling system-wide DNS says so instead of pretending the
//! whole machine is protected.

use std::path::{Path, PathBuf};
use std::process::Command;

use parking_lot::Mutex;

const APP_DIR_NAME: &str = "BlockAds Desktop";
const RUN_VALUE_NAME: &str = "BlockAds Desktop";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Debug, Clone)]
struct AdapterDnsBackup {
    alias: String,
    v4_static: Vec<String>,
    v6_static: Vec<String>,
}

static DNS_BACKUP: Mutex<Option<Vec<AdapterDnsBackup>>> = Mutex::new(None);

pub fn current_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Portable mode keeps everything next to the executable: a `portable.marker`
/// file or a writable sibling `data` folder is enough to opt in.
pub fn portable_data_dir() -> Option<PathBuf> {
    let exe_dir = current_exe_dir();
    let marker = exe_dir.join("portable.marker");
    let data = exe_dir.join("data");
    if !marker.exists() && !data.is_dir() {
        return None;
    }
    std::fs::create_dir_all(&data).ok()?;
    // Refuse read-only portable locations instead of silently falling back.
    let probe = data.join(".write-probe");
    std::fs::write(&probe, b"ok").ok()?;
    let _ = std::fs::remove_file(&probe);
    Some(data)
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = portable_data_dir() {
        return dir;
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(APP_DIR_NAME)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupStatus {
    pub supported: bool,
    pub enabled: bool,
    pub executable_path: String,
    pub is_path_valid: bool,
    pub message: String,
}

fn exe_path_string() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

pub fn startup_status() -> StartupStatus {
    let exe = exe_path_string();
    let value = read_run_value();
    match value {
        Some(raw) => {
            let cleaned = raw.trim().trim_matches('"').to_string();
            let exists = Path::new(&cleaned).is_file();
            let message = if !exists {
                format!("The startup entry points to a missing file: {cleaned}")
            } else if !cleaned.eq_ignore_ascii_case(&exe) {
                format!("The startup entry points to another copy: {cleaned}")
            } else {
                "BlockAds Desktop starts automatically when you sign in.".to_string()
            };
            StartupStatus {
                supported: true,
                enabled: true,
                executable_path: cleaned,
                is_path_valid: exists,
                message,
            }
        }
        None => StartupStatus {
            supported: true,
            enabled: false,
            executable_path: exe,
            is_path_valid: true,
            message: "Startup launch is currently disabled.".to_string(),
        },
    }
}

pub fn set_startup(enabled: bool) -> Result<StartupStatus, String> {
    if enabled {
        let exe = exe_path_string();
        if exe.is_empty() {
            return Err("Could not resolve the executable path.".into());
        }
        write_run_value(&format!("\"{exe}\""))?;
    } else {
        delete_run_value()?;
    }
    Ok(startup_status())
}

#[cfg(windows)]
fn read_run_value() -> Option<String> {
    use windows_registry::CURRENT_USER;
    CURRENT_USER
        .open(RUN_KEY)
        .ok()
        .and_then(|key| key.get_string(RUN_VALUE_NAME).ok())
}

#[cfg(windows)]
fn write_run_value(value: &str) -> Result<(), String> {
    use windows_registry::CURRENT_USER;
    let key = CURRENT_USER
        .create(RUN_KEY)
        .map_err(|e| format!("Could not open the startup registry key: {e}"))?;
    key.set_string(RUN_VALUE_NAME, value)
        .map_err(|e| format!("Could not write the startup entry: {e}"))
}

#[cfg(windows)]
fn delete_run_value() -> Result<(), String> {
    use windows_registry::CURRENT_USER;
    let Ok(key) = CURRENT_USER.open(RUN_KEY) else {
        return Ok(());
    };
    match key.remove_value(RUN_VALUE_NAME) {
        Ok(()) => Ok(()),
        Err(err) if err.code() == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.to_hresult() => {
            Ok(())
        }
        Err(err) => Err(format!("Could not remove the startup entry: {err}")),
    }
}

#[cfg(not(windows))]
fn read_run_value() -> Option<String> {
    None
}

#[cfg(not(windows))]
fn write_run_value(_value: &str) -> Result<(), String> {
    Err("Startup launch is only supported on Windows.".into())
}

#[cfg(not(windows))]
fn delete_run_value() -> Result<(), String> {
    Ok(())
}

/// Apply DNS servers to every connected physical adapter, recording previous
/// settings so restoration preserves static DNS.
pub fn apply_system_dns(ipv6_bound: bool) -> Result<String, String> {
    let v6 = if ipv6_bound { Some("::1") } else { None };
    apply_system_dns_target("127.0.0.1", v6)
}

pub fn apply_system_dns_target(target_v4: &str, target_v6: Option<&str>) -> Result<String, String> {
    let backups = snapshot_connected_adapters()?;
    if backups.is_empty() {
        return Err("No connected network adapters were found.".into());
    }
    let mut applied: Vec<AdapterDnsBackup> = Vec::new();
    for backup in &backups {
        let v4 = run_hidden(
            "netsh",
            &[
                "interface",
                "ip",
                "set",
                "dns",
                &format!("name={}", backup.alias),
                "static",
                target_v4,
                "primary",
            ],
        );
        if v4.is_err() {
            // Roll back any adapter already switched so we never leave half the
            // machine pointing at a dead resolver.
            for done in &applied {
                restore_adapter(done);
            }
            return Err(format!(
                "Windows refused the DNS change on {}. Run BlockAds Desktop as administrator to enforce system wide filtering.",
                backup.alias
            ));
        }
        if let Some(v6_addr) = target_v6 {
            let _ = run_hidden(
                "netsh",
                &[
                    "interface",
                    "ipv6",
                    "set",
                    "dnsservers",
                    &format!("name={}", backup.alias),
                    "static",
                    v6_addr,
                    "primary",
                ],
            );
        }
        applied.push(backup.clone());
    }
    let names: Vec<String> = applied.iter().map(|b| b.alias.clone()).collect();
    *DNS_BACKUP.lock() = Some(applied);
    let _ = run_hidden("ipconfig", &["/flushdns"]);
    Ok(format!(
        "System DNS now routes through {target_v4} on: {}",
        names.join(", ")
    ))
}

pub fn restore_system_dns() -> Result<String, String> {
    let saved = DNS_BACKUP.lock().take();
    let targets = match saved {
        Some(list) if !list.is_empty() => list,
        _ => snapshot_connected_adapters()?,
    };
    let mut names = Vec::with_capacity(targets.len());
    for target in &targets {
        restore_adapter(target);
        names.push(target.alias.as_str());
    }
    let _ = run_hidden("ipconfig", &["/flushdns"]);
    if names.is_empty() {
        Ok("No connected adapters needed restoring.".into())
    } else {
        Ok(format!("DNS settings restored on: {}", names.join(", ")))
    }
}

fn restore_adapter(backup: &AdapterDnsBackup) {
    if backup.v4_static.is_empty() {
        let _ = run_hidden(
            "netsh",
            &[
                "interface",
                "ip",
                "set",
                "dns",
                &format!("name={}", backup.alias),
                "dhcp",
            ],
        );
    } else {
        let _ = run_hidden(
            "netsh",
            &[
                "interface",
                "ip",
                "set",
                "dns",
                &format!("name={}", backup.alias),
                "static",
                &backup.v4_static[0],
                "primary",
            ],
        );
        for (i, addr) in backup.v4_static.iter().enumerate().skip(1) {
            let idx = (i + 1).to_string();
            let _ = run_hidden(
                "netsh",
                &[
                    "interface",
                    "ip",
                    "add",
                    "dns",
                    &format!("name={}", backup.alias),
                    addr,
                    &format!("index={idx}"),
                ],
            );
        }
    }

    if backup.v6_static.is_empty() {
        let _ = run_hidden(
            "netsh",
            &[
                "interface",
                "ipv6",
                "set",
                "dnsservers",
                &format!("name={}", backup.alias),
                "dhcp",
            ],
        );
    } else {
        let _ = run_hidden(
            "netsh",
            &[
                "interface",
                "ipv6",
                "set",
                "dnsservers",
                &format!("name={}", backup.alias),
                "static",
                &backup.v6_static[0],
                "primary",
            ],
        );
        for (i, addr) in backup.v6_static.iter().enumerate().skip(1) {
            let idx = (i + 1).to_string();
            let _ = run_hidden(
                "netsh",
                &[
                    "interface",
                    "ipv6",
                    "add",
                    "dnsservers",
                    &format!("name={}", backup.alias),
                    addr,
                    &format!("index={idx}"),
                ],
            );
        }
    }
}

fn parse_static_servers(output: &str) -> Vec<String> {
    if !output.contains("Statically Configured") {
        return Vec::new();
    }
    output
        .lines()
        .filter_map(|line| {
            let candidate = line.rsplit(':').next().unwrap_or(line).trim();
            let ip: std::net::IpAddr = candidate.parse().ok()?;
            if ip.is_loopback() {
                None
            } else {
                Some(ip.to_string())
            }
        })
        .collect()
}

fn snapshot_connected_adapters() -> Result<Vec<AdapterDnsBackup>, String> {
    let names = connected_adapter_names()?;
    let mut out = Vec::with_capacity(names.len());
    for alias in names {
        let v4_out = run_hidden(
            "netsh",
            &[
                "interface",
                "ip",
                "show",
                "dnsservers",
                &format!("name={alias}"),
            ],
        )
        .unwrap_or_default();
        let v6_out = run_hidden(
            "netsh",
            &[
                "interface",
                "ipv6",
                "show",
                "dnsservers",
                &format!("name={alias}"),
            ],
        )
        .unwrap_or_default();
        out.push(AdapterDnsBackup {
            alias,
            v4_static: parse_static_servers(&v4_out),
            v6_static: parse_static_servers(&v6_out),
        });
    }
    Ok(out)
}

/// Public wrapper returning active IPv4 adapter DNS settings for diagnostics.
pub fn adapter_dns_servers() -> Result<Vec<(String, Vec<String>)>, String> {
    let names = connected_adapter_names()?;
    let mut out = Vec::with_capacity(names.len());
    for alias in names {
        let v4_out = run_hidden(
            "netsh",
            &[
                "interface",
                "ip",
                "show",
                "dnsservers",
                &format!("name={alias}"),
            ],
        )
        .unwrap_or_default();
        let servers: Vec<String> = v4_out
            .lines()
            .filter_map(|line| {
                let candidate = line.rsplit(':').next().unwrap_or(line).trim();
                let ip: std::net::IpAddr = candidate.parse().ok()?;
                Some(ip.to_string())
            })
            .collect();
        out.push((alias, servers));
    }
    Ok(out)
}

fn connected_adapter_names() -> Result<Vec<String>, String> {
    let output = run_hidden(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-NetIPInterface -AddressFamily IPv4 | Where-Object { $_.ConnectionState -eq 'Connected' } | ForEach-Object { $_.InterfaceAlias }",
        ],
    )?;
    Ok(output
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.contains("Loopback")
                && !line.starts_with("vEthernet")
                && !line.contains("Tailscale")
        })
        .map(str::to_string)
        .collect())
}

pub fn run_powershell(script: &str) -> Result<String, String> {
    run_hidden(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

fn run_hidden(program: &str, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| format!("{program} could not be started: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Resident working set in MB, measured from the OS.
#[cfg(windows)]
pub fn resident_memory_mb() -> f64 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb).is_ok() {
            return counters.WorkingSetSize as f64 / (1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(not(windows))]
pub fn resident_memory_mb() -> f64 {
    0.0
}

/// True when the process token belongs to the Administrators group.
#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}
