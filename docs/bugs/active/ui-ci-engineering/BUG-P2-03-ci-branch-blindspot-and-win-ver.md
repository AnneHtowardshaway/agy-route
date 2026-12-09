# BUG-P2-03：GitHub Actions CI 分支盲区与 Windows 打包脚本版本号硬编码滞后

- **级别**：`P2`
- **状态**：`OPEN`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`.github/workflows/ci.yml:3-7`、`.github/workflows/release-windows.yml:49`、`installer/agy-route.iss:7`
- **推荐修复波次**：`Wave 4`

## 实证依据
1. `ci.yml` 仅配置 `branches: [main]`，日常推送到 `fork` 远端的特性分支（如 `feat/*`、`fix/*`）不会触发 `windows-latest` + `macos-latest` 自动双端回归；
2. `Cargo.toml` 已升级为 `1.1.0`，但 `release-windows.yml` 的 `$verNum` 回退值与 `installer/agy-route.iss` 的默认 `MyAppVersion` 仍硬编码滞留在 `"1.0.0"`。

## 风险与影响
在 macOS 上开发提交至特性分支时无法提前捕获 Windows `#[cfg(windows)]` 编译错误；Windows 安装包元数据版本号错乱。

## 低副作用修复方案
扩展 `ci.yml` 触发分支（如 `main`, `feat/**`, `fix/**`）并加入 `cargo clippy` / `cargo fmt --check`；Windows 打包脚本与 Inno Setup 改为从 `Cargo.toml` 动态提取版本号。

## 可检查验收标准
推送特性分支触发 `windows-latest` + `macos-latest` 双端 CI 绿灯；Windows 打包脚本输出版本号与 `Cargo.toml` 一致。
