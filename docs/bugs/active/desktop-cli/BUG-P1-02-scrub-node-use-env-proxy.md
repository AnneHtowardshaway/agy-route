# BUG-P1-02：剥离 `NODE_USE_ENV_PROXY` 导致 Electron 内置 Node 原生请求存在直连窗口

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/process.rs:17, 671-680, 691-693`
- **推荐修复波次**：`Wave 3`

## 实证依据
`SCRUB_ENV_EXACT` 包含 `"NODE_USE_ENV_PROXY"` 并在启动客户端前显式 `env_remove`。虽然 `proxy_env_pairs` 注入了 `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`（能管住 Go `language_server`），且 `--proxy-server` 能管住 Chromium 网络栈，但新版 Electron / Extension Host 内置 Node.js 原生 `fetch`（undici）在不设 `NODE_USE_ENV_PROXY=1` 时默认忽略 `HTTP(S)_PROXY` 环境变量，使纯 Node 扩展请求可能直连出网。

## 风险与影响
Electron Extension Host 内置 Node 插件/遥测代码可能绕过 `:18921` 代理直连本机 IP 出网。

## 低副作用修复方案
从 `SCRUB_ENV_EXACT` 移除 `NODE_USE_ENV_PROXY`，在确认 `NO_PROXY=localhost,127.0.0.1,::1` 生效（不影响本地回环语言服务器通信）的前提下显式注入 `NODE_USE_ENV_PROXY=1`。

## 可检查验收标准
在托管启动的 Antigravity 子进程环境中检查 `NODE_USE_ENV_PROXY=1` 与 `NO_PROXY` 同时存在，且本地 `ConversationService` 回环 RPC 与外部插件请求均正常工作。
