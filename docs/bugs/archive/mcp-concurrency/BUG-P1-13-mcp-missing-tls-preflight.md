# BUG-P1-13：MCP `spawn_job` 改写全局 Keyring 前仅探活本地 TCP 端口，漏做 Google API TLS 出口预检

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`mcp-concurrency`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/mcp_runner.rs:647-682, 798-845`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 1`

## 实证依据
`McpJobManager::spawn_job`（`mcp_runner.rs:650-664`）仅通过 `is_local_port_open(single_port)` 执行 `TcpStream::connect_timeout(127.0.0.1:109XX, 200ms)` 判断本地桥接端口是否监听，未调用 `preflight_google_api_via_port`。只要 `agy-route` 守护进程在线，本地 `:109XX` 端口恒为开启态；当上游节点断流且目标账号的 `access_token` 剩余寿命 `≥ 50 分钟`（跳过 `669` 行的预刷新请求）时，代码直接进入 `799-845` 行的 `CrossProcessKeyringLock` 改写全局系统 Keychain，并拉起 `agy` CLI 盲等 `AUTH_HANDSHAKE_TIMEOUT_MS`（`14_000ms`）超时失败后才还原 Keyring。

## 风险与影响
违背“改写系统 Keyring 前必须执行无凭据 Google API TLS 出口预检”的核心安全红线；遇到断流节点时白白污染并锁死全局系统 Keyring 长达 14 秒，显著放大与运行中桌面端的凭据竞态窗口。

## 低副作用修复方案
在 `spawn_job` 确认本地 `:109XX` 端口开放之后、进入 Token 预刷新与 `CrossProcessKeyringLock` 改写系统凭据之前，调用 `crate::bridge::probe::preflight_google_api_via_port(single_port, ...)`；预检失败时直接 Fail-Closed 中止派发，并调用 `Store::update_proxy_preflight_status` 轻量回写 `last_error`（不触碰系统 Keyring）。

## 可检查验收标准
将目标副号绑定到不可达上游代理且保持其本地 Token 满血（剩余 `>50m`），调用 `agy_run` / `agy_spawn` 验证在进入 `KeyringLeaseGuard` 之前即被 TLS 预检拦截返回明确报错，全局系统 Keychain 零改写。

## 修复与归档记录
- **解决日期**：`2026-12-09`
- **关联计划 / Commit**：Wave 1 止损修复（待提交工作区）
- **核心改动文件**：`src/core/mcp_runner.rs`
- **实测验收结果**：
  - 在 `McpJobManager::spawn_job` 确认专属单号端口 `:109XX` 监听在线后、进入 Token 预刷新与 `CrossProcessKeyringLock` 改写全局 Keyring 之前，接入 `preflight_mcp_proxy_port` 执行无凭据 Google API TLS 预检；
  - 预检失败时通过轻量 `Store::update_proxy_preflight_status` 回写 `last_error`（保留既有 `last_egress_ip` 与 `hk_redirected`）并直接 Fail-Closed 返回明确报错，零触碰系统 Keyring；
  - 新增单元测试 `mcp_preflight_blocks_unreachable_proxy_and_preserves_egress_metadata` 验证满血 Token 账号绑定不可达端口时在 Keyring 锁之前即被阻断并保留元数据；
  - 全量验证 `DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo test --locked`：`126 passed, 1 ignored (7 suites, 2.14s)`。
