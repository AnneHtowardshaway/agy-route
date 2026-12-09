# BUG-P1-14：Named Tunnel Token 经 `--tunnel-token` 命令行参数明文暴露，且明文存于 SQLite 设置中

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/gemini_bridge.rs:8, 960-965`、`src/core/models.rs`（`AppSettings::gemini_bridge_tunnel_token`）
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 1`

## 实证依据
1. `src/core/gemini_bridge.rs:8` 文件头注释明确宣称：“Named Tunnel Token 仅通过进程环境变量 `TUNNEL_TOKEN` 传递，日志缓冲自动脱敏”。
2. 但第 `960-965` 行实际代码执行的是：
   ```rust
   if use_named {
       cmd.arg("--origin")
           .arg(&named_origin)
           .arg("--tunnel-token")
           .arg(&named_token);
   }
   ```
   导致 Cloudflare Named Tunnel Token 作为明文 CLI 参数出现在子进程命令行中。
3. 此外 `AppSettings::gemini_bridge_tunnel_token` 目前随设置 JSON 明文写入 SQLite `app_settings` 表，未走本机加密存储（DPAPI / macOS Keychain & `mac_cc_v1`）。

## 风险与影响
在 macOS / Linux / Windows 任意平台上，子进程命令行参数均可通过 `ps aux`、`sysinfo` 或系统监视器被本机其他进程直接读取，导致 Cloudflare Tunnel 凭证暴露；数据库明文存储亦违背“敏感凭据只允许走本机加密存储”的安全红线。

## 低副作用修复方案
1. 核验上游 `gemini-bridge tunnel` 对 `TUNNEL_TOKEN` 环境变量的支持情况，将 `cmd.arg("--tunnel-token").arg(&named_token)` 改为 `cmd.env("TUNNEL_TOKEN", &named_token)`（若上游 CLI 暂不读环境变量，则通过上游 PR 或临时受限权限文件 `0600` 传递并启动后清理）；
2. 将 `gemini_bridge_tunnel_token` 纳入本机加密字段或独立加密存储（兼容读取既有旧配置后自动迁移加密）。

## 可检查验收标准
配置 Named Tunnel 启动后，运行 `ps aux | grep gemini-bridge` 与 `ps aux | grep cloudflared` 确认命令行中零明文 Token 出现；检查 SQLite `app_settings` 表确认不含明文 Tunnel Token。
