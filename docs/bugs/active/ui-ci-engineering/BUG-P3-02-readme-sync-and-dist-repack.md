# BUG-P3-02：双语 `README` 功能文档滞后与本机 `dist/` 打包待刷新

- **级别**：`P3`
- **状态**：`OPEN`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`README.md:145`、`README_EN.md`、`dist/`
- **推荐修复波次**：`Wave 4`

## 实证依据
双语 `README` 仍存在旧按钮名 `重启 IDE`，尚未补充「Web 桥接（Gemini-Bridge + Camoufox）」、一键隐私遮蔽（`⌘⇧M` / `Ctrl+Shift+M`）与 Cockpit Tools 加密导入章节；Plan 003 合入后本机 `dist/agy-route.app` 尚未重跑 `./scripts/package-macos.sh`。

## 风险与影响
用户查阅首页文档时与桌面端当前实际按钮文案和功能不一致；本地打包产物滞后于最新源码。

## 低副作用修复方案
同步更新 `README.md` 与 `README_EN.md` 并链接 `docs/manuals/README.md` 与 `docs/web-bridge-manual.md`，在空闲窗口重新执行 `./scripts/package-macos.sh` 更新本地应用包。

## 可检查验收标准
双语 `README` 零残留旧词 `重启 IDE`，完整涵盖最新功能入口；重新打包产出 `dist/agy-route.app` 并完成代码签名校验。
