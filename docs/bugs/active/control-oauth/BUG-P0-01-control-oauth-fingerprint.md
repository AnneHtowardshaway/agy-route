# BUG-P0-01：控制面 / OAuth 协议栈特征失配与切号前硬编码 `"hi"` 推理探针暴露

- **级别**：`P0`
- **状态**：`OPEN`
- **所属模块**：`control-oauth`
- **实证状态**：`已实锤（含协议细节纠偏）`
- **核心源码定位**：`Cargo.toml:28`、`src/bridge/probe.rs:16-27`、`src/core/models.rs:5-8, 824-840`、`src/core/quota.rs:12-32, 487-544, 845-888, 1272-1342`、`src/core/oauth.rs:15-36, 318-323, 362-368, 404-409`
- **推荐修复波次**：`Wave 2`

## 实证依据（含协议层精准纠偏）
1. **宿主真实调用方与协议失配**：macOS 本机官方 `Antigravity.app/Contents/Resources/bin/language_server` 二进制实证表明，官方控制面与推理请求由 **Go 编译的 `language_server`（`crypto/tls` + Go HTTP/2 + gzip）** 发起，而非 Chromium 渲染进程。当前 `agy-route` 在 `Cargo.toml:28` 配置 `reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls", "socks"] }`：
   - **纠偏说明**：`reqwest 0.12` 的 `rustls-tls` 已间接启用 `hyper 1.13` + `h2`，ALPN 实际会通告 `h2, http/1.1`（并非纯 HTTP/1.1）；
   - **真正致命的协议矛盾**：① 未启用 `gzip`/`brotli`，所有请求**完全缺失 `Accept-Encoding` 头**；② `src/core/quota.rs:1306` 手工附加了 `.header(CONNECTION, "close")`，在 ALPN 协商为 HTTP/2 时违反 RFC 9113（禁止发送 connection-specific 头）；③ 请求头却自称 Chromium Electron UA `Antigravity/4.3.0 (...) Chrome/132.0.6834.160 Electron/39.2.3`。
2. **切号前与手动刷新的同款 `"hi"` 探针**：后台 120 分钟定时巡检（`fetch_single_account_quota_light`，`quota.rs:570`）虽已克制地跳过推理探针，但**每次常规切号前**（`switcher.rs:174` -> `check_ide_eligibility:501`）及**每次手动点刷新配额**（`quota.rs:552`）均会向 `v1internal:generateContent` 发送与第三方批量工具一字不差的固定包体：`model: "gemini-3.5-flash-lite"`, `contents: "hi"`, `systemInstruction: "You are Antigravity, a helpful assistant."`, `maxOutputTokens: 16`。
3. **403 连敲内部 `sandbox` 域名**：`fetch_load_code_assist`（`quota.rs:853-887`）在收到 `403 FORBIDDEN` 时未 `break` 而执行 `continue`（对比 `fetch_quota_summary:921` 有 `break`），导致异常账号单次检查连续敲击 `daily` -> `daily-cloudcode-pa.sandbox.googleapis.com`（Google 内部沙盒域）-> `cloudcode-pa` 三个端点。
4. **OAuth 占位符与空 UA**：`oauth.rs:35` 硬编码 `NATIVE_OAUTH_UA = "vscode/1.X.X (Antigravity/4.3.0)"`（含字面量 `1.X.X`），且 `fetch_userinfo_via_bridge`（`oauth.rs:362-368`）因 `build_bound_http_client` 未设默认 UA 而发出**无 `User-Agent` 头**的裸请求。

## 风险与影响
服务端风控无需解析代理 IP，仅凭 `rustls JA3/JA4 + 无 Accept-Encoding + H2 非法 Connection 头 + 敲击内部 sandbox 域 + 切号前固定 "hi" 模板` 的组合特征即可高置信识别第三方批量号池管理工具，诱发 `VALIDATION_REQUIRED` 验证挑战。

## 低副作用修复方案
1. `Cargo.toml` 为 `reqwest` 启用 `"gzip"`；移除 `quota.rs:1306` 的 `Connection: close`，改在 `build_bound_http_client` 设置 `.pool_max_idle_per_host(0)`；
2. 从 `quota.rs:14, 21, 26` 默认端点表中移除 `*.sandbox.googleapis.com`，并在 `fetch_load_code_assist:878` 遇 `401/403` 时立即 `break` 短路；
3. 将常规切号门禁 `check_ide_eligibility` 默认降级为纯控制面 `loadCodeAssist` 检查——仅当用户显式点击「验封」按钮或账号近期出现异常信号时才按需执行数据面探针，并随机化/最小化测试词或使用动态可用模型；
4. 修正 `oauth.rs:35` 的 `1.X.X` 占位 UA，并为 `fetch_userinfo_via_bridge` 补齐一致的 `User-Agent`。

## 可检查验收标准
本地抓包或 Mock 代理断言：控制面与 OAuth 请求全部携带 `Accept-Encoding: gzip`、合法 `User-Agent` 且不含 `Connection: close`；模拟返回 `403` 时 `loadCodeAssist` 仅请求 1 次即中止，零 `sandbox` 域名请求；常规切号过程零 `generateContent` 调用。
