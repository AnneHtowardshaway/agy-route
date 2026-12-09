# BUG-P1-16：Camoufox 冷启动 `-no-remote` 与运行中 `-new-tab` 复用冲突，且复用分支漏检 Bridge 扩展挂载态

- **级别**：`P1`
- **状态**：`OPEN`
- **所属模块**：`web-bridge-browser`
- **实证状态**：`已实锤（Gecko Remote 锁冲突待在目标 Camoufox 版本实机复测确认）`
- **核心源码定位**：`src/core/browser.rs:741-787`
- **发现日期**：`2026-12-09`
- **推荐修复波次**：`Wave 1`

## 实证依据
1. **冷启动 `-no-remote` 阻断同 Profile `-new-tab`**：`launch_camoufox_profile_with_addons` 冷启动分支（`browser.rs:781-784`）向 Camoufox 传入了 `cmd.arg("-no-remote").arg("-profile").arg(&abs_dir_clean)`。在 Firefox / Gecko 架构中，`-no-remote` 会关闭该实例的 Remote Service；随后当同一 Profile 仍在运行并再次触发启动命中第 `741` 行 `if is_profile_running(&abs_dir_clean)` 时，第 `755-759` 行执行 `camoufox -profile <dir> -new-tab <url>` 试图向一个禁用了 Remote Service 的实例投递新标签页，极易触发 Profile 锁冲突弹窗（*"Camoufox is already running, but is not responding"*）。
2. **复用窗口漏检扩展挂载状态**：当用户先在「账号」页打开一个未注入 `gemini-bridge` 扩展的 Camoufox 窗口，再在「Web 桥接」页点击「隔离打开 Gemini」（传入 `addon_dirs`）时，`is_profile_running` 复用分支（`741-772`）仅校核了 `user.js` 中的 `socks_port`，完全不检查当前运行窗口是否已挂载所需的 `addon_dirs`，导致静默复用无扩展窗口而看不到 Gemini Bridge 灵动岛。

## 风险与影响
同一账号反复从「账号」页或「Web 桥接」页打开新标签页时可能弹出锁冲突报错，或静默打开缺少 Gemini Bridge 扩展的窗口导致用户误判桥接失效。

## 低副作用修复方案
1. 在 macOS/Windows 实测确认当前 Camoufox（Firefox 135+）在移除 `-no-remote`、仅传 `-profile <abs_dir>`（或搭配 `-new-instance`）时的多独立 Profile 并发隔离与同 Profile `-new-tab` 复用表现，消除锁冲突；
2. 冷启动写入当前实际挂载扩展清单标记文件（如 `.agy-mounted-addons.json` 或记录于运行时状态），`is_profile_running` 复用分支若发现 `addon_dirs` 非空而运行中实例未挂载对应扩展，直接返回明确提示引导关闭旧窗口重开，绝不静默复用。

## 可检查验收标准
对同一账号先开启 Camoufox 隔离窗口，再于窗口存活状态下点击「隔离打开 Gemini」：① 当窗口已挂载扩展且同端口时无锁弹窗、顺利在原窗口新开标签页；② 当原窗口未挂载扩展时给出明确拦截提示而非静默无灵动岛。
