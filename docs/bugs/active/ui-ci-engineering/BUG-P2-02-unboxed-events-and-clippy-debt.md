# BUG-P2-02：守护通道大枚举变体未装箱与 `477` 条 Clippy 静态告警积压

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/daemon/mod.rs:80-91, 259-270` 及全仓多处
- **推荐修复波次**：`Wave 4`

## 实证依据
`BackendEvent::StateLoaded` 已使用 `Box<FullStateSnapshot>`，但 `BackendEvent::TelemetryUpdated`（内嵌含日志缓冲与项目列表的 `GeminiBridgeSnapshot`）及 `BackendCmd::SaveSettings(AppSettings)` 未装箱，导致高频小事件按最大变体分配栈与通道内存；`cargo clippy --all-targets` 实测 `477` 条告警（其中 `230` 处对返回 `()` 的函数写 `let _ =`，易混淆真正忽略 `Result` 的调用）。

## 风险与影响
增大守护通道高频内存拷贝开销，且大量 Clippy 噪音掩盖真实逻辑缺陷告警。

## 低副作用修复方案
将 `TelemetryUpdated` 与 `SaveSettings` 载荷改为 `Box<...>`；批量清除 `unit value` 上的冗余 `let _ =` 并修复折叠条件告警。

## 可检查验收标准
`cargo clippy --all-targets --locked` 告警显著清零，`large_enum_variant` 与 `let_unit_value` 零告警，全量测试通过。
