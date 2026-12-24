# Windows Screen Translator (win-screen-translator)

**Windows screen translator / OCR overlay** — real-time English-to-Chinese translation overlay for browsers, the Capy desktop app, and any foreground Windows app. No browser extension, no injection, no restart, single exe.

[中文说明](README.md)

## Features

- **OCR + dictionary + machine translation**: Windows built-in WinRT OCR, ~2,400 built-in UI terms, custom dictionary, regex rules, and Google/MyMemory fallback.
- **Transparent overlay**: always-on-top, click-through, borderless overlay; sampled background/foreground colors and typography matched to the original UI. Translation results are validated against the current frame before display, and stale overlays are hidden immediately on content changes to avoid Chinese/English overlap.
- **Auto translation**: floating toggle button, tray menu, hotkeys, and automatic re-translation when the foreground window or page changes.
- **Follow target apps**: Capy, Chrome, Edge, Firefox, Brave, Opera, Vivaldi, Arc, Quark, or any custom exe.
- **Skip input fields**: UI Automation excludes Edit controls from OCR and fingerprinting.
- **AI output excluded by default**: Capy/ChatGPT/Claude chat output is skipped while sidebars, buttons, and settings pages are translated; the AI-region cache is invalidated on window title changes so switching from chat to settings immediately translates the right-hand settings content. Cached overlays are always re-rendered on cache hits, preventing stale Chinese/English overlap when switching pages.
- **Scroll anti-ghosting**: compares the frame while scrolling and hides the stale overlay only when content actually changes; wheel input at the top/bottom or without content change keeps the overlay visible instead of flickering between Chinese and English. Waits ~800 ms after the wheel stops and ~300 ms of stable frames before retranslating once.
- **Result cache & clear menu**: in-memory frame cache (up to 24 entries, 300 s TTL, LRU) keyed by target window, client rect, title, and structure fingerprint. Hover tooltips and switching back to the same page reuse the cached overlay without OCR/translation; real content updates, title changes, and new scroll positions still retranslate. The tray/button menu adds **Clear cache** to clear both the frame cache and `cache.json`.
- **Code/editor/terminal filtering**: GitHub repository file directory (including latest commit header), file tree, code viewer/code blocks, editors, terminals, logs/JSON/diff viewers are excluded from translation.
- **Web typography matching**: browser text uses regular weight (400), row-median word-height font sizing, and sampled foreground colors.
- **Single exe**: Rust + Win32 + Windows OCR; no background service.

## Download

- [Releases](https://github.com/renp666/win-screen-translator/releases)
- [dist/win-screen-translator.exe](dist/win-screen-translator.exe) (Windows 10 1809+ / Windows 11 x64)

## Configuration

Config file: `%LOCALAPPDATA%\win-screen-translator\config.json`

- `hotkey`: default `Alt+Shift+T` (translate/hide)
- `quit_hotkey`: default `Alt+Shift+X`
- `translate_ai_output`: default `false`
- `browser_apps`: browser process list for web typography matching
- `web_match_style`: default `true`
- `filter_code_regions`: default `true`
- **Clear cache**: right-click the floating button or tray icon and choose 清理缓存 to clear the frame cache and translation cache.

## Keywords

Windows screen translator, screen translation, screen translator app, OCR overlay, OCR translation, real-time translation, English to Chinese, browser translation, web page translator, desktop translator, transparent overlay, click-through overlay, Capy translation, Capy Chinese, AI output translation, GitHub code region filter, Rust, Win32, Windows OCR, Windows 10, Windows 11.
