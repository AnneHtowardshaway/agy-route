# BUG-P1-18：Web 桥接多账号共享单服务与同一受控目录，缺少单写者（接力）约束与调用来源账号归属

- **级别**：`P1`
- **状态**：`OPEN`（阶段 1 代码已实现并通过策略层实机验收，待 GUI 新包与 Gemini 网页端 R3/R4 实测后归档）
- **所属模块**：`web-bridge-browser`
- **实证状态**：架构缺口 `已实锤`（源码核对）；多窗口同时写入导致覆盖/互锁的现象 `待实机复测`
- **核心源码定位**：`src/core/gemini_bridge.rs:39-63`、`src/core/gemini_bridge.rs:440-467`、`src/core/gemini_bridge.rs:1426-1457`
- **发现日期**：`2026-12-10`

## 实证依据

1. **单服务、单隧道、单 `/mcp` 地址**：`GeminiBridgeSnapshot` 只有一个 `active_port` / `public_origin` / `mcp_endpoint`（`gemini_bridge.rs:39-63`），所有已配对 Google 账号回调同一个本机服务。
2. **配对只有计数，没有账号身份**：`paired_connections` 与 `pending_approvals` 均为全局计数（`gemini_bridge.rs:54-55`），agy-route 不记录“某次工具调用 / 审批来自哪条连接、对应哪个账号”。
3. **受控目录全局共享**：`read_workspaces_from_disk` / `parse_projects_json_str`（`gemini_bridge.rs:440-467`）读取的是同一份全局项目列表与全局默认项目，任意已配对账号都能读写同一项目。
4. **多 Profile 补丁只解决配对提示**：`agy-route-multi-profile-patch-v1`（`gemini_bridge.rs:1426-1457`）仅用各 Profile 的 `localStorage` 记录“本窗口已配对的服务 origin”，不携带账号身份，也不参与写入放行判断。
5. **上游状态库可能含连接标识**：上游 `owner.sqlite3` 的 `records` 表含 `client` 列（见 `gemini_bridge.rs:1726` 单测中的建表语句），但其与 Google 账号 / Camoufox Profile 的对应关系 `未验证`。

### 上游 Gemini Bridge 只读核验（2026-12-10，本机副本 v0.1.9 `d6ea386`，路径相对 `backend/gemini_bridge/`）

| 问题 | 结论 | 证据 |
| :--- | :--- | :--- |
| `records.client` 存什么 | OAuth 动态注册的 `client_id`，**不是连接 ID** | `owner_auth.py:102,120,169,205` |
| 连接 ID（`cid`） | 由 refresh token 摘要派生；同一 client 多次配对也得到不同 `cid`，每个账号各配对一次即各有独立 `cid` | `owner_auth.py:200,236-238` |
| 能否拿到账号身份 | **不能**：授权 subject 固定为 `bridge-owner`，连接标签仅 `Gemini · <cid 末 8 位>`；全仓无 email / id_token | `owner_auth.py:167,247` |
| 工具调用能否识别连接 | **能**：`ProtectedMCP.call_tool` 从 bearer 取 `cid`，按 `(cid, project)` 策略判定 allow / ask / deny | `permission_engine.py:78-90,206,276,290-304` |
| 按连接的权限策略 | **已有**：`policies` 表主键 `(cid, project)`，缺省 deny（command 缺省 ask）；Native Messaging `policy.save` 可写，保存后旧审批自动失效，执行前复核 revision | `control_store.py:36,281-328`；`permission_scope.py:84,88`；`permission_engine.py:490-493` |
| 权限分类 | read / write / delete / push / power + command / task:* / plugin:*；`run_command` → command，`git_exec` 按子命令映射 | `control_store.py:18`；`permission_scope.py:30-32,236-265,335-351`；`command_runtime.py:240` |
| 页内审批卡片 | `approvals.list` **不按 `cid` 过滤**，返回全局最近 80 条（每条带 `connectionId`）；扩展不知道自己对应哪个 `cid`（默认取 `connections[0]`） | `control_store.py:416-420,679-703`；`bridge_overlay.js:7062-7069` |
| 撤销连接 | 仅 OAuth revoke 端点且按 `client_id` 整批删除，粒度过粗；Native Messaging 无 revoke | `owner_auth.py:256-259` |

待实机验证：① `cid` 与账号序号的对应只能靠配对时间窗内新增连接比对；② Camoufox 是否读取同一 Native Messaging 清单目录；③ 多账号是否共享同一 `client_id`（决定 revoke 是否连带误伤）。

### 实机核验进展（2026-12-10 01:47 UTC+8，macOS）

- **② 已实锤：读取同一清单目录**。本机未安装 Firefox，清单仅位于 `~/Library/Application Support/Mozilla/NativeMessagingHosts/com.geminibridge.host.json`；被动监听约 2 分钟，捕获 2 个独立 Camoufox 主进程（`ppid` 不同）分别拉起 6 / 7 次 `python -I -m gemini_bridge.native_host <该清单路径> gemini-bridge@geminibridge.local`。佐证：Camoufox `omni.ja` 内 `NativeManifests.sys.mjs` 沿用 `XREUserNativeManifests` + `NativeMessagingHosts`，虽 `application.ini` 中 `Vendor=Camoufox`，用户清单根仍为 `Mozilla`。结论：所有隔离 Profile 共用同一 Native Host 与同一 `control.sqlite3`，`policy.save` 可从任一实例或 agy-route 侧统一下发。
- **① / ③ 可零人工比对**：`cid = "link-" + sha256(origin + "/" + refresh.k)[:32]`（`owner_auth.py:236-238`），`refresh` 记录的 `client` 列即其 `client_id`，故可只读 `owner.sqlite3` 直接得出 `cid → client_id`，并按「逐个账号串行配对」的时间窗归属账号序号。注意 `cid` 依赖隧道 `origin`，临时隧道换域名后全部 `cid` 重新派生，映射需重建。
- **当前基线**：`owner.sqlite3` 仅 1 条 `client`（注册于 00:32:05），`refresh` / `pending` / `connections` / `policies` 均为 0，即当前无任何已配对连接；① / ③ 需实机串行配对 ≥2 个账号后判定（`待实机复测`）。
- **③ 已实锤（02:03 复核）：每次配对各自动态注册独立 `client_id`，不共享，且 client 与连接 1:1**。01:49–01:53 串行授权 3 个账号，监视脚本依次记录 3 个新 `client`（`e50f8f…`、`14e4a8…`、`2b0e37…`），各自产生 1 条 `pending` 并被批准；加上 00:32 的 `93a757…` 共 4 个 client。推论：上游按 `client_id` 撤销只波及该次配对，不会连带断开其他账号（前提为每个 client 下仅 1 条连接，待连接落库后复核）。01:58–02:03 四个账号重做配对后，又新注册 4 个 client（共 8 个），4 条 `refresh` 分属 4 个不同 client，每个 client 恰好 1 条，即同一账号重新配对**不复用**旧 client。因此上游 revoke 粒度实际等于单连接，不会误伤；但 revoke 需持有 Google 侧保存的明文 token（本地只存摘要），agy-route 无法主动调用，且撤销后必须重新配对，故换棒仍只用 `policy.save`。孤儿 client（无 token）保留 365 天，上限 256 个，频繁重配对会持续累积（当前 8 个，影响可忽略）。
- **新发现：4 次配对均未完成落库**。3 条 `pending` 均为 `approved=1`，但始终没有 `code` / `refresh`，`connections` 仍为 0，说明网页没有回到 `/owner/<ticket>?continue=1`（漏点 `Continue to application`，或点了但回调失败），180 秒后 pending 过期。第 1 个账号（00:32）大概率也是同样原因。重做时点击 Continue 后约 5 秒内依次出现授权码 → `refresh` → `connections`，4 个账号全部落库成功。
- **① 派生算法已验证**：脚本按 `sha256(origin + "/" + refresh.k)` 计算出的 4 个 `cid`，与 `control.sqlite3.connections.id` 完全一致（尾号 `6a21` / `5246` / `8bd7` / `5bab`，配对时间依次为 01:59:06 / 02:00:23 / 02:01:41 / 02:03:07）。各 `cid` 对应哪个账号序号，取决于实际配对顺序（待用户确认）。
- **① 已实锤（客观映射，无需人工回忆）**：只读复制各隔离 Profile 的 `places.sqlite`，提取访问过的 `https://<隧道>/authorize?client_id=…`，得到 `Profile → client_id`，再经 `refresh.client` 得到 `cid`。结果如下（档位来自 `agy-route-cli list`，Profile 与账号按目录名匹配，不记录邮箱）：

  | 账号 | 档位 | Profile | client | cid（面板标签） | 配对完成 |
  | :---: | :---: | :--- | :--- | :--- | :--- |
  | #1 | ULTRA | `cfx-0d428046` | `b5ab7f…99a8` | `link-8e35…5bab`（`a8a45bab`） | 02:03:07 |
  | #7 | ULTRA | `cfx-bb230685` | `2549d5…f37f` | `link-20d4…8bd7`（`aced8bd7`） | 02:01:41 |
  | #3 | PRO | `cfx-ba2c5e54` | `ee6d51…aa42` | `link-f520…5246`（`86755246`） | 02:00:23 |
  | #4 | PRO | `cfx-28a21a32` | `fcf4e7…7620` | `link-9e67…6a21`（`5c576a21`） | 01:59:06 |

  同时坐实：00:32 的 `93a757…` 属于 #7，01:49–01:53 的三个失败 client 依次属于 #4 / #3 / #1，即**同一账号重新配对必定注册新 client**。实现建议：阶段 1 的 `cid ↔ 账号` 映射以「配对窗口所属 Profile + `/authorize` 中的 `client_id`」为权威来源，按账号 ID 而非可变序号保存；时间窗比对仅作兜底。
- **用户确认的持棒策略（2026-12-10 02:06）**：
  1. 档位优先：先 ULTRA，再 PRO（当前即 #1 / #7 → #3 / #4）；同档内按剩余额度高者优先。
  2. 换棒时机：额度耗尽或被封时自动「先降旧持棒、再升新持棒」，同时保留 GUI 单选与 CLI `bridge relay` 手动切换。
  3. 候选范围：仅已配对（有有效 `cid`）的账号参与排序；未配对账号只显示「未配对」，FREE 不参与兜底。

## 风险与影响

- **写入覆盖**：多个账号的 Gemini 网页对话上下文互不相通，同时写同一项目时，后写方基于旧内容写入，冲掉先写方改动；若上游写工具为片段替换，则表现为写入失败反复重试（上游写入语义 `未验证`）。
- **命令互锁**：同一项目并发执行 `cargo build/test` 会阻塞在 Cargo 构建目录文件锁；并发 `git` 操作会因 `.git/index.lock` 报错。
- **无法追责**：审批卡片只出现在发起窗口，agy-route 侧只看到全局待审批数，事后无法定位是哪个账号、哪段对话写入。
- **额度浪费**：每个账号都要重复读取相同上下文，压缩多账号接力的有效额度。
- **关联风险（推断，`未验证`）**：出口 IP 与浏览器指纹已按账号隔离，但多个账号保存的是同一个第三方连接器地址，存在被服务端据此关联的可能。

## 低副作用修复方案（接力单写者）

**阶段 0（已完成，运营层缓解，非代码闭环）**：`docs/web-bridge-manual.md` 第六节新增「多账号接力用法」：单写者铁律、交接文档模板 `docs/relay/HANDOFF.md`、交棒 / 接棒 / 补记提示词与换号步骤。

**阶段 1（代码强制单写者，推荐零上游补丁：按连接下发权限策略）**：

> 2026-12-10 已出详细实施计划（待审批）：`docs/plans/gemini/006-web-bridge-relay-baton/`（本地过程资产，不提交）。计划修正了两点前提：额度数据来自 Antigravity 而非 Gemini 网页；`command` 在没有策略记录时默认是 `ask`，所以观察者必须显式写入 deny。配对漏点问题另行登记为 [BUG-P2-09](BUG-P2-09-pairing-continue-countdown-reminder.md)。
1. 新增设置项「接力持棒连接」（`AppSettings` 新字段，`#[serde(default)]` 向后兼容，默认空 = 维持现状），并维护 `cid ↔ 账号序号` 映射：由 agy-route 在「批准网页配对码」前后比对 `dashboard.get` 的连接列表，把新增 `cid` 记到当前打开的账号序号下（只存序号，不存邮箱）。
2. 「Web 桥接」页提供持棒单选，CLI 新增 `agy-route-cli bridge relay <序号|off>`。
3. 换棒时经 Native Messaging `policy.save` 对每个 `cid × project` 下发策略：非持棒连接 read=allow，write / delete / push / power / command / task / plugin 全部 deny；持棒连接恢复为用户原策略（写入与命令保持 ask）。**顺序为先降级旧持棒、再升级新持棒**（Fail-Closed），revision 冲突时重读重试；新登记项目缺省 deny，天然安全。
4. 纵深兜底（可选）：在上游 `permission_engine.py` 的 `_snapshot_call` 与 `_execute_bound` 入口加持棒判定补丁，沿用 `apply_agy_route_bridge_patches` 的幂等标记机制；代价是上游升级需重新适配。
5. 页内审批卡片灰显仅作辅助展示，**不作为安全闸门**。

**阶段 2（来源归属）**：基于阶段 1 的 `cid ↔ 账号序号` 映射，在审批卡片（每条已带 `connectionId`）、活动记录与 `bridge status` 中显示来源 `#序号`（遵循隐私遮蔽，不显示邮箱）。

## 可检查验收标准

1. 两个已配对的隔离窗口（#A、#B），持棒设为 #A：#B 发起写入 / 命令请求被拒绝并提示非持棒；#A 正常审批放行。
2. 持棒切换为 #B 后：#B 可写，#A 的写入 / 命令请求被拒绝；只读工具两者均不受影响。
3. 持棒为空（`off`）时行为与现状一致，旧配置升级后无报错。
4. 审批卡片与活动记录显示来源 `#序号`，隐私遮蔽开启时不泄漏邮箱。
5. `cargo test --locked` 通过；在 macOS 真实 Camoufox 双窗口下完成第 1、2 条实测并记录；Windows 分支如未实测须标注 `未验证`。
