# BUG-P1-09：OAuth 登录拉起隔离浏览器（`OpenOAuthInBrowser`）漏做出口 TLS 预检且含死分支

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/daemon/mod.rs:2468-2504`
- **推荐修复波次**：`Wave 1`

## 实证依据
1. 第 `2483-2487` 行：`let port = if local_port > 0 { ensure_or_reuse_proxy_port(&br, &proxy).await? } else { ensure_or_reuse_proxy_port(&br, &proxy).await? };` —— `if/else` 两个分支代码完全相同（`cargo clippy` `if_same_then_else` 命中），忽略了 `OAuthReady` 阶段已分配传入的 `local_port`；
2. 相比桌面端启动/切号与 Web 桥接打开 Gemini，**OAuth 新增账号登录、过验证、去申诉拉起 Camoufox 前均尚未执行 `preflight_google_api_via_port`**。

## 风险与影响
遇到失效上游节点会直接弹出卡死白屏的隔离浏览器窗口，并留下半初始化的 OAuth Profile 目录。

## 低副作用修复方案
修复 `local_port` 复用判断，并在冷启动任何隔离 Camoufox 窗口（OAuth 登录、过验证、去申诉）前统一执行 `preflight_google_api_via_port`，失败时立即通过 `Store::update_proxy_preflight_status` 回写节点 `last_error` 并弹清晰报错 Toast。

## 可检查验收标准
绑定不可达代理节点点击「OAuth 登录」，在 `<6s` 内被预检拦截并提示具体节点故障，不弹出白屏浏览器窗口。

## 修复与归档记录
- **解决日期**：`2026-12-09`
- **关联计划 / Commit**：Wave 1 止损修复（待提交工作区）
- **核心改动文件**：`src/daemon/mod.rs`
- **实测验收结果**：
  - 消除 `BackendCmd::OpenOAuthInBrowser` 的 `if/else` 相同死分支，改为对 `local_port > 0` 先探活本地回环端口并优先复用；
  - 抽出复用辅助函数 `preflight_proxy_port_for_browser`，在 OAuth 登录（`OpenOAuthInBrowser`）、账号隔离浏览器/过验证/去申诉（`open_account_browser_inner`）与 Gemini Web（`open_account_gemini_bridge_web_inner`）冷启动前统一执行 `preflight_google_api_via_port`，并全部改用轻量 `Store::update_proxy_preflight_status` 回写以保留既有 `last_egress_ip` / `hk_redirected` / `socks5_ok`；
  - 新增自动化单元测试 `browser_preflight_blocks_unreachable_port_fast_and_preserves_metadata` 验证不可达端口在 `<6s` 内被拦截且轻量落库 `last_error`；
  - 全量验证 `DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo test --locked`：`126 passed, 1 ignored (7 suites, 2.14s)`（桌面 GUI 真实按钮交互点击标注 `未验证`）。
