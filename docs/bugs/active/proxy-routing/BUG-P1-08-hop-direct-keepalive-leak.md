# BUG-P1-08：切换分流模式（`split -> global`）或切号时，既有 `hop`/`direct` 长连接不断流

- **级别**：`P1`
- **状态**：`OPEN`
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
