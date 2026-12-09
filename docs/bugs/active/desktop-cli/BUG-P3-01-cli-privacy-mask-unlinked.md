# BUG-P3-01：`agy-route-cli` 终端输出未联动账号隐私遮蔽

- **级别**：`P3`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/cli.rs`、`src/core/privacy.rs`
- **推荐修复波次**：`Wave 4`

## 实证依据
桌面端 GUI 已实现 11 类暴露面一键遮蔽（`AppSettings::privacy_mask_accounts`），但 `agy-route-cli ls`、`current`、`bridge status` 等人类可读终端表格输出仍始终明文打印真实邮箱。

## 风险与影响
用户在开启隐私遮蔽模式录屏/演示终端命令时，CLI 输出会直接暴露明文账号邮箱。

## 低副作用修复方案
CLI 人类可读输出默认读取 `AppSettings::privacy_mask_accounts` 调用 `privacy::mask_email` 脱敏（`--json` 机器输出保持原值以防破坏下游脚本，同时提供 `--mask` / `--unmask` 显式覆盖参数）。

## 可检查验收标准
开启隐私遮蔽后运行 `agy-route-cli ls` / `current` / `bridge status`，确认人类可读表格邮箱已脱敏，且加 `--unmask` 或 `--json` 时按预期返回完整信息。
