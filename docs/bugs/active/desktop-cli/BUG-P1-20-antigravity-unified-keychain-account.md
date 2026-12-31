# BUG-P1-20：macOS Keychain 新增 `antigravity-unified` 项，`agy-route` 仅读写旧项 `antigravity` 导致误判「未登录」与 `:18921` 断连

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`待实机复测`（Keychain 元数据与文件时间线已实证；未读取任何密钥载荷，载荷 Schema 待人工核验）
- **核心源码定位**：`src/core/keyring_win.rs:13-16`、`src/core/keyring_win.rs:118-140`、`src/core/keyring_win.rs:378-420`、`src/core/switcher.rs:722-745`
- **发现日期**：`2026-12-23`

## 实证依据

1. 本机运行中 `Antigravity.app` 版本为 `2.43.0`（`Info.plist` 修改时间 `2026-12-23 10:53:08` CST）。
2. 纯元数据 `security dump-keychain`（未使用 `-w`/`-d`/`-g`，未读取任何密钥明文）发现 `svce="gemini"` 下存在两个相关账号项：
   - 旧项 `acct="antigravity"`：`cdat=2026-12-08T13:07:47Z`、`mdat=2026-12-22T23:00:21Z`（北京时间 `12-23 07:00:21`）
   - 新项 `acct="antigravity-unified"`：`cdat=2026-12-22T08:29:52Z`（北京时间 `12-22 16:29:52`）、`mdat=2026-12-23T02:09:48Z`（北京时间 `12-23 10:09:48`）
3. `~/.gemini/` 同步出现 Unified 会话文件（仅查 `ls -la` 文件名/体积/时间戳，未读内容）：
   - `~/.gemini/antigravity-unified-session`（`0 B`，`Dec 22 16:29`）
   - `~/.gemini/jetski-standalone-oauth-token`（缩至 `62 B`，`Dec 22 16:29`）
   - `~/.gemini/antigravity-cli/antigravity-oauth-token-unified`（`594 B`，`Dec 22 16:31`）
   - `~/.gemini/antigravity-cli/antigravity-oauth-token-unified-session`（`0 B`，`Dec 22 16:31`）
4. `src/core/keyring_win.rs` 仅查询 `svce="gemini", acct="antigravity"`（及回退 `svce="gemini:antigravity"`），且在 `raw_val.get("token").is_none_or(|v| v.is_null())` 时返回 `Ok(None)`；`detect_active_system_state_with_store` 以 `.ok().flatten()` 吞掉异常。
5. 实测 `agy-route-cli current` 与 `ls` 显示 `Keyring 账号: 未登录`；`agy-route-cli ide status` 显示 `:18921` 处于 `未绑定 (Fail-Closed)`，直探 `https://daily-cloudcode-pa.googleapis.com/` 返回 `HTTP/1.1 503 Service Unavailable`，而 `:10901–:10907` 单号桥接全部正常返回 `404`。

## 风险与影响

- 新版 `Antigravity` / `agy` CLI 若已迁移至 `antigravity-unified` 凭据项，而 `agy-route` 仅读写 `antigravity`：
  - `agy-route` 会误判系统「未登录」，导致 `:18921` Fail-Closed 拒连；
  - 即使在 `agy-route` 执行切号，写入旧项 `antigravity` 可能无法被新版 `Antigravity 2.43.0` 识别，或造成 `agy` 与桌面端凭据不一致（需在确认 `antigravity-unified` 格式后验证，当前标为风险推断）。

## 低副作用修复方案

1. 由维护者在受控测试账号上确认 `gemini / antigravity-unified` 与 `antigravity-oauth-token-unified` 的 JSON Schema（字段名、编码前缀、与旧 `antigravity` 项的同步关系），确认后再实现双项兼容。
2. 补齐 `read_system_keyring()` 的诊断区分能力（区分「Keychain 项不存在」vs「存在但 `token` 为空/格式变化」），并在 `current` / `ide doctor` 提示可排查状态，避免静默吞错为「未登录」。
3. 若确认 `Antigravity 2.43.0` 已切换为 `antigravity-unified` 主存储，再在 `write_and_verify_system_keyring` 与基线快照/MCP 租约回滚中同步支持双项读写与一致性回读校验（Windows 端同步核验对应 target 名）。

## 可检查验收标准

- 在不泄漏密钥的前提下确认 `gemini / antigravity-unified` Schema 并补齐单测。
- `Antigravity 2.43.0` 登录态下，`agy-route-cli current` 可正确识别当前登录账号与 `:18921` 路由目标，不再误报 `未登录` / `503`。
- 切号、MCP 租约借用与还原后，桌面端与 `agy` CLI 读取到的账号状态一致且无串号。
