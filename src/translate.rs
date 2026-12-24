use crate::config::Config;
use crate::dict;
use crate::util;
use anyhow::{anyhow, Result};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Networking::WinHttp::*;

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

enum MtReply {
    Ok(String),
    NoMatch,
    Quota,
}

pub struct Translator {
    cache_path: PathBuf,
    cache: HashMap<String, String>,
    dirty: bool,
    mt_enabled: bool,
    mt_failures: u32,
    translate_sentences: bool,
    mt_email: String,
}

impl Translator {
    pub fn load(cfg: &Config) -> Self {
        let cache_path = util::app_data_dir().join("cache.json");
        let cache = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default();
        let mt_enabled = std::env::var("CAPY_ZH_MT").map(|v| v != "0").unwrap_or(true);
        Self {
            cache_path,
            cache,
            dirty: false,
            mt_enabled,
            mt_failures: 0,
            translate_sentences: cfg.translate_sentences,
            mt_email: cfg.mt_email.trim().to_string(),
        }
    }

    pub fn mt_enabled(&self) -> bool {
        self.mt_enabled
    }

    pub fn translate_sentences(&self) -> bool {
        self.translate_sentences
    }

    pub fn translate_lines(&mut self, raw_lines: &[String]) -> Vec<Option<String>> {
        let mut results: Vec<Option<String>> = vec![None; raw_lines.len()];
        let mut pending: Vec<(String, Vec<usize>)> = Vec::new();
        let mut pending_index: HashMap<String, usize> = HashMap::new();
        for (i, raw) in raw_lines.iter().enumerate() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 300 || dict::has_cjk(trimmed) {
                continue;
            }
            let core = dict::normalize_whitespace(trimmed);
            if core.is_empty() {
                continue;
            }
            if let Some(t) = dict::translate_text(&core) {
                results[i] = Some(t);
                continue;
            }
            if let Some(t) = self.cache.get(&core) {
                results[i] = Some(t.clone());
                continue;
            }
            if self.mt_enabled
                && self.mt_failures < 3
                && (looks_like_ui_label(&core) || (self.translate_sentences && looks_like_sentence(&core)))
            {
                if let Some(&idx) = pending_index.get(&core) {
                    pending[idx].1.push(i);
                } else {
                    pending_index.insert(core.clone(), pending.len());
                    pending.push((core, vec![i]));
                }
            }
        }
        if pending.is_empty() {
            return results;
        }
        let queries: Vec<String> = pending.iter().map(|(c, _)| c.clone()).collect();
        let replies = query_mymemory_batch(&queries, &self.mt_email);
        let mut quota_hit = false;
        let mut failures = 0u32;
        for ((core, indices), reply) in pending.into_iter().zip(replies.into_iter()) {
            match reply {
                Some(Ok(MtReply::Ok(t))) => {
                    self.cache.insert(core.clone(), t.clone());
                    self.dirty = true;
                    for i in indices {
                        results[i] = Some(t.clone());
                    }
                }
                Some(Ok(MtReply::NoMatch)) | None => {}
                Some(Ok(MtReply::Quota)) => {
                    quota_hit = true;
                }
                Some(Err(e)) => {
                    failures += 1;
                    util::log_line(&format!("MyMemory request failed: {e:#}"));
                }
            }
        }
        if quota_hit {
            self.mt_failures = 3;
            util::log_line("MyMemory quota/bad response; machine fallback paused for this session");
        } else if failures > 0 {
            self.mt_failures = self.mt_failures.saturating_add(failures);
            if self.mt_failures >= 3 {
                util::log_line("MyMemory repeated failures; machine fallback paused for this session");
            }
        }
        results
    }

    pub fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        match serde_json::to_string(&self.cache) {
            Ok(json) => {
                let tmp = self.cache_path.with_extension("json.tmp");
                if fs::write(&tmp, json).is_ok() {
                    let _ = fs::rename(&tmp, &self.cache_path);
                }
            }
            Err(e) => util::log_line(&format!("failed to serialize cache: {e}")),
        }
    }
}

fn looks_like_ui_label(core: &str) -> bool {
    let chars = core.chars().count();
    if !(3..=42).contains(&chars) {
        return false;
    }
    if core.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let forbidden = [
        '/', '\\', '_', '=', '{', '}', '[', ']', '<', '>', ';', '"', '\'', '`', '|', '@', '#', '$', '%', '^', '&',
        '*', '~', '+', '\t',
    ];
    if core.chars().any(|c| forbidden.contains(&c)) {
        return false;
    }
    if !core.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) {
        return false;
    }
    let words: Vec<&str> = core.split_whitespace().collect();
    if !(2..=6).contains(&words.len()) {
        return false;
    }
    if words.iter().any(|w| w.len() > 18) {
        return false;
    }
    let ok_word = words.iter().all(|w| {
        w.chars()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, '\'' | '’' | '-' | ',' | '.' | '?' | '!' | ':' | '&' | '(' | ')'))
    });
    if !ok_word {
        return false;
    }
    if !core.chars().any(|c| c.is_ascii_lowercase()) {
        return false;
    }
    true
}

fn looks_like_sentence(core: &str) -> bool {
    let chars = core.chars().count();
    if !(2..=220).contains(&chars) {
        return false;
    }
    if !core.chars().any(|c| c.is_ascii_lowercase()) {
        return false;
    }
    let forbidden = ['\\', '_', '=', '{', '}', '[', ']', '<', '>', '"', '`', '|', '#', '$', '^', '*', '~', '\t'];
    if core.chars().any(|c| forbidden.contains(&c)) {
        return false;
    }
    let words: Vec<&str> = core.split_whitespace().collect();
    if words.is_empty() {
        return false;
    }
    let is_version = |s: &str| -> bool {
        let lower = s.to_ascii_lowercase();
        if lower.len() >= 2 && lower.starts_with('v') {
            let rest = &lower[1..];
            if rest.chars().all(|c| c.is_ascii_digit() || c == '.') && rest.chars().any(|c| c.is_ascii_digit()) {
                return true;
            }
        }
        let trimmed = lower.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        trimmed.contains('.')
            && trimmed.len() <= 12
            && trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
            && trimmed.chars().any(|c| c.is_ascii_digit())
    };
    let is_duration = |s: &str| -> bool {
        let lower = s.to_ascii_lowercase();
        let digits_end = lower.find(|c: char| !c.is_ascii_digit()).unwrap_or(lower.len());
        digits_end > 0 && matches!(&lower[digits_end..], "s" | "m" | "h" | "ms")
    };
    let is_million = |s: &str| -> bool {
        let lower = s.to_ascii_lowercase();
        lower.len() >= 2
            && lower.ends_with('m')
            && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '.')
            && lower[..lower.len() - 1].chars().any(|c| c.is_ascii_digit())
    };
    let mut alpha_words = 0usize;
    let mut letter_count = 0usize;
    let mut visible_count = 0usize;
    for w in &words {
        let trimmed = w.trim_matches(|c: char| {
            matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '“' | '”' | '‘' | '’' | '"' | '\'' | '…'
            )
        });
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains('+') {
            return false;
        }
        if trimmed.contains('@') && trimmed != "@" {
            return false;
        }
        if trimmed.contains('/') {
            let ok = trimmed == "/"
                || (trimmed.len() <= 12 && trimmed.chars().all(|c| c.is_ascii_alphabetic() || c == '/'));
            if !ok {
                return false;
            }
        }
        let version = is_version(trimmed);
        let duration = is_duration(trimmed);
        let million = is_million(trimmed);
        if trimmed.contains('.') && !version && !million {
            let lower = trimmed.to_ascii_lowercase();
            let allowed_abbrev = matches!(lower.as_str(), "e.g" | "i.e" | "etc" | "vs" | "mr" | "mrs" | "ms" | "dr" | "st" | "no");
            if !allowed_abbrev {
                return false;
            }
        }
        let has_alpha = trimmed.chars().any(|c| c.is_ascii_alphabetic());
        let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
        if has_alpha && has_digit && !version && !duration && !million {
            return false;
        }
        if has_digit
            && !version
            && !duration
            && !million
            && !trimmed.chars().all(|c| c.is_ascii_digit() || c == '%' || c == ',')
        {
            return false;
        }
        let allowed_punct = |c: char| {
            matches!(
                c,
                '\'' | '’' | '-' | ',' | '.' | '?' | '!' | ':' | ';' | '&' | '%' | '(' | ')' | '“' | '”' | '‘' | '…' | '/' | '@' | '•' | '·' | '—' | '–'
            )
        };
        if trimmed.chars().any(|c| !(c.is_ascii_alphanumeric() || allowed_punct(c))) {
            return false;
        }
        if has_alpha {
            alpha_words += 1;
            if trimmed.len() > 40 {
                return false;
            }
        }
        letter_count += trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count();
        visible_count += trimmed.chars().filter(|c| !c.is_whitespace()).count();
    }
    if alpha_words == 0 || visible_count == 0 {
        return false;
    }
    if words.len() == 1 {
        let first = words[0].chars().next().unwrap_or(' ');
        if !first.is_ascii_lowercase() || letter_count < 4 {
            return false;
        }
    }
    let ratio = letter_count as f32 / visible_count as f32;
    ratio >= 0.55
}

fn query_mymemory_batch(queries: &[String], email: &str) -> Vec<Option<Result<MtReply>>> {
    if queries.is_empty() {
        return Vec::new();
    }
    let queue: Mutex<VecDeque<(usize, String)>> = Mutex::new(
        queries
            .iter()
            .enumerate()
            .map(|(i, q)| (i, q.clone()))
            .collect(),
    );
    let out: Mutex<Vec<(usize, Result<MtReply>)>> = Mutex::new(Vec::new());
    let stop = AtomicBool::new(false);
    let errors = AtomicU32::new(0);
    let workers = queries.len().min(3);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let item = {
                    let mut q = queue.lock().unwrap();
                    q.pop_front()
                };
                let Some((idx, text)) = item else {
                    break;
                };
                let reply = query_mymemory(&text, email);
                match &reply {
                    Ok(MtReply::Quota) => stop.store(true, Ordering::Relaxed),
                    Err(_) => {
                        let n = errors.fetch_add(1, Ordering::Relaxed) + 1;
                        if n >= 3 {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    _ => {}
                }
                out.lock().unwrap().push((idx, reply));
            });
        }
    });
    let mut results: Vec<Option<Result<MtReply>>> = (0..queries.len()).map(|_| None).collect();
    for (idx, reply) in out.into_inner().unwrap() {
        results[idx] = Some(reply);
    }
    results
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn decode_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn looks_bad_text(text: &str) -> bool {
    let upper = text.to_uppercase();
    ["MYMEMORY WARNING", "INVALID SOURCE LANGUAGE", "INVALID LANGUAGE PAIR", "PLEASE SELECT TWO DISTINCT", "QUERY LENGTH LIMIT"]
        .iter()
        .any(|needle| upper.contains(needle))
}

fn query_mymemory(text: &str, email: &str) -> Result<MtReply> {
    static DIRECT_ONLY: AtomicBool = AtomicBool::new(false);
    static PROXY_WARNED: AtomicBool = AtomicBool::new(false);
    let mut path = format!("/get?q={}&langpair=en%7Czh-CN", percent_encode(text));
    if !email.is_empty() && email.contains('@') {
        path.push_str("&de=");
        path.push_str(&percent_encode(email));
    }
    let path_w = wide_null(&path);
    unsafe {
        let agent_w = wide_null("CapyZhOverlay/0.1");
        let direct_only = DIRECT_ONLY.load(Ordering::Relaxed);
        let mut raw_session = if direct_only {
            std::ptr::null_mut()
        } else {
            WinHttpOpen(
                PCWSTR(agent_w.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        if raw_session.is_null() {
            let err1 = if direct_only { None } else { Some(GetLastError()) };
            raw_session = WinHttpOpen(
                PCWSTR(agent_w.as_ptr()),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if raw_session.is_null() {
                let err2 = GetLastError();
                return Err(anyhow!("WinHttpOpen failed (automatic: {err1:?}, direct: {err2:?})"));
            }
            if !direct_only {
                DIRECT_ONLY.store(true, Ordering::Relaxed);
                if !PROXY_WARNED.swap(true, Ordering::Relaxed) {
                    util::log_line(&format!(
                        "WinHttpOpen automatic proxy failed ({err1:?}); using direct connection"
                    ));
                }
            }
        }
        let session = WinHttpHandle(raw_session);
        if session.0.is_null() {
            return Err(anyhow!("WinHttpOpen failed"));
        }
        let _ = WinHttpSetTimeouts(session.0, 3000, 4000, 4000, 6000);

        let host_w = wide_null("api.mymemory.translated.net");
        let connect = WinHttpHandle(WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), 443, 0));
        if connect.0.is_null() {
            return Err(anyhow!("WinHttpConnect failed"));
        }
        let verb_w = wide_null("GET");
        let request = WinHttpHandle(WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(anyhow!("WinHttpOpenRequest failed"));
        }

        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| anyhow!("WinHttpSendRequest: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| anyhow!("WinHttpReceiveResponse: {e}"))?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status == 429 {
            return Ok(MtReply::Quota);
        }
        if status != 200 {
            return Err(anyhow!("HTTP status {status}"));
        }

        let mut body: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read: u32 = 0;
            let ok = WinHttpReadData(
                request.0,
                chunk.as_mut_ptr() as *mut c_void,
                chunk.len() as u32,
                &mut read,
            );
            if ok.is_err() {
                break;
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > 256 * 1024 {
                break;
            }
        }
        if body.is_empty() {
            return Err(anyhow!("empty response body"));
        }

        let value: serde_json::Value = serde_json::from_slice(&body).map_err(|e| anyhow!("bad JSON: {e}"))?;
        if value.get("quotaFinished").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(MtReply::Quota);
        }
        if let Some(s) = value.get("responseStatus").and_then(|v| v.as_u64()) {
            if s != 200 {
                return Ok(MtReply::Quota);
            }
        }
        let translated = value
            .pointer("/responseData/translatedText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if translated.is_empty() || translated.eq_ignore_ascii_case(text) {
            return Ok(MtReply::NoMatch);
        }
        let translated = decode_entities(translated);
        if looks_bad_text(&translated) {
            return Ok(MtReply::Quota);
        }
        Ok(MtReply::Ok(translated))
    }
}
