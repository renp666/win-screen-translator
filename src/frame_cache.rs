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
