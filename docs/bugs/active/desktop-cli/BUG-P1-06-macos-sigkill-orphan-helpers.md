# BUG-P1-06：macOS `close_desktop_processes` 在 `SIGKILL` 阶段遗漏 Helper 与 Extension Host 子进程

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/process.rs:303-318, 395-444, 530-569, 575-641`
- **推荐修复波次**：`Wave 1`

## 实证依据
Windows 的 `taskkill /T /F` 会递归终止整棵子进程树；而 macOS 的 `is_antigravity_process_match`（`304`）和 `list_running_app_pids`（`417, 425`）显式过滤排除了 `/Contents/Frameworks/` 下的 `Antigravity Helper (Renderer/GPU/Plugin)`、`--type=` 子进程以及 `/Contents/Resources/bin/` 下的 `agy-desktop-helper` / `agy-desktop-rtc`。一旦主进程卡死进入 `595` 行的 `SIGKILL` 强制清理分支，单发 `kill(main_pid, SIGKILL)` 无法带走子进程，且 `631` 行的退净校验同样看不见残余 Helper 子进程。

## 风险与影响
在孤儿 Helper / `language_server` 进程仍持有 `state.vscdb` 锁或维持旧网络连接时，系统会误判“已退净”并提前放行写入新号凭据，导致数据库损坏或旧账号会话串入新出口。

## 低副作用修复方案
1. 优雅退出阶段（`SIGTERM`）保持仅向 `.app/Contents/MacOS/` 主进程发送信号，让 Electron 正常刷盘退出；
2. 进入超时 `SIGKILL` 强杀阶段与最终退净复核阶段时，新增 `list_all_bundle_tree_pids(target)` 扫描整个 `.app/Contents/`（含 `Frameworks/` Helpers、`Resources/bin/agy-desktop-*` 与 `language_server`）全部存活子进程执行清理与零残留断言。

## 可检查验收标准
在 macOS 上模拟主进程 `SIGSTOP` 挂起触发 `close_desktop_processes` 超时强杀路径，确认主进程及所有 `Antigravity Helper`、`language_server`、`agy-desktop-*` 子进程 100% 清零后函数才返回 `Ok`。

## 当前修复进展（待真机宿主复测后归档）
- **2026-12-09**：代码与单元测试侧已闭合——`src/core/process.rs` 抽出 `is_macos_bundle_helper_process` 覆盖 `/Contents/Frameworks/`、`/Contents/Resources/bin/`（`agy-desktop-helper` / `agy-desktop-rtc`）与 `--type=` 子进程，`close_desktop_processes` 强杀后轮询回收并在最终 Fail-Closed 退净复核阶段纳入 `list_running_macos_helper_pids`；新增单测 `macos_helper_detection_covers_frameworks_resources_and_type_flag` 随 `cargo test --locked`（`126 passed`）通过。因保护活跃桌面会话暂未执行真机 `SIGSTOP` 强杀实测，待空闲实机复测通过后移入 `archive/`。
