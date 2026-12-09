---
trigger: model_decision
description: "Camoufox 物理隔离浏览器、Gemini-Bridge Web 桥接、CDP 前端注入校验与本地回环控制面鉴权安全规范。当修改 src/core/{browser,gemini_bridge,ide_ui,cdp_client,powertools_bundle}.rs、src/ui/{gemini_bridge_view,ide_enhance_view}.rs、assets/native_ui/ 或守护进程回环 HTTP 鉴权时激活并读取。"
---

# Web 桥接（Gemini-Bridge + Camoufox）、CDP 注入与本地控制面安全红线

## 一、Camoufox 隔离浏览器防封号铁律

1. **单号单出口 + 固定原生指纹**：
   - 每个账号固定复用专属 `browser-profiles/<slug>-cfx-<id>` 下的 `camoufox-fingerprint.json` 与 `:109XX` SOCKS5 代理端口（强制 `socks_remote_dns=true`、禁 WebRTC / HTTP3 / DoH），严禁随机跳变硬件/字体指纹或跨 OS 注入异常 Canvas 噪点。
   - 若账号换绑不同地区代理节点，应在保持硬件/字体指纹恒定的前提下仅同步对齐时区与语言，避免 IP 地区与浏览器 JS 时区冲突。
2. **macOS Gatekeeper 自愈**：macOS 启动便携版 `Camoufox.app` 前必须保留 `strip_macos_quarantine_if_needed`，防止未公证包在 `execve` 阶段被 Gatekeeper/AMFI 静默 `SIGKILL (-9)`。
3. **启动前出口预检与进程复用安全**：冷启动任意隔离 Camoufox 窗口（含 Web 桥接、OAuth 登录、过验证、去申诉）前须执行 `preflight_google_api_via_port`；复用运行中窗口前须校验目标端口与扩展挂载状态一致，杜绝串号或静默漏挂载。

---

## 二、Gemini-Bridge 托管与合规授权边界

1. **严禁自动跳过 Google 权限确认**：严禁开启或实现 DOM 脚本自动代点 Google 网页权限弹窗（`Auto-skip web consent` 必须保持关闭），应引导使用 Gemini 官方原生的 `Always allow`，且绝不代用户自动登录 Google 账号。
2. **零公网控制口与热更新**：`GeminiBridgeSupervisor`（默认 `:47645`，`--approval-wait 30`）在线时必须走 Native Messaging `v1` 4 字节长度前缀帧执行零停机热增删受控目录（不打断当前 Quick Tunnel 域名）。
3. **进程树完整收口与令牌防泄漏**：
   - 托管子进程应纳入独立进程组（Unix `process_group(0)`）或 Windows `JobObject`，退出或 `stop()` 时必须完整清理 `gemini-bridge` 与 `cloudflared` 整棵子进程树，杜绝孤儿进程占死端口。
   - Named Tunnel Token 严禁通过明文命令行参数（避免 `ps` 暴露）或未加密日志泄露，日志缓冲必须执行脱敏，持久化优先走本机加密存储。

---

## 三、CDP 注入真实性校验与回环控制面鉴权

1. **CDP 注入双重校验**：`src/core/ide_ui.rs` 执行 `Runtime.evaluate` 时必须同时检查 CDP `exceptionDetails` 与 `globalThis.__agyCompatibilityError`；宿主 DOM 不兼容抛错时严禁伪报 `connected = true` 或提前注册 `Page.addScriptToEvaluateOnNewDocument`。
2. **第三方静态资源合规**：`assets/native_ui/` 基于 `agy-powertools` MIT 许可适配，变更时必须完整保留 `THIRD_PARTY_NOTICES.md` 与 `assets/native_ui/LICENSE` 合规声明。
3. **本地回环控制面安全鉴权**：守护进程 HTTP 控制服务仅允许监听 `127.0.0.1`，所有 `/api/*` 请求必须强制校验回环 `Host`、拒绝浏览器 `Origin` / 跨站 `Sec-Fetch-Site`，并执行常量时间 `X-Agy-Token` 校验。
