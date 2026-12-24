# AGENTS.md

本文件面向在本仓库工作的 AI 编码代理与贡献者，说明项目结构、常用命令、发布流程、代码约定和硬约束。

## 项目简介

`win-screen-translator` 是一个 Windows 系统级屏幕翻译工具：对当前前台窗口做截图捕获（`PrintWindow`，失败时回退 `BitBlt`），用 Windows 自带 WinRT OCR（`Windows.Media.Ocr`）识别英文文字，经内置词典、自定义词典、OCR 修复、正则规则和在线机翻（Google / MyMemory）翻译成中文，再用一个透明、置顶、点击穿透的 Win32 分层浮层（`UpdateLayeredWindow`）覆盖在原文字上方。

- 技术栈：Rust（edition 2021）+ `windows` / `windows-core` crate（Win32 + WinRT）+ UI Automation。
- 单 exe、无常驻服务、不注入目标进程、不读取目标进程内存或凭据。
- 主要模块：
  - `src/main.rs`：消息循环、自动翻译状态机、浮层/缓存调度、托盘与热键。
  - `src/capture.rs`：窗口捕获（`PrintWindow` / `BitBlt`）、同进程弹窗合成。
  - `src/ocr.rs`、`src/ocrfix.rs`：WinRT OCR 与 OCR 文本修复。
  - `src/dict.rs`、`src/translate.rs`：内置词典（`data/dict.json`，`include_str!` 编译进 exe）、正则、在线机翻与 `cache.json`。
  - `src/frame_cache.rs`：内存帧缓存（页面缓存 + 弹层缓存，TTL/LRU）。
  - `src/overlay.rs`、`src/button.rs`、`src/tray.rs`：浮层、浮窗按钮、托盘。
  - `src/uia.rs`：UI Automation（输入框、AI 输出、代码区域、弹层区域、StructureChanged 事件）。
  - `src/auto.rs`、`src/scroll.rs`、`src/pipeline.rs`：自动翻译触发、滚动防重影、翻译流水线。
  - `src/config.rs`、`src/autostart.rs`、`src/watchdog.rs`、`src/capy.rs`、`src/util.rs`：配置、开机启动、守护进程、进程识别、工具函数。
- 用户文档：`README.md`（中文，主文档）、`README.en.md`（英文摘要）。

## 构建 / 测试 / 检查

要求：Windows 10 1809+ x64、Rust stable。仓库自带 `Cargo.lock`、`data/dict.json` 和 `.cargo/config.toml`（rsproxy 镜像）。

```powershell
cargo build            # 调试构建
cargo test             # 单元测试（frame_cache 等）
cargo clippy --all-targets
cargo build --release  # 产物：target\release\win-screen-translator.exe
```

本机（`x86_64-pc-windows-gnu` 工具链）构建前需要把 GNU `self-contained` 目录加入 `PATH`（提供 `as.exe` / `dlltool.exe`），否则链接阶段报 `dlltool.exe: program not found`：

```powershell
$self = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$self;$env:USERPROFILE\.cargo\bin;$env:PATH"
```

CI（`.github/workflows/ci.yml`）在 `windows-latest` 上运行 `cargo check`、`cargo test`、`cargo clippy --all-targets`、`cargo build --release`。

## 发布流程

发布由维护者手动执行，完整步骤见仓库技能 `.agents/skills/build-release/SKILL.md`，概要：

1. 更新 `Cargo.toml` 版本号（`X.Y.Z`，按递增规则）和 `README.md` 的升级亮点。
2. `cargo build --release`，把 `target\release\win-screen-translator.exe` 复制到 `dist\win-screen-translator.exe`。
3. 计算 `sha256sum dist/win-screen-translator.exe`，记录摘要。
4. 提交源码、`Cargo.toml`、`Cargo.lock`、`README.md` 和 `dist/win-screen-translator.exe`，推送到 `main`。
5. 打 tag `vX.Y.Z` 并推送。
6. 创建 GitHub Release `vX.Y.Z`，上传附件 `win-screen-translator.exe`（与 `dist/` 中文件一致）。
7. 通过 GitHub API 核对 Release 资产的 `digest` 与本地 `sha256` 一致。

## 代码约定

- 用户文档（`README.md`、`README.en.md`）以中文为主；新增功能同步更新 `README.md` 的升级亮点和配置说明。
- 代码注释沿用现有风格：简短中文注释说明意图/约束，标识符、日志和错误信息保持英文。
- 日志写入 `%LOCALAPPDATA%\win-screen-translator\overlay.log`，不记录 OCR 全文；新增日志沿用现有前缀（如 `auto:`、`frame cache:`、`popup cache:`）。
- 配置字段只增不删；旧字段名（`follow_capy`、`CAPY_ZH_*` 环境变量等）保持兼容。
- 新增依赖需谨慎：保持单 exe、不引入运行时 DLL 或后台服务。
- 修改 `data/dict.json` 后必须重新 `cargo build`（通过 `include_str!` 编译进 exe）；词典由 `node scripts/build-dict.mjs` 生成。

## 硬约束

- **不注入目标应用**：不写 DLL、不 hook、不修改目标进程；只通过窗口捕获（`PrintWindow` / `BitBlt`）和 UI Automation 读取界面。
- **不读取目标进程内存或凭据**：不调用 `ReadProcessMemory`、不读取浏览器/应用数据或登录凭据。
- **平台**：Windows 10 1809（build 17763）及以上 x64；不支持 Windows 7/8、macOS、Linux、ARM64、32 位 x86。
- **单 exe**：发布产物只有一个 `win-screen-translator.exe`，不依赖额外 DLL、安装器或后台服务。
- **隐私**：OCR、词典、正则在本机完成；只有在线机翻会把未命中词典的英文文本发送给 Google Translate / MyMemory 公开接口；`SCREEN_ZH_OVERLAY_DEBUG_DIR` 输出的截图和 OCR 原文含隐私，不得提交到仓库。
- **不提交**：`target/`、`.scratch/`、`*.tmp`、`*.log`、调试截图、`%LOCALAPPDATA%` 下的用户配置/缓存。

## Reviews

审查本仓库 PR 时，重点关注以下问题；符合现有模式的 Win32 `unsafe` 调用（如 `CreateCompatibleDC` / `CreateDIBSection` / `SelectObject` / `DeleteObject` / `ReleaseDC` 成对使用）不要标记。

- **Win32 句柄 / GDI 对象泄漏**：新增或修改的 `CreateCompatibleDC`、`CreateDIBSection`、`CreateFontW`、`CreateSolidBrush`、`CreatePen`、`CreateWindowExW`、`OpenProcess`、`CreateToolhelp32Snapshot` 等必须在所有返回路径（包括 `?` 提前返回）释放；`SelectObject` 后要恢复旧对象再 `DeleteObject`；`ReleaseDC` / `DeleteDC` / `CloseHandle` / `DestroyWindow` 成对出现。
- **overlay / OCR 线程安全**：跨线程共享状态必须通过 `Arc<Mutex<...>>`、原子类型或消息投递；不得在非 UI 线程直接操作窗口/GDI 对象；UIA 监听线程（STA）与主线程之间只通过原子标志/`PostMessage` 通信；锁内不要执行 OCR、网络请求或阻塞等待，避免死锁和卡顿。
- **缓存无界增长**：`FrameCache`（24 条 / TTL 300s）、`PopupCache`（32 条 / TTL 300s）、`cache.json`、UIA 区域缓存（`AI_CACHE` / `SPECIAL_CACHE`）必须有容量上限或过期清理；新增缓存 key 要包含目标窗口、矩形、标题和结构指纹，避免跨窗口/跨页面串用。
- **浮层路径 panic**：消息循环、窗口过程、浮层绘制、OCR/翻译回调路径不得 `unwrap()` / `expect()` / 越界索引 / 除零；可能失败的操作返回 `Result` 或记录日志后跳过；`unsafe` 块内不得依赖未校验的指针/长度。
- **不破坏现有行为**：弹层缓存命中时保留当前页面译文、只替换弹层补丁；弹层关闭/切换时清理旧补丁；滚动、悬停、AI 输出流式更新不应触发重翻或闪回英文。
- **隐私与合规**：不得新增向外部服务发送屏幕内容/OCR 全文/凭据的代码；在线机翻只发送待翻译文本，且可被 `SCREEN_ZH_MT=0` / `mt_provider="off"` 关闭。
- **兼容性**：配置字段、环境变量旧名（`CAPY_ZH_*`）、旧数据目录迁移逻辑保持兼容；不要破坏 `follow_capy` 等旧字段。
