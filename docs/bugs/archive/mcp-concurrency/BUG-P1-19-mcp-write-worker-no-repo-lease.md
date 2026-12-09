# BUG-P1-19：MCP 写入模式 Worker 无同仓库单写者租约，多账号可同时写同一工作目录

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`mcp-concurrency`
- **实证状态**：`已实锤`（源码核对）；并发写入导致覆盖 / 互锁的现象 `待实机复测`
- **核心源码定位**：`src/core/mcp_runner.rs:459`、`src/core/mcp_runner.rs:523-533`、`src/core/mcp_runner.rs:541-561`、`src/core/mcp_runner.rs:712-714`、`src/core/mcp_runner.rs:866`
- **发现日期**：`2026-12-10`

## 实证依据

1. `spawn_job`（`mcp_runner.rs:459`）与 `run_sync`（`mcp_runner.rs:866`）解析 `cwd` 时只校验目录存在（`mcp_runner.rs:523-533`），不检查是否已有运行中的任务占用同一目录或同一 git 仓库。
2. 写入模式判定（`mcp_runner.rs:541-561`）只受全局开关 `mcp_allow_write_mode` 约束，没有按仓库的写入互斥。
3. 任务登记进 `jobs` 表（`mcp_runner.rs:712-714`）时只做容量回收，不做 `cwd` 冲突检测；全文 `cwd` 仅出现于参数解析、`current_dir` 与快照字段。
4. `--add-dir` 追加目录（`mcp_runner.rs:619-624`）同样没有写入互斥。

## 风险与影响

- 编排方用 `agy_spawn` 给多个账号同时派发 `accept-edits` / `auto` 任务且 `cwd` 指向同一仓库（或其子目录）时，各 Worker 上下文互不相通，会互相覆盖文件、打乱 git 状态。
- 并发 `cargo build/test` 阻塞在构建目录文件锁，并发 `git` 操作因 `.git/index.lock` 失败，任务超时或半途失败后留下半成品。
- 与 `BUG-P1-12`（`next` 扎堆同一副号）叠加时，排障难度进一步上升。

## 低副作用修复方案（接力单写者租约）

1. **租约键**：非 `plan` 模式（含 `dangerously_skip_permissions`）下，以 `git rev-parse --show-toplevel` 的规范化路径为键；非 git 目录用 `canonicalize(cwd)`。`--add-dir` 中的每个目录同样取键。
2. **进程内 + 跨进程互斥**：`McpJobManager` 持有 `HashMap<PathBuf, job_id>` 写租约；同时在 agy-route 数据目录下按键哈希建锁文件并加文件锁，覆盖多个 MCP 客户端各自拉起的 `mcp_server` 进程。
3. **接力语义，冲突即拒绝**：已有运行中的写入任务时直接返回错误，带上持有者 `job_id` 与账号序号（不含邮箱），提示先 `agy_wait` 等它完成再接力，不排队、不静默等待。
4. **RAII 释放**：任务成功、失败、超时、`agy_kill` 或进程退出时均释放租约；残留锁文件在下次获取时校验持有进程是否存活后回收。
5. **只读不受限**：`plan` 模式继续允许多账号并行分析 / 审查。
6. **可选**：写入任务结束时把 `git diff --stat` 摘要写入 `McpJobSnapshot`，方便编排方核对接力交接。
7. 同步更新 `docs/manuals/05-concurrent-mcp-server.md`：写入模式按仓库单写者接力，只读模式可并发。

## 可检查验收标准

1. 单测：同一仓库连续 `spawn_job` 两个写入任务，第二个返回错误且包含第一个的 `job_id`；指向同一仓库子目录的写入任务同样被拒绝。
2. 单测：两个 `plan` 模式任务指向同一仓库可同时运行。
3. 单测：写入任务被 `agy_kill`、超时或失败后，同一仓库的新写入任务可立即获取租约。
4. 跨进程：两个 `mcp_server` 进程对同一仓库各派发一个写入任务，只有一个成功启动。
5. `cargo test --locked` 通过；macOS 真实 `agy` CLI 双账号实测并记录；Windows 分支如未实测须标注 `未验证`。

## 修复与归档记录

- **解决日期**：`2026-12-10`
- **关联 Plan / Commit**：未提交（工作区改动，等待用户明确提交指令）
- **核心改动文件**：
  - `src/core/mcp_write_lease.rs`（新增）：`resolve_write_root`（git 顶层 / 规范化目录）+ `RepoWriteLease` RAII 租约；登记表 `mcp-write-leases.json` 的读改写全程持有 `mcp-write-leases.lock` 的 OS 级排他文件锁（`std::fs::File::lock`），父子目录重叠即冲突，PID 已退出或超龄（任务硬上限 + 135s）条目自动回收，登记表损坏 Fail-Closed。
  - `src/core/mcp_runner.rs`：`spawn_job` 在写入模式（非 `plan` 或 `dangerously_skip_permissions`）下为 `cwd` + `--add-dir` 获取租约，冲突立即返回持有者 `job_id` 与别名；租约移入后台任务，写回快照后、`done_tx` 通知前释放；启动期任一提前返回由 RAII 自动释放。`run_sync` 复用 `spawn_job` 自动覆盖。
  - `src/core/mcp_server.rs`：`agy_run` / `agy_spawn` 工具描述补充单写者接力语义。
  - `src/core/keyring_win.rs`：`is_pid_alive` 改为 `pub(crate)` 复用；`src/core/mod.rs` 注册模块。
  - `docs/manuals/05-concurrent-mcp-server.md`：新增「同仓库单写者接力」护栏说明与「多号读、单号写」编排建议。
- **实测验收**（macOS，`DEVELOPER_DIR=/Library/Developer/CommandLineTools`）：
  - 单测 `cargo test --locked --lib mcp_write_lease` → `7 passed; 1 ignored`（ignored 为跨进程用例拉起的子进程辅助测试），覆盖验收标准：同根第二写者被拒且含持有者 `job_id`、释放后可接力（第 1、3 条）；父子目录 / `--add-dir` 重叠拒绝、不重叠放行；8 线程并发仅 1 个成功；**真实子进程持有时父进程被拒、强杀子进程后自动回收**（第 4 条）；死 PID / 超龄条目回收；登记表损坏 Fail-Closed；git 子目录解析到仓库顶层（本机 git 实际执行，未跳过）。
  - 全量 `cargo test --locked`（沙箱外）→ lib `118 passed`、`acp_e2e 6 passed`、`bridge_e2e 10 passed / 1 ignored`、`ui 2 passed`；沙箱内 `autoswitch` CDP websocket 与 `bridge::probe` 两项因回环网络 `Operation not permitted` 失败，与本改动无关。
  - `cargo clippy --locked --all-targets`：新模块与 `mcp_runner.rs` 接线片段无告警；`rustfmt --check src/core/mcp_write_lease.rs` 通过。
- **未验证项**：
  - 按本文件第 2 条：`plan` 模式不受租约限制由代码分支保证，未单独编写端到端用例（`spawn_job` 依赖真实 Store / 账号 / 代理端口）。
  - 第 5 条中的 macOS 真实 `agy` CLI 双账号写入冲突实测。
  - Windows 分支（`File::lock` → `LockFileEx`、`CREATE_NO_WINDOW`）未在 Windows 实机编译运行。
  - `std::fs::File::lock` 自 Rust 1.89 起稳定，项目已使用 1.88 的 let-chains，CI 为 stable，有效最低版本由 1.88 变为 1.89。
