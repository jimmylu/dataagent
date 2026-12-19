# SQL 控制台与临时查询

本文说明受管模式下 `metric` 控制台和单次 SQL 入口的用法。命令从仓库根目录或交付包解压目录运行。部署与授权见[运维手册](../operations.md)，HTTP 与 SDK 细节见[集成手册](../integration.md#控制台和单次-sql)。对应规格：[047a](../../specs/047a-sql-console/spec.md)、[047b](../../specs/047b-dynamic-sql-policy/spec.md)。

管理员已配置受管服务、连接凭据并发布模型后，在终端运行 `metric`。输入 `\d` 查看可用模型，输入 `\d inventory_metrics` 查看示例，输入 `\run inventory_metrics.regional` 查询地区库存。用 `\status` 查看刚才的任务，`\q` 退出。

有 `managed.execute` 和 `managed.sql` 权限时，可以在提示符后直接输入一条语义 SQL，以分号结束。`FROM` 填已发布的模型名。服务端仍核对 Doris 许可计划。脚本可用 `metric -f report.sql --format json`。首次部署见[从建库到第一张结果表](../cli-deployment.md#84-查库存)。

再开启 `managed.dynamic_sql` 后，就能用公开维度查询有哪些地区和仓库。

```sql
SELECT region, warehouse FROM inventory_metrics GROUP BY region, warehouse;
```

受管目录升级到格式 5 并[按对象授权](../operations.md#配置统一目录发现)后，输入 `SHOW OBJECTS;` 同时查看物理表和指标模型。用 `DESCRIBE local.default.inventory_snapshots;` 查看字段。脚本可用 `metric -c 'SHOW TABLES' --format json`。详情见[统一目录发现](../integration.md#统一目录发现)。

新版 CLI 支持在 `FROM` 中使用已发布模型的短名、`schema.model` 或 `catalog.schema.model`。会话从 `local.default` 开始。管理员[配置业务命名空间](../operations.md#配置业务命名空间)后，可用 `USE CATALOG` 和 `USE SCHEMA` [切换查询范围](../integration.md#切换目录和-schema)。升级时先更新服务端，再更新 CLI。旧版 v1 SQL 接口继续使用短名。物理表可用于模型定义，不能直接查询。
