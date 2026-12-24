use crate::config;
use crate::util;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_TRAY: u32 = WM_APP + 2;
const TRAY_UID: u32 = 1;

pub enum TrayCommand {
    Translate,
    Hide,
    ToggleAuto,
    ToggleFollowCapy,
    ToggleButton,
    ToggleAiOutput,
    ClearCache,
    EditConfig,
    OpenConfigDir,
    Quit,
}

pub struct Tray {
    hwnd: HWND,
    active: bool,
}

impl Tray {
    pub fn add(hwnd: HWND, tooltip: &str) -> Option<Self> {
        unsafe {
            let icon = LoadIconW(None, IDI_INFORMATION)
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default();
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = TRAY_UID;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            nid.hIcon = icon;
            for (slot, ch) in nid.szTip.iter_mut().zip(tooltip.encode_utf16().take(127)) {
                *slot = ch;
            }
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                Some(Self { hwnd, active: true })
            } else {
                None
            }
        }
    }

    pub fn set_tooltip(&self, tooltip: &str) {
        if !self.active {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            nid.uFlags = NIF_TIP;
            for (slot, ch) in nid.szTip.iter_mut().zip(tooltip.encode_utf16().take(127)) {
                *slot = ch;
            }
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        unsafe {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = TRAY_UID;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

pub fn show_menu(
    hwnd: HWND,
    auto_on: bool,
    follow_capy: bool,
    show_button: bool,
    translate_ai_output: bool,
) -> Option<TrayCommand> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("翻译当前窗口"));
        let _ = AppendMenuW(menu, MF_STRING, 2, w!("隐藏翻译浮层"));
        let auto_label = if auto_on { "关闭自动翻译" } else { "开启自动翻译" };
        let auto_w: Vec<u16> = auto_label.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = AppendMenuW(menu, MF_STRING, 3, PCWSTR(auto_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let follow_flags = if follow_capy { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, follow_flags, 4, w!("随目标应用启动"));
        let button_flags = if show_button { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, button_flags, 7, w!("显示浮窗按钮"));
        let ai_flags = if translate_ai_output { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, ai_flags, 9, w!("翻译 AI 回复内容"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, 10, w!("清理缓存"));
        let _ = AppendMenuW(menu, MF_STRING, 8, w!("编辑配置文件"));
        let _ = AppendMenuW(menu, MF_STRING, 5, w!("打开配置目录"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, 6, w!("退出"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match cmd {
            1 => Some(TrayCommand::Translate),
            2 => Some(TrayCommand::Hide),
            3 => Some(TrayCommand::ToggleAuto),
            4 => Some(TrayCommand::ToggleFollowCapy),
            5 => Some(TrayCommand::OpenConfigDir),
            6 => Some(TrayCommand::Quit),
            7 => Some(TrayCommand::ToggleButton),
            8 => Some(TrayCommand::EditConfig),
            9 => Some(TrayCommand::ToggleAiOutput),
            10 => Some(TrayCommand::ClearCache),
            _ => None,
        }
    }
}

fn shell_open(path: &std::path::Path) {
    let path_w: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let result = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            util::log_line(&format!("failed to open path: {}", path.display()));
        }
    }
}

pub fn open_config_dir() {
    shell_open(&util::app_data_dir());
}

pub fn open_config_file() {
    let _ = config::load_config();
    shell_open(&config::config_path());
}
