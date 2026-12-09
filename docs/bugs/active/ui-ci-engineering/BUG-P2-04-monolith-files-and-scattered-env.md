# BUG-P2-04：核心单文件巨石膨胀与环境变量分散读取

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/ui/modals.rs`（`4,239` 行）、`src/daemon/mod.rs`（`4,015` 行）、`src/core/session_telemetry.rs`（`2,973` 行）、`src/cli.rs`（`2,970` 行）、`src/core/keyring_win.rs`（`704` 行）及 11 个含 `std::env::var` 的模块
- **推荐修复波次**：`Wave 4`

## 实证依据
4,000+ 行单文件显著增加增量编译耗时并在多任务并行开发时造成严重文件冲突；`keyring_win.rs` 已同时承载 Windows 与 macOS Keychain 却保留 `win` 后缀；`33` 处 `std::env::var` 散落在 11 个业务模块中，缺少集中配置收口。

## 风险与影响
开发可维护性下降、并发编辑冲突频发，环境变量依赖难以审计和排查。

## 低副作用修复方案
按职责无损拆分子模块目录（`src/ui/modals/*`、`src/daemon/{protocol,control_http,patrol}.rs`、`src/core/keyring/{mod,windows,macos}.rs`），并新增 `src/core/env_config.rs` 统一收口环境变量并在 `ide doctor` 输出诊断。

## 可检查验收标准
拆分后核心单文件控制在合理规模，环境变量读取统一收敛至 `env_config.rs`，`cargo test --locked` 全量通过。
