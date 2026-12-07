# agy-route 项目规划与迭代路线图

> **定位**：面向 Google Antigravity（`agy` CLI 与桌面 IDE）的零依赖（零 Node.js、零 Python）纯原生 Rust + GPUI 多账号管理、严格代理出口隔离、免 TUN 三路动态分流与原生前端增强工具。  
> **仓库**：`weidu12123/agy-route`（当前 Private，待最终公开前核查与发布流程就绪后切换 Public）  
> **当前测试基线**：`cargo test` **72/72 零警告通过**（64 单元测试 + 7 真实 TCP E2E 安全分流测试 + 1 GPUI 全视图 UI 测试）；`cargo build --release`（thin LTO + `codegen-units = 16` + symbols strip）零警告通过。

---

## 1. 产品核心能力与架构边界

1. **免 TUN 进程级动态路由与三路分流（`127.0.0.1:18921`）**
   - 不改官方 Antigravity 本体、不改系统路由表、无需管理员权限，附带 `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` 防止 WebRTC 泄露本机 IP。
   - 支持热切换 **智能分流 (`split`) / 全局账号代理 (`global`)** 与 **非规则默认兜底 (`前置代理` / `本机直连`)**，无需重启 IDE。
   - **三栏常驻规则引擎（`src/bridge/split.rs`）**：账号出口（内置 Google/Antigravity 核心护栏不可绕过 + 未知公网纯 IP 兜底 + 自定义）、前置代理（自定义强制走本地跳板）、本机直连（内置回环/私网段 + 自定义单独直连例外），自定义规则按最长后缀优先匹配。
2. **严格隔离（Fail-Closed）**
   - 每个账号绑定固定代理节点（允许干净节点多号共用），严禁 failover 跨出口切换、严禁直连回退。
   - 单号专属桥接端口（`:109XX`，供 Camoufox 隔离浏览器 / OAuth / 探测使用）**绝不做任何分流**，保证人机验证、申诉与 IP 校验 100% 落在绑定住宅 IP。
3. **100% 纯 Rust 原生前端增强宿主（`PowertoolsHost`）**
   - 将精简后的核心浏览器模块（`assets/native_ui/`，全面更名为 `agy-route` 并裁剪 ~190 KB 无关 C 类魔改玩具，后端 `enforce_core_boundaries()` 强收敛防旧配置回流，保留 MIT 致谢）编译内嵌至单文件 `agy-route.exe`（`src/core/powertools_bundle.rs`），通过纯 Rust RFC 6455 持久化 CDP 客户端（`src/core/cdp_client.rs` + `src/core/ide_ui.rs`）与本地 SQLite/Protobuf/`transcript.jsonl` 遥测引擎（`src/core/session_telemetry.rs`）提供完整功能（实时任务进度、单账号归因与健康时间线、2026-12 标准 API 参考价、居中 880px 单页清爽设置页），彻底摆脱 Node.js。
4. **后台错峰巡检 + 数据面验封门禁**
   - 后台定时巡检（默认 2 小时、仅走控制面零推理开销、LRU + 窗口重置感知 + 8–18s 串行随机抖动 + 30m 失败退避）自动捕获订阅掉级（`PRO → FREE`）、需验证与恢复事件。
   - 手动刷新与切号前门禁保留数据面 `generateContent` 探针，准确拦截 `403 TOS_VIOLATION`。
5. **自定义顺位编排与三层防打断自动接力（`src/core/autoswitch.rs` + `src/core/session_telemetry.rs`）**
   - 支持自定义触发阈值（`0% / 5% / 10% / 15% / 20%`，内置防乒乓候选余量下限）、执行模式（`自动倒计时` / `仅提醒不重启`）、编排顺位优先 + 可选池内健康号回退，并实时向已注入 IDE 页面广播设置更新。
   - **三层防打断硬锁**：前端活跃执行态 + 本地只读 SQLite `conversation_summaries.db`（`CASCADE_RUN_STATUS_RUNNING` / `not_fully_idle`）权威判忙 + 连续空闲缓冲与倒计时逐秒复核，确保对话与后台子 Agent 工作中绝不打断。
6. **终端专属启动器、`agy` 原生遥测状态栏与美化 CLI（`src/core/cli_shims.rs` + `src/core/cli_statusline.rs` + `src/cli_style.rs`）**
   - 在 `<data_dir>/shims` 自动生成便携 `.cmd` 启动器（含 `agyr`、`agy-route-cli`、短别名及可选托管原 `agy`）并注册至 Windows User `PATH`；智能选路（与 `:18921` 同号复用三栏分流，异号回落专属 `:109XX` 单号隔离），支持 `agyr next -c` 顺位接力续聊与旧 PowerShell `$PROFILE` 清理。
   - **官方 `agy` CLI 底部 2 行实时遥测状态栏（`agy-route-cli statusline`）**：对接 `~/.gemini/antigravity-cli/settings.json` 的 `statusLine` 协议，跳过 Tokio 建堆同步快速响应（<5ms，Windows 无双引号防 Go `cmd /c` 转义），实时展示上下文进度条与缓存率、增量生成速度 `tok/s`、5H/周剩余额度与重置倒计时、当前账号与专属隔离出口及估算费用，并在 GPUI 桌面端「设置 → 终端与安全」与 IDE 注入设置页双向独立展示一键开关。
   - **零依赖终端排版引擎**：Windows VT 真彩 + `NO_COLOR`/管道自动降级、CJK 东亚宽字符齐列表格（`ls --ok --json` 补 `5H/周` 配额、`proxy status --up --json`）、6 分组彩色 `--help` 与全状态命令 `--json` 支持。
7. **多账号并发 `agy` CLI MCP Server（`agy-route-cli mcp`，`src/core/mcp_{runner,server,config}.rs`）**
   - 内置标准 MCP JSON-RPC 2.0 stdio 服务端，提供 6 个编排工具（`agy_list_accounts` / `agy_run` / `agy_spawn` / `agy_status` / `agy_wait` / `agy_kill`），让 Antigravity IDE、Claude Code、Codex CLI 等客户端同时拉起并协同多个隔离账号的 `agy` CLI worker。
   - **严密隔离与防串号机制**：强制每个 worker 走目标账号专属 `:109XX` 单号桥接（绝不复用 `:18921`、绝不直连）；启动前预刷新 60m Token 并设置 45m 硬超时防中途回写；约 1.5s 串行 RAII Keyring 与 `installation_id` 借还 + 启动日志 OAuth 邮箱 Fail-Closed 校验，确保本机主 IDE 会话零扰动。
   - **管控护栏与统一接入**：支持账号暴露白名单（全部健康号 / 仅勾选白名单）、额度止损线（默认 `≤ 20%` 停派，窗口重置自动恢复）、默认只读 `--mode plan` 与全局只读总闸，以及 Antigravity / Claude Code / Codex 三端一键无损写入（`.agy-route.bak` 备份）与统一 JSON / Codex TOML /「复制给 AI 自动配置」提示词。

---

## 2. 界面与设计系统（已完成 ✅）

- **顶栏架构（`h=52px`）**：
  - 左侧：B3 极光无框透明叠影品牌标 + **一体化冷灰磨砂分段导航轨道**，8 个一级板块严格统一为零后缀徽章的 `[图标 + 标题]`：`总览 | 账号 | 代理桥 | 出站路由 | MCP | 前端注入 | 设置 | 日志`；选中项采用宝石靛蓝渐变与柔和辉光阴影。
  - 右侧：恒定宽度的 `免 TUN IDE :18921` 实时灯胶囊 + 昼夜切换圆钮 + 橙色 `+` 主圆钮；页内搜索框归位至「账号 / 代理桥 / 日志」各自筛选栏右侧，彻底消除窄窗重叠。
- **双色板层次（`src/ui/palette.rs`）**：
  - 浅色模式采用冷雾灰蓝页底（`#f3f5f9 → #eaedf4`）托起纯白毛玻璃卡片；深色模式采用深蓝炭底（`#0f1117 → #090b10`）。
  - 恢复克制的多色阶语义强调色：靛蓝（`#4f46e5`，账号出口/主导航）、翡翠绿（`#059669`，前置代理/健康配额）、暖琥珀（`#d97706`，本机直连/预警）、宝石蓝（`#2563eb`，PRO）与星耀紫（`#7c3aed`，ULTRA）。
- **核心页面**：
  - **总览**：4 色 KPI 卡片 + 「当前会话」（常驻 `启动/重启 IDE`、`启动 agy`、`刷新额度`、`接力 #顺位` 与挂起/倒计时/提醒状态条）+ 「实时路由」（可直达出站路由）+ 底部「接力顺位」三卡箭头流水线（`当前 → 下一顺位 → 第 3 顺位` + 一键展开完整切换顺序）。
  - **账号**：卡片/列表双视图 + 顶栏「编排顺位」双层点选弹窗（上层 `1 → 2 → 3` 轨道微调，下层点击即编号健康账号网格）+ 居中毛玻璃管理弹窗（含终端短别名）+ 「巡检刷新 / 最佳接力 / 捕获当前 / 批量导入」+ 同出口 Camoufox 过验证与申诉。
  - **代理桥**：双模桥接（托管/外部）、实时连接与流量遥测、链路拓扑展示与单节点探活。
  - **出站路由（独立全宽页）**：一体化出站模式/默认兜底/跳板状态顶栏 + 实时域名命中检测与三目标录入 + **常驻三栏并排规则目录（账号出口 / 前置代理 / 本机直连）**。
  - **MCP（独立页）**：多账号并发 `agy` CLI MCP 控制台，包含实时暴露/保护计数、额度止损与全局只读开关、两列可点选账号白名单池、Antigravity / Claude Code / Codex 一键安装或移除，以及 JSON / Codex TOML / AI 自动配置提示词一键复制。
  - **前端注入（独立页）**：CDP 宿主在线态、中文汉化/紧凑排版、精简自动接力规则条（模式/阈值/分组/空闲缓冲 + 直达编排弹窗入口）、Antigravity 路径探测与免 TUN 快捷方式。
  - **设置（左侧 4 分类导航）**：常规与托盘（含后台状态巡检）、代理与协议（跳板/路由端口/HTTP1.1/协议参数）、隔离浏览器（Camoufox 在线安装与认领）、终端与安全（`agyr` 启动器安装/托管/旧 Profile 清理、独立「agy CLI 底部遥测状态栏（statusLine）」卡片与一键开关、MCP 页面直达入口与原机基线回滚）。
  - **日志**：双子页「账号审计」与「代理日志」（2.5s 自动刷新、按出口过滤、冻结出口名、点击复制）。

---

## 3. 迭代里程碑总览

### Phase 1：原生桌面重塑与体验打磨（已完成 ✅）
- [x] B2/B3 极光叠影图标体系、52px 无侧栏顶栏与浅/深色板层次升级
- [x] 8 板块统一分段导航轨道、全站去噪、页内搜索归位与分段控件统一
- [x] 居中毛玻璃「账号管理」弹窗、双模式「添加账号」弹窗与 5 秒防误操作保护
- [x] 修复 Windows Terminal (`wt.exe`) 分号拆窗 bug（改用 UTF-16LE Base64 `-EncodedCommand`）与总览页常驻 IDE 启动入口

### Phase 2：端到端闭环、纯 Rust 宿主与智能分流（已完成 ✅）
- [x] **纯 Rust Camoufox 隔离浏览器闭环**：进程直驱、国家指纹对齐、应用内一键下载安装便携内核、存量 Profile 认领与运行态感知
- [x] **纯 Rust `PowertoolsHost` 持久化 CDP 宿主**：零 Node.js、16 模块内嵌编译、本地 SQLite/Protobuf/`transcript.jsonl` 遥测与搜索、`/compact` 后 `compactedPending` 即时回落、IDE 左下角健康号 `U+P | Pro | Ultra | Free` 筛选
- [x] **后台错峰状态巡检**：2h 默认周期、控制面轻量探测、LRU + 重置窗口调度、降级/恢复审计与 Toast 告警
- [x] **热生效三路出站分流与代理审计日志**：`:18921` 三栏引擎 + Google 核心护栏 + 最长后缀优先 + 独立「出站路由」全宽三栏界面 + `日志 → 代理日志` + 7 项真实 TCP E2E 安全分流测试
- [x] **`agyr` 终端启动器与顺位接力**：`agyr` / `agyr-<别名>` / `agyr next -c`、`PATH` 自愈、可选托管原 `agy` 命令与旧 PowerShell Profile 清理
- [x] **自定义阈值、三层防打断自动接力与前端编排交互**：总览三卡箭头流水线 + 完整顺位展开、账号页双层点击编号 `1 → 2 → 3` 编排弹窗、前端 + SQLite + 连续空闲缓冲防打断锁、IDE 注入端实时配置热广播与真机实测闭环
- [x] **多账号并发 `agy` CLI MCP Server 与独立 `MCP` 管理页**：标准 stdio MCP 6 工具、`KeyringLeaseGuard` 串行借还 + `:109XX` 强隔离双号并发真机闭环、账号白名单与额度止损保护、三端一键无损接入与统一 AI 自动配置提示词
- [x] **全盘 4 维度 Review 与系统性安全/并发/UI/合规加固（4-Sprint）**：本地控制 API `X-Agy-Token` + Origin/Host/参数拦截、`ShellExecuteW` 去命令注入、Win32 原生 UTF-16 `PATH` 读写、跨进程 Keyring 命名互斥锁 + DPAPI 崩溃自愈、Windows Job Object 进程树回收、MCP 并发分发、`toml_edit` AST 配置编辑、SQLite 判忙 Fail-Closed 与局部更新、编排弹窗滚动/最小窗宽/高危 2-Click 确认、MIT 第三方许可与 GitHub CI 落地
- [x] **注入前端去壳精简 + 遥测/定价修复 + CLI 全面美化 + `agy` 原生 `statusLine` 遥测状态栏**：IDE 注入前端更名 `agy-route`、精简为居中 880px 单页 5 区块（砍掉全部 39 项 C 类魔改玩具与 5 个未用 JS 模块，后端 `enforce_core_boundaries()` 强保护）、修通实时「任务进度」/单账号归因/错误与健康时间线/Gemini 4 正式定价/全量按钮 RPC；实现零依赖 `cli_style.rs` 分组彩色帮助与 CJK 齐列表格（`--ok`/`--up`/`--json`）及 `cli_statusline.rs` 原生 2 行底部遥测状态栏（并在 GPUI 桌面端与 IDE 设置页双端独立展示与一键开关）；`Cargo.toml` 调整 `codegen-units = 16` 根治 Windows MSVC ThinLTO 偶发卡死与堆损坏

### Phase 3：打包安装与开源公开发布（v1.0 Public Release · 就绪待公开）
- [x] **安装与分发方案**：内置 660px 首次初始化向导 + 启动 4 项路径自愈；落地免 UAC 用户级 Inno Setup `.exe` 安装脚本（`installer/agy-route.iss`）与便携 `.zip` + `SHA256SUMS.txt` 双产包自动发布流水线
- [x] **开源终审与全盘加固**：完成 4 维全盘代码终审（Win32 文件锁跨 `.await` 修复、`statusline` 只读 SQLite + 会话级速度缓存、`--disable-quic`、Camoufox 强防漏、`agyr` vs `agyr-<别名>` 严格隔离、IDE 双环配额 `5h/周` 默认显示、`loadCodeAssist` 超时防假降级、全工作区隐私 100% 脱敏与 6 个零引用死文件清理、MIT 第三方版权补全）
- [ ] **Git 历史清洗与公开仓库**：基于脱敏后的最终 HEAD 创建干净的 `v1.0.0` 单提交开源基线（移除历史提交中的个人邮箱与测试数据），经明确确认后将 `weidu12123/agy-route` 切换为 Public 并打标 `v1.0.0` 触发正式发布

---

## 4. 研发与运维纪律

- **零中断原则**：本机 IDE 依赖运行中 `agy-route.exe`（`:18921`）时，绝不强杀守护进程；构建 Release 前先将旧可执行文件重命名为 `target\release\.running-old-<HHMMSS>.exe`，编译完成后由用户从托盘平滑重启切换。
- **测试准入**：任何路由、遥测或 UI 改动均需通过 `cargo test` 全量零警告与 `cargo build --release` 零警告。
