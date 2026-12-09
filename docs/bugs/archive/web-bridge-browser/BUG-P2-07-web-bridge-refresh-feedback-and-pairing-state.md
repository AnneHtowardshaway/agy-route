# BUG-P2-07：Web 桥接「刷新状态」点击零反馈、配对中间态不可见且 NativeHost 启动器未读清单权威路径

- **级别**：`P2`
- **状态**：`RESOLVED`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/ui/gemini_bridge_view.rs:553-566`、`src/daemon/mod.rs:1729-1731`、`src/core/gemini_bridge.rs:194-220`、`src/core/gemini_bridge.rs:446-480`
- **发现日期**：`2026-12-10`

## 实证依据

1. **「刷新状态」按钮无任何视觉反馈与结果提示**：
   - `src/ui/gemini_bridge_view.rs:553-559` 中右上角「刷新状态」（`#gb-btn-refresh`）点击后仅派发 `BackendCmd::LoadAll`；
   - `src/daemon/mod.rs:1729-1731` 处理 `LoadAll` 时静默执行全量状态快照广播，既无按钮加载旋转/禁用态，也无 `ToastOk` 结果回执（对比 `BackendCmd::DetectEnvironment` 完成后会明确弹出刷新提示）。当 `paired_connections` 未变化时，界面无任何像素级响应，用户直观感知为“按钮点击完全失效”。
2. **OAuth 三段握手中间态盲区、UI 文案误导与配对码输入容错不足**：
   - Gemini Bridge 采用三段式 OAuth 配对：`POST /register`（写 `client`）→ `GET /authorize` + 本机 `approve`（写 `pending` 并渲染无样式 HTML `<h1>Approved on this computer</h1>` + `<a href="?continue=1">Continue to application</a>`，TTL 缩为 180s）→ 用户**必须手动点击 `Continue to application`** 回跳 Google 并完成 `POST /token` 换取 `refresh` 令牌后，`connections` 计数才从 `0` 变为 `1`。
   - `src/ui/gemini_bridge_view.rs` 配对输入框占位符写有 `（配对后自动点亮灵动岛）`，极易误导用户在点击「批准网页配对码」并看到网页显示 `Approved on this computer` 后以为流程已结束、漏点下方裸链接 `Continue to application`，导致单据在 180s 后过期并被定时清理（`purge_expired`），始终停留在 `已配对 0`。
   - 当存在待点击 `Continue` 的 `pending(approved=true)` 单据时，顶部徽标仍仅展示静态 `已配对 0`，无法提示用户“本机已放行，请回浏览器点击 Continue to application 完成最后一步绑定”。
   - 此外，`src/core/gemini_bridge.rs:446-453` 严苛拒绝任何含空白字符或 URL 前缀的输入，若用户粘贴 `/owner/<ticket>` 完整确认链接或 `gemini-bridge approve <ticket>` 整行文本会直接报错。
3. **`detect_native_host_launcher` 未读取 Native Messaging 清单权威 `path`**：
   - `src/core/gemini_bridge.rs:194-220` 仅硬编码探测 `<state_dir>/native-host` 与 `<state_dir>/install/venv/bin/gemini-bridge-native-host`，未优先解析 `expected_native_manifest_path()`（`com.geminibridge.host.json`）中的 `"path"` 字段及 `~/.local/bin/gemini-bridge-native-host`。在自定义 `GEMINI_BRIDGE_INSTALL_DIR` 场景下会导致 `native_manifest_installed = true` 但 `call_native_host_v1` 静默回退 `paired_connections = 0`。

## 风险与影响

- 用户点击「刷新状态」得不到任何加载或完成反馈，易误判桌面端 UI 假死或事件断连。
- OAuth 配对卡在浏览器回跳阶段（如误在系统默认浏览器打开确认页而非隔离 Camoufox，或漏点 `Continue to application` 导致 180s 单据过期）时缺少诊断提示，排障成本高。

## 低副作用修复方案

1. 新增专用命令 `BackendCmd::RefreshGeminiBridgeStatus`（或在刷新动作上绑定轻量 `refreshing` 旋转态 + 明确 `ToastOk` 状态摘要，例如提示当前在线端口、已配对连接数以及是否存在待浏览器点击 `Continue` 的挂起配对单据）。
2. 在 `approve_pairing_code` 中支持从完整 `/owner/<ticket>` URL 或 `gemini-bridge approve <ticket>` 文本中提取合法的 32/48 位配对码（`[A-Za-z0-9_-]{32}|[0-9a-f]{48}`）。
3. 在 `detect_native_host_launcher` 中优先解析已安装的 Native Messaging 清单 JSON `"path"` 字段，并补充 `~/.local/bin/gemini-bridge-native-host` 候选路径。

## 可检查验收标准

1. 点击「Web 桥接」右上角「刷新状态」时有明确视觉反馈（Toast 提示最新探测到的端口、已配对数与待完成回跳提示）。
2. 向 `approve_pairing_code` 传入纯配对码、`/owner/<ticket>` URL 或 `gemini-bridge approve <ticket>` 均能正确提取单据并完成校验（含单测覆盖）。
3. `cargo test` 全绿且不中断当前正在运行的受管隧道会话。

## 修复与归档记录

- **解决日期**：`2026-12-10`
- **关联计划**：`Plan 005 (005-fix-web-bridge-refresh-and-multi-profile-pairing)`
- **核心改动文件**：
  - `src/core/gemini_bridge.rs`（新增 `extract_pairing_ticket`、`parse_native_manifest_launcher_path`、`inspect_owner_pairing_progress` 只读统计 `owner.sqlite3` 待批准/待回跳计数）
  - `src/daemon/mod.rs`（新增 `BackendCmd::RefreshGeminiBridgeStatus` 实时刷新并输出诊断 `ToastOk`）
  - `src/ui/workspace.rs`、`src/ui/gemini_bridge_view.rs`（增加 `gb_refreshing` 防抖文案、顶部胶囊待点 `Continue` 琥珀色高亮徽标、配对栏下方醒目操作横幅及准确占位符文案）
  - `src/cli.rs`、`docs/web-bridge-manual.md`
- **实测验收结果**：
  - 静态检查：`DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo check --all-targets --locked` 零错误通过；
  - 单元测试与回环 E2E：`DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo test --locked` **130 passed, 1 ignored**（含 `gemini_bridge` 模块 8 项单测全绿）；
  - Release 构建与 macOS 打包：`cargo build --release --locked` 与 `./scripts/package-macos.sh --skip-build` 成功输出并签名 `dist/agy-route.app`、`.dmg` 与 `portable.zip`；
  - 本机实测：`./target/release/agy-route-cli bridge status --json` 在不断开在线 `:47645` 隧道的前提下正确返回 `pending_pairing_waiting_approve` 与 `pending_pairing_waiting_continue`；桌面 GUI 新包待用户退出当前菜单栏旧实例或重开新包后在窗口交互复核（Windows 分支 `未验证`）。

