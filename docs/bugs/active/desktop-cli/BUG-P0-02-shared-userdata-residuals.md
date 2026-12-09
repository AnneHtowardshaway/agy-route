# BUG-P0-02：Electron `userData` 与 `~/.gemini` 跨账号共享导致的本地状态残留

- **级别**：`P0`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤（需平衡工作区续接）`
- **核心源码定位**：`src/core/process.rs:682-686`、`src/core/fingerprint.rs:14-266`、`src/core/vscdb.rs:184-275`、`src/core/switcher.rs:381-435`
- **推荐修复波次**：`Wave 2`

## 实证依据与架构权衡
1. **已替换项与漏写细节**：切号时已改写系统 Keyring、`~/.gemini/jetski-standalone-oauth-token`、`~/.gemini/antigravity-cli/installation_id`、`~/.gemini/antigravity/installation_id`（**漏洞细节**：`fingerprint.rs:185` 仅在 `SwitchTarget::Classic` 写入，`SwitchTarget::Ide` 漏写了该文件），并在默认 `userData`（macOS `~/Library/Application Support/Antigravity`，Windows `%APPDATA%\Antigravity`）下删除了 `credential-user-scope`，局部改写了 `machineid`、`app_storage.json`、`storage.json` 与 `state.vscdb`。
2. **未清理的高关联残留文件**：
   - `Crashpad/settings.dat`：持久化固定的 Crashpad `client_id`（崩溃与诊断上报直接跨账号绑定同一机器 GUID）；
   - Chromium 网络层持久化状态：`Network/Cookies*`、`Network/TransportSecurity`（HSTS 状态缓存）、`Network/Network Persistent State`（QUIC / Alt-Svc 服务器映射）、`DIPS`、`Local Storage/leveldb`、`Session Storage`。
3. **为何不能一刀切按账号拆分 `--user-data-dir`（双刃剑警示）**：若强制每个账号使用独立空 `--user-data-dir`，用户的已装扩展、主题快捷键（`settings.json`）、最近工作区状态与对话面板将在切号后全部丢失，破坏“无感续接当前工作区”的核心体验；且多 `user-data-dir` 会解除 Electron `SingletonLock`，导致多窗口同时读写全局系统 Keychain 与 `~/.gemini` 引发严重凭据互踩。

## 风险与影响
同一设备切换多个 Google 账号时，持久化的 `Crashpad` GUID 与 Chromium Cookie / HSTS / Network Persistent State 会在不同账号间建立强本地关联特征。

## 低副作用修复方案（分层隔离策略）
1. **默认模式（共享工作区 + 精准网络态清洗）**：在 `switcher.rs` 确认 `close_desktop_processes` 完全退净后、拉起新号进程前，自动清理/轮换 `userData` 下的纯网络与崩溃标识文件（`Crashpad/settings.dat`、`Cookies`、`Cookies-journal`、`TransportSecurity`、`Network Persistent State`、`Session Storage`），保留 `User/settings.json`、`state.vscdb` 工作区布局与扩展；同时修复 `fingerprint.rs:185` 对 `SwitchTarget::Ide` 同步写入 `installation_id`。
2. **可选严格沙盒模式（面向高敏防关联场景）**：在「设置」提供可选开关 `单号独立桌面端数据目录 (--user-data-dir)`，开启后按账号绑定 `~/.agy-route/desktop-profiles/<account_id>`（首次可按需软链或拷贝纯 `User/settings.json` 与扩展，完全隔离 Chromium 存储）。

## 可检查验收标准
单元测试与实机切号后检查 `userData`：旧 `Cookies`、`TransportSecurity`、`Network Persistent State` 被清空，`Crashpad` 客户端 ID 不跨号复用，而编辑器配置与工作区打开状态完整保留。
