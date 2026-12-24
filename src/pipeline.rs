use crate::auto;
use crate::capture::{self, Image};
use crate::ocr::{self, OcrLine};
use crate::ocrfix;
use crate::overlay::{hwnd_from_raw, OverlayPayload, Patch};
use crate::translate::Translator;
use crate::uia;
use crate::util;
use anyhow::{anyhow, Result};
use serde_json::json;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

pub fn run(
    target_raw: isize,
    translator: &Mutex<Translator>,
    debug_dir: Option<&Path>,
    exclude_screen_rects: &[(i32, i32, i32, i32)],
    mask_screen_rects: &[(i32, i32, i32, i32)],
    fallback_mask_rects: &[(i32, i32, i32, i32)],
    font_extra_px: i32,
    exclude_ai_output: bool,
    web_style: bool,
    filter_code_regions: bool,
) -> Result<OverlayPayload> {
    let started = Instant::now();
    let hwnd = hwnd_from_raw(target_raw);
    let cap = capture::capture_window_client(hwnd)?;
    let (sx, sy) = (cap.x, cap.y);
    let raw_img = cap.image.clone();
    let mut img = cap.image;
    let (w, h) = (img.width, img.height);
    if w < 16 || h < 16 {
        return Err(anyhow!("target window is too small ({w}x{h})"));
    }
    auto::mask_rects(&mut img, sx, sy, mask_screen_rects);
    if !cap.printwindow {
        auto::mask_rects(&mut img, sx, sy, fallback_mask_rects);
    }
    let capture_ms = started.elapsed().as_millis();

    if let Some(dir) = debug_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = capture::save_bmp(&img, &dir.join("capture.bmp"));
    }

    let edit_rects = uia::edit_rects(hwnd);
    let ai_rects = if exclude_ai_output {
        uia::ai_output_rects(hwnd, (sx, sy, w, h))
    } else {
        Vec::new()
    };
    let popup_rects = uia::popup_rects(hwnd, (sx, sy, w, h), &ai_rects);
    let popup_fingerprint = if popup_rects.is_empty() {
        Vec::new()
    } else {
        auto::structure_fingerprint_in_rects(&raw_img, sx, sy, &popup_rects)
    };
    let ai_exclusions = uia::subtract_rects(&ai_rects, &popup_rects);
    if !popup_rects.is_empty() {
        util::log_line(&format!(
            "UIA popup regions: {} ({:?})",
            popup_rects.len(),
            popup_rects
        ));
    }
    let special_rects = if filter_code_regions {
        uia::special_rects(hwnd, (sx, sy, w, h))
    } else {
        Vec::new()
    };
    let ocr_started = Instant::now();
    let lines = ocr::recognize(&img)?;
    let ocr_ms = ocr_started.elapsed().as_millis();
    util::log_line(&format!(
        "capture {w}x{h} ({}) in {capture_ms} ms, OCR {} lines in {ocr_ms} ms",
        if cap.printwindow { "PrintWindow" } else { "screen" },
        lines.len()
    ));

    let popup_line_counts: Vec<usize> = cap
        .popups
        .iter()
        .map(|&(px, py, pw, ph)| {
            lines
                .iter()
                .filter(|l| {
                    let lcx = sx + l.x + l.w / 2;
                    let lcy = sy + l.y + l.h / 2;
                    lcx >= px && lcx < px + pw && lcy >= py && lcy < py + ph
                })
                .count()
        })
        .collect();
    let skip_lines: Vec<bool> = lines
        .iter()
        .map(|l| {
            let lcx = sx + l.x + l.w / 2;
            let lcy = sy + l.y + l.h / 2;
            edit_rects
                .iter()
                .chain(ai_exclusions.iter())
                .chain(special_rects.iter())
                .any(|&(rx, ry, rw, rh)| lcx >= rx && lcx < rx + rw && lcy >= ry && lcy < ry + rh)
        })
        .collect();
    let web_font_px: Vec<i32> = if web_style {
        compute_web_font_px(&lines)
    } else {
        Vec::new()
    };
    let mut patches: Vec<Patch> = Vec::new();
    let mut translated_count = 0usize;
    let fixed_texts: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| if skip_lines[i] { String::new() } else { ocrfix::fix_line(&l.text) })
        .collect();
    if let Some(dir) = debug_dir {
        let _ = std::fs::write(
            dir.join("fixed.json"),
            serde_json::to_string_pretty(&fixed_texts).unwrap_or_default(),
        );
    }
    {
        let mut tr = translator.lock().map_err(|_| anyhow!("translator mutex poisoned"))?;
        let translated = tr.translate_lines(&fixed_texts);
        tr.save_if_dirty();
        for (idx, ((line, fixed), translated)) in lines
            .iter()
            .zip(fixed_texts.iter())
            .zip(translated.into_iter())
            .enumerate()
        {
            if skip_lines[idx] || line.w <= 0 || line.h <= 0 {
                continue;
            }
            let Some(translated) = translated else {
                continue;
            };
            let target_text = translated.trim();
            if target_text.is_empty() || target_text == fixed.trim() {
                continue;
            }
            let mut x1 = (line.x - 6).max(0);
            let mut y1 = (line.y - 6).max(0);
            let mut x2 = (line.x + line.w + 6).min(w);
            let mut y2 = (line.y + line.h + 6).min(h);
            let lcx = sx + line.x + line.w / 2;
            let lcy = sy + line.y + line.h / 2;
            let line_popup = cap
                .popups
                .iter()
                .position(|&(px, py, pw, ph)| lcx >= px && lcx < px + pw && lcy >= py && lcy < py + ph);
            if let Some(pi) = line_popup {
                if popup_line_counts[pi] == 1 {
                    let (px, py, pw, ph) = cap.popups[pi];
                    let rx1 = (px - sx).max(0);
                    let ry1 = (py - sy).max(0);
                    let rx2 = (px - sx + pw + 12).min(w);
                    let ry2 = (py - sy + ph).min(h);
                    if rx2 > rx1 && ry2 > ry1 {
                        x1 = x1.min(rx1);
                        y1 = y1.min(ry1);
                        x2 = x2.max(rx2);
                        y2 = y2.max(ry2);
                    }
                }
            }
            if x2 <= x1 || y2 <= y1 {
                continue;
            }
            let bg = if let Some(pi) = line_popup {
                let (px, py, pw, ph) = cap.popups[pi];
                sample_background_rect(&img, px - sx, py - sy, pw, ph)
                    .unwrap_or_else(|| sample_background(&img, line.x, line.y, line.w, line.h))
            } else {
                sample_background(&img, line.x, line.y, line.w, line.h)
            };
            let fg = sample_foreground(&img, line.x, line.y, line.w, line.h, bg);
            patches.push(Patch {
                x: x1,
                y: y1,
                w: x2 - x1,
                h: y2 - y1,
                text: target_text.to_string(),
                bg,
                fg,
                font_px: if web_style {
                    web_font_px.get(idx).copied().unwrap_or(14)
                } else {
                    (((line.h as f32) * 0.78).round() as i32 + font_extra_px).clamp(13, 44)
                },
                font_weight: if web_style { 400 } else { 600 },
                pad_left: if line_popup.is_some() { 8 } else { 3 },
                scrolls: false,
            });
            translated_count += 1;
        }
    }

    if let Some(dir) = debug_dir {
        write_debug(dir, &lines, &patches);
    }

    let mut fp_exclude: Vec<(i32, i32, i32, i32)> = exclude_screen_rects.to_vec();
    fp_exclude.extend_from_slice(&edit_rects);
    fp_exclude.extend_from_slice(&ai_exclusions);
    fp_exclude.extend_from_slice(&special_rects);
    if !cap.printwindow {
        for p in &patches {
            fp_exclude.push((sx + p.x, sy + p.y, p.w, p.h));
        }
    }
    let fingerprint = auto::frame_fingerprint(&img, sx, sy, &fp_exclude);
    let mut struct_exclude = fp_exclude.clone();
    struct_exclude.extend_from_slice(&cap.popups);
    let structure_fingerprint = auto::structure_fingerprint(&img, sx, sy, &struct_exclude);

    util::log_line(&format!(
        "translated {translated_count} of {} OCR lines, {} patches, total {} ms",
        lines.len(),
        patches.len(),
        started.elapsed().as_millis()
    ));

    Ok(OverlayPayload {
        target_hwnd: target_raw,
        screen_x: sx,
        screen_y: sy,
        width: w,
        height: h,
        patches,
        edit_rects,
        ai_rects,
        special_rects,
        popup_rects,
        fingerprint,
        structure_fingerprint,
        popup_fingerprint,
    })
}

fn push_sample(samples: &mut Vec<[u8; 3]>, img: &Image, px: i32, py: i32) {
    if px < 0 || py < 0 || px >= img.width || py >= img.height {
        return;
    }
    let c = img.pixel(px, py);
    if c == [255, 0, 255] {
        return;
    }
    samples.push(c);
}

fn median_channel(samples: &[[u8; 3]], ch: usize) -> u8 {
    let mut values: Vec<u8> = samples.iter().map(|p| p[ch]).collect();
    values.sort_unstable();
    values[values.len() / 2]
}

fn sample_background(img: &Image, x: i32, y: i32, w: i32, h: i32) -> [u8; 3] {
    let mut samples: Vec<[u8; 3]> = Vec::new();
    for &dy in &[-7, -5, -3, 3, 5, 7] {
        let py = if dy < 0 { y + dy } else { y + h - 1 + dy };
        let mut px = x - 4;
        while px <= x + w + 4 {
            push_sample(&mut samples, img, px, py);
            px += 3;
        }
    }
    for &dx in &[-7, -5, -3, 3, 5, 7] {
        let px = if dx < 0 { x + dx } else { x + w - 1 + dx };
        let mut py = y;
        while py < y + h {
            push_sample(&mut samples, img, px, py);
            py += 3;
        }
    }
    if samples.len() < 4 {
        for px in [x + 1, x + w / 2, x + w - 2] {
            for py in [y + 1, y + h - 2] {
                push_sample(&mut samples, img, px, py);
            }
        }
    }
    if samples.is_empty() {
        return [32, 32, 32];
    }
    [
        median_channel(&samples, 0),
        median_channel(&samples, 1),
        median_channel(&samples, 2),
    ]
}

fn sample_background_rect(img: &Image, x: i32, y: i32, w: i32, h: i32) -> Option<[u8; 3]> {
    let x1 = x.max(0);
    let y1 = y.max(0);
    let x2 = (x + w).min(img.width);
    let y2 = (y + h).min(img.height);
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    let mut samples: Vec<[u8; 3]> = Vec::new();
    let mut py = y1;
    while py < y2 {
        let mut px = x1;
        while px < x2 {
            let c = img.pixel(px, py);
            if c != [255, 0, 255] {
                samples.push(c);
            }
            px += 2;
        }
        py += 2;
    }
    if samples.is_empty() {
        return None;
    }
    Some([
        median_channel(&samples, 0),
        median_channel(&samples, 1),
        median_channel(&samples, 2),
    ])
}

fn luminance(c: [u8; 3]) -> f32 {
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
}

fn pick_foreground(bg: [u8; 3]) -> [u8; 3] {
    let l = luminance(bg);
    let light = [245u8, 245, 245];
    let dark = [24u8, 24, 26];
    if (l - luminance(light)).abs() >= (l - luminance(dark)).abs() {
        light
    } else {
        dark
    }
}

fn sample_foreground(img: &Image, x: i32, y: i32, w: i32, h: i32, bg: [u8; 3]) -> [u8; 3] {
    let x1 = x.max(0);
    let y1 = y.max(0);
    let x2 = (x + w).min(img.width);
    let y2 = (y + h).min(img.height);
    let mut pixels: Vec<([u8; 3], i32)> = Vec::new();
    let mut py = y1;
    while py < y2 {
        let mut px = x1;
        while px < x2 {
            let c = img.pixel(px, py);
            let d = (c[0] as i32 - bg[0] as i32).abs()
                + (c[1] as i32 - bg[1] as i32).abs()
                + (c[2] as i32 - bg[2] as i32).abs();
            if d > 60 {
                pixels.push((c, d));
            }
            px += 1;
        }
        py += 1;
    }
    if pixels.is_empty() {
        return pick_foreground(bg);
    }
    pixels.sort_by(|a, b| b.1.cmp(&a.1));
    let take = (pixels.len() / 5).max(1).min(pixels.len());
    let top = &pixels[..take];
    let mut ch = [0u8; 3];
    for (ci, slot) in ch.iter_mut().enumerate() {
        let mut vals: Vec<u8> = top.iter().map(|(c, _)| c[ci]).collect();
        vals.sort_unstable();
        *slot = vals[vals.len() / 2];
    }
    let contrast = (ch[0] as i32 - bg[0] as i32).abs()
        + (ch[1] as i32 - bg[1] as i32).abs()
        + (ch[2] as i32 - bg[2] as i32).abs();
    if contrast < 90 {
        pick_foreground(bg)
    } else {
        ch
    }
}

fn compute_web_font_px(lines: &[OcrLine]) -> Vec<i32> {
    let n = lines.len();
    let mut row_med = vec![0i32; n];
    let mut used = vec![false; n];
    for i in 0..n {
        if used[i] {
            continue;
        }
        let li = &lines[i];
        let ci = li.y + li.h / 2;
        let tol = (((li.h.max(li.word_h) as f32) * 0.45).round() as i32).max(6);
        let mut group = vec![i];
        used[i] = true;
        for j in (i + 1)..n {
            if used[j] {
                continue;
            }
            let lj = &lines[j];
            let cj = lj.y + lj.h / 2;
            if (cj - ci).abs() <= tol {
                group.push(j);
                used[j] = true;
            }
        }
        let mut hs: Vec<i32> = group.iter().map(|&k| lines[k].word_h.max(1)).collect();
        hs.sort_unstable();
        let med = hs[hs.len() / 2];
        for &k in &group {
            row_med[k] = med;
        }
    }
    row_med
        .iter()
        .map(|&h| ((h as f32 * 0.78).round() as i32).clamp(10, 44))
        .collect()
}

fn write_debug(dir: &Path, lines: &[OcrLine], patches: &[Patch]) {
    let lines_json: Vec<_> = lines
        .iter()
        .map(|l| json!({"text": l.text, "x": l.x, "y": l.y, "w": l.w, "h": l.h, "word_h": l.word_h}))
        .collect();
    let _ = std::fs::write(
        dir.join("ocr.json"),
        serde_json::to_string_pretty(&lines_json).unwrap_or_default(),
    );
    let _ = std::fs::write(
        dir.join("overlay.json"),
        serde_json::to_string_pretty(&json!({"patches": patches})).unwrap_or_default(),
    );
}
