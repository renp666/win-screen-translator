use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    let dir = base.join("capy-zh-overlay");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn debug_dir() -> Option<PathBuf> {
    std::env::var_os("CAPY_ZH_OVERLAY_DEBUG_DIR").map(PathBuf::from)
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
