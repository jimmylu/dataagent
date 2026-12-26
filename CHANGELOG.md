# 变更记录

本文件记录 `main` 上已合并、用户可见的变更，按发布版本分段，最新版本在最前。切片编号对应 `specs/<编号>/`，每条的日期是它合并到 `main` 的日期。`[0.1.0]` 段按 `main` 的提交历史和各切片规格补写；之后的变更在合并时追加到对应版本段。

## [0.2.0] - 2026-12-22

### 2026-12-22

- **040 H4004 受管路径超限返回 413 `RESOURCE_LIMIT`**：受管查询的读取器行数或字节超限、查询成功响应体超过 256 KiB 时返回 413，CLI 按 4xx 退出 2；原先返回 502 `BACKEND_FAILED`、退出 1。独立查询路径不变，仍是 502 `ROW_LIMIT` / `BYTE_LIMIT`、CLI 退出 1。
- **062 互操作规则文案**：`unity.joins` 与 `ossie.relationships` 两条规则的理由改为与代码一致（1.1 的 joins 没有自动映射，草稿是 0.1 的单一 source 结构；数据集间关系在草稿的单一 source 里没有对应位置）。判定、条目种类和草稿不变。同批落地的决策记录：058—063 的范围类决策按推荐批准、规格状态转 `implemented`（057 仍为 `draft`），ADR-001—005 转为已接受。
- **四个可选 SQL 纳入服务包**：`namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 随服务包交付为 `sql/<名称>.sql`，由库所有者按需安装；独立部署要用业务命名空间、统一目录发现和外部目录同步不再需要源码。`docs/operations.md` 的安装路径改为包内 `sql/`。
- **第三方许可清单与 `license` 字段**：根 `Cargo.toml` 增加 `license = "Apache-2.0"`，11 个成员 crate 继承；新增 `THIRD_PARTY_LICENSES.md`（344 个包、156 段许可全文），与 `LICENSE` 一起随服务包、客户端包和镜像分发，镜像内位于 `/usr/share/licenses/metric/`。镜像构建上下文改为仓库根目录（`docker build … -f deploy/Dockerfile .`）。
- **审查闸门与书面风险例外**：`dependency-security` 的审查命令从 `cargo audit --file Cargo.lock --deny warnings` 改为 `--deny unsound`：3 项传递依赖停维（chrono、chrono-tz、humantime）的警告仍逐条打印但不导致失败，不健全（unsound）警告仍导致失败。例外范围、补偿控制与复审时点见 `docs/decisions/006-unmaintained-dependency-exception.md`；DataFusion 56 升级排为发布后独立切片。
- **修复 `--client-only` 客户端包打包失败**：`python3 scripts/package_service.py --client-only` 自 `v0.1.0`（`e43e3bc`）起因 `BUILD.json` 的 `programs` 要求 `metric-server` 而抛出 `KeyError`、退出码 1，客户端包无法生成；现在 `programs` 只列实际构建出的程序。服务包的 `BUILD.json` 不变。

## [0.1.0] - 2026-12-19

### 2026-12-19

- **062 语义互操作评估**：新增 `POST /v1/interop/assess`、`metric assess` 和 SDK `Client::assess`，按规则目录判断 Unity Catalog Metric View（0.1、1.1）与 Ossie 定义能否等价搬进本地模型，返回判定、差异条目和草稿。只读，不导入、不发布。规则与差分资产见 `docs/semantic-interop.md`。
- **063 目录验收**：新增 `crates/metric-cli/tests/catalog/acceptance/` 下的验收用例，覆盖独立部署升级恢复、目录规模、故障隔离、审计与运行观测和端到端正确性；需要外部环境的用例默认忽略。服务包新增格式 5 升级工具 `bin/catalog_upgrade`。

### 2026-12-18

- **058 表结构演化**：新增 `metric catalog dependents`，对照两个表版本列出列差异、固定旧版本的模型与发布及影响判定。
- **059 外部目录适配接口与同步引擎**：目录层新增只读 `CatalogProvider` 接口、同步引擎、可选附加表和 `managed.sync` 授权。
- **060 Gravitino 只读接入**：新增 `METRIC_PROVIDERS_CONFIG`；`metric catalog sync` 与 `metric catalog external` 只读同步并查看 Metalake 中 `jdbc-doris` 目录的表描述。
- **061 Unity Catalog 只读接入**：同一入口同步一个元存储中的表、视图与 Metric View 描述，按远端 `table_id` 识别对象。

### 2026-12-17

- **047b 动态执行许可**：受管临时 SQL 可按账号配置 `managed.dynamic_sql`，在当前发布的单表模型中组合维度、度量、过滤、排序和行数限制。
- **052 统一目录领域模型**：目录领域统一资产身份、版本和名称解析。
- **053 PostgreSQL 统一资产注册**：新增格式 5 注册表和格式 4 到格式 5 的离线升级工具，支持 `--check` 与 `--apply`。
- **054 Doris 元数据注册**：`metric catalog register` 只读采集受信 Doris 表的结构并记录版本。
- **055 统一目录发现**：按对象授权的 `SHOW CATALOGS`、`SHOW SCHEMAS`、`SHOW OBJECTS`、`SHOW TABLES`、`SHOW METRIC VIEWS` 和 `DESCRIBE`。
- **056 会话命名空间与限定名查询**：`USE CATALOG` 与 `USE SCHEMA`；`FROM` 支持短名、`schema.model` 和 `catalog.schema.model`；新增 `POST /v2/assets/sql/{id}`；模型来源可固定表 UUID 和版本。
- **057 动态来源绑定**：已登记的表可按独立许可 `bigint_v1` 参与受管执行。

### 2026-12-16

- **047 受管服务镜像与 Docker Compose**：提供 Linux amd64 非 root 服务镜像构建文件、单服务 Compose 和独立 CLI 包。
- **047a 交互式语义 SQL 控制台**：`metric` 进入控制台，支持 `\d`、`\d+`、`\run`、`\status`、`\edit`、`\?` 和 `\q`；`metric -c` 与 `metric -f` 执行单条 SQL；临时 SQL 需 `managed.sql` 授权。

### 2026-12-15

- **032 同比与环比**：`PREVIOUS_PERIOD`、`YEAR_AGO`、`POP_GROWTH`、`YOY_GROWTH`。
- **033 月初至今与年初至今**：`MTD`、`YTD`。
- **034 滚动窗口**：`ROLLING_7D`、`ROLLING_30D`。
- **035 排名与 Top N**：`RANK()`、`DENSE_RANK()` 和 `QUALIFY`。
- **035a 高级分析编译架构重构**：分离查询模式绑定与逻辑规划，统一业务日范围和滚动偏移。
- **036 固定粒度与占比**：`FIXED`、`SHARE`。
- **037 半可加指标**：`CLOSING_SUM`。
- **037a—037f**：高级分析回归、独立模型校验、显式执行许可、规划与血缘、查询生命周期和编译基线。
- **038 模型目录**：`metric-server --enable-catalog` 与 `metric model create`、`save`、`show`、`list`，在 PostgreSQL 中保存不可变版本。
- **039 血缘与变更检查**：`metric model lineage`、`metric model check`。
- **040 发布、回滚与固定版本查询**：`--enable-managed` 与 `metric model publish`、`rollback`、`history`、`query`。
- **041 权限、审计与服务治理**：配额、任务状态、取消、撤销、脱敏审计和人工核查；`metric model status`、`cancel`、`revoke`、`recover` 与 `metric audit list`。
- **042 目录 DDL 与资产退役**：`metric ddl` 与 `POST /v1/assets/ddl`；受管库升级到格式 4。
- **043 Doris 独立服务交付验收**：完成本机功能验收，生产环境未放行。
- **044 服务端与 HTTP 客户端拆分**：拆出 `metric-server`、`metric` 和 Rust SDK `metric-client`。
- **045 数据库网络连接**：`--allow-private-databases` 与密码文件变量 `METRIC_CATALOG_PASSWORD_FILE`、`METRIC_DORIS_PASSWORD_FILE`。
- **046 远程 API**：`--mtls` 启用双向 TLS 1.3，所有路由要求客户端证书。

### 2026-12-14

- **011 多聚合组合度量**：按查询粒度聚合后计算利润、价差和加权单价。
- **012 后端能力判断**：`CompiledQuery::assess_backend`。
- **013 生成 Doris SQL**：`CompiledQuery::emit_doris`，返回参数化 SELECT、类型化参数和输出 schema。
- **014 Doris 执行差分**：本机 Doris 与 DataFusion 的差分测试。
- **015 Decimal 行级加减乘**：维度与聚合参数支持 Decimal 加、减、乘。
- **016 聚合后 Decimal 比例**：Decimal 分母的比例计算。
- **017 聚合后常量与标量表达式**：聚合后的 `ROUND`、`COALESCE` 和搜索式 `CASE`。
- **018 同模型派生度量**：度量可引用同模型的其他度量，支持前向引用，拒绝环。
- **019 HAVING 度量过滤**：`HAVING` 按基础及派生度量过滤。
- **020 业务模型综合验收**：电商与广告共 17 个指标的 DataFusion 与 Doris 对照。
- **021 来源子查询**：`FROM` 和 `JOIN` 可引用带别名的 SELECT。
- **022 来源 CTE**：来源顶层支持非递归 `WITH`。
- **023 来源 UNION**：来源顶层支持合并两个 SELECT。
- **024 时间类型与时区**：`date` 与 UTC 微秒 `timestamp`，可按地区时区取日期。
- **025 时间分桶**：`DATE_TRUNC` 按日、周、月、季度和年取起点。
- **026 时间过滤**：日期、时间点与带偏移时间点的比较。
- **027 Doris 只读执行**：参数绑定、完整结果校验、超时与预算。
- **028 Doris 数据源绑定与执行许可**：`BoundReader` 只执行已验证的固定计划。
- **029 Doris 查询 CLI**：`metric query --source local`。
- **030 Doris 查询 API**：`POST /v1/query/local/{id}` 提交，`DELETE` 取消。
- **031 Doris 业务端到端验收**：订单、广告与两张时间表的固定计划通过 CLI 和 HTTP 验证。

### 2026-12-13

- **002 SQL 来源**：来源可以是受限的单表 SELECT，支持投影、别名、`WHERE` 和一次等值 JOIN。
- **003 计算维度**：维度支持搜索式 `CASE`。
- **004 标量函数维度**：`UPPER`、`LOWER`、`COALESCE`。
- **005 整数算术维度**：int64 加、减、乘、除、取余和正负号。
- **006 聚合参数表达式**：聚合前逐行计算。
- **007 类型化聚合**：`MIN`、`MAX`。
- **008 纯维度查询**：查询可省略 `MEASURE`，只按公开维度分组。
- **009 固定精度 Decimal**：`decimal(p,s)` 的过滤、分组、排序、求和、极值和计数。
- **010 AVG 平均值**：int64 与 Decimal 的定点平均值。

### 2026-12-12

- **000 工程 harness**：规格驱动开发骨架、门禁脚本和 CI。
- **001 首个语义编译切片**：`POST /v1/compile` 与 `metric compile`，输出结果列合同和逻辑计划。
