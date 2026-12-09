# BUG-P1-08：切换分流模式（`split -> global`）或切号时，既有 `hop`/`direct` 长连接不断流

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`proxy-routing`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/bridge/listener.rs:563-567, 648-652, 714-718`、`src/bridge/mod.rs:413-416`
- **推荐修复波次**：`Wave 1`

## 实证依据
- `listener.rs` 在 SOCKS5、HTTP CONNECT、HTTP 普通转发三处均硬编码：`let active_cancel = if route_tag == "account" { cancel_rx } else { None };`；
- `BridgeManager::set_ide_split_policy`（`mod.rs:413`）仅更新内存 `RwLock<IdeSplitPolicy>`，不递增代数也不触发任何取消信号。

## 风险与影响
在 `split` 模式下已建立的 `hop`（前置代理）或 `direct`（直连）HTTP/2、WebSocket 长连接，在用户切换为 `global` 全局账号代理模式、将某域名移入“账号出口”栏、甚至切换账号后，**永远不会被主动断开**，持续走旧通道漏流。

## 低副作用修复方案
移除 `route_tag == "account"` 的单边限制，让 `:18921` 上的 `account`、`hop`、`direct` 全部活动连接订阅路由世代取消信号；当 `set_ide_route`、`clear_ide_route` 或 `set_ide_split_policy` 策略发生变化时统一触发旧连接瞬断重连。

## 可检查验收标准
在 `tests/bridge_e2e.rs` 新增 E2E 用例：在 `split` 模式下建立一条 `direct` 长连接传输数据，热切换策略至 `global` 后断言该旧 TCP 连接在 `<200ms` 内被服务端主动关闭。

## 修复与归档记录
- **解决日期**：`2026-12-09`
- **关联计划 / Commit**：Wave 1 止损修复（待提交工作区）
- **核心改动文件**：`src/bridge/mod.rs`、`src/bridge/listener.rs`、`tests/bridge_e2e.rs`
- **实测验收结果**：
  - 在 `BridgeManager` 新增跨账号状态独立的 `ide_conn_cancel` 世代取消通道，并在 `set_ide_route` / `clear_ide_route` / `reset_active_ide_connections`（含 `set_ide_split_policy` 策略变更）统一轮换并触发断流；
  - 移除 `src/bridge/listener.rs` SOCKS5 / HTTP CONNECT / HTTP 普通转发 3 处 `if route_tag == "account"` 单边限制，使 `account` / `hop` / `direct` 全部活动长连接均订阅断流信号；
  - 在 `tests/bridge_e2e.rs` 新增 `ide_router_split_to_global_closes_existing_direct_and_hop_conns`，同时验证 `direct` 与 `hop` 长连接在 `split -> global` 热切换后 `<200ms` 内被服务端主动关闭；
  - 全量验证 `DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo test --locked`：`126 passed, 1 ignored (7 suites, 2.14s)`；`cargo check --all-targets --locked` 零告警通过。
