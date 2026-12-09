# BUG-P1-07：分流保护域名缺失 ccTLD / `gmail.com` / `web.app` 与本机 DNS 泄漏点

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`proxy-routing`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/bridge/split.rs:6-39, 388-395`、`src/bridge/upstream.rs:114-148, 347-359`、`src/core/process.rs:682-686`
- **推荐修复波次**：`Wave 1`

## 实证依据
1. **域名缺口**：`host_matches_suffix` 按完整域名标签后缀匹配，`"google"` 与 `"goog"` 仅覆盖 `*.google` / `*.goog`，不覆盖任何国别域。当前列表缺失全部 Google ccTLD（如 `google.com.hk`、`google.co.jp`、`google.co.uk`、`google.com.tw`、`google.de`）、`gmail.com` / `googlemail.com`、`web.app`（`firebaseapp.com` 已收录而同源 `web.app` 漏收）、`appspot.com`、`run.app`，在默认 `split` 模式下会跌落至前置跳板或本机直连。
2. **本机 DNS 泄漏点**：① 默认 `prefer_ipv6_local_dns == false` 时 SOCKS5 (`ATYP=0x03`) 与 HTTP CONNECT 均为纯远端解析无泄漏；但开启 `prefer_ipv6_local_dns == true` 时（`upstream.rs:347-359`），所有 Google 目标域名均先调用本机系统 `tokio::net::lookup_host` 明文查 AAAA；② 桌面端启动参数未附加 `--host-resolver-rules`，Chromium 内部预解析可能触发本地 DNS。
3. **系统原生组件边界**：macOS `Squirrel` 升级器、`NSURLSession`、系统证书 OCSP/CRL 校验及 Crashpad 原生进程不遵循进程 `HTTP_PROXY` 环境变量。

## 风险与影响
Google 关联域名在 `split` 模式下落入非账号出口造成 IP 归属矛盾，本机 UDP/53 预解析存在 DNS 泄漏风险。

## 低副作用修复方案
1. 在 `split.rs` 核心锁定护栏新增 `gmail.com`、`googlemail.com` 及通用 `is_google_cctld(host)` 规则（覆盖 `google.<cc>` 与 `google.{com,co,ne,or}.<cc>`）；在 `GOOGLE_ADJACENT_SUFFIXES` 补充 `web.app`、`appspot.com`、`run.app`；
2. 在 `process.rs:686` 为桌面端注入 `--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE localhost, 127.0.0.1, ::1`，强制 Chromium 将全部 DNS 交由 `:18921` 代理端解析；
3. 在 UI 对 `prefer_ipv6_local_dns` 标注“启用本机 DNS 解析（仅纯 IPv6 直连节点使用）”风险提示。

## 可检查验收标准
`split.rs` 单元测试断言 `www.google.com.hk`、`www.google.co.jp`、`mail.gmail.com`、`foo.web.app` 均命中 `AccountProxy`；托管启动桌面端无本机 Google 域名 UDP/53 明文查询。
