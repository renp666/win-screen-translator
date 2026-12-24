use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

fn snapshot_has(names: &[&str], exclude_pid: u32) -> bool {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID != exclude_pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    if names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
                        found = true;
                        break;
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

pub fn is_running() -> bool {
    if let Ok(path) = std::env::var("CAPY_ZH_FAKE_CAPY_FILE") {
        return std::path::Path::new(&path).exists();
    }
    if let Ok(v) = std::env::var("CAPY_ZH_FAKE_CAPY") {
        return v != "0";
    }
    snapshot_has(&["Capy.exe", "Capy"], 0)
}

pub fn overlay_running() -> bool {
    snapshot_has(&["capy-zh-overlay.exe"], std::process::id())
}
