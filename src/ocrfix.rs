use crate::dict;

const PRIORITY_WORDS: &[&str] = &[
    "looks", "the", "this", "that", "with", "from", "have", "will", "your", "you", "preview", "system", "browser",
    "setting", "settings", "desktop", "app", "changes", "saved", "automatically", "behaves", "affects", "device",
    "general", "appearance", "manage", "choose", "open", "close", "click", "clicks", "modifier", "plain", "always",
    "use", "links", "link", "opens", "where", "when", "them", "they", "their", "there", "these", "those", "about",
    "above", "after", "again", "against", "because", "before", "below", "between", "could", "should", "would",
    "does", "done", "each", "every", "first", "found", "great", "help", "here", "just", "keep", "know", "last",
    "less", "like", "little", "long", "made", "make", "many", "more", "most", "much", "must", "never", "next",
    "only", "other", "over", "people", "please", "quite", "rather", "really", "right", "same", "some", "still",
    "such", "take", "than", "then", "thing", "think", "through", "time", "under", "until", "very", "want", "well",
    "were", "what", "which", "while", "who", "why", "without", "work", "write", "wrong", "year", "yes", "yet",
    "tooltip", "helpful",
];

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x9fff | 0xf900..=0xfaff)
}

fn is_core_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '\'' || c == '’' || c == '-'
}

fn normalize_punct(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '：' => out.push(':'),
            '；' => out.push(';'),
            '，' => out.push(','),
            '。' => out.push('.'),
            '？' => out.push('?'),
            '！' => out.push('!'),
            '（' => out.push('('),
            '）' => out.push(')'),
            '／' => out.push('/'),
            '．' => out.push('.'),
            '－' => out.push('-'),
            '“' | '”' => out.push(' '),
            '‘' | '’' => out.push('\''),
            '–' | '—' => out.push('-'),
            '•' | '·' | '…' => out.push(c),
            c if c.is_ascii() => out.push(c),
            c if is_cjk(c) => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn strip_cjk_noise(text: &str) -> String {
    let ascii_letters = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let cjk = text.chars().filter(|c| is_cjk(*c)).count();
    if cjk > 0 && ascii_letters >= 4 && ascii_letters > cjk * 3 {
        text.chars().map(|c| if is_cjk(c) { ' ' } else { c }).collect()
    } else {
        text.to_string()
    }
}

fn preserve_case(original: &str, corrected: &str) -> String {
    let first_upper = original.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false);
    let mut chars = corrected.chars();
    match chars.next() {
        Some(c) if first_upper => {
            let mut out = c.to_ascii_uppercase().to_string();
            out.push_str(chars.as_str());
            out
        }
        Some(_) => corrected.to_string(),
        None => String::new(),
    }
}

fn normalize_known_case(original: &str, lowered: &str) -> String {
    let all_upper = original.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 2
        && original.chars().filter(|c| c.is_ascii_alphabetic()).all(|c| c.is_ascii_uppercase());
    let title = {
        let mut chars = original.chars();
        match (chars.next(), chars.next()) {
            (Some(first), Some(second)) => first.is_ascii_uppercase() && second.is_ascii_lowercase(),
            _ => false,
        }
    };
    if all_upper || title {
        original.to_string()
    } else {
        preserve_case(original, lowered)
    }
}

fn confusion_variants(lowered: &str) -> Vec<String> {
    let chars: Vec<char> = lowered.chars().collect();
    let mut options: Vec<Vec<char>> = Vec::with_capacity(chars.len());
    let mut ambiguous = 0usize;
    for &c in &chars {
        let opts: Vec<char> = match c {
            'l' => vec!['l', 'i'],
            'i' => vec!['i', 'l'],
            '1' => vec!['l', 'i'],
            '0' => vec!['o'],
            '5' => vec!['s'],
            '8' => vec!['b'],
            '6' => vec!['g'],
            _ => vec![c],
        };
        if opts.len() > 1 {
            ambiguous += 1;
        }
        options.push(opts);
    }
    if ambiguous == 0 || ambiguous > 8 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut current = String::with_capacity(chars.len());
    fn rec(idx: usize, options: &[Vec<char>], current: &mut String, out: &mut Vec<String>, limit: usize) {
        if out.len() >= limit {
            return;
        }
        if idx == options.len() {
            out.push(current.clone());
            return;
        }
        for &c in &options[idx] {
            current.push(c);
            rec(idx + 1, options, current, out, limit);
            current.pop();
        }
    }
    rec(0, &options, &mut current, &mut out, 64);
    out
}

fn edit_distance(a: &str, b: &str, max: usize) -> Option<usize> {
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

fn priority_rank(word: &str) -> usize {
    PRIORITY_WORDS.iter().position(|&w| w == word).unwrap_or(usize::MAX)
}

fn fuzzy_correct(candidate: &str) -> Option<String> {
    if candidate.len() < 4 || candidate.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let max = if candidate.len() >= 8 { 2 } else { 1 };
    let first = candidate.chars().next()?;
    let mut best: Option<(usize, usize, usize, usize, String)> = None;
    for word in dict::known_words() {
        if word.len() < 3 || word.len().abs_diff(candidate.len()) > max {
            continue;
        }
        let Some(d) = edit_distance(candidate, word, max) else {
            continue;
        };
        if d == 0 {
            continue;
        }
        let same_first = if word.chars().next() == Some(first) { 0 } else { 1 };
        let same_len = if word.len() == candidate.len() { 0 } else { 1 };
        let rank = priority_rank(word);
        let key = (d, same_first, same_len, rank);
        if best.as_ref().map(|b| key < (b.0, b.1, b.2, b.3)).unwrap_or(true) {
            best = Some((key.0, key.1, key.2, key.3, word.clone()));
        }
    }
    let (d, same_first, same_len, rank, word) = best?;
    if d == 1 && same_first == 1 && same_len == 1 && rank == usize::MAX {
        return None;
    }
    Some(word)
}

fn split_compound(lowered: &str) -> Option<String> {
    if lowered.len() < 6 || lowered.chars().any(|c| !c.is_ascii_alphabetic()) {
        return None;
    }
    for split in 3..=lowered.len().saturating_sub(3) {
        let left = &lowered[..split];
        let right = &lowered[split..];
        if dict::is_known_word(left) && dict::is_known_word(right) {
            return Some(format!("{left} {right}"));
        }
    }
    None
}

fn special_fix(lowered: &str) -> Option<&'static str> {
    match lowered {
        "0py" | "capv" | "capl" => Some("capy"),
        "ooks" => Some("looks"),
        "brows" => Some("browser"),
        "prevtew" | "prevjew" | "prevlew" => Some("preview"),
        _ => None,
    }
}

fn correct_word(core: &str, allow_fuzzy: bool) -> Option<String> {
    if core.is_empty() {
        return None;
    }
    if core.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if core.contains('-') {
        let parts: Vec<&str> = core.split('-').collect();
        if parts.len() > 1 && parts.iter().all(|p| !p.is_empty()) {
            let mut out = Vec::new();
            let mut changed = false;
            for part in parts {
                if let Some(c) = correct_word(part, allow_fuzzy) {
                    if c.to_lowercase() != part.to_lowercase() {
                        changed = true;
                    }
                    out.push(c);
                } else {
                    out.push(part.to_string());
                }
            }
            if changed {
                return Some(out.join("-"));
            }
        }
        return None;
    }
    if !core.chars().all(|c| c.is_ascii_alphanumeric() || c == '\'' || c == '’') {
        return None;
    }
    let lowered = core.to_lowercase().replace('’', "'");
    if dict::is_known_word(&lowered) {
        return Some(normalize_known_case(core, &lowered));
    }
    if let Some(fixed) = special_fix(&lowered) {
        return Some(preserve_case(core, fixed));
    }
    let has_digit = lowered.chars().any(|c| c.is_ascii_digit());
    if has_digit && lowered.chars().any(|c| !matches!(c, '0' | '1' | '5' | '8' | '6')) {
        return None;
    }
    for variant in confusion_variants(&lowered) {
        if dict::is_known_word(&variant) {
            return Some(preserve_case(core, &variant));
        }
    }
    let digit_fixed: String = lowered
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' => 'l',
            '5' => 's',
            '8' => 'b',
            '6' => 'g',
            _ => c,
        })
        .collect();
    if digit_fixed != lowered && dict::is_known_word(&digit_fixed) {
        return Some(preserve_case(core, &digit_fixed));
    }
    if !allow_fuzzy {
        return None;
    }
    if let Some(fixed) = fuzzy_correct(&digit_fixed) {
        return Some(preserve_case(core, &fixed));
    }
    if let Some(split) = split_compound(&lowered) {
        return Some(preserve_case(core, &split));
    }
    None
}

fn correct_core(core: &str) -> Option<String> {
    correct_word(core, true)
}

fn correct_core_exact(core: &str) -> Option<String> {
    correct_word(core, false)
}

struct Token {
    prefix: String,
    core: String,
    suffix: String,
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    for raw in text.split_whitespace() {
        let chars: Vec<char> = raw.chars().collect();
        let mut start = 0;
        while start < chars.len() && !is_core_char(chars[start]) {
            start += 1;
        }
        let mut end = chars.len();
        while end > start && !is_core_char(chars[end - 1]) {
            end -= 1;
        }
        if start == end {
            let standalone = matches!(raw, "@" | "/" | "&" | "•" | "·" | "—" | "–" | "…" | "...");
            if standalone || tokens.is_empty() {
                tokens.push(Token { prefix: raw.to_string(), core: String::new(), suffix: String::new() });
            } else if let Some(prev) = tokens.last_mut() {
                prev.suffix.push_str(raw);
            }
        } else {
            let core: String = chars[start..end].iter().collect();
            if core.chars().all(|c| c == '\'' || c == '’') {
                if let Some(prev) = tokens.last_mut() {
                    prev.suffix.push_str(raw);
                } else {
                    tokens.push(Token { prefix: raw.to_string(), core: String::new(), suffix: String::new() });
                }
            } else {
                tokens.push(Token {
                    prefix: chars[..start].iter().collect(),
                    core,
                    suffix: chars[end..].iter().collect(),
                });
            }
        }
    }
    tokens
}

pub fn fix_line(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = strip_cjk_noise(trimmed);
    if stripped.chars().any(is_cjk) {
        return trimmed.to_string();
    }
    let normalized = normalize_punct(&stripped);
    let mut tokens = tokenize(&normalized);
    if tokens.is_empty() {
        return trimmed.to_string();
    }
    while let Some(first) = tokens.first() {
        if first.core.is_empty() && !first.prefix.contains('•') && !first.prefix.contains('·') {
            tokens.remove(0);
        } else {
            break;
        }
    }
    if tokens.is_empty() {
        return trimmed.to_string();
    }
    let mut merged: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut idx = 0usize;
    while idx < tokens.len() {
        if idx + 1 < tokens.len()
            && tokens[idx].suffix == "."
            && !tokens[idx].core.is_empty()
            && tokens[idx].core.chars().last().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
            && !tokens[idx + 1].core.is_empty()
            && {
                let next = &tokens[idx + 1].core;
                next.chars().all(|c| c.is_ascii_digit())
                    || (next.len() >= 2
                        && next[..next.len() - 1].chars().all(|c| c.is_ascii_digit())
                        && matches!(next.as_bytes()[next.len() - 1], b'M' | b'm'))
            }
            && tokens[idx + 1].prefix.is_empty()
        {
            let mut combined = tokens[idx].core.clone();
            combined.push('.');
            combined.push_str(&tokens[idx + 1].core);
            merged.push(Token {
                prefix: tokens[idx].prefix.clone(),
                core: combined,
                suffix: tokens[idx + 1].suffix.clone(),
            });
            idx += 2;
        } else {
            merged.push(Token {
                prefix: tokens[idx].prefix.clone(),
                core: tokens[idx].core.clone(),
                suffix: tokens[idx].suffix.clone(),
            });
            idx += 1;
        }
    }
    let tokens = merged;
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i].core.is_empty() {
            out.push(format!("{}{}", tokens[i].prefix, tokens[i].suffix));
            i += 1;
            continue;
        }
        let max_len = (tokens.len() - i).min(4);
        let mut chosen: Option<(usize, String)> = None;
        for len in (1..=max_len).rev() {
            let mut joined = String::new();
            let mut ok = true;
            for j in i..i + len {
                if j > i && !tokens[j].prefix.is_empty() {
                    ok = false;
                    break;
                }
                if j + 1 < i + len && !tokens[j].suffix.is_empty() {
                    ok = false;
                    break;
                }
                joined.push_str(&tokens[j].core);
            }
            if !ok {
                continue;
            }
            let corrected = if len == 1 {
                correct_core(&joined)
            } else {
                correct_core_exact(&joined)
            };
            if let Some(corrected) = corrected {
                chosen = Some((len, corrected));
                break;
            }
        }
        match chosen {
            Some((len, corrected)) => {
                let last = i + len - 1;
                out.push(format!("{}{}{}", tokens[i].prefix, corrected, tokens[last].suffix));
                i += len;
            }
            None => {
                out.push(format!("{}{}{}", tokens[i].prefix, tokens[i].core, tokens[i].suffix));
                i += 1;
            }
        }
    }
    let joined = out.join(" ");
    let joined = joined
        .replace("Tooltip 0:", "Tooltip:")
        .replace("tooltip 0:", "tooltip:");
    dict::normalize_whitespace(&joined)
}
