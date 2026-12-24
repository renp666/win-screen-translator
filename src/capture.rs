use anyhow::{anyhow, Result};
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetDpiForSystem, GetDpiForWindow, GetWindowDpiAwarenessContext,
    DPI_AWARENESS_UNAWARE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, PW_RENDERFULLCONTENT,
};

#[derive(Clone)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

impl Image {
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return [0, 0, 0];
        }
        let i = ((y * self.width + x) * 4) as usize;
        [self.bgra[i + 2], self.bgra[i + 1], self.bgra[i]]
    }
}

pub fn client_rect_on_screen(hwnd: HWND) -> Result<(i32, i32, i32, i32)> {
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect)?;
        let mut origin = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(hwnd, &mut origin);
        Ok((origin.x, origin.y, rect.right - rect.left, rect.bottom - rect.top))
    }
}

pub fn capture_screen_region(x: i32, y: i32, w: i32, h: i32) -> Result<Image> {
    if w <= 0 || h <= 0 || w > 16000 || h > 16000 {
        return Err(anyhow!("invalid capture region {w}x{h}"));
    }
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err(anyhow!("GetDC failed"));
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err(anyhow!("CreateCompatibleDC failed"));
        }

        let bi = BITMAPINFO {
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
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = match CreateDIBSection(Some(mem_dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return Err(anyhow!("CreateDIBSection failed: {e}"));
            }
        };
        let old = SelectObject(mem_dc, hbmp.into());
        let blt = BitBlt(mem_dc, 0, 0, w, h, Some(screen_dc), x, y, SRCCOPY | CAPTUREBLT);
        let _ = GdiFlush();
        let result = if blt.is_err() {
            Err(anyhow!("BitBlt failed"))
        } else if bits.is_null() {
            Err(anyhow!("DIB bits pointer is null"))
        } else {
            let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
            std::ptr::copy_nonoverlapping(bits as *const u8, data.as_mut_ptr(), data.len());
            for px in data.chunks_exact_mut(4) {
                px[3] = 255;
            }
            Ok(Image { width: w, height: h, bgra: data })
        };
        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        result
    }
}

pub struct WindowCapture {
    pub image: Image,
    pub x: i32,
    pub y: i32,
    pub printwindow: bool,
    pub popups: Vec<(i32, i32, i32, i32)>,
}

pub fn capture_window_client(hwnd: HWND) -> Result<WindowCapture> {
    let (cx, cy, cw, ch) = client_rect_on_screen(hwnd)?;
    if cw < 1 || ch < 1 || cw > 16000 || ch > 16000 {
        return Err(anyhow!("invalid client area {cw}x{ch}"));
    }
    let mut captured: Option<Image> = None;
    unsafe {
        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_ok() {
            let ww = wr.right - wr.left;
            let wh = wr.bottom - wr.top;
            if ww > 0 && wh > 0 && ww <= 16000 && wh <= 16000 {
                if let Ok(full) = capture_hwnd_scaled(hwnd, ww, wh, false) {
                    if !is_blank(&full) {
                        let ox = cx - wr.left;
                        let oy = cy - wr.top;
                        if ox >= 0 && oy >= 0 && ox + cw <= ww && oy + ch <= wh {
                            let cropped = crop_image(&full, ox, oy, cw, ch);
                            if !is_blank(&cropped) {
                                captured = Some(cropped);
                            }
                        }
                    }
                }
            }
        }
    }
    let (client_img, printwindow) = match captured {
        Some(img) => (img, true),
        None => (capture_screen_region(cx, cy, cw, ch)?, false),
    };
    let popups = collect_popups(hwnd, cx, cy, cw, ch);
    let popup_rects: Vec<(i32, i32, i32, i32)> = popups
        .iter()
        .map(|(_, r)| (r.left, r.top, r.right - r.left, r.bottom - r.top))
        .collect();
    if popups.is_empty() {
        return Ok(WindowCapture { image: client_img, x: cx, y: cy, printwindow, popups: popup_rects });
    }
    let mut ux = cx;
    let mut uy = cy;
    let mut ux2 = cx + cw;
    let mut uy2 = cy + ch;
    for (_, rect) in &popups {
        if rect.left < cx - 4 {
            ux = ux.min(rect.left - 2);
        }
        if rect.top < cy - 4 {
            uy = uy.min(rect.top - 2);
        }
        if rect.right > cx + cw + 4 {
            ux2 = ux2.max(rect.right + 12);
        }
        if rect.bottom > cy + ch + 4 {
            uy2 = uy2.max(rect.bottom + 2);
        }
    }
    let uw = ux2 - ux;
    let uh = uy2 - uy;
    if uw <= 0 || uh <= 0 || uw > 16000 || uh > 16000 {
        return Ok(WindowCapture { image: client_img, x: cx, y: cy, printwindow, popups: popup_rects });
    }
    let mut image = Image { width: uw, height: uh, bgra: vec![0u8; (uw as usize) * (uh as usize) * 4] };
    copy_image_at(&mut image, &client_img, cx - ux, cy - uy);
    for (popup_hwnd, rect) in popups {
        let pw = rect.right - rect.left;
        let ph = rect.bottom - rect.top;
        let popup = match capture_hwnd_scaled(popup_hwnd, pw, ph, false) {
            Ok(i) if !is_blank(&i) => i,
            _ => match capture_screen_region(rect.left, rect.top, pw, ph) {
                Ok(i) => i,
                Err(_) => continue,
            },
        };
        copy_image_at(&mut image, &popup, rect.left - ux, rect.top - uy);
    }
    Ok(WindowCapture { image, x: ux, y: uy, printwindow, popups: popup_rects })
}

fn copy_image_at(dst: &mut Image, src: &Image, ox: i32, oy: i32) {
    let x1 = ox.max(0);
    let y1 = oy.max(0);
    let x2 = (ox + src.width).min(dst.width);
    let y2 = (oy + src.height).min(dst.height);
    if x2 <= x1 || y2 <= y1 {
        return;
    }
    let row_bytes = ((x2 - x1) as usize) * 4;
    for dy in y1..y2 {
        let sy = dy - oy;
        let sx = x1 - ox;
        let si = ((sy * src.width + sx) * 4) as usize;
        let di = ((dy * dst.width + x1) * 4) as usize;
        dst.bgra[di..di + row_bytes].copy_from_slice(&src.bgra[si..si + row_bytes]);
    }
}

fn window_scale(hwnd: HWND) -> f32 {
    unsafe {
        let awareness = GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd));
        if awareness == DPI_AWARENESS_UNAWARE {
            let target_dpi = GetDpiForWindow(hwnd);
            let system_dpi = GetDpiForSystem();
            if target_dpi > 0 && system_dpi > 0 && target_dpi != system_dpi {
                return system_dpi as f32 / target_dpi as f32;
            }
        }
    }
    1.0
}

fn capture_hwnd_scaled(hwnd: HWND, w: i32, h: i32, nearest: bool) -> Result<Image> {
    let scale = window_scale(hwnd);
    let img = capture_hwnd(hwnd, w, h)?;
    if scale > 1.01 {
        let cw = ((w as f32) / scale).round() as i32;
        let ch = ((h as f32) / scale).round() as i32;
        if cw > 0 && ch > 0 && cw < w && ch < h {
            let content = crop_image(&img, 0, 0, cw, ch);
            if nearest {
                return Ok(scale_image_nearest(&content, w, h));
            }
            return Ok(scale_image(&content, w, h));
        }
    }
    Ok(img)
}

fn scale_image_nearest(src: &Image, dst_w: i32, dst_h: i32) -> Image {
    if src.width == dst_w && src.height == dst_h {
        return Image { width: src.width, height: src.height, bgra: src.bgra.clone() };
    }
    let mut bgra = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for y in 0..dst_h {
        let sy = ((y as f32 + 0.5) * src.height as f32 / dst_h as f32).floor() as i32;
        let sy = sy.clamp(0, src.height - 1);
        for x in 0..dst_w {
            let sx = ((x as f32 + 0.5) * src.width as f32 / dst_w as f32).floor() as i32;
            let sx = sx.clamp(0, src.width - 1);
            let si = ((sy * src.width + sx) * 4) as usize;
            let di = ((y * dst_w + x) * 4) as usize;
            bgra[di..di + 4].copy_from_slice(&src.bgra[si..si + 4]);
        }
    }
    Image { width: dst_w, height: dst_h, bgra }
}

pub fn scale_image(src: &Image, dst_w: i32, dst_h: i32) -> Image {
    if src.width == dst_w && src.height == dst_h {
        return Image { width: src.width, height: src.height, bgra: src.bgra.clone() };
    }
    let mut bgra = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    let sx_ratio = src.width as f32 / dst_w as f32;
    let sy_ratio = src.height as f32 / dst_h as f32;
    for y in 0..dst_h {
        let fy = ((y as f32 + 0.5) * sy_ratio - 0.5).clamp(0.0, (src.height - 1) as f32);
        let y0 = fy.floor() as i32;
        let y1 = (y0 + 1).min(src.height - 1);
        let wy = fy - y0 as f32;
        for x in 0..dst_w {
            let fx = ((x as f32 + 0.5) * sx_ratio - 0.5).clamp(0.0, (src.width - 1) as f32);
            let x0 = fx.floor() as i32;
            let x1 = (x0 + 1).min(src.width - 1);
            let wx = fx - x0 as f32;
            let p00 = ((y0 * src.width + x0) * 4) as usize;
            let p10 = ((y0 * src.width + x1) * 4) as usize;
            let p01 = ((y1 * src.width + x0) * 4) as usize;
            let p11 = ((y1 * src.width + x1) * 4) as usize;
            let di = ((y * dst_w + x) * 4) as usize;
            for c in 0..3 {
                let top = src.bgra[p00 + c] as f32 * (1.0 - wx) + src.bgra[p10 + c] as f32 * wx;
                let bottom = src.bgra[p01 + c] as f32 * (1.0 - wx) + src.bgra[p11 + c] as f32 * wx;
                bgra[di + c] = (top * (1.0 - wy) + bottom * wy).round().clamp(0.0, 255.0) as u8;
            }
            bgra[di + 3] = 255;
        }
    }
    Image { width: dst_w, height: dst_h, bgra }
}

fn capture_hwnd(hwnd: HWND, w: i32, h: i32) -> Result<Image> {
    if w <= 0 || h <= 0 || w > 16000 || h > 16000 {
        return Err(anyhow!("invalid window size {w}x{h}"));
    }
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err(anyhow!("GetDC failed"));
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err(anyhow!("CreateCompatibleDC failed"));
        }
        let bi = BITMAPINFO {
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
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = match CreateDIBSection(Some(mem_dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return Err(anyhow!("CreateDIBSection failed: {e}"));
            }
        };
        let old = SelectObject(mem_dc, hbmp.into());
        let ok = PrintWindow(hwnd, mem_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));
        let _ = GdiFlush();
        let result = if !ok.as_bool() {
            Err(anyhow!("PrintWindow failed"))
        } else if bits.is_null() {
            Err(anyhow!("DIB bits pointer is null"))
        } else {
            let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
            std::ptr::copy_nonoverlapping(bits as *const u8, data.as_mut_ptr(), data.len());
            for px in data.chunks_exact_mut(4) {
                px[3] = 255;
            }
            Ok(Image { width: w, height: h, bgra: data })
        };
        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        result
    }
}

fn is_blank(img: &Image) -> bool {
    if img.width <= 0 || img.height <= 0 {
        return true;
    }
    let first = img.pixel(0, 0);
    let mut changed = 0usize;
    let mut y = 0;
    while y < img.height {
        let mut x = 0;
        while x < img.width {
            let c = img.pixel(x, y);
            let d = (c[0] as i32 - first[0] as i32).abs()
                + (c[1] as i32 - first[1] as i32).abs()
                + (c[2] as i32 - first[2] as i32).abs();
            if d > 24 {
                changed += 1;
                if changed >= 8 {
                    return false;
                }
            }
            x += 4;
        }
        y += 4;
    }
    true
}

fn crop_image(src: &Image, x: i32, y: i32, w: i32, h: i32) -> Image {
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    if x >= 0 && x + w <= src.width {
        let row_bytes = (w as usize) * 4;
        for row in 0..h {
            let sy = y + row;
            if sy < 0 || sy >= src.height {
                continue;
            }
            let si = ((sy * src.width + x) * 4) as usize;
            let di = ((row * w) * 4) as usize;
            bgra[di..di + row_bytes].copy_from_slice(&src.bgra[si..si + row_bytes]);
        }
        return Image { width: w, height: h, bgra };
    }
    for row in 0..h {
        let sy = y + row;
        if sy < 0 || sy >= src.height {
            continue;
        }
        for col in 0..w {
            let sx = x + col;
            if sx < 0 || sx >= src.width {
                continue;
            }
            let si = ((sy * src.width + sx) * 4) as usize;
            let di = ((row * w + col) * 4) as usize;
            bgra[di..di + 4].copy_from_slice(&src.bgra[si..si + 4]);
        }
    }
    Image { width: w, height: h, bgra }
}

struct PopupCtx {
    target: HWND,
    pid: u32,
    cx: i32,
    cy: i32,
    cw: i32,
    ch: i32,
    seen_target: bool,
    candidates: Vec<(HWND, RECT)>,
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if n <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

unsafe extern "system" fn enum_popup_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut PopupCtx);
    if hwnd == ctx.target {
        ctx.seen_target = true;
        return BOOL(0);
    }
    let mut wpid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut wpid));
    if wpid != ctx.pid {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let class = window_class(hwnd).to_ascii_lowercase();
    if class.contains("ime")
        || class.contains("notifyiconoverflow")
        || class.contains("shell_traywnd")
        || class.contains("progman")
        || class.contains("workerw")
    {
        return BOOL(1);
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL(1);
    }
    let pw = rect.right - rect.left;
    let ph = rect.bottom - rect.top;
    if pw < 8 || ph < 8 || pw > 16000 || ph > 16000 {
        return BOOL(1);
    }
    if rect.left >= ctx.cx + ctx.cw || rect.right <= ctx.cx || rect.top >= ctx.cy + ctx.ch || rect.bottom <= ctx.cy {
        return BOOL(1);
    }
    ctx.candidates.push((hwnd, rect));
    BOOL(1)
}

fn collect_popups(target: HWND, cx: i32, cy: i32, cw: i32, ch: i32) -> Vec<(HWND, RECT)> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(target, Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return Vec::new();
    }
    let mut ctx = PopupCtx {
        target,
        pid,
        cx,
        cy,
        cw,
        ch,
        seen_target: false,
        candidates: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_popup_proc), LPARAM(&mut ctx as *mut PopupCtx as isize));
    }
    if ctx.seen_target {
        ctx.candidates
    } else {
        Vec::new()
    }
}

pub fn save_bmp(img: &Image, path: &Path) -> Result<()> {
    let row_bytes = (img.width as usize) * 4;
    let pixel_bytes = row_bytes * (img.height as usize);
    let file_size = 54 + pixel_bytes;
    let mut file = File::create(path)?;
    file.write_all(&[b'B', b'M'])?;
    file.write_all(&(file_size as u32).to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&54u32.to_le_bytes())?;
    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&img.width.to_le_bytes())?;
    file.write_all(&img.height.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&(pixel_bytes as u32).to_le_bytes())?;
    file.write_all(&2835i32.to_le_bytes())?;
    file.write_all(&2835i32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    for y in (0..img.height).rev() {
        let start = (y as usize) * row_bytes;
        file.write_all(&img.bgra[start..start + row_bytes])?;
    }
    Ok(())
}
