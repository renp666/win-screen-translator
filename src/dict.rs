use crate::util;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::OnceLock;

pub struct Dict {
    exact: HashMap<String, String>,
    lower: HashMap<String, String>,
    compact: HashMap<String, String>,
    lower_keys: Vec<(String, String)>,
    similar: Vec<(Vec<String>, String, String)>,
    words: HashSet<String>,
}

static DICT: OnceLock<Dict> = OnceLock::new();
static PATTERNS: OnceLock<Patterns> = OnceLock::new();

struct Patterns {
    time_ago: Regex,
    time_in: Regex,
    time_dur: Regex,
    time_more: Regex,
    hour_left: Regex,
    files_changed: Regex,
    changes: Regex,
    selected: Regex,
    retries: Regex,
    count_noun: Regex,
    new_thread_in: Regex,
    worked_for: Regex,
    working_for: Regex,
    thought_for: Regex,
    thinking_for: Regex,
    running_for: Regex,
    finished_in: Regex,
    failed_after: Regex,
    explored: Regex,
    duration_parts: Regex,
    of_total: Regex,
    million_tokens: Regex,
    plain_tokens: Regex,
    edited_line: Regex,
    editing_line: Regex,
}

impl Patterns {
    fn new() -> Self {
        Self {
            time_ago: Regex::new(r"(?i)^(\d+) (second|seconds|minute|minutes|hour|hours|day|days|week|weeks|month|months|year|years) ago$").unwrap(),
            time_in: Regex::new(r"(?i)^in (\d+) (second|seconds|minute|minutes|hour|hours|day|days|week|weeks|month|months|year|years)$").unwrap(),
            time_dur: Regex::new(r"(?i)^(\d+) (second|seconds|minute|minutes|hour|hours|day|days|week|weeks|month|months|year|years)$").unwrap(),
            time_more: Regex::new(r"(?i)^(\d+) more (second|seconds|minute|minutes|hour|hours|day|days|week|weeks|month|months|year|years)$").unwrap(),
            hour_left: Regex::new(r"(?i)^(\d+)-hour left$").unwrap(),
            files_changed: Regex::new(r"(?i)^(\d(?:\s?\d)*) files? changed$").unwrap(),
            changes: Regex::new(r"(?i)^(\d+) changes?$").unwrap(),
            selected: Regex::new(r"(?i)^(\d+) selected$").unwrap(),
            retries: Regex::new(r"(?i)^(\d+) retries?$").unwrap(),
            count_noun: Regex::new(r"(?i)^(\d+) ([a-z]+)$").unwrap(),
            new_thread_in: Regex::new(r"^New thread in (.+)$").unwrap(),
            worked_for: Regex::new(r"^Worked for (.+)$").unwrap(),
            working_for: Regex::new(r"^Working for (.+)$").unwrap(),
            thought_for: Regex::new(r"^Thought for (.+)$").unwrap(),
            thinking_for: Regex::new(r"^Thinking for (.+)$").unwrap(),
            running_for: Regex::new(r"^Running for (.+)$").unwrap(),
            finished_in: Regex::new(r"^(?:Finished|Completed) in (.+)$").unwrap(),
            failed_after: Regex::new(r"^Failed after (.+)$").unwrap(),
            explored: Regex::new(r"(?i)^exp[l1i]ored (\d+) files?$").unwrap(),
            duration_parts: Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(ms|h|m|s)\b").unwrap(),
            of_total: Regex::new(r"^(\d+) of (\d+)$").unwrap(),
            million_tokens: Regex::new(r"(?i)^(\d+(?:\.\d+)?)\s*[I1l]?M tokens$").unwrap(),
            plain_tokens: Regex::new(r"(?i)^(\d+) tokens?$").unwrap(),
            edited_line: Regex::new(r"^Edited (.+)$").unwrap(),
            editing_line: Regex::new(r"^Editing (.+)$").unwrap(),
        }
    }
}

impl Dict {
    fn load() -> Self {
        let mut raw: HashMap<String, String> =
            serde_json::from_str(include_str!("../data/dict.json")).expect("built-in dict.json");
        let custom_path = util::app_data_dir().join("custom-dict.json");
        if custom_path.exists() {
            match fs::read_to_string(&custom_path)
                .ok()
                .and_then(|text| serde_json::from_str::<HashMap<String, String>>(&text).ok())
            {
                Some(custom) => {
                    let mut count = 0usize;
                    for (key, value) in custom {
                        let key = key.trim().to_string();
                        let value = value.trim().to_string();
                        if !key.is_empty() && !value.is_empty() {
                            raw.insert(key, value);
                            count += 1;
                        }
                    }
                    if count > 0 {
                        util::log_line(&format!("custom dictionary loaded: {count} entries"));
                    }
                }
                None => util::log_line("custom-dict.json is invalid; ignored"),
            }
        }
        let mut exact = HashMap::new();
        let mut lower = HashMap::new();
        let mut compact = HashMap::new();
        let mut lower_keys: Vec<(String, String)> = Vec::new();
        let mut words: HashSet<String> = HashSet::new();
        for w in include_str!("../data/common-words.txt").split_whitespace() {
            let w = w.trim().to_lowercase();
            if w.len() >= 2 {
                words.insert(w);
            }
        }
        for (key, value) in raw {
            for part in key.to_lowercase().split(|c: char| !(c.is_ascii_alphabetic() || c == '\'')) {
                if part.len() >= 2 {
                    words.insert(part.to_string());
                }
            }
            let mut variants = vec![key.clone()];
            if let Some(stripped) = key.strip_suffix('…') {
                variants.push(format!("{stripped}..."));
            }
            if let Some(stripped) = key.strip_suffix("...") {
                variants.push(format!("{stripped}…"));
            }
            if key.contains('’') {
                variants.push(key.replace('’', "'"));
            }
            if key.contains('\'') {
                variants.push(key.replace('\'', "’"));
            }
            for variant in variants {
                exact.entry(variant.clone()).or_insert_with(|| value.clone());
                let lowered = variant.to_lowercase();
                if !lower.contains_key(&lowered) {
                    lower.insert(lowered.clone(), value.clone());
                    lower_keys.push((lowered, value.clone()));
                }
                let compacted: String = variant.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
                compact.entry(compacted).or_insert_with(|| value.clone());
            }
        }
        let mut similar: Vec<(Vec<String>, String, String)> = Vec::new();
        for (key, value) in &lower {
            let key_words: Vec<String> = key
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_string())
                .filter(|w| !w.is_empty())
                .collect();
            if key_words.len() < 4 {
                continue;
            }
            let compact: String = key.chars().filter(|c| c.is_ascii_alphabetic()).collect();
            if compact.len() < 16 {
                continue;
            }
            similar.push((key_words, compact, value.clone()));
        }
        Self { exact, lower, compact, lower_keys, similar, words }
    }

    fn lookup(&self, core: &str) -> Option<&str> {
        if let Some(v) = self.exact.get(core) {
            return Some(v.as_str());
        }
        if let Some(v) = self.lower.get(&core.to_lowercase()) {
            return Some(v.as_str());
        }
        let compacted: String = core.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        if let Some(v) = self.compact.get(&compacted) {
            return Some(v.as_str());
        }
        let ocr_fixed = compacted.replace('0', "o");
        if ocr_fixed != compacted {
            if let Some(v) = self.compact.get(&ocr_fixed) {
                return Some(v.as_str());
            }
        }
        None
    }

    fn lookup_similar(&self, core: &str) -> Option<&str> {
        let core_words: Vec<String> = core
            .split_whitespace()
            .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();
        if core_words.len() < 4 {
            return None;
        }
        let core_compact: String = core.chars().filter(|c| c.is_ascii_alphabetic()).map(|c| c.to_ascii_lowercase()).collect();
        if core_compact.len() < 16 {
            return None;
        }
        let core_set: HashSet<&str> = core_words.iter().map(|s| s.as_str()).collect();
        let mut best: Option<(f32, &str)> = None;
        for (key_words, key_compact, value) in &self.similar {
            let max_len = key_compact.len().max(core_compact.len());
            if key_compact.len().abs_diff(core_compact.len()) * 4 > max_len {
                continue;
            }
            let overlap = key_words.iter().filter(|w| core_set.contains(w.as_str())).count();
            if (overlap as f32) < key_words.len() as f32 * 0.6 {
                continue;
            }
            let cutoff = (max_len / 4).max(2);
            let Some(d) = edit_distance_limited(&core_compact, key_compact, cutoff) else {
                continue;
            };
            let ratio = d as f32 / max_len as f32;
            if ratio > 0.25 {
                continue;
            }
            if best.as_ref().map(|(r, _)| ratio < *r).unwrap_or(true) {
                best = Some((ratio, value.as_str()));
            }
        }
        best.map(|(_, v)| v)
    }

    fn lookup_fuzzy(&self, core: &str) -> Option<&str> {
        let lowered = core.to_lowercase();
        let word_count = lowered.split_whitespace().count();
        if word_count < 4 {
            return None;
        }
        let prefix = format!("{lowered} ");
        for (key, value) in &self.lower_keys {
            if key.chars().count() < 16 {
                continue;
            }
            if let Some(rest) = key.strip_prefix(&prefix) {
                if !rest.is_empty() && rest.split_whitespace().count() <= 2 {
                    return Some(value.as_str());
                }
            } else if let Some(rest) = key.strip_prefix(&lowered) {
                if !rest.is_empty() && rest.len() <= 3 && !rest.contains(' ') {
                    return Some(value.as_str());
                }
            }
        }
        None
    }
}

fn edit_distance_limited(a: &str, b: &str, max: usize) -> Option<usize> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let d = prev[b.len()];
    if d <= max {
        Some(d)
    } else {
        None
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x9fff | 0xf900..=0xfaff)
}

pub fn has_cjk(text: &str) -> bool {
    text.chars().any(is_cjk)
}

pub fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn time_unit(word: &str) -> &'static str {
    match word.to_lowercase().as_str() {
        "second" | "seconds" => "秒",
        "minute" | "minutes" => "分钟",
        "hour" | "hours" => "小时",
        "day" | "days" => "天",
        "week" | "weeks" => "周",
        "month" | "months" => "个月",
        "year" | "years" => "年",
        _ => "",
    }
}

fn count_unit(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "file" | "files" => "个文件",
        "thread" | "threads" => "个线程",
        "project" | "projects" => "个项目",
        "member" | "members" => "位成员",
        "person" | "people" => "人",
        "device" | "devices" => "台设备",
        "machine" | "machines" => "台机器",
        "dock" | "docks" => "个 Dock",
        "issue" | "issues" => "个议题",
        "pull" | "pulls" => "个拉取请求",
        "commit" | "commits" => "次提交",
        "branch" | "branches" => "个分支",
        "line" | "lines" => "行",
        "change" | "changes" => "项更改",
        "skill" | "skills" => "个技能",
        "plugin" | "plugins" => "个插件",
        "automation" | "automations" => "个自动化",
        "template" | "templates" => "个模板",
        "variable" | "variables" => "个变量",
        "model" | "models" => "个模型",
        "server" | "servers" => "个服务器",
        "connection" | "connections" => "个连接",
        "message" | "messages" => "条消息",
        "session" | "sessions" => "个会话",
        "version" | "versions" => "个版本",
        "secret" | "secrets" => "个密钥",
        "rule" | "rules" => "条规则",
        "review" | "reviews" => "条审查",
        "finding" | "findings" => "个问题",
        "check" | "checks" => "项检查",
        "task" | "tasks" => "个任务",
        "step" | "steps" => "个步骤",
        "run" | "runs" => "次运行",
        "retry" | "retries" => "次重试",
        "tab" | "tabs" => "个标签页",
        "repo" | "repos" | "repository" | "repositories" => "个仓库",
        "user" | "users" => "位用户",
        "role" | "roles" => "个角色",
        "org" | "orgs" | "organization" | "organizations" => "个组织",
        _ => return None,
    })
}

fn humanize_duration(patterns: &Patterns, text: &str) -> String {
    let text = text.trim();
    if !patterns.duration_parts.is_match(text) {
        return text.to_string();
    }
    let mut out = Vec::new();
    for cap in patterns.duration_parts.captures_iter(text) {
        let n = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let unit_raw = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let unit = match unit_raw.to_ascii_lowercase().as_str() {
            "h" => "小时",
            "m" => "分",
            "s" => "秒",
            "ms" => "毫秒",
            _ => "",
        };
        if !unit.is_empty() {
            out.push(format!("{n} {unit}"));
        }
    }
    if out.is_empty() {
        text.to_string()
    } else {
        out.join(" ")
    }
}

fn lookup_with_punctuation(dict: &Dict, core: &str) -> Option<String> {
    if let Some(v) = dict.lookup(core) {
        return Some(v.to_string());
    }
    if let Some(base) = core.strip_suffix(':') {
        if !base.is_empty() {
            if let Some(v) = dict.lookup(base) {
                return Some(format!("{v}："));
            }
        }
    }
    if let Some(base) = core.strip_suffix("...").or_else(|| core.strip_suffix('…')) {
        if !base.is_empty() {
            if let Some(v) = dict.lookup(base) {
                return Some(format!("{v}…"));
            }
        }
    }
    if let Some(base) = core.strip_suffix('?') {
        if let Some(v) = dict.lookup(base) {
            return Some(format!("{v}？"));
        }
    }
    if let Some(base) = core.strip_suffix('!') {
        if let Some(v) = dict.lookup(base) {
            return Some(format!("{v}！"));
        }
    }
    None
}

fn ocr_clean_variants(core: &str) -> Vec<String> {
    let mut out = vec![core.to_string()];
    let noise = [
        "0", "O", "o", "Q", "g", "©", "®", "·", "•", "-", "—", "_", "|", "山", "曰", "巴", "口", "回", "巳",
        "《", "〈", "<", ">", "~", "^", "*", "+", "=", "日", "目",
    ];
    let tokens: Vec<&str> = core.split_whitespace().collect();
    if tokens.len() >= 2 && noise.contains(&tokens[0]) {
        let rest = tokens[1..].join(" ");
        if rest.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) && !out.contains(&rest) {
            out.push(rest);
        }
    }
    if tokens.len() >= 2 && noise.contains(&tokens[tokens.len() - 1]) {
        let head = tokens[..tokens.len() - 1].join(" ");
        if !head.is_empty() && !out.contains(&head) {
            out.push(head);
        }
    }
    out
}

fn translate_clean(dict: &Dict, patterns: &Patterns, core: &str) -> Option<String> {
    if let Some(v) = lookup_with_punctuation(dict, core) {
        return (v != core).then_some(v);
    }
    if let Some(v) = dict.lookup_fuzzy(core) {
        return (v != core).then_some(v.to_string());
    }
    if let Some(v) = dict.lookup_similar(core) {
        return (v != core).then_some(v.to_string());
    }

    if core.eq_ignore_ascii_case("Just now") {
        return Some("刚刚".to_string());
    }
    if core.eq_ignore_ascii_case("a few seconds ago") {
        return Some("几秒前".to_string());
    }
    if core.eq_ignore_ascii_case("a minute ago") {
        return Some("一分钟前".to_string());
    }
    if core.eq_ignore_ascii_case("an hour ago") {
        return Some("一小时前".to_string());
    }
    if core.eq_ignore_ascii_case("a day ago") {
        return Some("一天前".to_string());
    }
    if core.eq_ignore_ascii_case("less than a minute ago") {
        return Some("不到一分钟前".to_string());
    }

    if let Some(c) = patterns.time_ago.captures(core) {
        let n = c.get(1)?.as_str();
        let unit = time_unit(c.get(2)?.as_str());
        return Some(format!("{n} {unit}前"));
    }
    if let Some(c) = patterns.time_in.captures(core) {
        let n = c.get(1)?.as_str();
        let unit = time_unit(c.get(2)?.as_str());
        return Some(format!("{n} {unit}后"));
    }
    if let Some(c) = patterns.time_more.captures(core) {
        let n = c.get(1)?.as_str();
        let unit = time_unit(c.get(2)?.as_str());
        return Some(format!("还有 {n} {unit}"));
    }
    if let Some(c) = patterns.time_dur.captures(core) {
        let n = c.get(1)?.as_str();
        let unit = time_unit(c.get(2)?.as_str());
        return Some(format!("{n} {unit}"));
    }
    if let Some(c) = patterns.hour_left.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("还剩 {n} 小时"));
    }
    if let Some(c) = patterns.files_changed.captures(core) {
        let n: String = c.get(1)?.as_str().chars().filter(|c| c.is_ascii_digit()).collect();
        return Some(format!("{n} 个文件已更改"));
    }
    if let Some(c) = patterns.changes.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("{n} 项更改"));
    }
    if let Some(c) = patterns.selected.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("已选择 {n} 项"));
    }
    if let Some(c) = patterns.retries.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("{n} 次重试"));
    }
    if let Some(c) = patterns.count_noun.captures(core) {
        let n = c.get(1)?.as_str();
        if let Some(unit) = count_unit(c.get(2)?.as_str()) {
            return Some(format!("{n} {unit}"));
        }
    }
    if let Some(c) = patterns.new_thread_in.captures(core) {
        return Some(format!("在 {} 中新建线程", c.get(1)?.as_str().trim()));
    }
    if let Some(c) = patterns.worked_for.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("耗时 {d}"));
    }
    if let Some(c) = patterns.working_for.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("已工作 {d}"));
    }
    if let Some(c) = patterns.thought_for.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("思考了 {d}"));
    }
    if let Some(c) = patterns.thinking_for.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("思考中 {d}"));
    }
    if let Some(c) = patterns.running_for.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("运行了 {d}"));
    }
    if let Some(c) = patterns.finished_in.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("用时 {d}"));
    }
    if let Some(c) = patterns.failed_after.captures(core) {
        let d = humanize_duration(patterns, c.get(1)?.as_str());
        return Some(format!("失败，耗时 {d}"));
    }
    if let Some(c) = patterns.explored.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("探索了 {n} 个文件"));
    }
    if let Some(c) = patterns.of_total.captures(core) {
        let a = c.get(1)?.as_str();
        let b = c.get(2)?.as_str();
        return Some(format!("{a} / {b}"));
    }
    if let Some(c) = patterns.million_tokens.captures(core) {
        let n: f64 = c.get(1)?.as_str().parse().unwrap_or(0.0);
        return Some(format!("{:.0} 万 tokens", n * 100.0));
    }
    if let Some(c) = patterns.plain_tokens.captures(core) {
        let n = c.get(1)?.as_str();
        return Some(format!("{n} 个 token"));
    }
    if let Some(c) = patterns.edited_line.captures(core) {
        return Some(format!("已编辑 {}", c.get(1)?.as_str()));
    }
    if let Some(c) = patterns.editing_line.captures(core) {
        return Some(format!("正在编辑 {}", c.get(1)?.as_str()));
    }

    None
}

/// 用内置词典与正则规则翻译一行文本；未命中返回 None。
pub fn translate_text(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 240 {
        return None;
    }
    let core = normalize_whitespace(trimmed);
    if core.is_empty() {
        return None;
    }
    let dict = DICT.get_or_init(Dict::load);
    let patterns = PATTERNS.get_or_init(Patterns::new);
    for candidate in ocr_clean_variants(&core) {
        if has_cjk(&candidate) {
            continue;
        }
        if let Some(v) = translate_clean(dict, patterns, &candidate) {
            if v != core {
                return Some(v);
            }
        }
    }
    None
}

pub fn entry_count() -> usize {
    DICT.get_or_init(Dict::load).exact.len()
}

pub fn is_known_word(word: &str) -> bool {
    if word.len() < 2 {
        return false;
    }
    let dict = DICT.get_or_init(Dict::load);
    dict.words.contains(&word.to_lowercase())
}

pub fn known_words() -> &'static HashSet<String> {
    &DICT.get_or_init(Dict::load).words
}
