use crate::auto;
use crate::overlay::OverlayPayload;
use crate::util;
use std::time::{Duration, Instant};

const DEFAULT_TTL: Duration = Duration::from_secs(300);
const DEFAULT_MAX_ENTRIES: usize = 24;

struct CacheEntry {
    target: isize,
    rect: (i32, i32, i32, i32),
    title: String,
    popup_rects: Vec<(i32, i32, i32, i32)>,
    structure_fp: Vec<u64>,
    payload: OverlayPayload,
    last_used: Instant,
}

pub struct FrameCache {
    entries: Vec<CacheEntry>,
    ttl: Duration,
    max_entries: usize,
}

impl FrameCache {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            ttl: DEFAULT_TTL,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }

    pub fn cleanup(&mut self) {
        let now = Instant::now();
        self.entries
            .retain(|entry| now.duration_since(entry.last_used) < self.ttl);
    }

    pub fn get(
        &mut self,
        target: isize,
        rect: (i32, i32, i32, i32),
        title: &str,
        popup_rects: &[(i32, i32, i32, i32)],
        structure_fp: &[u64],
    ) -> Option<OverlayPayload> {
        self.cleanup();
        let now = Instant::now();
        let entry = self.entries.iter_mut().find(|entry| {
            entry.target == target
                && entry.rect == rect
                && entry.title == title
                && entry.popup_rects == popup_rects
                && !auto::structure_changed(&entry.structure_fp, structure_fp)
        });
        let Some(entry) = entry else {
            for entry in &self.entries {
                if entry.target != target {
                    continue;
                }
                if entry.rect != rect {
                    util::log_line(&format!(
                        "frame cache: rect mismatch {:?} vs {:?}",
                        entry.rect, rect
                    ));
                } else if entry.title != title {
                    util::log_line(&format!(
                        "frame cache: title mismatch {:?} vs {:?}",
                        entry.title, title
                    ));
                } else if entry.popup_rects != popup_rects {
                    util::log_line(&format!(
                        "frame cache: popup mismatch {:?} vs {:?}",
                        entry.popup_rects, popup_rects
                    ));
                } else if auto::structure_changed(&entry.structure_fp, structure_fp) {
                    let (c4, c6, c8, c10, max_diff, cells) =
                        auto::structure_change_stats(&entry.structure_fp, structure_fp);
                    util::log_line(&format!(
                        "frame cache: structure mismatch (cells {c4}/{c6}/{c8}/{c10} of {cells}, max diff {max_diff}, len {} vs {})",
                        entry.structure_fp.len(),
                        structure_fp.len()
                    ));
                }
            }
            return None;
        };
        entry.last_used = now;
        Some(entry.payload.clone())
    }

    pub fn put(
        &mut self,
        target: isize,
        rect: (i32, i32, i32, i32),
        title: String,
        popup_rects: Vec<(i32, i32, i32, i32)>,
        structure_fp: Vec<u64>,
        payload: OverlayPayload,
    ) {
        self.cleanup();
        self.entries.retain(|entry| {
            !(entry.target == target
                && entry.rect == rect
                && entry.title == title
                && entry.popup_rects == popup_rects
                && !auto::structure_changed(&entry.structure_fp, &structure_fp))
        });
        self.entries.push(CacheEntry {
            target,
            rect,
            title,
            popup_rects,
            structure_fp,
            payload,
            last_used: Instant::now(),
        });
        while self.entries.len() > self.max_entries {
            let Some((idx, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.last_used)
            else {
                break;
            };
            self.entries.remove(idx);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

const POPUP_MAX_ENTRIES: usize = 32;

fn rect_close(a: &(i32, i32, i32, i32), b: &(i32, i32, i32, i32)) -> bool {
    (a.0 - b.0).abs() <= 8
        && (a.1 - b.1).abs() <= 8
        && (a.2 - b.2).abs() <= 12
        && (a.3 - b.3).abs() <= 12
}

pub fn popup_rects_close(a: &[(i32, i32, i32, i32)], b: &[(i32, i32, i32, i32)]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut used = vec![false; b.len()];
    for ra in a {
        let mut found = false;
        for (i, rb) in b.iter().enumerate() {
            if !used[i] && rect_close(ra, rb) {
                used[i] = true;
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

struct PopupCacheEntry {
    target: isize,
    rect: (i32, i32, i32, i32),
    title: String,
    popup_rects: Vec<(i32, i32, i32, i32)>,
    popup_fp: Vec<u64>,
    payload: OverlayPayload,
    last_used: Instant,
}

pub struct PopupCache {
    entries: Vec<PopupCacheEntry>,
    ttl: Duration,
    max_entries: usize,
}

impl PopupCache {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            ttl: DEFAULT_TTL,
            max_entries: POPUP_MAX_ENTRIES,
        }
    }

    pub fn cleanup(&mut self) {
        let now = Instant::now();
        self.entries
            .retain(|entry| now.duration_since(entry.last_used) < self.ttl);
    }

    pub fn get(
        &mut self,
        target: isize,
        rect: (i32, i32, i32, i32),
        title: &str,
        popup_rects: &[(i32, i32, i32, i32)],
        popup_fp: &[u64],
    ) -> Option<OverlayPayload> {
        self.cleanup();
        let now = Instant::now();
        let entry = self.entries.iter_mut().find(|entry| {
            entry.target == target
                && entry.rect == rect
                && entry.title == title
                && popup_rects_close(&entry.popup_rects, popup_rects)
                && !auto::popup_structure_changed(&entry.popup_fp, popup_fp)
        });
        let Some(entry) = entry else {
            return None;
        };
        entry.last_used = now;
        Some(entry.payload.clone())
    }

    pub fn put(
        &mut self,
        target: isize,
        rect: (i32, i32, i32, i32),
        title: String,
        popup_rects: Vec<(i32, i32, i32, i32)>,
        popup_fp: Vec<u64>,
        payload: OverlayPayload,
    ) {
        self.cleanup();
        self.entries.retain(|entry| {
            !(entry.target == target
                && entry.rect == rect
                && entry.title == title
                && popup_rects_close(&entry.popup_rects, &popup_rects)
                && !auto::popup_structure_changed(&entry.popup_fp, &popup_fp))
        });
        self.entries.push(PopupCacheEntry {
            target,
            rect,
            title,
            popup_rects,
            popup_fp,
            payload,
            last_used: Instant::now(),
        });
        while self.entries.len() > self.max_entries {
            let Some((idx, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.last_used)
            else {
                break;
            };
            self.entries.remove(idx);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::OverlayPayload;

    fn payload() -> OverlayPayload {
        OverlayPayload {
            target_hwnd: 1,
            screen_x: 0,
            screen_y: 0,
            width: 100,
            height: 100,
            patches: Vec::new(),
            edit_rects: Vec::new(),
            ai_rects: Vec::new(),
            special_rects: Vec::new(),
            popup_rects: vec![(341, 742, 222, 194)],
            fingerprint: Vec::new(),
            structure_fingerprint: Vec::new(),
            popup_fingerprint: vec![0xFF; 3],
        }
    }

    #[test]
    fn popup_rects_close_allows_small_jitter() {
        assert!(popup_rects_close(
            &[(341, 742, 222, 194)],
            &[(341, 742, 216, 190)]
        ));
        assert!(!popup_rects_close(
            &[(341, 742, 222, 194)],
            &[(341, 742, 100, 100)]
        ));
    }

    #[test]
    fn popup_cache_hits_with_jitter_and_misses_on_content_change() {
        let mut cache = PopupCache::new();
        cache.put(
            1,
            (0, 0, 100, 100),
            "t".to_string(),
            vec![(341, 742, 222, 194)],
            vec![0xFF; 3],
            payload(),
        );
        assert!(cache
            .get(
                1,
                (0, 0, 100, 100),
                "t",
                &[(341, 742, 216, 190)],
                &[0xFF; 3]
            )
            .is_some());
        assert!(cache
            .get(1, (0, 0, 100, 100), "t", &[(341, 742, 216, 190)], &[0; 3])
            .is_none());
    }
}
