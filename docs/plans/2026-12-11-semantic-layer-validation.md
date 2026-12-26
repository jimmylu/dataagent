# PG语法覆盖与三后端语义验证

状态：实测报告，2026-12-11。验证程序与原始数据位于[validation](../../validation/README.md)。本报告不把文档支持、parser通过或容器启动当作完整语义兼容。

## 1. 验证对象与边界

- DataFusion Python发布包55.0.0，PyArrow26.0.1，Python3.12.14；以Rust DataFusion的Python接口执行SQL。
- 本地`def/datafusion`为57.0.0-dev，HEAD `905955d0c8b066e350bb52c416f17d465e12b072`；本次没有编译该开发分支，因此不能把发布包结果直接套用到本地源码。
- 显式配置`datafusion.sql_parser.dialect=PostgreSQL`。
- PostgreSQL预期人工编写，本次没有以PostgreSQL服务端做全面差分。
- 三后端使用隔离环境；具体镜像、配置、SQL与结果见后端报告。目标SQL适配为手写探针，不代表自动编译器已实现。
- 当前没有产品级MEASURE编译器、Catalog或SQLSource迁移器；测试不能证明17项Spark能力已经全部实现。

## 2. DataFusion实测结果

[探针程序](../../validation/run_datafusion.py)、[原始结果及计划/schema](../../validation/datafusion-results.json)、[依赖版本](../../validation/requirements.lock)。

34个探针：28个结果符合人工预期，4个负向用例符合预期拒绝，2个正向覆盖缺口。不是“34个兼容用例全部通过”。

| 分组 | 已执行且符合预期 |
|---|---|
| 数值 | 5/2=2；Decimal1.25+2.10=3.35；Decimal大整数9007199254740993精确保留 |
| PG表达式 | ::转换、CASE、双引号标识符、ILIKE、数组下标 |
| 聚合 | COUNT DISTINCT含NULL/重复、空集SUM/COUNT、FILTER、HAVING、GROUPING SETS |
| 关系 | CTE、JOIN、相关EXISTS、UNION ALL、窗口累计 |
| 排序 | NULLS LAST、DISTINCT ON |
| 日期时间 | date_trunc、INTERVAL、微秒提取 |
| YAML上下文 | source查询、filter、维度表达式、SUM与复合聚合表达式 |

YAML验证把字段放入对应SQL上下文运行，未实现创建视图后的完整重写。Decimal结果比较去掉末尾非有效0，但原始schema保留precision/scale；不同schema不应被数值一致掩盖。

### 2.1 明确的覆盖缺口

| 探针 | 阶段/结果 | 设计影响 |
|---|---|---|
| `' {"a":1} '::jsonb ->> 'a'`对应测试 | 规划拒绝：Unsupported SQL type JSONB | PG parser不等于PG类型/执行器；JSONB不得宣称天然支持 |
| 41位数值CAST AS NUMERIC | 规划成功，collect阶段优化/转换溢出Decimal128(38,10) | 不限精度PG NUMERIC不成立；需要明确precision合同和较早校验 |
| `MEASURE(revenue)` | 规划拒绝：Invalid function measure | 必须实现语义预绑定/展开 |
| metric DDL | parser拒绝METRICS | 必须实现指标DDL扩展 |
| 除零 | collect失败Divide by zero | 此用例符合所选错误合同；不能据此覆盖全部浮点/Decimal除零行为 |

### 2.2 解析、规划、执行的可观测限制

Python `ctx.sql`合并了解析与逻辑规划；规划成功可确认解析成功，非parser错误仅标记`inferred_pass`。`collect`包含优化、物理规划与执行，所以本报告把优化期溢出归于执行入口阶段，不谎称已定位到逐行物理计算。

未覆盖全部PG类型、时区/DST、参数绑定、collation、用户函数、全部SQL形状或后端协议故障。案例数不是完整覆盖率分母。

## 3. 三后端结果

已独立核对Doris和Druid的原始结果；Presto因下载环境阻塞未执行SQL，**本轮不能判定三后端一致性通过**。[后端完整报告](../../validation/backends/report.json)。

Doris镜像为`apache/doris:all-in-one-4.1.3`，服务实际报告版本`doris-4.1.3-rc02-7126cf65d96`；不能省略这一构建信息。Druid为`apache/druid:26.0.0`，仅启动broker与ZooKeeper执行inline SQL，未部署historical/middlemanager或摄入持久数据。以下结果覆盖常量与inline数据查询，不证明持久化表、摄入rollup或分布式计算行为。

| 探针 | DataFusion 55.0.0 | Doris 4.1.3 | Druid 26.0.0（SQL NULL模式） | 结论 |
|---|---|---|---|---|
| 整数5/2 | 2 | 2.5；手写DIV后2 | 2 | Doris需要按输入类型改写，不能全用`/` |
| Decimal1.25+2.10 | 精确3.35 | 3.35 | 数字3.35 | 本例数值相同不证明Druid精确Decimal |
| Decimal大整数9007199254740993 | 精确保留 | 精确保留 | 9007199254740992 | Druid发生精度损失 |
| COUNT DISTINCT含NULL | 2 | VALUES输入不支持，UNION ALL改写后2 | 原VALUES形状规划失败，NULLIF构造后2 | 需分清来源语法/计划限制与聚合语义 |
| 空集SUM/COUNT | NULL/0/0 | 来源改写后NULL/0/0 | NULL/0/0 | 所测形状可对齐 |
| 聚合FILTER | 支持 | 此PG写法拒绝；CASE改写后符合预期 | 来源形状改写后支持FILTER | 必须分别适配来源与聚合修饰 |
| 默认升序NULL位置 | 本次只验证显式NULLS LAST | 原生NULL在前；显式改写可放末尾 | 本例NULL在后 | emitter必须显式规定NULL顺序 |
| PG带时区字面量 | 未纳入本轮DF主探针 | PG写法拒绝，CONVERT_TZ改写符合预期 | PG写法拒绝；后端时间函数另测 | parser统一不消除后端时间语法差异 |

后端查询集与DataFusion主探针不是逐条相同fixture：例如FILTER分别使用不同数据、预期不同，不能直接比较整张结果表的值。上表只在相同输入的条目直接横比，其余比较各自已标明的人工预期。后端脚本分别保存原PG SQL与手写目标改写。

证据：[Doris原始结果](../../validation/backends/raw/doris-queries.json)、[Druid SQL NULL结果](../../validation/backends/raw/druid-queries.json)、[Druid legacy NULL结果](../../validation/backends/raw/druid-legacy-null-queries.json)。

Druid旧版本legacy NULL模式下，使用NULLIF构造的去重案例返回3；启用SQL NULL模式后返回2。该现象限定于本次26.0.0版本与配置，不泛化为所有Druid版本。小数据上默认近似模式恰好返回2，也不能证明任意基数下与精确去重一致。

### 3.1 Druid计划与查询形状补充

[补充原始结果](../../validation/backends/raw/druid-supplementary.json)保存实际EXPLAIN与SQL执行：精确distinct生成groupBy与count相关计划，默认模式使用cardinality；精确TopN配置使用groupBy，默认使用topN。小集合中结果相同不代表算法精确性相同。

Druid26.0.0此次CTE＋JOIN在无ORDER BY形状执行成功；加入非时间排序失败；独立ROW_NUMBER探针失败。必须把版本、查询形状、inline来源与配置记入capability，不能泛化成“Druid不支持JOIN”或“所有版本不支持窗口”。

### 3.2 Presto阻塞与复跑

目标`prestodb/presto:0.295`：镜像manifest可获取，但拉取13分11秒仍有层重试，实验进程主动停止，退出130；这不是Presto引擎失败。官方Maven备用605MB包HEAD可达，实际GET遇HTTP429/curl56，未取得可运行服务。[拉取日志](../../validation/backends/raw/presto-pull.log)、[备用下载日志](../../validation/backends/raw/presto-tar-download.log)。

未产生Presto查询结果；分页runner仅已编写，尚未对真实实例验证。网络恢复后从项目根目录运行：

```bash
docker pull prestodb/presto:0.295
bash validation/backends/start.sh presto
# 等待服务真实就绪后执行
python3 -I validation/backends/run.py presto
bash validation/backends/cleanup.sh
```

runner会覆盖对应引擎的原始结果文件；改变版本或配置前应先归档既有证据。Presto完成后仍须按数值、类型、NULL、时区与错误分别比较，不能只按HTTP200计通过。

### 3.3 复现与清理

[启动脚本](../../validation/backends/start.sh)、[查询脚本](../../validation/backends/run.py)、[重放脚本](../../validation/backends/replay.py)、[清理脚本](../../validation/backends/cleanup.sh)。本轮仅清理实验创建的容器与网络，保留镜像缓存和隔离Python环境；[清理日志](../../validation/backends/raw/cleanup.log)。

## 4. 对技术方案的实际结论

1. 使用PG parser能覆盖此次大量常见表达式与关系语法，减少在线Spark语法转换具有实测依据。
2. 仍需metric专用DDL、MEASURE重写、函数/类型合同和后端lowering；不能只接DataFusion SessionContext就交付语义层。
3. 下推必须验证输入类型：整数除法、Decimal、NULL和去重精度不是同名SQL函数即可保证一致。
4. DataFusion本地执行可精确保留本次大整数Decimal，但不能恢复后端存储或转换已经损失的信息。
5. 本报告是设计验证原型，不是Spark能力下限或生产就绪验收报告。
