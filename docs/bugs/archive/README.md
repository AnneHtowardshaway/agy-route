# `docs/bugs/archive/` — 已解决 BUG 归档目录

已修复并完成实测验收的 BUG 单文件按原架构模块子目录物理移入此处：

- `archive/control-oauth/`
- `archive/proxy-routing/`
- `archive/desktop-cli/`
- `archive/mcp-concurrency/`
- `archive/web-bridge-browser/`
- `archive/ui-ci-engineering/`

## 归档前必填追加模板

在将 `active/<module>/BUG-Px-xx-<slug>.md` 移动至 `archive/<module>/` 前，须将顶部状态更新为 `` `RESOLVED` `` 并在文末追加：

```markdown
## 修复与归档记录
- **解决日期**：`YYYY-MM-DD`
- **关联计划 / Commit**：`Plan XXX` / `<commit-sha>`
- **核心改动文件**：`src/...`
- **实测验收结果**：`<执行的真实命令与通过统计；未实测跨平台项如实标注未验证>`
```
