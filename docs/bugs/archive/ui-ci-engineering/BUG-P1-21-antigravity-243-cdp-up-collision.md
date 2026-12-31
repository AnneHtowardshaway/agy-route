# BUG-P1-21：`Antigravity 2.43.1` 前端符号冲突导致 `native-bindings.js` 匹配 `UP (wW,SJc)` 失败、原生增强注入停用

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已修复并实机验证（macOS Antigravity 2.43.1）`
- **核心源码定位**：`assets/native_ui/native-bindings.js:39`、`src/core/powertools_bundle.rs:684`
- **发现日期**：`2026-12-31`
- **推荐修复波次**：`Wave 3`

## 实证依据

1. 在 macOS 托管运行 `Antigravity 2.43.1`（`ide_managed=true`、`cdp_ready=true`、`ide_enhance_enabled=true`）时，`agy-route-cli ide status --json` 持续返回 `overlay_connected: false`。
2. 实机执行 `agy-route-cli ide overlay inject` 明确报错：
   `✖ 错误: 注入原版前端后未报告健康状态 (version=, mounted=0, error=Antigravity compatibility: UP (wW,SJc))`。
3. 核查 `assets/native_ui/native-bindings.js:37`：`find('UP', s => /^\(\{label:/.test(s) && s.includes('rightElement:') && s.includes('extraContent:') && s.includes('descriptionId:') && !s.includes('options:'))` 要求唯一匹配（`unique.length === 1`）；在 `Antigravity 2.43.1` 打包产物中，同时命中两个不同函数（`wW` 与 `SJc`），触发兼容性保护报错并阻断挂载（此前针对 `2.39.0` 的 `HC/IC missing` 即 `BUG-P1-11` 已不再触发）。

## 风险与影响

用户在 `Antigravity 2.43.1` 中开启「IDE 增强 / 前端注入」后，原生额度悬浮条与快捷切号面板完全无法挂载，`ide status` 持续停留在 `overlay_connected: false`。

## 低副作用修复方案

1. 在受控 `Antigravity 2.43.1` 页面上下文只读比对 `wW` 与 `SJc` 两函数的源码特征（props/DOM class/子组件调用差异），收紧 `native-bindings.js:37` 的 `UP` 谓词使其精确命中目标设置行组件且与 `2.41.x` 向后兼容。
2. 补充针对 `UP` 双候选歧义的 JS 单元测试夹具，防止后续宿主升级再次误伤。

## 可检查验收标准

1. 在 `Antigravity 2.43.1` 托管运行态下执行 `agy-route-cli ide overlay inject` 返回成功且无 `__agyCompatibilityError`。
2. `agy-route-cli ide status --json` 返回 `overlay_connected: true`，工作台内嵌增强面板正常显示。

## 修复与归档记录

- **解决日期**：`2026-12-31`
- **关联 Plan / Commit**：未提交（工作区，待推送 `fork/feat/macos-native-support`）
- **核心改动文件**：
  - `assets/native_ui/native-bindings.js`：将 `UP` 谓词收敛至箭头函数参数签名头（`s.split(/\}\)\s*=>/)[0]`），精准唯一匹配设置行组件 `wW`，彻底排除在函数体内调用 `wW` 的文本输入包装组件 `SJc` 及未来同类包装组件。
  - `src/core/powertools_bundle.rs`：补充回归断言校验 `UP` 参数头限定谓词。
- **实测验收记录**：
  - 静态扫描 `Antigravity 2.43.1` 全量 `main.js`（15.8 MB）：新谓词唯一命中 `1/1`（`wW`）。
  - `cargo test --locked`：180 passed / 0 failed（含 `native_source_assembles_core_modules_without_cut_toys`）。
  - macOS Release 重打包并替换 `/Applications/agy-route.app` 实机验证：
    - `agy-route-cli ide overlay inject` 输出：`[agy-route] 纯 Rust 完整原版前端已注入 Antigravity（零 Node.js · v2.19.14 · hash 2c97a5fcab2fb8f3 · healthy=true · mounted=1）`。
    - 干净重启 `/Applications/agy-route.app` 后 `2.0s` 内守护进程自动建连，`agy-route-cli ide status --json` 返回 `overlay_connected=True`。
  - 跨 OS 未测项：Windows 端 `Antigravity 2.43.1` `未验证`（前端 JS 逻辑跨平台一致）。
