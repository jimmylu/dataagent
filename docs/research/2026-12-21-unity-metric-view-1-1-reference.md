# Unity Catalog Metric View 1.1 可执行参考调研（第二轮）

- 日期：2026-12-21
- 范围：Metric View `1.1` 是否存在可执行的参考引擎；Apache Ossie 是否存在可执行参考；取得成本；拿不到时的替代路径。
- 方法：只查一手来源（Apache Spark / Apache Ossie / Unity Catalog / Gravitino 的源码、官方文档、JIRA、制品仓库），能实测的一律实测。本轮为独立复核，没有引用仓库内既有调研结论；仓库内只读取了 `validation/interop/` 与 `crates/metric-interop/tests/fixtures/` 作为对照数据。
- 访问时间：以下网页与制品均在 2026-12-21 访问。

## 结论摘要

**问题 1：有没有接受 Metric View 1.1 的可执行引擎？没有。** Apache Spark 已发布的最新版本是 4.3.0（4.3 之后没有发布过任何版本）。Spark 的三个开发分支——`master`（5.0.0-SNAPSHOT）、`branch-4.x`（4.5.0-SNAPSHOT）、`branch-4.4`（4.4.0-SNAPSHOT）——的版本注册表都只有 `0.1`。实测 Apache Spark 4.3.0 与 5.0.0-SNAPSHOT（master 当日快照）都拒绝 `version: 1.1`，后者报 `Invalid YAML version: 1.1. Supported YAML versions: 0.1`。Apache JIRA 里 64 个 metric view 相关议题中没有一个是"支持 1.1"，apache/spark 的 PR 搜索也没有。因此"4.3 之后的哪个版本接受 1.1"目前没有答案。Databricks 托管版支持 1.1（DBR 17.3 起逐步引入），但它不是本地可运行的引擎；Unity Catalog 开源版文档的示例只用 `0.1`，解析与执行仍由 Spark 完成。

**问题 1 续：Databricks 公开文档对 1.1 与 0.1 的差异说明。** 文档把 YAML 规范版本与 Databricks Runtime 版本分开管理：`0.1` 是"初始版本"，`1.1` 增加了 agent metadata（`display_name`、`format`、`synonyms`、`comment`），以及 `cardinality`（含 `one_to_many`）、窗口 `offset`、`trailing`/`leading` 的 `inclusive`/`exclusive`、整数索引上的无单位 `offset`/`range`。此外文档把 `fields` 作为 `dimensions` 的等价关键字、参数、通配符、派生列名、LOD `partition`、物化 `refresh_policy` 等特性与 1.1 或特定 DBR 版本关联。文档只说 1.1 "adds"，没有声明共有结构在两个版本上语义相同，也没有说明开源 Spark 与 1.1 的关系。

**问题 2：Apache Ossie 有没有可执行引擎或参考实现？有，但很新且未发布。** `apache/ossie` 仓库的 `ost`（Ossie SQL Test）子项目在 2026-11-21 合入了 view expander（issue #502），它把针对 Ossie 模型的查询改写成对底层表的 DuckDB SQL 并执行。实测该仓库 `main`（ed7f5af）自带的 51 个关系接口用例与 63 个宽表接口用例全部通过；自建表加内联模型也能执行。也就是说，Ossie 现在有一份"规范 + 合规用例 + 可执行改写器"的组合，可以当作可执行参考。限制有三条：一是仓库 `ROADMAP.md` 仍把 "Semantic Query Language & Reference Engine" 列在 Future Efforts，社区没有把它称为参考引擎；二是规范在开发中的版本是 `0.3.0.dev0`（未发布、可变），而 Gravitino 2.0.0 导出的 `0.2.0.dev0` 文档会被当前 SDK 直接拒绝，必须先改写；三是执行语义是 DuckDB 的，与 Spark 不同（实测整数除法得到 DOUBLE、除零得 `inf`、`AVG(整数)` 得到 DOUBLE）。

**问题 3：取得成本。** 1.1 方面：开源侧没有可取得的东西，Spark master 快照实测也只有 0.1；唯一路径是 Databricks 托管版，需要账号、工作区与 DBR 17.3+（部分特性 18.1/18.2/19+）的计算资源，属外部写操作，需独立授权，单机不可行，费用未查。等 Spark 支持 1.1 的时间无法估计（JIRA 无对应议题）。Ossie 方面：单机可行且很轻——浅克隆 4.6 MB、虚拟环境 74 MB、安装 11 个包约 5 秒、跑完一组合规用例约 5 秒；把它接成项目的差分参考需要写"用例 → `.ost` 脚本"的生成器与结果归一化，并按 DuckDB 语义重定已验证集合，量级估计 2—4 人日（估算，非实测）。

**问题 4：拿不到 1.1 参考时的替代路径。** (a) 维持现状：只用公开文档做结构识别加人工复核，1.1 永远 `unverified`；(b) 版本改写近似：把只含 Spark 开源 0.1 键集合的 1.1 定义改写成 0.1 在 Spark 上执行，作为表达式层面的辅助证据，但 `basis` 必须标注为改写，不能据此给 `equivalent`；(c) 低成本监测：定期复查 Spark `MetricViewFactory.scala` 的版本注册表，一旦出现 1.1，用本次验证过的快照 jar 方式复测（下载约 440 MB，约 10 分钟）；(d) 有授权时用 Databricks 托管版。各路径的语义风险见第 4 节。

## 证据

### A. Apache Spark：发布状态、源码、议题与实测

**A1. 发布状态：4.3.0 是最新发布。**

- <https://spark.apache.org/releases/>：4.x 条目到 `spark-release-4-3-0.html` 为止，没有 4.4.0 或更高版本。
- PyPI `pyspark`（<https://pypi.org/pypi/pyspark/json>）：`info.version = 4.3.0`，发行列表里没有 `4.4.0.dev*`。
- Docker Hub `apache/spark`（<https://hub.docker.com/v2/repositories/apache/spark/tags?page_size=100&ordering=last_updated>）：按更新时间排序，最新的 4.x 标签是 `4.3.0-*`（2026-11-05），没有 4.4.x 或更高版本。
- Apache 快照仓库（<https://repository.apache.org/content/repositories/snapshots/org/apache/spark/spark-catalyst_2.13/>）存在 `4.4.0-SNAPSHOT`、`4.5.0-SNAPSHOT`、`5.0.0-SNAPSHOT`，说明这些版本在开发中、尚未发布。

**A2. 源码：三个分支的版本注册表都只有 0.1。**

`sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewFactory.scala`（master，<https://github.com/apache/spark/blob/master/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewFactory.scala>）：

```scala
  private val versionHandlers = Seq(
    "0.1" -> YAMLVersionHandler(
      yamlContent => MetricViewYAMLDeserializerV01.parseYaml(yamlContent).toCanonical,
      metricView => MetricViewYAMLSerializerV01.toYaml(MetricViewV01.fromCanonical(metricView))))
```

同一文件在 `branch-4.x`（4.5.0-SNAPSHOT）与 `branch-4.4`（4.4.0-SNAPSHOT）上同样只有 `"0.1" ->` 一项。master 的 HEAD 在访问时是 `31b951f61fd2e6d40215de2cef3ae00ab60e22ca`（2026-12-20T22:30:08Z）。该文件的全部提交历史只有两条：`dc47def5`（2025-12-10，SPARK-54403，加入 YAML serde）与 `0aef0cb1`（2026-10-13，SPARK-60192，把支持版本写进错误信息）。

Spark 开源 0.1 的键集合在 `MetricViewSerDeV01.scala` 里：`MetricViewV01` 只有 `version`、`source`、`filter`、`dimensions`、`measures`，`ColumnV01` 只有 `name`、`expr`。Jackson 默认拒绝未知键。

**A3. 议题与 PR：没有 1.1 支持的工作项。**

- SPARK-60192（<https://issues.apache.org/jira/browse/SPARK-60192>，Fix Version 4.4.0，Affects 4.2.0）：描述里写明 "It'd be helpful if the error message said what YAML versions are supported (currently 0.1 only)."
- 对应 PR #59405（<https://github.com/apache/spark/pull/59405>）的用户可见变更："Invalid YAML version: 1.1. Supported YAML versions: 0.1"。
- JIRA 检索（`project = SPARK AND (summary ~ "metric view" OR description ~ "metric view")`，共 64 条）中没有"支持 YAML 1.1"的议题；`gh search prs --repo apache/spark 'metric view YAML 1.1'` 只命中 #59405。
- SPARK-60399（Open）："Add a Metric Views programming guide and a CREATE METRIC VIEW reference page"——开源 Spark 的文档里还没有 metric view 参考页；<https://spark.apache.org/docs/latest/sql-ref-syntax-ddl-create-view.html>（4.3.0）确实没有 `WITH METRICS`。
- 与 0.1 行为变化相关的已解决议题：SPARK-60206（Fix Version 4.5.0，"Metric views resolve unqualified names in the reader's current namespace instead of the creation namespace"）、SPARK-60177（4.5.0）。它们意味着下一次刷新 0.1 参考结果时不能沿用 4.3.0 的结论。

**A4. 实测：Apache Spark 4.3.0（本机已有官方镜像，未拉取新镜像）。**

命令（在仓库外的 `/tmp/a2r2-work` 执行，脚本在 `/tmp/a2r2-scripts/spark_probe.py`）：

```bash
docker run --rm -e HOME=/tmp \
  -v /tmp/a2r2-scripts/spark_probe.py:/opt/probe/spark_probe.py:ro \
  -v /tmp/a2r2-work/spark-work:/opt/work -w /opt/work \
  apache/spark:4.3.0-scala2.13-java21-python3-ubuntu \
  /opt/spark/bin/spark-submit /opt/probe/spark_probe.py /opt/work
```

输出（节选，`INFO` 行已略去）：

```
spark.version=4.3.0 ansi=true
version=0.1 definition=ACCEPTED rows=[('a', 0), ('b', 1)]
version=1.1 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 1.1 SQLSTATE: 42K0L
version=0.2 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 0.2 SQLSTATE: 42K0L
version=1.0 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 1.0 SQLSTATE: 42K0L
```

用时 19.6 秒。四个定义只差 `version` 一行，`0.1` 的对照定义被接受并算出结果。

**A5. 实测：Apache Spark 5.0.0-SNAPSHOT（master 当日快照 jar）。**

没有官方二进制快照，所以用 Maven 从 Apache 快照仓库解析 `spark-sql_2.13:5.0.0-SNAPSHOT` 的运行时依赖，再用一个小 Java 驱动执行同样的 DDL。命令：

```bash
# 依赖解析（约 9 分钟，下载约 440 MB 到 /tmp/a2r2-m2）
mvn -B -q -Dmaven.repo.local=/tmp/a2r2-m2 -Dspark.version=5.0.0-SNAPSHOT \
  -DincludeScope=runtime dependency:build-classpath -Dmdep.outputFile=/tmp/a2r2-work/cp-5.0.0.txt
# 编译与运行（Java 21.0.10）
javac -cp "$(cat /tmp/a2r2-work/cp-5.0.0.txt)" -d /tmp/a2r2-work/classes /tmp/a2r2-scripts/SparkProbe.java
java --add-opens=java.base/java.lang=ALL-UNNAMED ... \
  -cp "/tmp/a2r2-work/classes:$(cat /tmp/a2r2-work/cp-5.0.0.txt)" SparkProbe /tmp/a2r2-work/spark-snap-work
```

输出：

```
spark.version=5.0.0-SNAPSHOT ansi=true java=21.0.10
version=0.1 definition=ACCEPTED rows=[[a,0], [b,1]]
version=1.1 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 1.1. Supported YAML versions: 0.1 SQLSTATE: 42K0L
version=0.2 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 0.2. Supported YAML versions: 0.1 SQLSTATE: 42K0L
version=1.0 definition=REJECTED condition=INVALID_METRIC_VIEW_YAML message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Invalid YAML version: 1.0. Supported YAML versions: 0.1 SQLSTATE: 42K0L
```

解析到的 `spark-catalyst_2.13` 是 `5.0.0-20261221.012744-111.jar`（仓库元数据 `lastUpdated=20261221012744`）。用时 17.6 秒。

**A6. 实测：Spark 开源 0.1 实际接受的键比 Databricks 文档描述的少。**

同一套快照 jar 上的第二个探针，把 Databricks 文档里出现的键逐个放进 `version: 0.1` 的定义：

```
spark.version=5.0.0-SNAPSHOT
variant=[baseline] ACCEPTED rows=[[a,0], [b,1]]
variant=[top-level comment] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "comment" (class org.apache.spark.sql.metricview.serde.MetricViewV01), not marked as ignorable (5 known properties: "version", "source", "dimensions", "filter", "measures")
variant=[fields instead of dimensions] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "fields" (class org.apache.spark.sql.metricview.serde.MetricViewV01), not marked as ignorable (5 known properties: "version", "source", "dimensions", "filter", "measures")
variant=[measure display_name] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "display_name" (class org.apache.spark.sql.metricview.serde.ColumnV01), not marked as ignorable (2 known properties: "name", "expr")
variant=[measure comment] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "comment" (class org.apache.spark.sql.metricview.serde.ColumnV01), not marked as ignorable (2 known properties: "name", "expr")
variant=[joins] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "joins" (class org.apache.spark.sql.metricview.serde.MetricViewV01), not marked as ignorable (5 known properties: "version", "source", "dimensions", "filter", "measures")
variant=[parameters] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "parameters" (class org.apache.spark.sql.metricview.serde.MetricViewV01), not marked as ignorable (5 known properties: "version", "source", "dimensions", "filter", "measures")
variant=[measure window] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "window" (class org.apache.spark.sql.metricview.serde.ColumnV01), not marked as ignorable (2 known properties: "name", "expr")
variant=[materialization] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "materialization" (class org.apache.spark.sql.metricview.serde.MetricViewV01), not marked as ignorable (5 known properties: "version", "source", "dimensions", "filter", "measures")
variant=[measure partition] REJECTED message=[INVALID_METRIC_VIEW_YAML] Failed to parse metric view YAML: Failed to parse YAML: Unrecognized field "partition" (class org.apache.spark.sql.metricview.serde.ColumnV01), not marked as ignorable (2 known properties: "name", "expr")
variant=[filter] ACCEPTED rows=[[a,7], [b,1]]
```

也就是说，Spark 开源 0.1 的参考只覆盖 `version`、`source`、`filter`、`dimensions`、`measures`；`joins`、`window`、`parameters`、`materialization`、`partition`、`fields`、`comment`、`display_name` 在定义阶段就被拒绝。

### B. Databricks 托管版文档：1.1 与 0.1

来源：Metric view feature availability（<https://learn.microsoft.com/en-us/azure/databricks/uc-semantics/metric-views/feature-availability>，页面 `updated_at` 2026-12-08）与 Metric view YAML syntax reference（<https://learn.microsoft.com/en-us/azure/databricks/uc-semantics/metric-views/yaml-reference>，页面 `updated_at` 2026-12-08）。

原文引用：

> Metric views were introduced in Databricks Runtime 16.4.

> ### Version 1.1
> Adds support for agent metadata (display names, formatting, synonyms) and the optional `comment` field for metric views, fields (also called dimensions), and measures. See Agent metadata in metric views.
> Also adds the following fields and modifiers (require Databricks Runtime 18.1 or above):
> - The `cardinality` field on joins, including the `one_to_many` value.
> - The `offset` field on window specifications.
> - The `inclusive` and `exclusive` modifiers on `trailing` and `leading` range values.
> - Unitless numeric `offset` and `range` on a consecutive integer index column (requires Databricks Runtime 19 or above).

> ### Version 0.1
> Initial release of the metric view YAML specification.

特性与最低 DBR（同一页表格，只列与 1.1 相关的行）：

| DBR | 特性（原文） |
|---|---|
| 17.3 | Agent metadata: comments, synonyms, formatting, display names (YAML specification 1.1) |
| 18.1 | One-to-many joins (YAML specification 1.1)；Window measure `offset` modifier (YAML specification 1.1)；`inclusive` and `exclusive` modifiers on `trailing` and `leading` window ranges (YAML specification 1.1)；Join optimization with `rely.at_most_one_match` |
| 18.2 | Parameters；Wildcard expressions for fields and measures (YAML specification 1.1) |
| 18 LTS | Materialization refresh policy (YAML specification 1.1) |
| 19 | Numeric `offset` and `range` on a consecutive integer index column (YAML specification 1.1)；Derived column names；Finer and coarser level of detail measures |

YAML 参考页里其他与语义有关的原文：

> `fields` and `dimensions` are equivalent keywords in a metric view definition. `fields` is the preferred term and is used throughout this documentation. ... Existing metric views that use `dimensions` continue to work, and both keywords are accepted on new or updated definitions.

> String-like metric view fields are always `STRING`, even when the source column is `CHAR` or `VARCHAR`. Because `CHAR(n)` space-padding is lost, comparisons can return different results.

> Wildcards require Databricks Runtime 18.2 and above with YAML specification 1.1.

> One-to-many joins require Databricks Runtime 18.1 or above and YAML specification version 1.1.

> Set `at_most_one_match: true` only when the join is many-to-one. This relationship is not validated at runtime. If multiple rows in the joined table match a single source row, measures (such as `SUM` and `COUNT`) return incorrect results.

文档没有说的：1.1 与 0.1 在共有结构上的语义是否完全一致；开源 Spark 与 1.1 的关系；`parameters` 是否只属于 1.1（表格里它没有 1.1 标记，但示例用 `version: 1.1`）。

### C. Unity Catalog 开源版

`docs/usage/metric-views.md`（<https://github.com/unitycatalog/unitycatalog/blob/main/docs/usage/metric-views.md>，仓库 `main` 2026-12-19）：

> Metric views require **Apache Spark 4.2 or later** (the `CREATE VIEW ... WITH METRICS` SQL DDL was introduced in Spark 4.2) and the Unity Catalog Spark connector that matches your Spark version (**Unity Catalog 0.6.0 or later** for Spark 4.2.x, **0.8.0 or later** for Spark 4.3.x).

文档中的创建示例写的是 `version: "0.1"`，`filter`、`dimensions`、`measures` 三个键与 Spark 开源 0.1 一致。Unity Catalog 最新发布是 v0.8.0（2026-12-10）。UC 服务端保存 YAML 文本，解析与执行由 Spark 完成，所以它不能为 1.1 提供独立于 Spark 的参考。

### D. Apache Ossie：状态、规范版本与实测

**D1. 仓库状态。**

- `apache/ossie`（<https://github.com/apache/ossie>）：incubating，Apache-2.0，默认分支 `main`（访问时 HEAD `ed7f5afd32420e8f23e8bc9f7bab92fa6a9e0af8`，2026-12-20）。没有任何 GitHub Release，唯一的 tag 是 `osi-0.1.1-rc1`。
- README 原文："Apache Ossie provides a single JSON- and YAML-based specification that any tool can read and write"；"Apache Ossie was formerly known as **Open Semantic Interchange (OSI)**."
- 目录：`core-spec/`（规范与 schema）、`python/`（Pydantic 模型）、`validation/`、`compliance/`（合规用例）、`ost/`（SQL 测试运行器）、`ontology/`、`rest/`、`examples/`。
- PyPI 上没有 `apache-ossie` 或 `apache-ossie-ost`（<https://pypi.org/pypi/apache-ossie/json> 返回 404），只能从源码安装。
- `ROADMAP.md` 的 Future Efforts 一节仍然写着："### Semantic Query Language & Reference Engine — **Goal:** Define a standard query interface for interacting with Ossie models and provide a canonical implementation for interpreting and executing them."，交付物包括 "Reference compiler from Ossie → SQL"。

**D2. 规范版本与破坏性变更。**

`docs/spec_changes.md`（<https://github.com/apache/ossie/blob/main/docs/spec_changes.md>）：

> The current development version is **`0.3.0.dev0`, which is unreleased and mutable**.

> There will be no `0.2.0` release.

| 日期 | 变更（原文摘录） |
|---|---|
| 2026-11-09 | #691 "Move the in-development version to `0.3.0.dev0`." — "Version constants in the current schemas reject `0.2.0.dev0`" |
| 2026-12-01 | #817 "`expression.dialects` is renamed to `nonportable_dialects`." — "the old name is not accepted and there is no alias." |
| 2026-12-09 | #868 `nonportable_dialects` 里的可移植方言条目不再可移植（原文："Such documents still validate, but the entry is no longer a portable form"） |

`core-spec/relational_semantics.md` 开头："**Specification (draft)**"；"Status: Draft for the Ossie Semantics Working Group. Target: Apache Ossie (Open Semantic Interchange) semantic-model spec version `0.3.0.dev0`."

同一文件第 10.3 节："Ossie's model-scoped metrics (the model-root `metrics`) have no declared home relation and are not exposed as measure columns by this interface."——Gravitino 导出的模型级 `metrics` 只能走宽表接口（Layer 3）。

**D3. 可执行参考：`ost` 与 view expander。**

- issue #502 "View expander"（2026-10-02 提出，2026-11-21 关闭），合入提交 `448612ea` "feat(ost): add a view expander, and make ost scripts the query compliance cases (#502) (#769)"。
- `ost/src/ossie_ost/expander.py` 开头："The view expander translates such a query into an equivalent query over the underlying tables (apache/ossie#502)."
- `ost/docs/ost.md`：`connect(name)`、"Each command is run against an in-memory DuckDB database."；可用命令包括 `modelFile`、`modelInline`、`executeExpand`、`lower`、`executeLower`、`executeJson`、`query`。
- `compliance/query/README.md`："A case passes when an implementation loads the data and the model, runs the case's query, and returns a result equal to the case's expected result"；"The expansion is not normative: another implementation can evaluate the query in any way that gives the same result."

实测命令与输出（克隆到 `/tmp/a2r2-dl-ossie`，虚拟环境在 `/tmp/a2r2-venv-ost`，都在仓库外）：

```bash
git clone --depth 1 https://github.com/apache/ossie /tmp/a2r2-dl-ossie
uv venv /tmp/a2r2-venv-ost --python python3.12
uv pip install --python /tmp/a2r2-venv-ost/bin/python /tmp/a2r2-dl-ossie/python /tmp/a2r2-dl-ossie/ost
# 安装的包：apache-ossie 0.3.0.dev0、apache-ossie-ost 0.3.0.dev0、duckdb 2.0.1、sqlglot 30.41.0、pydantic 2.14.4、pytz 2026.6、PyYAML 6.0.5
/tmp/a2r2-venv-ost/bin/ost -v -d /tmp/a2r2-dl-ossie/compliance --output-dir /tmp/a2r2-work/ost-out /tmp/a2r2-dl-ossie/compliance/query
/tmp/a2r2-venv-ost/bin/ost -v -d /tmp/a2r2-dl-ossie/compliance --output-dir /tmp/a2r2-work/ost-out /tmp/a2r2-dl-ossie/compliance/wide_table
```

```
ost: 51 scripts, 51 passed, 0 failed     # query，用时 4.6 秒
ost: 63 scripts, 63 passed, 0 failed     # wide_table，用时 4.6 秒
```

**D4. 实测：自建表与内联模型可执行，结果是 DuckDB 语义。**

用 `connect("empty")` 加 `query(CREATE TABLE ...)` 载入与 `validation/interop/cases.json` 同形的 6 行数据，再用 `modelInline` 定义一个 `0.3.0.dev0` 模型（数据集级 `metrics`），脚本通过（`ost: 1 script, 1 passed, 0 failed`）。三个查询的输出（下面两个探针脚本的期望输出都先用 `--update` 由 `ost` 自己生成，再用不带 `--update` 的运行确认通过；数值经人工核对与输入一致）：

```
executeExpand(SELECT grp, AGG(sum_qty) AS sum_qty, AGG(sum_amount) AS sum_amount, AGG(distinct_opt) AS distinct_opt FROM mv.facts GROUP BY grp ORDER BY grp);
> {_| SELECT grp, SUM(qty) AS sum_qty, SUM(amount) AS sum_amount, COUNT(DISTINCT opt) AS distinct_opt FROM facts GROUP BY grp ORDER BY grp |_} : string
| a   |       1 |      15.40 |            1 |
| b   |       1 |       0.25 |            2 |
| c   |       2 |      -0.25 |            0 |

executeExpand(SELECT grp, AGG(ratio) AS ratio FROM mv.facts GROUP BY grp ORDER BY grp);      -- ratio = SUM(qty) / SUM(den)
| a   | 0.14285714285714285 |
| b   |                 inf |
| c   |  0.6666666666666666 |

executeExpand(SELECT grp, AGG(avg_qty) AS avg_qty FROM mv.facts GROUP BY grp ORDER BY grp);  -- avg_qty = AVG(qty)
| a   | 0.3333333333333333 |
| b   |                0.5 |
| c   |                2.0 |
```

对照：同一组数据在 Spark 4.3.0（ANSI 开启）上，`SUM(qty)/SUM(den)` 走 Decimal 规则，除零抛 `DIVIDE_BY_ZERO`（见 `validation/interop/spark-4.3.0.json` 的 `ratio_int64`、`ratio_int64_zero`）。所以 Ossie 参考给出的除法与 AVG 语义与项目现有的 `division.operator`、`aggregate.avg` 规则不同。探针过程中还观察到两点：`at` 在 DuckDB 里是保留字，列名要改；字段类型枚举是 `String/Integer/Decimal/Float/Boolean/Date/Time/DateTime/DateTimeTz/Opaque`，没有 `Timestamp`。

**D5. 实测：Gravitino 2.0.0 导出的文档必须改写，改写后可在宽表接口上执行。**

直接加载仓库里的 Gravitino 夹具（`crates/metric-interop/tests/fixtures/gravitino/` 下的 `order_metrics.ossie.yaml`、`order_metrics.ossie.json`、`sales_model.ossie.json`、`sales_model.ossie.yaml`），当前 SDK 全部拒绝：

```
REJECTED ValidationError
11 validation errors for OssieSemanticModel
version
  Input should be '0.3.0.dev0' [type=literal_error, input_value='0.2.0.dev0', input_type=str]
datasets.0.fields.0.expression.dialects
  Extra inputs are not permitted [type=extra_forbidden, input_value=[{'dialect': 'ANSI_SQL', 'expression': 'status'}], input_type=list]
```

做机械改写（`version` 改为 `0.3.0.dev0`；每个 `expression.dialects` 里的 `ANSI_SQL` 条目提升为 `expression.sql`，其余改名为 `nonportable_dialects`；`custom_extensions` 改名为 `nonportable_extensions` 且 `data` 改为对象）后，SDK 接受（`ACCEPTED version=0.3.0.dev0 datasets=1`，4 个模型级指标）。在 `ost` 上用宽表接口执行：

```
executeLower("order_metrics", {"metrics": ["total_revenue", "buyers", "completed_revenue", "average_order"]});
> {|-- Measures that the lowering adds (Section 5.2):
-- orders.c1 is SUM(order_amount)
-- orders.c2 is COUNT(DISTINCT customer_id)
-- orders.c3 is SUM(CASE WHEN status = 'completed' THEN order_amount END)
-- orders.c4 is SUM(order_amount)
-- orders.c5 is COUNT(order_id)
SELECT
  AGG(orders.c1) AS total_revenue,
  AGG(orders.c2) AS buyers,
  AGG(orders.c3) AS completed_revenue,
  AGG(orders.c4) / AGG(orders.c5) AS average_order
FROM order_metrics.orders
|} : string
| total_revenue | buyers | completed_revenue | average_order |
|         15.30 |      3 |             15.30 |          3.06 |

executeExpand(SELECT AGG(total_revenue) AS total_revenue FROM order_metrics.orders);
> error: cannot evaluate AGG(total_revenue)
```

最后一条印证了 D2：模型级指标在关系接口上不是度量列。脚本整体通过（`ost: 1 script, 1 passed, 0 failed`）。注意 `ost` 的 `-d` 目录要用真实路径（macOS 上 `/tmp` 是符号链接，传 `/tmp/...` 会报 "not under the -d directory"）。

**D6. Gravitino 2.0.0 自身。**

- 最新发布 v2.0.0（2026-12-07）。`api/src/main/java/org/apache/gravitino/semantic/OssieVersion.java`：`public static final String DEFAULT_VERSION = "0.2.0.dev0";`；`Expression` 的字段是 `dialects`。
- `docs/semantic-models.md`："Gravitino manages the definitions. Query compilation, execution, materialization, and publishing engine-specific semantic objects are responsibilities of the applications that consume them."；"Gravitino validates the definition's structure but does not parse or execute the expression text."
- 同一发布里捆绑的 `common/src/main/resources/ossie/core-spec/ossie-schema.json` 的 `version` 常量却是 `0.3.0.dev0`（2026-11-25 的提交 `4019c724` 引入）。导出版本与捆绑 schema 的版本不一致，含义未确认。

## 成本估算

**1.1 的参考（开源侧）：目前没有可取得的。**

| 路径 | 需要什么 | 单机可行性 | 耗时/费用 |
|---|---|---|---|
| Apache Spark 4.3.0（本机已有镜像） | 无 | 可行 | 探针 20 秒；只接受 0.1 |
| Spark master 快照 jar | Maven、Java 21；约 440 MB 依赖 | 可行 | 下载约 9 分钟、运行 18 秒；实测只接受 0.1 |
| 从源码构建 Spark master | 源码、构建工具链 | 可行但无意义 | 未测；产物与快照 jar 同源，同样只接受 0.1 |
| 等 Spark 支持 1.1 | 等待 | — | JIRA 无对应议题，无法估计 |
| Databricks 托管版 | 账号、工作区、DBR 17.3+（部分特性 18.1/18.2/19+）或 SQL warehouse | 不可行 | 需独立授权；费用未查 |

现有 `validation/interop/` 的 87 个 0.1 用例在 1.1 上的复用性：脚本层面只需把 `version` 改成 `1.1` 并补 1.1 特有键的用例，`run_spark.py` 的结构可沿用；但没有任何引擎可以跑它们，所以这部分成本现在无法兑现。

**Ossie 的参考（`ost`）：单机可行，已实测。**

| 步骤 | 实测 |
|---|---|
| 浅克隆 `apache/ossie` | 4.6 MB |
| 虚拟环境与安装 | 74 MB，11 个包，约 5 秒 |
| 跑完 `compliance/query`（51 个）与 `compliance/wide_table`（63 个） | 各约 5 秒 |
| 自建表探针、 Gravitino 形状探针 | 各 1 秒以内 |

接成项目差分参考还需要（估算，非实测，量级 2—4 人日）：把 `cases.json` 一类的表与定义生成成 `.ost` 脚本（DDL 载入 + `modelInline`/`modelFile` + `executeLower`/`executeExpand`）；结果归一化（列类型、排序、错误条件）；按 DuckDB 语义重定"已验证写法"集合与规则（例如除法、AVG）；固定 `apache/ossie` 的提交（`main` 可变、无发布）。`crates/metric-interop/tests/fixtures/ossie/` 的 21 个夹具多数是结构性与负向样本（未知键、版本不符、重复指标等），可直接执行的正向样本只有少数几个；Gravitino 形状的文档要先做 D5 那样的改写。

## 替代路径与风险

| 路径 | 做法 | 语义风险 |
|---|---|---|
| A. 维持现状（文档识别 + 人工复核） | 1.1 保持 `unverified`，不给草稿 | 1.1 特有键（`cardinality`、`offset`、`inclusive`/`exclusive`、`refresh_policy`、通配符、派生列名、LOD）的实际行为没有任何执行依据；文档只说 1.1 "adds"，共有结构是否逐字相同也未证实。风险是"把文档当实现"。 |
| B. 版本改写近似 | 对只含 `version`、`source`、`filter`、`dimensions`、`measures` 的 1.1 定义，改写成 0.1 在 Spark 上跑差分 | 依据的是"Databricks 1.1 与 Spark 开源 0.1 对这五个键的语义相同"这一未经验证的假设；改写改变了输入；文档里"字符串字段恒为 STRING"之类的说明暗示托管版与开源实现可能不同。只能作为表达式层面的辅助证据，`basis` 必须写明是改写，不能给 `equivalent`。含其他键的 1.1 定义不适用。 |
| C. 监测 Spark | 定期看 `MetricViewFactory.scala` 的 `versionHandlers`；出现 1.1 后按 A5 的方式用快照 jar 复测 | 无语义风险；成本是每次几分钟。JIRA 没有议题，时间表未知。 |
| D. Databricks 托管版 | 有授权时，用 DBR 17.3+ 的集群或 SQL warehouse 跑 1.1 | 需要外部账号与写操作授权；1.1 各特性分散在 17.3—19 多个 DBR 版本，用例必须钉住 DBR 版本；这是最接近"真参考"的路径，但本次没有条件实测。 |
| E. 自行实现 1.1 解析 | 在本地按文档实现 1.1 的键 | 不是参考，没有差分价值；只会把文档假设固化进代码。 |

对 Ossie 的补充路径：把 `ost` 当作可执行参考是现在唯一能落地的差分路径，风险是 (1) 执行语义是 DuckDB 而非 Spark，与现有 0.1 规则不一致，需要单独的规则集与 `basis`；(2) 规范与运行器都未发布（`0.3.0.dev0` 可变），必须钉提交；(3) Gravitino 文档要改写才能执行，改写时"选 `ANSI_SQL` 提升为 `sql`"本身就是一次翻译决策；(4) 关系接口不暴露模型级指标，Gravitino 形状只能走宽表接口。

## 未确认事项

- Databricks 托管版上 1.1 的实际行为没有实测（没有账号与授权）；本文的 1.1 语义全部来自公开文档。
- Spark 何时支持 1.1：没有议题、没有 PR，无法给时间表。
- Databricks 文档没有说明 1.1 与 0.1 在共有结构上语义是否完全相同，也没有说明 `parameters` 是否只属于 1.1。
- Spark 开源 0.1 的键集合只有五个（实测），而 `docs/semantic-interop.md` 的规则表把 `joins`、`window`、`parameters`、`materialization` 列为"该版本有定义的键"（`unity.joins` 等）。Databricks 文档确实描述了这些特性，但未确认 Databricks 的 `0.1` 是否接受它们。已提交的 `cases.json` 里没有这类 0.1 用例，所以与现有参考结果不冲突；建议 062 复核这条分类。
- Spark 4.5.0 起 0.1 的行为变化（SPARK-60206、SPARK-60177）没有实测；下次刷新 0.1 参考结果时需要重跑并重新对照。
- `apache/ossie` 的 `main` 在访问后仍会变化；`ost` 是否被社区视为"参考实现"没有找到明确说法（ROADMAP 仍把 Reference Engine 列为未来工作）。
- `ost` 的 DuckDB 语义只测了除法、AVG、COUNT(DISTINCT)、Decimal 求和与分组；会话时区、Decimal 标度推算、NULL 排序在其他配置下的行为没有系统测量。
- Gravitino 2.0.0 导出默认版本（`0.2.0.dev0`）与其捆绑 schema 的版本常量（`0.3.0.dev0`）不一致的原因未确认。
- Unity Catalog 开源服务端是否有独立于 Spark 的 metric view 校验：按关键词搜索没有找到相关 Java 代码，未做穷尽确认。

## 清理

本次在仓库外新建的目录（`/tmp/a2r2-dl-src`、`/tmp/a2r2-dl-ossie`、`/tmp/a2r2-scripts`、`/tmp/a2r2-work`、`/tmp/a2r2-m2`、`/tmp/a2r2-venv-ost`）在调研结束后已删除。没有拉取新的 Docker 镜像（只用了本机已有的 `apache/spark:4.3.0-scala2.13-java21-python3-ubuntu`），没有删除任何镜像。仓库内没有安装任何东西；Maven 本地仓库指向了临时目录。
