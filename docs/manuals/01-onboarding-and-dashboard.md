# 01 · 首次初始化向导、Antigravity 启动器与总览接力手册

本手册介绍首次安装 `agy-route` 后的自动化环境初始化、免 TUN 桌面启动器的安全接管机制，以及 `总览` 页面的日常监控与一键接力操作。

---

## 一、首次初始化向导（1 分钟配齐环境）

当首次运行 `agy-route`（且本地尚无已导入账号与代理节点）时，会自动弹出 **「欢迎使用 agy-route · 首次初始化」** 向导；日后也可随时在 **`设置 → 常规与托盘`** 顶部点击 **`打开初始化向导`** 重新呼出。

### 1. 本机环境自动体检（4 张状态卡）
点击右上角 **`重新探测`** 可随时刷新本机状态：
1. **Antigravity 桌面客户端**：自动按 6 级优先级扫描本机 `Antigravity` 版本与安装路径；若未安装可点 **`官网下载`** 或 **`选择路径`** 手动指定。
2. **`agy` 终端 CLI（可选）**：未安装时支持点击 **`一键安装`**（自动借道下方所选前置跳板加速下载）或手动 **`选择路径`**。
3. **Camoufox 隔离指纹浏览器（强烈推荐）**：用于单号独立指纹 OAuth 登录、过验证、去申诉及 Gemini Web 桥接。点击 **`一键安装`** 即可在界面内查看实时百分比与 MB 进度条完成便携版内核部署（macOS 自动剥离 Gatekeeper 隔离属性）。
4. **前置代理跳板（Clash / FlClash / v2rayN / Surge 等）**：
   - 自动扫描本机正在监听的常见代理端口并以绿点标注实测延迟（如 `:7890`、`:7897`、`:10808`、`:6152`）；
   - 如果你的上游住宅代理需要经过本机客户端中转才能连通海外，直接点击对应端口胶囊（或输入自定义端口点 **`测通`**）；如果上游代理在国内可直连，选择 **`直连（无跳板）`** 即可。

### 2. 一键接管配置开关
- **创建 `Antigravity 启动器`**（默认开启）：
  - **macOS**：在 `~/Desktop/Antigravity 启动器.app` 与 `~/Applications/Antigravity 启动器.app` 生成原生应用包（支持 Spotlight / Launchpad 搜索与文件夹拖拽打开）；
  - **Windows**：在桌面与开始菜单生成 `Antigravity 启动器.lnk` 快捷方式。
- **开启系统登录静默自启**（默认开启）：登录系统后静默驻留托盘/菜单栏，持续守护 `:18921` 路由。
- **安装 `agyr` 与 `agy-route-cli` 终端命令**：检测到 `agy` CLI 时默认开启。
- **启用 `agy` CLI 底部 2 行实时遥测状态栏（`statusLine`）**：检测到 `agy` CLI 时默认开启。
- **顺带捕获本机当前已登录账号**（条件显示）：若系统 Keychain / Credential Manager 中已有登录态，默认勾选入库（入库后请尽快为其绑定专属出口节点）。

确认无误后点击右下角 **`一键完成初始化并进入`**。

---

## 二、`Antigravity 启动器` 与托管启动安全机制

```mermaid
sequenceDiagram
    participant User as 用户双击「Antigravity 启动器」<br/>或点击「启动/托管重启 Antigravity」
    participant Daemon as agy-route 守护进程
    participant Router as :18921 动态分流路由
    participant Google as daily-cloudcode-pa.googleapis.com
    participant App as Antigravity 桌面客户端

    User->>Daemon: 触发受管启动 / 托管重启
    Daemon->>Router: 1. 确认当前账号已绑启用且未送中的代理节点
    Router->>Google: 2. 无凭据 Google API TLS 握手预检 (默认 6s 超时)
    alt 预检失败 (上游节点断流 / TLS 超时)
        Google--xRouter: 超时或连接拒绝
        Daemon-->>User: Fail-Closed 中止！保留现有运行窗口与凭据不改动，回写节点错误并弹 Toast
    else 预检通过 (<1s~2s 收到任意 HTTP 状态码)
        Google-->>Router: TLS 握手与隧道畅通
        Daemon->>App: 3. 清洗污染环境变量，注入 --proxy-server=http://127.0.0.1:18921<br/>禁用非代理 WebRTC UDP 与 QUIC，按需开启 HTTP/1.1 防断流
    end
```

### 核心安全护栏
1. **零系统代理污染**：仅对被拉起的 `Antigravity` 进程树注入 `--proxy-server=http://127.0.0.1:18921` 与 `HTTP_PROXY`/`HTTPS_PROXY`，本机微信、浏览器及其他开发工具完全不受影响。
2. **启动/重启前出口健康预检（Fail-Closed）**：在关闭现有窗口前，先经 `:18921` 到 Google Cloud Code API 做一次不带任何账号凭据的真实 TLS 握手测试。一旦上游节点挂死，**绝不盲目杀掉你正在使用的窗口**，而是直接报错指出故障节点名称与端口。
3. **防 WebRTC 真实 IP 泄漏**：自动注入 `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` 与 `--disable-quic`。

> **重要习惯**：日常打开 `Antigravity` 时，请养成从 **`Antigravity 启动器`** 或 `agy-route` 界面按钮启动的习惯。如果你直接从系统原图标裸开了未受管的 `Antigravity`，`总览` 页顶部会立即亮起橙色告警条：**`Antigravity 未经独立路由 (:18921) 运行`**，点击右侧 **`一键托管重启`** 即可一键收编至隔离路由。

---

## 三、`总览` 页面功能详解

### 1. 顶部 4 张全局 KPI 卡片
- **`可用 Pro`**：当前健康且已绑出口的 `ULTRA` / `PRO` 主力号数量，副标题汇总 `待验证` 与 `封禁` 数量。
- **`健康可用`**：全池可正常调度的总账号数（区分 Pro 与 Free）。
- **`代理桥接`**：`在线端口数 / 总节点数` 及当前前置跳板模式。
- **`独立路由`**：`:18921 在线` 状态及累计转发连接统计。

### 2. 中部左栏：`当前会话` 卡片
展示当前系统生效账号的身份、套餐徽章、绑定节点与公网出口 IP、`5H:Y% · W:X%` 双窗口剩余配额汇总及核心模型进度条。

- **底部 4 个高频操作按钮**：
  1. **`启动 Antigravity`** / **`托管重启 Antigravity`** / **`重启 Antigravity`**（受管运行中点击重启需在 **5 秒内二次点击 `确认重启 Antigravity?`**，防止手滑打断对话，按 `Esc` 可取消）。
  2. **`启动 agy`**：在新终端窗口以当前账号专属代理拉起 `agy` CLI。
  3. **`刷新额度`**：经当前账号专属 `:109XX` 出口单号实时刷新最新模型配额。
  4. **`接力 #N (<短标签>)`**（或 `接力下一 Pro`）：一键按编排顺位切往下一个健康主力号。

- **4 种自动换号实时状态横幅**（开启低余量自动接力后动态显示）：
  | 状态横幅 | 触发条件与交互按钮 |
  | :--- | :--- |
  | **Agent 判忙挂起态** | 额度已达阈值，但检测到有 Agent 正在流式输出或调用工具，自动挂起绝不打断 |
  | **空闲缓冲确认态** | Agent 刚结束回复，进入 `5s`（可调）连续空闲确认期，防止工具调用间隙误切 |
  | **自动倒计时态** | `自动倒计时` 模式下空闲确认完毕，弹出 `5s` 高亮倒计时条，可随时点 **`取消`** 中止 |
  | **半自动提醒态** | `仅提醒不重启` 模式下提示推荐目标号，由你手动点击 **`立即切换`** 或 **`稍后`** |

### 3. 中部右栏：`实时路由` 卡片
实时滚动展示最近命中 `:18921` 与各 `:109XX` 端口的域名、合并请求频次 `×N` 及分流去向徽章（`账号` / `前置` / `直连` / `阻断`），一眼确认核心流量是否严密命中账号专属出口。

### 4. 底部：`接力顺位` 三卡接力链
以 **`当前使用` → `下一顺位` → `第 3 顺位`** 三张横向卡片直观预告接下来的轮询接力路径：
- 点击右上角 **`编排顺位`** 可自定义主力号轮询队列；
- 点击任一候选卡底部的 **`立即切到此号`**（二次点击 `确认切换到 Antigravity?`）可越级直切；
- 点击底部 **`展开完整切换顺序（共 N 个）`** 可查看全池完整候选队列。

---

## 四、对应命令行速查与常见排障

```bash
# 免 TUN 启动 Antigravity（可附带要打开的工作区目录路径）
agy-route-cli launch-ide ~/Code/my-project

# 一键接管并重启未经独立路由运行的 Antigravity
agy-route-cli ide takeover

# 查看 :18921 动态路由状态、流量统计与推荐下一接力账号
agy-route-cli ide status

# 预览前 5 名接力候选账号评分（不实际执行切号）
agy-route-cli ide next --dry-run

# 全量跨平台环境诊断（检查客户端路径、托管状态、CDP 端口、启动器与本机跳板）
agy-route-cli ide doctor

# 重新安装或移除桌面「Antigravity 启动器」
agy-route-cli ide shortcut install
```

### 常见问题（FAQ）
- **Q：点击「启动 / 托管重启 Antigravity」提示 `无法连通 Google API` 且没有重启？**  
  **A**：这是出口预检门禁保护了你当前正在运行的窗口。请前往 `代理桥` 页对当前账号绑定的节点点击 `实测`，或在 FlClash/Clash 中将该槽位切换到健康节点后再试。
- **Q：如何区分 `Antigravity` 与 `Antigravity IDE`？**  
  **A**：界面上所有标称 `Antigravity`（或 `当前应用` / `切应用`）的按钮均作用于 Antigravity 2.x 独立桌面端（如 macOS `/Applications/Antigravity.app`）；仅在 `前端注入` 底部的可选路径项及 CLI `--target ide` 中专门指向独立的 `Antigravity IDE`。
