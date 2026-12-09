# BUG-P1-17：三端产品（`Antigravity` 2.x / `Antigravity IDE` / `agy` CLI）切号全局强耦合且新版 IDE `agy --hub` 后端进程识别失配

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/switcher.rs:362-435`、`src/core/process.rs:93-153,327-351,447-638`、`src/ui/accounts_view.rs:1192,1250,1629`、`src/ui/dashboard_view.rs:728-760`、`src/daemon/mod.rs:463-685`、`src/core/autoswitch.rs:601`、`src/core/ide_ui.rs:101`
- **发现日期**：`2026-12-09`

## 实证依据
1. **切任一端均无条件覆写全局 Keyring 与跨端状态（“切一端三端全变”与运行态错位）**：
   - 官方三款产品（`Antigravity` 2.x 独立桌面端、`Antigravity IDE`、`agy` CLI）底层共用同一系统全局凭据槽位（macOS Keychain `service="gemini", account="antigravity"` / Windows Credential Manager `gemini:antigravity`）与 `~/.gemini/antigravity` 数据目录。
   - `src/core/switcher.rs:382` 在任意 `SwitchTarget`（含账号页「切换」按钮触发的 `SwitchTarget::Agy`）下均无条件覆写全局 Keyring：当 `Classic` 未运行时（`switcher.rs:362-368, 406-420`）自动改写 `:18921` 路由及 `Classic` 全套本地状态；当 `Classic` 或 `Ide` 正在运行时，点「切换」虽不重启窗口，却已将系统全局 Keyring 改为新号，造成运行中桌面窗口后续刷新/重连时出现凭据与 `:18921` 出口 IP 错位。
   - 反之，点击「切应用」（`SwitchTarget::Classic`）时，`switcher.rs:426` 亦无条件改写 `~/.gemini/antigravity-cli/installation_id` 与全局 Keyring，使无参 `agy` / `agyr` 同步联动切换。
2. **`Antigravity IDE` (`SwitchTarget::Ide`) 在 GUI、守护与启动器链路缺失独立管控与并发互斥保护**：
   - 除设置页路径输入框（`src/ui/ide_enhance_view.rs:1121`）与 CLI `--target ide` 外，GUI 按钮（`dashboard_view.rs`、`accounts_view.rs`、`workspace.rs:1190`）、守护路由启动/托管接管（`daemon/mod.rs:463-685`）、自动换号探针（`autoswitch.rs:601`）及 CDP 宿主（`ide_ui.rs:101`）全部硬编码 `SwitchTarget::Classic`。
   - 当用户同时安装或运行 `Antigravity.app` (2.x) 与 `Antigravity IDE.app` 时，切 `Classic` 既不会同步更新 `Antigravity IDE` 的 `userData`（`state.vscdb` / `storage.json` / `machineid` / `credential-user-scope`），也不会检测并关停/拦截正在运行的 `Antigravity IDE` 实例。
3. **新版 `Antigravity IDE` (v2.10+) 后端改为拉起 `~/.gemini/bin/agy --hub`，导致进程识别双向失配**：
   - 实测官方 `Antigravity IDE.app` 内置扩展 `extensions/agy/vscode/extension.js` 直接拉起 `~/.gemini/bin/agy --hub --hub-port=<port> --app_data_dir=antigravity` 作为后台服务。
   - `src/core/process.rs:327-351` `list_running_agy_pids()` 仅按进程名 `agy` / `agy.exe` 匹配而未排除 `--hub` 参数，只要 `Antigravity IDE` 处于打开状态，非 `--force` 的 CLI 切号即误报“检测到运行中的 agy 进程”而阻断。
   - `src/core/process.rs:93-153` `find_agy_executable` 未纳入 `~/.gemini/bin/agy` 候选路径；`close_desktop_processes`（`process.rs:575-628`）在关闭 `SwitchTarget::Ide` 时仅清扫 `language_server*` 而漏清孤儿 `agy --hub`，而在关闭 `SwitchTarget::Classic` 时调用不区分宿主的 `list_running_language_server_pids()` 存在跨宿主误杀隐患。

## 风险与影响
- **体验与预期冲突**：用户在 UI 点击「切换」或「切应用」时三端凭据联动变化，无法直观看清影响范围，也无法在 GUI 一键拉起与桌面主号隔离的独立 `agy` CLI 终端，更无法在 GUI 正常托管与切换 `Antigravity IDE`。
- **跨端串号与串 IP 风控隐患**：`Antigravity 2.x` 与 `Antigravity IDE` 并存运行时切其中一端，或桌面端运行中执行静默 `SwitchTarget::Agy` 切号，会导致运行中客户端与系统全局 Keyring / `:18921` 出口失步，触发同连接换号或异出口刷新凭据。

## 低副作用修复方案
1. **桌面双宿主协同托管（`Antigravity` 2.x + `Antigravity IDE`）**：
   - 在 `AppSettings` 与 GUI 增加桌面托管目标策略（`classic` / `ide` / `both` 或自动感知已安装/运行中的双桌面端）；
   - 桌面主号切换时统一检测并 Fail-Closed 关停运行中的 `Antigravity` 与 `Antigravity IDE`（含归属 IDE 的 `agy --hub` 子进程），同步两款已安装桌面端的 `userData` 指纹、`credential-user-scope`、`state.vscdb` 及 `~/.gemini/antigravity/installation_id`，杜绝双桌面端凭据与 `:18921` 出口失步；
   - `baseline` 基线备份与回滚同步补齐 `Antigravity IDE`（若本机存在）。
2. **CLI 独立隔离入口与全局主号切换解耦**：
   - 明确区分 GUI 中的 **「切换主号」**（桌面全局 Keyring + `:18921`）与 **「隔离 CLI 终端 (`agyr-<alias>`)」**（走单号 `:109XX` + 短时 Keyring 租约握手后立即还原主号，不改动桌面主号与 `:18921`）；若桌面端正在运行时触发无重启全局切号，必须给出明确风险拦截或联动重启确认。
3. **精准区分终端 `agy` CLI 与 IDE 后台 `agy --hub`**：
   - 在 `list_running_agy_pids()` 中读取 `cmd()` 排除携带 `--hub` 的后台服务进程，并将其归入 `Antigravity IDE` 的后端服务进程清理范围；
   - `list_running_language_server_pids` 按目标宿主路径/父进程精准归属；`find_agy_executable` 补充 `~/.gemini/bin/agy`（Windows `%USERPROFILE%\.gemini\bin\agy.exe`）探测候选。

## 可检查验收标准
1. `Antigravity IDE` 打开期间，`list_running_agy_pids()` 不将其后台 `agy --hub` 误判为终端 `agy` CLI；关闭 `SwitchTarget::Ide` 时能完整回收残留 `agy --hub` 进程。
2. 同时安装 `Antigravity.app` 与 `Antigravity IDE.app` 时，可在 GUI 正常选择/托管启动 `Antigravity IDE`，切桌面主号后两端的凭据、`state.vscdb`、设备指纹与 `:18921` 出口保持一致零串号。
3. 通过隔离 CLI 入口启动副号 `agy` 终端时，该终端走自身 `:109XX` 专属出口，握手完成后系统 Keyring 仍保持桌面当前主号不变。
