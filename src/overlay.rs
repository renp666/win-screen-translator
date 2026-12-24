use anyhow::{anyhow, Result};
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Patch {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    #[serde(default)]
    pub font_px: i32,
    #[serde(default)]
    pub font_weight: i32,
    #[serde(default)]
    pub pad_left: i32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct OverlayPayload {
    pub target_hwnd: isize,
    pub screen_x: i32,
    pub screen_y: i32,
    pub width: i32,
    pub height: i32,
    pub patches: Vec<Patch>,
    #[serde(default)]
    pub edit_rects: Vec<(i32, i32, i32, i32)>,
    #[serde(default)]
    pub ai_rects: Vec<(i32, i32, i32, i32)>,
    #[serde(default)]
    pub special_rects: Vec<(i32, i32, i32, i32)>,
    #[serde(skip)]
    pub popup_rects: Vec<(i32, i32, i32, i32)>,
    #[serde(skip)]
    pub fingerprint: Vec<u8>,
    #[serde(skip)]
    pub structure_fingerprint: Vec<u64>,
    #[serde(skip)]
    pub popup_fingerprint: Vec<u64>,
}

pub fn hwnd_from_raw(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

fn colorref(rgb: [u8; 3]) -> COLORREF {
    COLORREF((rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16))
}

unsafe extern "system" fn overlay_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct Overlay {
    hwnd: HWND,
    visible: bool,
    target: Option<isize>,
    patch_rects: Vec<(i32, i32, i32, i32)>,
}

impl Overlay {
    pub fn create() -> Result<Self> {
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let class_name = w!("WinScreenTranslatorOverlayWindow");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(overlay_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: HINSTANCE(hinstance.0),
                hIcon: HICON::default(),
                hCursor: HCURSOR::default(),
                hbrBackground: HBRUSH::default(),
                lpszMenuName: PCWSTR::null(),
                lpszClassName: class_name,
            };
            let atom = RegisterClassW(&wc);
            if atom == 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() != Some(1410) {
                    return Err(anyhow!("RegisterClassW failed: {err}"));
                }
            }
            let ex_style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                w!("Windows 屏幕翻译"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )?;
            let _ = ShowWindow(hwnd, SW_HIDE);
            Ok(Self {
                hwnd,
                visible: false,
                target: None,
                patch_rects: Vec::new(),
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn target(&self) -> Option<isize> {
        self.target
    }

    pub fn patch_rects(&self) -> &[(i32, i32, i32, i32)] {
        &self.patch_rects
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
            self.target = None;
            self.patch_rects.clear();
        }
    }

    pub fn show(&mut self, payload: &OverlayPayload) -> Result<()> {
        if payload.width <= 0 || payload.height <= 0 {
            return Err(anyhow!("invalid overlay size {}x{}", payload.width, payload.height));
        }
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return Err(anyhow!("GetDC failed"));
            }
            let result = self.render(screen_dc, payload);
            ReleaseDC(None, screen_dc);
            result?;
        }
        self.visible = true;
        self.target = Some(payload.target_hwnd);
        self.patch_rects = payload
            .patches
            .iter()
            .map(|p| (payload.screen_x + p.x, payload.screen_y + p.y, p.w, p.h))
            .collect();
        Ok(())
    }

    unsafe fn render(&self, screen_dc: HDC, payload: &OverlayPayload) -> Result<()> {
        let w = payload.width;
        let h = payload.height;
        let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];

        let temp_dc = CreateCompatibleDC(Some(screen_dc));
        if temp_dc.is_invalid() {
            return Err(anyhow!("CreateCompatibleDC failed"));
        }

        let result = (|| -> Result<()> {
            for patch in &payload.patches {
                if patch.w <= 0 || patch.h <= 0 {
                    continue;
                }
                let pixels = render_patch(temp_dc, patch)?;
                composite_patch(&mut canvas, w, h, patch, &pixels);
            }

            let bi = create_bitmap_info(w, h);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(temp_dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            if bits.is_null() {
                let _ = DeleteObject(hbmp.into());
                return Err(anyhow!("overlay DIB bits is null"));
            }
            let old_obj = SelectObject(temp_dc, hbmp.into());
            std::ptr::copy_nonoverlapping(canvas.as_ptr(), bits as *mut u8, canvas.len());
            let _ = GdiFlush();

            let pt_dst = POINT { x: payload.screen_x, y: payload.screen_y };
            let size = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                payload.screen_x,
                payload.screen_y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let update = UpdateLayeredWindow(
                self.hwnd,
                Some(screen_dc),
                Some(&pt_dst),
                Some(&size),
                Some(temp_dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(temp_dc, old_obj);
            let _ = DeleteObject(hbmp.into());
            update?;
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            Ok(())
        })();

        let _ = DeleteDC(temp_dc);
        result
    }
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

unsafe fn render_patch(dc: HDC, patch: &Patch) -> Result<Vec<u8>> {
    let bi = create_bitmap_info(patch.w, patch.h);
    let mut bits: *mut c_void = std::ptr::null_mut();
    let hbmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
    if bits.is_null() {
        let _ = DeleteObject(hbmp.into());
        return Err(anyhow!("patch DIB bits is null"));
    }
    let old_obj = SelectObject(dc, hbmp.into());

    let result = (|| -> Result<Vec<u8>> {
        let rect = RECT { left: 0, top: 0, right: patch.w, bottom: patch.h };
        let brush = CreateSolidBrush(colorref(patch.bg));
        if !brush.is_invalid() {
            FillRect(dc, &rect, brush);
            let _ = DeleteObject(brush.into());
        }
        let _ = SetBkMode(dc, TRANSPARENT);

        let text_u16: Vec<u16> = patch.text.encode_utf16().collect();
        if !text_u16.is_empty() {
            let mut font_px = if patch.font_px > 0 {
                patch.font_px
            } else {
                (((patch.h - 4).max(8) as f32) * 0.78).round() as i32 + 4
            };
            font_px = font_px.clamp(10, 44);
            let font_weight = if patch.font_weight > 0 {
                patch.font_weight
            } else {
                FW_SEMIBOLD.0 as i32
            };
            let pad_left = if patch.pad_left > 0 { patch.pad_left } else { 3 };
            let mut chosen: Option<(HFONT, HGDIOBJ)> = None;
            while font_px >= 10 {
                let font = CreateFontW(
                    -font_px,
                    0,
                    0,
                    0,
                    font_weight,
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
                let prev = SelectObject(dc, font.into());
                let mut size = SIZE::default();
                let measured = GetTextExtentPoint32W(dc, &text_u16, &mut size).as_bool();
                let fits = !measured || (size.cx as i32) <= patch.w - pad_left - 3 || font_px <= 10;
                if fits {
                    chosen = Some((font, prev));
                    break;
                }
                SelectObject(dc, prev);
                let _ = DeleteObject(font.into());
                font_px -= 1;
            }
            if let Some((font, prev)) = chosen {
                SetTextColor(dc, colorref(patch.fg));
                let mut text = text_u16;
                let mut text_rect = RECT { left: pad_left, top: 0, right: patch.w - 3, bottom: patch.h };
                let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
                DrawTextW(dc, &mut text, &mut text_rect, flags);
                SelectObject(dc, prev);
                let _ = DeleteObject(font.into());
            }
        }

        let _ = GdiFlush();
        let mut out = vec![0u8; (patch.w as usize) * (patch.h as usize) * 4];
        std::ptr::copy_nonoverlapping(bits as *const u8, out.as_mut_ptr(), out.len());
        Ok(out)
    })();

    SelectObject(dc, old_obj);
    let _ = DeleteObject(hbmp.into());
    result
}

fn composite_patch(canvas: &mut [u8], canvas_w: i32, canvas_h: i32, patch: &Patch, pixels: &[u8]) {
    let pw = patch.w as usize;
    let ph = patch.h as usize;
    if pw == 0 || ph == 0 || pixels.len() < pw * ph * 4 {
        return;
    }
    let radius = 0.0f32;
    let cx = patch.w as f32 * 0.5;
    let cy = patch.h as f32 * 0.5;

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
            let fx = patch.x + px as i32;
            let fy = patch.y + py as i32;
            if fx < 0 || fy < 0 || fx >= canvas_w || fy >= canvas_h {
                continue;
            }
            let si = (py * pw + px) * 4;
            let r = pixels[si + 2] as f32;
            let g = pixels[si + 1] as f32;
            let b = pixels[si] as f32;
            let di = ((fy as usize) * (canvas_w as usize) + fx as usize) * 4;
            let inv = 1.0 - cov;
            let dr = canvas[di + 2] as f32;
            let dg = canvas[di + 1] as f32;
            let db = canvas[di] as f32;
            let da = canvas[di + 3] as f32;
            canvas[di] = (b * cov + db * inv).round().clamp(0.0, 255.0) as u8;
            canvas[di + 1] = (g * cov + dg * inv).round().clamp(0.0, 255.0) as u8;
            canvas[di + 2] = (r * cov + dr * inv).round().clamp(0.0, 255.0) as u8;
            canvas[di + 3] = (cov * 255.0 + da * inv).round().clamp(0.0, 255.0) as u8;
        }
    }
}
