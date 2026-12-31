# BUG-P1-15：`GeminiBridgeSupervisor` 未建进程组 / Windows JobObject，停止或强杀时 `cloudflared` 逃逸为孤儿进程

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已修复并实机验证（macOS 已实测；Windows JobObject 分支未验证）`
- **核心源码定位**：`src/core/gemini_bridge.rs:1400-1985`、`src/cli.rs:3357-3397`
- **发现日期**：`2026-12-09`（`2026-12-31` macOS 实机补充 `cli.rs` `SIGTERM` 复现并完成修复）
- **推荐修复波次**：`Wave 1`

## 实证依据
对比 `src/core/mcp_runner.rs:133-292` 的 `WorkerProcessTreeGuard`，`GeminiBridgeSupervisor::start` 启动 `gemini-bridge tunnel` 时**既未在 Unix 设置 `cmd.process_group(0)`，也未在 Windows 绑定 `JobObject`（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）**：
1. **Windows 分支（源码实锤）**：`stop()` 中 `#[cfg(unix)]` 优雅退出分支跳过，直接执行第 `1114` 行 `child.kill().await`（等价于 `TerminateProcess`），仅强杀外层 Python `gemini-bridge.exe` 父进程，其派生的 `cloudflared.exe` 与子进程 100% 逃逸残留；
2. **macOS / Unix 分支**：`stop()` 仅向单一 `pid` 发送 `SIGTERM`；若 Python 父进程 4 秒超时跌落第 `1114` 行单 PID `SIGKILL`，或 `agy-route` 主进程异常退出（`GeminiBridgeSupervisor` 未实现进程树 `Drop` 守卫），其派生的 `cloudflared` 子进程同样会逃逸残留。
3. **macOS CLI `SIGTERM` 实机复现（2026-12-31）**：`src/cli.rs:3358-3367` 的 `bridge serve|tunnel` 仅 `tokio::signal::ctrl_c().await`（`SIGINT`），未捕获 Unix `SIGTERM`（区别于 `daemon` 命令已监听 `SIGTERM`）。实机向 `agy-route-cli bridge serve` 发送 `SIGTERM` 后，外层 CLI 立即退出且跳过 `sup.stop().await`，导致 `gemini-bridge tunnel --port 47645` 变为 PPID=1 孤儿进程并继续挂载 `cloudflared` 公网隧道、占住 `:47645`。

## 风险与影响
用户点击「停止服务」或退出 `agy-route` 后，`cloudflared` 隧道进程仍留在后台持续将本机端口暴露于公网，并占死 `:47645` 端口导致下次启动失败。

## 低副作用修复方案
1. 将 `mcp_runner.rs` 中的 `WorkerProcessTreeGuard` 提取为公共进程树守卫工具（或为 `GeminiBridgeSupervisor` 复用同等实现）：Unix 启动设 `cmd.process_group(0)`，`stop()` 先向 `-pgid` 发送 `SIGTERM`，超时后向 `-pgid` 发送 `SIGKILL`；Windows 挂载 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 作业对象并在 `stop()` 调用 `TerminateJobObject`；
2. 为 `SupervisorInner` 的子进程持有对象补充 `Drop` 兜底清理，确保主进程非正常退出时整棵子进程树自动回收。

## 可检查验收标准
在 macOS 与 Windows 上启动受管隧道后分别测试正常「停止服务」与模拟父进程挂起强杀，执行 `pgrep -fl "gemini-bridge|cloudflared"`（及 Windows 任务管理器）验证两者残留进程数均为 `0` 且 `:47645` 立即释放。

## 修复与归档记录

- **解决日期**：`2026-12-31`
- **关联 Plan / Commit**：未提交（工作区，待推送 `fork/feat/macos-native-support`）
- **核心改动文件**：
  - `src/core/gemini_bridge.rs`：`GeminiBridgeSupervisor::start` 为 `gemini-bridge` 与可选 `ssh -N -R` 子进程在 Unix 启用 `process_group(0)` 并挂载公共 `ProcessTreeGuard`（Windows 自动复用 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）；`stop()` 向 `-pgid` 广播 `SIGTERM` 并在宽限后由 `ProcessTreeGuard::terminate()` 兜底清扫整棵子进程树；提前退出或 `SupervisorInner` `Drop` 时同步触发 `ProcessTreeGuard::drop` 防孤儿残留；补充 Unix 进程组单测 `supervisor_stop_and_drop_reap_entire_unix_process_group_without_orphans`。
  - `src/cli.rs`：`bridge serve|tunnel` 新增 `wait_for_cli_shutdown_signal()`，同时监听 `SIGINT` 与 Unix `SIGTERM`，保证退出前稳定执行 `sup.stop().await`。
- **实测验收记录**：
  - `cargo test --locked`：180 passed / 0 failed（含 `supervisor_stop_and_drop_reap_entire_unix_process_group_without_orphans`，同时覆盖 `stop()` 优雅停机与屏蔽 `SIGTERM` 场景下的 `Drop` 强回收）。
  - macOS Release 重打包替换 `/Applications/agy-route.app` 实机验收：`agy-route-cli bridge serve` 拉起 `:47645` 与 `trycloudflare.com`（`procs_before_sigterm_count=2`）后发送 `SIGTERM`，CLI 优雅退出（`rc=0`，输出 `已优雅停止 Gemini Bridge 服务。`），`:47645` 立即释放（`port_47645_after_sigterm=False`），`pgrep -fl "gemini-bridge|cloudflared"` 残留数 `0`。
  - 跨 OS 未测项：Windows `JobObject` 运行时行为 `未验证`（已复用 `src/core/process.rs` 既有跨平台 `ProcessTreeGuard` 实现）。
