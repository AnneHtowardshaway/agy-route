# agy-route 活跃 BUG 与漏洞总控索引（`INDEX`）

> **最小读取规范**：新增或归档 BUG 前请按需阅读 [bug-lifecycle.md](../../.agents/rules/bug-lifecycle.md)。**严禁**为新增一条 BUG 而全量读取 `active/` 或 `archive/` 下的历史详情文件。  
> **已解决归档台账**：[ARCHIVE_INDEX.md](ARCHIVE_INDEX.md) ｜ **波次路线图与物理边界**：[bug-checklist.md](../bug-checklist.md)

## 水位线与统计（单调递增，已归档编号永不复用）

| 指标 | `P0` | `P1` | `P2` | `P3` | 合计 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **活跃未解决 (`active/`)** | 2 | 17 | 6 | 2 | **27** |
| **已解决归档 (`archive/`)** | 0 | 0 | 0 | 0 | **0** |
| **下一可用编号 (`Next ID`)** | `BUG-P0-03` | `BUG-P1-18` | `BUG-P2-07` | `BUG-P3-03` | — |

---

## 1. 控制面 / OAuth / 验封协议栈（`active/control-oauth/` · 1 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P0-01` | **P0** | W2 | `rustls` 无压缩头 + H2 非法 `Connection: close` + 占位/空 UA + 403 连敲 `sandbox` + 切号前固定 `"hi"` 探针 | [BUG-P0-01](active/control-oauth/BUG-P0-01-control-oauth-fingerprint.md) |

## 2. 代理桥 / 分流规则 / 长连接（`active/proxy-routing/` · 3 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P1-05` | **P1** | W1 | `SaveSettings` / `/api/reload` / 换绑节点在不关停桌面端时静默热切 `:18921` 出口导致 IP 瞬移或串号 | [BUG-P1-05](active/proxy-routing/BUG-P1-05-hot-reload-active-ide-route.md) |
| `BUG-P1-07` | **P1** | W1 | 分流保护域缺失 Google ccTLD / `gmail.com` / `web.app`；桌面端缺 `--host-resolver-rules` 与本机 DNS 泄漏点 | [BUG-P1-07](active/proxy-routing/BUG-P1-07-split-cctld-and-local-dns.md) |
| `BUG-P1-08` | **P1** | W1 | 切换分流模式（`split -> global`）或切号时既有 `hop` / `direct` 长连接不断流 | [BUG-P1-08](active/proxy-routing/BUG-P1-08-hop-direct-keepalive-leak.md) |

## 3. 桌面端生命周期 / 本地隔离 / `agyr` CLI（`active/desktop-cli/` · 7 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P0-02` | **P0** | W2 | 默认共享 `userData` 残留 `Crashpad` GUID / `Cookies` / `TransportSecurity`；`Ide` 目标漏写 `installation_id` | [BUG-P0-02](active/desktop-cli/BUG-P0-02-shared-userdata-residuals.md) |
| `BUG-P1-01` | **P1** | W1 | `--launch-ide` 与 `"proxy.relaunch"` 未拦截未托管实例或吞掉关停错误，Electron 单实例锁吞掉 `--proxy-server` | [BUG-P1-01](active/desktop-cli/BUG-P1-01-singleton-lock-swallows-proxy.md) |
| `BUG-P1-02` | **P1** | W3 | 启动客户端剥离 `NODE_USE_ENV_PROXY`，Electron/Extension Host 内置 Node 原生请求存在直连窗口 | [BUG-P1-02](active/desktop-cli/BUG-P1-02-scrub-node-use-env-proxy.md) |
| `BUG-P1-04` | **P1** | W1 | `agyr next` 跳预检并经 `/api/reload` 间接热切 `:18921`；`agyr-<alias>` 2.5s 盲等且 `SIGINT` 跳过还原 | [BUG-P1-04](active/desktop-cli/BUG-P1-04-agyr-next-reload-and-blind-wait.md) |
| `BUG-P1-06` | **P1** | W1 | macOS `close_desktop_processes` 在 `SIGKILL` 兜底阶段遗漏 Helper 与 Extension Host 孤儿子进程 | [BUG-P1-06](active/desktop-cli/BUG-P1-06-macos-sigkill-orphan-helpers.md) |
| `BUG-P1-17` | **P1** | W2 | 三端产品（`Antigravity` 2.x / `Antigravity IDE` / `agy` CLI）切号全局强耦合，GUI 缺 `Ide` 托管且新版 IDE `agy --hub` 进程识别失配 | [BUG-P1-17](active/desktop-cli/BUG-P1-17-tri-product-switch-coupling-and-ide-hub.md) |
| `BUG-P3-01` | **P3** | W4 | `agy-route-cli`（`ls` / `current` / `bridge status`）终端表格输出尚未联动账号一键隐私遮蔽 | [BUG-P3-01](active/desktop-cli/BUG-P3-01-cli-privacy-mask-unlinked.md) |

## 4. MCP 多号并发调度与配置（`active/mcp-concurrency/` · 4 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P1-03` | **P1** | W3 | MCP Worker 短时 Keyring 租约（1.5s–14s）与运行中桌面端无协作锁发生凭据竞态，多 Worker 共用 `~/.gemini` | [BUG-P1-03](active/mcp-concurrency/BUG-P1-03-mcp-keyring-lease-race.md) |
| `BUG-P1-12` | **P1** | W3 | MCP `account="next"` 无在途并发感知导致多 Worker 100% 扎堆同一副号；`agy_list_accounts` 漏返运行中任务数 | [BUG-P1-12](active/mcp-concurrency/BUG-P1-12-mcp-next-concurrent-pileup.md) |
| `BUG-P1-13` | **P1** | W1 | MCP `spawn_job` 改写全局 Keyring 前仅探活本地 TCP 端口，漏做 `preflight_google_api_via_port` 出口 TLS 预检 | [BUG-P1-13](active/mcp-concurrency/BUG-P1-13-mcp-missing-tls-preflight.md) |
| `BUG-P2-05` | **P2** | W3 | 空配额快照（`quota: None`）绕过 MCP 额度止损线；`mcp_view` / `gemini_bridge_view` 轻量开关滥用 `SaveSettings` | [BUG-P2-05](active/mcp-concurrency/BUG-P2-05-mcp-null-quota-bypass-and-ui-save.md) |

## 5. Web 桥接（Gemini-Bridge）+ Camoufox 隔离浏览器（`active/web-bridge-browser/` · 6 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P1-09` | **P1** | W1 | `OpenOAuthInBrowser` 冷启动 Camoufox 前漏做出口 TLS 预检，且含 `if/else` 相同代码块死分支 | [BUG-P1-09](active/web-bridge-browser/BUG-P1-09-oauth-browser-missing-preflight.md) |
| `BUG-P1-14` | **P1** | W1 | Named Tunnel Token 经 `--tunnel-token` 命令行明文暴露于进程列表（与注释矛盾）且明文存于 SQLite | [BUG-P1-14](active/web-bridge-browser/BUG-P1-14-tunnel-token-cli-arg-exposure.md) |
| `BUG-P1-15` | **P1** | W1 | `GeminiBridgeSupervisor` 未建进程组 / Windows JobObject，停止或强杀时 `cloudflared` 逃逸为孤儿进程 | [BUG-P1-15](active/web-bridge-browser/BUG-P1-15-gemini-bridge-orphan-cloudflared.md) |
| `BUG-P1-16` | **P1** | W1 | Camoufox 冷启动 `-no-remote` 与运行中 `-new-tab` 复用冲突，且复用窗口时漏检 Bridge 扩展挂载状态 | [BUG-P1-16](active/web-bridge-browser/BUG-P1-16-camoufox-no-remote-newtab-conflict.md) |
| `BUG-P2-01` | **P2** | W2 | Camoufox 未填地区码默认美东时区，账号换绑其他国家节点后指纹不更新时区导致 IP 与 JS 时区冲突 | [BUG-P2-01](active/web-bridge-browser/BUG-P2-01-camoufox-timezone-drift.md) |
| `BUG-P2-06` | **P2** | W4 | Web 桥接一键安装隐式依赖外部 `git`/`node`/`python` 且缺 Commit/SHA256 校验；预检失败误清节点延迟 | [BUG-P2-06](active/web-bridge-browser/BUG-P2-06-web-bridge-supply-chain-and-probe.md) |

## 6. CDP 前端注入 / 工程质量 / CI 打包 / 文档（`active/ui-ci-engineering/` · 6 项）

| 编号 | 级别 | 波次 | 摘要 | 详情文件 |
| :--- | :---: | :---: | :--- | :--- |
| `BUG-P1-10` | **P1** | W1 | `.gitignore` 未忽略 `/docs/plans/` 本地过程目录，易在 `git add .` 时误提交本地环境记录 | [BUG-P1-10](active/ui-ci-engineering/BUG-P1-10-gitignore-docs-plans-leak.md) |
| `BUG-P1-11` | **P1** | W3 | `Antigravity 2.39.0` 工作台 DOM 变更导致 `native-bindings.js` 抛 `HC/IC missing` 兼容异常停用 | [BUG-P1-11](active/ui-ci-engineering/BUG-P1-11-antigravity-239-cdp-dom-break.md) |
| `BUG-P2-02` | **P2** | W4 | `TelemetryUpdated` 与 `SaveSettings` 大载荷未 `Box` 装箱；`cargo clippy` 积压 `477` 条告警 | [BUG-P2-02](active/ui-ci-engineering/BUG-P2-02-unboxed-events-and-clippy-debt.md) |
| `BUG-P2-03` | **P2** | W4 | `ci.yml` 仅触发 `main`（特性分支无双端门禁）；Windows 打包脚本回退版本号滞留在 `"1.0.0"` | [BUG-P2-03](active/ui-ci-engineering/BUG-P2-03-ci-branch-blindspot-and-win-ver.md) |
| `BUG-P2-04` | **P2** | W4 | `modals.rs`（4,239 行）与 `daemon/mod.rs`（4,015 行）巨石膨胀；`std::env::var` 散落 11 文件 | [BUG-P2-04](active/ui-ci-engineering/BUG-P2-04-monolith-files-and-scattered-env.md) |
| `BUG-P3-02` | **P3** | W4 | 双语 `README` 残留旧词 `重启 IDE` 且漏记新功能；本机 `dist/` 待重打包刷新 | [BUG-P3-02](active/ui-ci-engineering/BUG-P3-02-readme-sync-and-dist-repack.md) |
