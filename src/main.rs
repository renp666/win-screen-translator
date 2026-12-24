#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auto;
mod autostart;
mod button;
mod capy;
mod capture;
mod config;
mod dict;
mod frame_cache;
mod ocr;
mod ocrfix;
mod overlay;
mod pipeline;
mod scroll;
mod scroll_track;
mod translate;
mod tray;
mod uia;
mod util;
mod watchdog;

use anyhow::{anyhow, Result};
use button::{FloatingButton, UiState};
use frame_cache::{popup_rects_close, FrameCache, PopupCache};
use overlay::{hwnd_from_raw, Overlay, OverlayPayload, Patch};
use scroll_track::ScrollTracker;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use translate::Translator;
use tray::WM_APP_TRAY;
use uia::WM_APP_AUTO_TICK;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::RegisterHotKey;
use windows::Win32::UI::WindowsAndMessaging::*;

const HOTKEY_QUIT_ID: i32 = 100;
const TIMER_CHECK: usize = 1;
const TIMER_SCROLL: usize = 2;
const WM_APP_READY: u32 = WM_APP + 1;
const ALREADY_RUNNING: &str = "already-running";

struct WorkerOutcome {
    target: isize,
    auto_requested: bool,
    result: std::result::Result<OverlayPayload, String>,
}

struct App {
    overlay: Overlay,
    button: FloatingButton,
    translator: Arc<Mutex<Translator>>,
    shared: Arc<Mutex<Option<WorkerOutcome>>>,
    busy: Arc<AtomicBool>,
    toggle_hotkey_count: i32,
    tray: Option<tray::Tray>,
    last_target: Option<isize>,
    auto_mode: bool,
    auto_target: Option<isize>,
    auto_title: Option<String>,
    auto_fingerprint: Option<Vec<u8>>,
    auto_structure_fingerprint: Option<Vec<u64>>,
    frame_cache: FrameCache,
    popup_cache: PopupCache,
    auto_dirty: bool,
    auto_last_change: Option<Instant>,
    auto_last_poll: Option<Instant>,
    auto_last_translate: Option<Instant>,
    auto_popup_rects: Vec<(i32, i32, i32, i32)>,
    auto_popup_fingerprint: Option<Vec<u64>>,
    last_payload: Option<OverlayPayload>,
    scroll_tracker: ScrollTracker,
    scroll_timer_on: bool,
    scroll_classified: bool,
    scroll_shift_total_x: i32,
    scroll_shift_total_y: i32,
    scroll_shift_ticks: u32,
    scroll_shifted: bool,
    overlay_target_rect: Option<(i32, i32, i32, i32)>,
    edit_rects: Vec<(i32, i32, i32, i32)>,
    font_extra_px: i32,
    follow_capy: bool,
    follow_apps: Vec<String>,
    show_button: bool,
    translate_ai_output: bool,
    ai_rects: Vec<(i32, i32, i32, i32)>,
    web_match_style: bool,
    filter_code_regions: bool,
    special_rects: Vec<(i32, i32, i32, i32)>,
    target_running: bool,
    last_target_check: Option<Instant>,
    tray_tip_base: String,
}

fn main() {
    if std::env::args().any(|a| a == "--watch") {
        if let Err(e) = watchdog::run() {
            util::log_line(&format!("watchdog fatal: {e:#}"));
        }
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    util::log_line(&format!(
        "{} {} starting (dict entries: {})",
        util::APP_SLUG,
        env!("CARGO_PKG_VERSION"),
        dict::entry_count()
    ));
    if let Err(e) = run() {
        let msg = format!("{e:#}");
        if msg == ALREADY_RUNNING {
            util::log_line("already running; showing usage notice");
            if !cfg!(debug_assertions) {
                let cfg = config::load_config();
                let hotkey = config::toggle_specs(&cfg)
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| "Alt+Shift+T".to_string());
                let quit = cfg.quit_hotkey.trim().to_string();
                let quit_note = if quit.is_empty() { "（未设置）".to_string() } else { quit };
                show_message(
                    &format!(
                        "Windows 屏幕翻译已在后台运行。\n\n• 点击屏幕上的常驻浮窗按钮「自动翻译 关/开」可开启或关闭自动翻译\n• 按 {hotkey} 手动翻译/隐藏（自动翻译开启时会先关闭自动翻译）\n• 左键单击托盘图标同热键；右键托盘图标可打开配置或退出\n• 按 {quit_note} 退出\n\n快捷键可在 {} 中修改。",
                        config::config_path().display()
                    ),
                    MB_ICONINFORMATION,
                );
            }
        } else {
            util::log_line(&format!("fatal: {msg}"));
            if !cfg!(debug_assertions) {
                show_message(
                    &format!("启动失败：{msg}\n\n详情见 %LOCALAPPDATA%\\win-screen-translator\\overlay.log"),
                    MB_ICONERROR,
                );
            }
        }
    }
}

fn show_message(text: &str, icon: MESSAGEBOX_STYLE) {
    let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let title_w: Vec<u16> = util::APP_NAME.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(None, PCWSTR(text_w.as_ptr()), PCWSTR(title_w.as_ptr()), MB_OK | icon);
    }
}

fn show_first_run_hint(primary_hotkey: &str, quit_hotkey: Option<&str>) {
    if cfg!(debug_assertions) {
        return;
    }
    let marker = util::app_data_dir().join("hint_shown");
    if marker.exists() {
        return;
    }
    let _ = std::fs::write(&marker, b"1");
    let quit_line = quit_hotkey.map(|k| format!("• 按 {k} 退出\n")).unwrap_or_default();
    show_message(
        &format!(
            "Windows 屏幕翻译已启动并在后台运行（没有主窗口，托盘区有图标）。\n\n• 屏幕右下角有常驻浮窗按钮「自动翻译 关/开」，点击开启后，切换窗口或页面变化会自动翻译，支持浏览器和各类桌面应用；再点一次关闭\n• 浮窗按钮可拖动位置；右键按钮或托盘图标可打开菜单\n• 按 {primary_hotkey} 可手动翻译/隐藏（自动翻译开启时会先关闭自动翻译）\n{quit_line}\n快捷键和跟随应用可在 {} 中修改。",
            config::config_path().display()
        ),
        MB_ICONINFORMATION,
    );
}

fn run() -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\WinScreenTranslatorMutex"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(anyhow!(ALREADY_RUNNING));
        }
    }

    let cfg = config::load_config();
    let font_extra_px = cfg.font_extra_px.clamp(-4, 20);
    let button_font_px = cfg.button_font_px.clamp(12, 28);
    let follow_capy = cfg.follow_capy;
    let follow_apps = capy::normalize_apps(&cfg.follow_apps);
    let exclude_apps = capy::normalize_apps(&cfg.exclude_apps);
    let ocr_language = cfg.ocr_language.trim().to_string();
    let mt_provider = cfg.mt_provider.trim().to_string();
    let show_button = cfg.show_button;
    let translate_ai_output = cfg.translate_ai_output;
    let ai_apps = capy::normalize_apps(&cfg.ai_apps);
    let browser_apps = capy::normalize_apps(&cfg.browser_apps);
    let web_match_style = cfg.web_match_style;
    let filter_code_regions = cfg.filter_code_regions;
    util::log_line(&format!(
        "config: hotkey='{}', quit_hotkey='{}', font_extra_px={}, button_font_px={}, follow_capy={}, follow_apps=[{}], exclude_apps=[{}], ocr_language='{}', mt_provider='{}', show_button={}, translate_ai_output={}, ai_apps=[{}], browser_apps=[{}], web_match_style={}, filter_code_regions={}",
        cfg.hotkey,
        cfg.quit_hotkey,
        font_extra_px,
        button_font_px,
        follow_capy,
        follow_apps.join(", "),
        exclude_apps.join(", "),
        ocr_language,
        mt_provider,
        show_button,
        translate_ai_output,
        ai_apps.join(", "),
        browser_apps.join(", "),
        web_match_style,
        filter_code_regions
    ));
    ocr::set_preferred_language(&ocr_language);
    capy::set_exclude_apps(&exclude_apps);
    capy::set_ai_apps(&ai_apps);
    capy::set_browser_apps(&browser_apps);
    if follow_capy {
        match autostart::enable() {
            Ok(()) => util::log_line("auto-start registry entry enabled"),
            Err(e) => util::log_line(&format!("failed to enable auto-start registry entry: {e:#}")),
        }
        watchdog::spawn();
    } else {
        match autostart::disable() {
            Ok(()) => util::log_line("auto-start registry entry disabled"),
            Err(e) => util::log_line(&format!("failed to disable auto-start registry entry: {e:#}")),
        }
    }
    let target_running = !follow_capy || capy::target_running(&follow_apps);

    let translator = {
        let tr = Translator::load(&cfg);
        util::log_line(&format!(
            "machine translation enabled: {}, provider: {}, sentence translation: {}",
            tr.mt_enabled(),
            tr.provider_label(),
            tr.translate_sentences()
        ));
        Arc::new(Mutex::new(tr))
    };

    let overlay = Overlay::create()?;
    let overlay_hwnd = overlay.hwnd();
    let mouse_hook = match scroll::install() {
        Ok(hook) => Some(hook),
        Err(e) => {
            util::log_line(&format!("failed to install mouse wheel hook: {e:#}"));
            None
        }
    };

    let ui_state = button::load_state();
    let mut button = FloatingButton::create(
        ui_state.button_x,
        ui_state.button_y,
        ui_state.auto_mode,
        button_font_px,
    )?;
    if !target_running || !show_button {
        button.set_visible(false);
    }

    let mut toggle_hotkey_count = 0i32;
    let mut toggle_display: Vec<String> = Vec::new();
    for spec in config::toggle_specs(&cfg) {
        match config::parse_hotkey(&spec) {
            Ok((mods, vk)) => {
                let id = toggle_hotkey_count + 1;
                match unsafe { RegisterHotKey(None, id, mods, vk) } {
                    Ok(()) => {
                        toggle_hotkey_count += 1;
                        toggle_display.push(spec.clone());
                        util::log_line(&format!("registered toggle hotkey: {spec}"));
                    }
                    Err(e) => util::log_line(&format!("failed to register toggle hotkey '{spec}': {e}")),
                }
            }
            Err(e) => util::log_line(&format!("invalid toggle hotkey '{spec}': {e:#}")),
        }
    }
    if toggle_hotkey_count == 0 {
        return Err(anyhow!(
            "无法注册翻译热键（当前配置：{}）。请编辑 {} 后重新启动。",
            cfg.hotkey,
            config::config_path().display()
        ));
    }

    let quit_spec = cfg.quit_hotkey.trim().to_string();
    let mut quit_display: Option<String> = None;
    if !quit_spec.is_empty() {
        match config::parse_hotkey(&quit_spec) {
            Ok((mods, vk)) => match unsafe { RegisterHotKey(None, HOTKEY_QUIT_ID, mods, vk) } {
                Ok(()) => {
                    util::log_line(&format!("registered quit hotkey: {quit_spec}"));
                    quit_display = Some(quit_spec);
                }
                Err(e) => util::log_line(&format!("failed to register quit hotkey '{quit_spec}': {e}")),
            },
            Err(e) => util::log_line(&format!("invalid quit hotkey '{quit_spec}': {e:#}")),
        }
    }

    unsafe {
        SetTimer(Some(overlay_hwnd), TIMER_CHECK, 200, None);
    }

    let primary = toggle_display
        .first()
        .cloned()
        .unwrap_or_else(|| "Alt+Shift+T".to_string());
    let tip = match &quit_display {
        Some(q) => format!("{}｜{primary} 翻译/隐藏｜{q} 退出｜右键菜单", util::APP_NAME),
        None => format!("{}｜{primary} 翻译/隐藏｜右键菜单", util::APP_NAME),
    };
    let tray_tip = if follow_capy && !target_running {
        format!("{}｜等待目标应用启动｜右键菜单", util::APP_NAME)
    } else {
        tip.clone()
    };
    let tray_icon = tray::Tray::add(overlay_hwnd, &tray_tip);
    if tray_icon.is_none() {
        util::log_line("warning: failed to add tray icon");
    } else {
        util::log_line("tray icon added");
    }

    util::log_line(&format!(
        "ready: toggle hotkeys [{}], quit hotkey [{}], auto_mode={}",
        toggle_display.join(", "),
        quit_display.clone().unwrap_or_else(|| "disabled".to_string()),
        ui_state.auto_mode
    ));
    show_first_run_hint(&primary, quit_display.as_deref());

    let mut app = App {
        overlay,
        button,
        translator,
        shared: Arc::new(Mutex::new(None)),
        busy: Arc::new(AtomicBool::new(false)),
        toggle_hotkey_count,
        tray: tray_icon,
        last_target: None,
        auto_mode: ui_state.auto_mode,
        auto_target: None,
        auto_title: None,
        auto_fingerprint: None,
        auto_structure_fingerprint: None,
        frame_cache: FrameCache::new(),
        popup_cache: PopupCache::new(),
        auto_dirty: false,
        auto_last_change: None,
        auto_last_poll: None,
        auto_last_translate: None,
        auto_popup_rects: Vec::new(),
        auto_popup_fingerprint: None,
        last_payload: None,
        scroll_tracker: ScrollTracker::new(),
        scroll_timer_on: false,
        scroll_classified: false,
        scroll_shift_total_x: 0,
        scroll_shift_total_y: 0,
        scroll_shift_ticks: 0,
        scroll_shifted: false,
        overlay_target_rect: None,
        edit_rects: Vec::new(),
        font_extra_px,
        follow_capy,
        follow_apps,
        show_button,
        translate_ai_output,
        ai_rects: Vec::new(),
        web_match_style,
        filter_code_regions,
        special_rects: Vec::new(),
        target_running,
        last_target_check: None,
        tray_tip_base: tip,
    };
    if app.auto_mode {
        util::log_line("auto mode restored from state.json");
        app.auto_dirty = true;
        app.auto_last_change = Some(Instant::now());
        if app.target_running {
            auto_tick(&mut app, false);
        }
    }
    uia::init_event_listener();

    let mut msg = MSG::default();
    loop {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 == 0 || ret.0 == -1 {
            break;
        }
        if msg.hwnd == app.button.hwnd() {
            handle_button_message(&mut app, &msg);
            continue;
        }
        match msg.message {
            WM_HOTKEY => {
                let id = msg.wParam.0 as i32;
                if id >= 1 && id <= app.toggle_hotkey_count {
                    start_translation(&mut app);
                } else if id == HOTKEY_QUIT_ID {
                    util::log_line("quit hotkey pressed");
                    break;
                }
            }
            WM_APP_READY => handle_ready(&mut app),
            WM_APP_TRAY => handle_tray(&mut app, msg.lParam.0 as u32),
            WM_APP_AUTO_TICK => {
                uia::clear_event_posted();
                auto_tick(&mut app, true);
            }
            scroll::WM_APP_SCROLL_WAKE => {
                if !app.scroll_timer_on
                    && app.auto_mode
                    && app.overlay.visible()
                    && app.auto_popup_rects.is_empty()
                {
                    let fg = unsafe { GetForegroundWindow() };
                    if is_valid_target(fg) && app.auto_target == Some(fg.0 as isize) {
                        if let Ok(rect) = capture::client_rect_on_screen(fg) {
                            app.scroll_tracker.prime(fg, rect);
                            app.scroll_classified = false;
                            app.scroll_shift_total_x = 0;
                            app.scroll_shift_total_y = 0;
                            app.scroll_shift_ticks = 0;
                            unsafe {
                                SetTimer(Some(app.overlay.hwnd()), TIMER_SCROLL, 30, None);
                            }
                            app.scroll_timer_on = true;
                            app.auto_dirty = true;
                            app.auto_last_change = Some(Instant::now());
                            util::log_line("scroll tracker: wake");
                        }
                    }
                }
            }
            WM_TIMER => {
                if msg.wParam.0 == TIMER_CHECK {
                    update_last_target(&mut app);
                    check_target_state(&mut app);
                    check_overlay_target(&mut app);
                    auto_tick(&mut app, false);
                } else if msg.wParam.0 == TIMER_SCROLL {
                    scroll_tick(&mut app);
                } else {
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }

    app.overlay.hide();
    if let Some(hook) = mouse_hook {
        scroll::uninstall(hook);
    }
    if let Some(mut t) = app.tray.take() {
        t.remove();
    }
    unsafe {
        let _ = DestroyWindow(app.button.hwnd());
        let _ = DestroyWindow(app.overlay.hwnd());
    }
    util::log_line("exited");
    Ok(())
}

fn is_shell_window(hwnd: HWND) -> bool {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        class.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationManager_DesktopShellWindow"
            | "MultitaskingViewFrame"
            | "EnterDesktopTopLevelWindow"
            | "XamlExplorerHostIslandWindow"
    )
}

fn is_valid_target(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == std::process::id() || is_shell_window(hwnd) || capy::is_excluded_hwnd(hwnd) {
        return false;
    }
    unsafe { IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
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

fn update_last_target(app: &mut App) {
    let fg = unsafe { GetForegroundWindow() };
    if is_valid_target(fg) {
        app.last_target = Some(fg.0 as isize);
    } else if let Some(raw) = app.last_target {
        if !is_valid_target(hwnd_from_raw(raw)) {
            app.last_target = None;
        }
    }
}

fn save_ui_state(app: &App) {
    let (x, y) = app.button.position();
    button::save_state(&UiState {
        button_x: Some(x),
        button_y: Some(y),
        auto_mode: app.auto_mode,
    });
}

fn start_translation(app: &mut App) {
    if app.auto_mode {
        set_auto_mode(app, false);
        return;
    }
    if app.overlay.visible() {
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        util::log_line("overlay hidden");
        return;
    }
    manual_translate(app);
}

fn manual_translate(app: &mut App) {
    if app.busy.load(Ordering::SeqCst) {
        util::log_line("translation already running; ignored");
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    let target = if is_valid_target(fg) {
        Some(fg)
    } else {
        app.last_target.map(hwnd_from_raw).filter(|h| is_valid_target(*h))
    };
    let Some(target) = target else {
        util::log_line("no valid foreground window to translate");
        return;
    };
    begin_translation(app, target, false);
}

fn begin_translation(app: &mut App, target: HWND, auto_requested: bool) {
    if app.busy.swap(true, Ordering::SeqCst) {
        if auto_requested {
            app.auto_dirty = true;
        }
        util::log_line("translation already running; ignored");
        return;
    }
    let target_raw = target.0 as isize;
    app.last_target = Some(target_raw);
    let same_target = app.overlay.visible() && app.overlay.target() == Some(target_raw);
    if !same_target || !auto_requested {
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
    }
    let exclude_ai_output = !app.translate_ai_output && capy::is_ai_app_hwnd(target);
    let web_style = app.web_match_style && capy::is_browser_hwnd(target);
    let filter_code_regions = app.filter_code_regions;
    let translator = app.translator.clone();
    let shared = app.shared.clone();
    let busy = app.busy.clone();
    let overlay_raw = app.overlay.hwnd().0 as isize;
    let font_extra_px = app.font_extra_px;
    let button_rects: Vec<(i32, i32, i32, i32)> = if app.button.is_visible() {
        vec![app.button.rect()]
    } else {
        Vec::new()
    };
    let exclude: Vec<(i32, i32, i32, i32)> = button_rects.clone();
    let mask_rects: Vec<(i32, i32, i32, i32)> = button_rects;
    let fallback_mask_rects: Vec<(i32, i32, i32, i32)> = if same_target {
        app.overlay.patch_rects().to_vec()
    } else {
        Vec::new()
    };
    util::log_line(if auto_requested {
        "auto translation requested"
    } else {
        "translation requested"
    });
    std::thread::spawn(move || {
        let debug = util::debug_dir();
        let outcome = match pipeline::run(
            target_raw,
            &translator,
            debug.as_deref(),
            &exclude,
            &mask_rects,
            &fallback_mask_rects,
            font_extra_px,
            exclude_ai_output,
            web_style,
            filter_code_regions,
        ) {
            Ok(payload) => WorkerOutcome {
                target: target_raw,
                auto_requested,
                result: Ok(payload),
            },
            Err(e) => WorkerOutcome {
                target: target_raw,
                auto_requested,
                result: Err(format!("{e:#}")),
            },
        };
        *shared.lock().unwrap() = Some(outcome);
        busy.store(false, Ordering::SeqCst);
        unsafe {
            let _ = PostMessageW(Some(hwnd_from_raw(overlay_raw)), WM_APP_READY, WPARAM(0), LPARAM(0));
        }
    });
}

fn toggle_auto_mode(app: &mut App) {
    let on = !app.auto_mode;
    set_auto_mode(app, on);
}

fn set_auto_mode(app: &mut App, on: bool) {
    if app.auto_mode == on {
        return;
    }
    app.auto_mode = on;
    if let Err(e) = app.button.set_on(on) {
        util::log_line(&format!("failed to update floating button: {e:#}"));
    }
    save_ui_state(app);
    app.edit_rects.clear();
    app.ai_rects.clear();
    app.special_rects.clear();
    if on {
        app.auto_target = None;
        app.auto_title = None;
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = true;
        app.auto_last_change = Some(Instant::now());
        app.auto_last_poll = None;
        app.auto_last_translate = None;
        util::log_line("auto mode enabled");
        auto_tick(app, false);
    } else {
        app.auto_target = None;
        app.auto_title = None;
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = false;
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        uia::set_event_target(0);
        uia::set_popup_watch(false);
        util::log_line("auto mode disabled");
    }
}

fn update_tray_tip(app: &App) {
    let tip = if app.follow_capy && !app.target_running {
        format!("{}｜等待目标应用启动｜右键菜单", util::APP_NAME)
    } else {
        app.tray_tip_base.clone()
    };
    if let Some(tray) = &app.tray {
        tray.set_tooltip(&tip);
    }
}

fn check_target_state(app: &mut App) {
    if !app.follow_capy {
        return;
    }
    let now = Instant::now();
    if let Some(t) = app.last_target_check {
        if now.duration_since(t).as_millis() < 1000 {
            return;
        }
    }
    app.last_target_check = Some(now);
    let running = capy::target_running(&app.follow_apps);
    if running == app.target_running {
        return;
    }
    app.target_running = running;
    if running {
        util::log_line("target app started; activating overlay");
        app.button.set_visible(app.show_button);
        if app.show_button {
            app.button.raise();
        }
        app.edit_rects.clear();
        app.ai_rects.clear();
        app.special_rects.clear();
        app.auto_target = None;
        app.auto_title = None;
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = true;
        app.auto_last_change = Some(now);
        app.auto_last_poll = None;
        app.auto_last_translate = None;
        update_tray_tip(app);
        if app.auto_mode {
            auto_tick(app, false);
        }
    } else {
        util::log_line("target apps exited; hiding overlay and waiting");
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        app.frame_cache.clear();
        app.popup_cache.clear();
        app.button.set_visible(false);
        app.edit_rects.clear();
        app.ai_rects.clear();
        app.special_rects.clear();
        app.auto_target = None;
        app.auto_title = None;
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = false;
        uia::set_event_target(0);
        uia::set_popup_watch(false);
        update_tray_tip(app);
    }
}

fn set_follow_capy(app: &mut App, on: bool) {
    if app.follow_capy == on {
        return;
    }
    app.follow_capy = on;
    config::set_follow_capy(on);
    if on {
        match autostart::enable() {
            Ok(()) => util::log_line("follow target apps enabled; auto-start registry entry enabled"),
            Err(e) => util::log_line(&format!("failed to enable auto-start registry entry: {e:#}")),
        }
        watchdog::spawn();
    } else {
        match autostart::disable() {
            Ok(()) => util::log_line("follow target apps disabled; auto-start registry entry removed"),
            Err(e) => util::log_line(&format!("failed to disable auto-start registry entry: {e:#}")),
        }
    }
    let now = Instant::now();
    app.last_target_check = None;
    let running = !on || capy::target_running(&app.follow_apps);
    app.target_running = running;
    app.button.set_visible(running && app.show_button);
    if running && app.show_button {
        app.button.raise();
    }
    app.overlay.hide();
    app.last_payload = None;
    stop_scroll_timer(app);
    app.frame_cache.clear();
    app.popup_cache.clear();
    app.edit_rects.clear();
    app.ai_rects.clear();
    app.special_rects.clear();
    app.auto_target = None;
    app.auto_title = None;
    app.auto_fingerprint = None;
    app.auto_structure_fingerprint = None;
    app.auto_popup_rects.clear();
    app.auto_popup_fingerprint = None;
    app.auto_dirty = true;
    app.auto_last_change = Some(now);
    app.auto_last_poll = None;
    app.auto_last_translate = None;
    uia::set_event_target(0);
    uia::set_popup_watch(false);
    update_tray_tip(app);
    util::log_line(if on { "follow target apps enabled" } else { "follow target apps disabled" });
    if running && app.auto_mode {
        auto_tick(app, false);
    }
}

fn set_show_button(app: &mut App, on: bool) {
    if app.show_button == on {
        return;
    }
    app.show_button = on;
    config::set_show_button(on);
    app.frame_cache.clear();
    app.popup_cache.clear();
    let visible = on && app.target_running;
    app.button.set_visible(visible);
    if visible {
        app.button.raise();
    }
    util::log_line(if on {
        "floating button shown"
    } else {
        "floating button hidden"
    });
}

fn set_translate_ai_output(app: &mut App, on: bool) {
    if app.translate_ai_output == on {
        return;
    }
    app.translate_ai_output = on;
    config::set_translate_ai_output(on);
    app.frame_cache.clear();
    app.popup_cache.clear();
    app.overlay.hide();
    app.last_payload = None;
    stop_scroll_timer(app);
    app.edit_rects.clear();
    app.ai_rects.clear();
    app.special_rects.clear();
    app.auto_target = None;
    app.auto_title = None;
    app.auto_fingerprint = None;
    app.auto_structure_fingerprint = None;
    app.auto_popup_rects.clear();
    app.auto_popup_fingerprint = None;
    app.auto_dirty = true;
    app.auto_last_change = Some(Instant::now());
    app.auto_last_poll = None;
    app.auto_last_translate = None;
    uia::set_popup_watch(false);
    util::log_line(if on {
        "AI output translation enabled"
    } else {
        "AI output translation disabled"
    });
    if app.auto_mode {
        auto_tick(app, false);
    }
}

fn clear_caches(app: &mut App) {
    app.frame_cache.clear();
    app.popup_cache.clear();
    if let Ok(mut tr) = app.translator.lock() {
        tr.clear_cache();
    }
    app.auto_fingerprint = None;
    app.auto_structure_fingerprint = None;
    app.auto_popup_rects.clear();
    app.auto_popup_fingerprint = None;
    app.auto_dirty = true;
    app.auto_last_change = Some(Instant::now());
    app.auto_last_poll = None;
    app.auto_last_translate = None;
    app.overlay.hide();
    app.last_payload = None;
    stop_scroll_timer(app);
    uia::set_popup_watch(false);
    util::log_line("caches cleared from menu");
    if app.auto_mode {
        auto_tick(app, false);
    }
}

fn auto_tick(app: &mut App, force_poll: bool) {
    if !app.auto_mode || app.button.is_dragging() || (app.follow_capy && !app.target_running) {
        return;
    }
    let now = Instant::now();
    let fg = unsafe { GetForegroundWindow() };
    if !is_valid_target(fg) {
        if app.overlay.visible() {
            app.overlay.hide();
        }
        app.last_payload = None;
        stop_scroll_timer(app);
        app.auto_target = None;
        app.auto_title = None;
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = false;
        uia::set_event_target(0);
        uia::set_popup_watch(false);
        return;
    }
    let target = fg;
    let target_raw = target.0 as isize;
    if app.auto_target != Some(target_raw) {
        app.auto_target = Some(target_raw);
        app.auto_title = Some(window_title(target));
        app.last_target = Some(target_raw);
        app.edit_rects.clear();
        app.ai_rects.clear();
        app.special_rects.clear();
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_popup_rects.clear();
        app.auto_popup_fingerprint = None;
        app.auto_dirty = true;
        app.auto_last_change = Some(now);
        app.auto_last_poll = None;
        uia::set_event_target(target_raw);
        uia::set_popup_watch(false);
        util::log_line("auto: target window changed");
    } else {
        let title = window_title(target);
        match &app.auto_title {
            Some(prev) if prev != &title => {
                app.auto_title = Some(title);
                app.auto_dirty = true;
                app.auto_last_change = Some(now);
                app.overlay.hide();
                app.last_payload = None;
                stop_scroll_timer(app);
                app.scroll_shifted = false;
                util::log_line("auto: window title changed; overlay hidden");
            }
            None => app.auto_title = Some(title),
            _ => {}
        }
    }

    let scrolling = scroll::is_scrolling(1200);
    if scrolling {
        app.auto_last_change = Some(now);
        app.auto_dirty = true;
        if !app.scroll_timer_on {
            unsafe {
                SetTimer(Some(app.overlay.hwnd()), TIMER_SCROLL, 30, None);
            }
            app.scroll_timer_on = true;
            app.scroll_tracker.reset();
            app.scroll_classified = false;
            app.scroll_shift_total_x = 0;
            app.scroll_shift_total_y = 0;
            app.scroll_shift_ticks = 0;
            util::log_line("scroll tracker: started");
        }
        return;
    } else if app.scroll_timer_on {
        stop_scroll_timer(app);
        app.auto_last_change = Some(now);
    }

    let mut current_rect: Option<(i32, i32, i32, i32)> = None;
    let busy = app.busy.load(Ordering::SeqCst);
    if !busy {
        let poll_ms = if scrolling { 150 } else { 350 };
        let force_due = force_poll
            && app
                .auto_last_poll
                .map(|t| now.duration_since(t).as_millis() >= 60)
                .unwrap_or(true);
        let due = force_due
            || app
                .auto_last_poll
                .map(|t| now.duration_since(t).as_millis() >= poll_ms)
                .unwrap_or(true);
        if due {
            app.auto_last_poll = Some(now);
            if let Ok(cap) = capture::capture_window_client(target) {
                if cap.image.width >= 16 && cap.image.height >= 16 {
                    let rect = (cap.x, cap.y, cap.image.width, cap.image.height);
                    current_rect = Some(rect);
                    let prev_popup_rects = app.auto_popup_rects.clone();
                    let popup_rects = uia::popup_rects(target, rect, &app.ai_rects);
                    let popup_fp = if popup_rects.is_empty() {
                        Vec::new()
                    } else {
                        auto::structure_fingerprint_in_rects(&cap.image, cap.x, cap.y, &popup_rects)
                    };
                    let popup_rects_changed = popup_rects != app.auto_popup_rects;
                    let popup_content_changed = !popup_rects.is_empty()
                        && app
                            .auto_popup_fingerprint
                            .as_ref()
                            .map(|prev| auto::popup_structure_changed(prev, &popup_fp))
                            .unwrap_or(true);
                    let popup_changed = popup_rects_changed || popup_content_changed;
                    if popup_changed {
                        let popup_active = !popup_rects.is_empty();
                        app.auto_popup_rects = popup_rects.clone();
                        app.auto_popup_fingerprint = if popup_active {
                            Some(popup_fp.clone())
                        } else {
                            None
                        };
                        app.auto_dirty = true;
                        app.auto_last_change = Some(now);
                        if popup_rects_changed && popup_active {
                            util::log_line(&format!(
                                "auto: popup detected ({:?}); included in fingerprint; overlay kept",
                                popup_rects
                            ));
                        } else if popup_rects_changed {
                            util::log_line(
                                "auto: popup closed; AI output exclusion restored; overlay kept",
                            );
                        } else {
                            util::log_line("auto: popup content changed; overlay kept");
                        }
                    } else if popup_rects.is_empty() {
                        app.auto_popup_fingerprint = None;
                    } else {
                        app.auto_popup_fingerprint = Some(popup_fp.clone());
                    }
                    uia::set_popup_watch(!popup_rects.is_empty());
                    let ai_exclusions = uia::subtract_rects(&app.ai_rects, &popup_rects);
                    let mut img = cap.image;
                    let mut exclusions: Vec<(i32, i32, i32, i32)> = if app.button.is_visible() {
                        vec![app.button.rect()]
                    } else {
                        Vec::new()
                    };
                    exclusions.extend_from_slice(&app.edit_rects);
                    exclusions.extend_from_slice(&ai_exclusions);
                    exclusions.extend_from_slice(&app.special_rects);
                    if !cap.printwindow {
                        exclusions.extend_from_slice(app.overlay.patch_rects());
                    }
                    auto::mask_rects(&mut img, cap.x, cap.y, &exclusions);
                    let fp = auto::frame_fingerprint(&img, cap.x, cap.y, &exclusions);
                    let mut struct_exclusions = exclusions.clone();
                    struct_exclusions.extend_from_slice(&cap.popups);
                    let sfp = auto::structure_fingerprint(&img, cap.x, cap.y, &struct_exclusions);
                    let mut page_exclusions = exclusions.clone();
                    page_exclusions.extend_from_slice(&prev_popup_rects);
                    page_exclusions.extend_from_slice(&popup_rects);
                    page_exclusions.extend_from_slice(&cap.popups);
                    let page_fp = if prev_popup_rects.is_empty() && popup_rects.is_empty() {
                        fp.clone()
                    } else {
                        auto::frame_fingerprint(&img, cap.x, cap.y, &page_exclusions)
                    };
                    let page_sfp = if prev_popup_rects.is_empty() && popup_rects.is_empty() {
                        sfp.clone()
                    } else {
                        auto::structure_fingerprint(&img, cap.x, cap.y, &page_exclusions)
                    };
                    let color_ratio = app
                        .auto_fingerprint
                        .as_ref()
                        .map(|prev| auto::fingerprint_change_ratio(prev, &page_fp))
                        .unwrap_or(0.0);
                    let structure_changed = app
                        .auto_structure_fingerprint
                        .as_ref()
                        .map(|prev| auto::structure_changed(prev, &page_sfp))
                        .unwrap_or(false);
                    let page_changed = structure_changed || color_ratio >= 0.12;
                    if page_changed {
                        app.auto_last_change = Some(now);
                        app.auto_dirty = true;
                        let structure_ratio = app
                            .auto_structure_fingerprint
                            .as_ref()
                            .map(|prev| {
                                let (_, _, c8, _, _, cells) =
                                    auto::structure_change_stats(prev, &page_sfp);
                                if cells > 0 {
                                    c8 as f32 / cells as f32
                                } else {
                                    0.0
                                }
                            })
                            .unwrap_or(0.0);
                        if !app.scroll_shifted && (color_ratio >= 0.5 || structure_ratio >= 0.5) {
                            app.overlay.hide();
                            app.last_payload = None;
                            stop_scroll_timer(app);
                            util::log_line(&format!(
                                "auto: large page change ({:.0}% color, {:.0}% structure); overlay hidden",
                                color_ratio * 100.0,
                                structure_ratio * 100.0
                            ));
                        } else if scrolling {
                            util::log_line("auto: scrolling; content changed; overlay kept");
                        } else if color_ratio >= 0.12 {
                            util::log_line(&format!(
                                "auto: page change ({:.0}%); overlay kept",
                                color_ratio * 100.0
                            ));
                        } else if structure_changed {
                            let (c3, c4, c5, c6, max_diff, cells) = app
                                .auto_structure_fingerprint
                                .as_ref()
                                .map(|prev| auto::structure_change_stats(prev, &page_sfp))
                                .unwrap_or((0, 0, 0, 0, 0, 0));
                            util::log_line(&format!(
                                "auto: page content changed (cells {c3}/{c4}/{c5}/{c6} of {cells}, max diff {max_diff}); overlay kept"
                            ));
                        }
                    }
                    app.auto_fingerprint = Some(fp);
                    app.auto_structure_fingerprint = Some(sfp);
                    app.scroll_shifted = false;
                    if popup_changed {
                        handle_popup_change(
                            app,
                            target,
                            target_raw,
                            rect,
                            &prev_popup_rects,
                            &popup_rects,
                            &popup_fp,
                            page_changed,
                            now,
                        );
                    }
                }
            }
        }
    }

    if scrolling {
        return;
    }

    let stable_ms = app
        .auto_last_change
        .map(|t| now.duration_since(t).as_millis())
        .unwrap_or(0);
    let since_last = app
        .auto_last_translate
        .map(|t| now.duration_since(t).as_millis())
        .unwrap_or(u128::MAX);
    if app.auto_dirty && !busy && stable_ms >= 300 && since_last >= 300 {
        app.auto_dirty = false;
        app.auto_last_translate = Some(now);
        let rect = current_rect.or_else(|| capture::client_rect_on_screen(target).ok());
        let title = app.auto_title.clone().unwrap_or_default();
        let mut cache_hit = false;
        if let (Some(rect), Some(sfp), Some(fp)) = (
            rect,
            app.auto_structure_fingerprint.clone(),
            app.auto_fingerprint.clone(),
        ) {
            if let Some(payload) = app.frame_cache.get(
                target_raw,
                rect,
                &title,
                &app.auto_popup_rects,
                &sfp,
            ) {
                let color_ratio = auto::fingerprint_change_ratio(&payload.fingerprint, &fp);
                let color_threshold = if app.auto_popup_rects.is_empty() {
                    0.12
                } else {
                    0.30
                };
                util::log_line(&format!(
                    "auto: cache candidate color_ratio={:.3}",
                    color_ratio
                ));
                if color_ratio < color_threshold {
                    app.edit_rects = payload.edit_rects.clone();
                    app.ai_rects = payload.ai_rects.clone();
                    app.special_rects = payload.special_rects.clone();
                    app.auto_popup_rects = payload.popup_rects.clone();
                    app.auto_popup_fingerprint = if payload.popup_rects.is_empty() {
                        None
                    } else {
                        Some(payload.popup_fingerprint.clone())
                    };
                    if payload.patches.is_empty() {
                        app.overlay.hide();
                        app.last_payload = None;
                        stop_scroll_timer(app);
                        util::log_line("auto: cache hit (0 patches); overlay hidden");
                        cache_hit = true;
                    } else {
                        match app.overlay.show(&payload) {
                            Ok(()) => {
                                app.overlay_target_rect =
                                    capture::client_rect_on_screen(target).ok();
                                app.button.raise();
                                app.last_payload = Some(payload.clone());
                                app.scroll_classified = false;
                                util::log_line(&format!(
                                    "auto: cache hit ({} patches); overlay reused",
                                    payload.patches.len()
                                ));
                                cache_hit = true;
                            }
                            Err(e) => {
                                app.overlay.hide();
                                app.last_payload = None;
                                stop_scroll_timer(app);
                                util::log_line(&format!(
                                    "failed to show cached overlay: {e:#}"
                                ));
                            }
                        }
                    }
                    if cache_hit {
                        app.auto_dirty = false;
                        app.auto_last_change = Some(now);
                    }
                } else {
                    util::log_line("auto: cache skipped (large color change)");
                }
            } else {
                util::log_line(&format!(
                    "auto: cache miss (entries={})",
                    app.frame_cache.len()
                ));
            }
        }
        if !cache_hit {
            begin_translation(app, target, true);
        }
    }
}

fn patch_in_rects(
    payload: &OverlayPayload,
    patch: &Patch,
    rects: &[(i32, i32, i32, i32)],
) -> bool {
    let cx = payload.screen_x + patch.x + patch.w / 2;
    let cy = payload.screen_y + patch.y + patch.h / 2;
    rects
        .iter()
        .any(|&(rx, ry, rw, rh)| cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh)
}

fn strip_popup_patches(
    app: &mut App,
    old_popup_rects: &[(i32, i32, i32, i32)],
    new_popup_rects: &[(i32, i32, i32, i32)],
) -> bool {
    if !app.overlay.visible() {
        return false;
    }
    let Some(current) = app.last_payload.clone() else {
        return false;
    };
    let mut rects = old_popup_rects.to_vec();
    rects.extend_from_slice(new_popup_rects);
    if rects.is_empty() {
        return false;
    }
    let before = current.patches.len();
    let mut cleaned = current.clone();
    cleaned
        .patches
        .retain(|p| !patch_in_rects(&current, p, &rects));
    if cleaned.patches.len() == before {
        return false;
    }
    cleaned.popup_rects = new_popup_rects.to_vec();
    if cleaned.patches.is_empty() {
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        util::log_line("auto: stale popup patches removed; overlay hidden");
        return true;
    }
    match app.overlay.show(&cleaned) {
        Ok(()) => {
            util::log_line(&format!(
                "auto: stale popup patches removed ({} patches kept)",
                cleaned.patches.len()
            ));
            app.last_payload = Some(cleaned);
            app.scroll_classified = false;
            true
        }
        Err(e) => {
            app.overlay.hide();
            app.last_payload = None;
            stop_scroll_timer(app);
            util::log_line(&format!(
                "failed to update overlay after popup change: {e:#}"
            ));
            false
        }
    }
}

fn handle_popup_change(
    app: &mut App,
    target: HWND,
    target_raw: isize,
    rect: (i32, i32, i32, i32),
    prev_popup_rects: &[(i32, i32, i32, i32)],
    popup_rects: &[(i32, i32, i32, i32)],
    popup_fp: &[u64],
    page_changed: bool,
    now: Instant,
) {
    if !popup_rects.is_empty() {
        let title = app.auto_title.clone().unwrap_or_default();
        if let Some(cached) = app
            .popup_cache
            .get(target_raw, rect, &title, popup_rects, popup_fp)
        {
            let current_matches = app.overlay.visible()
                && app
                    .last_payload
                    .as_ref()
                    .map(|p| {
                        p.target_hwnd == target_raw
                            && (p.screen_x, p.screen_y, p.width, p.height) == rect
                    })
                    .unwrap_or(false);
            let cached_popup_patches: Vec<Patch> = cached
                .patches
                .iter()
                .filter(|p| patch_in_rects(&cached, p, popup_rects))
                .cloned()
                .collect();
            let mut merged = cached.clone();
            merged.target_hwnd = target_raw;
            merged.screen_x = rect.0;
            merged.screen_y = rect.1;
            merged.width = rect.2;
            merged.height = rect.3;
            merged.popup_rects = popup_rects.to_vec();
            merged.popup_fingerprint = popup_fp.to_vec();
            if current_matches {
                let current = app.last_payload.as_ref().unwrap();
                let mut patches: Vec<Patch> = current
                    .patches
                    .iter()
                    .filter(|p| {
                        !patch_in_rects(current, p, prev_popup_rects)
                            && !patch_in_rects(current, p, popup_rects)
                    })
                    .cloned()
                    .collect();
                patches.extend(cached_popup_patches.iter().cloned());
                merged.patches = patches;
            } else {
                merged.patches = cached_popup_patches.clone();
            }
            if merged.patches.is_empty() {
                app.overlay.hide();
                app.last_payload = None;
                stop_scroll_timer(app);
                app.auto_dirty = page_changed || !current_matches;
                app.auto_last_change = Some(now);
                util::log_line("auto: popup cache hit (0 patches); overlay hidden");
                return;
            }
            match app.overlay.show(&merged) {
                Ok(()) => {
                    app.overlay_target_rect = capture::client_rect_on_screen(target).ok();
                    app.button.raise();
                    app.last_payload = Some(merged.clone());
                    app.scroll_classified = false;
                    app.auto_dirty = page_changed || !current_matches;
                    app.auto_last_change = Some(now);
                    util::log_line(&format!(
                        "auto: popup cache hit ({} patches, {} popup patches); overlay reused",
                        merged.patches.len(),
                        cached_popup_patches.len()
                    ));
                }
                Err(e) => {
                    app.overlay.hide();
                    app.last_payload = None;
                    stop_scroll_timer(app);
                    util::log_line(&format!("failed to show cached popup overlay: {e:#}"));
                }
            }
            return;
        }
        util::log_line(&format!(
            "auto: popup cache miss (entries={})",
            app.popup_cache.len()
        ));
    }
    strip_popup_patches(app, prev_popup_rects, popup_rects);
}

fn stop_scroll_timer(app: &mut App) {
    if app.scroll_timer_on {
        unsafe {
            let _ = KillTimer(Some(app.overlay.hwnd()), TIMER_SCROLL);
        }
        app.scroll_timer_on = false;
        app.scroll_tracker.reset();
        util::log_line(&format!(
            "scroll tracker: stopped (shifted {}, {} in {} ticks)",
            app.scroll_shift_total_x, app.scroll_shift_total_y, app.scroll_shift_ticks
        ));
        app.scroll_shift_total_x = 0;
        app.scroll_shift_total_y = 0;
        app.scroll_shift_ticks = 0;
    }
}

fn shift_overlay(app: &mut App, dx: i32, dy: i32, scroll_rect: Option<(i32, i32, i32, i32)>) {
    if dx == 0 && dy == 0 {
        return;
    }
    let popup_rects = app.auto_popup_rects.clone();
    if let Err(e) = app.overlay.shift(dx, dy, scroll_rect, &popup_rects) {
        util::log_line(&format!("scroll tracker: failed to shift overlay: {e:#}"));
        return;
    }
    if let Some(payload) = app.last_payload.as_mut() {
        if !app.scroll_classified {
            let screen_x = payload.screen_x;
            let screen_y = payload.screen_y;
            for p in &mut payload.patches {
                let cx = screen_x + p.x + p.w / 2;
                let cy = screen_y + p.y + p.h / 2;
                let in_scroll = match scroll_rect {
                    Some(sr) => cx >= sr.0 && cx < sr.0 + sr.2 && cy >= sr.1 && cy < sr.1 + sr.3,
                    None => true,
                };
                let in_popup = popup_rects.iter().any(|&(rx, ry, rw, rh)| {
                    cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh
                });
                p.scrolls = in_scroll && !in_popup;
            }
            app.scroll_classified = true;
        }
        for p in &mut payload.patches {
            if p.scrolls {
                p.x += dx;
                p.y += dy;
            }
        }
    }
    app.scroll_shift_total_x += dx;
    app.scroll_shift_total_y += dy;
    app.scroll_shift_ticks += 1;
    app.scroll_shifted = true;
}

fn scroll_tick(app: &mut App) {
    if !app.auto_mode || !scroll::is_scrolling(1200) {
        stop_scroll_timer(app);
        return;
    }
    let now = Instant::now();
    app.auto_last_change = Some(now);
    let fg = unsafe { GetForegroundWindow() };
    if !is_valid_target(fg) || app.auto_target != Some(fg.0 as isize) {
        stop_scroll_timer(app);
        return;
    }
    if !app.overlay.visible() {
        return;
    }
    let Some(rect) = capture::client_rect_on_screen(fg).ok() else {
        return;
    };
    let Some(delta) = app.scroll_tracker.track(fg, rect, &app.ai_rects) else {
        return;
    };
    if delta.dx == 0 && delta.dy == 0 {
        return;
    }
    shift_overlay(app, delta.dx, delta.dy, delta.scroll_rect);
    app.auto_dirty = true;
    app.auto_last_change = Some(now);
}

fn handle_button_message(app: &mut App, msg: &MSG) {
    match msg.message {
        WM_LBUTTONDOWN => app.button.begin_drag(),
        WM_MOUSEMOVE => {
            if app.button.is_dragging() {
                app.button.drag_to_cursor();
            }
        }
        WM_LBUTTONUP => {
            let moved = app.button.end_drag();
            if moved {
                save_ui_state(app);
                if app.auto_mode {
                    app.auto_fingerprint = None;
                    app.auto_structure_fingerprint = None;
                    app.auto_popup_rects.clear();
                    app.auto_popup_fingerprint = None;
                    app.auto_dirty = false;
                    app.auto_last_change = Some(Instant::now());
                }
                util::log_line("floating button moved");
            } else {
                toggle_auto_mode(app);
            }
        }
        WM_RBUTTONUP => {
            let cmd = tray::show_menu(
                app.button.hwnd(),
                app.auto_mode,
                app.follow_capy,
                app.show_button,
                app.translate_ai_output,
            );
            handle_menu_command(app, cmd);
        }
        _ => {}
    }
}

fn handle_menu_command(app: &mut App, cmd: Option<tray::TrayCommand>) {
    match cmd {
        Some(tray::TrayCommand::Translate) => manual_translate(app),
        Some(tray::TrayCommand::Hide) => {
            app.overlay.hide();
            app.last_payload = None;
            stop_scroll_timer(app);
            util::log_line("overlay hidden from menu");
        }
        Some(tray::TrayCommand::ToggleAuto) => toggle_auto_mode(app),
        Some(tray::TrayCommand::ToggleFollowCapy) => set_follow_capy(app, !app.follow_capy),
        Some(tray::TrayCommand::ToggleButton) => set_show_button(app, !app.show_button),
        Some(tray::TrayCommand::ToggleAiOutput) => {
            set_translate_ai_output(app, !app.translate_ai_output)
        }
        Some(tray::TrayCommand::ClearCache) => clear_caches(app),
        Some(tray::TrayCommand::EditConfig) => tray::open_config_file(),
        Some(tray::TrayCommand::OpenConfigDir) => tray::open_config_dir(),
        Some(tray::TrayCommand::Quit) => unsafe {
            let _ = PostMessageW(
                Some(app.overlay.hwnd()),
                WM_HOTKEY,
                WPARAM(HOTKEY_QUIT_ID as usize),
                LPARAM(0),
            );
        },
        None => {}
    }
}

fn handle_tray(app: &mut App, event: u32) {
    match event {
        WM_LBUTTONUP => {
            util::log_line("tray left click");
            start_translation(app);
        }
        WM_RBUTTONUP => {
            util::log_line("tray right click");
            let cmd = tray::show_menu(
                app.overlay.hwnd(),
                app.auto_mode,
                app.follow_capy,
                app.show_button,
                app.translate_ai_output,
            );
            handle_menu_command(app, cmd);
        }
        _ => {}
    }
}

fn handle_ready(app: &mut App) {
    let outcome = { app.shared.lock().unwrap().take() };
    let Some(outcome) = outcome else {
        return;
    };
    if outcome.auto_requested && !app.auto_mode {
        util::log_line("auto mode disabled; result discarded");
        return;
    }
    if outcome.auto_requested && scroll::is_scrolling(1200) {
        util::log_line("scrolling; auto result discarded; overlay kept");
        app.auto_dirty = true;
        app.auto_last_change = Some(Instant::now());
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        return;
    }
    match outcome.result {
        Ok(mut payload) => {
            let target = hwnd_from_raw(outcome.target);
            let fg = unsafe { GetForegroundWindow() };
            let target_active = fg == target || fg == app.overlay.hwnd() || fg == app.button.hwnd();
            let still_valid =
                unsafe { IsWindow(Some(target)).as_bool() && !IsIconic(target).as_bool() && target_active };
            if !still_valid {
                util::log_line("target changed during translation; result discarded");
                if outcome.auto_requested {
                    app.auto_dirty = true;
                    app.auto_target = None;
                }
                return;
            }
            app.edit_rects = payload.edit_rects.clone();
            app.ai_rects = payload.ai_rects.clone();
            app.special_rects = payload.special_rects.clone();
            app.auto_popup_rects = payload.popup_rects.clone();
            app.auto_popup_fingerprint = if payload.popup_rects.is_empty() {
                None
            } else {
                Some(payload.popup_fingerprint.clone())
            };
            if app.auto_mode && !check_auto_stability(app, &mut payload) {
                app.auto_dirty = true;
                app.auto_last_change = Some(Instant::now());
                return;
            }
            app.auto_structure_fingerprint = Some(payload.structure_fingerprint.clone());
            let cache_rect = (payload.screen_x, payload.screen_y, payload.width, payload.height);
            let cache_title = app.auto_title.clone().unwrap_or_default();
            app.frame_cache.put(
                payload.target_hwnd,
                cache_rect,
                cache_title.clone(),
                payload.popup_rects.clone(),
                payload.structure_fingerprint.clone(),
                payload.clone(),
            );
            util::log_line(&format!(
                "frame cache: stored ({} entries)",
                app.frame_cache.len()
            ));
            if !payload.popup_rects.is_empty() && !payload.popup_fingerprint.is_empty() {
                app.popup_cache.put(
                    payload.target_hwnd,
                    cache_rect,
                    cache_title,
                    payload.popup_rects.clone(),
                    payload.popup_fingerprint.clone(),
                    payload.clone(),
                );
                util::log_line(&format!(
                    "popup cache: stored ({} entries)",
                    app.popup_cache.len()
                ));
            }
            if payload.patches.is_empty() {
                util::log_line("no translatable text found; overlay not shown");
                app.overlay.hide();
                app.last_payload = None;
                stop_scroll_timer(app);
                return;
            }
            match app.overlay.show(&payload) {
                Ok(()) => {
                    app.overlay_target_rect = capture::client_rect_on_screen(target).ok();
                    app.button.raise();
                    app.last_payload = Some(payload.clone());
                    app.scroll_classified = false;
                    util::log_line(&format!("overlay shown with {} patches", payload.patches.len()));
                }
                Err(e) => {
                    app.overlay.hide();
                    app.last_payload = None;
                    stop_scroll_timer(app);
                    util::log_line(&format!("failed to show overlay: {e:#}"));
                }
            }
        }
        Err(e) => {
            util::log_line(&format!("translation failed: {e}; overlay kept"));
            if outcome.auto_requested && app.auto_mode {
                app.auto_dirty = false;
                app.auto_last_change = Some(Instant::now());
            }
        }
    }
}

struct AutoFingerprints {
    full_fp: Vec<u8>,
    full_sfp: Vec<u64>,
    page_fp: Vec<u8>,
    page_sfp: Vec<u64>,
    popup_rects: Vec<(i32, i32, i32, i32)>,
    popup_fp: Vec<u64>,
}

fn current_auto_fingerprints(app: &App, payload: &OverlayPayload) -> Option<AutoFingerprints> {
    let target = hwnd_from_raw(payload.target_hwnd);
    capture::capture_window_client(target).ok().and_then(|cap| {
        if cap.image.width < 16 || cap.image.height < 16 {
            return None;
        }
        let popup_rects = uia::popup_rects(
            target,
            (cap.x, cap.y, cap.image.width, cap.image.height),
            &payload.ai_rects,
        );
        let popup_fp = if popup_rects.is_empty() {
            Vec::new()
        } else {
            auto::structure_fingerprint_in_rects(&cap.image, cap.x, cap.y, &popup_rects)
        };
        let ai_exclusions = uia::subtract_rects(&payload.ai_rects, &popup_rects);
        let mut img = cap.image;
        let mut exclusions: Vec<(i32, i32, i32, i32)> = if app.button.is_visible() {
            vec![app.button.rect()]
        } else {
            Vec::new()
        };
        exclusions.extend_from_slice(&payload.edit_rects);
        exclusions.extend_from_slice(&ai_exclusions);
        exclusions.extend_from_slice(&payload.special_rects);
        if !cap.printwindow {
            for p in &payload.patches {
                exclusions.push((payload.screen_x + p.x, payload.screen_y + p.y, p.w, p.h));
            }
        }
        auto::mask_rects(&mut img, cap.x, cap.y, &exclusions);
        let full_fp = auto::frame_fingerprint(&img, cap.x, cap.y, &exclusions);
        let mut struct_exclusions = exclusions.clone();
        struct_exclusions.extend_from_slice(&cap.popups);
        let full_sfp = auto::structure_fingerprint(&img, cap.x, cap.y, &struct_exclusions);
        let mut page_exclusions = exclusions.clone();
        page_exclusions.extend_from_slice(&payload.popup_rects);
        page_exclusions.extend_from_slice(&popup_rects);
        page_exclusions.extend_from_slice(&cap.popups);
        let (page_fp, page_sfp) = if payload.popup_rects.is_empty() && popup_rects.is_empty() {
            (full_fp.clone(), full_sfp.clone())
        } else {
            (
                auto::frame_fingerprint(&img, cap.x, cap.y, &page_exclusions),
                auto::structure_fingerprint(&img, cap.x, cap.y, &page_exclusions),
            )
        };
        Some(AutoFingerprints {
            full_fp,
            full_sfp,
            page_fp,
            page_sfp,
            popup_rects,
            popup_fp,
        })
    })
}

fn check_auto_stability(app: &mut App, payload: &mut OverlayPayload) -> bool {
    let current = current_auto_fingerprints(app, payload);
    app.auto_last_change = Some(Instant::now());
    if let Some(cur) = current {
        if !popup_rects_close(&cur.popup_rects, &payload.popup_rects) {
            util::log_line("auto: popup state changed during translation; result discarded");
            app.auto_dirty = true;
            return false;
        }
        let popup_changed = !cur.popup_rects.is_empty()
            && !payload.popup_fingerprint.is_empty()
            && auto::popup_structure_changed(&payload.popup_fingerprint, &cur.popup_fp);
        if popup_changed {
            let (changed, active, max_diff) =
                auto::popup_structure_stats(&payload.popup_fingerprint, &cur.popup_fp);
            util::log_line(&format!(
                "auto: popup content changed during translation (changed {changed} of {active}, max diff {max_diff}); result discarded, will retranslate"
            ));
            app.auto_dirty = true;
            return false;
        }
        let structure_changed = auto::structure_changed(&payload.structure_fingerprint, &cur.page_sfp);
        let color_ratio = auto::fingerprint_change_ratio(&payload.fingerprint, &cur.page_fp);
        let stats = if structure_changed {
            Some(auto::structure_change_stats(
                &payload.structure_fingerprint,
                &cur.page_sfp,
            ))
        } else {
            None
        };
        app.auto_fingerprint = Some(cur.full_fp);
        app.auto_structure_fingerprint = Some(cur.full_sfp);
        app.auto_popup_rects = cur.popup_rects.clone();
        app.auto_popup_fingerprint = if cur.popup_rects.is_empty() {
            None
        } else {
            Some(cur.popup_fp.clone())
        };
        payload.popup_rects = cur.popup_rects;
        payload.popup_fingerprint = cur.popup_fp;
        let changed = structure_changed || color_ratio >= 0.12;
        app.auto_dirty = changed;
        let structure_ratio = stats
            .map(|(_, _, c8, _, _, cells)| {
                if cells > 0 {
                    c8 as f32 / cells as f32
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        if color_ratio >= 0.5 || structure_ratio >= 0.5 {
            app.overlay.hide();
            app.last_payload = None;
            stop_scroll_timer(app);
            util::log_line(&format!(
                "auto: large page change during translation ({:.0}% color, {:.0}% structure); overlay hidden",
                color_ratio * 100.0,
                structure_ratio * 100.0
            ));
        }
        if let Some((c4, c6, c8, c10, max_diff, cells)) = stats {
            util::log_line(&format!(
                "auto: content changed during translation (cells {c4}/{c6}/{c8}/{c10} of {cells}, max diff {max_diff}); result discarded, will retranslate"
            ));
        } else if color_ratio >= 0.12 {
            util::log_line("auto: large color change during translation; result discarded, will retranslate");
        }
        !changed
    } else {
        app.auto_fingerprint = None;
        app.auto_structure_fingerprint = None;
        app.auto_dirty = false;
        true
    }
}

fn check_overlay_target(app: &mut App) {
    if !app.overlay.visible() {
        return;
    }
    let Some(target_raw) = app.overlay.target() else {
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        return;
    };
    let target = hwnd_from_raw(target_raw);
    let fg = unsafe { GetForegroundWindow() };
    let target_active = fg == target || fg == app.overlay.hwnd() || fg == app.button.hwnd();
    let valid = unsafe { IsWindow(Some(target)).as_bool() && !IsIconic(target).as_bool() && target_active };
    if !valid {
        app.overlay.hide();
        app.last_payload = None;
        stop_scroll_timer(app);
        util::log_line("overlay hidden: target window no longer active");
        return;
    }
    if let (Some(rect), Ok(current)) = (app.overlay_target_rect, capture::client_rect_on_screen(target)) {
        if current != rect {
            app.overlay.hide();
            app.last_payload = None;
            stop_scroll_timer(app);
            app.frame_cache.clear();
            app.popup_cache.clear();
            app.edit_rects.clear();
            app.ai_rects.clear();
            app.special_rects.clear();
            app.auto_popup_rects.clear();
            app.auto_popup_fingerprint = None;
            uia::set_popup_watch(false);
            util::log_line("overlay hidden: target window geometry changed");
        }
    }
}
