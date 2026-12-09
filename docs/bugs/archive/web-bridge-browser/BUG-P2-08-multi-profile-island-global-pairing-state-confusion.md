# BUG-P2-08：多账号隔离 Camoufox 窗口灵动岛共用全局配对计数，无法区分「未验证 code / 已批准待回跳 / 跨账号未绑定」状态

- **级别**：`P2`
- **状态**：`RESOLVED`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/gemini_bridge.rs:668-703`（构建挂载的 Firefox 扩展 `bridge_overlay.js:7873, 9700-9704` 与 Native Host `dashboard.get`）
- **发现日期**：`2026-12-10`

## 实证依据

1. **「已批准 code 但未完成回跳」与「从未验证 code」的页面灵动岛状态完全相同**：
   - 扩展灵动岛判定是否显示 `Pair Gemini` 的唯一逻辑为 `needsPair = svcState === "ready" && dash?.enforcement === "active" && (dash?.connections?.length ?? 0) === 0`。
   - `dashboard.get` 仅统计 `control.sqlite3` 中已完成 Google `/token` 换码的 `connections`，不返回 `owner.sqlite3` 中已执行 `approve`（`pending` 且 `approved = true`）但尚未点击 `Continue to application` 的挂起授权状态。因此用户在 `agy-route` 验证完配对码后，目标窗口与完全未验证过配对码的其他窗口均显示一模一样的 `Gemini Bridge 🟢 | Pair Gemini`，没有任何中间进度提示。
2. **多账号隔离 Camoufox 窗口跨号共用全局 `connections.length` 导致反向状态串扰**：
   - `agy-route` 支持同时拉起多个不同 Google 账号的独立 Camoufox 隔离 Profile 窗口，但所有隔离窗口内的 Gemini Bridge 扩展均通过本机同一个 Native Messaging Host 读取同一份全局 `dash.connections`。
   - 一旦账号 A 完成完整配对使全局 `connections.length >= 1`，其余**从未在 Gemini 网页绑定过 `/mcp`、从未验证过配对码**的账号 B / C / D 隔离窗口中，`needsPair` 也会同步变为 `false`，灵动岛直接隐藏 `Pair Gemini` 配对引导按钮并显示已就绪的 `Activate`（激活工具）；用户在未绑定的账号窗口点击 `Activate` 时才会因 `@` 菜单中不存在对应 MCP 连接器而报错，且难以重新呼出 `Pair Gemini Web` 复制 `/mcp` 地址。

## 风险与影响

- 在多账号隔离使用 Gemini Web 时，各隔离浏览器窗口的顶部灵动岛无法独立反映“当前窗口所属 Google 账号是否已在网页端绑定当前隧道 `/mcp`”，造成“验证与未验证一个状态”或“一号配对、全号误显已配对”的双向状态错乱。

## 低副作用修复方案

1. **补齐待回跳中间态提示**：在扩展状态同步或 `agy-route` Web 桥接控制台中暴露 `pendingApprovedCount`（已批准 code 待浏览器点击 `Continue to application`），在灵动岛与桌面端显著提示完成最后一步跳转（或在受控本地确认页提供更醒目的继续按钮引导）。
2. **按隔离浏览器 Profile 独立记忆配对与连接器探测状态**：每个隔离 Camoufox Profile 拥有完全独立的 `browser.storage.local`；扩展在判定是否展示 `Pair Gemini`（或提供常驻一键展开配对抽屉入口）时，应结合当前 Profile 本地的连接器绑定验证状态（如该 Profile 是否已成功在 Gemini `@` 菜单探测到连接器，或在设置抽屉始终保留「配对当前账号 / 复制 `/mcp`」快捷入口），避免被其他隔离账号的全局 `connections.length` 覆盖。

## 可检查验收标准

1. 批准配对码但尚未点击 `Continue to application` 时，界面能明确区分“待回跳完成绑定”与“未发起配对”。
2. 账号 A 的隔离 Camoufox 窗口完成配对后，新打开尚未绑定 MCP 的账号 B 隔离窗口时，账号 B 仍可直观看到或一键打开「配对当前 Gemini 账号」入口获取 `/mcp` 地址，不与账号 A 状态混淆。

## 修复与归档记录

- **解决日期**：`2026-12-10`
- **关联计划**：`Plan 005 (005-fix-web-bridge-refresh-and-multi-profile-pairing)`
- **核心改动文件**：
  - `src/core/gemini_bridge.rs`（新增幂等补丁器 `apply_agy_route_bridge_patches`、`patch_native_host_py_source`、`patch_firefox_overlay_js_source`，在组件安装、状态刷新与启动隔离浏览器前自动保障生效）
  - `src/daemon/mod.rs`、`src/cli.rs`（新增 `agy-route-cli bridge patch` 子命令）
- **实测验收结果**：
  - 单元测试：`bridge_patches_are_idempotent` 等 `cargo test --locked` **130 passed**；
  - 本机补丁幂等与语法验证：`./target/release/agy-route-cli bridge patch` 首次修补 3 个文件、二次运行更新 0 个文件；`node --check` 校验 `dist/firefox/bridge_overlay.js` 输出 `JS_SYNTAX_OK`；
  - 本机 Native Host 实测：向本机 `native-host` 发送 `{"v": 1, "op": "dashboard.get"}` 帧返回 `ok: True, service: ready, pendingPairings: {'waitingApprove': 0, 'waitingContinue': 0}`，在线 `:47645` 隧道全程无中断（已打开的旧 Camoufox 窗口需重载扩展或重开窗口加载新 `bridge_overlay.js`；Windows 分支 `未验证`）。

