# BUG-P1-04：`agyr next` 跳过预检并经 `/api/reload` 间接热切 `:18921`；`agyr-<alias>` 2.5s 盲等与信号残留

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤（含触发链路纠偏）`
- **核心源码定位**：`src/cli.rs:811-825, 960-995, 1957-1978`、`src/core/switcher.rs:111, 173, 362-368`、`src/daemon/mod.rs:910-916`
- **推荐修复波次**：`Wave 1`

## 实证依据（含精确链路纠偏）
1. **`agyr next` 间接跨号串 IP 链路**：`cli.rs:811-822` 传入 `SwitchTarget::Agy` + `force_if_agy_running: true`，首先跳过了 `switcher.rs:111` 的 Google TLS 出口预检与 `173` 的验封门禁；虽然 `perform_account_switch` 自身（`switcher.rs:362`）在桌面端运行时未动 `:18921`，但**第 `823` 行紧接着调用了 `POST /api/reload`**（同理 `agy-route-cli use --target agy` 在 `cli.rs:1977` 调了 `notify_gui_reload`）。守护进程收到 `/api/reload` 后（`daemon/mod.rs:915`）无条件调用 `sync_ide_route_to_active_account`，读取刚被改写的全局 Keyring 并将正在运行的旧账号桌面端的 `:18921` 出口直接热切到新账号代理 IP。
2. **`agyr-<alias>` 盲等与 Ctrl+C 漏洞（纠偏）**：`cli.rs:960` 实际已挂载 `KeyringLeaseGuard`（含崩溃恢复文件），但存在两处真漏洞：① `982-987` 行未校验 CLI 认证完成日志，仅硬编码 `recv_timeout(2500ms)` 盲等还原，冷启动超过 2.5s 即读错主号凭据走别名出口；② 2.5s 窗口内按 `Ctrl+C`（`SIGINT`/`SIGTERM`）进程直接终止不执行 Rust `Drop`，导致全局 Keyring 滞留在别名账号。

## 风险与影响
在终端操作 `agyr next` 或 `agyr-<alias>` 会直接引发运行中桌面端跨号串 IP，或使全局系统 Keychain 被残留污染。

## 低副作用修复方案
1. 当检测到 `Antigravity` / `Antigravity IDE` 正在运行时，禁止 `agyr next` 或 `use --target agy` 直接覆写全局共享 Keyring（提示改用短租约隔离或连同桌面端一起切换）；
2. 修复 `/api/reload`（见 `BUG-P1-05`），严禁对运行中桌面端做跨账号 `:18921` 路由热切；
3. `agyr-<alias>` 复用 `mcp_runner` 的日志文件握手确认机制替代 2.5s 盲等，并注册 `tokio::signal::ctrl_c` / `SIGTERM` 处理器确保退出前立即执行 `lease.restore()`；无参 `agyr` 启动前补齐 `preflight_google_api_via_port`。

## 可检查验收标准
桌面端运行账号 A 时，在终端运行 `agyr next` 或 `agyr-b` 并在 1s 内按 `Ctrl+C`，验证系统 Keychain 仍为账号 A，且 `:18921` 绑定出口未漂移至账号 B。
