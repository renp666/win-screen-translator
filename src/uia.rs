use crate::util;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, VARIANT_BOOL, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
    SAFEARRAY,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationScrollPattern, IUIAutomationStructureChangedEventHandler,
    IUIAutomationStructureChangedEventHandler_Impl, IUIAutomationValuePattern, StructureChangeType,
    TreeScope_Descendants, TreeScope_Subtree, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_GroupControlTypeId, UIA_IsScrollPatternAvailablePropertyId,
    UIA_ListControlTypeId, UIA_MenuControlTypeId, UIA_PaneControlTypeId, UIA_ScrollPatternId,
    UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetCursorPos, GetWindowTextW, MsgWaitForMultipleObjects, PeekMessageW,
    PostThreadMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT, WM_APP,
};

type Rect = (i32, i32, i32, i32);

pub fn edit_rects(hwnd: HWND) -> Vec<Rect> {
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
        let cond = match control_type_condition(&uia, UIA_EditControlTypeId.0) {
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
                    let mut empty_value = false;
                    if let Ok(vp) =
                        el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    {
                        if let Ok(v) = vp.CurrentValue() {
                            if v.to_string().trim().is_empty() {
                                empty_value = true;
                            }
                        }
                    }
                    if !empty_value {
                        rects.push((r.left, r.top, w, h));
                    }
                }
            }
        }
        if !rects.is_empty() {
            util::log_line(&format!("UIA edit controls: {} (found {})", rects.len(), len));
        }
        rects
    }
}

fn control_type_condition(uia: &IUIAutomation, id: i32) -> windows::core::Result<IUIAutomationCondition> {
    unsafe {
        let mut var = VARIANT::default();
        (*var.Anonymous.Anonymous).vt = VT_I4;
        (*var.Anonymous.Anonymous).Anonymous.lVal = id;
        uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &var)
    }
}

fn build_container_condition(uia: &IUIAutomation) -> windows::core::Result<IUIAutomationCondition> {
    unsafe {
        let group = control_type_condition(uia, UIA_GroupControlTypeId.0)?;
        let pane = control_type_condition(uia, UIA_PaneControlTypeId.0)?;
        let document = control_type_condition(uia, UIA_DocumentControlTypeId.0)?;
        let cond = uia.CreateOrCondition(&group, &pane)?;
        uia.CreateOrCondition(&cond, &document)
    }
}

fn rect_contains(outer: &Rect, inner: &Rect) -> bool {
    inner.0 >= outer.0
        && inner.1 >= outer.1
        && inner.0 + inner.2 <= outer.0 + outer.2
        && inner.1 + inner.3 <= outer.1 + outer.3
}

fn has_settings_ui(uia: &IUIAutomation, root: &IUIAutomationElement) -> bool {
    unsafe {
        let Ok(cond) = uia.CreateTrueCondition() else {
            return false;
        };
        let Ok(arr) = root.FindAll(TreeScope_Descendants, &cond) else {
            return false;
        };
        let len = arr.Length().unwrap_or(0);
        for i in 0..len {
            let Ok(el) = arr.GetElement(i) else {
                continue;
            };
            let name = el
                .CurrentName()
                .map(|b| b.to_string())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name.contains("search settings")
                || name.contains("settings search results")
                || name.contains("搜索设置")
            {
                return true;
            }
        }
        false
    }
}

fn compute_ai_output_rects(hwnd: HWND, window_rect: Rect) -> Vec<Rect> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(e) => {
                util::log_line(&format!("UIA AI CoCreateInstance failed: {e}"));
                return Vec::new();
            }
        };
        let root = match uia.ElementFromHandle(hwnd) {
            Ok(r) => r,
            Err(e) => {
                util::log_line(&format!("UIA AI ElementFromHandle failed: {e}"));
                return Vec::new();
            }
        };
        if has_settings_ui(&uia, &root) {
            return Vec::new();
        }
        let cond = match build_container_condition(&uia) {
            Ok(c) => c,
            Err(e) => {
                util::log_line(&format!("UIA AI condition failed: {e}"));
                return Vec::new();
            }
        };
        let arr = match root.FindAll(TreeScope_Descendants, &cond) {
            Ok(a) => a,
            Err(e) => {
                util::log_line(&format!("UIA AI FindAll failed: {e}"));
                return Vec::new();
            }
        };
        let (wx, wy, ww, wh) = window_rect;
        if ww <= 0 || wh <= 0 {
            return Vec::new();
        }
        let min_w = (ww as f32 * 0.30) as i32;
        let min_h = (wh as f32 * 0.25) as i32;
        let max_w = (ww as f32 * 0.95) as i32;
        let max_h = (wh as f32 * 0.95) as i32;
        let len = arr.Length().unwrap_or(0);
        let mut candidates: Vec<Rect> = Vec::new();
        for i in 0..len {
            let Ok(el) = arr.GetElement(i) else {
                continue;
            };
            if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                continue;
            }
            let Ok(r) = el.CurrentBoundingRectangle() else {
                continue;
            };
            let x = r.left;
            let y = r.top;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w < min_w || h < min_h || w < 80 || h < 80 {
                continue;
            }
            if w >= max_w && h >= max_h {
                continue;
            }
            let ix1 = x.max(wx);
            let iy1 = y.max(wy);
            let ix2 = (x + w).min(wx + ww);
            let iy2 = (y + h).min(wy + wh);
            if ix2 <= ix1 || iy2 <= iy1 {
                continue;
            }
            let rect = (ix1, iy1, ix2 - ix1, iy2 - iy1);
            let class = el.CurrentClassName().map(|b| b.to_string()).unwrap_or_default();
            let class_match = class.contains("overflow-y-auto")
                || class.contains("overflow-auto")
                || class.contains("scroll");
            let mut scrollable = class_match;
            if !scrollable {
                if let Ok(sp) = el.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) {
                    if sp.CurrentVerticallyScrollable().map(|b| b.as_bool()).unwrap_or(false) {
                        let view = sp.CurrentVerticalViewSize().unwrap_or(100.0);
                        if view < 95.0 {
                            scrollable = true;
                        }
                    }
                }
            }
            if scrollable {
                candidates.push(rect);
            }
        }
        candidates.sort_by_key(|r| -(r.2 as i64 * r.3 as i64));
        candidates.dedup();
        let mut rects: Vec<Rect> = Vec::new();
        for rect in candidates {
            if rects.iter().any(|outer| rect_contains(outer, &rect)) {
                continue;
            }
            rects.push(rect);
            if rects.len() >= 2 {
                break;
            }
        }
        rects
    }
}

fn is_popup_class(class: &str) -> bool {
    let lower = class.to_ascii_lowercase();
    lower.contains("bg-popover")
        && (lower.contains("shadow-overlay")
            || lower.contains("max-h-(--menu-cap)")
            || lower.contains("max-h-[min(60dvh"))
}

fn is_side_pane_class(class: &str) -> bool {
    let lower = class.to_ascii_lowercase();
    lower.contains("min-w-0") && lower.contains("flex-1") && lower.contains("flex-col")
}

fn build_popup_condition(uia: &IUIAutomation) -> windows::core::Result<IUIAutomationCondition> {
    unsafe {
        let list = control_type_condition(uia, UIA_ListControlTypeId.0)?;
        let menu = control_type_condition(uia, UIA_MenuControlTypeId.0)?;
        let group = control_type_condition(uia, UIA_GroupControlTypeId.0)?;
        let cond = uia.CreateOrCondition(&list, &menu)?;
        uia.CreateOrCondition(&cond, &group)
    }
}

pub fn popup_rects(hwnd: HWND, window_rect: Rect, ai_rects: &[Rect]) -> Vec<Rect> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(_) => return Vec::new(),
        };
        let root = match uia.ElementFromHandle(hwnd) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let cond = match build_popup_condition(&uia) {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };
        let arr = match root.FindAll(TreeScope_Descendants, &cond) {
            Ok(a) => a,
            Err(_) => return Vec::new(),
        };
        let (wx, wy, ww, wh) = window_rect;
        if ww <= 0 || wh <= 0 {
            return Vec::new();
        }
        let window_area = ww as i64 * wh as i64;
        let max_w = ww * 3 / 4;
        let max_h = wh * 4 / 5;
        let len = arr.Length().unwrap_or(0);
        let mut rects: Vec<Rect> = Vec::new();
        for i in 0..len {
            let Ok(el) = arr.GetElement(i) else {
                continue;
            };
            if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                continue;
            }
            let class = el.CurrentClassName().map(|b| b.to_string()).unwrap_or_default();
            let popup = is_popup_class(&class);
            let side_pane = is_side_pane_class(&class);
            if !popup && !side_pane {
                continue;
            }
            let Ok(r) = el.CurrentBoundingRectangle() else {
                continue;
            };
            let x = r.left;
            let y = r.top;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w < 80 || h < 40 {
                continue;
            }
            if popup
                && (w > max_w || h > max_h || w as i64 * h as i64 > window_area / 2)
            {
                continue;
            }
            if side_pane {
                if w < 200
                    || h < 200
                    || w > max_w
                    || h > wh * 9 / 10
                    || w as i64 * h as i64 > window_area * 3 / 4
                {
                    continue;
                }
                let contained = ai_rects.iter().any(|&(ax, ay, aw, ah)| {
                    x >= ax
                        && y >= ay
                        && x + w <= ax + aw
                        && y + h <= ay + ah
                        && x > ax + aw / 2
                        && w < aw * 4 / 5
                });
                if !contained {
                    continue;
                }
            }
            let ix1 = (x - 6).max(wx);
            let iy1 = (y - 6).max(wy);
            let ix2 = (x + w + 6).min(wx + ww);
            let iy2 = (y + h + 6).min(wy + wh);
            if ix2 <= ix1 || iy2 <= iy1 {
                continue;
            }
            rects.push((ix1, iy1, ix2 - ix1, iy2 - iy1));
        }
        rects.sort_by_key(|r| -(r.2 as i64 * r.3 as i64));
        rects.dedup();
        rects.truncate(8);
        rects
    }
}

fn subtract_rect(outer: Rect, cut: Rect) -> Vec<Rect> {
    let (ox, oy, ow, oh) = outer;
    let (cx, cy, cw, ch) = cut;
    let ox2 = ox + ow;
    let oy2 = oy + oh;
    let cx2 = cx + cw;
    let cy2 = cy + ch;
    let ix1 = ox.max(cx);
    let iy1 = oy.max(cy);
    let ix2 = ox2.min(cx2);
    let iy2 = oy2.min(cy2);
    if ix2 <= ix1 || iy2 <= iy1 {
        return vec![outer];
    }
    let mut out = Vec::new();
    if iy1 > oy {
        out.push((ox, oy, ow, iy1 - oy));
    }
    if iy2 < oy2 {
        out.push((ox, iy2, ow, oy2 - iy2));
    }
    if ix1 > ox {
        out.push((ox, iy1, ix1 - ox, iy2 - iy1));
    }
    if ix2 < ox2 {
        out.push((ix2, iy1, ox2 - ix2, iy2 - iy1));
    }
    out
}

pub fn subtract_rects(rects: &[Rect], cuts: &[Rect]) -> Vec<Rect> {
    let mut current: Vec<Rect> = rects.to_vec();
    for &cut in cuts {
        let mut next = Vec::new();
        for &rect in &current {
            next.extend(subtract_rect(rect, cut));
        }
        current = next;
    }
    current
}

#[derive(Clone)]
struct AiCacheEntry {
    window_rect: Rect,
    title: String,
    rects: Vec<Rect>,
    at: Instant,
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

static AI_CACHE: OnceLock<Mutex<HashMap<isize, AiCacheEntry>>> = OnceLock::new();


const SPECIAL_CLASS_PATTERNS: &[&str] = &[
    "overviewtable",
    "react-directory-row",
    "react-directory-commit",
    "directory-row",
    "directory-tree",
    "react-tree",
    "treeview",
    "file-tree",
    "tree-view",
    "file-list",
    "repo-file-list",
    "explorer-view",
    "file-explorer",
    "react-code",
    "react-line-numbers",
    "reactblob",
    "react-blob",
    "blobcontent",
    "blob-code",
    "blob-wrapper",
    "highlight",
    "hljs",
    "shiki",
    "prism-code",
    "code-block",
    "code-line",
    "code-lines",
    "code-viewer",
    "code-editor",
    "source-code",
    "codemirror",
    "cm-editor",
    "cm-content",
    "cm-scroller",
    "monaco-editor",
    "ace_editor",
    "ace_content",
    "scintilla",
    "editorcomponent",
    "xterm",
    "termcontrol",
    "terminal",
    "console-output",
    "console-view",
    "log-viewer",
    "json-viewer",
    "diff-view",
    "react-diff-view",
];

fn is_special_class(class: &str) -> bool {
    for token in class.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if lower.contains("--") || lower.contains('[') || lower.contains("var(") {
            continue;
        }
        for p in SPECIAL_CLASS_PATTERNS {
            if lower == *p
                || lower.starts_with(&format!("{p}-"))
                || lower.starts_with(&format!("{p}_"))
                || lower.ends_with(p)
                || lower.contains(&format!("{p}-"))
                || lower.contains(&format!("{p}_"))
            {
                return true;
            }
        }
    }
    false
}

fn is_special_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("folders and files")
        || lower.contains("repository files")
        || lower.contains("file tree")
        || lower.contains("file list")
        || lower.contains("file content")
}

fn compute_special_rects(hwnd: HWND, window_rect: Rect) -> Vec<Rect> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(e) => {
                util::log_line(&format!("UIA special CoCreateInstance failed: {e}"));
                return Vec::new();
            }
        };
        let root = match uia.ElementFromHandle(hwnd) {
            Ok(r) => r,
            Err(e) => {
                util::log_line(&format!("UIA special ElementFromHandle failed: {e}"));
                return Vec::new();
            }
        };
        let cond = match uia.CreateTrueCondition() {
            Ok(c) => c,
            Err(e) => {
                util::log_line(&format!("UIA special condition failed: {e}"));
                return Vec::new();
            }
        };
        let arr = match root.FindAll(TreeScope_Descendants, &cond) {
            Ok(a) => a,
            Err(e) => {
                util::log_line(&format!("UIA special FindAll failed: {e}"));
                return Vec::new();
            }
        };
        let (wx, wy, ww, wh) = window_rect;
        if ww <= 0 || wh <= 0 {
            return Vec::new();
        }
        let max_w = (ww as f32 * 0.96) as i32;
        let max_h = (wh as f32 * 0.96) as i32;
        let window_area = ww as i64 * wh as i64;
        let len = arr.Length().unwrap_or(0);
        let mut candidates: Vec<Rect> = Vec::new();
        for i in 0..len {
            let Ok(el) = arr.GetElement(i) else {
                continue;
            };
            if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                continue;
            }
            let Ok(r) = el.CurrentBoundingRectangle() else {
                continue;
            };
            let x = r.left;
            let y = r.top;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w < 80 || h < 18 {
                continue;
            }
            if w >= max_w && h >= max_h {
                continue;
            }
            let ix1 = x.max(wx);
            let iy1 = y.max(wy);
            let ix2 = (x + w).min(wx + ww);
            let iy2 = (y + h).min(wy + wh);
            if ix2 <= ix1 || iy2 <= iy1 {
                continue;
            }
            let class = el.CurrentClassName().map(|b| b.to_string()).unwrap_or_default();
            let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            if is_special_class(&class) || is_special_name(&name) {
                let lower_class = class.to_ascii_lowercase();
                let lower_name = name.to_ascii_lowercase();
                let is_directory_table = lower_class.contains("overviewtable")
                    || lower_name.contains("folders and files");
                let top = if is_directory_table {
                    (iy1 - 72).max(wy)
                } else {
                    iy1
                };
                let rect = (ix1, top, ix2 - ix1, iy2 - top);
                if rect.2 as i64 * rect.3 as i64 > window_area * 9 / 10 {
                    continue;
                }
                candidates.push(rect);
            }
        }
        candidates.sort_by_key(|r| -(r.2 as i64 * r.3 as i64));
        candidates.dedup();
        let mut rects: Vec<Rect> = Vec::new();
        for rect in candidates {
            if rects.iter().any(|outer| rect_contains(outer, &rect)) {
                continue;
            }
            rects.push(rect);
            if rects.len() >= 16 {
                break;
            }
        }
        rects
    }
}

#[derive(Clone)]
struct SpecialCacheEntry {
    window_rect: Rect,
    rects: Vec<Rect>,
    at: Instant,
}

static SPECIAL_CACHE: OnceLock<Mutex<HashMap<isize, SpecialCacheEntry>>> = OnceLock::new();

pub fn special_rects(hwnd: HWND, window_rect: Rect) -> Vec<Rect> {
    let key = hwnd.0 as isize;
    let cache = SPECIAL_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(entry) = map.get(&key) {
            if entry.window_rect == window_rect && entry.at.elapsed() < Duration::from_secs(3) {
                return entry.rects.clone();
            }
        }
    }
    let rects = compute_special_rects(hwnd, window_rect);
    let previous = cache
        .lock()
        .ok()
        .and_then(|map| map.get(&key).map(|e| e.rects.clone()));
    if previous.as_ref() != Some(&rects) && !rects.is_empty() {
        util::log_line(&format!("UIA special regions: {} ({:?})", rects.len(), rects));
    }
    if let Ok(mut map) = cache.lock() {
        map.insert(
            key,
            SpecialCacheEntry {
                window_rect,
                rects: rects.clone(),
                at: Instant::now(),
            },
        );
    }
    rects
}

pub fn ai_output_rects(hwnd: HWND, window_rect: Rect) -> Vec<Rect> {
    let key = hwnd.0 as isize;
    let title = window_title(hwnd);
    let cache = AI_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(entry) = map.get(&key) {
            if entry.window_rect == window_rect
                && entry.title == title
                && entry.at.elapsed() < Duration::from_secs(3)
            {
                return entry.rects.clone();
            }
        }
    }
    let rects = compute_ai_output_rects(hwnd, window_rect);
    let previous = cache
        .lock()
        .ok()
        .and_then(|map| map.get(&key).map(|e| e.rects.clone()));
    if previous.as_ref() != Some(&rects) && !rects.is_empty() {
        util::log_line(&format!("UIA AI output regions: {} ({:?})", rects.len(), rects));
    }
    if let Ok(mut map) = cache.lock() {
        map.insert(
            key,
            AiCacheEntry {
                window_rect,
                title,
                rects: rects.clone(),
                at: Instant::now(),
            },
        );
    }
    rects
}

pub const WM_APP_AUTO_TICK: u32 = WM_APP + 3;
const WM_APP_EVENT_TARGET: u32 = WM_APP + 4;

static MAIN_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static LISTENER_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static EVENT_TARGET: AtomicIsize = AtomicIsize::new(0);
static POPUP_WATCH: AtomicBool = AtomicBool::new(false);
static EVENT_POSTED: AtomicBool = AtomicBool::new(false);

pub fn init_event_listener() {
    MAIN_THREAD_ID.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    if LISTENER_THREAD_ID.load(Ordering::Relaxed) != 0 {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("uia-events".to_string())
        .spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            LISTENER_THREAD_ID.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
            event_listener_loop();
        });
    if let Err(e) = spawned {
        util::log_line(&format!("failed to start UIA event listener: {e}"));
    }
}

pub fn set_event_target(raw: isize) {
    let prev = EVENT_TARGET.swap(raw, Ordering::Relaxed);
    if prev != raw {
        let tid = LISTENER_THREAD_ID.load(Ordering::Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_APP_EVENT_TARGET, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn set_popup_watch(on: bool) {
    POPUP_WATCH.store(on, Ordering::Relaxed);
}

pub fn clear_event_posted() {
    EVENT_POSTED.store(false, Ordering::Release);
}

#[windows::core::implement(IUIAutomationStructureChangedEventHandler)]
struct StructureHandler;

impl IUIAutomationStructureChangedEventHandler_Impl for StructureHandler_Impl {
    fn HandleStructureChangedEvent(
        &self,
        _sender: windows::core::Ref<'_, IUIAutomationElement>,
        _changetype: StructureChangeType,
        _runtimeid: *const SAFEARRAY,
    ) -> windows::core::Result<()> {
        if POPUP_WATCH.load(Ordering::Relaxed) && !EVENT_POSTED.swap(true, Ordering::AcqRel) {
            let tid = MAIN_THREAD_ID.load(Ordering::Relaxed);
            if tid != 0 {
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_APP_AUTO_TICK, WPARAM(0), LPARAM(0));
                }
            } else {
                EVENT_POSTED.store(false, Ordering::Release);
            }
        }
        Ok(())
    }
}

pub struct ScrollTracker {
    _uia: IUIAutomation,
    pattern: IUIAutomationScrollPattern,
    rect: Rect,
    v_scrollable: bool,
    h_scrollable: bool,
    last_v: f64,
    last_h: f64,
    v_view: f64,
    h_view: f64,
    accum_x: f64,
    accum_y: f64,
    cursor_outside_since: Option<Instant>,
}

impl ScrollTracker {
    pub fn new(hwnd: HWND, window_rect: Rect) -> Option<Self> {
        struct Candidate {
            area: i64,
            contains_cursor: bool,
            rect: Rect,
            pattern: IUIAutomationScrollPattern,
            v_scrollable: bool,
            h_scrollable: bool,
            v_percent: f64,
            h_percent: f64,
            v_view: f64,
            h_view: f64,
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let root = uia.ElementFromHandle(hwnd).ok()?;
            let mut var = VARIANT::default();
            (*var.Anonymous.Anonymous).vt = VT_BOOL;
            (*var.Anonymous.Anonymous).Anonymous.boolVal = VARIANT_BOOL(-1);
            let cond = uia
                .CreatePropertyCondition(UIA_IsScrollPatternAvailablePropertyId, &var)
                .ok()?;
            let arr = root.FindAll(TreeScope_Descendants, &cond).ok()?;
            let len = arr.Length().unwrap_or(0);
            let mut cursor = POINT::default();
            let has_cursor = GetCursorPos(&mut cursor).is_ok();
            let (wx, wy, ww, wh) = window_rect;
            let mut best: Option<Candidate> = None;
            for i in 0..len {
                let Ok(el) = arr.GetElement(i) else {
                    continue;
                };
                if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                    continue;
                }
                let Ok(r) = el.CurrentBoundingRectangle() else {
                    continue;
                };
                let x = r.left.max(wx);
                let y = r.top.max(wy);
                let x2 = r.right.min(wx + ww);
                let y2 = r.bottom.min(wy + wh);
                let w = x2 - x;
                let h = y2 - y;
                if w < 100 || h < 100 {
                    continue;
                }
                let Ok(pattern) =
                    el.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
                else {
                    continue;
                };
                let v_scrollable = pattern
                    .CurrentVerticallyScrollable()
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                let h_scrollable = pattern
                    .CurrentHorizontallyScrollable()
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                if !v_scrollable && !h_scrollable {
                    continue;
                }
                let v_view = pattern.CurrentVerticalViewSize().unwrap_or(0.0);
                let h_view = pattern.CurrentHorizontalViewSize().unwrap_or(0.0);
                let v_percent = pattern.CurrentVerticalScrollPercent().unwrap_or(-1.0);
                let h_percent = pattern.CurrentHorizontalScrollPercent().unwrap_or(-1.0);
                let v_ok = v_scrollable && v_view > 5.0 && v_percent >= 0.0;
                let h_ok = h_scrollable && h_view > 5.0 && h_percent >= 0.0;
                if !v_ok && !h_ok {
                    continue;
                }
                let rect = (x, y, w, h);
                let contains_cursor = has_cursor
                    && cursor.x >= x
                    && cursor.x < x2
                    && cursor.y >= y
                    && cursor.y < y2;
                let area = w as i64 * h as i64;
                let replace = match &best {
                    None => true,
                    Some(prev) => {
                        if contains_cursor && !prev.contains_cursor {
                            true
                        } else if contains_cursor == prev.contains_cursor {
                            if contains_cursor {
                                area < prev.area
                            } else {
                                area > prev.area
                            }
                        } else {
                            false
                        }
                    }
                };
                if replace {
                    best = Some(Candidate {
                        area,
                        contains_cursor,
                        rect,
                        pattern,
                        v_scrollable: v_ok,
                        h_scrollable: h_ok,
                        v_percent,
                        h_percent,
                        v_view,
                        h_view,
                    });
                }
            }
            let best = best?;
            Some(Self {
                _uia: uia,
                pattern: best.pattern,
                rect: best.rect,
                v_scrollable: best.v_scrollable,
                h_scrollable: best.h_scrollable,
                last_v: best.v_percent,
                last_h: best.h_percent,
                v_view: best.v_view,
                h_view: best.h_view,
                accum_x: 0.0,
                accum_y: 0.0,
                cursor_outside_since: None,
            })
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn view_fraction(&self) -> Option<f64> {
        if self.v_scrollable && self.v_view > 0.0 {
            Some((self.v_view / 100.0).clamp(0.0, 1.0))
        } else {
            None
        }
    }

    pub fn poll(&mut self) -> Option<(i32, i32)> {
        unsafe {
            let mut cursor = POINT::default();
            let has_cursor = GetCursorPos(&mut cursor).is_ok();
            let inside = !has_cursor
                || (cursor.x >= self.rect.0
                    && cursor.x < self.rect.0 + self.rect.2
                    && cursor.y >= self.rect.1
                    && cursor.y < self.rect.1 + self.rect.3);
            if !inside {
                let since = *self.cursor_outside_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(250) {
                    return None;
                }
            } else {
                self.cursor_outside_since = None;
            }
            let v_percent = if self.v_scrollable {
                self.pattern.CurrentVerticalScrollPercent().ok()?
            } else {
                -1.0
            };
            let h_percent = if self.h_scrollable {
                self.pattern.CurrentHorizontalScrollPercent().ok()?
            } else {
                -1.0
            };
            let v_view = if self.v_scrollable {
                self.pattern.CurrentVerticalViewSize().ok()?
            } else {
                0.0
            };
            let h_view = if self.h_scrollable {
                self.pattern.CurrentHorizontalViewSize().ok()?
            } else {
                0.0
            };
            if self.v_scrollable && v_view > 0.0 {
                self.v_view = v_view;
            }
            if self.h_scrollable && h_view > 0.0 {
                self.h_view = h_view;
            }
            let mut dx = 0.0;
            let mut dy = 0.0;
            if self.v_scrollable && v_percent >= 0.0 && self.v_view > 0.0 {
                let content_h = self.rect.3 as f64 / (self.v_view / 100.0);
                let range_h = (content_h - self.rect.3 as f64).max(0.0);
                let dp = v_percent - self.last_v;
                if dp.abs() < 50.0 {
                    dy += -(dp / 100.0) * range_h;
                }
                self.last_v = v_percent;
            }
            if self.h_scrollable && h_percent >= 0.0 && self.h_view > 0.0 {
                let content_w = self.rect.2 as f64 / (self.h_view / 100.0);
                let range_w = (content_w - self.rect.2 as f64).max(0.0);
                let dp = h_percent - self.last_h;
                if dp.abs() < 50.0 {
                    dx += -(dp / 100.0) * range_w;
                }
                self.last_h = h_percent;
            }
            self.accum_x += dx;
            self.accum_y += dy;
            let ix = self.accum_x.trunc() as i32;
            let iy = self.accum_y.trunc() as i32;
            self.accum_x -= ix as f64;
            self.accum_y -= iy as f64;
            Some((ix, iy))
        }
    }
}

fn event_listener_loop() {
    unsafe {
        let uia: IUIAutomation = match CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(e) => {
                util::log_line(&format!("UIA event listener CoCreateInstance failed: {e}"));
                return;
            }
        };
        let handler: IUIAutomationStructureChangedEventHandler = StructureHandler.into();
        let mut registered_target: isize = 0;
        let mut registered_root: Option<IUIAutomationElement> = None;
        let mut last_attempt = Instant::now() - Duration::from_secs(10);
        let mut msg = MSG::default();
        loop {
            let target = EVENT_TARGET.load(Ordering::Relaxed);
            let retry = target != 0
                && registered_root.is_none()
                && last_attempt.elapsed() >= Duration::from_secs(1);
            if target != registered_target || retry {
                if let Some(root) = registered_root.take() {
                    let _ = uia.RemoveStructureChangedEventHandler(&root, &handler);
                }
                registered_target = target;
                last_attempt = Instant::now();
                if target != 0 {
                    let hwnd = HWND(target as *mut std::ffi::c_void);
                    match uia.ElementFromHandle(hwnd) {
                        Ok(root) => match uia.AddStructureChangedEventHandler(
                            &root,
                            TreeScope_Subtree,
                            None::<&IUIAutomationCacheRequest>,
                            &handler,
                        ) {
                            Ok(()) => {
                                util::log_line(&format!(
                                    "UIA event listener registered for target {target:#x}"
                                ));
                                registered_root = Some(root);
                            }
                            Err(e) => {
                                util::log_line(&format!(
                                    "UIA AddStructureChangedEventHandler failed: {e}"
                                ));
                            }
                        },
                        Err(e) => {
                            util::log_line(&format!(
                                "UIA event listener ElementFromHandle failed: {e}"
                            ));
                        }
                    }
                } else {
                    util::log_line("UIA event listener unregistered");
                }
            }
            let _ = MsgWaitForMultipleObjects(None, false, 500, QS_ALLINPUT);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
