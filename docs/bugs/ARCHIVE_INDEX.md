# agy-route 已解决 BUG 历史归档台账（`ARCHIVE_INDEX`）

> 本文件仅记录已修复并通过真实测试/宿主验证移入 `docs/bugs/archive/` 的历史条目；排查新 BUG 或新增条目时**无需阅读本文件**。

| 编号 | 级别 | 所属模块 | 摘要 | 解决日期 | 关联 Plan / Commit | 归档详情 |
| :--- | :---: | :--- | :--- | :---: | :--- | :--- |
| `BUG-P1-08` | **P1** | `proxy-routing` | 切换分流模式（`split -> global`）或切号时统一切断 `account` / `hop` / `direct` 全部长连接 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-08](archive/proxy-routing/BUG-P1-08-hop-direct-keepalive-leak.md) |
| `BUG-P1-09` | **P1** | `web-bridge-browser` | 消除 `OpenOAuthInBrowser` 死分支并补齐全部隔离 Camoufox 窗口启动前 Google API TLS 预检与轻量落库 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-09](archive/web-bridge-browser/BUG-P1-09-oauth-browser-missing-preflight.md) |
| `BUG-P1-10` | **P1** | `ui-ci-engineering` | `.gitignore` 追加 `/docs/plans/` 防止本地研发过程资产误提交 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-10](archive/ui-ci-engineering/BUG-P1-10-gitignore-docs-plans-leak.md) |
| `BUG-P1-13` | **P1** | `mcp-concurrency` | MCP `spawn_job` 改写全局 Keyring 前补齐无凭据 Google API TLS 出口预检与 Fail-Closed 阻断 | `2026-12-09` | Wave 1 止损修复 | [BUG-P1-13](archive/mcp-concurrency/BUG-P1-13-mcp-missing-tls-preflight.md) |
