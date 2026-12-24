use crate::util;
use std::path::Path;
use std::sync::OnceLock;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

fn normalize_app_name(name: &str) -> String {
    let mut n = name.trim().to_ascii_lowercase();
    if n.is_empty() {
        return n;
    }
    if !n.contains('.') {
        n.push_str(".exe");
    }
    n
}

pub fn normalize_apps(apps: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for app in apps {
        let n = normalize_app_name(app);
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

fn snapshot_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                out.push((entry.th32ProcessID, name));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

fn snapshot_has(names: &[String], exclude_pid: u32) -> bool {
    if names.is_empty() {
        return false;
    }
    snapshot_processes().into_iter().any(|(pid, name)| {
        pid != exclude_pid && names.iter().any(|n| name.eq_ignore_ascii_case(n))
    })
}

pub fn target_running(apps: &[String]) -> bool {
    if let Some(path) = util::env_var_any(&["SCREEN_ZH_FAKE_CAPY_FILE", "CAPY_ZH_FAKE_CAPY_FILE"]) {
        return Path::new(&path).exists();
    }
    if let Some(v) = util::env_var_any(&["SCREEN_ZH_FAKE_CAPY", "CAPY_ZH_FAKE_CAPY"]) {
        return v != "0";
    }
    let names = normalize_apps(apps);
    snapshot_has(&names, 0)
}

pub fn overlay_running() -> bool {
    snapshot_has(
        &[
            "win-screen-translator.exe".to_string(),
            "capy-zh-overlay.exe".to_string(),
        ],
        std::process::id(),
    )
}

pub fn process_name_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    snapshot_processes()
        .into_iter()
        .find(|(p, _)| *p == pid)
        .map(|(_, name)| name)
}

pub fn process_name_for_hwnd(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    process_name_for_pid(pid)
}

static EXCLUDE_APPS: OnceLock<Vec<String>> = OnceLock::new();

pub fn set_exclude_apps(apps: &[String]) {
    let _ = EXCLUDE_APPS.set(normalize_apps(apps));
}

pub fn is_excluded_hwnd(hwnd: HWND) -> bool {
    let Some(list) = EXCLUDE_APPS.get() else {
        return false;
    };
    if list.is_empty() {
        return false;
    }
    process_name_for_hwnd(hwnd)
        .map(|name| list.iter().any(|n| n.eq_ignore_ascii_case(&name)))
        .unwrap_or(false)
}

static AI_APPS: OnceLock<Vec<String>> = OnceLock::new();

pub fn set_ai_apps(apps: &[String]) {
    let _ = AI_APPS.set(normalize_apps(apps));
}

pub fn is_ai_app_hwnd(hwnd: HWND) -> bool {
    let Some(list) = AI_APPS.get() else {
        return false;
    };
    if list.is_empty() {
        return false;
    }
    process_name_for_hwnd(hwnd)
        .map(|name| list.iter().any(|n| n.eq_ignore_ascii_case(&name)))
        .unwrap_or(false)
}

static BROWSER_APPS: OnceLock<Vec<String>> = OnceLock::new();

pub fn set_browser_apps(apps: &[String]) {
    let _ = BROWSER_APPS.set(normalize_apps(apps));
}

pub fn is_browser_hwnd(hwnd: HWND) -> bool {
    let Some(list) = BROWSER_APPS.get() else {
        return false;
    };
    if list.is_empty() {
        return false;
    }
    process_name_for_hwnd(hwnd)
        .map(|name| list.iter().any(|n| n.eq_ignore_ascii_case(&name)))
        .unwrap_or(false)
}
