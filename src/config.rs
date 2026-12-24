use crate::util;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};

fn default_true() -> bool {
    true
}

fn default_font_extra_px() -> i32 {
    4
}

fn default_button_font_px() -> i32 {
    19
}

fn default_follow_capy() -> bool {
    true
}

fn default_follow_apps() -> Vec<String> {
    [
        "Capy.exe",
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "brave.exe",
        "opera.exe",
        "vivaldi.exe",
        "arc.exe",
        "quark.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn default_ocr_language() -> String {
    "auto".to_string()
}

fn default_mt_provider() -> String {
    "auto".to_string()
}

fn default_browser_apps() -> Vec<String> {
    [
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "brave.exe",
        "opera.exe",
        "vivaldi.exe",
        "arc.exe",
        "iexplore.exe",
        "quark.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn default_ai_apps() -> Vec<String> {
    [
        "Capy.exe",
        "ChatGPT.exe",
        "Claude.exe",
        "Doubao.exe",
        "Chatbox.exe",
        "Cherry Studio.exe",
        "Copilot.exe",
        "Perplexity.exe",
        "Gemini.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub hotkey: String,
    pub quit_hotkey: String,
    #[serde(default = "default_true")]
    pub translate_sentences: bool,
    #[serde(default)]
    pub mt_email: String,
    #[serde(default = "default_font_extra_px")]
    pub font_extra_px: i32,
    #[serde(default = "default_button_font_px")]
    pub button_font_px: i32,
    #[serde(default = "default_follow_capy")]
    pub follow_capy: bool,
    #[serde(default = "default_follow_apps")]
    pub follow_apps: Vec<String>,
    #[serde(default)]
    pub exclude_apps: Vec<String>,
    #[serde(default = "default_ocr_language")]
    pub ocr_language: String,
    #[serde(default = "default_mt_provider")]
    pub mt_provider: String,
    #[serde(default = "default_true")]
    pub show_button: bool,
    #[serde(default)]
    pub translate_ai_output: bool,
    #[serde(default = "default_ai_apps")]
    pub ai_apps: Vec<String>,
    #[serde(default = "default_browser_apps")]
    pub browser_apps: Vec<String>,
    #[serde(default = "default_true")]
    pub web_match_style: bool,
    #[serde(default = "default_true")]
    pub filter_code_regions: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Shift+T".to_string(),
            quit_hotkey: "Alt+Shift+X".to_string(),
            translate_sentences: true,
            mt_email: String::new(),
            font_extra_px: default_font_extra_px(),
            button_font_px: default_button_font_px(),
            follow_capy: default_follow_capy(),
            follow_apps: default_follow_apps(),
            exclude_apps: Vec::new(),
            ocr_language: default_ocr_language(),
            mt_provider: default_mt_provider(),
            show_button: true,
            translate_ai_output: false,
            ai_apps: default_ai_apps(),
            browser_apps: default_browser_apps(),
            web_match_style: true,
            filter_code_regions: true,
        }
    }
}

pub fn config_path() -> PathBuf {
    util::app_data_dir().join("config.json")
}

pub fn load_config() -> Config {
    let path = config_path();
    if !path.exists() {
        let def = Config::default();
        if let Ok(text) = serde_json::to_string_pretty(&def) {
            let _ = fs::write(&path, text);
        }
        return def;
    }
    match fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Config>(&text).ok())
    {
        Some(cfg) => cfg,
        None => {
            util::log_line("config.json is invalid; falling back to defaults");
            Config::default()
        }
    }
}

pub fn save_config(cfg: &Config) {
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), text);
    }
}

pub fn set_follow_capy(on: bool) {
    let mut cfg = load_config();
    cfg.follow_capy = on;
    save_config(&cfg);
}

pub fn set_show_button(on: bool) {
    let mut cfg = load_config();
    cfg.show_button = on;
    save_config(&cfg);
}

pub fn set_translate_ai_output(on: bool) {
    let mut cfg = load_config();
    cfg.translate_ai_output = on;
    save_config(&cfg);
}

pub fn toggle_specs(cfg: &Config) -> Vec<String> {
    cfg.hotkey
        .split([',', '|'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn parse_hotkey(spec: &str) -> Result<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = 0u32;
    let mut vk: Option<u32> = None;
    for part in spec.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "alt" => mods |= MOD_ALT.0,
            "ctrl" | "control" => mods |= MOD_CONTROL.0,
            "shift" => mods |= MOD_SHIFT.0,
            "win" | "windows" | "super" | "meta" => mods |= MOD_WIN.0,
            other => {
                vk = Some(vk_from_name(other).ok_or_else(|| anyhow!("不支持的按键: {part}"))?);
            }
        }
    }
    let vk = vk.ok_or_else(|| anyhow!("缺少主按键: {spec}"))?;
    Ok((HOT_KEY_MODIFIERS(mods | MOD_NOREPEAT.0), vk))
}

fn vk_from_name(name: &str) -> Option<u32> {
    if name.len() == 1 {
        let c = name.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() {
            return Some(c as u32);
        }
    }
    Some(match name {
        "space" => 0x20,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "minus" | "-" => 0xBD,
        "equal" | "=" => 0xBB,
        "bracketleft" | "[" => 0xDB,
        "bracketright" | "]" => 0xDD,
        "backslash" | "\\" => 0xDC,
        "semicolon" | ";" => 0xBA,
        "quote" | "'" => 0xDE,
        "comma" | "," => 0xBC,
        "period" | "." => 0xBE,
        "slash" | "/" => 0xBF,
        "backquote" | "`" => 0xC0,
        other => {
            if let Some(rest) = other.strip_prefix('f') {
                if let Ok(n) = rest.parse::<u32>() {
                    if (1..=24).contains(&n) {
                        return Some(0x70 + (n - 1));
                    }
                }
            }
            return None;
        }
    })
}
