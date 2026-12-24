use crate::capy;
use crate::config;
use crate::util;
use anyhow::Result;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

pub fn spawn() {
    if let Ok(exe) = std::env::current_exe() {
        if let Err(e) = Command::new(exe).arg("--watch").spawn() {
            util::log_line(&format!("failed to spawn watchdog: {e}"));
        }
    }
}

fn launch_overlay() {
    match std::env::current_exe() {
        Ok(exe) => match Command::new(exe).spawn() {
            Ok(_) => util::log_line("watchdog: launched overlay"),
            Err(e) => util::log_line(&format!("watchdog: failed to launch overlay: {e}")),
        },
        Err(e) => util::log_line(&format!("watchdog: current_exe failed: {e}")),
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\WinScreenTranslatorWatchdogMutex"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
    }
    let cfg = config::load_config();
    let mut follow = cfg.follow_capy;
    let mut follow_apps = cfg.follow_apps;
    if !follow {
        util::log_line("watchdog: follow target apps disabled; exiting");
        return Ok(());
    }
    util::log_line(&format!(
        "watchdog: started (targets: {})",
        capy::normalize_apps(&follow_apps).join(", ")
    ));
    let mut was_running = capy::target_running(&follow_apps);
    if was_running && !capy::overlay_running() {
        launch_overlay();
    }
    let mut last_config_check = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if last_config_check.elapsed() >= Duration::from_secs(2) {
            last_config_check = Instant::now();
            let cfg = config::load_config();
            follow = cfg.follow_capy;
            follow_apps = cfg.follow_apps;
            if !follow {
                util::log_line("watchdog: follow target apps disabled; exiting");
                return Ok(());
            }
        }
        let running = capy::target_running(&follow_apps);
        if running && !was_running {
            util::log_line("watchdog: target app started");
            if !capy::overlay_running() {
                launch_overlay();
            }
        } else if !running && was_running {
            util::log_line("watchdog: target apps exited");
        }
        was_running = running;
    }
}
