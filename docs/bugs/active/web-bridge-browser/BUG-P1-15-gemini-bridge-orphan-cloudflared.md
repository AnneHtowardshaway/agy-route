# BUG-P1-15：`GeminiBridgeSupervisor` 未建进程组 / Windows JobObject，停止或强杀时 `cloudflared` 逃逸为孤儿进程

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤（macOS 源码实锤；Windows 分支未实机验证）`
- **核心源码定位**：`src/core/gemini_bridge.rs:946-993, 1092-1119`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 1`

## 实证依据
对比 `src/core/mcp_runner.rs:133-292` 的 `WorkerProcessTreeGuard`，`GeminiBridgeSupervisor::start` 启动 `gemini-bridge tunnel` 时**既未在 Unix 设置 `cmd.process_group(0)`，也未在 Windows 绑定 `JobObject`（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）**：
1. **Windows 分支（源码实锤）**：`stop()` 中 `#[cfg(unix)]` 优雅退出分支跳过，直接执行第 `1114` 行 `child.kill().await`（等价于 `TerminateProcess`），仅强杀外层 Python `gemini-bridge.exe` 父进程，其派生的 `cloudflared.exe` 与子进程 100% 逃逸残留；
2. **macOS / Unix 分支**：`stop()` 仅向单一 `pid` 发送 `SIGTERM`；若 Python 父进程 4 秒超时跌落第 `1114` 行单 PID `SIGKILL`，或 `agy-route` 主进程异常退出（`GeminiBridgeSupervisor` 未实现进程树 `Drop` 守卫），其派生的 `cloudflared` 子进程同样会逃逸残留。

## 风险与影响
用户点击「停止服务」或退出 `agy-route` 后，`cloudflared` 隧道进程仍留在后台持续将本机端口暴露于公网，并占死 `:47645` 端口导致下次启动失败。

## 低副作用修复方案
1. 将 `mcp_runner.rs` 中的 `WorkerProcessTreeGuard` 提取为公共进程树守卫工具（或为 `GeminiBridgeSupervisor` 复用同等实现）：Unix 启动设 `cmd.process_group(0)`，`stop()` 先向 `-pgid` 发送 `SIGTERM`，超时后向 `-pgid` 发送 `SIGKILL`；Windows 挂载 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 作业对象并在 `stop()` 调用 `TerminateJobObject`；
2. 为 `SupervisorInner` 的子进程持有对象补充 `Drop` 兜底清理，确保主进程非正常退出时整棵子进程树自动回收。

## 可检查验收标准
在 macOS 与 Windows 上启动受管隧道后分别测试正常「停止服务」与模拟父进程挂起强杀，执行 `pgrep -fl "gemini-bridge|cloudflared"`（及 Windows 任务管理器）验证两者残留进程数均为 `0` 且 `:47645` 立即释放。
