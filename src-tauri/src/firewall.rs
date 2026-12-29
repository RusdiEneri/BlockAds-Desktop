//! Per-app Windows firewall powered by Windows Filtering Platform (WFP).
//!
//! Uses a dynamic session (`FWPM_SESSION_FLAG_DYNAMIC`) so Windows automatically
//! removes all block filters if the process exits unexpectedly or crashes.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallRule {
    pub id: String,
    pub app_name: String,
    pub app_path: String,
    pub enabled: bool,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallStatus {
    pub enabled: bool,
    pub enforced: bool,
    pub elevated: bool,
    pub active_filters: usize,
    pub message: String,
}

struct ActiveSession {
    #[cfg(windows)]
    handle: isize,
    filter_ids: Vec<u64>,
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
                FwpmEngineClose0, FwpmFilterDeleteById0,
            };
            let h = HANDLE(self.handle as *mut core::ffi::c_void);
            for id in self.filter_ids.drain(..) {
                let _ = FwpmFilterDeleteById0(h, id);
            }
            let _ = FwpmEngineClose0(h);
        }
    }
}

pub struct WfpController {
    session: Mutex<Option<ActiveSession>>,
}

impl Default for WfpController {
    fn default() -> Self {
        Self::new()
    }
}

impl WfpController {
    pub fn new() -> Self {
        Self {
            session: Mutex::new(None),
        }
    }

    pub fn clear(&self) {
        self.session.lock().take();
    }

    pub fn active_filter_count(&self) -> usize {
        self.session
            .lock()
            .as_ref()
            .map(|s| s.filter_ids.len())
            .unwrap_or(0)
    }

    #[cfg(windows)]
    pub fn sync(&self, enabled: bool, rules: &[FirewallRule]) -> FirewallStatus {
        let elevated = crate::platform::is_elevated();
        if !enabled {
            self.clear();
            return FirewallStatus {
                enabled: false,
                enforced: false,
                elevated,
                active_filters: 0,
                message: "Per-app firewall is paused. Saved rules are kept in SQLite.".into(),
            };
        }
        if !elevated {
            self.clear();
            return FirewallStatus {
                enabled: true,
                enforced: false,
                elevated: false,
                active_filters: 0,
                message: "Rules are saved, but WFP enforcement requires running BlockAds Desktop as administrator.".into(),
            };
        }

        // Replace dynamic session cleanly so removed/disabled rules disappear immediately.
        self.clear();
        let self_path = std::env::current_exe()
            .map(|p| p.display().to_string().to_ascii_lowercase())
            .unwrap_or_default();

        match apply_dynamic_filters(rules, &self_path) {
            Ok((handle, filter_ids, skipped)) => {
                let count = filter_ids.len();
                *self.session.lock() = Some(ActiveSession { handle, filter_ids });
                let message = if skipped > 0 {
                    format!("Enforcing {count} WFP block filters ({skipped} rule(s) skipped because executable path was missing or invalid).")
                } else if count == 0 {
                    "WFP firewall active. No apps are currently blocked.".into()
                } else {
                    format!("Enforcing {count} WFP block filters across IPv4 and IPv6.")
                };
                FirewallStatus {
                    enabled: true,
                    enforced: true,
                    elevated: true,
                    active_filters: count,
                    message,
                }
            }
            Err(err) => FirewallStatus {
                enabled: true,
                enforced: false,
                elevated: true,
                active_filters: 0,
                message: format!("Could not open WFP firewall session: {err}"),
            },
        }
    }

    #[cfg(not(windows))]
    pub fn sync(&self, enabled: bool, _rules: &[FirewallRule]) -> FirewallStatus {
        FirewallStatus {
            enabled,
            enforced: false,
            elevated: false,
            active_filters: 0,
            message: "Windows Filtering Platform is only available on Windows.".into(),
        }
    }
}

#[cfg(windows)]
fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn apply_dynamic_filters(
    rules: &[FirewallRule],
    self_path_lower: &str,
) -> Result<(isize, Vec<u64>, usize), String> {
    use windows::core::{GUID, PWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
        FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFreeMemory0,
        FwpmGetAppIdFromFileName0, FwpmSubLayerAdd0, FWPM_CONDITION_ALE_APP_ID, FWPM_FILTER0,
        FWPM_FILTER_CONDITION0, FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT,
        FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_SESSION0,
        FWPM_SESSION_FLAG_DYNAMIC, FWPM_SUBLAYER0, FWP_ACTION_BLOCK, FWP_BYTE_BLOB,
        FWP_BYTE_BLOB_TYPE, FWP_EMPTY, FWP_MATCH_EQUAL,
    };
    use windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT;

    const SUBLAYER_GUID: GUID = GUID::from_u128(0x4c1f_7d8a_91a2_4e35_8b40_7e1b_9f52_c101);

    let mut session_name = to_wide("BlockAds Desktop Firewall");
    let mut session = FWPM_SESSION0 {
        flags: FWPM_SESSION_FLAG_DYNAMIC,
        ..Default::default()
    };
    session.displayData.name = PWSTR(session_name.as_mut_ptr());

    let mut engine = HANDLE::default();
    let open_rc =
        unsafe { FwpmEngineOpen0(None, RPC_C_AUTHN_WINNT, None, Some(&session), &mut engine) };
    if open_rc != 0 {
        return Err(format!("FwpmEngineOpen0 failed with error 0x{open_rc:08X}"));
    }

    let mut sublayer_name = to_wide("BlockAds Per-App Rules");
    let mut sublayer = FWPM_SUBLAYER0 {
        subLayerKey: SUBLAYER_GUID,
        weight: 0x8000,
        ..Default::default()
    };
    sublayer.displayData.name = PWSTR(sublayer_name.as_mut_ptr());
    let sub_rc = unsafe { FwpmSubLayerAdd0(engine, &sublayer, None) };
    // FWP_E_ALREADY_EXISTS = 0x80320009
    if sub_rc != 0 && sub_rc != 0x8032_0009 {
        unsafe {
            let _ = FwpmEngineClose0(engine);
        }
        return Err(format!("FwpmSubLayerAdd0 failed with error 0x{sub_rc:08X}"));
    }

    let mut filter_ids = Vec::new();
    let mut skipped = 0usize;

    for rule in rules.iter().filter(|r| r.enabled) {
        let lower = rule.app_path.trim().to_ascii_lowercase();
        if lower.is_empty()
            || lower == self_path_lower
            || !std::path::Path::new(&rule.app_path).is_file()
        {
            skipped += 1;
            continue;
        }
        let wide_path = to_wide(&rule.app_path);
        let mut app_id_ptr: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
        let rc = unsafe {
            FwpmGetAppIdFromFileName0(PWSTR(wide_path.as_ptr() as *mut u16), &mut app_id_ptr)
        };
        if rc != 0 || app_id_ptr.is_null() {
            skipped += 1;
            continue;
        }

        for (layer_name, layer_key) in [
            ("IPv4", FWPM_LAYER_ALE_AUTH_CONNECT_V4),
            ("IPv6", FWPM_LAYER_ALE_AUTH_CONNECT_V6),
        ] {
            let mut label = to_wide(&format!("BlockAds Block {} ({layer_name})", rule.app_name));
            let mut cond = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_ALE_APP_ID,
                matchType: FWP_MATCH_EQUAL,
                ..Default::default()
            };
            cond.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
            cond.conditionValue.Anonymous.byteBlob = app_id_ptr;

            let mut filter = FWPM_FILTER0 {
                layerKey: layer_key,
                subLayerKey: SUBLAYER_GUID,
                flags: FWPM_FILTER_FLAG_CLEAR_ACTION_RIGHT,
                numFilterConditions: 1,
                filterCondition: &mut cond,
                ..Default::default()
            };
            filter.displayData.name = PWSTR(label.as_mut_ptr());
            filter.weight.r#type = FWP_EMPTY;
            filter.action.r#type = FWP_ACTION_BLOCK;

            let mut fid = 0u64;
            let add_rc = unsafe { FwpmFilterAdd0(engine, &filter, None, Some(&mut fid)) };
            if add_rc == 0 {
                filter_ids.push(fid);
            }
        }

        unsafe {
            FwpmFreeMemory0(
                (&mut app_id_ptr as *mut *mut FWP_BYTE_BLOB) as *mut *mut core::ffi::c_void,
            );
        }
    }

    Ok((engine.0 as isize, filter_ids, skipped))
}

/// Normalize and validate an executable path before storing a firewall rule.
pub fn validate_app_path(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Executable path cannot be empty.".into());
    }
    let path = std::path::Path::new(trimmed);
    if !path.is_absolute() {
        return Err("Provide a full executable path (for example C:\\Program Files\\...).".into());
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| !e.eq_ignore_ascii_case("exe"))
        .unwrap_or(true)
    {
        return Err("Firewall rules target Windows .exe files.".into());
    }
    if let Ok(self_exe) = std::env::current_exe() {
        if trimmed.eq_ignore_ascii_case(&self_exe.display().to_string()) {
            return Err("Blocking BlockAds Desktop itself is disabled to prevent lockouts.".into());
        }
    }
    let app_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("app.exe")
        .to_string();
    Ok((app_name, trimmed.to_string()))
}
