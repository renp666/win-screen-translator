# Windows 屏幕翻译（win-screen-translator）

**English**: Windows screen translator / OCR overlay — real-time English-to-Chinese translation overlay for browsers, Capy desktop app, and any foreground Windows app. No browser extension, no injection, single exe. See [README.en.md](README.en.md).

**搜索关键词 / Search keywords**：Windows 屏幕翻译、屏幕翻译、屏幕取词翻译、OCR 翻译、桌面翻译、浏览器翻译、网页翻译、实时翻译、悬浮翻译、透明浮层、点击穿透、Capy 中文、Capy 汉化、Capy 翻译、AI 回复不翻译、GitHub 代码目录不翻译、Windows screen translator、OCR overlay、real-time translation、browser translation、desktop translator、Win32、Rust、English to Chinese。

Windows 系统级“外挂翻译”小工具：对当前前台窗口（浏览器、Capy 桌面客户端、Electron 应用、Win32/UWP 桌面应用等）的窗口画面做 OCR，把识别出的英文界面文字、说明文字、按钮、菜单和悬浮提示实时翻译成中文，并用一个**透明、置顶、鼠标点击穿透、无边框**的浮层覆盖在原文字上方，译文样式尽量与原 UI 融合。

- 不修改、不注入、不重启目标应用，不读取目标应用的进程内存或登录凭据。
- 因此不受目标应用更新、页面布局变化影响，也不需要浏览器扩展。
- 使用 Rust + Win32 + Windows 自带 WinRT OCR，单个 exe，无常驻后台服务。
- 提供**常驻浮窗按钮**：点击开启“自动翻译”后，切换窗口或页面内容变化会自动重新翻译，无需每次按快捷键。
- **随目标应用启动**：默认跟随 Capy 和常见浏览器（Chrome / Edge / Firefox / Brave / Opera / Vivaldi / Arc / Quark），登录后由轻量守护进程等待目标应用；检测到目标应用启动时自动拉起/激活浮层并恢复自动翻译，目标应用退出时隐藏浮层和按钮并继续等待。可在托盘/按钮右键菜单中勾选或取消「随目标应用启动」，也可以在配置里自定义要跟随的 exe 列表。
- 支持翻译**说明文字/长句**（在线机翻兜底）和**鼠标悬浮 tooltip / 弹出菜单**（`PrintWindow` + 同进程弹窗合成捕获）。
- **输入框不翻译**：通过 UI Automation 找出目标窗口中的 Edit 输入控件，跳过其区域内的 OCR 文本，并把输入框区域从自动翻译指纹中排除；在输入框里打字不会触发重翻，也不会被译文浮层遮挡。
- **AI 回复内容默认不翻译**：对 Capy、ChatGPT、Claude 等 AI 应用，默认跳过会话/思考输出区域（设置页会识别并正常翻译右侧主设置区，仍翻译侧栏、按钮、设置等界面文案）；可在托盘/按钮右键菜单勾选「翻译 AI 回复内容」或配置 `translate_ai_output=true` 开启。
- **滚动优化**：鼠标滚轮滚动或页面大幅变化时立即隐藏旧译文浮层，等待滚动停止并画面稳定后再重新翻译；滚动期间丢弃过期结果，避免重影和频繁重翻。
- **翻译结果缓存与清理**：自动翻译会按「目标窗口 + 客户区位置/尺寸 + 窗口标题 + 画面结构指纹」缓存已翻译结果（内存中最多 24 条、TTL 300 秒、LRU 淘汰）。鼠标移动、悬浮 tooltip 出现/消失、切回同一页面或滚回已翻译过的位置时直接复用缓存浮层，不再重复 OCR/翻译；页面文字或内容真正变化、窗口标题变化、滚动到新位置时仍会正常重新翻译。托盘/按钮右键菜单新增「清理缓存」，可同时清空画面缓存和 `cache.json` 翻译缓存。
- **代码/编辑器/终端等区域不翻译**：通过 UI Automation 识别 GitHub 仓库文件目录表（含最新提交标题行）、文件树、代码查看器/代码块、编辑器、终端、日志/JSON/diff 等区域，跳过 OCR 翻译并从自动翻译指纹中排除；GitHub 仓库页的代码目录和文件页的代码内容保持原文，页面导航、按钮、About 等界面文案仍会翻译。可在配置中用 `filter_code_regions=false` 关闭。
- **网页译文样式贴合原文**：对浏览器窗口（`browser_apps`，默认 Chrome / Edge / Firefox / Brave / Opera / Vivaldi / Arc / IE / Quark），译文默认按 OCR 词高（同一水平行取中位数）约 0.78 倍计算字号（不再额外加 `font_extra_px`），使用常规字重（400）而非半粗，前景色仍从原文像素采样，尽量贴近网页原字体大小和颜色；桌面应用保持原有半粗和 `font_extra_px` 逻辑。可用 `web_match_style=false` 关闭。
- **0.2.0 起更名为 `win-screen-translator`**（原名 `capy-zh-overlay`）：仓库、exe、数据目录、启动项、互斥量同步迁移；旧版配置/缓存/状态会自动迁移，旧启动项会被清理。

## 界面截图

以下均为实际运行效果，不是只截插件本身：

![Capy 设置页翻译效果（截图由用户提供）：侧栏设置项显示中文译文，主设置区保留原文](docs/screenshot-capy.png)

![Microsoft Edge 浏览器页面翻译效果：无需浏览器扩展，直接覆盖中文译文，网页译文按原字号/字重/颜色匹配](docs/screenshot-browser.png)

![Tooltip 悬浮翻译](docs/screenshot-tooltip.png)

## 支持的操作系统与运行要求

### 支持

- **Windows 11 x64**（本机实测：Windows 11 Pro 26300，150% DPI，1920×1080）。
- **Windows 10 1809（build 17763）及以上 x64**。Windows OCR（WinRT `Windows.Media.Ocr`）从 Windows 10 1809 开始提供。
- 需要系统安装至少一种 Windows OCR 语言包：
  - `zh-Hans-CN`（简体中文；中文版 Windows 通常已自带，也能识别英文）；
  - `en-US`（英文；对英文界面识别更准，推荐安装）。
  - 程序默认 `ocr_language = "auto"`：优先使用已安装的 `en-US` / `en-GB`，否则使用 `zh-Hans-CN`，再否则使用系统用户配置语言。
  - 安装英文 OCR 语言包（管理员 PowerShell）：

    ```powershell
    Add-WindowsCapability -Online -Name "Language.OCR~~~en-US~0.0.1.0"
    ```

    也可以在「设置 → 时间和语言 → 语言和区域 → English → 语言选项 → 可选功能」中安装「光学字符识别」。
- 说明文字/长句的在线机翻需要网络；离线时仍可使用内置词典、自定义词典、OCR 修复和正则规则。

### 不支持 / 有限制

- **不支持 Windows 7 / 8 / 8.1**：系统没有 WinRT OCR 引擎。
- **不支持 macOS、Linux**。
- **未提供 Windows ARM64 / 32 位 x86 构建**，也未在这些平台测试。
- **DRM / 受保护内容**（部分视频、受保护 PDF、银行/版权窗口）可能捕获为黑屏或空白，无法翻译。
- **以管理员身份运行的目标窗口**：如果本工具没有以管理员身份运行，受 Windows UIPI 限制，可能无法捕获或操作该窗口；需要时请以管理员身份运行本工具。
- **独占全屏游戏 / 反作弊保护窗口**：可能无法捕获或覆盖；无边框窗口/窗口化游戏通常可用。
- **多显示器、混合 DPI**：代码使用 Per-Monitor V2 DPI 感知，但未在所有多屏/混合 DPI 组合上完整测试。
- 仅作用于当前**前台顶层窗口**的客户区及同进程弹窗；不覆盖任务栏、开始菜单、其他显示器上的非前台窗口。

## 0.2.15 升级亮点

1. **滚动重影专项排查与修复**：逐项检查坐标/DPI、滚动条识别边界、补丁留边与裁剪、旧补丁清理与缓存复用、固定栏、页面缩放、滚动停止后的重翻对齐；滚动时译文按滚动位移同步平移，滚出视口自动裁剪，滚动停止后重新翻译对齐。
2. **固定底栏与固定标题栏**：移动区域检测新增固定底栏识别，固定标题栏/底栏上的译文保持不动，不会被滚动内容覆盖或带走；弹层矩形内的译文标记为固定，不随页面滚动。
3. **弹层打开时页面仍可滚动**：去掉弹层打开时跳过滚动跟踪的提前返回，弹层固定显示的同时页面译文继续跟随滚动。
4. **大页面变化/导航立即隐藏旧浮层**：窗口标题变化（导航/切换标签页）时立即隐藏旧浮层；页面颜色或结构变化超过 50% 时也立即隐藏；滚动导致的页面变化通过 `scroll_shifted` 标记避免误隐藏。
5. **页面缩放不触发滚动跟踪**：Ctrl+滚轮缩放页面时忽略滚动跟踪，交给重翻流程重新对齐，避免把缩放误判为滚动位移。
6. **OCR 纠错修复**：模糊纠错只纠正到优先词表，避免把 `bank`、`miles`、`remember`、`nine`、`closes` 等正常单词误改成其他词，提升译文准确性。
7. **版本号**：按递增规则从 0.2.14 升到 0.2.15，未跳到 2.0。

## 0.2.14 升级亮点

1. **滚动条位置跟踪**：优先通过滚动条滑块位置计算滚动位移（按滑块移动量 / 视口比例换算），再用前后帧图像相关性在滑块位移附近做像素级校正；解决网页滚动时译文不动、跳动或大幅错位的问题。
2. **固定区域不参与校正**：用移动区域（排除固定标题栏/侧栏）作为图像相关性区域，减少固定元素对滚动位移估算的干扰。
3. **译文背景留边**：译文补丁背景上下左右各增加 6px 留边，减少滚动时原文边缘露出造成的重影。
4. **版本号**：按递增规则从 0.2.13 升到 0.2.14，未跳到 2.0。

## 0.2.13 升级亮点

1. **滚动时译文跟随页面移动**：鼠标滚轮滚动网页/应用页面时，已翻译的中文浮层按实际滚动位移同步平移，不再停留在原处造成页面错乱；滚轮停止后继续按原有防抖/缓存流程重翻对齐。
2. **滚出视口自动隐藏**：滚动时按移动区域裁剪译文，原文滚出滚动视口（包括被固定标题栏、侧栏遮挡的区域）时对应中文同步不显示；固定标题栏/侧栏上的译文保持不动，不会被滚动内容覆盖或带走。
3. **图像相关性 + UIA 双重跟踪**：优先用前后帧图像相关性（由粗到细匹配）跟踪平滑滚动，UIA ScrollPattern 作为兜底并在滚动结束时校正累计位移；浏览器和没有 UIA ScrollPattern 的 Electron/桌面应用都能跟随。
4. **版本号**：按递增规则从 0.2.12 升到 0.2.13，未跳到 2.0。

## 0.2.12 升级亮点

1. **弹层独立缓存**：新增弹层缓存（TTL 300 秒、LRU 32 条），以目标窗口、窗口矩形、标题、弹层矩形和弹层结构指纹为 key；弹层结构指纹只计算弹层矩形内部，背景页面滚动、AI 输出流式更新不会让已翻译的弹层缓存失效。
2. **弹层出现立即查缓存**：检测到弹层出现、切换或内容变化时立即查询弹层缓存；命中后直接显示上次中文，只替换弹层区域补丁并保留当前页面译文，不再等待 300ms 防抖和 OCR；未命中才保留旧浮层走正常防抖翻译。
3. **UIA StructureChanged 事件触发**：新增独立 STA 线程监听目标窗口的 UI Automation 结构变化事件；弹层打开期间事件会触发立即轮询（60ms 节流），无事件时保留 350ms 轮询兜底，目标窗口切换时自动重新注册。
4. **弹层切换/关闭清理旧补丁**：弹层关闭或切换到其他子菜单时立即移除旧弹层补丁，避免旧中文残留在页面上；弹层矩形轻微抖动（打开动画/悬停高亮）使用近似匹配，并把页面稳定性与弹层内容稳定性分开校验，减少首次翻译被误丢弃。
5. **版本号**：按递增规则从 0.2.11 升到 0.2.12，未跳到 2.0。

## 0.2.11 升级亮点

1. **浮层粘住，不再中英来回切换**：菜单/弹窗/页面内容变化时不再先隐藏旧浮层，旧中文保持显示，等新译文准备好后原地替换；鼠标移动、悬停高亮、子菜单打开/关闭、滚动内容变化都不会再闪回英文。
2. **弹层缓存**：帧缓存加入弹层矩形作为 key，弹层打开期间也允许缓存；悬停高亮等颜色变化使用更宽松阈值，移回已翻译过的菜单项可直接命中缓存并瞬间替换。
3. **保留必要隐藏**：关闭自动翻译/插件、目标窗口切换/最小化、或新内容没有可翻译文本时才隐藏；翻译失败或稳定性校验失败时保留旧浮层，不再闪英文。
4. **版本号**：按递增规则从 0.2.10 升到 0.2.11，未跳到 2.0。

## 0.2.10 升级亮点

1. **Capy 下钻菜单/侧边面板正常翻译**：弹层识别从 `List` 扩展到 `Menu`（线程顶部「…」菜单等 `bg-popover` + `shadow-overlay` 弹层），并把 AI 输出容器内的右侧分栏面板（`min-w-0 flex-1 flex-col`，如「New tab」子代理/浏览器/终端/文件面板）从 AI 输出排除区域中扣除，打开这些下钻页面时会触发翻译并显示中文。
2. **搜索框占位符可翻译**：空的 `Edit` 控件不再从 OCR 排除（例如右侧面板的「Search subagents, pull requests and tabs」占位符），输入内容后仍会自动排除，避免翻译用户输入的文字。
3. **版本号**：按递增规则从 0.2.9 升到 0.2.10，未跳到 2.0。

## 0.2.9 升级亮点

1. **Capy 输入框 @ / 命令选择框正常翻译**：通过 UI Automation 识别 Capy 输入框上方的命令/提及选择框（`bg-popover` + `shadow-overlay` 的 List 弹层），从 AI 输出排除区域中扣除弹层矩形，使弹层文字参与 OCR 和自动翻译指纹；弹出 `@` 或 `/` 选择框时会立即触发翻译，不再被会话区域排除逻辑挡住。
2. **弹层关闭后不残留旧译文**：弹层打开/关闭/切换（如 `/` 切到 `@`、打开子菜单）时立即隐藏旧浮层并强制重翻；弹层打开期间跳过帧缓存，避免复用无弹层的旧缓存；弹层结果不写入帧缓存，关闭后恢复 AI 输出排除并复用原页面缓存。
3. **版本号**：按递增规则从 0.2.8 升到 0.2.9，未跳到 2.0。

## 0.2.8 升级亮点

1. **减少聊天页小变化闪烁**：仅在结构变化较大（至少 20 个结构格变化）或颜色变化 ≥ 12% 时立即隐藏旧浮层；聊天页侧栏/状态等小变化不再反复隐藏/显示浮层，页面切换或布局大幅变化仍会立即隐藏旧译文。
2. **版本号**：按递增规则从 0.2.7 升到 0.2.8，未跳到 2.0。

## 0.2.7 升级亮点

1. **翻译结果稳定性校验**：翻译完成后先比较当前画面指纹，若页面仍在加载/布局变化则丢弃旧结果并隐藏旧浮层，不再先显示错位译文、等几秒后才重翻对齐。
2. **页面变化立即隐藏旧浮层**：检测到结构变化时也立即隐藏旧译文，避免旧中文译文停留在新英文页面上造成中英文重叠；画面稳定后再显示新译文。
3. **版本号**：按递增规则从 0.2.6 升到 0.2.7，未跳到 2.0。

## 0.2.6 升级亮点

1. **Capy 设置页右侧主内容区正常翻译**：AI 输出区域识别缓存加入窗口标题；从聊天页切到设置页（标题变化）时立即重新识别，不再复用聊天页的 AI 输出排除区域，设置页右侧设置项不再被跳过或长时间不翻译。
2. **修复中英文同时存在/旧译文残留**：缓存命中时始终重新渲染缓存浮层，不再因为浮层已可见就保留上一页的旧译文；从设置页返回聊天页、或切回已缓存页面时会立即替换为当前页面的译文。
3. **在线机翻回退更快**：Google Translate 超时进一步缩短（约 3.4 秒），不可用时更快回退 MyMemory，减少设置页右侧长句首次翻译等待。
4. **版本号**：按递增规则从 0.2.5 升到 0.2.6，未跳到 2.0。

## 0.2.5 升级亮点

1. **滚动时不再反复切换中英文**：滚动期间先捕获并比较画面指纹，只有内容真正变化时才隐藏旧浮层；在页面顶部/底部或滚轮未改变内容时，浮层保持显示，不再出现「隐藏→缓存命中→重新显示」的反复闪烁。
2. **滚动检测更稳**：滚轮停止检测窗口延长到约 800 ms，滚动期间每约 150 ms 检查一次内容变化；滚动停止且画面稳定约 300 ms 后只翻译一次，滚回已翻译过的位置仍可命中缓存。
3. **版本号**：按递增规则从 0.2.4 升到 0.2.5，未跳到 2.0。

## 0.2.4 升级亮点

1. **翻译结果缓存**：新增内存帧缓存（最多 24 条、TTL 300 秒、LRU 淘汰），按目标窗口、客户区矩形、窗口标题和结构指纹匹配；命中时直接复用/保持浮层，不再重复 OCR 和在线翻译。
2. **鼠标移动/悬浮提示不再触发重翻**：结构指纹对同进程弹窗（tooltip/菜单）区域使用通配忽略，颜色指纹忽略被排除区域；弹窗只在客户区内合成，微小越界（≤4px）不再改变捕获尺寸，避免鼠标移动导致捕获尺寸在 1920×1008 / 1922×1011 间抖动而反复重翻。
3. **滚动与内容更新**：滚轮停止后等待约 500 ms 再检测，画面稳定约 300 ms 后只翻译一次；滚回已翻译过的位置可命中缓存。页面文字/内容真正变化、窗口标题变化、滚动到新位置仍会重新翻译，不会返回过期缓存。
4. **缓存清理**：托盘/按钮右键菜单新增「清理缓存」，同时清空画面帧缓存和 `cache.json` 翻译缓存；切换配置、目标应用退出、窗口几何变化时也会自动清空帧缓存。
5. **版本号**：按递增规则从 0.2.3 升到 0.2.4，未跳到 2.0。

## 0.2.3 升级亮点

1. **Capy 设置页右侧主内容区正常翻译**：AI 回复内容排除逻辑会识别设置页（存在 `Search settings` / `Settings search results` 等设置搜索控件）并跳过会话区域排除，设置页左侧菜单和右侧设置项都会翻译；聊天/会话页仍默认排除 Agent 输出。
2. **网页译文同排字号一致**：网页译文改用 OCR 词高（word height）并按同一水平行取中位数来估算字号，同一行/同一导航栏的译文保持相同字号，避免原样式一致的内容出现大小不一；桌面应用仍按原逻辑。
3. **在线机翻回退更快**：缩短 Google Translate 连接/接收超时（约 2.5 秒），不可用时更快回退 MyMemory，减少设置页长句首次翻译等待。
4. **版本号**：按递增规则从 0.2.2 升到 0.2.3，未跳到 2.0。

## 0.2.2 升级亮点

1. **代码/编辑器/终端等特殊区域过滤**：通过 UI Automation 识别 GitHub 仓库页文件目录表（`OverviewTable` / `Folders and files`，并向上扩展覆盖最新提交标题行）、文件树（`File Tree Navigation` / `prc-TreeView`）、代码查看器（`blobContentSection` / `reactBlobTextarea` / `react-code-*` / `blob-code` / `highlight` 等）、编辑器（CodeMirror / Monaco / Ace / Scintilla）、终端（xterm / TermControl）、日志/JSON/diff 查看器等区域；这些区域跳过 OCR 翻译，并从自动翻译指纹中排除，避免代码目录/代码内容被翻译或触发重翻。识别结果缓存 3 秒；可用 `filter_code_regions=false` 关闭。
2. **网页译文样式匹配原文**：新增 `browser_apps`（默认包含 Chrome / Edge / Firefox / Brave / Opera / Vivaldi / Arc / IE / Quark）和 `web_match_style`（默认 `true`）。对浏览器窗口，译文按原 OCR 行高约 0.78 倍计算字号（不再额外加 `font_extra_px`），使用常规字重 400，最小字号 10 px，前景色仍从原文像素采样；桌面应用保持原有半粗字重和 `font_extra_px` 逻辑。
3. **截图更新**：README / Release 的 Capy 截图改为用户提供的 Capy 设置页图片。
4. **版本号**：按递增规则从 0.2.1 升到 0.2.2，未跳到 2.0。

## 0.2.1 升级亮点

1. **滚动防重影**：安装全局鼠标滚轮钩子；检测到滚轮滚动时立即隐藏旧浮层，并等待滚动停止约 350 ms 后再翻译；滚动期间到达的旧翻译结果会被丢弃。滚动条拖动/触控板/程序滚动等导致画面大范围变化（指纹变化 ≥ 12%）时也会立即隐藏旧浮层，避免旧译文停留在已滚走的位置。
2. **AI 回复内容开关**：新增 `translate_ai_output`（默认 `false`）和 `ai_apps` 列表；默认对 AI 应用的会话/思考输出区域不做 OCR 翻译，也不把该区域计入自动翻译指纹，因此会话持续输出/滚动不会触发重翻；开启后翻译会话内容，并同样享受滚动优化。托盘/按钮右键菜单新增「翻译 AI 回复内容」勾选项。
3. **AI 输出区域识别**：通过 UI Automation 查找 AI 应用主内容区的可滚动容器（Capy 的 `overflow-y-auto flex-1 flex-col` 会话容器，以及通用 `ScrollPattern` 可纵向滚动容器），将其矩形从 OCR 和指纹中排除；识别结果缓存 3 秒，窗口尺寸变化时自动刷新。
4. **版本号**：按递增规则从 0.2.0 升到 0.2.1，未跳到 2.0。

## 0.2.0 升级亮点

1. **通用目标应用跟随**：`follow_apps` 默认包含 `Capy.exe` 和常见浏览器；也可以加入任意桌面应用 exe（如 `Code.exe`、`Notepad.exe`、`WeChat.exe`）。守护进程检测到任一目标应用运行就拉起/激活浮层，全部退出后隐藏并等待。
2. **排除应用**：`exclude_apps` 中的进程不会被翻译（例如密码管理器、游戏、录屏/直播窗口），自动翻译会跳过并隐藏浮层。
3. **OCR 语言自动优选 / 可配置**：`ocr_language` 支持 `auto`、`en-US`、`zh-Hans-CN` 等；启动日志会列出系统可用 OCR 语言和最终使用的语言。
4. **翻译服务链**：`mt_provider` 支持 `auto`（Google → MyMemory）、`google`、`mymemory`、`off`；Google 免费无 key 端点优先，MyMemory 兜底；带本地缓存、并发请求和失败/配额熔断。
5. **自定义词典**：在数据目录放置 `custom-dict.json`，即可覆盖/补充内置词典，适合专有名词、项目名、产品名；示例见 `data/custom-dict.example.json`。
6. **隐藏浮窗按钮**：`show_button` 可设为 `false`，或右键托盘/按钮菜单取消「显示浮窗按钮」；隐藏后仍可用热键和托盘菜单。
7. **托盘菜单增强**：新增「编辑配置文件」「显示浮窗按钮」「随目标应用启动」；「打开配置目录」保留。
8. **命名与迁移**：仓库/程序更名为 `win-screen-translator`；旧 `%LOCALAPPDATA%\capy-zh-overlay\` 数据自动迁移到 `%LOCALAPPDATA%\win-screen-translator\`；旧启动项 `CapyZhOverlay` 自动清理并写入 `WinScreenTranslator`；旧环境变量 `CAPY_ZH_*` 仍兼容。
9. **兼容性增强**：浏览器（Chrome / Edge / Firefox / Brave / Opera / Vivaldi / Arc）、Capy 桌面端、Electron 应用、Win32/UWP/WinUI 应用、PDF/聊天/文档窗口等，只要画面可见且未被 DRM 保护，都可以尝试 OCR 翻译；捕获失败自动从 `PrintWindow` 回退到屏幕 `BitBlt`。

## 安装 / 下载

### 直接运行（推荐）

1. 下载仓库里的 [`dist/win-screen-translator.exe`](dist/win-screen-translator.exe)，或从 [Releases](https://github.com/renp666/win-screen-translator/releases/tag/v0.2.15) 下载 `win-screen-translator.exe`（Windows 10/11 x64，单个 exe，无需安装）。
2. 双击运行。第一次启动会弹出一次使用说明，点「确定」即可；之后程序在后台运行，不显示主窗口，托盘区会有图标。
3. 屏幕右下角会出现常驻浮窗按钮「自动翻译 关」，点击即可开启自动翻译；右键按钮或托盘图标可打开菜单。
4. 默认开启「随目标应用启动」：程序会写入当前用户启动项（`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\WinScreenTranslator`，值为 `"<exe>" --watch`），登录后由守护进程等待目标应用。可在右键菜单中取消。
5. 如果 Windows SmartScreen 提示未知发布者，可点「更多信息 → 仍要运行」（程序未做代码签名）。

> 系统要求：Windows 10 1809+ / Windows 11 x64；需要系统安装 `zh-Hans-CN` 或 `en-US` OCR 语言包（推荐 `en-US`）。说明文字/长句的在线机翻需要网络；离线时仍可使用内置词典、自定义词典和 OCR 修复。

### 从源码构建

```bash
cd win-screen-translator
cargo build --release
# 产物：target/release/win-screen-translator.exe
```

需要 Rust 工具链（stable）。仓库已包含 `Cargo.lock`、`data/dict.json` 和 `.cargo/config.toml`（rsproxy 镜像配置，可按需删除或替换）。

## 使用

1. 运行 `dist\win-screen-translator.exe`（第一次启动会写日志到 `%LOCALAPPDATA%\win-screen-translator\overlay.log`，并弹出一次使用说明，点“确定”即可；之后启动不再弹说明，程序在后台运行，不会出现主窗口，托盘区会有图标）。
   - 如果不小心再次双击启动，会弹出“Windows 屏幕翻译已在后台运行”的用法提示，而不是启动失败；建议只启动一次。
2. 屏幕上会出现常驻浮窗按钮（默认在右下角，可拖动位置）：
   - 显示 **`自动翻译 关`**（深色）：自动翻译未开启。
   - 点击按钮 → 变为 **`自动翻译 开`**（蓝色，带绿色圆点），立即翻译当前前台窗口；之后切换窗口、切换页面（窗口标题变化或画面内容变化）会自动重新翻译。
   - 再点一次按钮 → 关闭自动翻译并隐藏浮层。
   - 右键按钮可打开菜单：翻译当前窗口 / 隐藏翻译浮层 / 开启或关闭自动翻译 / 随目标应用启动（勾选开关）/ 显示浮窗按钮（勾选开关）/ 翻译 AI 回复内容（勾选开关，默认关闭）/ 清理缓存 / 编辑配置文件 / 打开配置目录 / 退出。
   - 按钮使用 `WS_EX_NOACTIVATE`，点击和拖动不会抢走目标窗口焦点；位置和自动翻译开关状态保存在 `state.json`，下次启动恢复。
3. 手动模式（自动翻译关闭时）：
   - 按翻译热键（默认 **`Alt + Shift + T`**，可配置）：翻译当前前台窗口；再按一次隐藏并刷新。
   - 自动翻译开启时按热键或左键单击托盘图标：会先关闭自动翻译并隐藏浮层。
   - 手动翻译不要求目标应用在 `follow_apps` 中；即使跟随目标未运行，也可以按热键翻译当前前台窗口（按钮可能处于隐藏状态）。
4. 切换前台窗口、最小化目标窗口、移动/缩放目标窗口时，浮层会在 200 ms 内自动隐藏；自动翻译开启时会对新的前台窗口重新翻译。
5. 托盘图标：
   - **左键单击**：同手动热键（自动翻译开启时先关闭自动翻译；否则翻译/隐藏当前窗口）。
   - **右键单击**：菜单包含「翻译当前窗口」「隐藏翻译浮层」「开启/关闭自动翻译」「随目标应用启动」「显示浮窗按钮」「翻译 AI 回复内容」「清理缓存」「编辑配置文件」「打开配置目录」「退出」。
   - Windows 11 默认可能把新托盘图标收进任务栏右下角的 `^` 溢出区，点开即可看到。
6. 退出：托盘/按钮右键 →「退出」，或按退出热键（默认 **`Alt + Shift + X`**），也可在任务管理器结束 `win-screen-translator.exe`。

浮层窗口样式：`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`，鼠标操作会穿透到下方窗口，不会抢焦点。使用 `UpdateLayeredWindow(ULW_ALPHA)` 逐像素透明渲染：

- 每个译文块是**无边框直角**覆盖块，不再使用圆角卡片和描边；
- 背景色取被覆盖文字周围像素的中位数（如果文字位于 tooltip/弹出窗口内，则取整个弹窗背景的中位数），尽量与原背景一致；
- 前景色从原文字像素采样（保留原文字的灰色/彩色/高亮），采样不可靠时按背景亮度自动选深色/浅色；
- 字体为 `Microsoft YaHei UI`：桌面应用使用**半粗字重**（`FW_SEMIBOLD`），字号按原 OCR 行高约 `0.78` 倍再 `+ font_extra_px`（默认 `+4 px`）估算；浏览器窗口（`web_match_style=true`）使用常规字重 `400`、字号按 OCR 词高（同一水平行取中位数）约 `0.78` 倍计算（不额外加 `font_extra_px`，最小 10 px），并自动缩小以适配宽度；浮窗按钮文字字号由 `button_font_px` 控制（默认 19 px）、半粗并居中显示；
- 单行 tooltip 的译文块会扩展到整个 tooltip 区域（并向右留出少量余量），左侧留 8 px 内边距，避免原英文从边缘露出。

## 配置与环境变量

### 配置文件：`%LOCALAPPDATA%\win-screen-translator\config.json`

首次启动会自动生成默认配置；旧版 `%LOCALAPPDATA%\capy-zh-overlay\config.json` 会自动迁移：

```json
{
  "hotkey": "Alt+Shift+T",
  "quit_hotkey": "Alt+Shift+X",
  "translate_sentences": true,
  "mt_email": "",
  "font_extra_px": 4,
  "button_font_px": 19,
  "follow_capy": true,
  "follow_apps": [
    "Capy.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "quark.exe"
  ],
  "exclude_apps": [],
  "ocr_language": "auto",
  "mt_provider": "auto",
  "show_button": true,
  "translate_ai_output": false,
  "ai_apps": [
    "Capy.exe",
    "ChatGPT.exe",
    "Claude.exe",
    "Doubao.exe",
    "Chatbox.exe",
    "Cherry Studio.exe",
    "Copilot.exe",
    "Perplexity.exe",
    "Gemini.exe"
  ],
  "browser_apps": [
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "iexplore.exe",
    "quark.exe"
  ],
  "web_match_style": true,
  "filter_code_regions": true
}
```

- `hotkey`：手动翻译/隐藏热键，支持用逗号或 `|` 配置多个组合键，例如 `"F9, Ctrl+Alt+T"`，任意一个都能触发。
- `quit_hotkey`：退出热键；设为空字符串 `""` 可禁用退出热键（仍可用托盘/按钮菜单退出）。
- `translate_sentences`：是否用在线机翻翻译说明文字/长句（默认 `true`）；设为 `false` 时只翻译词典/正则命中的 UI 标签和短标签。
- `mt_email`：可选，填写邮箱后会作为 MyMemory 的 `de` 参数传入，提高匿名免费配额（默认空）。Google 端点不需要邮箱。
- `font_extra_px`：桌面应用译文相对原文字行高的额外字号（默认 `4`，允许范围 `-4` 到 `20`）；浏览器窗口在 `web_match_style=true` 时不加这个额外字号。想整体调大/调小桌面译文时改这里即可，无需重新编译。
- `button_font_px`：右下角常驻浮窗按钮文字字号（默认 `19`，允许范围 `12` 到 `28`）。
- `follow_capy`：是否启用「随目标应用启动」（默认 `true`）。保留旧字段名以兼容旧配置；开启时程序会写入/更新当前用户启动项（带 `--watch` 守护进程），守护进程等待 `follow_apps` 中的任意进程：启动时拉起/激活浮层并恢复自动翻译，全部退出时隐藏浮层和按钮；关闭时会删除启动项并让守护进程退出，浮窗按钮始终显示（除非 `show_button=false`）。也可以在托盘/按钮右键菜单中直接切换。
- `follow_apps`：要跟随的进程名列表（大小写不敏感；可省略 `.exe`，程序会自动补全）。默认包含 Capy 和常见浏览器（含 Quark）；可加入任意桌面应用，例如 `"Code.exe"`、`"Notepad.exe"`、`"WeChat.exe"`。设为空数组时按 `["Capy.exe"]` 处理。
- `exclude_apps`：不翻译的进程名列表（例如 `["keepass.exe", "1password.exe"]`）。当前台窗口属于这些进程时，自动翻译会跳过并隐藏浮层；手动热键也不会翻译它们。
- `ocr_language`：Windows OCR 识别语言。`"auto"`（默认）优先 `en-US` / `en-GB`，其次 `zh-Hans-CN` / `zh-CN`，最后使用用户配置语言；也可以指定 `"en-US"`、`"zh-Hans-CN"` 等。指定语言未安装时会记录日志并自动回退到 `auto`。
- `mt_provider`：在线机翻服务链：
  - `"auto"`（默认）：先 Google Translate 免费无 key 端点，失败/无结果/配额用尽时回退 MyMemory；
  - `"google"`：只用 Google；
  - `"mymemory"`：只用 MyMemory；
  - `"off"`：关闭在线机翻，只用内置词典、自定义词典和正则规则。
- `show_button`：是否显示常驻浮窗按钮（默认 `true`）。设为 `false` 后仍可用热键和托盘菜单；可在右键菜单中切换。
- `translate_ai_output`：是否翻译 AI 应用的会话/思考输出内容（默认 `false`）。关闭时，程序通过 UIA 找到 AI 应用主内容区的可滚动会话容器，将其从 OCR 和自动翻译指纹中排除：侧栏、按钮、设置卡片等界面文案仍会翻译，但 Agent 的回复/思考/工具调用输出保持原文，也不会因为会话持续输出或滚动而触发重翻。开启后（或右键菜单勾选「翻译 AI 回复内容」）会翻译会话内容，并应用滚动防重影优化。
- `ai_apps`：被识别为 AI 应用的进程名列表（默认包含 Capy、ChatGPT、Claude、豆包、Chatbox、Cherry Studio、Copilot、Perplexity、Gemini；可增删，大小写不敏感，可省略 `.exe`）。只有这些进程会应用 `translate_ai_output` 的会话区域排除；其他应用不受影响。
- `browser_apps`：被识别为浏览器的进程名列表（默认包含 Chrome、Edge、Firefox、Brave、Opera、Vivaldi、Arc、IE、Quark；大小写不敏感，可省略 `.exe`）。浏览器窗口会应用网页译文样式匹配（`web_match_style`），并参与特殊区域过滤。
- `web_match_style`：是否让浏览器窗口的译文样式尽量匹配原文（默认 `true`）。开启时字号按 OCR 词高（同一水平行取中位数）约 `0.78` 倍计算（不额外加 `font_extra_px`），使用常规字重 `400`，最小字号 10 px，前景色仍从原文像素采样；设为 `false` 时浏览器也使用桌面应用的半粗字重和 `font_extra_px` 逻辑。
- `filter_code_regions`：是否过滤代码/编辑器/终端等特殊区域（默认 `true`）。开启时通过 UI Automation 识别 GitHub 仓库文件目录表（含最新提交标题行）、文件树、代码查看器/代码块、编辑器、终端、日志/JSON/diff 等区域，跳过 OCR 翻译并从自动翻译指纹中排除；设为 `false` 可关闭。
- 支持的修饰键：`Ctrl`、`Alt`、`Shift`、`Win`；主按键支持 `A`–`Z`、`0`–`9`、`F1`–`F24`、`Space`、`Tab`、`Enter`、`Esc`、`Delete`、`Insert`、`Home`、`End`、`PageUp`、`PageDown`、方向键以及常见符号键（`-`、`=`、`[`、`]`、`;`、`'`、`,`、`.`、`/`、`` ` `` 等）。
- 修改配置后需要退出并重新启动程序生效；托盘/按钮右键「编辑配置文件」可直接打开 `config.json`，「打开配置目录」可打开数据目录。
- 如果配置的翻译热键全部注册失败（例如被其他程序占用），启动时会弹窗提示并写入 `overlay.log`。

### 自定义词典：`%LOCALAPPDATA%\win-screen-translator\custom-dict.json`

格式为 JSON 对象，键为英文原文，值为中文译文；自定义词条会覆盖内置词典，并参与 OCR 纠错词表。示例（也可参考仓库里的 `data/custom-dict.example.json`）：

```json
{
  "My Project": "我的项目",
  "Acme Dashboard": "Acme 控制台",
  "Deploy to Production": "部署到生产环境"
}
```

修改后重启程序生效；如果 JSON 格式错误，程序会记录 `custom-dict.json is invalid; ignored` 并继续使用内置词典。

### 环境变量

| 变量 | 作用 |
| --- | --- |
| `SCREEN_ZH_MT=0` | 完全禁用在线机翻，只用内置词典、自定义词典和正则（完全离线）；旧名 `CAPY_ZH_MT` 仍兼容 |
| `SCREEN_ZH_MT_PROVIDER=google` / `mymemory` / `off` | 临时覆盖 `mt_provider`（便于测试/排障）；旧名 `CAPY_ZH_MT_PROVIDER` 仍兼容 |
| `SCREEN_ZH_OVERLAY_DEBUG_DIR=<目录>` | 输出调试文件：`capture.bmp`、`ocr.json`、`fixed.json`、`overlay.json`。**包含屏幕截图和 OCR 原文，注意隐私**；旧名 `CAPY_ZH_OVERLAY_DEBUG_DIR` 仍兼容 |
| `SCREEN_ZH_FAKE_CAPY=0` / `=1` | 仅用于测试：强制模拟目标应用未运行 / 正在运行；旧名 `CAPY_ZH_FAKE_CAPY` 仍兼容 |
| `SCREEN_ZH_FAKE_CAPY_FILE=<文件>` | 仅用于测试：根据文件是否存在模拟目标应用启动/退出，便于验证运行时切换；旧名 `CAPY_ZH_FAKE_CAPY_FILE` 仍兼容 |

本地数据目录：`%LOCALAPPDATA%\win-screen-translator\`（旧目录 `%LOCALAPPDATA%\capy-zh-overlay\` 首次启动自动迁移）

- `config.json`：快捷键、说明文字机翻开关、MyMemory 邮箱、译文字号、浮窗按钮字号、跟随/排除应用、AI 应用、浏览器列表、网页样式匹配、代码区域过滤、OCR 语言、翻译服务、是否显示按钮
- `state.json`：浮窗按钮位置与自动翻译开关状态
- `overlay.log`：启动、耗时、错误日志（不记录 OCR 全文）
- `cache.json`：Google / MyMemory 返回的翻译缓存，避免重复请求；右键菜单「清理缓存」会同时清空它
- 画面帧缓存：仅保存在内存中（最多 24 条、TTL 300 秒、LRU 淘汰），不写入磁盘；右键菜单「清理缓存」或重启程序会清空
- `custom-dict.json`：可选自定义词典
- `hint_shown`：首次启动说明已显示的标记；删除该文件后下次启动会再次显示说明

## 翻译策略

1. **内置词典**（约 2,434 条 UI 文案，来源为 `../capy-zh-extension/extension/dict.js` 并补充了桌面端 OCR 词条与 Capy 设置页/说明文字）——大小写不敏感，处理 `…`/`...`、弯直引号、冒号/问号/叹号后缀。
2. **自定义词典**（`custom-dict.json`）：优先于内置词典，适合专有名词和项目术语。
3. **OCR 文本修复**（`src/ocrfix.rs`）：
   - 去除行首/行尾噪声符号、全角标点归一化、清理英文行中误识的少量 CJK 字符；
   - 基于内置词典词表 + 常见英文词表修复 `l/i/1`、`0/o`、`5/s`、`8/b`、`6/g` 等 OCR 混淆；
   - 合并被 OCR 拆开的单词（`0 n` → `on`、`thi s` → `this`、`a ffe cts` → `affects`、`p r evl ew` → `preview`、`lnteg ratiO ns` → `integrations`）；
   - 对未知词做编辑距离纠错（`prevtew`/`prevjew` → `preview`、`brows` → `browser`、`ooks` → `looks`），并拆分粘连词（`Thoughtfor` → `Thought for`）；
   - 合并版本号/小数（`V4. 1` → `V4.1`、`112. 6M` → `112.6M`）。
4. **词典容错**：
   - 行首/行尾常见误识符号（如 `0`、`g`、`©`、`山`）会被尝试剥离；
   - 词典匹配忽略空格差异（`N ew thread` → `New thread`、`Set u p environment` → `Set up environment`），并尝试把 `0` 当作 `o`；
   - 4 词以上的行会尝试匹配“少了末尾 1–2 个词或末尾几个字符”的词典前缀（例如 `Runs a crew Of threads for`、`Runs a crew Of threads for yo` 都能匹配到 `Runs a crew of threads for you`）；
   - 对较长且 OCR 有少量错字的已知文案，会按词重叠率 + 编辑距离做**相似行匹配**（例如 tooltip 被 OCR 成 `Where a pre•ae•••v link opens on 3 plain click...` 仍能匹配到正确的词典译文）。
5. **正则规则**：相对时间（`5 minutes ago`、`in 2 hours`）、时长（`Worked for 2m 15s` → `耗时 2 分 15 秒`、`Worked for 5m 12S` 大小写不敏感、`Thought for 3s`、`Working for`、`Running for`、`Finished in`、`Failed after`）、数量（`12 files changed`、`1 2 files changed`、`3 projects`、`0 of 4`、`40M tokens`、`109 IM tokens`）、`Explored 2 files`（容忍 `l/I/1` 混淆）、`Edited/Editing <文件>` 等。
6. **在线机翻兜底**（可关）：
   - 短 UI 标签：长度 3–42 字符、2–6 个英文单词、首字母大写、无数字和代码符号；
   - 说明文字/长句（`translate_sentences=true`）：长度 2–220 字符、含小写字母、排除路径/URL/文件名/代码符号，允许常见标点、版本号（`V4.1`）、时长（`4s`）、`@`/`/` 等；
   - 每帧收集所有待翻译行，去重后最多 3 个线程并行请求；结果写入 `cache.json`；
   - `mt_provider="auto"` 时先请求 Google Translate 免费端点 `https://translate.googleapis.com/translate_a/single?client=gtx&sl=en&tl=zh-CN&dt=t&q=...`，失败/无结果/配额用尽时回退 MyMemory `https://api.mymemory.translated.net/get`；
   - 某个服务连续失败 3 次或返回 429/配额用尽后，本次会话暂停该服务；另一个服务仍可用时继续兜底；全部不可用时词典/正则仍可用。
7. 含中日韩字符的行默认跳过，不翻译（避免把已是中文的内容再翻一遍）；英文行中误识的少量 CJK 噪声会先被清理。
8. **特殊区域过滤**：通过 UIA 识别代码目录/文件树/代码查看器/编辑器/终端/日志/JSON/diff 等区域，跳过 OCR 翻译和指纹；GitHub 仓库页目录表会向上扩展覆盖最新提交标题行。识别结果缓存 3 秒，窗口尺寸变化时刷新。

重建词典：

```powershell
node scripts/build-dict.mjs
```

会读取同工作区的 `../capy-zh-extension/extension/dict.js`，合并补充词条后写入 `data/dict.json`（该文件通过 `include_str!` 编译进 exe，改完词典必须重新 `cargo build`）。`data/common-words.txt` 是 OCR 纠错用的常见英文词表。

## 捕获方式与兼容性

- 优先使用 `PrintWindow(hwnd, hdc, PW_RENDERFULLCONTENT)` 捕获目标窗口完整内容（不含我们自己的浮层/按钮），再裁剪出客户区；对 DPI-unaware 窗口会按系统 DPI 自动放大补偿，避免坐标错位。
- 枚举 z-order 中位于目标窗口之上、同进程、可见的顶层弹窗（tooltip、菜单、popup 等），用 `PrintWindow` 捕获并合成到目标图像；弹窗超出目标客户区超过 4px 时才扩展捕获区域和浮层区域，微小越界会裁剪到客户区，避免鼠标悬浮导致捕获尺寸抖动。
- 如果 `PrintWindow` 失败或返回空白/纯色图像，自动回退到 GDI `BitBlt` 屏幕捕获；浮窗按钮区域始终会被遮罩，避免把按钮本身 OCR 进去；回退路径下还会遮罩旧浮层补丁区域，避免把旧译文再次 OCR 进去（`PrintWindow` 路径不遮罩旧补丁，以便识别旧补丁下方的新内容）。
- 自动翻译轮询时同样使用上述捕获；`PrintWindow` 路径下指纹基于完整窗口图像（排除浮窗按钮、输入框、AI 输出和代码区域等 UIA 区域）；结构指纹对同进程弹窗区域使用通配忽略，颜色指纹忽略被排除区域，因此鼠标悬浮 tooltip 出现/消失不会触发重翻，而页面内容变化仍能被检测到。
- 输入框排除：每次翻译时通过 UI Automation（`IUIAutomation::ElementFromHandle` + `ControlType=Edit`）获取目标窗口内可见 Edit 控件的屏幕矩形；OCR 行中心落在这些矩形内时跳过翻译，同时把这些矩形加入自动翻译指纹的排除区域。Capy 的 Electron 输入框会暴露为 `Edit [Message]`，因此输入框里的占位文字和已输入文字都不会被翻译或遮挡；如果某个应用不暴露 UIA Edit 控件，则退化为仅按普通 OCR 规则处理。
- OCR 区域补偿：Windows OCR 在深色界面上偶尔会漏掉带彩色背景的按钮文字（例如蓝底白字按钮）。程序会在整图 OCR 后检测画面中“与背景色差明显、填充率高的矩形区域”（最多 16 个），对其中尚未识别出文字的区域单独裁剪并 OCR，再把结果按坐标合并、去重；这样按钮文字也能稳定翻译。
- 浏览器兼容性：Chrome / Edge / Firefox / Brave / Opera / Vivaldi / Arc 等只要窗口可见即可；不需要安装浏览器扩展。浏览器自带的“翻译此页”弹窗属于浏览器自身功能，与本工具无关；本工具直接覆盖页面文字。
- 桌面应用兼容性：Capy（Electron）、VS Code 等 Electron 应用、Win32 应用、UWP/WinUI 应用、PDF/聊天/文档窗口等；具体能否捕获取决于窗口是否允许 `PrintWindow` 或屏幕 `BitBlt`（DRM/受保护内容除外）。

## 自动翻译模式

- 开启后每约 350–400 ms 对当前前台窗口做一次捕获并计算粗粒度指纹；只有检测到变化才触发 OCR + 翻译。
- 触发条件：
  1. 前台窗口切换（目标窗口句柄变化）；
  2. 目标窗口标题变化（例如 Capy 切换线程/页面）；
  3. 画面结构/颜色指纹变化（页面文字、内容或滚动位置变化），并等待约 300 ms 稳定后触发，避免动画/加载过程中频繁 OCR；同进程弹窗区域不计入结构指纹，鼠标悬浮 tooltip 出现/消失不会触发重翻。
- **结果缓存**：触发翻译前先按「目标窗口 + 客户区矩形 + 窗口标题 + 结构指纹」查询内存帧缓存（最多 24 条、TTL 300 秒、LRU 淘汰）；命中且颜色变化 < 12% 时直接复用/保持浮层，不重新 OCR 或请求翻译。页面内容真正变化、窗口标题变化、滚动到新位置或窗口几何变化时不会命中旧缓存。
- 同一目标窗口重新翻译时，旧浮层会保留到新译文准备好后再一次性替换，减少闪烁；如果新结果为空、翻译失败或目标窗口切换，则隐藏旧浮层。如果翻译期间内容又变化，会自动再翻译一次。
- 自动翻译开启时，前台窗口是桌面/任务栏/开始菜单等无效窗口，或属于 `exclude_apps` 时，浮层隐藏并暂停；回到应用窗口后自动恢复。
- **滚动防重影**：鼠标滚轮滚动时先比较画面指纹，只有内容真正变化时才隐藏旧浮层；在页面顶部/底部或滚轮未改变内容时浮层保持显示，避免反复切换中英文。等待滚轮停止约 800 ms 且画面稳定约 300 ms 后再翻译一次；滚动期间到达的旧结果会被丢弃。滚动条拖动、触控板或程序滚动导致画面指纹变化 ≥ 12% 时也会隐藏旧浮层，避免旧译文停留在已滚走的位置；滚回已翻译过的位置可命中缓存。
- **AI 回复内容**：当目标进程在 `ai_apps` 中且 `translate_ai_output=false` 时，UIA 识别出的会话/思考输出区域不参与 OCR，也不计入自动翻译指纹；因此 Agent 持续输出/滚动不会触发重翻，界面文案仍正常翻译。开启开关后会翻译会话内容，并同样应用滚动优化。
- 自动翻译会作用于**任意前台应用窗口**（不只 Capy），因为它是系统级屏幕翻译工具。

## 构建

要求：Windows 10 1809+、Rust 工具链（本机为 `rustc 1.100.1`，`x86_64-pc-windows-gnu` 目标）。

```powershell
$self = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$self;$env:USERPROFILE\.cargo\bin;$env:PATH"
cd win-screen-translator
cargo build --release
```

产物：`target\release\win-screen-translator.exe`（release 为 Windows 子系统、无控制台窗口，已复制一份到 `dist\win-screen-translator.exe`）。

### 本机构建环境说明

- Cargo 依赖通过 `rsproxy.cn` 镜像拉取，配置见 `.cargo/config.toml`。
- 本机 rustup 1.100 的 `x86_64-pc-windows-gnu` 自带的 `self-contained` 目录默认缺少 GNU `as.exe`，导致 `windows-*` crate 的 raw-dylib 导入库生成失败（`dlltool: CreateProcess`）。已从 MSYS2 的 `mingw-w64-x86_64-binutils 2.47` 提取 `as.exe` 放到上述 `self-contained\as.exe`（与 `dlltool.exe` 同目录）。换机器构建时：要么安装 MSVC 生成工具改用 `x86_64-pc-windows-msvc`，要么同样补一个 GNU `as.exe` 到该目录。
- 运行期不需要 Rust、MinGW 或任何额外 DLL；exe 是独立可执行文件。

## 本机实测记录（0.2.1，Windows 11 Pro 26300，150% DPI，1920×1080）

- **Capy 桌面端（默认 `translate_ai_output=false`）**：`PrintWindow` 捕获 1557×885 约 11–15 ms；Windows OCR 识别 32–34 行约 190–230 ms；UIA 识别会话输出区域 `(672,150,1183,811)` 并排除，生成 10 个中文覆盖块（船长、新建船长、线程、完成设置、提交你的第一个 PR、初始化环境、连接 Slack 或 Linear、使用 Capy 发送 PR 等）；Agent 会话输出（Working for / Thought for / Explored 等）保持英文，不触发重翻；输入框占位文字 `Ask anything, @ to mention, / for commands` 被 UIA 排除，不翻译。
- **Capy 开启 `translate_ai_output=true`**：不再排除会话区域，生成 16–19 个中文覆盖块（含已工作 N 分 N 秒、思考了 N 秒、检查当前前台窗口等）；会话内容翻译同样受滚动优化保护。
- **滚动防重影实测**：在可滚动英文测试窗口中生成 12 个覆盖块后，用鼠标滚轮连续滚动；日志出现 `auto: scrolling; overlay hidden`，旧浮层立即隐藏；滚动停止后重新翻译并显示 11 个新位置覆盖块（高级选项、访问令牌、Webhook 和回调、备份还原、跨设备同步、离线模式等），未出现旧译文停留在原位置的重影。
- **Microsoft Edge 浏览器**：本地英文测试页无需扩展，`PrintWindow` 捕获 1898×1009 约 30–37 ms；OCR 17–20 行约 144–166 ms；生成 8–10 个中文覆盖块（标题、说明段落、按钮「打开设置 / 开始翻译 / 了解更多」等）；截图见 `docs/screenshot-browser.png`。
- **Google Translate 兜底**：本机 MyMemory 匿名配额已用尽（返回 429），`mt_provider="auto"` 自动使用 Google 免费端点成功翻译说明文字/长句（例如 `This sentence is not in the built-in dictionary and should be translated online.` → 「这句话内置词典中没有，需要在线翻译。」）；首次请求约 0.9–1.4 s，后续命中缓存约 0.2 s。
- **自定义词典**：在 `custom-dict.json` 添加 `"Custom Test Label": "自定义测试标签"` 后，测试窗口该行由 Google 译文「定制测试标签」变为自定义译文「自定义测试标签」；日志显示 `custom dictionary loaded: 1 entries`。
- **排除应用**：`exclude_apps=["powershell.exe"]` 时，前台测试窗口不触发自动翻译，浮层保持隐藏。
- **隐藏浮窗按钮**：`show_button=false` 时按钮窗口 `WinScreenTranslatorButtonWindow` 可见性为 `False`，浮层仍可正常翻译；托盘菜单可重新显示。
- **OCR 语言选择**：本机仅安装 `zh-Hans-CN`；`ocr_language="auto"` 选择 `zh-Hans-CN`；指定 `"en-US"` 时记录不可用并自动回退到 `zh-Hans-CN`，翻译不受影响。
- **命名迁移**：旧数据目录 `%LOCALAPPDATA%\capy-zh-overlay\` 自动迁移为 `%LOCALAPPDATA%\win-screen-translator\`；启动项 `CapyZhOverlay` 被删除并写入 `WinScreenTranslator`（指向 `win-screen-translator.exe --watch`）；旧配置/状态/缓存保留。
- **窗口样式**：`layered=True transparent=True noactivate=True toolwindow=True topmost=True`，前台窗口句柄和焦点保持不变；切换前台窗口/目标窗口变化时自动隐藏。
- 注意：`WinHttpOpen` 使用 `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY` 在本机返回 `ERROR_INVALID_PARAMETER(87)`，代码会自动回退到直连（`WINHTTP_ACCESS_TYPE_NO_PROXY`）并在本次运行中缓存直连模式，日志中只提示一次，属正常现象。

## 已知限制

- **OCR 准确率限制**：系统只安装了 `zh-Hans-CN` OCR 语言包时，对很淡的灰色小字（如 agent 操作状态行、部分说明文字）可能整行漏识或把英文词认错（例如 `preview` → `pre•ae•••v`、`a` → `3`、`the` → `廿`）；虽然 OCR 修复 + 相似行匹配能纠正不少已知文案，但未知长句的机翻质量仍受 OCR 原文影响。安装 `en-US` OCR 语言包可改善英文识别；彩色按钮文字已通过区域补偿改善，但非常规形状/渐变背景的按钮仍可能漏识。
- **长句机翻质量**：说明文字/长句通过 Google / MyMemory 逐行翻译，中文语序和术语可能不够自然；已知 Capy 文案优先走词典/相似行匹配，质量更好。Google 免费端点是**非官方、无 key** 接口，可能被限流、封锁或变更；MyMemory 匿名免费配额有限（约 5000 字符/天），配额用尽后会暂停该服务。可在 `config.json` 填 `mt_email` 提高 MyMemory 配额，或设 `mt_provider="off"` / `translate_sentences=false` 只翻 UI 标签。
- **弹窗捕获范围**：只合成**同进程**、z-order 在目标窗口之上、可见的顶层弹窗（tooltip、菜单、popup）。其他进程的悬浮窗/输入法候选窗/系统通知不会被捕获；`PrintWindow` 对某些 GPU/DRM 窗口可能返回空白，此时回退到屏幕 `BitBlt`，如果目标被其他窗口遮挡，回退截图会包含遮挡内容。
- **输入框排除依赖 UIA**：通过 UI Automation 的 Edit 控件矩形跳过输入框；如果某个应用不暴露 UIA 树或把输入框实现为非 Edit 控件，输入框内的文字仍可能被 OCR 翻译。Capy 桌面端实测会暴露 `Edit [Message]`，可正常排除；部分浏览器/网页输入框可能无法完全排除。
- **AI 输出区域识别依赖 UIA**：默认通过 UIA 查找 AI 应用主内容区的可滚动容器（Capy 的 `overflow-y-auto flex-1 flex-col` 或通用 `ScrollPattern`）。如果某个 AI 应用不暴露 UIA 滚动容器，可能无法自动排除会话区域，此时可把该应用从 `ai_apps` 移除，或等待后续适配；Capy 实测可正确识别。
- 浮层背景是采样纯色块，遇到渐变、图片或半透明背景可能有轻微色差；长译文会缩小字号并用省略号截断。
- 仅作用于当前**前台顶层窗口**的客户区及同进程弹窗；不覆盖任务栏、开始菜单、其他显示器上的非前台窗口；窗口移动/缩放后自动隐藏，需要重新触发。
- 自动翻译每约 350–400 ms 轮询一次，`PrintWindow` 捕获约 12–85 ms/次，会有少量 CPU 占用；变化检测基于粗粒度指纹，极小区域的变化可能低于阈值。画面帧缓存仅保存在内存中（TTL 300 秒、最多 24 条），如怀疑命中旧缓存可在右键菜单点「清理缓存」。
- 浮窗按钮可通过 `show_button=false` 或托盘菜单隐藏；隐藏后仍可用热键和托盘菜单。托盘图标使用系统信息图标，Windows 11 可能将其收进 `^` 溢出区。
- 开启「随目标应用启动」时，退出浮层（退出热键/菜单「退出」）只会结束浮层窗口，后台守护进程仍会保留，以便下次目标应用启动时重新拉起浮层；如需彻底退出，请先在右键菜单取消「随目标应用启动」，再退出浮层，或在任务管理器结束 `win-screen-translator.exe`。
- 修改 `config.json` 后需要重启程序生效；暂未做图形化设置窗口和开机自启（跟随目标应用启动通过当前用户启动项实现）。
- 配置的翻译热键若全部被其他程序占用会导致启动失败（release 版本弹窗提示，详情看 `overlay.log`）。
- 未做代码签名；部分安全软件可能对全局热键/窗口捕获/启动项写入进行提示。

## 隐私说明

- 本工具不收集、不上传任何个人数据，没有自建服务器。
- OCR、词典、正则、OCR 修复全部在本机完成；只有开启在线机翻时，未命中词典/自定义词典的英文短句或长句会发送给 Google Translate 或 MyMemory 的公开接口。
- 翻译缓存、配置、状态只保存在本机 `%LOCALAPPDATA%\win-screen-translator\`。
- 设置 `SCREEN_ZH_OVERLAY_DEBUG_DIR` 会输出屏幕截图和 OCR 原文到指定目录，**包含隐私内容**，排障后请及时删除。

## 后续路线

- 可选接入 DeepL / OpenAI 兼容 LLM 翻译（需要用户自备 API Key）。
- 图形化设置窗口与配置热重载。
- 更完善的浏览器/网页输入框排除、多显示器/混合 DPI 测试。
- 可选 Windows Graphics Capture 捕获路径，改善部分 GPU/DRM 窗口兼容性。
- 截图/选区翻译、剪贴板翻译等更多使用方式。
