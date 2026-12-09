# 03 · 单号代理桥接池（`:109XX` / `:108XX`）、前置跳板级联与拥挤度治理手册

本手册详解 `代理桥` 页面的双协议本地监听机制、上游代理 URL 导入规范、前置跳板（Clash / FlClash / v2rayN）二级级联、四步深度测速与 **Google 送中检测**，以及多号共用同一 IP 的拥挤度治理。

---

## 一、核心设计：为什么每个账号需要专属 `:109XX` 桥接端口？

主流代理工具或住宅代理服务商通常下发的是带账号密码认证的远端 `SOCKS5` 或 `HTTP` 地址（如 `socks5://user:pass@us-isp.example.com:10000`），而：
1. Chromium / Electron 的 `--proxy-server` 命令参数**不支持直接内联代理账号密码**；
2. 部分远端住宅 IP 在国内网络无法直连，必须借道本机 Clash / v2rayN 前置跳板才能握上手；
3. 客户端需要同时跑桌面端（HTTP CONNECT）、`agy` CLI（HTTPS Proxy）和 Camoufox 隔离浏览器（SOCKS5 远端 DNS）。

`agy-route` 在本机 `127.0.0.1:10900–10999` 为每个代理节点启动一个**免认证回环双协议监听器**，对外统一收口协议认证与前置级联，且**严格执行 Fail-Closed（上游断流立即阻断连接，绝不回退本机真实宽带 IP）**。

```mermaid
flowchart LR
    subgraph LocalApps["同一账号的三端流量"]
        A1["Antigravity (:18921 路由转入)"]
        A2["agyr / MCP Worker"]
        A3["Camoufox 隔离浏览器"]
    end

    Bridge["127.0.0.1:109XX<br/>内置双协议桥接器<br/>(同端口自适应 HTTP CONNECT & SOCKS5)"]
    Hop["可选本机前置跳板<br/>(如 127.0.0.1:7890 FlClash)"]
    Upstream["远端独享住宅 / ISP 代理<br/>(本机加密保存 user:pass)"]
    Target["Google / Antigravity 官方服务"]

    A1 & A2 & A3 --> Bridge
    Bridge -->|"配置了跳板"| Hop -->|"隧道透传"| Upstream --> Target
    Bridge -.->|"留空跳板 (国内可直连节点)"| Upstream
```

---

## 二、两种桥接工作模式对比

在新增或编辑节点时，可在顶部切换两种桥接模式：

| 维度 | `内置双协议托管 (109XX)`（`Managed`，**默认推荐**） | `复用已有端口 (108XX)`（`External`） |
| :--- | :--- | :--- |
| **监听方式** | 由 `agy-route` 在 `10900–10999` 自动分配并常驻监听 | 不新建端口，直接指向你在外部工具（如 FlClash 多端口规则）已开好的 `127.0.0.1:108XX` |
| **协议兼容** | 同一端口原生自适应 `HTTP CONNECT` 与 `SOCKS5` | 自动探测外部端口（优先无认证 `SOCKS5`，回退 `HTTP CONNECT`） |
| **前置跳板级联** | 原生支持单节点独立指定或继承全局前置跳板 | 由外部代理软件自行负责上游链路 |
| **流量与域名统计** | 完整统计实时活跃连接、上下行字节与近期命中域名 | 仅通过 `:18921` 时统计桌面端流量，直连外部端口不计入内置桥统计 |

---

## 三、新增与批量导入代理节点

### 1. 单节点新增（支持全格式 URL 自动归一化）
在 `代理桥` 页点击 **`新增节点`**（或顶栏橙色 **`+`** 按钮），`上游代理地址` 支持以下任意写法：
- 标准 SOCKS5：`socks5://user:pass@host:port` 或 `socks5h://user:pass@host:port`
- 标准 HTTP(S)：`http://user:pass@host:port` 或 `https://user:pass@host:port`
- 代理商四段式简写：`host:port:user:pass`（**自动识别并归一化为 `socks5://user:pass@host:port`**）
- 免密地址：`host:port`（默认按 `socks5://` 处理）
- **IPv6 上游支持**：支持 `socks5://user:pass@[2001:db8::1]:1080`；若远端代理是**纯 IPv6 出口**且不支持目标域名双栈解析，可勾选底部的 **`纯 IPv6 模式（本地解析 AAAA 后直连 IPv6 字面量）`**（常规 IPv4/双栈节点请保持**关闭**，确保 `远端 DNS 透传` 零本地 DNS 泄漏）。

> **凭据安全**：保存后，代理密码经 Windows DPAPI / macOS `mac_cc_v1` 本机硬件密钥加密落盘；界面卡片与拓扑图统一走 `masked_upstream()` 仅显示 `scheme://host:port`，绝不暴露账号密码。

### 2. 批量导入节点（3 类数据源）
点击右上角 **`批量导入`**（或命令行 `agy-route-cli proxy import <文件>`）：
1. **多行纯文本**：每行一条代理 URL，或带自定义名称 `美国主力01|socks5://user:pass@1.2.3.4:1080`（也支持粘贴四段式 `host:port:user:pass` 列表）；
2. **`relays.json`**：节点配置数组 JSON；
3. **外部指纹浏览器 `registry.json` 台账**：若在 `设置 → 隔离浏览器` 配置了台账路径，也可直接点 **`同步监听`** / `proxy sync-registry` 一键同步。

---

## 四、单节点四步深度 `实测` 与 Google 送中拦截

为避免一次性对几十条住宅代理并发刷测引发上游限流或卡死跳板，`agy-route` 采用**按需单节点精准实测**。点击任意节点卡片上的 **`实测`** 按钮（或运行 `agy-route-cli proxy probe <名称|端口>`），后台将依次执行 4 项权威检验：

1. **真实公网出口 IP 与延迟**：经该节点桥接端口访问 `https://api64.ipify.org`，回填真实出口 IPv4/IPv6 与毫秒延迟。
2. **Google 送中检测（`searchdomaincheck`）**：访问 `https://www.google.com/searchdomaincheck?format=domain`。若节点被 Google 判定为中国大陆/香港关联段（返回 `302` 跳转 `.google.com.hk` / `.cn` 或包含 `hkredirect`），卡片会立即标红 **`送中拦截`**，且**切号门禁会自动禁止将任何账号切入已送中节点**，防止触发地区受限锁号。
3. **Google OAuth 控制面 TLS 校验**：验证 `https://oauth2.googleapis.com/token` TLS 握手可达。
4. **SOCKS5 双协议复验**：通过 `socks5h://127.0.0.1:<port>` 二次握手，确保 Camoufox 隔离浏览器链路 100% 畅通。

---

## 五、多号拥挤度预警（`≥3`）与原地展开改绑

多个高频 Google 账号长期共用同一个出口 IP 会显著抬升关联风控概率。`代理桥` 页内置三级负载预警（支持顶部筛选胶囊 **`多号拥挤 (≥3)`** 一键揪出高负载节点）：

- **`空闲`**（`0` 号）：灰色徽章，可优先分配给新导入的主力号；
- **`已绑 1~2 号 ▾`**：常规靛蓝徽章，负载健康；
- **`已绑 3~4 号 ▾`**：**琥珀色拥挤预警**，建议分流；
- **`拥挤 · ≥5 号 ▾`**：**红色高危关联警告**，强烈建议拆散绑定。

**3 秒快速分流改绑操作**：直接点击节点卡片上的 **`已绑 N 号 ▾`** / **`拥挤 · N 号 ▾`** 徽章，卡片下方会原地展开已绑定该节点的全部账号清单；点击任意一行账号（`改绑 →`），立即弹出该账号管理框点选空闲节点完成迁移。

---

## 六、对应命令行速查与排障

```bash
# 查看所有代理桥接端口监听状态、出口 IP 与送中标记（加 --up 仅看在线节点）
agy-route-cli proxy status --up

# 对指定节点（支持填节点名、本地端口如 10901 或节点 ID）执行四步深度测速
agy-route-cli proxy probe 10901

# 从文本文件或 relays.json 批量导入代理节点
agy-route-cli proxy import ./my-proxies.txt

# 将 3 号账号改绑到端口为 10905 的代理节点（填 none 可解绑）
agy-route-cli bind 3 10905
```

### 常见问题（FAQ）
- **Q：节点 `实测` 报连接超时，但我用代理软件测该节点是通的？**  
  **A**：检查该节点是否需要借道本机前置跳板才能出境。请确认 `代理桥` 顶部状态栏左半部分的 **`前置跳板`** 显示绿灯在线（如 `127.0.0.1:7890`），并点开该节点的 **`编辑`** 确认 `本机前置跳板 hop` 已填入对应地址。
- **Q：节点显示 `送中拦截` 还能用来切号吗？**  
  **A**：不能。Google Cloud Code / Antigravity 对送中 IP 会直接拒绝服务或标记账号地区异常，系统已在切号层强制拦截，请更换未送中的纯净美/日/新/欧出口。
