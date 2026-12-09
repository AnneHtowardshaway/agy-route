# BUG-P2-05：空配额快照绕过 MCP 额度止损线，且 MCP / Web 桥接 UI 轻量开关滥用 `SaveSettings`

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`mcp-concurrency`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/mcp_runner.rs:483-495, 576-577`、`src/ui/mcp_view.rs:149, 198, 298, 853, 929, 975, 1020, 1047`、`src/ui/gemini_bridge_view.rs:192, 827, 849`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 3`

## 实证依据
1. **空配额绕过止损线**：`check_mcp_account_policy`（`mcp_runner.rs:483-495`）与 `list_dispatchable_accounts`（`576-577`）仅在 `account_min_effective_quota_pct` 返回 `Some(min_pct)` 且 `min_pct <= floor` 时触发额度保护；新导入但从未拉取过配额（`acc.quota == None`）的账号返回 `None`，会被直接放行参与 MCP 调度。
2. **UI 轻量开关滥用重型 `SaveSettings`**：在 `mcp_view.rs` 点击止损线胶囊、暴露模式、单个白名单卡片或只读开关，以及在 `gemini_bridge_view.rs` 切换审批等待秒数、自动挂载扩展或隧道代理开关时，全部发送了重型 `BackendCmd::SaveSettings(w.settings.clone())`。而 `SaveSettings` 在 `src/daemon/mod.rs:1801-1818` 会触发 `:18921` 路由重载与全量 CLI shims 重写（违背“高频纯状态开关应使用专用轻量 `BackendCmd`”规范，且叠加触发 `BUG-P1-05` 风险）。
3. **客户端名称微瑕**：`mcp_view.rs:1047` 卡片标题为 `"Antigravity IDE / CLI"`，但目标路径 `~/.gemini/config/mcp_config.json` 实际同时覆盖 `Antigravity` 2.x 桌面主程序与 CLI。

## 风险与影响
未测配额的耗尽号可能被 MCP 误派发；用户在 MCP 或 Web 桥接页点击任意小开关都会引起后台重写 CLI shims 及非预期的 `:18921` 路由同步。

## 低副作用修复方案
1. 为 MCP 策略与 Web 桥接偏好新增专用轻量 `BackendCmd`（如 `UpdateMcpPolicy` / `UpdateGeminiBridgePrefs`），仅原子落库并广播快照，不触发 `:18921` 路由重载与 CLI shims 重写；
2. 明确 `quota == None` 账号在开启 `mcp_quota_floor_pct > 0` 时的保守策略（标记为“待刷新配额”或默认不纳入自动 `"next"` 候选）；
3. 将 `mcp_view.rs:1047` 标题调整为 `"Antigravity / CLI"` 以对齐宿主命名边界。

## 可检查验收标准
在 `mcp_view` 与 `gemini_bridge_view` 切换止损线、白名单与开关时，后端仅执行 SQLite 设置更新，零 CLI shims 磁盘写入且零 `:18921` 路由热重载调用。
