# BUG-P1-03：MCP 并发 Worker 短时 Keyring 租约与运行中宿主发生无锁凭据竞态

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`mcp-concurrency`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/mcp_runner.rs:42-50, 296-383, 798-845, 1213-1244`、`src/core/keyring_win.rs:470-650`
- **推荐修复波次**：`Wave 3`

## 实证依据
`mcp_runner` 启动每个 `agy` CLI Worker 时获取 `CrossProcessKeyringLock` 并临时改写系统全局 Keychain/Credential Manager（正常持锁 ~1.5s，慢启动最长 `AUTH_HANDSHAKE_TIMEOUT_MS = 14_000` 即 **14 秒**），待日志出现认证邮箱后 `lease.restore()` 还原。官方运行中的 `Antigravity` 桌面端 `language_server` **并不遵守 `agy-route-keyring-lease.lock` 文件锁**；此外所有并发 Worker 共用同一 `~/.gemini` 目录。

## 风险与影响
在 1.5s–14s 暂借窗口内，若运行中的桌面端恰好重读或刷新 Token 写回系统 Keychain：① 桌面端可能读到 MCP Worker 账号的 Token 并经桌面端当前 `:18921` 出口发出（跨号串 IP）；② `lease.restore()` 可能用租约前的旧快照覆盖掉桌面端刚刷新的新 Token。

## 低副作用修复方案
1. 实测验证为 `agy` CLI Worker 构造进程级隔离 `HOME` / `APPDATA`（结合 `.gemini/antigravity-cli/` 文件凭据或 macOS 独立子钥匙串）以彻底消除全局系统 Keychain 改写；
2. 若官方 `agy` 二进制强制读默认登录钥匙串，则在桌面端处于活跃请求期（`:18921` 最近 N 秒有活跃字节流或会话 `RUN_STATE_RUNNING`）时推迟租约握手，并在 `lease.restore()` 前比对当前 Keychain 内容——若已被外部更新为非租约号的新 Token 则禁止旧快照倒灌覆盖。

## 可检查验收标准
桌面端持续对话期间并发执行 `agy_spawn` 多账号任务，验证桌面端不报 401/凭据错位、`:18921` 零跨号流量。
