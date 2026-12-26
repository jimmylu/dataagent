# 验证记录

验证按 H6001 至 H6006 分开记录。规格保持 `draft`，G1—G11 待 owner 评审。

## 环境

- 工作区 `/Users/jimmylu/Documents/oppotunities/metric_view`，分支 `main`，实现基线 `084dc95`（059）。
- macOS 15.7.7（x86_64），`rustc 1.98.1`，Docker 29.9.3。PostgreSQL 14.17（Homebrew），H6005、H6006 各用 `initdb` 起独立的临时实例，回环随机端口，目录升级到格式 5 并安装 059 附加表，结束后停库并删除目录。
- 库所有者 `postgres` 负责升级、安装与授权；被测服务以受限角色 `catalog_test` 连接，对附加表没有 `DELETE` 与 `TRUNCATE`。
- 外部服务只有本机容器，镜像均已在本机，测试以 `--pull=never` 启动，不访问外部网络：
  - `apache/gravitino:2.0.0`，摘要 `sha256:db5e6f1be8b43ce47c1e37b04149d38799c24bc7576b6283bad715a6a96420f7`，`GET /api/version` 返回 `2.0.0`，接口媒体类型 `application/vnd.gravitino.v1+json`。
  - `apache/doris:all-in-one-4.1.3`，`SHOW BACKENDS` 版本 `doris-4.1.3-rc02-7126cf65d96`。
- 本机已有的 `metric-lab-*` 容器未使用、未改动。探测阶段临时起的 `metric-probe-*` 容器与网络已删除；H6006 自建的容器与网络在测试结束时删除，事后核对无残留。
- 按 owner 指示以单条提交直接推送到 `origin/main`，未开 PR。远端 CI 在推送后才触发，其结果不在本文件记录范围内。

## 测试身份与权限

Gravitino 以 `GRAVITINO_AUTHORIZATION_ENABLE=true`、`GRAVITINO_AUTHORIZATION_SERVICE_ADMINS=admin` 启动，认证方式为 `simple`（只取 Basic 头里的用户名，不核对口令）。

| 身份 | Gravitino 中的权限 | 用途 |
|---|---|---|
| `admin` | 服务管理员，Metalake 所有者 | 搭建环境；管理员全量同步 |
| `reader` | 角色 `lab_base`（`USE_CATALOG` on `doris_lab`、`USE_SCHEMA` on `doris_lab.lab`、`SELECT_TABLE` on `types`）与 `lab_uniq`（`SELECT_TABLE` on `uniq`） | 只读身份；撤销 `lab_uniq` 验证撤权 |
| `ghost` | 不是 Metalake 成员 | 验证实例级拒绝 |

搭建与撤权由测试直接调用 Gravitino 管理接口完成（`POST …/metalakes`、`…/catalogs`、`…/users`、`…/roles`，`PUT …/permissions/users/reader/grant|revoke`）。被测的 `metric-server` 自始至终只发 `GET`。

本地身份：`shop/owner` 有 `managed.sync`、`managed.audit`、`managed.external`；`shop/peer` 三项皆无；`shop/syncer` 只有 `managed.sync`；`other/owner` 在另一工作区三项皆有。

## 实测的 Gravitino 2.0.0 行为

探测与 H6006 得到的事实，设计据此而定：

| 观察 | 证据 |
|---|---|
| `GET /api/version` 不需要成员身份 | `ghost` 得到 200，其余接口 403（1008） |
| 表列表一次返回全部标识符，无分页，只有名称 | 7 张表一次返回；适配器自行按名称切页 |
| Doris 视图不在表列表中；按表读取视图 500（1002），视图接口 501（1006） | `lab.v_types` 不出现在任何同步结果里 |
| 带 NGRAM_BF 索引的表读取详情 501（1006）；INVERTED 索引表与分区表正常 | `lab.ngram` 被隔离，其余表可见 |
| 表详情的 `audit` 为空，没有稳定 ID 与版本 | 只能按名称识别 |
| 名称保留大小写，列名可含空格 | `Mixed-Name` 及其列 `Sel ect` 原样同步 |
| 启用授权后表列表只含有权对象，无权对象详情 403（1008） | `reader` 只列出 `types`、`uniq` |
| `PUT …/permissions/users/{user}/revoke` 即时生效 | 撤销后列表不再含 `uniq` |
| Doris 不可达时请求不返回 | 暂停 Doris 容器后表列表挂起，5 秒调用时限到期 |
| 错误体含 `message` 与内部堆栈 | 适配器只看状态码，H6002 核对标记不外泄 |

### 类型对照矩阵

`lab.types` 与 `lab.agg` 的每一列：Doris 建表类型、Doris `DESC` 输出、Gravitino 报告的类型文本、`doris_type` 给出的期望。最后一列为“否”的即已知差异，H6006 断言差异集合恰为这 8 列。

| 列 | 建表类型 | `DESC` | Gravitino 类型文本 | `doris_type` | 一致 |
|---|---|---|---|---|---|
| `k` | `BIGINT` | `bigint` | `long` | `bigint` | 是 |
| `c_bool` | `BOOLEAN` | `boolean` | `boolean` | `boolean` | 是 |
| `c_tiny` | `TINYINT` | `tinyint` | `byte` | `tinyint` | 是 |
| `c_small` | `SMALLINT` | `smallint` | `short` | `smallint` | 是 |
| `c_int` | `INT` | `int` | `integer` | `int` | 是 |
| `c_big` | `BIGINT` | `bigint` | `long` | `bigint` | 是 |
| `c_large` | `LARGEINT` | `largeint` | `external(largeint)` | `largeint` | 是 |
| `c_float` | `FLOAT` | `float` | `float` | `float` | 是 |
| `c_double` | `DOUBLE` | `double` | `double` | `double` | 是 |
| `c_dec` | `DECIMAL(12,3)` | `decimal(12,3)` | `decimal(12,3)` | `decimal(12,3)` | 是 |
| `c_dec38` | `DECIMAL(38,10)` | `decimal(38,10)` | `decimal(38,10)` | `decimal(38,10)` | 是 |
| `c_date` | `DATE` | `date` | `date` | `date` | 是 |
| `c_dt` | `DATETIME` | `datetime` | `timestamp(0)` | `datetime` | 是 |
| `c_dt3` | `DATETIME(3)` | `datetime(3)` | `timestamp(3)` | `datetime(3)` | 是 |
| `c_dt6` | `DATETIME(6)` | `datetime(6)` | `timestamp(6)` | `datetime(6)` | 是 |
| `c_char` | `CHAR(8)` | `char(8)` | `char(8)` | `char(8)` | 是 |
| `c_varchar` | `VARCHAR(32)` | `varchar(32)` | `varchar(32)` | `varchar(32)` | 是 |
| `c_string` | `STRING` | `text` | `string` | `text` | 是 |
| `c_json` | `JSON` | `json` | `external(json)` | `json` | 是 |
| `c_variant` | `VARIANT` | `variant<PROPERTIES (…)>` | `external(unknown)` | 无 | 否 |
| `c_ipv4` | `IPV4` | `ipv4` | `external(unknown)` | 无 | 否 |
| `c_ipv6` | `IPV6` | `ipv6` | `external(unknown)` | 无 | 否 |
| `c_array` | `ARRAY<INT>` | `array<int>` | `integer` | `int` | 否 |
| `c_map` | `MAP<STRING,INT>` | `map<text,int>` | `integer` | `int` | 否 |
| `c_struct` | `STRUCT<a:INT,b:STRING>` | `struct<a:int,b:text>` | `integer` | `int` | 否 |
| `agg.c_hll` | `HLL` | `hll` | `external(unknown)` | 无 | 否 |
| `agg.c_bitmap` | `BITMAP` | `bitmap` | `external(bit)` | 无 | 否 |
| `agg.c_sum` | `BIGINT SUM` | `bigint` | `long` | `bigint` | 是 |

可空性在 `types`、`agg`、`uniq`、`Mixed-Name` 的全部列上与 `DESC` 一致。`ARRAY`、`MAP`、`STRUCT` 被报告为 `integer` 是 Gravitino `jdbc-doris` 目录的行为，适配器无从识别；因此外部字段类型只作描述，不能作为 Doris 合同的依据。

## 映射差异

- Metalake 不进入本地命名空间路径：一个实例绑定一个 Metalake，命名空间为 `[catalog]` 与 `[catalog, schema]`。
- 表没有稳定 ID 与版本：身份键是名称，改名表现为旧名缺席、新名出现；内容变化靠载荷摘要发现。
- 没有增量接口：每次同步都是全量。
- 视图、Fileset、Topic、Model 与 Gravitino 2.0 的指标对象不同步。
- 表注释、属性、分区、分布、索引与 Gravitino 保存的 JDBC 地址不进入本地载荷。
- 远端详情不可表达（501、400）的表只隔离自身；隔离后的表留在索引里但对任何入口不可见。
- 入口限定在受管模式：外部同步表属于目录格式 5，仅目录模式停留在格式 2。这是实现中才确认的约束，已写回规格。

## 流程说明

- H6001—H6004 先以桩实现运行并看到预期失败，再实现，首次即通过。
- H6005 的第一次失败是测试自身的编译错误，不算数。等目录层、HTTP、SDK、CLI 写完后才得到有效失败（服务端尚未读取 `METRIC_PROVIDERS_CONFIG`，断言“代次不符拒绝启动”不成立），所以这四层没有各自的“实现前失败”记录。随后两次失败各有原因：
  - 投影 SQL 增加 `committed_seq` 列时少了一个右括号，`external` 返回 `CATALOG_UNAVAILABLE`，同时让 059 的 `sync_paging` 失败。修正 SQL 后两者通过。
  - 测试断言“启动后立即同键重放返回同一作业”，与 059 E11（运行中且租约有效时 `Conflict`）冲突。改为断言作业结束后重放得到与终态完全相同的摘要，并把 E11 的行为写进规格与使用说明。实现未改。
- H6006 在实现之后编写。第一次失败来自测试的错误假设（以为被隔离的表会留下未覆盖的阻断计数；059 在成功全量后即覆盖），改为核对作业计数（5 个对象、5 次详情）与名称不出现。实现未改。

因此把关能力以下面的变异核对为准。

## 变异核对

2026-12-18 在门禁通过后的工作区上逐项执行：临时改动一处实现，运行对应验收，确认失败，再还原（按 SHA-256 核对还原后的文件与改动前一致）。8 项全部被拦下。

| 变异 | 位置 | 运行的验收 | 结果 |
|---|---|---|---|
| 允许跟随重定向（`Policy::none()` 改为 `limited(5)`） | `metric-providers/src/transport.rs` | H6002 `transport_rules` | 失败：301 的归类由 `malformed` 变为 `transient` |
| 对象详情上的 501 不再只隔离该对象 | `metric-providers/src/transport.rs` | H6003 `gravitino_mapping` | 失败：详情 501 得到 `unsupported`，期望 `malformed` |
| 不核对列表项的 `namespace` | `metric-providers/src/gravitino.rs` | H6003 `gravitino_mapping` | 失败：归属不符的项被接受，期望 `malformed` |
| `binding` 不含 Metalake | `metric-providers/src/config.rs` | H6004 `provider_config` | 失败：改 Metalake 后摘要不变 |
| `string` 不再对照为 `text` | `metric-providers/src/gravitino/types.rs` | H6001 `gravitino_types` | 失败：对照表该行不符 |
| 外部描述不检查 `managed.external` 授权 | `metric-catalog/src/sync.rs` | H6005 `external_entries` | 失败：无权身份得到成功而不是 `FORBIDDEN` |
| 不核对 `snapshot` 与当前批次 | `metric-catalog/src/sync.rs` | H6005 `external_entries` | 失败：过期快照得到成功而不是 `CONFLICT` |
| 仅目录模式不再拒绝外部目录配置 | `metric-server/src/main.rs` | H6005 `external_entries` | 失败：服务启动成功，期望拒绝启动 |

离线五项的命令是 `cargo test --locked -p metric-providers`（加 `--test transport`、`--test gravitino` 或 `--lib <测试名>`），后三项是 `cargo test --locked -p metric-cli --test catalog external_entries -- --ignored`（需要本机 PostgreSQL）。H6006（真实 Gravitino 与 Doris）没有做变异核对。

## H6001 `gravitino_types`

- 命令：`cargo test --locked -p metric-providers --lib gravitino_types`，通过，不需要外部服务。
- 覆盖：类型文本表逐行（原子、`struct`、`list`、`map`、`union`、`unparsed`、`external`、字段名转义）；`doris_type` 表逐行与边界（`decimal` 精度与标度、`char`/`varchar` 长度、`timestamp` 精度、前导零）；嵌套 16 层、文本超过 1024 字节、未知形状、缺键均拒绝；用 2.0.0 实测的 `lab.types` 详情 JSON（`tests/fixtures/gravitino-2.0.0-types.json`）核对 25 列的渲染与对照。

## H6002 `transport_rules`

- 命令：`cargo test --locked -p metric-providers --test transport`，通过，回环脚本服务，不需要外部服务。
- 覆盖：端点解析（方案、主机白名单、明文仅回环、用户信息、查询串、片段、端口、基路径）；请求只有 `GET`，头只有 `Accept` 与 `Authorization`，路径逐段编码（空格、斜杠、非 ASCII），`.`、`..` 与空段不发请求；状态码映射表逐行，`Retry-After` 的数字、缺省、非法与上限；302 不被跟随且目标未收到请求；非 JSON、`code` 非 0、`Content-Length` 与分块正文超过 4 MiB、读取中断、超时；带标记的错误体不进入返回值与调试输出。
- HTTPS：测试内用 OpenSSL 生成临时 CA 与叶证书，核对受信根成功、另一 CA 签发 `auth`、主机名不符 `auth`、未给根 `auth`、对明文服务发 HTTPS 为 `transient`。仓库里只留公钥证书 `tests/fixtures/test-root.pem` 供 H6005 作为占位信任根，没有私钥。

## H6003 `gravitino_mapping`

- 命令：`cargo test --locked -p metric-providers --test gravitino`，通过，脚本化 Gravitino，不需要外部服务。
- 覆盖：协商逐项（版本非 `2.0.x`、版本非字符串、Metalake 名称不符或停用、目录类型或 provider 不符、目录停用、范围根超过 2 段、超过 16 个目录）及声明的能力；`[c]`、`[c,s]`、更深路径与无父命名空间的列举；名称游标分页覆盖全部名称一次且有序，非法游标 `cursor_expired`，标识符命名空间不符 `malformed`；详情的字段位置、可空缺省、非布尔可空、表名不符、缺键、类型不可渲染；含空格、斜杠、非 ASCII 的名称的请求路径；详情 501 为 `malformed`、列举 501 为 `unsupported`；请求记录只有 `GET`。

## H6004 `provider_config`

- 命令：`cargo test --locked -p metric-providers --lib provider_config`，通过，不需要外部服务。
- 覆盖：未知字段、错误的 `kind` 与 `identity_mode`、自带 `binding`、超过 16 个实例或目录、重复 `id`、别名转换冲突、缺凭据或信任根、凭据方案不是 `Basic`/`Bearer`、配置超过 256 KiB 均拒绝；端点或 Metalake 变化改变实例摘要，凭据内容不改变摘要；默认解析策略拒绝私网与名称，私网策略接受；`ProviderInstance.binding` 未设置时 059 的规范文本与摘要不变。

## H6005 `external_entries`

- 命令：`cargo test --locked -p metric-cli --test catalog external_entries -- --ignored --nocapture`，通过 1 项，约 20 秒。真实 `metric-server` 进程、临时 PostgreSQL、回环脚本化 Gravitino，全部经 `metric` CLI 或原始 HTTP。
- 覆盖：
  - 未配置实例：原有 `model list` 不变，外部入口对任何实例名 404，远端零请求。
  - 启动：预期代次不符、`kind` 无效、仅目录模式给出配置，服务都不启动，错误不含配置内容。
  - 同步：`sync start` 返回作业号与序号 1，轮询到 `completed`，5 个对象；结束后同键重放得到相同摘要；对已结束作业 `sync cancel` 返回原结果；远端只收到 `GET`，范围外的 Schema 未被访问，含空格的表名按 `%20` 编码。
  - 审计：事件只有序号、时间、作业、操作者、动作、结果、类别、计数，不含对象名；`--after`、`--limit` 生效。
  - 读取：`external --limit 2` 沿 `next` 与 `--snapshot` 读全 5 张表；对象键集合恰为 `fields`、`kind`、`name`、`namespace`、`observed_at`、`ref`、`unknown`；字段名称、类型文本、可空、位置逐项相等；`--snapshot` 不符 409。
  - 授权：六个入口对 `peer` 全部 403、对另一工作区全部 404；`syncer` 可看状态，审计与外部描述 403，看不到别人发起的作业；未登记实例与不存在的作业 404。
  - 参数：13 组 CLI 本地非法参数不发请求；14 组服务端非法请求 400（重复、未知、非数字、越界参数，非法实例名，缺少或非法 `Idempotency-Key`）。
  - 远端 401：作业 `failed/auth`，实例 `untrusted`，`external` 返回空对象列表且不含任何表名。
  - 重启：同配置重启忽略预期代次，实例仍 `untrusted`；换 Metalake 而代次填 0 拒绝启动；填当前代次后代次为 2，旧描述立即为空，重新全量后恢复 5 张表且状态 `fresh`。

## H6006 `gravitino_live`

- 命令：`cargo test --locked -p metric-cli --test catalog gravitino_live -- --ignored --nocapture`，通过 1 项，约 100 秒（含容器启动）。真实 Gravitino 2.0.0、Doris 4.1.3、`metric-server` 与临时 PostgreSQL。实例配置 `call_timeout` 5 秒、`max_retries` 0，其余默认。
- 管理员全量：作业 `completed`，`objects` 5、`details` 5、`pages` 2。可见表恰为 `Mixed-Name`、`agg`、`types`、`uniq`；视图 `v_types` 不在其中，`ngram` 被隔离且名称不出现在输出里。四张表逐列与 `DESC` 核对名称、顺序、可空性；类型差异集合恰为上表的 8 列。
- 暂停 Doris：作业 `failed/transient`，停在 `objects` 阶段（协商与 Schema 列表仍有应答，表列表挂起到时限）。实例 `stale`，四张表仍可见。
- 只读身份（同别名换凭据，配置摘要不变）：作业 `completed`，可见表恰为 `types`、`uniq`，输出不含 `agg`。
- 撤销 `lab_uniq` 后再同步：作业 `completed`，可见表恰为 `types`。
- 非成员：作业 `failed/permission_denied`，停在 `capabilities` 阶段；实例 `untrusted`，可见表为空。

作业摘要原文（时间为 UTC）：

```text
admin run: {"bytes":952,"category":null,"details":5,"duplicates":0,"mode":"full","objects":5,"pages":2,"phase":"commit","probes":0,"retries":0,"seq":1,"state":"completed"}
run with Doris paused: {"bytes":0,"category":"transient","details":0,"duplicates":0,"mode":"full","objects":0,"pages":2,"phase":"objects","probes":0,"retries":0,"seq":2,"state":"failed"}
run as non-member: {"bytes":0,"category":"permission_denied","details":0,"duplicates":0,"mode":"full","objects":0,"pages":0,"phase":"capabilities","probes":0,"retries":0,"seq":5,"state":"failed"}
```

## 门禁

- 命令：`python3 scripts/check.py`，2026-12-18 在最终源码上运行，退出码 0，九个阶段全部通过。
- `test_harness.py` 15 项通过；`check_specs.py` “规格检查: 66个切片，0个错误”；`cargo fmt --all --check` 无差异；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 无告警。
- `cargo test --workspace --all-features --locked`：38 组结果全部 `ok`，合计 290 通过、0 失败、44 忽略。被忽略的是需要本机 PostgreSQL、Docker 或 Doris 的测试，其中 H6005、H6006 已按上文单独运行并通过，其余属于既有切片，本次未重跑。
- `cargo doc --workspace --no-deps --locked` 生成成功；`check_split.py` 6 项、`check_tls.py` 6 项、`check_console.py` 9 项通过。
- 远端 CI 未运行。

## 未验证项

- OAuth 与 Kerberos 认证；`simple` 认证不校验身份，真实的身份校验与令牌到期行为未验证。
- HTTPS 上的真实 Gravitino。TLS 校验只用测试内的临时 CA 与回环服务核对过。
- `2.0.0` 以外的 Gravitino 版本（`2.0.x` 的其他补丁版本按规格放行但未实测）；`jdbc-doris` 以外的目录类型；Doris 4.1.3 以外的版本。
- 大规模目录：单个 Schema 内上万张表时的列表大小、同步时长与预算。H6005、H6006 的表数都是个位数。
- 多实例并发同步、长时间运行与进程重启后遗留作业的接管，在 HTTP 入口上未单独验证（引擎层由 059 覆盖）。
- 远端 CI：未在本机运行，推送后由仓库工作流执行。

## 2026-12-22 决策落地

- owner 于 2026-12-22 按推荐批准 G1—G11；`spec.toml` 状态由 `draft` 改为 `implemented`。状态核对的依据是以上各节记录的实际命令与结果，本次没有重跑 H6001—H6006。
- 命令：`python3 scripts/check_specs.py`（Python 3.12.5），结果：`规格检查: 69个切片，0个错误`，退出码 0。
- 未运行：完整门禁 `python3 scripts/check.py` 由验收官统一运行，本次没有运行。
