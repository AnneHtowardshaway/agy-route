# agy-route 全功能使用手册总目录

欢迎查阅 **`agy-route`（v1.1.0 · Windows x64 & macOS arm64/x86_64）** 官方功能使用手册体系。本目录覆盖桌面端全部 **9 个一级功能页面**、**系统托盘/菜单栏守护**、**免 TUN 桌面启动器** 以及 **`agy-route-cli` / `agyr` / `statusLine` 终端工具链**。

---

## 一、全局架构与流量隔离全景图

```mermaid
flowchart TB
    subgraph Clients["受管客户端与外部编排器"]
        App["Antigravity 桌面端 / Antigravity IDE"]
        CLI["agyr / agy CLI (+ 2行实时 statusLine)"]
        Browser["Camoufox 单号隔离浏览器<br/>(OAuth · 过验证 · 去申诉 · Gemini Web)"]
        ExtAI["外部 AI 客户端<br/>(Claude Code · Codex · Antigravity MCP)"]
    end

    subgraph Core["agy-route 本地守护核心 (100% 本地 · 零系统代理污染)"]
        Router[":18921 三路智能分流引擎"]
        Pool[":10900-10999 单号双协议代理桥<br/>(HTTP CONNECT + SOCKS5 · Fail-Closed)"]
        MCP["stdio 并发 MCP Server<br/>(额度止损线 · 只读护栏 · 白名单)"]
        WebBridge["Gemini-Bridge 托管 (:47645)<br/>+ Native Messaging v1"]
        CDP["纯 Rust CDP 前端增强 & 空闲监测"]
    end

    subgraph Outbound["三路出站去向"]
        ResIP["账号专属住宅/ISP 代理<br/>(可经本地跳板级联 · 断线阻断不降级)"]
        LocalHop["本机前置跳板<br/>(Clash / FlClash / v2rayN / Surge)"]
        Direct["本机网卡直连<br/>(localhost / 内网 / 自定义直连域)"]
    end

    App -->|"进程级 --proxy-server"| Router
    CDP <-->|"127.0.0.1 WebSocket"| App
    CLI -->|"同号复用 :18921 或直走 :109XX"| Pool
    Browser -->|"单号锁定 + 固定原生指纹"| Pool
    ExtAI -->|"JSON-RPC 2.0"| MCP -->|"每 Worker 独立端口"| Pool
    Browser <-->|"本机审批"| WebBridge

    Router -->|"Google / Antigravity 核心域 + 公网纯 IP"| Pool
    Router -->|"第三方 API / GitHub / 遥测周边"| LocalHop
    Router -->|"回环与局域网"| Direct
    Pool -->|"Fail-Closed 严格锁定"| ResIP
```

---

## 二、分功能专项使用手册导航

| 编号 | 功能模块（对应顶栏页面 / 入口） | 手册文档链接 | 核心解决场景 |
| :---: | :--- | :--- | :--- |
| **01** | **初始化向导、启动器与总览接力**<br/>（首次向导 · `Antigravity 启动器` · `总览`） | [01-onboarding-and-dashboard.md](./01-onboarding-and-dashboard.md) | 首次环境体检、一键安装 Camoufox/CLI、免 TUN 启动客户端、查看 4 项 KPI 与三卡接力链 |
| **02** | **账号管理、多源导入、额度与隐私遮蔽**<br/>（`账号` · 顺位编排 · 顶栏眼睛按钮） | [02-accounts-quota-and-privacy.md](./02-accounts-quota-and-privacy.md) | OAuth/RT 添加账号、Cockpit Tools 加密备份直读导入、CPA 5H/周额度查看、过验证/申诉、`⌘⇧M` / `Ctrl+Shift+M` 一键隐私脱敏 |
| **03** | **代理桥接池与多号拥挤度治理**<br/>（`代理桥` · `:109XX` / `:108XX`） | [03-proxy-bridge-pool.md](./03-proxy-bridge-pool.md) | 添加/批量导入 SOCKS5/HTTP 节点、配置前置跳板级联、单节点四步测速与 **Google 送中检测**、治理 `≥3` 号拥挤节点 |
| **04** | **`:18921` 三路智能分流路由**<br/>（`出站路由`） | [04-smart-split-routing.md](./04-smart-split-routing.md) | 切换 `智能分流` / `全局账号代理`、自定义三栏域名规则、使用域名实时命中测试器节约独享住宅流量 |
| **05** | **多号并发 MCP Server**<br/>（`MCP` · `agy-route-cli mcp`） | [05-concurrent-mcp-server.md](./05-concurrent-mcp-server.md) | 一键接入 Antigravity / Claude Code / Codex、配置 `≤20%` 额度止损线与只读护栏、并发调用 6 大隔离 Worker 工具 |
| **06** | **Web 桥接（Gemini-Bridge + Camoufox）**<br/>（`Web 桥接` · `agy-route-cli bridge`） | [../web-bridge-manual.md](../web-bridge-manual.md) | 单号同出口拉起预装扩展的隔离 Camoufox，让 Gemini 网页版通过 Cloudflare 隧道与页内 Diff 审批安全读写本地代码仓；同一项目多账号按「接力」单写者推进（交接模板见第六节） |
| **07** | **原生前端增强与低余量自动接力**<br/>（`前端注入`） | [07-ide-cdp-enhancement.md](./07-ide-cdp-enhancement.md) | 开启窗口内嵌额度环与中文汉化、配置 Agent 空闲防打断自动换号、区分 `Antigravity` 与 `Antigravity IDE` 双客户端路径 |
| **08** | **命令行、`agyr` 隔离启动与实时 `statusLine`**<br/>（`agy-route-cli` · `agyr`） | [08-cli-agyr-and-statusline.md](./08-cli-agyr-and-statusline.md) | 在任意终端使用 `agyr` / `agyr-<别名>` / `agyr next -c` 隔离运行、开启 `<5ms` 双行实时遥测状态栏、查阅全量 CLI 命令字典 |
| **09** | **事件审计日志、系统设置与原机基线回滚**<br/>（`日志` · `设置`） | [09-logs-settings-and-baseline-recovery.md](./09-logs-settings-and-baseline-recovery.md) | 排查切号与代理分流日志、查阅四大设置分区默认值、理解本机凭据加密与一键无损回滚首次接管前原机基线 |

---

## 三、全局外壳、顶栏快捷控件与托盘速查

### 1. 顶栏常驻控件（从左至右）
- **`agy-route` 品牌徽标**：点击任意位置一键返回 `总览` 页。
- **9 大一级导航标签**：`总览` · `账号` · `代理桥` · `出站路由` · `MCP` · `Web 桥接` · `前端注入` · `设置` · `日志`。
- **右侧全局操作区**：
  1. **`独立路由 :18921` 状态胶囊**：绿灯呼吸表示动态路由在线，点击直接免 TUN 启动受管 `Antigravity`。
  2. **账号隐私遮蔽圆钮（`Eye` / `EyeOff`）**：一键脱敏全界面 11 类账号隐私信息（支持快捷键 `⌘⇧M` [macOS] / `Ctrl+Shift+M` [Windows]）。
  3. **昼夜主题圆钮（`Moon` / `Sun`）**：在浅色毛玻璃（默认）与深色主题间即时切换。
  4. **橙色 `+` 快捷新建圆钮**：在 `代理桥` 页打开「新增专属桥接出口」弹窗；在其他任意页面打开「添加账号」弹窗。

### 2. 全局键盘快捷键
| 快捷键（macOS / Windows） | 功能说明 |
| :--- | :--- |
| `⌘ + Shift + M` / `Ctrl + Shift + M` | 全局开启或关闭「账号一键遮蔽（隐私模式）」，状态自动持久化 |
| `Esc` | 关闭当前打开的弹窗，或取消 5 秒二段确认按钮的待确认状态 |

### 3. 系统托盘（Windows）与菜单栏图标（macOS）
关闭主窗口时，默认最小化驻留后台以保持 `:18921` 与 `:109XX` 代理桥不断线。右键托盘/菜单栏图标可执行：
- **`打开 agy-route 主界面`**（Windows 下左键单击图标亦可直接唤醒）
- **`通过独立路由启动 Antigravity`**
- **`退出（同时停止本地桥接）`**（升级便携版或释放全部本地监听端口时使用）

---

## 四、推荐阅读路线与已知风险排查

- **新用户 3 分钟首次配置**：按顺序阅读 **`01 初始化向导`** → **`03 代理桥接池`** → **`02 账号导入`**。
- **多号重度编码与防打断接力**：阅读 **`04 智能分流`** → **`07 自动接力`** → **`08 agyr 与 statusLine`**。
- **安全审计与风控防封必读**：请参阅仓库级安全审计报告 [../bug-checklist.md](../bug-checklist.md)，了解多入口混用时的防串号注意事项与 Google 账号风控物理边界。
