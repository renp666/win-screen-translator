---
name: ocr-smoke-test
description: 启动 win-screen-translator exe，验证浮层、OCR、翻译、缓存（页面缓存/弹层缓存）和日志行为的冒烟测试步骤。改动捕获、OCR、浮层、缓存或 UIA 后使用。
---

# win-screen-translator OCR / 浮层冒烟测试

用于在 Windows 本机验证 `dist\win-screen-translator.exe`（或 `target\release\win-screen-translator.exe`）的端到端行为。测试前关闭或退出旧的 `win-screen-translator.exe` 实例，避免多实例干扰。

## 1. 环境检查

- 系统：Windows 10 1809+ / Windows 11 x64。
- OCR 语言包：至少安装 `zh-Hans-CN` 或 `en-US`（推荐 `en-US`，识别英文更准）。
- 准备一个英文界面窗口作为目标：Capy 桌面端、Edge/Chrome 英文页面，或任意英文 Win32 窗口。
- 日志文件：`%LOCALAPPDATA%\win-screen-translator\overlay.log`（启动、耗时、错误；不记录 OCR 全文）。
- 本地数据目录：`%LOCALAPPDATA%\win-screen-translator\`（`config.json`、`state.json`、`cache.json`、`overlay.log`、`hint_shown`）。

## 2. 启动与基础检查

```powershell
Start-Process "D:\work\02toolsMy\win-screen-translator\dist\win-screen-translator.exe"
tasklist | findstr /i win-screen-translator
```

- 首次启动会弹出一次使用说明，点「确定」即可（删除 `%LOCALAPPDATA%\win-screen-translator\hint_shown` 可再次触发）。
- 托盘区出现图标，屏幕右下角出现常驻浮窗按钮「自动翻译 关」。
- 日志出现启动行：

```powershell
Select-String -Path "$env:LOCALAPPDATA\win-screen-translator\overlay.log" -Pattern "win-screen-translator .* starting" | Select-Object -Last 3
```

预期类似 `win-screen-translator 0.2.12 starting (dict entries: 2434)`，并记录 OCR 语言选择结果（`ocr_language="auto"` 优先 `en-US`，否则 `zh-Hans-CN`）。

## 3. 手动翻译与浮层

1. 激活英文目标窗口（点击窗口标题栏或任务栏）。
2. 按翻译热键（默认 `Alt+Shift+T`）或左键单击托盘图标。
3. 预期：英文界面文字被中文译文块覆盖，浮层透明、置顶、鼠标点击穿透，不抢焦点。
4. 日志出现捕获/OCR/翻译记录：

```powershell
Get-Content "$env:LOCALAPPDATA\win-screen-translator\overlay.log" -Tail 40
```

关注行：`capture WxH (PrintWindow) in N ms, OCR N lines in N ms`、`translated X of Y OCR lines, N patches, total N ms`、`overlay shown with N patches`。如果出现 `BitBlt` 回退，说明 `PrintWindow` 对该窗口失败，属预期回退路径。

## 4. 自动翻译与缓存

1. 点击浮窗按钮开启自动翻译（按钮变为「自动翻译 开」）。
2. 切换前台窗口或页面内容，确认自动重新翻译；切换窗口/最小化时浮层在 200 ms 内隐藏。
3. 切回已翻译过的页面，或鼠标悬停 tooltip 后移开：日志应出现 `frame cache: stored (N entries)` / `auto: cache hit ...; overlay reused`，不重复 OCR。
4. 打开右键菜单/子菜单，移走再移回同一菜单：日志应出现 `popup cache: stored (N entries)` 与 `auto: popup cache hit (N patches, M popup patches); overlay reused`，第二次直接显示中文，不闪回英文。
5. 打开不同子菜单：应缓存 miss 并重新翻译，不串用旧菜单译文。
6. 右键按钮或托盘图标 →「清理缓存」：`cache.json` 被清空，下一次翻译重新 OCR。

## 5. 调试产物（可选，注意隐私）

```powershell
$env:SCREEN_ZH_OVERLAY_DEBUG_DIR = "C:\Users\25383\.capy\work\wst-debug"
Start-Process "D:\work\02toolsMy\win-screen-translator\dist\win-screen-translator.exe"
```

- 输出 `capture.bmp`、`ocr.json`、`fixed.json`、`overlay.json`，用于核对捕获画面、OCR 原文、修复结果和浮层补丁。
- 这些文件包含屏幕截图和 OCR 原文，**含隐私内容**，排障后立即删除，不要提交到仓库。
- 离线/词典测试：设置 `SCREEN_ZH_MT=0` 可完全禁用在线机翻，只验证内置词典、自定义词典和正则。

## 6. 退出与清理

- 托盘/按钮右键 →「退出」，或按退出热键（默认 `Alt+Shift+X`）。
- 如果开启了「随目标应用启动」，后台 `--watch` 守护进程会保留；需要彻底退出时先在右键菜单取消「随目标应用启动」，或在任务管理器结束 `win-screen-translator.exe`。
- 删除调试目录和临时截图；确认 `git status` 没有把日志、截图或 `%LOCALAPPDATA%` 文件带进仓库。

## 7. 参考

- 界面效果截图：`docs/screenshot-capy.png`、`docs/screenshot-browser.png`、`docs/screenshot-tooltip.png`。
- 配置项与环境变量说明见 `README.md` 的「配置与环境变量」。
- 已知限制（OCR 准确率、弹窗捕获范围、UIA 依赖等）见 `README.md` 的「已知限制」。
