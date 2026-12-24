use crate::util;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::fs;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

const BUTTON_W: i32 = 160;
const BUTTON_H: i32 = 44;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct UiState {
    #[serde(default)]
    pub button_x: Option<i32>,
    #[serde(default)]
    pub button_y: Option<i32>,
    #[serde(default)]
    pub auto_mode: bool,
}

pub fn load_state() -> UiState {
    let path = util::app_data_dir().join("state.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<UiState>(&text).ok())
        .unwrap_or_default()
}

pub fn save_state(state: &UiState) {
    let path = util::app_data_dir().join("state.json");
    if let Ok(text) = serde_json::to_string_pretty(state) {
        let _ = fs::write(path, text);
    }
}

unsafe extern "system" fn button_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct FloatingButton {
    hwnd: HWND,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    on: bool,
    font_px: i32,
    visible: bool,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_start_pos: (i32, i32),
    moved: bool,
}

impl FloatingButton {
    pub fn create(saved_x: Option<i32>, saved_y: Option<i32>, on: bool, font_px: i32) -> Result<Self> {
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("WinScreenTranslatorButtonWindow");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(button_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: HINSTANCE(hinstance.0),
                hIcon: HICON::default(),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                hbrBackground: HBRUSH::default(),
                lpszMenuName: PCWSTR::null(),
                lpszClassName: class_name,
            };
            let atom = RegisterClassW(&wc);
            if atom == 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() != Some(1410) {
                    return Err(anyhow!("RegisterClassW(button) failed: {err}"));
                }
            }
            let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                w!("Windows 屏幕翻译"),
                WS_POPUP,
                0,
                0,
                BUTTON_W,
                BUTTON_H,
                None,
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )?;

            let (vx, vy, vw, vh) = virtual_screen();
            let default_x = GetSystemMetrics(SM_CXSCREEN) - BUTTON_W - 24;
            let default_y = GetSystemMetrics(SM_CYSCREEN) - BUTTON_H - 96;
            let mut x = saved_x.unwrap_or(default_x);
            let mut y = saved_y.unwrap_or(default_y);
            if x < vx || y < vy || x + BUTTON_W > vx + vw || y + BUTTON_H > vy + vh {
                x = default_x;
                y = default_y;
            }
            x = x.clamp(vx, (vx + vw - BUTTON_W).max(vx));
            y = y.clamp(vy, (vy + vh - BUTTON_H).max(vy));

            let button = Self {
                hwnd,
                x,
                y,
                w: BUTTON_W,
                h: BUTTON_H,
                on,
                font_px: font_px.clamp(12, 28),
                visible: true,
                dragging: false,
                drag_start_cursor: POINT::default(),
                drag_start_pos: (x, y),
                moved: false,
            };
            button.render()?;
            Ok(button)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn rect(&self) -> (i32, i32, i32, i32) {
        (self.x, self.y, self.w, self.h)
    }

    pub fn position(&self) -> (i32, i32) {
        (self.x, self.y)
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        unsafe {
            if visible {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    self.x,
                    self.y,
                    self.w,
                    self.h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn raise(&self) {
        if !self.visible {
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn set_on(&mut self, on: bool) -> Result<()> {
        if self.on != on {
            self.on = on;
            unsafe {
                self.render()?;
            }
        }
        Ok(())
    }

    pub fn begin_drag(&mut self) {
        unsafe {
            let _ = SetCapture(self.hwnd);
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.dragging = true;
        self.drag_start_cursor = pt;
        self.drag_start_pos = (self.x, self.y);
        self.moved = false;
    }

    pub fn drag_to_cursor(&mut self) {
        if !self.dragging {
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let dx = pt.x - self.drag_start_cursor.x;
        let dy = pt.y - self.drag_start_cursor.y;
        if dx.abs() + dy.abs() > 3 {
            self.moved = true;
        }
        if !self.moved {
            return;
        }
        let (nx, ny) = self.clamp_pos(self.drag_start_pos.0 + dx, self.drag_start_pos.1 + dy);
        if nx != self.x || ny != self.y {
            self.x = nx;
            self.y = ny;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    nx,
                    ny,
                    self.w,
                    self.h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    pub fn end_drag(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        unsafe {
            let _ = ReleaseCapture();
        }
        self.moved
    }

    fn clamp_pos(&self, x: i32, y: i32) -> (i32, i32) {
        let (vx, vy, vw, vh) = virtual_screen();
        (
            x.clamp(vx, (vx + vw - self.w).max(vx)),
            y.clamp(vy, (vy + vh - self.h).max(vy)),
        )
    }

    unsafe fn render(&self) -> Result<()> {
        let w = self.w;
        let h = self.h;
        let (bg, fg, border, dot) = if self.on {
            ([37u8, 99, 235], [255u8, 255, 255], [96u8, 165, 250], [134u8, 239, 172])
        } else {
            ([39u8, 39, 46], [228u8, 228, 231], [82u8, 82, 91], [113u8, 113, 122])
        };
        let text = if self.on { "自动翻译 开" } else { "自动翻译 关" };

        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err(anyhow!("GetDC failed"));
        }
        let temp_dc = CreateCompatibleDC(Some(screen_dc));
        if temp_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err(anyhow!("CreateCompatibleDC failed"));
        }

        let result = (|| -> Result<()> {
            let bi = create_bitmap_info(w, h);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(temp_dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            if bits.is_null() {
                let _ = DeleteObject(hbmp.into());
                return Err(anyhow!("button DIB bits is null"));
            }
            let old_obj = SelectObject(temp_dc, hbmp.into());

            let draw_result = (|| -> Result<()> {
                let rect = RECT { left: 0, top: 0, right: w, bottom: h };
                let brush = CreateSolidBrush(colorref(bg));
                if !brush.is_invalid() {
                    FillRect(temp_dc, &rect, brush);
                    let _ = DeleteObject(brush.into());
                }
                let _ = SetBkMode(temp_dc, TRANSPARENT);
                let text_u16: Vec<u16> = text.encode_utf16().collect();
                let font = CreateFontW(
                    -self.font_px,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    w!("Microsoft YaHei UI"),
                );
                let prev = SelectObject(temp_dc, font.into());
                SetTextColor(temp_dc, colorref(fg));
                let mut text_buf = text_u16;
                let mut text_rect = RECT { left: 36, top: 0, right: w - 10, bottom: h };
                DrawTextW(
                    temp_dc,
                    &mut text_buf,
                    &mut text_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(temp_dc, prev);
                let _ = DeleteObject(font.into());
                let _ = GdiFlush();

                let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
                std::ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), pixels.len());

                let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];
                composite_pill(&mut canvas, w, h, &pixels, bg, fg, border);
                draw_dot(&mut canvas, w, h, 21.0, h as f32 * 0.5, 5.0, dot);

                std::ptr::copy_nonoverlapping(canvas.as_ptr(), bits as *mut u8, canvas.len());
                let _ = GdiFlush();

                let pt_dst = POINT { x: self.x, y: self.y };
                let size = SIZE { cx: w, cy: h };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let flags = SWP_NOACTIVATE
                    | if self.visible {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_HIDEWINDOW
                    };
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    self.x,
                    self.y,
                    w,
                    h,
                    flags,
                );
                UpdateLayeredWindow(
                    self.hwnd,
                    Some(screen_dc),
                    Some(&pt_dst),
                    Some(&size),
                    Some(temp_dc),
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )?;
                if self.visible {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
                Ok(())
            })();

            SelectObject(temp_dc, old_obj);
            let _ = DeleteObject(hbmp.into());
            draw_result
        })();

        let _ = DeleteDC(temp_dc);
        ReleaseDC(None, screen_dc);
        result
    }
}

fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        (vx, vy, vw, vh)
    }
}

fn colorref(rgb: [u8; 3]) -> COLORREF {
    COLORREF((rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16))
}

fn create_bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD::default(); 1],
    }
}

fn composite_pill(canvas: &mut [u8], w: i32, h: i32, pixels: &[u8], bg: [u8; 3], fg: [u8; 3], border: [u8; 3]) {
    let pw = w as usize;
    let ph = h as usize;
    let radius = h as f32 * 0.5;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let border_width = 1.4f32;
    let _ = bg;
    for py in 0..ph {
        let y = py as f32 + 0.5;
        let qy = (y - cy).abs() - (cy - radius);
        for px in 0..pw {
            let x = px as f32 + 0.5;
            let qx = (x - cx).abs() - (cx - radius);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let inside = qx.max(qy).min(0.0);
            let dist = outside + inside - radius;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let si = (py * pw + px) * 4;
            let mut r = pixels[si + 2] as f32;
            let mut g = pixels[si + 1] as f32;
            let mut b = pixels[si] as f32;
            if dist > -border_width {
                let t = ((dist + border_width) / border_width).clamp(0.0, 1.0);
                r += (border[0] as f32 - r) * t;
                g += (border[1] as f32 - g) * t;
                b += (border[2] as f32 - b) * t;
            }
            let di = (py * pw + px) * 4;
            canvas[di] = (b * cov).round().clamp(0.0, 255.0) as u8;
            canvas[di + 1] = (g * cov).round().clamp(0.0, 255.0) as u8;
            canvas[di + 2] = (r * cov).round().clamp(0.0, 255.0) as u8;
            canvas[di + 3] = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    let _ = fg;
}

fn draw_dot(canvas: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, radius: f32, color: [u8; 3]) {
    let pw = w as usize;
    let x0 = ((cx - radius - 1.0).floor() as i32).max(0);
    let x1 = ((cx + radius + 1.0).ceil() as i32).min(w - 1);
    let y0 = ((cy - radius - 1.0).floor() as i32).max(0);
    let y1 = ((cy + radius + 1.0).ceil() as i32).min(h - 1);
    for py in y0..=y1 {
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let di = (py as usize * pw + px as usize) * 4;
            if canvas[di + 3] == 0 {
                continue;
            }
            for (ci, ch) in color.iter().enumerate() {
                let idx = di + (2 - ci);
                let old = canvas[idx] as f32;
                canvas[idx] = (old + (*ch as f32 - old) * cov).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}
