# Capy 中文浮层（capy-zh-overlay）

Windows 系统级"外挂翻译"小工具：对当前前台窗口（主要是 Capy 桌面客户端）的窗口画面做 OCR，把识别出的英文界面文字、说明文字和悬浮提示实时翻译成中文，并用一个**透明、置顶、鼠标点击穿透、无边框**的浮层覆盖在原文字上方，译文样式尽量与原 UI 融合。

- 不修改、不注入、不重启 Capy，不读取 Capy 的进程内存或登录凭据。
- 因此不受 Capy 软件更新、页面布局变化影响。
- 使用 Rust + Win32 + Windows 自带 WinRT OCR，单个 exe，无常驻后台服务。
- 提供**常驻浮窗按钮**：点击开启"自动翻译"后，切换窗口或页面内容变化会自动重新翻译，无需每次按快捷键。
- **随 Capy 启动**：默认开启。程序会写入当前用户的启动项（`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\CapyZhOverlay`，值为 `"<exe>" --watch`），登录后由轻量守护进程在后台等待 Capy；检测到 `Capy.exe` 启动时自动拉起/激活浮层并恢复自动翻译，Capy 退出时隐藏浮层和按钮并继续等待。即使手动退出了浮层，下次 Capy 启动时守护进程也会重新拉起浮层。可在托盘/按钮右键菜单中勾选或取消「随 Capy 启动」。
- 支持翻译**说明文字/长句**（在线机翻兜底）和**鼠标悬浮 tooltip / 弹出菜单**（`PrintWindow` + 同进程弹窗合成捕获）。
- **输入框不翻译**：通过 UI Automation 找出目标窗口中的 Edit 输入控件，跳过其区域内的 OCR 文本，并把输入框区域从自动翻译指纹中排除；在输入框里打字不会触发重翻，也不会被译文浮层遮挡。

## 界面截图

![主界面：说明文字、按钮和浮窗按钮](docs/screenshot-main.png)

![Tooltip 悬浮翻译](docs/screenshot-tooltip.png)

## 安装 / 下载

### 直接运行（推荐）

1. 下载仓库里的 [`dist/capy-zh-overlay.exe`](dist/capy-zh-overlay.exe)，或从 [Releases](https://github.com/renp666/capy-zh-overlay/releases) 下载 `capy-zh-overlay.exe`（Windows 10/11 x64，单个 exe，无需安装）。
2. 双击运行。第一次启动会弹出一次使用说明，点「确定」即可；之后程序在后台运行，不显示主窗口，托盘区会有图标。
3. 屏幕右下角会出现常驻浮窗按钮「自动翻译 关」，点击即可开启自动翻译；右键按钮或托盘图标可打开菜单。
4. 默认开启「随 Capy 启动」：程序会写入当前用户启动项，登录后由守护进程等待 Capy，Capy 启动时自动拉起浮层。可在右键菜单中取消。

> 系统要求：Windows 10/11 x64；需要系统安装中文（`zh-Hans-CN`）或英文 OCR 语言包（Windows 中文系统通常已自带）。说明文字/长句的在线机翻需要网络；离线时仍可使用内置词典和 OCR 修复。

### 从源码构建

```bash
cd capy-zh-overlay
cargo build --release
# 产物：target/release/capy-zh-overlay.exe
```

需要 Rust 工具链（stable）。仓库已包含 `Cargo.lock`、`data/dict.json` 和 `.cargo/config.toml`（rsproxy 镜像配置，可按需删除或替换）。

## 使用

1. 运行 `dist\capy-zh-overlay.exe`（第一次启动会写日志到 `%LOCALAPPDATA%\capy-zh-overlay\overlay.log`，并弹出一次使用说明，点"确定"即可；之后启动不再弹说明，程序在后台运行，不会出现主窗口，托盘区会有图标）。
   - 如果不小心再次双击启动，会弹出"Capy 中文浮层已在后台运行"的用法提示，而不是启动失败；建议只启动一次。
2. 屏幕上会出现常驻浮窗按钮（默认在右下角，可拖动位置）：
   - 显示 **`自动翻译 关`**（深色）：自动翻译未开启。
   - 点击按钮 → 变为 **`自动翻译 开`**（蓝色，带绿色圆点），立即翻译当前前台窗口；之后切换窗口、切换页面（窗口标题变化或画面内容变化）会自动重新翻译。
   - 再点一次按钮 → 关闭自动翻译并隐藏浮层。
   - 右键按钮可打开菜单：翻译当前窗口 / 隐藏翻译浮层 / 开启或关闭自动翻译 / 随 Capy 启动（勾选开关）/ 打开配置目录 / 退出。
   - 按钮使用 `WS_EX_NOACTIVATE`，点击和拖动不会抢走目标窗口焦点；位置和自动翻译开关状态保存在 `state.json`，下次启动恢复。
3. 手动模式（自动翻译关闭时）：
   - 按翻译热键（默认 **`Alt + Shift + T`**，可配置）：翻译当前前台窗口；再按一次隐藏并刷新。
   - 自动翻译开启时按热键或左键单击托盘图标：会先关闭自动翻译并隐藏浮层。
4. 切换前台窗口、最小化目标窗口、移动/缩放目标窗口时，浮层会在 200 ms 内自动隐藏；自动翻译开启时会对新的前台窗口重新翻译。
5. 托盘图标：
   - **左键单击**：同手动热键（自动翻译开启时先关闭自动翻译；否则翻译/隐藏当前窗口）。
   - **右键单击**：菜单包含「翻译当前窗口」「隐藏翻译浮层」「开启/关闭自动翻译」「随 Capy 启动」「打开配置目录」「退出」。
   - Windows 11 默认可能把新托盘图标收进任务栏右下角的 `^` 溢出区，点开即可看到。
6. 退出：托盘/按钮右键 →「退出」，或按退出热键（默认 **`Alt + Shift + X`**），也可在任务管理器结束 `capy-zh-overlay.exe`。

浮层窗口样式：`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`，鼠标操作会穿透到下方窗口，不会抢焦点。使用 `UpdateLayeredWindow(ULW_ALPHA)` 逐像素透明渲染：

- 每个译文块是**无边框直角**覆盖块，不再使用圆角卡片和描边；
- 背景色取被覆盖文字周围像素的中位数（如果文字位于 tooltip/弹出窗口内，则取整个弹窗背景的中位数），尽量与原背景一致；
- 前景色从原文字像素采样（保留原文字的灰色/彩色/高亮），采样不可靠时按背景亮度自动选深色/浅色；
- 字体为 `Microsoft YaHei UI` **半粗字重**（`FW_SEMIBOLD`），字号按原 OCR 行高约 `0.78` 倍再 `+ font_extra_px`（默认 `+4 px`）估算，并自动缩小以适配宽度；浮窗按钮文字字号由 `button_font_px` 控制（默认 19 px）、半粗并居中显示；
- 单行 tooltip 的译文块会扩展到整个 tooltip 区域（并向右留出少量余量），左侧留 8 px 内边距，避免原英文从边缘露出。

## 捕获方式

- 优先使用 `PrintWindow(hwnd, hdc, PW_RENDERFULLCONTENT)` 捕获目标窗口完整内容（不含我们自己的浮层/按钮），再裁剪出客户区；对 DPI-unaware 窗口会按系统 DPI 自动放大补偿，避免坐标错位。
- 枚举 z-order 中位于目标窗口之上、同进程、可见的顶层弹窗（tooltip、菜单、popup 等），用 `PrintWindow` 捕获并合成到目标图像；弹窗超出目标客户区时会自动扩展捕获区域和浮层区域，保证 tooltip 完整显示和翻译。
- 如果 `PrintWindow` 失败或返回空白/纯色图像，自动回退到 GDI `BitBlt` 屏幕捕获；浮窗按钮区域始终会被遮罩，避免把按钮本身 OCR 进去；回退路径下还会遮罩旧浮层补丁区域，避免把旧译文再次 OCR 进去（`PrintWindow` 路径不遮罩旧补丁，以便识别旧补丁下方的新内容）。
- 自动翻译轮询时同样使用上述捕获；`PrintWindow` 路径下指纹基于完整窗口图像（只排除浮窗按钮和输入框区域），因此 tooltip 出现/消失、以及原先被浮层覆盖区域下的内容变化都能被检测到。
- 输入框排除：每次翻译时通过 UI Automation（`IUIAutomation::ElementFromHandle` + `ControlType=Edit`）获取目标窗口内可见 Edit 控件的屏幕矩形；OCR 行中心落在这些矩形内时跳过翻译，同时把这些矩形加入自动翻译指纹的排除区域。Capy 的 Electron 输入框会暴露为 `Edit [Message]`，因此输入框里的占位文字和已输入文字都不会被翻译或遮挡；如果某个应用不暴露 UIA Edit 控件，则退化为仅按普通 OCR 规则处理。
- OCR 区域补偿：Windows OCR 在深色界面上偶尔会漏掉带彩色背景的按钮文字（例如蓝底白字按钮）。程序会在整图 OCR 后检测画面中“与背景色差明显、填充率高的矩形区域”（最多 16 个），对其中尚未识别出文字的区域单独裁剪并 OCR，再把结果按坐标合并、去重；这样按钮文字也能稳定翻译。

## 自动翻译模式

- 开启后每约 350–400 ms 对当前前台窗口做一次捕获并计算粗粒度指纹；只有检测到变化才触发 OCR + 翻译。
- 触发条件：
  1. 前台窗口切换（目标窗口句柄变化）；
  2. 目标窗口标题变化（例如 Capy 切换线程/页面）；
  3. 画面指纹变化（包括 tooltip/菜单出现或消失），并等待约 180 ms 稳定后触发，避免动画/加载过程中频繁 OCR。
- 同一目标窗口重新翻译时，旧浮层会保留到新译文准备好后再一次性替换，减少闪烁；如果新结果为空、翻译失败或目标窗口切换，则隐藏旧浮层。如果翻译期间内容又变化，会自动再翻译一次。
- 自动翻译开启时，前台窗口是桌面/任务栏/开始菜单等无效窗口时浮层隐藏并暂停；回到应用窗口后自动恢复。
- 自动翻译会作用于**任意前台应用窗口**（不只 Capy），因为它是系统级屏幕翻译工具。

## 配置与环境变量

### 配置文件：`%LOCALAPPDATA%\capy-zh-overlay\config.json`

首次启动会自动生成默认配置：

```json
{
  "hotkey": "Alt+Shift+T",
  "quit_hotkey": "Alt+Shift+X",
  "translate_sentences": true,
  "mt_email": "",
  "font_extra_px": 4,
  "button_font_px": 19,
  "follow_capy": true
}
```

- `hotkey`：手动翻译/隐藏热键，支持用逗号或 `|` 配置多个组合键，例如 `"F9, Ctrl+Alt+T"`，任意一个都能触发。
- `quit_hotkey`：退出热键；设为空字符串 `""` 可禁用退出热键（仍可用托盘/按钮菜单退出）。
- `translate_sentences`：是否用在线机翻翻译说明文字/长句（默认 `true`）；设为 `false` 时只翻译词典/正则命中的 UI 标签和短标签。
- `mt_email`：可选，填写邮箱后会作为 MyMemory 的 `de` 参数传入，提高匿名免费配额（默认空）。不填也能用，但匿名配额有限。
- `font_extra_px`：译文相对原文字行高的额外字号（默认 `4`，允许范围 `-4` 到 `20`）；想整体调大/调小译文时改这里即可，无需重新编译。
- `button_font_px`：右下角常驻浮窗按钮文字字号（默认 `19`，允许范围 `12` 到 `28`）。
- `follow_capy`：是否跟随 Capy 启动（默认 `true`）。开启时程序会写入/更新当前用户启动项（带 `--watch` 守护进程），守护进程等待 `Capy.exe`：Capy 启动时拉起/激活浮层并恢复自动翻译，Capy 退出时隐藏浮层和按钮；关闭时会删除启动项并让守护进程退出，浮窗按钮始终显示。也可以在托盘/按钮右键菜单中直接切换。
- 支持的修饰键：`Ctrl`、`Alt`、`Shift`、`Win`；主按键支持 `A`–`Z`、`0`–`9`、`F1`–`F24`、`Space`、`Tab`、`Enter`、`Esc`、`Delete`、`Insert`、`Home`、`End`、`PageUp`、`PageDown`、方向键以及常见符号键（`-`、`=`、`[`、`]`、`;`、`'`、`,`、`.`、`/`、`` ` `` 等）。
- 修改配置后需要退出并重新启动程序生效；托盘/按钮右键「打开配置目录」可直接打开该目录。
- 如果配置的翻译热键全部注册失败（例如被其他程序占用），启动时会弹窗提示并写入 `overlay.log`。

### 环境变量

| 变量 | 作用 |
| --- | --- |
| `CAPY_ZH_MT=0` | 完全禁用在线机翻，只用内置词典和正则（完全离线） |
| `CAPY_ZH_OVERLAY_DEBUG_DIR=<目录>` | 输出调试文件：`capture.bmp`、`ocr.json`、`fixed.json`、`overlay.json`。**包含屏幕截图和 OCR 原文，注意隐私** |
| `CAPY_ZH_FAKE_CAPY=0` / `=1` | 仅用于测试：强制模拟 Capy 未运行 / 正在运行 |
| `CAPY_ZH_FAKE_CAPY_FILE=<文件>` | 仅用于测试：根据文件是否存在模拟 Capy 启动/退出，便于验证运行时切换 |

本地数据目录：`%LOCALAPPDATA%\capy-zh-overlay\`

- `config.json`：快捷键、说明文字机翻开关、MyMemory 邮箱、译文字号、浮窗按钮字号、是否随 Capy 启动
- `state.json`：浮窗按钮位置与自动翻译开关状态
- `overlay.log`：启动、耗时、错误日志（不记录 OCR 全文）
- `cache.json`：MyMemory 返回的翻译缓存，避免重复请求
- `hint_shown`：首次启动说明已显示的标记；删除该文件后下次启动会再次显示说明

## 翻译策略

1. **内置词典**（约 2,410 条 UI 文案，来源为 `../capy-zh-extension/extension/dict.js` 并补充了桌面端 OCR 词条与 Capy 设置页/说明文字）——大小写不敏感，处理 `…`/`...`、弯直引号、冒号/问号/叹号后缀。
2. **OCR 文本修复**（`src/ocrfix.rs`）：
   - 去除行首/行尾噪声符号、全角标点归一化、清理英文行中误识的少量 CJK 字符；
   - 基于内置词典词表 + 常见英文词表修复 `l/i/1`、`0/o`、`5/s`、`8/b`、`6/g` 等 OCR 混淆；
   - 合并被 OCR 拆开的单词（`0 n` → `on`、`thi s` → `this`、`a ffe cts` → `affects`、`p r evl ew` → `preview`、`lnteg ratiO ns` → `integrations`）；
   - 对未知词做编辑距离纠错（`prevtew`/`prevjew` → `preview`、`brows` → `browser`、`ooks` → `looks`），并拆分粘连词（`Thoughtfor` → `Thought for`）；
   - 合并版本号/小数（`V4. 1` → `V4.1`、`112. 6M` → `112.6M`）。
3. **词典容错**：
   - 行首/行尾常见误识符号（如 `0`、`g`、`©`、`山`）会被尝试剥离；
   - 词典匹配忽略空格差异（`N ew thread` → `New thread`、`Set u p environment` → `Set up environment`），并尝试把 `0` 当作 `o`；
   - 4 词以上的行会尝试匹配"少了末尾 1–2 个词或末尾几个字符"的词典前缀（例如 `Runs a crew Of threads for`、`Runs a crew Of threads for yo` 都能匹配到 `Runs a crew of threads for you`）；
   - 对较长且 OCR 有少量错字的已知文案，会按词重叠率 + 编辑距离做**相似行匹配**（例如 tooltip 被 OCR 成 `Where a pre•ae•••v link opens on 3 plain click...` 仍能匹配到正确的词典译文）。
4. **正则规则**：相对时间（`5 minutes ago`、`in 2 hours`）、时长（`Worked for 2m 15s` → `耗时 2 分 15 秒`、`Worked for 5m 12S` 大小写不敏感、`Thought for 3s`、`Working for`、`Running for`、`Finished in`、`Failed after`）、数量（`12 files changed`、`1 2 files changed`、`3 projects`、`0 of 4`、`40M tokens`、`109 IM tokens`）、`Explored 2 files`（容忍 `l/I/1` 混淆）、`Edited/Editing <文件>` 等。
5. **MyMemory 机翻兜底**（可关）：
   - 短 UI 标签：长度 3–42 字符、2–6 个英文单词、首字母大写、无数字和代码符号；
   - 说明文字/长句（`translate_sentences=true`）：长度 2–220 字符、含小写字母、排除路径/URL/文件名/代码符号，允许常见标点、版本号（`V4.1`）、时长（`4s`）、`@`/`/` 等；
   - 每帧收集所有待翻译行，去重后最多 3 个线程并行请求 MyMemory；结果写入 `cache.json`；
   - 失败 3 次或配额用尽（429 / `quotaFinished` / 异常响应）后本次会话暂停机翻，词典/正则仍可用。
6. 含中日韩字符的行默认跳过，不翻译（避免把已是中文的内容再翻一遍）；英文行中误识的少量 CJK 噪声会先被清理。

重建词典：

```powershell
node scripts/build-dict.mjs
```

会读取同工作区的 `../capy-zh-extension/extension/dict.js`，合并补充词条后写入 `data/dict.json`（该文件通过 `include_str!` 编译进 exe，改完词典必须重新 `cargo build`）。`data/common-words.txt` 是 OCR 纠错用的常见英文词表。

## 构建

要求：Windows 10 1809+、Rust 工具链（本机为 `rustc 1.100.1`，`x86_64-pc-windows-gnu` 目标）。

```powershell
$self = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$self;$env:USERPROFILE\.cargo\bin;$env:PATH"
cd capy-zh-overlay
cargo build --release
```

产物：`target\release\capy-zh-overlay.exe`（release 为 Windows 子系统、无控制台窗口，已复制一份到 `dist\capy-zh-overlay.exe`）。

### 本机构建环境说明

- Cargo 依赖通过 `rsproxy.cn` 镜像拉取，配置见 `.cargo/config.toml`。
- 本机 rustup 1.100 的 `x86_64-pc-windows-gnu` 自带的 `self-contained` 目录默认缺少 GNU `as.exe`，导致 `windows-*` crate 的 raw-dylib 导入库生成失败（`dlltool: CreateProcess`）。已从 MSYS2 的 `mingw-w64-x86_64-binutils 2.47` 提取 `as.exe` 放到上述 `self-contained\as.exe`（与 `dlltool.exe` 同目录）。换机器构建时：要么安装 MSVC 生成工具改用 `x86_64-pc-windows-msvc`，要么同样补一个 GNU `as.exe` 到该目录。
- 运行期不需要 Rust、MinGW 或任何额外 DLL；exe 是独立可执行文件。

## 本机实测记录（Windows 11 Pro 26300，150% DPI，物理屏幕 1920×1080）

- **Capy 桌面端实测**：`PrintWindow` 捕获 1920×1008 约 18–21 ms；Windows OCR 识别器为 `zh-Hans-CN`（系统未装 en-US OCR 包，但可识别英文），识别 46–49 行约 222–297 ms；词典/正则路径约 170–260 ms，生成 27–28 个中文覆盖块（船长、新建船长、线程、完成设置、连接 GitHub、提交你的第一个 PR、初始化环境、连接 Slack 或 Linear、探索了 N 个文件、思考了 N 秒、耗时 N 分 N 秒、使用 DeepSeek V4.1 Flash 和 Gemini 4 Neon 构建、询问任何问题，使用 @ 提及，使用 / 输入命令、11200 万 tokens 等）。
- **说明文字与样式实测**（release 版，模拟 Capy Settings 的深色测试窗口，含长说明句、侧栏标签、按钮和 WinForms ToolTip）：
  - `PrintWindow` 捕获 1656×1021 约 58–85 ms，OCR 15 行约 97–151 ms；14 个补丁端到端约 170–250 ms（说明文字命中词典/相似行匹配，无需等待网络）；
  - 侧栏 `General / Referrals / Experiments / Integrations / API / Import / Agent / Input` 均翻译为中文；说明文字 `Manage how Capy looks and behaves on this device.`、`Where a preview link opens on a plain click; modifier clicks always use the system browser`、`Choose how links open when you click them in a preview.`、`This setting only affects the desktop app. Changes are saved automatically.` 均翻译为中文；
  - 截图确认译文块无边框、直角、常规字重，前景色保留原灰色，背景色与原深色面板融合，不再出现圆角卡片/描边。
- **输入框排除实测**：
  - 在测试窗口中放置一个包含英文 `This is typed text in the input box` 的 TextBox，UIA 找到 1 个 Edit 控件；OCR 识别到 3 行，其中输入框行被跳过（`fixed.json` 中为空），只生成说明文字和按钮 2 个补丁；
  - 通过 `WM_SETTEXT` 把输入框内容改为 `Typing new text here` 后，自动模式没有触发重翻（输入框区域已从指纹排除），浮层补丁保持不变；
  - Capy 主窗口实测 UIA 找到 1 个 `Edit [Message]` 控件，输入框占位文字 `Ask anything, @ to mention, / for commands` 不再被翻译。
- **Tooltip 实测**：
  - 鼠标悬浮按钮后，自动模式检测到 `page changed`，捕获 18 行（含 tooltip 文本），生成 17 个补丁，约 220–250 ms；
  - tooltip 被 OCR 误识为 `Where a pre•ae•••v link opens on 3 plain click: modifier clicks always use the system brows`，经 OCR 修复 + 相似行匹配后仍得到正确译文「预览链接在普通点击时的打开方式；按住修饰键点击始终使用系统浏览器」；
  - 译文块扩展到整个 tooltip 区域并覆盖原英文，背景采样为 tooltip 浅黄色；鼠标移开后自动检测到 `page changed`，tooltip 补丁消失，恢复 14 个补丁。
- **浮窗按钮与自动翻译实测**（release 版，两个测试窗口）：
  - 浮窗按钮显示在右下角（160×44 物理像素），点击后切换为蓝色「自动翻译 开」，点击/拖动不抢焦点（前台窗口句柄保持不变）；
  - 开启后自动翻译当前窗口；修改窗口标题并新增内容后自动检测到 `window title changed` / `page changed` 并重新翻译；切换到另一个窗口后自动隐藏旧浮层并翻译新窗口；
  - 再次点击按钮关闭自动翻译后浮层隐藏，继续修改页面不再触发自动翻译；拖动按钮位置并写入 `state.json`。
- **窗口样式实测**：`layered=True transparent=True noactivate=True toolwindow=True topmost=True`，前台窗口句柄和焦点保持不变；切换前台窗口/目标窗口变化时自动隐藏。
- 注意：`WinHttpOpen` 使用 `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY` 在本机返回 `ERROR_INVALID_PARAMETER(87)`，代码会自动回退到直连（`WINHTTP_ACCESS_TYPE_NO_PROXY`）并在本次运行中缓存直连模式，日志中只提示一次，属正常现象。

## 已知限制

- **OCR 准确率限制**：系统只安装了 `zh-Hans-CN` OCR 语言包，对很淡的灰色小字（如 agent 操作状态行、部分说明文字）可能整行漏识或把英文词认错（例如 `preview` → `pre•ae•••v`、`a` → `3`、`the` → `廿`）；虽然 OCR 修复 + 相似行匹配能纠正不少已知文案，但未知长句的机翻质量仍受 OCR 原文影响。彩色按钮文字已通过区域补偿改善，但非常规形状/渐变背景的按钮仍可能漏识。安装 en-US OCR 语言包可能改善，后续也可换 RapidOCR/PaddleOCR ONNX。
- **长句机翻质量**：说明文字/长句通过 MyMemory 逐行翻译，中文语序和术语可能不够自然；已知 Capy 文案优先走词典/相似行匹配，质量更好。MyMemory 匿名免费配额有限（约 5000 字符/天），配额用尽后会暂停机翻；可在 `config.json` 填 `mt_email` 提高配额，或设 `translate_sentences=false` 只翻 UI 标签。
- **弹窗捕获范围**：只合成**同进程**、z-order 在目标窗口之上、可见的顶层弹窗（tooltip、菜单、popup）。其他进程的悬浮窗/输入法候选窗/系统通知不会被捕获；`PrintWindow` 对某些 GPU/DRM 窗口可能返回空白，此时回退到屏幕 `BitBlt`，如果目标被其他窗口遮挡，回退截图会包含遮挡内容。
- **输入框排除依赖 UIA**：通过 UI Automation 的 Edit 控件矩形跳过输入框；如果某个应用不暴露 UIA 树或把输入框实现为非 Edit 控件，输入框内的文字仍可能被 OCR 翻译。Capy 桌面端实测会暴露 `Edit [Message]`，可正常排除。UIA 查询在翻译线程中执行，通常增加几十毫秒；查询失败时自动跳过，不影响其他翻译。
- 浮层背景是采样纯色块，遇到渐变、图片或半透明背景可能有轻微色差；长译文会缩小字号并用省略号截断。
- 仅作用于当前**前台顶层窗口**的客户区及同进程弹窗；不覆盖任务栏、其他显示器上的窗口；窗口移动/缩放后自动隐藏，需要重新触发。
- 自动翻译每约 350–400 ms 轮询一次，`PrintWindow` 捕获约 18–85 ms/次，会有少量 CPU 占用；变化检测基于粗粒度指纹，极小区域的变化可能低于阈值。
- 浮窗按钮始终置顶显示，暂不支持隐藏按钮（退出程序即可）；托盘图标使用系统信息图标，Windows 11 可能将其收进 `^` 溢出区。
- 开启「随 Capy 启动」时，退出浮层（退出热键/菜单「退出」）只会结束浮层窗口，后台守护进程仍会保留，以便下次 Capy 启动时重新拉起浮层；如需彻底退出，请先在右键菜单取消「随 Capy 启动」，再退出浮层，或在任务管理器结束 `capy-zh-overlay.exe`。
- 修改 `config.json` 后需要重启程序生效；暂未做设置窗口和开机自启。
- 配置的翻译热键若全部被其他程序占用会导致启动失败（release 版本弹窗提示，详情看 `overlay.log`）。

## 后续路线

1. 设置窗口（可视化改热键、透明度、开机自启、说明文字机翻开关、MyMemory 邮箱、离线模式开关）与自定义托盘/浮窗图标。
2. 更智能的自动模式：按窗口/区域增量 OCR、脏区重绘、滚动跟随、窗口移动时浮层跟随。
3. 识别率：优先尝试 en-US OCR 包，或集成 RapidOCR ONNX 本地模型；对已知文案继续扩充词典/相似行匹配。
4. UIA 辅助：用控件位置/名称校验 OCR 框，过滤聊天正文与代码块，降低误翻。
5. 多显示器、窗口遮挡、权限提升窗口与安装包/签名。
