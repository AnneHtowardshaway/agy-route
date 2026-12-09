# BUG-P1-11：`Antigravity 2.39.0` 工作台 DOM 变更导致 CDP 前端注入脚本抛兼容异常停用

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`assets/native_ui/native-bindings.js:76`、`src/core/ide_ui.rs:500-560`
- **推荐修复波次**：`Wave 3`

## 实证依据
`Antigravity 2.39.0` 更新了前端打包产物，旧版 `native-bindings.js` 查找宿主挂载锚点时抛出 `Error: Antigravity compatibility: HC (missing); IC (missing)...`。虽已在 `ide_ui.rs` 增加了 `exceptionDetails` + `__agyCompatibilityError` 双重检测并进入指数退避（不再伪报 `connected = true`），但输入框内嵌 `5H / 周` 额度环与底部快捷切号栏在 `2.39.0` 上目前无法挂载显示。

## 风险与影响
用户在 `Antigravity 2.39.0` 中开启「前端注入」后内嵌面板完全不可用。

## 低副作用修复方案
开启独立适配任务，对照 `Antigravity 2.39.0` 渲染层最新 DOM 选择器升级 `assets/native_ui/native-bindings.js`，同时保留旧选择器回退以兼容 `Antigravity IDE 2.10.x`。

## 可检查验收标准
在 `Antigravity 2.39.0` 托管运行并开启「前端注入」后，`__agyCompatibilityError` 为空，`ide_enhance_view` 状态显示真实在线，聊天输入框下方正常渲染额度指示与快捷切号栏。
