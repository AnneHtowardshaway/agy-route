---
trigger: model_decision
description: "凭据加密存储与全局一键隐私脱敏（账号遮蔽）护栏规范。当修改 src/core/{privacy,keyring_win,oauth,importer}.rs、src/ui/ 下任意视图/弹窗/Toast 或 CLI 账号展示输出时激活并读取。"
---

# 凭据加密存储与一键隐私脱敏护栏

## 一、本机敏感凭据加密边界

1. **零明文存储与零明文输出**：OAuth Token、代理账号密码、Named Tunnel Token 等敏感凭据只允许走本机加密存储（Windows DPAPI / macOS Keychain & CommonCrypto `mac_cc_v1`）。
2. **全链路脱敏**：严禁将真实凭据、OAuth Token、Cookie、代理密码或真实个人账号邮箱明文写入配置文件、运行日志、报错文案、截图或单元测试夹具。

---

## 二、一键隐私遮蔽（`privacy_mask_accounts`）全覆盖规范

1. **统一脱敏入口**：新增或修改任何展示账号身份信息的 UI 与输出，必须统一经 `src/core/privacy.rs` 及 `Workspace::display_*` / `account_avatar*_masked` 处理，确保与顶栏一键按钮、`Cmd/Ctrl+Shift+M` 快捷键及设置页开关三端联动。
2. **须覆盖的全部暴露面**：
   - 账号邮箱、头像首字母（遮蔽态以 `EyeOff` 替代首字母并保留套餐渐变）；
   - 未设别名时回退邮箱前缀的 `short_label`；
   - `Project ID`、双层设备指纹（`agy` / `desktop`）；
   - 含邮箱 slug 的隔离浏览器 Profile 目录名；
   - 账号备注胶囊、日志事件邮箱/正文/点击复制文本及全局 Toast 中的内嵌邮箱；
   - CLI 人类可读终端输出（后续补齐时 `--json` 机器输出保留原值并提供 `--mask` / `--unmask` 覆盖）。
3. **防脱敏符落库污染铁律**：
   - 隐私遮蔽严格限定于展示层，不得破坏底层搜索、切号、路由与持久化逻辑；
   - 含敏感信息的可编辑输入框（如账号备注、隔离 Profile 路径）在遮蔽态下**必须切换为只读安全占位提示**，严禁将 `***` 或 `••••` 写回 SQLite 数据库。
