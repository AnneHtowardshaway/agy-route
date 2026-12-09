# BUG-P1-01：`--launch-ide` 与 `"proxy.relaunch"` 单实例锁吞掉 `--proxy-server`

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`desktop-cli`
- **实证状态**：`已实锤`
- **核心源码定位**：`src/daemon/mod.rs:576-603, 966-999`、`src/core/ide_ui.rs:1004-1044`
- **推荐修复波次**：`Wave 1`

## 实证依据
1. `launch_ide_with_active_route_inner` 启动前**完全不检查是否已有未托管的 Antigravity 进程在运行**（对比 `takeover_running_ide_inner:623` 会先调 `close_desktop_processes`）。当后台已存在直连启动的 Antigravity 时，执行 `--launch-ide` 或双击桌面 `Antigravity 启动器`，新进程命中 Electron `SingletonLock` 后仅唤醒旧直连窗口便退出，`--proxy-server=http://127.0.0.1:18921` 完全失效，但守护进程仍弹成功 Toast `"已按独立路由拉起..."`。
2. `ide_ui.rs:1030` 的 `"proxy.relaunch"` 虽调用了 `let _ = close_desktop_processes(SwitchTarget::Classic, 10);`，但**吞掉了 `Err` 返回值**（旧进程超时未退净仍强行启动新进程），且**漏掉了 `preflight_google_api_via_port` 出口连通预检**。

## 风险与影响
用户误以为 Antigravity 已经受 `:18921` 代理桥保护，实际窗口全程裸连本机网络，存在极高直连风控风险。

## 低副作用修复方案
1. 在 `launch_ide_with_active_route_inner` 开头调用 `inspect_ide_runtime`：若 `running && !managed`，自动转为安全接管流程（或明确报错拦截提示托管重启），绝不向未托管实例盲发单实例唤醒；
2. 在 `ide_ui.rs` 的 `"proxy.relaunch"` 补齐 `preflight_google_api_via_port` 预检，并对 `close_desktop_processes` 使用 `?` 严格阻断失败分支。

## 可检查验收标准
先手动裸开直连 Antigravity，再运行 `agy-route-cli launch-ide`，验证旧直连进程被干净重启且新进程命令行确含 `--proxy-server=http://127.0.0.1:18921`（若存在活跃对话则安全提示拦截）。

## 当前修复进展（待真机宿主复测后归档）
- **2026-12-09**：代码侧已全量闭合——`src/daemon/mod.rs::launch_ide_with_active_route_inner` 已实现未托管实例检测与受控冷关；`src/core/ide_ui.rs` `"proxy.relaunch"` 已实现 `close_desktop_processes` Fail-Closed 阻断，并补齐关停旧窗口前的 `preflight_google_api_via_port` 出口 TLS 预检与轻量状态回写。已通过 `cargo check --all-targets --locked` 与全量 `cargo test --locked`（`126 passed`），因保护当前活跃桌面会话暂未执行真机裸开 Antigravity 接管重启实测，待空闲实机复测通过后移入 `archive/`。
