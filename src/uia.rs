use crate::util;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_EditControlTypeId,
};

pub fn edit_rects(hwnd: HWND) -> Vec<(i32, i32, i32, i32)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(e) => {
                util::log_line(&format!("UIA CoCreateInstance failed: {e}"));
                return Vec::new();
            }
        };
        let root = match uia.ElementFromHandle(hwnd) {
            Ok(r) => r,
            Err(e) => {
                util::log_line(&format!("UIA ElementFromHandle failed: {e}"));
                return Vec::new();
            }
        };
        let mut var = VARIANT::default();
        (*var.Anonymous.Anonymous).vt = VT_I4;
        (*var.Anonymous.Anonymous).Anonymous.lVal = UIA_EditControlTypeId.0;
        let cond = match uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &var) {
            Ok(c) => c,
            Err(e) => {
                util::log_line(&format!("UIA CreatePropertyCondition failed: {e}"));
                return Vec::new();
            }
        };
        let arr = match root.FindAll(TreeScope_Descendants, &cond) {
            Ok(a) => a,
            Err(e) => {
                util::log_line(&format!("UIA FindAll failed: {e}"));
                return Vec::new();
            }
        };
        let len = arr.Length().unwrap_or(0);
        let mut rects = Vec::new();
        for i in 0..len {
            let Ok(el) = arr.GetElement(i) else {
                continue;
            };
            if let Ok(off) = el.CurrentIsOffscreen() {
                if off.as_bool() {
                    continue;
                }
            }
            if let Ok(r) = el.CurrentBoundingRectangle() {
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                if w >= 40 && h >= 16 {
                    rects.push((r.left, r.top, w, h));
                }
            }
        }
        if !rects.is_empty() {
            util::log_line(&format!("UIA edit controls: {} (found {})", rects.len(), len));
        }
        rects
    }
}
