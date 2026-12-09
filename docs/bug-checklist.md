# agy-route 全量 BUG 与风控安全隐患导航与收敛路线图

> **架构升级说明（零全量读取分片库）**：为避免每次新增或归档 BUG 重复消耗上万 Token 全量读写巨型单文件，所有活跃隐患与已解决归档已按 **「模块子目录 + 单 BUG 独立文件」** 迁移至 `docs/bugs/`：
> - **活跃 BUG 总控索引（含 Next ID 水位线）**：[docs/bugs/INDEX.md](bugs/INDEX.md)（当前活跃 **23 项**：`P0` 2 项 · `P1` 13 项 · `P2` 6 项 · `P3` 2 项；已归档 **4 项**：`BUG-P1-08/09/10/13`）
> - **已解决历史归档台账**：[docs/bugs/ARCHIVE_INDEX.md](bugs/ARCHIVE_INDEX.md)
> - **增补与归档操作规范**：[.agents/rules/bug-lifecycle.md](../.agents/rules/bug-lifecycle.md)

---

## 一、推荐分波次收敛路线图（由急到缓、最小爆炸半径）

```mermaid
flowchart LR
    W1["Wave 1：防串号、令牌与进程安全止损<br/>BUG-P1-01/04/05/06/07<br/>+ P1-14/15/16（已归档 08/09/10/13）"] --> W2["Wave 2：协议指纹、三端解耦与残留治理<br/>BUG-P0-01 · BUG-P0-02 · BUG-P1-17 · BUG-P2-01"]
    W2 --> W3["Wave 3：并发调度与 2.39.0 注入适配<br/>BUG-P1-02/03/11/12 · BUG-P2-05"]
    W3 --> W4["Wave 4：供应链、CI/CD、解耦与文档<br/>BUG-P2-02/03/04/06 · BUG-P3-01/02"]
```

- **Wave 1（零破坏性立即止损）**：已归档 `.gitignore` 收口（`P1-10`）、`hop/direct` 断流信号（`P1-08`）及 OAuth/MCP 出口 TLS 预检（`P1-09/13`）；剩余待闭环：启动/接管单实例检查（`P1-01`，代码已修待真机复测）、macOS `SIGKILL` 子进程树清扫（`P1-06`，代码与单测已修待真机复测）、禁运行中热切 `:18921`（`P1-04/05`）、Google ccTLD/`gmail.com`/`web.app` 与 `--host-resolver-rules` 剩余项（`P1-07`），以及 Web 桥接明文 `--tunnel-token`、`cloudflared` 孤儿进程树与 Camoufox `-no-remote` 冲突（`P1-14/15/16`）。
- **Wave 2（降风控特征与三端解耦）**：`reqwest` 启用 `gzip`、去 `Connection: close`、移除 `sandbox` 端点与 `403` 穿透、常规切号停发 `"hi"` 推理探针（`P0-01`）；切号退净后清理 Chromium 网络态与 `Crashpad` GUID（`P0-02`）；解耦 `Antigravity` 2.x / `Antigravity IDE` / `agy` CLI 切号强耦合与新版 IDE `agy --hub` 进程识别失配（`P1-17`）；同步 Camoufox 换绑时区（`P2-01`）。
- **Wave 3（深水区并发与前端适配）**：评估 `NODE_USE_ENV_PROXY=1`（`P1-02`）；优化 MCP Worker Keyring 竞态、修复 `"next"` 并发扎堆、补齐空配额保护与轻量设置指令（`P1-03/12`、`P2-05`）；适配 `Antigravity 2.39.0` CDP 注入锚点（`P1-11`）。
- **Wave 4（长期工程健康度）**：补齐 Web 桥接供应链锁定与轻量预检回写（`P2-06`）、拆分巨石文件与集中 `env_config.rs`（`P2-04`）、清理 Clippy 告警与大变体装箱（`P2-02`）、补齐特性分支 CI 与 Windows 版本同步（`P2-03`）、CLI 隐私脱敏与双语 README/本地包刷新（`P3-01/02`）。

---

## 二、绕不开的底层物理边界（实操降风险必读）

即便上述软件层 BUG 100% 修复归档，以下 **3 类服务端客观边界** 仍无法单靠本地路由工具消除，日常使用务必规避：
1. **账号注册源头关联**：同批次接码平台手机号、同虚拟卡段绑卡、同恢复邮箱或购买自同一号商的账号，在 Google 账号图谱中天然强绑定，任一账号触发审核可能牵连同批账号。
2. **劣质/万人骑共享代理 IP**：`agy-route` 能保证“单号单固定出口且断线 Fail-Closed 不串 IP”，但无法清洗上游代理池本身的信誉度；主力 Pro/Ultra 账号务必绑定独享或低拥挤度（`<3` 号）的洁净静态住宅/ISP 出口，坚决避开送中（`302 -> google.com.hk`）节点。
3. **高频无缝接力与多 Worker 并发行为图谱**：在同一代码仓库对同一上下文毫秒级无缝换号接力、或通过 MCP 同时拉起十几个账号高频跑自动化批处理，在服务端侧仍呈现出明显的非自然人机协同特征；建议合理设置自动接力冷却时间（默认 `120s`+）与 MCP 额度止损线（`≥20%`），专号专用。
