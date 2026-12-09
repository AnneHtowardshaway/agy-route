---
trigger: model_decision
description: "代理桥 Fail-Closed 隔离、切号/重启前出口 TLS 预检、宿主命名与接口契约冻结、跨平台双端编译与 AppSettings 兼容规范。当修改 src/bridge/、src/core/{switcher,process,quota,oauth,models,storage,mcp_*,cli_*,autoswitch,fingerprint,vscdb}、src/daemon/ 或 src/cli.rs 时激活并读取。"
---

# 核心代理路由、切号隔离与跨平台工程红线

## 一、核心模块职责速览

- `src/bridge/`：本地单号代理桥（`:109XX`）与 `:18921` 三路智能分流引擎（`listener.rs`、`split.rs`、`upstream.rs`、`probe.rs` 无凭据 Google API TLS 预检）。
- `src/core/`：账号模型与 SQLite 存储（`models.rs`、`storage.rs`）、OAuth 与配额轮询（`oauth.rs`、`quota.rs`、`autoswitch.rs`）、切号与进程管理（`switcher.rs`、`process.rs`、`fingerprint.rs`、`vscdb.rs`）、多平台导入（`importer.rs`）、MCP Server/Runner/Config（`mcp_*.rs`）、CLI Shim/Statusline（`cli_*.rs`）。
- `src/daemon/`：后台守护、定时控制面调度与 `127.0.0.1` 回环 HTTP 控制接口。

---

## 二、Fail-Closed 隔离与出口 TLS 预检门禁

1. **严守 Fail-Closed**：单号代理桥（`:109XX`）与 `:18921` 三路分流的“账号出口”列（Google / Antigravity 核心域名及公网纯 IP）必须严格保持 **Fail-Closed**；上游代理异常或不可达时直接阻断，**严禁**静默回退为本机直连、前置跳板或其他账号出口。
2. **改写凭据/关停窗口前必做预检**：在启动、托管重启、桌面端切号（非 `--force`）或 MCP Worker 暂借系统 Keyring **关闭运行中客户端进程或改写系统 Keyring 之前**，必须先经目标本地端口执行无凭据 Google API TLS 预检（`src/bridge/probe.rs::preflight_google_api_via_port`，探测 `daily-cloudcode-pa.googleapis.com`）。
3. **预检失败无损止损**：预检失败必须立即中止，保留用户现有窗口与凭据零改动，并通过 `Store::update_proxy_preflight_status` 轻量回写 `last_error`（**严禁**使用全量 `update_proxy_probe` 覆写清空既有的 `last_egress_ip`、`hk_redirected`、`latency_ms` 或 `socks5_ok`）。

---

## 三、宿主客户端命名边界与契约冻结

1. **用户可见文案严格区分两款独立应用（禁止混称）**：
   - **`Antigravity`**（源码 `SwitchTarget::Classic`，如 `/Applications/Antigravity.app`）：Antigravity 2.x 桌面主程序；UI 按钮、Toast、日志标签与 CLI 说明统一称为 `Antigravity`（紧凑按钮用 `当前应用` / `切应用`）。
   - **`Antigravity IDE`**（源码 `SwitchTarget::Ide`，如 `/Applications/Antigravity IDE.app`）：仅在专门指向 `SwitchTarget::Ide` 的路径配置与提示中使用 `Antigravity IDE`。
2. **外部契约 100% 向后兼容**：既有 CLI 子命令名（`launch-ide`、`ide takeover`、`--launch-ide`）、本地 HTTP 控制路径（`/api/ide/*`）与 SQLite 字段名保持向后兼容，不随展示文案更名破坏外部调用。

---

## 四、配置兼容、轻量状态指令与跨平台边界

1. **`AppSettings` 向后兼容**：`AppSettings` 以 JSON 持久化于 SQLite，所有新增字段必须附带 `#[serde(default)]` 以无损兼容旧库。
2. **禁滥用重型 `SaveSettings`**：高频纯状态开关（如隐私遮蔽、MCP 止损线/白名单、Web 桥接轻量偏好）应使用专用轻量 `BackendCmd`（如 `SetPrivacyMask`），避免触发 `:18921` 路由重载与 CLI shims 重写。
3. **双端条件编译完整**：修改系统能力模块（托盘、Keyring、加密存储、进程管理、自启、启动器、文件夹选择器、CLI Shim、路径与权限）时，必须确保 `#[cfg(windows)]` 与 `#[cfg(target_os = "macos")]` 双端条件编译完整。
4. **合规零侵入边界**：不篡改官方 Antigravity 客户端二进制，不修改用户全局系统代理，核心二进制（`agy-route` / `agy-route-cli`）不引入外部 Node.js / Python 运行时硬依赖。
