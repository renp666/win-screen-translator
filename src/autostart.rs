use anyhow::{anyhow, Result};
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "WinScreenTranslator";
const LEGACY_VALUE_NAME: &str = "CapyZhOverlay";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn delete_value(name: &str) -> Result<()> {
    let sub = wide(RUN_KEY);
    let name = wide(name);
    unsafe {
        let err = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), PCWSTR(name.as_ptr()));
        if err.is_ok() || err.0 == 2 {
            Ok(())
        } else {
            Err(anyhow!("RegDeleteKeyValueW failed: {}", err.0))
        }
    }
}

pub fn enable() -> Result<()> {
    let exe = std::env::current_exe()?;
    let value = format!("\"{}\" --watch", exe.to_string_lossy());
    let sub = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let data = wide(&value);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            PCWSTR(name.as_ptr()),
            REG_SZ.0,
            Some(data.as_ptr() as *const c_void),
            (data.len() * 2) as u32,
        )
        .ok()
        .map_err(|e| anyhow!("RegSetKeyValueW failed: {e}"))?;
    }
    let _ = delete_value(LEGACY_VALUE_NAME);
    Ok(())
}

pub fn disable() -> Result<()> {
    let new_result = delete_value(VALUE_NAME);
    let _ = delete_value(LEGACY_VALUE_NAME);
    new_result
}
