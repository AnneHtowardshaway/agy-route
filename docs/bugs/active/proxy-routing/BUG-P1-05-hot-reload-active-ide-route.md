# BUG-P1-05：`SaveSettings` / `/api/reload` / 换绑节点对运行中桌面端静默热切 `:18921` 出口

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`proxy-routing`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/daemon/mod.rs:910-916, 1772-1778, 1801-1808, 1831-1838, 1913-1926`、`src/cli.rs:2219-2253`
- **推荐修复波次**：`Wave 1`

## 实证依据
以下 6 处入口（`/api/reload`、`SyncBridges`、`SaveSettings`、`UpsertProxy`、`BindAccountProxy`、`cmd_bind`）均在**不检查桌面端是否正在运行、也不执行出口 TLS 预检**的情况下，直接调用 `sync_ide_route_to_active_account` 或 `refresh_ide_route_from_nodes` 改写 `:18921` 上游节点。

## 风险与影响
运行中的同一客户端会话在换绑节点或编辑上游 URL 后 1 秒内发生公网出口 IP 瞬移；若外部改过 Keyring，用户在设置页保存任意选项都会触发运行中旧桌面端跨号串 IP。

## 低副作用修复方案
1. 在 `sync_ide_route_to_active_account` 增加运行态守卫：若桌面端正在运行且当前 `:18921` 已绑定账号 A，而系统 Keyring 变成了账号 B，**严禁静默将 `:18921` 热切到账号 B 的出口**，应保持原绑定或置为 Fail-Closed 阻断态并推送告警 Toast 要求「托管重启 Antigravity」；
2. 当用户对**当前正在托管运行的活跃账号**执行换绑代理节点（`BindAccountProxy`）或修改其绑定节点的上游地址（`UpsertProxy`）时，先对新节点执行 `preflight_google_api_via_port`，并明确提示“需要关闭/托管重启 Antigravity 以避免活跃连接 IP 瞬移”（二次确认后先关进程、再切 `:18921`、再重开）。

## 可检查验收标准
桌面端托管运行期间，对当前活跃号改绑其他代理节点时不会在后台静默瞬移活跃连接 IP，且切换到不可达坏节点会被预检直接拦截。
