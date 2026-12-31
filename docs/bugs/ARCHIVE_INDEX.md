# agy-route 已解决 BUG 历史归档台账（`ARCHIVE_INDEX`）

> 本文件仅记录已修复并通过真实测试/宿主验证移入 `docs/bugs/archive/` 的历史条目；排查新 BUG 或新增条目时**无需阅读本文件**。

| 编号 | 级别 | 所属模块 | 摘要 | 解决日期 | 关联 Plan / Commit | 归档详情 |
| :--- | :---: | :--- | :--- | :---: | :--- | :--- |
| `BUG-P1-08` | **P1** | `proxy-routing` | 切换分流模式（`split -> global`）或切号时统一切断 `account` / `hop` / `direct` 全部长连接 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-08](archive/proxy-routing/BUG-P1-08-hop-direct-keepalive-leak.md) |
| `BUG-P1-09` | **P1** | `web-bridge-browser` | 消除 `OpenOAuthInBrowser` 死分支并补齐全部隔离 Camoufox 窗口启动前 Google API TLS 预检与轻量落库 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-09](archive/web-bridge-browser/BUG-P1-09-oauth-browser-missing-preflight.md) |
| `BUG-P1-10` | **P1** | `ui-ci-engineering` | `.gitignore` 追加 `/docs/plans/` 防止本地研发过程资产误提交 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-10](archive/ui-ci-engineering/BUG-P1-10-gitignore-docs-plans-leak.md) |
| `BUG-P1-13` | **P1** | `mcp-concurrency` | MCP `spawn_job` 改写全局 Keyring 前补齐无凭据 Google API TLS 出口预检与 Fail-Closed 阻断 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-13](archive/mcp-concurrency/BUG-P1-13-mcp-missing-tls-preflight.md) |
| `BUG-P2-07` | **P2** | `web-bridge-browser` | Web 桥接「刷新状态」增加加载与诊断 Toast、只读感知待点 `Continue` 中间态并支持从 URL/命令行提取配对码 | `2026-12-10` | Plan 005 | [BUG-P2-07](archive/web-bridge-browser/BUG-P2-07-web-bridge-refresh-feedback-and-pairing-state.md) |
| `BUG-P2-08` | **P2** | `web-bridge-browser` | 隔离 Camoufox 窗口灵动岛按单 Profile + `origin` 独立维护配对状态，并高亮区分已批准待点 `Continue` 中间态 | `2026-12-10` | Plan 005 | [BUG-P2-08](archive/web-bridge-browser/BUG-P2-08-multi-profile-island-global-pairing-state-confusion.md) |
| `BUG-P1-19` | **P1** | `mcp-concurrency` | MCP 写入模式 Worker 按 git 仓库加跨进程单写者接力租约，冲突即拒绝并返回持有者 `job_id`，崩溃 / 超龄自动回收 | `2026-12-10` | 未提交（工作区） | [BUG-P1-19](archive/mcp-concurrency/BUG-P1-19-mcp-write-worker-no-repo-lease.md) |
| `BUG-P1-15` | **P1** | `web-bridge-browser` | `GeminiBridgeSupervisor` 接入 `process_group(0)` + `ProcessTreeGuard` 整树回收，`cli.rs` `bridge serve\|tunnel` 补齐 `SIGTERM` 优雅停机（零孤儿） | `2026-12-31` | 未提交（工作区） | [BUG-P1-15](archive/web-bridge-browser/BUG-P1-15-gemini-bridge-orphan-cloudflared.md) |
| `BUG-P1-21` | **P1** | `ui-ci-engineering` | 收紧 `native-bindings.js` 的 `UP` 参数签名头匹配，消除 `Antigravity 2.43.1` `wW`/`SJc` 冲突并恢复原生增强注入 | `2026-12-31` | 未提交（工作区） | [BUG-P1-21](archive/ui-ci-engineering/BUG-P1-21-antigravity-243-cdp-up-collision.md) |
