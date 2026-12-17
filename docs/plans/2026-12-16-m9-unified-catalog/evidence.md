# M9 整体设计核对记录

2026-12-16，基线 `98378bb`。[设计稿](README.md)和五份 ADR 均待评审。本记录覆盖基线、样例和文档，不代表 052—063 的验收结果。

## 代码与交付基线

- `git diff --cached --check` 通过，047b 提交含 20 个文件。`git push origin main` 将 047a `6b5648d` 和 047b `98378bb` 推至远端。`git rev-parse HEAD` 和 `git ls-remote origin refs/heads/main` 均为 `98378bb9718d2cdd1db48ef375f634884c11ae31`。
- `gh run list --commit 98378bb9718d2cdd1db48ef375f634884c11ae31 --limit 3 --json name,status,conclusion,url` 返回 [quality 成功](https://github.com/jimmylu/metric_view/actions/runs/49840808744)。该次 CI 只覆盖已推送的提交。
- 对照 038—042、047a 和 047b 的规格、计划与源码，核对身份、单段名称、来源合同写入、格式 4、发布、撤销、退役、reader 索引和动态执行许可。外部接口依据见 [ADR-005](../../decisions/005-catalog-providers.md)，产品文档只用于设计对照。

## 既有 CLI 实测

本机已有额外库存快照。按仓库汇总全部日期时为 `28` 和 `5`。为与运维手册的前三行比较，以下两条 `metric -c` 查询以 3 月 2 日为排他上界。

```bash
metric -c "SELECT region, warehouse, MEASURE(stock) AS units FROM inventory_metrics WHERE snapshot_day < DATE '2024-03-02' GROUP BY region, warehouse ORDER BY region, warehouse;" --format json
metric -c "SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-02' GROUP BY region ORDER BY region;" --format json
```

两次均返回发布 1、定义 1、绑定 7。第一条返回 `(1,10,10)`、`(1,20,5)`，仓库 10 两天共 `3 + 7 = 10`。第二条返回 `(1,12)`，取仓库 10 最后一天的 `7` 和仓库 20 的 `5`。现有库存模型的期末能力不自动授予新注册表。

## 检查与限制

- 047b 提交前和 M9 文档编写期间分别运行 `python3 scripts/check.py`，两次均退出 0。九阶段通过，57 个切片规格零错误，Rust 270 项通过、0 项失败、22 项默认忽略。Python 基础检查 15 项，进程拆分、TLS、控制台分别为 6、6、7 项。
- `git diff --check` 核对跟踪文档。用 `python3` 检查新增设计、五份 ADR、核对记录、项目索引与路线图中的相对文件链接、代码围栏、末尾空白和切片编号。未验证页面锚点或渲染 Mermaid。
- 本轮没有新增 Rust 代码、变更数据库、部署服务、试迁移、连接外部目录、验证新接口或运行容量测试。未重跑 Compose 和默认忽略的专项。既有真实部署证据见 [047b](../../../specs/047b-dynamic-sql-policy/evidence.md)。
