# BUG-P2-06：Web 桥接一键安装隐式依赖外部工具链且缺供应链哈希锁定，预检失败误清节点延迟

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/gemini_bridge.rs:28, 637-757, 779-858`、`src/core/browser.rs:1244-1321`、`src/daemon/mod.rs:3671-3686`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 4`

## 实证依据
1. **外部运行时硬依赖与供应链风险**：`install_or_repair_components`（`gemini_bridge.rs:637-757`）在安装与运行期隐式硬依赖本机系统 `git`、`node`（执行 `node extension/build.mjs --target=firefox`）以及 `python3/venv`（运行 `scripts/install.sh` 或 `install.ps1` 拉起 Python 服务）；且克隆第三方仓库 `https://github.com/Sword-New-New/Gemini-Bridge.git` 采用浮动 `--depth 1` 未锁定经审计的 Commit SHA / Tag，下载 `cloudflared` 与 `Camoufox` 二进制也未做 SHA256 完整性校验。
2. **预检失败误覆写节点测速字段**：`open_account_gemini_bridge_web_inner`（`daemon/mod.rs:3674-3685`）在 `preflight_google_api_via_port` 失败时调用了全量 `store.update_proxy_probe(&ProbeResult { ..., latency_ms: None, google_oauth_ok: false, socks5_ok: None, ... })` 而非专用的 `Store::update_proxy_preflight_status`，虽手工回填了 `egress_ip` 与 `hk_redirected`，却把节点既有 `latency_ms` 与 `socks5_ok` 清空为 `None`。

## 风险与影响
无 Node/Python 的干净机器执行一键安装会中途报错；上游浮动分支若被破坏性更新或投毒会直接执行本地安装脚本；Web 桥接预检失败会擦除代理节点的历史测速指标。

## 低副作用修复方案
1. 将 `daemon/mod.rs:3674-3685` 改为调用轻量 `Store::update_proxy_preflight_status`，不破坏既有测速元数据；
2. 在「Web 桥接」安装前增加前置依赖自检（清晰提示缺失 `git` / `node` / `python3`），为 `Gemini-Bridge` 锁定经审计的 Commit SHA，并为 `cloudflared` / `Camoufox` 下载增加官方校验和比对。

## 可检查验收标准
模拟 Web 桥接出口预检失败，验证节点 `last_error` 更新且原有 `latency_ms` / `socks5_ok` / `last_egress_ip` 全部保留；组件安装按锁定 Commit SHA 检出并校验下载产物完整性。
