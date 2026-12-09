# 08 · `agy-route-cli` 命令行全集、`agyr` 终端隔离启动器与实时 `statusLine` 手册

本手册面向重度终端开发者，详解如何在任意项目目录通过 **`agyr`** 一键走专属出口启动 `agy` CLI、如何开启 **`<5ms` 原生 2 行实时遥测状态栏（`statusLine`）**，以及 `agy-route-cli` 全量 7 大分组命令速查字典。

---

## 一、`agyr` 终端隔离启动器与账号短别名

### 1. 一键安装与两种共存策略
可在 **`设置 → 终端与安全 → 终端启动器（agyr）`** 点击 **`安装 agyr`**（首次向导亦可勾选），或执行命令行：

```bash
# 默认共存模式（推荐）：保留官方原命令 agy 不变，新增 agyr / agyr-<别名> 与 agy-route-cli 到 PATH
agy-route-cli cli install --coexist

# 全面接管模式：同时生成 agy 与 agy-<别名> 指向隔离路由，敲 agy 自动走专属代理
agy-route-cli cli install --override-agy

# 查看已生成的 Shim 命令列表、所在目录与 PATH 状态
agy-route-cli cli status
```

- **macOS 自动配置**：Shim 脚本生成于 `~/.agy-route/shims/`，并自动幂等写入 `~/.zshrc` 与 `~/.bash_profile`（新开终端或 `source ~/.zshrc` 即刻生效）。
- **Windows 旧环境排雷**：若检测到 PowerShell `$PROFILE` 中遗留了早期硬编码 `10808` 端口的 `function agy` 包装函数，设置页会弹出橙色警告条，点击 **`备份并清理`**（或 `agy-route-cli cli clean-legacy-profile`）即可一键修复防串 IP。

### 2. 三种高频终端隔离工作流
1. **日常跟随当前主号启动（`agyr`）**：
   ```bash
   cd ~/Code/your-repo
   agyr            # 自动使用当前生效账号的独立代理启动 agy（若桌面端 :18921 同号在线则自动复用三路分流）
   agyr -c         # 带专属代理接续当前目录的上一次对话 (--continue)
   ```
2. **为特定主力号绑定短别名（`agyr-<别名>` 多开专用）**：
   在 `账号 → 管理 → 终端短别名（agyr）` 填入 `1~16` 位小写字母/数字别名（如 `pro1`、`work`），或执行：
   ```bash
   # 将 2 号账号绑定为短别名 pro1（自动生成 agyr-pro1 命令）
   agy-route-cli cli alias 2 pro1

   # 之后在任意目录直接用 2 号账号及其绑定的 :109XX 专属出口独立运行
   agyr-pro1
   agyr-pro1 -p "审查当前仓库的并发安全隐患"
   ```
3. **当前号额度耗尽时原地接力续聊（`agyr next -c`）**：
   ```bash
   # 按顺位编排队列切换到下一个健康可用账号，并直接接续刚才未聊完的会话！
   agyr next -c
   ```
   > **防串号注意事项**：当 `Antigravity` 桌面端正在前台运行会话时，请避免在终端执行会改写全局系统 Keyring 的 `agyr next` 或 `agy-route-cli use --target agy`，以免影响桌面端当前登录态；多端同时在线时优先在桌面端统一执行切换。

---

## 二、`agy` CLI 底部 2 行实时遥测状态栏（`statusLine`）

遵循官方 `agy` CLI 原生 `statusLine` 协议，采用**纯同步零异步建堆极速路径（单次渲染 `<5ms`）**，每 300ms 在终端输入框正下方无闪烁刷新两行高密度仪表盘。

### 1. 启用、预览与卸载
在 **`设置 → 终端与安全 → agy CLI 底部遥测状态栏（statusLine）`** 点击 **`一键启用`**，或运行：

```bash
# 一键无损写入 ~/.gemini/antigravity-cli/settings.json（默认替代原单行状态栏）
agy-route-cli statusline install

# 若希望保留官方默认状态栏并将遥测栏叠加在其下方：
agy-route-cli statusline install --stack

# 在当前终端立即打印 2 行彩色遥测仿真预览效果
agy-route-cli statusline preview

# 随时停用并还原官方默认状态栏（或在 agy 对话框内输入 /statusline reset）
agy-route-cli statusline uninstall
```

### 2. 双行遥测指标解读
- **第 1 行（会话与模型性能）**：当前模型名称 · **上下文窗口占用进度条 & 百分比** · **Prompt Cache 缓存命中率** · **实时增量生成速度（`tok/s`）** · **本轮会话估算费用**。
- **第 2 行（账号身份、隔离出口与双窗口额度）**：当前生效账号（或短标签）与套餐档位（`ULTRA` / `PRO` / `FREE`） · **当前绑定的专属出口节点名与 `:109XX` / `:18921` 端口** · **Gemini & Claude `5H / 周` 剩余额度百分比与重置倒计时**。

---

## 三、`agy-route-cli` 全量 7 大分组命令速查字典

所有查询类命令均支持追加 **`--json`** 输出结构化 JSON（便于脚本与自动化集成），设置环境变量 `NO_COLOR=1` 可关闭 ANSI 色彩。

### 1. 账号查询、切号与配额维护
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli ls [--ok] [--json]` | 列出全部（或 `--ok` 仅健康）账号、配额、出口与状态 |
| `agy-route-cli current [--json]` | 查看当前系统 Keyring 账号、设备指纹与绑定出口 |
| `agy-route-cli use <序号\|邮箱\|别名> [--target <agy\|classic\|ide>] [-c] [--no-launch] [--force]` | 切换指定客户端账号并按需带专属代理拉起 |
| `agy-route-cli env <序号\|邮箱\|别名> [--pwsh]` | 输出该账号专属 `:109XX` 端口的 Shell / PowerShell 代理变量 |
| `agy-route-cli bind <序号\|邮箱\|别名> <节点名\|端口\|none>` | 绑定、改绑或解绑账号的专属代理节点 |
| `agy-route-cli refresh <序号\|邮箱\|别名>` | 经绑定专属出口刷新单号 Token 与配额快照 |
| `agy-route-cli probe-ban <序号\|邮箱\|别名>` | 经绑定专属出口执行单号数据面推理验封探活 |

### 2. Antigravity 免 TUN 托管与前端增强
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli launch-ide [目录/参数...]` | 确保 `:18921` 在线并经 TLS 预检免 TUN 启动 `Antigravity` |
| `agy-route-cli ide takeover` | 一键关闭未托管运行的 `Antigravity` 并经 `:18921` 隔离重启 |
| `agy-route-cli ide status [--json]` | 查看 `:18921` 连接数、上下行流量、近期命中域名与自动接力状态 |
| `agy-route-cli ide doctor [--json]` | 运行跨平台环境全面体检与本机跳板端口延迟扫描 |
| `agy-route-cli ide next [--group <any\|active\|gemini\|claude>] [--dry-run]` | 智能切换至下一顺位可用 Pro 号并重启（`--dry-run` 仅预览评分） |
| `agy-route-cli ide shortcut <install\|remove\|status>` | 安装、移除或检查桌面 `Antigravity 启动器` |
| `agy-route-cli ide overlay <inject\|dispose>` | 手动向运行中的客户端注入或热卸载原生前端增强层 |

### 3. 出口代理池管理
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli proxy status [--up] [--json]` | 查看本地 `:109XX`/`:108XX` 监听状态、出口 IP 与送中标记 |
| `agy-route-cli proxy probe <名称\|端口\|ID>` | 单节点四步深度探测（公网 IP、延迟、Google 送中、SOCKS5） |
| `agy-route-cli proxy import <文件路径>` | 批量导入 `relays.json`、`registry.json` 或多行代理文本 |
| `agy-route-cli proxy sync-registry [--external]` | 同步外部代理台账（默认转为 `:109XX` 托管，`--external` 复用原端口） |

### 4. Camoufox 隔离指纹浏览器
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli browser status [--json]` | 查看 Camoufox 内核版本、路径与已绑定 Profile 统计 |
| `agy-route-cli browser install` | 一键下载安装跨平台便携版 Camoufox 内核 |
| `agy-route-cli browser open <序号\|邮箱\|别名> [url]` | 经绑定 `:109XX` 出口与固定指纹拉起该账号专属隔离窗口 |
| `agy-route-cli browser verify <序号\|邮箱\|别名>` | 获取最新验证链接并在该号同出口隔离浏览器打开 |
| `agy-route-cli browser appeal <序号\|邮箱\|别名>` | 在该号同出口隔离浏览器直达官方封禁申诉页面 |
| `agy-route-cli browser bind <序号\|邮箱\|别名> <目录\|none>` | 手动绑定或解绑账号关联的浏览器 Profile 目录 |
| `agy-route-cli browser sync-profiles [台账路径]` | 按邮箱自动批量认领存量隔离浏览器 Profile |

### 5. Gemini Bridge Web 隔离桥接
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli bridge status [--json]` | 查看四大隔离组件、Cloudflare 隧道 `/mcp` 地址与受控项目列表 |
| `agy-route-cli bridge open <序号\|邮箱\|别名>` | 经 TLS 预检与 `:109XX` 出口拉起预挂载 Bridge 扩展的隔离浏览器 |
| `agy-route-cli bridge tunnel` | 在终端前台运行受管 Bridge 服务与 HTTPS 隧道（`Ctrl+C` 优雅退出） |
| `agy-route-cli bridge approve <配对码>` | 批准 Gemini 网页首次连接弹出的配对码 |
| `agy-route-cli bridge add-project <目录> [--default]` | 登记（服务在线时零停机热添加）受控本地代码目录 |
| `agy-route-cli bridge remove-project <项目ID>` | 移除已授权的本地代码目录 |
| `agy-route-cli bridge install` | 一键校验并自动安装/修复缺失的 Bridge、扩展或 `cloudflared` 组件 |

### 6. 终端启动器、状态栏与 MCP 服务
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli cli <status\|install\|uninstall\|alias>` | 管理 `agyr` Shims、PATH 注入与账号终端短别名 |
| `agy-route-cli statusline <install\|uninstall\|status\|preview>` | 管理 `agy` CLI 底部 2 行实时遥测状态栏 |
| `agy-route-cli mcp` | 启动 stdio MCP Server（供主控 AI 客户端配置调用） |
| `agy-route-cli mcp-config <status\|install\|uninstall> [客户端]` | 检测或一键配置 `antigravity` / `claude` / `codex` MCP |

### 7. 账号入库、开机自启与原机基线维护
| 命令语法 | 说明 |
| :--- | :--- |
| `agy-route-cli add-rt <代理名\|端口> <refresh_token>` | 免浏览器经指定代理验证 RT 并入库 |
| `agy-route-cli import <文件\|目录\|--cockpit>` | 只读解密导入 Cockpit Tools / 备份 JSON / 文本（不自动并发联网） |
| `agy-route-cli capture` | 捕获当前系统 Keychain / Credential Manager 中的登录账号入库 |
| `agy-route-cli autostart <on\|off\|status>` | 开启、关闭或检查系统登录静默自启（Windows 注册表 / macOS LaunchAgent） |
| `agy-route-cli restore-baseline` | 一键无损回滚首次接管前备份的原机系统凭据与全部设备指纹 |
