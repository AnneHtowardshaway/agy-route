# BUG-P1-12：MCP `account="next"` 无在途并发感知导致多 Worker 扎堆同号，且 `agy_list_accounts` 漏返运行中任务数

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`mcp-concurrency`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/mcp_runner.rs:521-621, 1172-1208`、`docs/manuals/05-concurrent-mcp-server.md:80`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 3`

## 实证依据
1. `resolve_mcp_target_account`（`mcp_runner.rs:1172-1208`）在处理 `account="next"` 时，仅基于 SQLite 静态配额与 `auto_switch_order` 调用 `rank_auto_switch_candidates_with_order` 并直接取 `.into_iter().next()` 排名第一的候选账号，**完全没有读取 `self.jobs` 中当前处于 `"running"` 状态的在途任务分布，也没有轮询游标**。
2. 文档 `docs/manuals/05-concurrent-mcp-server.md:80` 声称 `agy_list_accounts` 返回各账号“运行中任务数”，但 `list_dispatchable_accounts`（`mcp_runner.rs:521-621`）为同步方法，完全未访问异步锁保护的 `self.jobs`，返回的 JSON 对象中不包含 `running_jobs` 字段。

## 风险与影响
主控 AI（Claude Code / Codex / Antigravity）在并发扇出场景下连续调用多次 `agy_spawn({ account: "next", ... })` 时，所有并行 Worker 会 **100% 扎堆派发到同一个排名第 1 的副号**，既丧失多号并发分散流量的核心价值，又易触发单号短时高频并发风控。

## 低副作用修复方案
1. 将 `list_dispatchable_accounts` 升级为 `async fn`（或读取 `self.jobs` 快照），为每个账号统计当前 `status == "running"` 的在途任务数并输出 `running_jobs` 字段，使实现与文档契约一致；
2. 将 `resolve_mcp_target_account`（或 `"next"` 选号逻辑）接入在途任务计数与轮转游标：优先按 `running_jobs` 升序（空闲 `0` 任务副号绝对优先）、其次按编排顺位与剩余配额选号，确保多路 `agy_spawn("next")` 均匀扇出到不同空闲副号。

## 可检查验收标准
单元测试模拟 3 个健康副号并发调用 3 次 `"next"` 选号：断言 3 个在途任务分别落在 3 个互不相同的副号上，且 `agy_list_accounts` 精确返回各账号实时 `running_jobs` 数量。
