# BUG-P1-10：`.gitignore` 未忽略 `/docs/plans/` 本地过程目录，存在误提交本机环境记录风险

- **级别**：`P1`
- **状态**：`RESOLVED`
- **所属模块**：`ui-ci-engineering`
- **实证状态**：`已实锤`
- **核心源码定位**：`.gitignore:1-12`
- **推荐修复波次**：`Wave 1`

## 实证依据
仓库协作红线明确规定 `docs/plans/` 为本地 AI 规划与复盘过程资产（可能包含本机排障实录、端口号与过程记录），默认不纳入对外提交；但 `.gitignore` 未配置 `/docs/plans/`，导致 `git status` 持续显示 `?? docs/plans/`。

## 风险与影响
任何一次 `git add .` 或 `git add docs/` 均会将本地过程文档误纳入暂存区并推送至公开远端仓库。

## 低副作用修复方案
在 `.gitignore` 追加 `/docs/plans/`。

## 可检查验收标准
执行 `git status` 确认 `docs/plans/` 不再作为未跟踪待提交项出现。

## 修复与归档记录
- **解决日期**：`2026-12-09`
- **关联计划 / Commit**：Wave 1 止损修复（待提交工作区）
- **核心改动文件**：`.gitignore`
- **实测验收结果**：
  - 在 `.gitignore` 末尾追加 `/docs/plans/`；
  - 执行 `git status --short` 实测确认 `docs/plans/` 已完全不再出现于未跟踪列表。
