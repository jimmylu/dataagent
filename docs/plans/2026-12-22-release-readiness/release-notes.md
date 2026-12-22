# metric_view v0.2.0（发布说明）

> 状态：已发布（2026-12-22）。标签 `v0.2.0` 指向 `4da34ee`，GitHub Release 已建并上传 6 个资产（<https://github.com/jimmylu/metric_view/releases/tag/v0.2.0>）。镜像没有推注册表。执行记录见 [release-process.md](release-process.md) 与 [evidence.md](evidence.md)。

## 这是什么

Metric View 是 Rust 实现的语义层后端。它接收 Spark metric view 0.1 结构的 YAML 定义、请求内的表结构和 PostgreSQL 风格的消费查询，编译成类型化逻辑计划，通过 HTTP API 和命令行客户端 `metric` 提供服务。唯一执行引擎是 Doris。

交付范围是可信本机或受控网络中的独立后端服务，按内部使用发布。**生产验收尚未放行**，详见"已知限制"。

## 本次变化（相对 v0.1.0）

- **受管路径超限返回 413 `RESOURCE_LIMIT`（040 H4004）。** 受管查询的读取器行数或字节超限、查询成功响应体超过 256 KiB 时返回 413，CLI 按 4xx 退出 2；原先返回 502 `BACKEND_FAILED`、退出 1。连接、会话和结果校验等真正的后端失败仍返回 502。独立查询路径不变。
- **互操作规则文案（062）。** `unity.joins` 与 `ossie.relationships` 两条规则的理由改为与代码一致（1.1 的 joins 没有自动映射，草稿是 0.1 的单一 source 结构；数据集间关系在草稿的单一 source 里没有对应位置）。判定、条目种类和草稿不变。
- **四个可选 SQL 纳入服务包。** `sql/namespaces.sql`、`sql/discovery.sql`、`sql/external.sql`、`sql/external-cleanup.sql` 随服务包交付，由库所有者按需安装；`docs/operations.md` 的安装路径改为包内 `sql/`。独立部署要用业务命名空间、统一目录发现和外部目录同步不再需要源码。
- **第三方许可清单与 `license` 字段。** 根 `Cargo.toml` 增加 `license = "Apache-2.0"`，11 个成员 crate 继承；`THIRD_PARTY_LICENSES.md`（344 个包、156 段许可全文）与 `LICENSE` 一起随服务包、客户端包和镜像分发。镜像构建上下文改为仓库根目录，旧的构建命令不再可用（见"平台与镜像"）。
- **审查闸门与书面风险例外。** `dependency-security` 的审查命令改为 `cargo audit --file Cargo.lock --deny unsound`；3 项停维依赖的警告仍逐条可见但不导致失败。例外范围、补偿控制与复审时点见 `docs/decisions/006-unmaintained-dependency-exception.md`。
- **版本号。** `0.1.0` → `0.2.0`（根 `Cargo.toml` 与 `Cargo.lock` 里 11 个工作区成员）。目录格式、绑定、其余 API 与 CLI 合同、SQL 语义和第三方依赖版本不变。

`v0.1.0` 是 2026-12-19 的内部标签（提交 `e43e3bc`），没有 GitHub Release，本次不补建。本说明是第一份发布说明。

## 特性

- **零扫描语义编译。** 返回结果列的名称、类型、可空性和逻辑计划调试文本，不连接数据库。入口是 `POST /v1/compile` 和 `metric compile`。
- **模型定义。** 来源可以是表名或受限 SELECT（子查询、CTE、UNION、一次等值 JOIN）；支持计算维度、定点 Decimal、派生度量、`HAVING`、时间类型与时区、日历分桶和时间过滤。
- **高级分析。** 同比与环比、月初至今与年初至今、滚动窗口、排名与 Top N、固定粒度与占比、期末库存。
- **Doris 执行许可。** 内置固定计划，每次执行重新核对构建、会话、表结构和明细保真声明。受管临时 SQL 可按账号开启动态执行许可。计划数量是 11 个模型、52 个计划（`README.md:14`；本次没有复核）。
- **模型目录。** 不可变版本、血缘与变更检查、发布与回滚、撤销、查询状态与取消、脱敏审计、受限 DDL 与退役。
- **统一目录。** 格式 5 登记表、模型、字段和依赖；按对象授权的 `SHOW` 与 `DESCRIBE`；会话命名空间；Doris 表注册与表结构演化；Gravitino、Unity Catalog 外部目录的只读同步。
- **语义互操作评估。** 判断 Unity Catalog Metric View 或 Ossie 定义能否等价搬进本地模型，给出草稿或差异。只读，不导入、不发布。
- **独立进程与接入。** 服务端 `metric-server` 与客户端 `metric` 分开构建，客户端经 Rust SDK `metric-client` 访问服务端；远程接入使用双向 TLS 1.3；提供 Linux amd64 非 root 容器镜像；`metric` 进入 SQL 控制台，也支持 `-c` 与 `-f` 单次执行。

## 已知限制

### 生产放行

**043 未生产放行。** `specs/043-doris-service-acceptance/evidence.md:3` 写明"本机功能验收通过，生产环境未放行"。放行前还有四项前置（`evidence.md:146-151`）：

1. 处置 3 项停维依赖并复跑严格审查。发布前由 owner 批准的书面风险例外（ADR-006）替代；DataFusion 56 升级是发布后独立切片，最早复审 2027-03-22。
2. 从审查通过的干净提交构建目标平台包，核实来源与摘要，在交付机器上复跑专项和 systemd 演练。
3. 按真实分布复核混合负载、峰值和突发流量。没有运行 24 小时或更长期的测试。
4. 按目标规模在独立环境实测整机、密钥、角色、时间点恢复与明细恢复，对照业务 RTO、RPO。

当前约束是单 FE、单 BE、单受管进程和回环访问；没有验证跨机高可用、真实业务库迁移或生产部署。

### 依赖

3 项传递依赖停维，`dependency-security` 工作流的审查闸门是 `cargo audit --file Cargo.lock --deny unsound`（ADR-006，owner 于 2026-12-22 批准）：

| 依赖 | 版本 | RustSec | 引入路径 |
|---|---|---|---|
| `chrono` | 0.4.45 | RUSTSEC-2026-0543 | Arrow 59.3.2、DataFusion 55.2.0 |
| `chrono-tz` | 0.10.4 | RUSTSEC-2026-0555 | 同一规划栈的时区能力 |
| `humantime` | 2.4.0 | RUSTSEC-2026-0542 | `object_store 0.13.2` |

- 停维（unmaintained）警告逐条可见但不导致失败；不健全（unsound）警告仍导致失败。
- cargo-audit 0.22.1 没有单独的 `--deny notice`，notice 类警告随之放行；cargo-audit / rustsec 自身的公告降级为警告（2026-12-21 的公告库里有 `rustsec` 的 RUSTSEC-2020-0051，notice 类，`unaffected >= 0.19.0`；没有 `cargo-audit` 的公告；本仓库的锁文件不含这两个包，所以不触发）。
- 本机实测（cargo-audit 0.22.1，2026-12-21 的公告库）：`--deny unsound` 退出码 0，3 条停维警告仍打印；`--deny warnings` 与 `--deny unmaintained` 退出码 1；0 条已知漏洞（`specs/043-doris-service-acceptance/evidence.md` 的"风险例外与闸门调整"）。远端 `dependency-security`（手动触发，2026-12-22，`--deny unsound`）同样通过：扫描 401 个依赖，3 条停维警告逐条打印，0 条漏洞。
- 三项都没有公告认可的直接修复版本。升级 DataFusion 56 的探针仍有 5 项失败（`evidence.md:98-100`），排为发布后独立切片。

### 平台与镜像

- 镜像仅 `linux/amd64`，没有多架构构建，也没有做生产规模验收。
- 镜像构建命令变了：构建上下文是仓库根目录，命令是 `docker build --platform linux/amd64 -f deploy/Dockerfile -t "$METRIC_IMAGE" .`（`docs/operations.md:496-506`）。`deploy/Dockerfile.dockerignore` 只放行 `target/x86_64-unknown-linux-gnu/release/metric-server`、`LICENSE` 和 `THIRD_PARTY_LICENSES.md`。镜像内许可文件在 `/usr/share/licenses/metric/`。
- 镜像没有推任何注册表，以 `docker save` 归档加摘要交付。
- 镜像回退只验证到运行时镜像层（同一份二进制换基础镜像）；跨应用版本和目录格式降级没有验证。
- 镜像没有 OCI 标签和健康检查。
- 客户端包只能在客户端所在平台本机构建，没有交叉编译。

### 互操作

- 只有 Unity Catalog Metric View **0.1** 能判 `equivalent`，依据是与 Apache Spark 4.3.0（ANSI 开启）的差分执行。
- Metric View **1.1** 和 Apache **Ossie** 至多得到 `unverified`，不生成草稿：Spark 4.3.0 只接受 0.1，Ossie 没有可执行参考。
- `unity.joins`：1.1 的 joins 没有自动映射，草稿是 0.1 的单一 source 结构。`ossie.relationships`：数据集间关系在草稿的单一 source 里没有对应位置。跨源状态为 `unverified`。
- Gravitino 2.0.0 实际导出的两份 Ossie 样本当前都被判 `rejected`。
- 评估不是导入：草稿只是应答里的一段文本，发布仍走既有的目录流程。
- 只覆盖 ANSI 开启的配置；不翻译方言（`try_divide`、`count_if`、`IN`、`BETWEEN`、窗口度量等）。

### 功能边界

- 唯一执行引擎是 Doris；其他引擎没有排期。
- 只提供 API 与 CLI，没有 Web 前端。
- 不支持公开互联网部署、跨节点仲裁或多副本故障转移。
- 数据库连接未加密。
- 外部目录只读：外部描述不能被引用、发布或查询；每次同步都是全量。
- 登记来源的 `bigint_v1` 许可不接受模型 `filter`、查询 `WHERE` 与 `ORDER BY`（`specs/063-catalog-acceptance/evidence.md:92`）。
- 受管路径的行数、字节超限现在返回 413 `RESOURCE_LIMIT`、CLI 退出 2。独立查询路径同样的超限仍返回 502 `ROW_LIMIT` / `BYTE_LIMIT`、CLI 退出 1（`crates/metric-api/src/query.rs` 的 `execution_error` 与 `crates/metric-cli/tests/query/http.rs`；`specs/030-doris-query-api/spec.md` 只写"连接、结果和预算错误 502"）；查询路径是否也改为 413 待 owner 决定。
- 回滚到已撤销的发布返回 `FORBIDDEN`（`specs/063-catalog-acceptance/evidence.md:94`）。owner 决定不改，记为已知限制。
- H4004 的字节超限只有单元测试覆盖；HTTP 级别的受管验收只覆盖行数超限（`specs/040-managed-publications/evidence.md`）。
- 受管查询的并发配额上限为每进程 2（`crates/metric-api/src/query/registry.rs` 的硬编码常量 `CAPACITY = 2`，部署配置的 `quota` 只能在 1 到 2 之间），超出时立即返回 503 `CATALOG_UNAVAILABLE` 而不排队。本机 1/10 规模实测两个进程在 4.5 QPS 无拒绝、6 QPS 拒绝 1.11%、9 QPS 拒绝 30.56%；owner 决定不改代码、不加进程，容量按每进程约 2.25 QPS 估算，等目标主机的实际业务峰值出来再定。完整 80/15/5 混合负载要按来源拆成多个受管进程，每个进程用独立目录库。
- 057 仍是 `draft`；058—063 已转 `implemented`。

### 交付物

- 没有 SBOM（owner 决定本次不生成）。
- 制品没有签名；完整性靠包内 `SHA256SUMS` 和归档摘要，来源靠 `BUILD.json` 的 `base_commit` 与 `dirty`。
- 第三方许可清单的限制：
  - 按六个目标平台的依赖图并集生成，是并集的超集，多出 6 个不在任何单一目标构建中的包。
  - OR 表达式只收录按优先级选中的一个许可全文。
  - 基础镜像的 Debian 组件不在清单内。
  - 在六个目标之外的平台构建的客户端包可能链接清单之外的依赖。
  - 不构成法律意见。
- 063 的五个验收全部在本机完成，没有在远端 CI 上运行（`specs/063-catalog-acceptance/evidence.md:102`）。远端 `quality` 与 `dependency-security` 已在 2026-12-22 通过。
- 本次未做：24 小时长稳、真实生产环境放行、SBOM。

## 安装与校验

服务运行不需要 Python、Cargo 或源码。

**服务包**

1. 在目标平台从已审查的干净提交执行 `python3 scripts/package_service.py`，得到 `.artifacts/metric-<系统>-<架构>.tar.gz`。经可信渠道保存归档的 SHA-256。
2. 解包到新的空目录，执行 `sha256sum -c SHA256SUMS`（macOS 用 `shasum -a 256 -c SHA256SUMS`）。
3. 核对 `BUILD.json` 的 `version` 为 `metric 0.2.0`、`base_commit` 等于已审查的提交，确认 `dirty` 为 `false`。
4. 执行 `bin/metric-server --version` 与 `bin/metric --version`，应分别输出 `metric-server 0.2.0` 与 `metric 0.2.0`。
5. 启动包内 `bin/metric-server`（监听 127.0.0.1:8080），设 `METRIC_CATALOG_ADDR=127.0.0.1:8080`（不带 scheme），再执行 `bin/metric compile --request examples/request.json`，确认 `output_schema` 只有可空 `int64` 列 `total`。（`metric compile` 经服务端编译；服务未启动或地址未设时返回 `SERVICE_UNAVAILABLE`、退出码 1。）
6. 初始化目录库：`sql/schema.sql` → `sql/managed.sql` → `sql/governance.sql` → `sql/upgrade-042.sql`。格式 4 升格式 5 用 `bin/catalog_upgrade --check` 与 `--apply`，先在备份副本演练。
7. 包内 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 随包分发；四个可选 SQL 在 `sql/` 下，由库所有者按需安装。

**客户端包**

在客户端平台执行 `python3 scripts/package_service.py --client-only`，得到 `.artifacts/metric-cli-<系统>-<架构>.tar.gz`。包内有 `bin/metric`、集成手册、样例、`LICENSE`、`THIRD_PARTY_LICENSES.md`、`BUILD.json` 和 `SHA256SUMS`。按身份分发凭据，不给客户端数据库密码。

**镜像**

1. 在 Linux amd64 构建机按 `docs/operations.md:496-506` 构建，`METRIC_IMAGE="metric-server:$(git rev-parse HEAD)"`。
2. 交付 `metric-server.tar`、`deploy/compose.yaml` 和手册。目标主机执行 `docker image load -i metric-server.tar`，比对镜像 ID。
3. 设置 `METRIC_IMAGE`、`METRIC_NETWORK`、`METRIC_SECRETS_DIR`，执行 `docker compose -p metric up -d --no-build`。
4. 模板不发布宿主端口，服务地址 `https://metric-api:8443` 只在该网络内使用，强制双向 TLS。

**首次业务检查**

按集成手册创建、发布、查询，三行样例返回 `[["1","12","12.60"]]`。以运维身份执行 `bin/metric audit list`，核对 `runtime.blocked=false`、`pending_review=[]`、`audit_failures=0`。

## 升级与回退

**从 v0.1.0 升级**

目录格式、绑定和其余合同都不变。行为变化有两处：两条互操作规则的理由文案，以及受管路径的行数、字节超限——从 502 `BACKEND_FAILED`（CLI 退出 1）变为 413 `RESOURCE_LIMIT`（CLI 退出 2），按状态码分支的调用方要跟着调整。

1. 摘流，等在途请求结束，确认 `active=0`。
2. 停服，保留 v0.1.0 的解压目录。
3. 换到 v0.2.0 的解压目录，核对 `SHA256SUMS`。
4. 启动，按 `docs/operations.md` 第 5 节做放量检查。

**回退到 v0.1.0**

按同样顺序换回旧目录，受管路径超限回到 502 `BACKEND_FAILED`。已安装的可选附加表留在库里，旧版本不读取。跨应用版本回退没有实测，先在隔离环境演练。

**目录格式**

不支持降级 `metric.format`。提交后要退回，只能恢复配套备份；已有新增写入时先停写、对账。

## 安全说明

- **传输。** 默认明文 HTTP 只允许回环监听；非回环监听必须启用 `--mtls`（TLS 1.3，所有路由要求客户端证书）。探活与编译不需要认证，须隔离同机不可信进程。`/readyz` 只声明编译能力，Doris 故障时也可能返回 200。
- **数据库。** PostgreSQL 与 Doris 连接未加密，限制网络成员并控制出站。Doris 使用只读账号，严禁管理员凭据。
- **权限。** 受管授权项默认关闭，改配置后重启生效。外部目录同步另需 `managed.sync`，查看外部描述另需 `managed.external`。
- **凭据。** 配置与密码支持 `_FILE` 变量从只读挂载的文件读取，文件上限 1 MiB。程序没有在线撤销或热加载；客户端证书与业务主体没有一一绑定。
- **容器。** 以 UID/GID `65532:65532` 运行，只读根文件系统，丢弃全部 capabilities，禁止提权，无宿主端口，七个密钥文件只读挂载。
- **执行。** 只执行已获许可的固定计划；登记来源另有 `bigint_v1` 许可限制。执行出错时不会自动切换引擎。
- **审计。** 事件脱敏，不含令牌、用户 SQL 和对象全名；接口只给最近 100 条，计数器随进程重置。
- **互操作评估入口不需要令牌。** `POST /v1/interop/assess` 无状态、只读，请求体不超过 256 KiB；启用 `--mtls` 后与其他路由一样要求客户端证书。
- **依赖。** 2026-12-21 的公告库上 0 条已知漏洞，3 项停维（见"已知限制"）。审查闸门是 `--deny unsound`。没有扫描 Debian 软件包。
- **交付物。** 没有签名；没有 SBOM。

## 许可证

本项目采用 Apache License 2.0，版权人 jimmylu，全文见仓库 `LICENSE`。

根 `Cargo.toml` 声明 `license = "Apache-2.0"` 与 `publish = false`，各 crate 不发布到 crates.io。

`THIRD_PARTY_LICENSES.md` 随服务包、客户端包和镜像分发，镜像内位于 `/usr/share/licenses/metric/`。它的覆盖范围与限制见"已知限制 → 交付物"。
