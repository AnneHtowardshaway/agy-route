# 05 · 多号并发 MCP Server 接入与安全护栏使用手册

本手册介绍 `MCP` 页面提供的标准 JSON-RPC 2.0 over stdio 服务（`agy-route-cli mcp`）：如何让 **Antigravity Desktop/CLI**、**Claude Code** 或 **OpenAI Codex CLI** 安全地并发调度多个绑定独立 `:109XX` 出口的 `agy` CLI 子代理 Worker，同时为主力交互账号留足额度底线。

---

## 一、多号并发 MCP 调度原理

```mermaid
sequenceDiagram
    participant Host as 主控 AI 客户端<br/>(Claude Code / Codex / Antigravity)
    participant MCP as agy-route-cli mcp (stdio)
    participant Guard as 安全护栏引擎<br/>(白名单 · 20% 止损线 · 只读锁)
    participant Lease as 跨进程互斥 Keyring 短租约
    participant Worker as 隔离 agy -p Worker 子进程

    Host->>MCP: 调用 agy_spawn / agy_run (可并发多路)
    MCP->>Guard: 1. 校验账号白名单、剩余额度 > 止损线、写权限开关
    Note over Guard: 自动避开当前桌面端正在活跃使用的主账号
    Guard-->>MCP: 选定健康候选号 #K 与其专属 :109XX 端口
    MCP->>Lease: 2. 串行获取互斥锁，暂借系统凭据完成子进程启动握手
    Lease->>Worker: 3. 绑定 HTTP(S)_PROXY=127.0.0.1:109XX 启动 agy -p
    Lease-->>MCP: 4. 握手确认后立即恢复原主号 Keyring 与 installation_id
    Worker-->>MCP: 5. 全程经各自 :109XX 独立出口并发推理并返回结果
    MCP-->>Host: 汇总返回结构化输出 (agy_wait / agy_run)
```

---

## 二、一键接入三大 AI 客户端（无损备份合并）

打开 `agy-route` 顶栏的 **`MCP`** 页面，支持一键写入或无损卸载以下三大客户端配置：

| 客户端名称 | 自动维护的目标配置文件路径 | 接入机制与安全保障 |
| :--- | :--- | :--- |
| **`Antigravity IDE / CLI`** | `~/.gemini/config/mcp_config.json` | 仅增更 `mcpServers."agy-route"` 节点，保留其他 MCP 服务 |
| **`Claude Code`** | `~/.claude.json` | 无损合并顶层 `mcpServers."agy-route"` |
| **`OpenAI Codex CLI`** | `~/.codex/config.toml` | 基于 `toml_edit` AST 无损写入 `[mcp_servers.agy-route]`，**100% 保留原文件注释与排版** |

- **首次自动备份**：首次修改任意已存在配置文件前，自动在同目录生成 `<原文件名>.agy-route.bak` 原始备份（永不二次覆盖）。
- **程序移动自愈**：若你移动了便携版 `agy-route` 所在文件夹，`MCP` 页面对应客户端卡片会自动亮起 **`更新路径`** 按钮，一键同步新二进制路径。
- **任意其他 MCP 客户端（如 Cursor / Windsurf）**：可点击右上角 **`复制 JSON`** 或 **`复制给 AI 自动配置`**（直接把生成的自然语言指令发给你的 AI 助手，让它自己写入配置）。

手动配置的标准 JSON 片段如下：
```json
{
  "mcpServers": {
    "agy-route": {
      "command": "agy-route-cli",
      "args": ["mcp"]
    }
  }
}
```

---

## 三、三重安全护栏配置（保护主力号与代码库安全）

在 `MCP` 页中部的 **`安全护栏与额度保护`** 与 **`允许暴露给 MCP 调度的账号池`** 卡片中配置：

### 1. `MCP 额度保护止损线`（默认：`≤ 20%`）
- 可选档位：`关闭` · `≤ 10%` · `≤ 15%` · `≤ 20%`（默认）· `≤ 30%` · `≤ 40%`。
- **作用**：当池内某账号的任意有效配额桶（5H 或周限额）低于或等于止损线时，MCP 调度器自动停止向该号派发新任务，确保不会把你的 Pro/Ultra 号彻底刷干，始终为桌面端手动救急预留余量。
- **主号避让**：当未指定具体 `account`（使用自动选号或 `"next"`）时，调度器会自动避开当前桌面端正在登录使用的主账号。

### 2. `允许 MCP 申请写入/自动执行模式`（默认只读保护）
- **即使开关处于开启状态**：若主控 AI 调用 `agy_run` / `agy_spawn` 时未显式指定 `mode`，Worker 依然**默认以只读 `--mode plan` 运行**（仅允许阅读代码、搜索分析，禁止写文件或跑危险命令）。
- **关闭该开关（全局只读硬锁）**：任何企图传入 `mode: "accept-edits"`、`"auto"` 或 `dangerously_skip_permissions: true` 的调用都会在 `agy-route` 本地调度层被直接拦截拒绝，适合多子代理纯只读代码审计与调研场景。
- **同仓库单写者接力（写入模式自动生效）**：写入模式下，`cwd` 与每个 `add_dirs` 会解析到所在 git 仓库根目录（非 git 目录取目录本身），**同一仓库同一时刻只允许 1 个运行中的写入任务**（父子目录重叠同样算冲突，跨多个 MCP 客户端进程同样生效）。冲突时调用立即被拒绝并返回持有者 `job_id` 与账号别名，请先 `agy_wait` 等它结束再派发下一棒；只读 `plan` 任务不受限制，可多号并行。租约登记在数据目录 `mcp-write-leases.json`，任务结束、失败、超时或被 `agy_kill` 时自动释放，持有进程崩溃后也会自动回收。

### 3. `允许暴露给 MCP 调度的账号池`
- **`全部健康号`（默认）**：所有已绑定健康未送中代理、未禁用且额度高于止损线的账号均可参与并发轮询。
- **`仅勾选白名单`**：仅允许你手动打勾的专属小号/工作号供外部 MCP 消耗（提供 **`仅选编排主力`**、**`全选`**、**`清空`** 快捷按钮），彻底将主力日常号与自动化跑批号物理隔离开。

---

## 四、暴露的 6 大 MCP 工具参考字典

| 工具名称 | 调用模式 | 核心参数说明 |
| :--- | :---: | :--- |
| **`agy_list_accounts`** | 即时查询 | 无参数 `{}`。返回当前白名单内可用账号列表、套餐、`5H/周` 余量百分比、止损线状态与运行中任务数。 |
| **`agy_run`** | 同步阻塞 | **必填**：`prompt` (`string`)<br/>**可选**：`account`（短别名/邮箱/序号，默认智能选号）、`cwd`（工作区路径）、`model`、`effort`（`low`~`max`）、`mode`（`plan` [默认] / `accept-edits` / `auto`）、`conversation_id`（多轮续聊）、`add_dirs`、`timeout_secs`（`15`~`2700`，默认 `300`）。 |
| **`agy_spawn`** | 异步后台 | 参数与 `agy_run` 完全相同，立即返回 `job_id`，适合一次性扇出 3～5 个独立账号**只读**并行调研不同子模块；写入任务按仓库单写者接力，同仓库第二个写入派发会被拒绝。 |
| **`agy_status`** | 状态轮询 | **可选**：`job_id`（省略则列出全部后台任务的状态、耗时、退出码与输出摘要）。 |
| **`agy_wait`** | 批量汇合 | **必填**：`job_ids` (`string[]`)；**可选**：`timeout_secs`（默认 `300`）。阻塞等待一组并行任务全部完成并一次性返回汇总结果。 |
| **`agy_kill`** | 强制中止 | **必填**：`job_id` (`string`)。立即终止指定后台 Worker 并清理整棵子进程树。 |

---

## 五、命令行管理与防竞态最佳实践

```bash
# 查看三端客户端 MCP 接入状态与配置片段
agy-route-cli mcp-config status

# 一键写入到指定客户端（自动生成 .agy-route.bak 备份）
agy-route-cli mcp-config install antigravity
agy-route-cli mcp-config install claude
agy-route-cli mcp-config install codex

# 无损移除接入配置
agy-route-cli mcp-config uninstall claude
```

> **推荐编排模式（多号读、单号写）**：先用 `agy_spawn` 让多个账号以 `plan` 模式并行分析 / 审查 → 主控汇总结论 → 只派 1 个账号以 `accept-edits` 写入 → 主控验证；需要换号继续写时，等上一个写入任务结束后再派发下一棒（Web 桥接的多账号接力见 [web-bridge-manual.md 第六节](../web-bridge-manual.md)）。

> **安全使用建议**：由于官方 `agy` CLI 启动握手阶段需读取系统凭据库（`mcp_runner` 采用秒级互斥短租约自动恢复），建议在桌面端处于空闲或专注于 Claude Code / Codex 主控编排时使用多 Worker 并发，并将专门的副号列入 **`仅勾选白名单`**，避免超高频（10+ 并发）跑批触发平台自动化风控。
