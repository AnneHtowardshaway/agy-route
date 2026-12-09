# BUG-P2-01：Camoufox 指纹默认美东时区兜底及换绑节点后的地区漂移

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/core/browser.rs:308-334, 419-426`
- **推荐修复波次**：`Wave 2`

## 实证依据
1. `probe_node_via_bridge` 仅查 `api64.ipify.org` 获取纯 IP，未自动识别国家与真实 IANA 时区，手工添加未标国家码的节点 100% 落入 `country_defaults` 默认分支 `("en-US", "America/New_York")`；
2. `ensure_fingerprint_file`（`browser.rs:419-426`）在 `camoufox-fingerprint.json` 一旦生成后永不随换绑节点更新。

## 风险与影响
账号从美国节点改绑日本/新加坡/欧洲节点后，出口 IP 已变为新地区，但浏览器 JS `Intl.DateTimeFormat().resolvedOptions().timeZone` 仍死锁 `America/New_York`，造成 IP 归属地与浏览器时区/语言特征冲突。

## 低副作用修复方案
节点测速时补充识别出口 IP 对应的 `country_code` 与真实 `timezone`（如美西 `America/Los_Angeles` vs 美东 `America/New_York`）；账号换绑代理后启动 Camoufox 前保持硬件/字体/Canvas 指纹恒定，仅定向同步 `timezone` 与 `locale` 字段。

## 可检查验收标准
将已有 `camoufox-fingerprint.json`（美东）的账号换绑至日本（`JP`）节点并启动隔离浏览器，断言 `fonts:spacing_seed` 与硬件并发数不变，而 `timezone` 已自动更新为 `Asia/Tokyo`。
