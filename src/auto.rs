use crate::capture::Image;

const CELL: i32 = 24;

pub fn frame_fingerprint(
    img: &Image,
    origin_x: i32,
    origin_y: i32,
    exclude: &[(i32, i32, i32, i32)],
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut y = CELL / 2;
    while y < img.height {
        let mut x = CELL / 2;
        while x < img.width {
            let sx = origin_x + x;
            let sy = origin_y + y;
            let excluded = exclude
                .iter()
                .any(|&(rx, ry, rw, rh)| sx >= rx && sx < rx + rw && sy >= ry && sy < ry + rh);
            if excluded {
                out.extend_from_slice(&[255, 0, 255]);
            } else {
                let mut r = 0u32;
                let mut g = 0u32;
                let mut b = 0u32;
                let mut n = 0u32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let px = (x + dx).clamp(0, img.width - 1);
                        let py = (y + dy).clamp(0, img.height - 1);
                        let c = img.pixel(px, py);
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        n += 1;
                    }
                }
                out.push((r / n) as u8);
                out.push((g / n) as u8);
                out.push((b / n) as u8);
            }
            x += CELL;
        }
        y += CELL;
    }
    out
}

pub fn fingerprint_change_ratio(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 1.0;
    }
    let cells = a.len() / 3;
    let mut changed = 0usize;
    let mut compared = 0usize;
    for i in 0..cells {
        let o = i * 3;
        if (a[o] == 255 && a[o + 1] == 0 && a[o + 2] == 255)
            || (b[o] == 255 && b[o + 1] == 0 && b[o + 2] == 255)
        {
            continue;
        }
        if a[o] == 0 && a[o + 1] == 0 && a[o + 2] == 0 && b[o] == 0 && b[o + 1] == 0 && b[o + 2] == 0 {
            continue;
        }
        compared += 1;
        let d = (a[o] as i32 - b[o] as i32).abs()
            + (a[o + 1] as i32 - b[o + 1] as i32).abs()
            + (a[o + 2] as i32 - b[o + 2] as i32).abs();
        if d > 45 {
            changed += 1;
        }
    }
    if compared == 0 {
        0.0
    } else {
        changed as f32 / compared as f32
    }
}


fn luma(c: [u8; 3]) -> i32 {
    (c[0] as i32 * 299 + c[1] as i32 * 587 + c[2] as i32 * 114) / 1000
}

fn cell_structure_mask(
    img: &Image,
    x: i32,
    y: i32,
    origin_x: i32,
    origin_y: i32,
    clamp_rect: Option<(i32, i32, i32, i32)>,
) -> u64 {
    let mut lumas = [0i32; 49];
    let mut samples = 0usize;
    for oy in (-9..=9).step_by(3) {
        for ox in (-9..=9).step_by(3) {
            let mut px = (x + ox).clamp(0, img.width - 1);
            let mut py = (y + oy).clamp(0, img.height - 1);
            if let Some((rx, ry, rw, rh)) = clamp_rect {
                let gx = (origin_x + px).clamp(rx, rx + rw - 1);
                let gy = (origin_y + py).clamp(ry, ry + rh - 1);
                px = (gx - origin_x).clamp(0, img.width - 1);
                py = (gy - origin_y).clamp(0, img.height - 1);
            }
            lumas[samples] = luma(img.pixel(px, py));
            samples += 1;
        }
    }
    let mut sorted = lumas;
    sorted[..samples].sort_unstable();
    let median = sorted[samples / 2];
    let mut mask = 0u64;
    for (i, &l) in lumas[..samples].iter().enumerate() {
        if (l - median).abs() > 50 {
            mask |= 1u64 << i;
        }
    }
    mask
}

pub fn structure_fingerprint(
    img: &Image,
    origin_x: i32,
    origin_y: i32,
    exclude: &[(i32, i32, i32, i32)],
) -> Vec<u64> {
    let mut out = Vec::new();
    let mut y = CELL / 2;
    while y < img.height {
        let mut x = CELL / 2;
        while x < img.width {
            let sx = origin_x + x;
            let sy = origin_y + y;
            let excluded = exclude
                .iter()
                .any(|&(rx, ry, rw, rh)| sx >= rx && sx < rx + rw && sy >= ry && sy < ry + rh);
            if excluded {
                out.push(u64::MAX);
            } else {
                out.push(cell_structure_mask(img, x, y, origin_x, origin_y, None));
            }
            x += CELL;
        }
        y += CELL;
    }
    out
}

pub fn structure_fingerprint_in_rects(
    img: &Image,
    origin_x: i32,
    origin_y: i32,
    rects: &[(i32, i32, i32, i32)],
) -> Vec<u64> {
    let mut out = Vec::new();
    let mut y = CELL / 2;
    while y < img.height {
        let mut x = CELL / 2;
        while x < img.width {
            let sx = origin_x + x;
            let sy = origin_y + y;
            let rect = rects
                .iter()
                .copied()
                .find(|&(rx, ry, rw, rh)| sx >= rx && sx < rx + rw && sy >= ry && sy < ry + rh);
            if let Some(rect) = rect {
                out.push(cell_structure_mask(img, x, y, origin_x, origin_y, Some(rect)));
            } else {
                out.push(u64::MAX);
            }
            x += CELL;
        }
        y += CELL;
    }
    out
}

pub fn popup_structure_stats(a: &[u64], b: &[u64]) -> (usize, usize, u32) {
    if a.len() != b.len() {
        return (a.len().max(b.len()), a.len().max(b.len()), 64);
    }
    let mut changed = 0usize;
    let mut active = 0usize;
    let mut max_diff = 0u32;
    for i in 0..a.len() {
        if a[i] == u64::MAX || b[i] == u64::MAX {
            continue;
        }
        active += 1;
        let diff = (a[i] ^ b[i]).count_ones();
        if diff > max_diff {
            max_diff = diff;
        }
        if diff >= 8 {
            changed += 1;
        }
    }
    (changed, active, max_diff)
}

pub fn popup_structure_changed(a: &[u64], b: &[u64]) -> bool {
    if a.len() != b.len() {
        return true;
    }
    let (changed, active, _) = popup_structure_stats(a, b);
    if active == 0 {
        return false;
    }
    let threshold = (active / 20).max(2).min(4);
    changed >= threshold
}

pub fn structure_change_stats(a: &[u64], b: &[u64]) -> (usize, usize, usize, usize, u32, usize) {
    if a.len() != b.len() || a.is_empty() {
        let n = a.len().max(b.len());
        return (n, n, n, n, 64, n);
    }
    let cells = a.len();
    let mut c4 = 0usize;
    let mut c6 = 0usize;
    let mut c8 = 0usize;
    let mut c10 = 0usize;
    let mut max_diff = 0u32;
    for i in 0..cells {
        if a[i] == u64::MAX || b[i] == u64::MAX {
            continue;
        }
        let diff = (a[i] ^ b[i]).count_ones();
        if diff > max_diff {
            max_diff = diff;
        }
        if diff >= 4 {
            c4 += 1;
        }
        if diff >= 6 {
            c6 += 1;
        }
        if diff >= 8 {
            c8 += 1;
        }
        if diff >= 10 {
            c10 += 1;
        }
    }
    (c4, c6, c8, c10, max_diff, cells)
}

pub fn structure_changed(a: &[u64], b: &[u64]) -> bool {
    if a.len() != b.len() {
        return true;
    }
    if a.is_empty() {
        return false;
    }
    let cells = a.len();
    let mut changed = 0usize;
    for i in 0..cells {
        if a[i] == u64::MAX || b[i] == u64::MAX {
            continue;
        }
        if (a[i] ^ b[i]).count_ones() >= 8 {
            changed += 1;
        }
    }
    let threshold = (cells / 500).max(6);
    changed >= threshold
}

pub fn mask_rects(img: &mut Image, origin_x: i32, origin_y: i32, rects: &[(i32, i32, i32, i32)]) {
    for &(rx, ry, rw, rh) in rects {
        let x1 = (rx - origin_x).max(0);
        let y1 = (ry - origin_y).max(0);
        let x2 = (rx + rw - origin_x).min(img.width);
        let y2 = (ry + rh - origin_y).min(img.height);
        if x2 <= x1 || y2 <= y1 {
            continue;
        }
        let mut samples: Vec<[u8; 3]> = Vec::new();
        let mut push = |px: i32, py: i32| {
            if px >= 0 && py >= 0 && px < img.width && py < img.height {
                samples.push(img.pixel(px, py));
            }
        };
        for px in (x1 - 4).max(0)..(x2 + 4).min(img.width) {
            push(px, y1 - 4);
            push(px, y2 + 3);
        }
        for py in (y1 - 4).max(0)..(y2 + 4).min(img.height) {
            push(x1 - 4, py);
            push(x2 + 3, py);
        }
        let fill = if samples.is_empty() {
            [32, 32, 32]
        } else {
            let mut ch = [0u8; 3];
            for (ci, slot) in ch.iter_mut().enumerate() {
                let mut vals: Vec<u8> = samples.iter().map(|p| p[ci]).collect();
                vals.sort_unstable();
                *slot = vals[vals.len() / 2];
            }
            ch
        };
        for py in y1..y2 {
            for px in x1..x2 {
                let i = ((py * img.width + px) * 4) as usize;
                img.bgra[i] = fill[2];
                img.bgra[i + 1] = fill[1];
                img.bgra[i + 2] = fill[0];
                img.bgra[i + 3] = 255;
            }
        }
    }
}
