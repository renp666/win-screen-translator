use crate::capture::Image;
use crate::util;
use anyhow::{anyhow, bail, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use windows::core::{HSTRING, Interface};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapBufferAccessMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::{IMemoryBufferByteAccess, RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Clone, Debug)]
pub struct OcrLine {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub word_h: i32,
}

fn recognize_with_engine(engine: &OcrEngine, image: &Image) -> Result<Vec<OcrLine>> {
    unsafe {
        let bitmap = SoftwareBitmap::CreateWithAlpha(
            BitmapPixelFormat::Bgra8,
            image.width,
            image.height,
            BitmapAlphaMode::Premultiplied,
        )?;
        {
            let buffer = bitmap.LockBuffer(BitmapBufferAccessMode::Write)?;
            let reference = buffer.CreateReference()?;
            let byte_access: IMemoryBufferByteAccess = reference.cast()?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut capacity: u32 = 0;
            byte_access.GetBuffer(&mut ptr, &mut capacity)?;
            let desc = buffer.GetPlaneDescription(0)?;
            let stride = desc.Stride.max(image.width * 4) as usize;
            let start = desc.StartIndex.max(0) as usize;
            let needed = start + stride * (image.height as usize);
            if ptr.is_null() || (capacity as usize) < needed {
                bail!("OCR bitmap buffer too small: capacity {capacity}, needed {needed}");
            }
            let dst = std::slice::from_raw_parts_mut(ptr, needed);
            let row_bytes = (image.width as usize) * 4;
            for y in 0..(image.height as usize) {
                let src_off = y * row_bytes;
                let dst_off = start + y * stride;
                dst[dst_off..dst_off + row_bytes].copy_from_slice(&image.bgra[src_off..src_off + row_bytes]);
            }
        }

        let result = engine.RecognizeAsync(&bitmap)?.get()?;
        let lines = result.Lines()?;
        let count = lines.Size()?;
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let line = lines.GetAt(i)?;
            let text = line.Text()?.to_string();
            let words = line.Words()?;
            let word_count = words.Size()?;
            if word_count == 0 || text.trim().is_empty() {
                continue;
            }
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            let mut word_heights: Vec<i32> = Vec::with_capacity(word_count as usize);
            for j in 0..word_count {
                let word = words.GetAt(j)?;
                let rect = word.BoundingRect()?;
                let x0 = rect.X.round() as i32;
                let y0 = rect.Y.round() as i32;
                let x1 = (rect.X + rect.Width).round() as i32;
                let y1 = (rect.Y + rect.Height).round() as i32;
                min_x = min_x.min(x0);
                min_y = min_y.min(y0);
                max_x = max_x.max(x1);
                max_y = max_y.max(y1);
                let wh = y1 - y0;
                if wh > 0 {
                    word_heights.push(wh);
                }
            }
            if max_x <= min_x || max_y <= min_y {
                continue;
            }
            word_heights.sort_unstable();
            let word_h = if word_heights.is_empty() {
                max_y - min_y
            } else {
                word_heights[word_heights.len() / 2]
            };
            out.push(OcrLine {
                text: text.trim().to_string(),
                x: min_x,
                y: min_y,
                w: max_x - min_x,
                h: max_y - min_y,
                word_h,
            });
        }
        Ok(out)
    }
}

fn line_center_inside(l: &OcrLine, rx: i32, ry: i32, rw: i32, rh: i32) -> bool {
    let cx = l.x + l.w / 2;
    let cy = l.y + l.h / 2;
    cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh
}

fn rects_overlap(a: &OcrLine, b: &OcrLine) -> bool {
    let ax1 = a.x - 2;
    let ay1 = a.y - 2;
    let ax2 = a.x + a.w + 2;
    let ay2 = a.y + a.h + 2;
    let bx1 = b.x;
    let by1 = b.y;
    let bx2 = b.x + b.w;
    let by2 = b.y + b.h;
    ax1 < bx2 && ax2 > bx1 && ay1 < by2 && ay2 > by1
}

fn detect_colored_regions(img: &Image) -> Vec<(i32, i32, i32, i32)> {
    let w = img.width;
    let h = img.height;
    if w < 16 || h < 16 {
        return Vec::new();
    }
    let mut border: Vec<[u8; 3]> = Vec::new();
    for x in 0..w {
        border.push(img.pixel(x, 0));
        border.push(img.pixel(x, h - 1));
    }
    for y in 0..h {
        border.push(img.pixel(0, y));
        border.push(img.pixel(w - 1, y));
    }
    let mut bg = [0u8; 3];
    for c in 0..3 {
        let mut vals: Vec<u8> = border.iter().map(|p| p[c]).collect();
        vals.sort_unstable();
        bg[c] = vals[vals.len() / 2];
    }
    let mut mask = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let c = img.pixel(x, y);
            let d = (c[0] as i32 - bg[0] as i32).abs()
                + (c[1] as i32 - bg[1] as i32).abs()
                + (c[2] as i32 - bg[2] as i32).abs();
            if d > 60 {
                mask[(y * w + x) as usize] = true;
            }
        }
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut regions = Vec::new();
    let mut stack: Vec<(i32, i32)> = Vec::new();
    for sy in 0..h {
        for sx in 0..w {
            let idx = (sy * w + sx) as usize;
            if !mask[idx] || seen[idx] {
                continue;
            }
            seen[idx] = true;
            stack.push((sx, sy));
            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut area = 0usize;
            while let Some((x, y)) = stack.pop() {
                area += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let ni = (ny * w + nx) as usize;
                    if mask[ni] && !seen[ni] {
                        seen[ni] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            let rw = max_x - min_x + 1;
            let rh = max_y - min_y + 1;
            let fill = area as f32 / (rw * rh) as f32;
            if rw >= 48 && rh >= 20 && rw <= 600 && rh <= 120 && area >= 800 && fill >= 0.55 {
                regions.push((min_x, min_y, rw, rh));
            }
        }
    }
    regions.sort_by_key(|&(x, y, _, _)| (y, x));
    regions.truncate(16);
    regions
}

fn crop_image(img: &Image, x: i32, y: i32, w: i32, h: i32) -> Image {
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let sx = (x + px).clamp(0, img.width - 1);
            let sy = (y + py).clamp(0, img.height - 1);
            let si = ((sy * img.width + sx) * 4) as usize;
            let di = ((py * w + px) * 4) as usize;
            bgra[di..di + 4].copy_from_slice(&img.bgra[si..si + 4]);
        }
    }
    Image { width: w, height: h, bgra }
}

static PREFERRED_LANGUAGE: OnceLock<String> = OnceLock::new();

pub fn set_preferred_language(lang: &str) {
    let _ = PREFERRED_LANGUAGE.set(lang.trim().to_string());
}

fn available_language_tags() -> Vec<String> {
    let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() else {
        return Vec::new();
    };
    let count = langs.Size().unwrap_or(0);
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            if let Ok(tag) = lang.LanguageTag() {
                out.push(tag.to_string());
            }
        }
    }
    out
}

fn try_create_engine(tag: &str) -> Result<OcrEngine> {
    let lang = Language::CreateLanguage(&HSTRING::from(tag))?;
    Ok(OcrEngine::TryCreateFromLanguage(&lang)?)
}

fn create_engine(preferred: &str) -> Result<OcrEngine> {
    let available = available_language_tags();
    static AVAILABLE_LOGGED: AtomicBool = AtomicBool::new(false);
    if !AVAILABLE_LOGGED.swap(true, Ordering::Relaxed) {
        util::log_line(&format!(
            "OCR available languages: {}",
            if available.is_empty() {
                "(none)".to_string()
            } else {
                available.join(", ")
            }
        ));
    }
    let preferred = preferred.trim();
    if !preferred.is_empty() && !preferred.eq_ignore_ascii_case("auto") {
        if available.iter().any(|tag| tag.eq_ignore_ascii_case(preferred)) {
            match try_create_engine(preferred) {
                Ok(engine) => return Ok(engine),
                Err(e) => util::log_line(&format!(
                    "OCR language '{preferred}' unavailable ({e}); falling back to auto selection"
                )),
            }
        } else {
            util::log_line(&format!(
                "OCR language '{preferred}' not installed; falling back to auto selection"
            ));
        }
    }
    for candidate in ["en-US", "en-GB", "zh-Hans-CN", "zh-CN"] {
        if available.iter().any(|tag| tag.eq_ignore_ascii_case(candidate)) {
            if let Ok(engine) = try_create_engine(candidate) {
                return Ok(engine);
            }
        }
    }
    OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| try_create_engine("zh-Hans-CN"))
}

pub fn recognize(image: &Image) -> Result<Vec<OcrLine>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);

        let preferred = PREFERRED_LANGUAGE
            .get()
            .map(|s| s.as_str())
            .unwrap_or("auto");
        let engine = match create_engine(preferred) {
            Ok(e) => e,
            Err(e) => {
                return Err(anyhow!(
                    "无法创建 Windows OCR 引擎（请安装 en-US 或 zh-Hans-CN 的 OCR 语言包）: {e}"
                ))
            }
        };
        static LANG_LOGGED: AtomicBool = AtomicBool::new(false);
        if !LANG_LOGGED.swap(true, Ordering::Relaxed) {
            if let Ok(lang) = engine.RecognizerLanguage() {
                if let Ok(tag) = lang.LanguageTag() {
                    util::log_line(&format!(
                        "OCR recognizer language: {} (preferred: {})",
                        tag, preferred
                    ));
                }
            }
        }

        let mut lines = recognize_with_engine(&engine, image)?;
        let regions = detect_colored_regions(image);
        let mut recovered = 0usize;
        for (rx, ry, rw, rh) in regions {
            if recovered >= 16 {
                break;
            }
            if lines.iter().any(|l| line_center_inside(l, rx, ry, rw, rh)) {
                continue;
            }
            let crop = crop_image(image, rx, ry, rw, rh);
            let Ok(sub) = recognize_with_engine(&engine, &crop) else {
                continue;
            };
            for mut l in sub {
                l.x += rx;
                l.y += ry;
                if !line_center_inside(&l, rx, ry, rw, rh) {
                    continue;
                }
                if lines.iter().any(|e| rects_overlap(e, &l)) {
                    continue;
                }
                lines.push(l);
                recovered += 1;
            }
        }
        if recovered > 0 {
            util::log_line(&format!("OCR region recovery: {recovered} extra lines"));
        }
        Ok(lines)
    }
}
