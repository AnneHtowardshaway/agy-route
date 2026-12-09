# AGENTS.md — agy-route 协作总纲

> 仅留最高红线与按需路由表。**执行前按表读专项规则；未触及模块禁预读。**

## 1. Git 提交与推送红线

- **禁擅自操作**：未获明确指令，禁 `git add` / `commit` / `push`。
- **双远端路由（以 URL 为准）**：默认显式推 `fork`（`https://github.com/AnneHtowardshaway/agy-route.git`），禁裸 `git push`；`origin`（`https://github.com/weidu12123/agy-route.git`）为受控主仓，**仅明确说“提交到主仓库”时**才允许推/合。
- **禁提交敏感资产**：禁提交 `*.db*`、`*.log`、`.env*`、`target/`、`dist/`、`docs/plans/` 及真实凭据/邮箱/绝对路径。

## 2. 基线与命名边界

- **技术栈**：Rust 2024（≥1.85）+ GPUI，锁定 `gpui-kit = "=0.7.3"`；双入口 `agy-route` / `agy-route-cli`（Windows x64 / macOS），核心零 Node/Python 依赖。
- **命名与契约**：可见文案严格区分 **`Antigravity`**（`SwitchTarget::Classic`，2.x 主程序）与 **`Antigravity IDE`**（`SwitchTarget::Ide`）；既有 CLI、`/api/ide/*` 与 SQLite 字段向后兼容。

## 3. BUG 闭环铁律

- **发现必入库**：审计/排障/测试发现新 BUG 或漏洞，必须单文件登记至 `docs/bugs/active/<module>/` 并更新 [INDEX.md](docs/bugs/INDEX.md)。
- **解决必归档**：修复实测通过后必须追加验收记录并移入 `docs/bugs/archive/<module>/`，更新 [ARCHIVE_INDEX.md](docs/bugs/ARCHIVE_INDEX.md)。
- **零全量读取**：新增/归档仅读 `INDEX.md` 与目标单文件，禁全量扫读历史 BUG。

## 4. 按需专项规则路由表

| 任务范围 | 按需读取 | 核心约束 |
| :--- | :--- | :--- |
| BUG 发现/新增/归档 | [bug-lifecycle.md](.agents/rules/bug-lifecycle.md) | `P0`–`P3`、取号、单文件入库与归档 |
| 代理/分流/切号/MCP/CLI/守护 | [routing-and-core-safety.md](.agents/rules/routing-and-core-safety.md) | Fail-Closed、TLS 预检、双端 `#[cfg]` |
| Web 桥接/Camoufox/CDP/回环 API | [web-bridge-and-cdp.md](.agents/rules/web-bridge-and-cdp.md) | 固定指纹、Quarantine、进程树、CDP |
| 加密存储/UI 脱敏/终端展示 | [privacy-and-credentials.md](.agents/rules/privacy-and-credentials.md) | DPAPI/Keychain、11 类遮蔽、防落库 |
| 构建/测试/打包/Git/计划/文档 | [build-verify-and-plans.md](.agents/rules/build-verify-and-plans.md) | 远端核验、禁杀守护、计划归档 |
