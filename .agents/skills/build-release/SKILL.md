---
name: build-release
description: 构建 win-screen-translator release exe、计算 sha256、打 tag vX.Y.Z、创建 GitHub Release 并上传附件、核对资产 digest。发布新版本时使用。
---

# 构建并发布 win-screen-translator

本技能记录已验证的发布流程（0.2.11 / 0.2.12 均按此发布）。发布前确认工作区干净、`main` 与 `origin/main` 同步，且 `gh auth status` 已登录 `renp666`。

## 1. 准备版本

1. 修改 `Cargo.toml` 的 `version`（按递增规则，例如 `0.2.12` → `0.2.13`）。
2. 更新 `README.md`：顶部新增 `## X.Y.Z 升级亮点` 段落，并同步「安装 / 下载」里的 Release 链接。
3. 如改动过词典，先运行 `node scripts/build-dict.mjs`（`data/dict.json` 通过 `include_str!` 编译进 exe）。

## 2. 构建与测试

本机使用 `x86_64-pc-windows-gnu` 工具链时，先把 GNU `self-contained` 目录加入 `PATH`（提供 `as.exe` / `dlltool.exe`）：

```powershell
$self = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "$self;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
cargo test --release
```

确认 `cargo test` 全部通过、`cargo build --release` 无错误。

## 3. 更新 dist 并计算 sha256

```powershell
Copy-Item target\release\win-screen-translator.exe dist\win-screen-translator.exe -Force
sha256sum dist/win-screen-translator.exe
```

记录输出的 64 位十六进制摘要（下文记为 `<SHA256>`）。确认 `dist/win-screen-translator.exe` 与 `target/release/win-screen-translator.exe` 字节一致。

## 4. 提交并推送 main

```bash
git status --short
git add Cargo.toml Cargo.lock README.md src dist/win-screen-translator.exe
git commit -m "release: vX.Y.Z <一句话摘要>"
git push origin main
```

提交信息沿用现有风格：`release: vX.Y.Z <中文摘要>`。确认 `git rev-parse HEAD` 与远端一致。

## 5. 打 tag 并创建 GitHub Release

```bash
git tag vX.Y.Z
git push origin vX.Y.Z
gh release create vX.Y.Z dist/win-screen-translator.exe \
  --title "vX.Y.Z" \
  --notes-file release-notes.md
```

- 附件名固定为 `win-screen-translator.exe`（`gh` 默认使用文件名）。
- `release-notes.md` 写本次升级亮点、实测记录和 `SHA256: <SHA256>`；发布后删除临时 notes 文件，不要提交。
- 如果 `gh` 不可用，可用 GitHub API（`POST /repos/renp666/win-screen-translator/releases`，`tag_name: vX.Y.Z`，再 `POST uploads.github.com/.../assets?name=win-screen-translator.exe`）完成同样步骤。

## 6. 核对资产 digest

```bash
gh release view vX.Y.Z --json tagName,assets
```

或直接查 API：

```bash
curl -sL https://api.github.com/repos/renp666/win-screen-translator/releases/tags/vX.Y.Z \
  | grep -E '"name"|"size"|"digest"'
```

确认：

- 资产 `win-screen-translator.exe` 的 `digest` 为 `sha256:<SHA256>`，与本地 `sha256sum dist/win-screen-translator.exe` 完全一致；
- 资产 `size` 与本地文件大小一致；
- Release 页面 `https://github.com/renp666/win-screen-translator/releases/tag/vX.Y.Z` 可访问。

## 7. 收尾

- 用新 exe 启动一次，检查 `%LOCALAPPDATA%\win-screen-translator\overlay.log` 出现 `win-screen-translator X.Y.Z starting (dict entries: ...)`。
- 清理临时脚本、notes 文件和调试截图，不要把 `release-notes.md`、`.scratch/`、`*.log` 提交进仓库。
- 在报告里写明：提交 SHA、Release 链接、附件 SHA256 与 digest 核对结果。
