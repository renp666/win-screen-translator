use crate::capture::{self, Image};
use crate::uia;
use crate::util;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

type Rect = (i32, i32, i32, i32);

pub struct ScrollDelta {
    pub dx: i32,
    pub dy: i32,
    pub scroll_rect: Option<Rect>,
}

pub struct ScrollTracker {
    target: isize,
    uia: Option<uia::ScrollTracker>,
    uia_retry_after: Option<Instant>,
    last_image: Option<Image>,
    last_origin: (i32, i32),
    fallback_logged: bool,
    uia_total_x: i32,
    uia_total_y: i32,
    applied_x: i32,
    applied_y: i32,
}

impl ScrollTracker {
    pub fn new() -> Self {
        Self {
            target: 0,
            uia: None,
            uia_retry_after: None,
            last_image: None,
            last_origin: (0, 0),
            fallback_logged: false,
            uia_total_x: 0,
            uia_total_y: 0,
            applied_x: 0,
            applied_y: 0,
        }
    }

    pub fn reset(&mut self) {
        self.target = 0;
        self.uia = None;
        self.uia_retry_after = None;
        self.last_image = None;
        self.last_origin = (0, 0);
        self.fallback_logged = false;
        self.uia_total_x = 0;
        self.uia_total_y = 0;
        self.applied_x = 0;
        self.applied_y = 0;
    }

    pub fn prime(&mut self, target: HWND, window_rect: Rect) {
        self.reset();
        self.target = target.0 as isize;
        self.uia = uia::ScrollTracker::new(target, window_rect);
        if let Some(tracker) = &self.uia {
            util::log_line(&format!(
                "scroll tracker: UIA scroll rect {:?}",
                tracker.rect()
            ));
        }
        if let Ok(cap) = capture::capture_window_client(target) {
            if cap.printwindow && cap.image.width >= 64 && cap.image.height >= 64 {
                self.last_image = Some(cap.image);
                self.last_origin = (cap.x, cap.y);
            }
        }
    }

    pub fn track(
        &mut self,
        target: HWND,
        window_rect: Rect,
        ai_rects: &[Rect],
    ) -> Option<ScrollDelta> {
        let target_raw = target.0 as isize;
        if self.target != target_raw {
            self.reset();
            self.target = target_raw;
        }
        if self.uia.is_none()
            && self
                .uia_retry_after
                .map(|t| Instant::now() >= t)
                .unwrap_or(true)
        {
            self.uia = uia::ScrollTracker::new(target, window_rect);
            if let Some(tracker) = &self.uia {
                util::log_line(&format!(
                    "scroll tracker: UIA scroll rect {:?}",
                    tracker.rect()
                ));
            } else {
                self.uia_retry_after = Some(Instant::now() + Duration::from_millis(500));
            }
        }
        let mut uia_rect: Option<Rect> = None;
        if let Some(tracker) = &mut self.uia {
            uia_rect = Some(tracker.rect());
            if let Some(delta) = tracker.poll() {
                self.uia_total_x += delta.0;
                self.uia_total_y += delta.1;
            } else {
                self.uia = None;
                self.uia_retry_after = Some(Instant::now() + Duration::from_millis(500));
            }
        }
        let scroll_rect = uia_rect.or_else(|| {
            ai_rects
                .iter()
                .copied()
                .max_by_key(|r| r.2 as i64 * r.3 as i64)
        });
        let rem_x = self.uia_total_x - self.applied_x;
        let rem_y = self.uia_total_y - self.applied_y;
        if let Some((dx, dy, moving_rect)) = self.track_image(target, scroll_rect) {
            if dx != 0 || dy != 0 {
                self.applied_x += dx;
                self.applied_y += dy;
                return Some(ScrollDelta {
                    dx,
                    dy,
                    scroll_rect: moving_rect.or(scroll_rect),
                });
            }
            if rem_x.abs() >= 8 || rem_y.abs() >= 8 {
                self.applied_x += rem_x;
                self.applied_y += rem_y;
                return Some(ScrollDelta {
                    dx: rem_x,
                    dy: rem_y,
                    scroll_rect: moving_rect.or(scroll_rect),
                });
            }
            return Some(ScrollDelta {
                dx: 0,
                dy: 0,
                scroll_rect: moving_rect.or(scroll_rect),
            });
        }
        if rem_x.abs() >= 8 || rem_y.abs() >= 8 {
            if !self.fallback_logged {
                util::log_line("scroll tracker: image correlation unavailable; using UIA delta");
                self.fallback_logged = true;
            }
            self.applied_x += rem_x;
            self.applied_y += rem_y;
            return Some(ScrollDelta {
                dx: rem_x,
                dy: rem_y,
                scroll_rect,
            });
        }
        None
    }

    fn track_image(
        &mut self,
        target: HWND,
        scroll_rect: Option<Rect>,
    ) -> Option<(i32, i32, Option<Rect>)> {
        let cap = capture::capture_window_client(target).ok()?;
        if !cap.printwindow || cap.image.width < 64 || cap.image.height < 64 {
            return None;
        }
        let cur = cap.image;
        let origin = (cap.x, cap.y);
        let prev = match self.last_image.take() {
            Some(img)
                if self.last_origin == origin
                    && img.width == cur.width
                    && img.height == cur.height =>
            {
                img
            }
            _ => {
                self.last_image = Some(cur);
                self.last_origin = origin;
                return Some((0, 0, None));
            }
        };
        let region = choose_region(&cur, origin, scroll_rect);
        let delta = estimate_shift(&prev, &cur, &region);
        let moving_rect = delta.and_then(|(dx, dy)| {
            if dx == 0 && dy == 0 {
                None
            } else {
                moving_bounds(&prev, &cur, origin, scroll_rect, dx, dy)
            }
        });
        self.last_image = Some(cur);
        self.last_origin = origin;
        delta.map(|(dx, dy)| (dx, dy, moving_rect))
    }
}

struct Region {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn choose_region(img: &Image, origin: (i32, i32), scroll_rect: Option<Rect>) -> Region {
    let mut region = if let Some(sr) = scroll_rect {
        Region {
            x: sr.0 - origin.0,
            y: sr.1 - origin.1,
            w: sr.2,
            h: sr.3,
        }
    } else {
        Region {
            x: 0,
            y: 0,
            w: img.width,
            h: img.height,
        }
    };
    let x1 = region.x.max(0);
    let y1 = region.y.max(0);
    let x2 = (region.x + region.w).min(img.width);
    let y2 = (region.y + region.h).min(img.height);
    region.x = x1;
    region.y = y1;
    region.w = (x2 - x1).max(0);
    region.h = (y2 - y1).max(0);
    if region.w < 64 || region.h < 64 {
        region = Region {
            x: img.width * 15 / 100,
            y: img.height * 15 / 100,
            w: img.width * 70 / 100,
            h: img.height * 70 / 100,
        };
    }
    region
}

fn build_gray(img: &Image, region: &Region) -> Vec<u8> {
    let mut out = Vec::with_capacity((region.w * region.h) as usize);
    for y in region.y..region.y + region.h {
        for x in region.x..region.x + region.w {
            let i = ((y * img.width + x) * 4) as usize;
            let b = img.bgra[i] as u32;
            let g = img.bgra[i + 1] as u32;
            let r = img.bgra[i + 2] as u32;
            out.push(((r * 299 + g * 587 + b * 114) / 1000) as u8);
        }
    }
    out
}

fn vertical_score(prev: &[u8], cur: &[u8], w: i32, h: i32, max_shift: i32, dy: i32) -> f64 {
    let y_start = max_shift;
    let y_end = h - max_shift;
    let mut sad = 0i64;
    let mut count = 0i64;
    let mut y = y_start;
    while y < y_end {
        let cur_row = (y * w) as usize;
        let prev_row = ((y - dy) * w) as usize;
        let mut x = 0;
        while x < w {
            let a = prev[prev_row + x as usize] as i32;
            let b = cur[cur_row + x as usize] as i32;
            sad += (a - b).abs() as i64;
            count += 1;
            x += 4;
        }
        y += 4;
    }
    if count == 0 {
        999.0
    } else {
        sad as f64 / count as f64
    }
}

fn horizontal_score(prev: &[u8], cur: &[u8], w: i32, h: i32, max_shift: i32, dx: i32) -> f64 {
    let x_start = max_shift;
    let x_end = w - max_shift;
    let mut sad = 0i64;
    let mut count = 0i64;
    let mut y = 0;
    while y < h {
        let row = (y * w) as usize;
        let mut x = x_start;
        while x < x_end {
            let a = prev[row + (x - dx) as usize] as i32;
            let b = cur[row + x as usize] as i32;
            sad += (a - b).abs() as i64;
            count += 1;
            x += 4;
        }
        y += 4;
    }
    if count == 0 {
        999.0
    } else {
        sad as f64 / count as f64
    }
}

fn downsample_gray(gray: &[u8], w: i32, h: i32, factor: i32) -> (Vec<u8>, i32, i32) {
    let cw = w / factor;
    let ch = h / factor;
    let mut out = vec![0u8; (cw * ch) as usize];
    let area = (factor * factor) as u32;
    for cy in 0..ch {
        for cx in 0..cw {
            let mut sum = 0u32;
            for dy in 0..factor {
                let row = ((cy * factor + dy) * w) as usize;
                for dx in 0..factor {
                    sum += gray[row + (cx * factor + dx) as usize] as u32;
                }
            }
            out[(cy * cw + cx) as usize] = (sum / area) as u8;
        }
    }
    (out, cw, ch)
}

fn coarse_vertical_score(prev: &[u8], cur: &[u8], w: i32, h: i32, max_shift: i32, dy: i32) -> f64 {
    let y_start = max_shift;
    let y_end = h - max_shift;
    let mut sad = 0i64;
    let mut count = 0i64;
    let mut y = y_start;
    while y < y_end {
        let cur_row = (y * w) as usize;
        let prev_row = ((y - dy) * w) as usize;
        let mut x = 0;
        while x < w {
            let a = prev[prev_row + x as usize] as i32;
            let b = cur[cur_row + x as usize] as i32;
            sad += (a - b).abs() as i64;
            count += 1;
            x += 1;
        }
        y += 1;
    }
    if count == 0 {
        999.0
    } else {
        sad as f64 / count as f64
    }
}

fn coarse_horizontal_score(prev: &[u8], cur: &[u8], w: i32, h: i32, max_shift: i32, dx: i32) -> f64 {
    let x_start = max_shift;
    let x_end = w - max_shift;
    let mut sad = 0i64;
    let mut count = 0i64;
    let mut y = 0;
    while y < h {
        let row = (y * w) as usize;
        let mut x = x_start;
        while x < x_end {
            let a = prev[row + (x - dx) as usize] as i32;
            let b = cur[row + x as usize] as i32;
            sad += (a - b).abs() as i64;
            count += 1;
            x += 1;
        }
        y += 1;
    }
    if count == 0 {
        999.0
    } else {
        sad as f64 / count as f64
    }
}

fn estimate_shift(prev: &Image, cur: &Image, region: &Region) -> Option<(i32, i32)> {
    if region.w < 64 || region.h < 64 {
        return None;
    }
    let prev_g = build_gray(prev, region);
    let cur_g = build_gray(cur, region);
    let w = region.w;
    let h = region.h;
    let factor = 8;
    let (prev_c, cw, ch) = downsample_gray(&prev_g, w, h, factor);
    let (cur_c, _, _) = downsample_gray(&cur_g, w, h, factor);
    let max_dy = 400.min((h - 64) / 2).max(0);
    let max_dy_c = max_dy / factor;
    let mut best_dy = 0;
    let mut best_score = f64::MAX;
    if max_dy >= 4 && ch > 2 * max_dy_c + 2 {
        let mut dy_c = -max_dy_c;
        while dy_c <= max_dy_c {
            let score = coarse_vertical_score(&prev_c, &cur_c, cw, ch, max_dy_c, dy_c);
            if score < best_score {
                best_score = score;
                best_dy = dy_c * factor;
            }
            dy_c += 1;
        }
        let mut refined_best = f64::MAX;
        let mut refined_dy = best_dy;
        let lo = (best_dy - factor).max(-max_dy);
        let hi = (best_dy + factor).min(max_dy);
        let mut dy = lo;
        while dy <= hi {
            let score = vertical_score(&prev_g, &cur_g, w, h, max_dy, dy);
            if score < refined_best {
                refined_best = score;
                refined_dy = dy;
            }
            dy += 1;
        }
        best_dy = refined_dy;
        best_score = refined_best;
    }
    if best_score <= 25.0 && best_dy != 0 {
        return Some((0, best_dy));
    }
    let max_dx = 400.min((w - 64) / 2).max(0);
    let max_dx_c = max_dx / factor;
    let mut best_dx = 0;
    let mut best_dx_score = f64::MAX;
    if max_dx >= 4 && cw > 2 * max_dx_c + 2 {
        let mut dx_c = -max_dx_c;
        while dx_c <= max_dx_c {
            let score = coarse_horizontal_score(&prev_c, &cur_c, cw, ch, max_dx_c, dx_c);
            if score < best_dx_score {
                best_dx_score = score;
                best_dx = dx_c * factor;
            }
            dx_c += 1;
        }
        let mut refined_best = f64::MAX;
        let mut refined_dx = best_dx;
        let lo = (best_dx - factor).max(-max_dx);
        let hi = (best_dx + factor).min(max_dx);
        let mut dx = lo;
        while dx <= hi {
            let score = horizontal_score(&prev_g, &cur_g, w, h, max_dx, dx);
            if score < refined_best {
                refined_best = score;
                refined_dx = dx;
            }
            dx += 1;
        }
        best_dx = refined_dx;
        best_dx_score = refined_best;
    }
    if best_dx_score <= 25.0 && best_dx != 0 {
        return Some((best_dx, 0));
    }
    if best_score <= 25.0 || best_dx_score <= 25.0 {
        return Some((0, 0));
    }
    None
}

fn gray_at(img: &Image, x: i32, y: i32) -> i32 {
    let i = ((y * img.width + x) * 4) as usize;
    let b = img.bgra[i] as i32;
    let g = img.bgra[i + 1] as i32;
    let r = img.bgra[i + 2] as i32;
    (r * 299 + g * 587 + b * 114) / 1000
}

fn moving_bounds(
    prev: &Image,
    cur: &Image,
    origin: (i32, i32),
    scroll_rect: Option<Rect>,
    dx: i32,
    dy: i32,
) -> Option<Rect> {
    let (ax, ay, aw, ah) = if let Some(sr) = scroll_rect {
        let x = (sr.0 - origin.0).max(0);
        let y = (sr.1 - origin.1).max(0);
        let x2 = (sr.0 - origin.0 + sr.2).min(cur.width);
        let y2 = (sr.1 - origin.1 + sr.3).min(cur.height);
        (x, y, x2 - x, y2 - y)
    } else {
        (0, 0, cur.width, cur.height)
    };
    if aw < 64 || ah < 64 {
        return None;
    }
    let same_threshold = 20;
    let shift_threshold = 25;
    let mut left = ax;
    let mut right = ax + aw;
    let mut top = ay;
    let bottom = ay + ah;
    if dy != 0 {
        let row_moving = |y: i32| -> bool {
            let py = y - dy;
            let mut count = 0;
            let mut x = ax;
            while x < ax + aw {
                let c = gray_at(cur, x, y);
                if (c - gray_at(prev, x, y)).abs() > same_threshold
                    && (py < ay || py >= ay + ah || (c - gray_at(prev, x, py)).abs() <= shift_threshold)
                {
                    count += 1;
                    if count >= 2 {
                        return true;
                    }
                }
                x += 8;
            }
            false
        };
        let col_moving = |x: i32| -> bool {
            let mut count = 0;
            let mut y = ay;
            while y < ay + ah {
                let c = gray_at(cur, x, y);
                if (c - gray_at(prev, x, y)).abs() > same_threshold {
                    let py = y - dy;
                    if py < ay || py >= ay + ah || (c - gray_at(prev, x, py)).abs() <= shift_threshold {
                        count += 1;
                        if count >= 2 {
                            return true;
                        }
                    }
                }
                y += 4;
            }
            false
        };
        let mut y = ay;
        while y < ay + ah {
            if row_moving(y) {
                top = y;
                break;
            }
            y += 4;
        }
        let mut x = ax;
        while x < ax + aw {
            if col_moving(x) {
                left = x;
                break;
            }
            x += 4;
        }
        let mut x = ax + aw - 4;
        while x >= ax {
            if col_moving(x) {
                right = x + 4;
                break;
            }
            x -= 4;
        }
    } else if dx != 0 {
        let row_moving = |y: i32| -> bool {
            let mut count = 0;
            let mut x = ax;
            while x < ax + aw {
                let c = gray_at(cur, x, y);
                if (c - gray_at(prev, x, y)).abs() > same_threshold {
                    let px = x - dx;
                    if px < ax || px >= ax + aw || (c - gray_at(prev, px, y)).abs() <= shift_threshold {
                        count += 1;
                        if count >= 2 {
                            return true;
                        }
                    }
                }
                x += 4;
            }
            false
        };
        let col_moving = |x: i32| -> bool {
            let px = x - dx;
            let mut count = 0;
            let mut y = ay;
            while y < ay + ah {
                let c = gray_at(cur, x, y);
                if (c - gray_at(prev, x, y)).abs() > same_threshold
                    && (px < ax || px >= ax + aw || (c - gray_at(prev, px, y)).abs() <= shift_threshold)
                {
                    count += 1;
                    if count >= 2 {
                        return true;
                    }
                }
                y += 8;
            }
            false
        };
        let mut y = ay;
        while y < ay + ah {
            if row_moving(y) {
                top = y;
                break;
            }
            y += 4;
        }
        let mut x = ax;
        while x < ax + aw {
            if col_moving(x) {
                left = x;
                break;
            }
            x += 4;
        }
        let mut x = ax + aw - 4;
        while x >= ax {
            if col_moving(x) {
                right = x + 4;
                break;
            }
            x -= 4;
        }
    }
    if right - left < 32 || bottom - top < 32 {
        return None;
    }
    Some((
        origin.0 + left,
        origin.1 + top,
        right - left,
        bottom - top,
    ))
}
