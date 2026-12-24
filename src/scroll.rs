use anyhow::Result;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, WH_MOUSE_LL, WM_MOUSEHWHEEL,
    WM_MOUSEWHEEL,
};

static START: OnceLock<Instant> = OnceLock::new();
static LAST_WHEEL_MS: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
            let start = START.get_or_init(Instant::now);
            let ms = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
            LAST_WHEEL_MS.store(ms.max(1), Ordering::Relaxed);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

pub fn install() -> Result<HHOOK> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse_hook),
            Some(HINSTANCE(hinstance.0)),
            0,
        )?;
        Ok(hook)
    }
}

pub fn uninstall(hook: HHOOK) {
    unsafe {
        let _ = UnhookWindowsHookEx(hook);
    }
}

pub fn is_scrolling(window_ms: u64) -> bool {
    let last = LAST_WHEEL_MS.load(Ordering::Relaxed);
    if last == 0 {
        return false;
    }
    let start = START.get_or_init(Instant::now);
    let now = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
    now.saturating_sub(last) <= window_ms
}
