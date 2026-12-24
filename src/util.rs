use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Windows 屏幕翻译";
pub const APP_SLUG: &str = "win-screen-translator";
pub const LEGACY_SLUG: &str = "capy-zh-overlay";

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    let dir = base.join(APP_SLUG);
    let legacy = base.join(LEGACY_SLUG);
    if !dir.exists() && legacy.exists() {
        if fs::rename(&legacy, &dir).is_err() {
            let _ = fs::create_dir_all(&dir);
            for name in ["config.json", "state.json", "cache.json", "hint_shown", "custom-dict.json"] {
                let src = legacy.join(name);
                let dst = dir.join(name);
                if src.exists() && !dst.exists() {
                    let _ = fs::copy(&src, &dst);
                }
            }
        }
    }
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn env_var_any(names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| std::env::var(name).ok())
}

pub fn debug_dir() -> Option<PathBuf> {
    env_var_any(&["SCREEN_ZH_OVERLAY_DEBUG_DIR", "CAPY_ZH_OVERLAY_DEBUG_DIR"]).map(PathBuf::from)
}

pub fn log_line(msg: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{secs}] {msg}");
    if cfg!(debug_assertions) {
        eprintln!("{line}");
    }
    let path = app_data_dir().join("overlay.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}
