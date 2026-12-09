# BUG-P2-09：批准配对码后缺少倒计时与持续醒目提醒，用户漏点 `Continue to application` 导致配对静默过期

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`（2026-12-10 实机复现：连续 4 个账号批准后均未回跳，全部过期）
- **核心源码定位**：`src/core/gemini_bridge.rs:591`（批准成功 Toast）、`src/ui/gemini_bridge_view.rs:212-213, 840-860`（待回跳提示条）、`src/daemon/mod.rs:3290-3305`（`ApproveGeminiBridgeCode`）；上游 `backend/gemini_bridge/owner_auth.py:137-139, 174-188`（批准后 pending 的 TTL 改为 180 秒；「已批准」页没有自动刷新）
- **发现日期**：`2026-12-10`

## 实证依据

1. **实机复现**（只读监视 `owner.sqlite3`，UTC+8）：01:49–01:53 串行授权 3 个账号，3 条 `pending` 都变为 `approved=1`，但始终没有出现 `code` 或 `refresh`，约 180 秒后逐条过期，`connections` 为 0。最早一个账号（00:32）同样没有留下任何连接。用户按提醒逐个回到网页点击 `Continue to application` 后，4 个账号都在约 5 秒内完成落库。
2. **现有提示不足以防漏点**（BUG-P2-07 已补过文案，但问题仍然复现）：
   - 批准成功只有一条 Toast（`gemini_bridge.rs:591`），转瞬即逝；
   - 待回跳提示条（`gemini_bridge_view.rs:843`）是静态文字，**没有剩余时间**，过期后也不会提示「已过期，请重新发起」；
   - 提示条只在用户停留在「Web 桥接」页时随遥测约每 2.5 秒刷新（`src/ui/workspace.rs:717-730` 的 `RefreshLiveTelemetry`）；切到其它页面后不刷新，过期也没有任何通知；
   - 上游「已批准」页（`owner_auth.py:174-180`）是一个没有样式、没有自动刷新的 HTML 页面，只有一个裸链接。等待批准的页面每 4 秒刷新一次，批准后反而停下来等用户点击。
3. **操作路径天然容易断**：配对码在 agy-route 里批准，`Continue` 却在 Camoufox 标签页里点，用户需要跨应用切回浏览器。批量配对多个账号时最容易漏掉。

## 风险与影响

- 配对静默失败：用户以为已经完成，Gemini 网页里的连接器其实不可用，`已配对` 一直是 0。
- 每次失败都会在 `owner.sqlite3` 里留下一个孤儿 OAuth client（保留 365 天，上限 256 个），频繁重试会持续累积。
- 影响 BUG-P1-18 接力持棒的前提：账号未真正配对，就无法进入候选集。

## 低副作用修复方案

**方案 A（本 BUG 必做，agy-route 侧，零上游改动）**

1. 批准成功后，在 daemon 内记录 `approved_at`（或直接读取 pending 记录的 `expiry`），快照增加 `#[serde(default)]` 字段 `pending_continue_deadlines: Vec<i64>`。
2. 「Web 桥接」页的配对栏改为常驻警示卡：大号倒计时 `剩余 2:47`，加粗提示「去隔离浏览器的 Approved 标签页点 Continue to application」，剩余 ≤60 秒时变为红色。
3. 在 pending 存在期间，每 3 秒做一次轻量刷新（只读 `owner.sqlite3` 计数，不调用 Native Host）。确认落库后显示「✓ 已配对（连接 `Gemini · xxxxxxxx`）」；过期后显示「已过期，请在 Gemini 网页重新发起连接」，同时给出 Toast。
4. CLI `bridge approve` 成功后，同样打印截止时间，并支持 `--wait`：阻塞等待落库或过期，并输出结果。

**方案 B（推荐的根治方案，2026-12-10 用户已同意与方案 A 一并实施：上游幂等补丁）**

在上游「已批准」页加入 `<meta http-equiv="refresh" content="1;url=?continue=1">`，由页面自动完成回跳，让用户不再需要点 Continue。沿用 `apply_agy_route_bridge_patches` 的幂等标记机制。

- **合规说明**：本机批准这一安全闸门保持不变，`continue=1` 只在 `approved=true` 后生效（`owner_auth.py:157`）。这里自动化的是本机自建页面上的跳转，不是 Google 的权限确认，不违反「严禁自动跳过 Google 权限确认」红线。
- **代价**：上游升级后需要重新适配补丁。

## 可检查验收标准

1. 批准配对码后，配对栏常驻倒计时，从 3:00 递减，≤60 秒变红；切换页面再回来，倒计时仍然连续。
2. 点击 Continue 后 ≤5 秒，倒计时卡自动变为「已配对」，并显示对应的连接标签。
3. 故意不点 Continue，180 秒后自动变为「已过期」提示，并弹出 Toast；`已配对` 计数不变。
4. CLI `bridge approve <码> --wait` 在两种情况下分别输出「已配对」或「已过期」，退出码不同。
5. （若采用方案 B）批准后无需任何点击，Gemini 网页自动完成连接；补丁重复应用无副作用。
6. `cargo test --locked` 通过；macOS 真实 Camoufox 下完成第 1–3 条实测，Windows `未验证`。
