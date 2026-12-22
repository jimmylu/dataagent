# 验证记录

验证按 H6101 至 H6106 分开记录。规格保持 `draft`，U1—U8 待 owner 评审。

## 环境

- 工作区 `/Users/jimmylu/Documents/oppotunities/metric_view`，分支 `main`，实现基线 `f374842`（060）。
- macOS 15.7.7（x86_64），`rustc 1.98.1`，Docker 29.9.3。PostgreSQL 14.17（Homebrew），H6105、H6106 各用 `initdb` 起独立的临时实例，回环随机端口，目录升级到格式 5 并安装 059 附加表，结束后停库并删除目录。
- 库所有者 `postgres` 负责升级、安装与授权；被测服务以受限角色 `catalog_test` 连接。
- 外部服务只有一个本机容器，镜像已在本机，测试以 `--pull=never` 启动，不访问外部网络：
  - `unitycatalog/unitycatalog:v0.8.0`，摘要 `sha256:204992385962d650fc452e109a545cb16a83968dde5085b4b717661040957831`（amd64，2026-12-10 发布）。数据面基路径 `/api/2.1/unity-catalog`，控制面 `/api/1.0/unity-control`，应答头 `Server: Armeria/1.41.1`。
  - 接口描述取该标签的 `api/all.yaml`，SHA-256 `ebb7419fb290e335d6b8c3e18b4469fbb996a228514a02f8f7f62287b4d88c51`。服务没有版本查询接口，版本只能由镜像摘要确认；H6106 启动前核对摘要。
- 没有新增依赖，`Cargo.lock` 未变。
- 本机已有的 `metric-lab-*` 容器未使用、未改动。探测阶段临时起的 `metric-probe-uc` 容器已删除；H6106 自建的容器与网络在测试结束时删除，事后用 `docker ps -a` 核对无残留。
- 按 owner 指示以单条提交直接推送到 `origin/main`，未开 PR。远端 CI 在推送后才触发，其结果不在本文件记录范围内。

## 测试身份与权限

Unity Catalog 以 `UC_SERVER_AUTHORIZATION=enable`、`UC_SERVER_ALLOWED_ISSUERS=http://issuer.invalid`、`UC_SERVER_AUDIENCES=*` 启动，授权后端是默认的 Casbin。

| 身份 | Unity Catalog 中的权限 | 用途 |
|---|---|---|
| `admin` | 容器内 `bin/uc-admin-token` 给出的服务令牌（`type=SERVICE`，无到期时间）；自建目录 `lab` 的所有者 | 搭建环境；管理员全量同步 |
| `meta` | `USE CATALOG` on `lab`、`USE SCHEMA` 与 `READ METADATA` on `lab.sales` | 推荐给同步账号的最小授权 |
| `reader` | `USE CATALOG` on `lab`、`USE SCHEMA` on `lab.sales`、`SELECT` on `orders` 与 `mv_sales` | 按对象授权；撤销 `mv_sales` 验证撤权 |
| `browser` | `BROWSE` on `lab` | 仅浏览 |
| `idle` | 已登记，没有任何授权 | 验证“全部看不到”不被当成“全部缺席” |
| `ghost` | 未登记的用户 | 验证实例级拒绝 |
| `expired` | `meta` 的身份，令牌已过期一小时 | 验证认证失败 |

- 用户由测试经 SCIM 接口登记（`POST /api/1.0/unity-control/scim2/Users`），授权经 `PATCH /permissions/{catalog|schema|table}/{全名}` 给出与撤销。
- 开源服务的用户令牌本应由外部身份提供方换取。测试没有身份提供方：把容器里的签名私钥（`etc/conf/private_key.der`）复制到临时目录，用 `openssl dgst -sha512 -sign` 自签 RS512 令牌（`sub` 为邮箱、`iss=internal`、`type=ACCESS`、带 `exp`）。这只说明服务对本机签发的令牌如何授权，不等于验证了令牌交换。私钥随临时目录删除，不进仓库。
- 搭建、授权与撤权由测试直接调用远端接口完成。被测的 `metric-server` 自始至终只发 `GET`。

本地身份沿用 060：`shop/owner` 有 `managed.sync`、`managed.audit`、`managed.external`，H6105 另给它本地模型的 `discover`、`describe` 授权，用来核对本地入口不受外部同步影响。

## 实测的 Unity Catalog 0.8.0 行为

探测与 H6106 得到的事实，设计据此而定：

| 观察 | 证据 |
|---|---|
| 没有版本接口；`GET /metastore_summary` 返回 `metastore_id`，同样要认证 | 不带令牌 401；`idle` 得到 200，`ghost` 403 |
| 成功应答没有 `code` 键；错误体是 `{"error_code","details","message"}` | `{"tables":[…],"next_page_token":null}`；401 `UNAUTHENTICATED`、403 `PERMISSION_DENIED`、404 `TABLE_NOT_FOUND` |
| 表列表项就是完整描述：列、`table_id`、`created_at`/`updated_at`（毫秒）、`view_definition`、`view_dependencies` | 列表项与详情逐键相同 |
| 列表按名称升序，`page_token` 是上一页最后一个名称（明文），任意字符串都接受；末页 `next_page_token` 为 `null` | H6106 的 120 张表分页读全，每个对象恰好一次 |
| `max_results` 缺省或 0 时表列表一页至多 100，1000 也按 100，负数 400；接口描述写上限 50 | 适配器请求 `min(page_size, 50)` |
| 名称不得含句点、空格、斜杠、控制字符与非 ASCII，至多 255 字符；大小写保留且查找区分大小写 | `unié`、`a.b`、`a b` 建表被拒 |
| 列名可含空格 | `Sel ect` 原样读回 |
| `table_id` 删表重建后改变；改所有者后不变而 `updated_at` 变 | H6106 删表重建后 `id` 不同、引用号不同 |
| 可建 `EXTERNAL`、`VIEW`、`METRIC_VIEW`；`MATERIALIZED_VIEW`、`STREAMING_TABLE` 建表 400；`MANAGED` 建表 500 | `MANAGED` 只按预置目录里的样本映射 |
| 建表的 `type_json` 须是 Delta 类型写法（`long`、`integer`、`byte`、`short`，复合类型为对象），而 `type_text` 原样保存 | 写 `bigint` 得到 400 “Unsupported Delta primitive type”；与只读适配器无关，只影响测试搭建 |
| 视图定义（SQL）与 Metric View 定义（YAML）读回逐字节相同 | H6106 逐字节比较 |
| 无权对象在列表里被过滤，详情 403；不存在的对象 404 | `reader` 的列表只含 `orders`、`mv_sales` |
| Schema 上的 `READ METADATA` 加上级用途授权可读完整描述，无需 `SELECT` | `meta` 读到的描述与管理员相同 |
| 只有 `BROWSE` 的身份：不带 `include_browse=true` 时目录描述 403、各级列表为空；带上后对象 `browse_only: true`，有列与 `table_id`，没有定义、依赖、存储位置与属性 | `browser` 的四个对象全部部分可见 |
| 没有任何授权的已登记身份：目录描述 403，Schema 与表列表 200 且为空 | 协商读目录描述，`idle` 在协商位置被阻断 |
| 未登记的用户一切 403；过期或乱码令牌 401 | `ghost`、`expired` |
| 撤销 `SELECT` 立即生效 | 撤销后列表不再含该表 |
| 预置目录 `unity` 没有所有者，对所有身份可见，管理员也不能在其中建表 | 测试自建目录 `lab` |

类型文本（`type_text`）在 0.8.0 上是建表给什么读回什么，服务不做归一。H6106 的 `lab.sales.types` 覆盖 17 列：`bigint`、`boolean`、`tinyint`、`smallint`、`int`、`float`、`double`、`decimal(38,10)`、`date`、`timestamp`、`timestamp_ntz`、`binary`、`array<int>`、`map<string,int>`、`struct<a:int,b:string>`、`variant`、`string`，名称、顺序、类型文本与可空性逐项读回相等。因此本切片没有类型对照矩阵：外部字段类型只作描述，不对照 Doris 类型。

托管版（Databricks）只读了 2026-12-18 的公开文档，未实测。与开源 0.8.0 的差异：`max_results` 上限 50；空页可以带后续令牌，令牌缺失是末页的唯一标志；列表不保证排序，也不返回 `view_dependencies`；`table_type` 多出 `MATERIALIZED_VIEW`、`STREAMING_TABLE`、`FOREIGN` 与两种 `SHALLOW_CLONE`。适配器按“空页带令牌继续、令牌缺失才结束、依赖缺失记为未知、未列出的类型跳过”处理，这些分支只在脚本化远端上核对过（H6103）。

## 映射差异

- 元存储不进入本地命名空间路径：一个实例绑定一个元存储，命名空间为 `[catalog]` 与 `[catalog, schema]`。
- 与 Gravitino 相反，表有稳定 ID 与版本：身份键是 `table_id`，改名保留引用号，删表重建得到新引用号。
- 远端没有按 ID 读取：详情与探测按名称读取再核对 ID，ID 不符按 `not_found` 处理。
- 列表项即完整记录，完全可见的对象不需要逐个读详情；部分可见与带缺陷的对象才读详情。
- 没有增量接口：每次同步都是全量。
- `MATERIALIZED_VIEW`、`STREAMING_TABLE` 与托管版专有类型跳过，没有计数。
- 函数、Volume、注册模型、表属性、存储位置、所有者、注释不进入本地载荷。
- 外部 Metric View 的 YAML 只保存原文。它与本地模型的 YAML 不是同一种格式，本切片不解析、不比较。
- 外部描述的 HTTP 投影新增 `id`、`version`、`definition`、`dependencies`、`partial` 五个键，都只在有值时出现；Gravitino 实例的输出键集合不变（H6105 与 H6005 分别断言）。

## 流程说明

- H6101—H6104 先以桩实现或缺实现运行并看到预期失败，再实现，首次即通过。
- H6105 有两次失败：
  - 第一次是测试自身的问题。断言 `SHOW METRIC VIEWS` 在同步前后相同，但测试身份没有任何本地对象授权，入口返回 `FORBIDDEN`。改为先建一个本地模型并授予 `discover`、`describe`，再断言两个本地入口的输出在同步前后相同且只含本地模型。
  - 第二次是有效的失败：外部描述里没有 `id` 与 `version`。随后实现投影即通过。
- H6106 在适配器实现之后编写。第一次失败来自测试搭建（建表的 `type_json` 用了 `bigint` 而不是 Delta 写法 `long`，远端 400），修正搭建后通过，实现未改。
- 协商读目录描述是否带 `include_browse=true` 在实现中才确认：最初不带，探测发现只有 `BROWSE` 的身份会在协商位置得到 403，于是改为带上并把依据写回规格。

H6106 没有“实现前失败”的记录，把关能力以下面的变异核对为准。

## 变异核对

2026-12-18 在门禁通过后的工作区上逐项执行：临时改动一处实现，运行对应验收，确认失败，再还原（按 SHA-256 核对还原后的文件与改动前一致）。12 项全部被拦下。

| 变异 | 位置 | 运行的验收 | 结果 |
|---|---|---|---|
| 协商不核对 `metastore_id` | `metric-providers/src/unity.rs` | H6103 `unity_mapping` | 失败：元存储 ID 不符时协商成功，期望 `unsupported` |
| 详情不核对 `table_id` | `metric-providers/src/unity.rs` | H6103 `unity_mapping` | 失败：同名的另一个对象被接受，期望 `not_found` |
| 列表请求不带 `include_browse=true` | `metric-providers/src/unity.rs` | H6103 `unity_mapping` | 失败：请求目标少了该参数 |
| 页长上限由 50 改为 1000 | `metric-providers/src/unity.rs` | H6103 `unity_mapping` | 失败：`max_results=200`，期望 50 |
| `browse_only` 不降为部分可见 | `metric-providers/src/unity/record.rs` | H6101 `unity_records` | 失败：仅浏览样本的可见性为完整 |
| `MATERIALIZED_VIEW` 当作 `view` 同步 | `metric-providers/src/unity/record.rs` | H6101 `unity_records` | 失败：映射表该行不符 |
| Unity Catalog 的成功应答仍要求 `code` 为 0 | `metric-providers/src/transport.rs` | H6102 `transport_wire` | 失败：没有 `code` 的对象被判失败 |
| Unity Catalog 的 `Accept` 用 Gravitino 媒体类型 | `metric-providers/src/transport.rs` | H6102 `transport_wire` | 失败：两种协议发出相同的 `Accept` |
| Unity Catalog 实例不要求 `Bearer` 凭据 | `metric-providers/src/config.rs` | H6104 `unity_config` | 失败：拒绝表“凭据为 Basic”一行被接受 |
| `binding` 不含元存储 ID | `metric-providers/src/config.rs` | H6104 `unity_config` | 失败：绑定摘要不等于固定值 |
| 投影总是输出 `id`、`version`、`definition`、`dependencies` | `metric-api/src/catalog/external.rs` | H6105 `unity_entries` | 失败：表对象多出空的 `definition` 与 `dependencies` |
| 投影不输出 `partial` | `metric-api/src/catalog/external.rs` | H6105 `unity_entries` | 失败：仅浏览对象缺少 `partial` |

离线十项的命令是 `cargo test --locked -p metric-providers`（加 `--test unity`、`--test transport` 或 `--lib <测试名>`），后两项是 `cargo test --locked -p metric-cli --test catalog unity_entries -- --ignored`（需要本机 PostgreSQL）。H6106（真实 Unity Catalog）没有做变异核对。

## H6101 `unity_records`

- 命令：`cargo test --locked -p metric-providers --lib unity_records`，通过，不需要外部服务。
- 覆盖：表类型映射表逐行（`MANAGED`、`EXTERNAL`、`VIEW`、`METRIC_VIEW` 与被跳过的类型）；用 0.8.0 实测的应答样本（`tests/fixtures/unity-0.8.0-tables.json`，完整与仅浏览各三个对象）核对字段、位置加 1、可空、稳定 ID、版本、定义原文与依赖；仅浏览样本为部分可见且定义、依赖未知；缺 `view_definition` 的视图定义未知；缺名称、ID 或类型，名称含句点或斜杠，归属不符为整体畸形；坏列、定义超过 128 KiB、依赖不是三段、规范化载荷超过 256 KiB 为对象缺陷。

## H6102 `transport_wire`

- 命令：`cargo test --locked -p metric-providers --test transport`，通过 2 项（含 060 的 `transport_rules`），回环脚本服务，不需要外部服务。
- 覆盖：两种协议的 `Accept`；成功外形表逐行（Unity Catalog 接受没有 `code` 的对象，Gravitino 仍要求 `code` 为 0，数组与文本均 `malformed`）；查询参数按给出的顺序发出，空格、`&`、`=`、非 ASCII 正确编码，接在端点基路径之后；键为空或键、值含控制字符时不发请求；带查询参数的请求仍只有 `GET`，302 不被跟随；状态码归类与 060 相同。

## H6103 `unity_mapping`

- 命令：`cargo test --locked -p metric-providers --test unity`，通过，脚本化 Unity Catalog，不需要外部服务。
- 覆盖：协商逐项（元存储 ID 不符 `unsupported`、目录不存在 `not_found`、名称不符 `malformed`、401、403、范围根过深、范围根含句点或斜杠、超过 16 个目录时不发请求；500 为 `transient`；仅浏览的目录通过，请求目标为 `catalogs/{c}?include_browse=true`）及声明的能力；命名空间与对象列举；请求带 `max_results=min(page_size,50)`、`include_browse=true` 与原样的 `page_token`，逐页读全且每个对象一次；空页带令牌继续，空串令牌与超长令牌 `malformed`，非 UTF-8 游标 `cursor_expired`；项的归属不符整页 `malformed`；未列出的表类型被跳过；对象缺陷在列表为摘要、在详情为 `malformed`；详情的路径段、ID 不符与类型不符为 `not_found`、403 为 `permission_denied`；请求记录只有 `GET`。

## H6104 `unity_config`

- 命令：`cargo test --locked -p metric-providers --lib unity_config`，通过，不需要外部服务。060 的 `provider_config` 同时通过。
- 覆盖：16 行拒绝表（缺 `metastore`、同时或只给 `metalake`、`identity_mode` 为 `name`、凭据为 `Basic`、范围根含句点或斜杠或过深、超过 16 个目录、`metastore` 为空、含控制字符、超过 255 字节、不是文本、自带 `binding`、未知 `kind`）；Gravitino 实例带 `metastore`、缺 `metalake` 或两者对调均拒绝；255 字节的元存储 ID 与 16 个目录通过；端点或元存储变化改变实例摘要，凭据内容不改变；与同名 Metalake 的 Gravitino 实例绑定不同；两种实例写在同一份配置里。
- 绑定摘要的固定值：`["unity","http://127.0.0.1:8090","f227aa1a-8ac8-4558-b359-5d9cfc8708f3"]` 为 `548d60f3…8149176c`；Gravitino 基准配置仍为 `16090ab0…d6bc5a53`，与 060 逐字节相同，升级不会让既有实例升代。

## H6105 `unity_entries`

- 命令：`cargo test --locked -p metric-cli --test catalog unity_entries -- --ignored --nocapture`，通过 1 项，约 20 秒。真实 `metric-server` 进程、临时 PostgreSQL、回环脚本化的 Unity Catalog 与 Gravitino，全部经 `metric` CLI 或原始 HTTP。
- 覆盖：
  - 启动：Unity Catalog 实例的凭据不是 `Bearer` 时服务不启动。
  - 同步与读取：外部描述含 `table`、`view`、`metric_view` 三类，带 `id`、`version`；视图与 Metric View 带定义原文与依赖，表没有 `definition`、`dependencies` 键；仅浏览对象带 `partial: true` 且 `unknown` 为定义与依赖；被跳过的类型不出现。
  - 本地入口：`metric catalog list` 与 `SHOW METRIC VIEWS` 的输出在同步前后相同，只含本地模型 `inventory_metrics`，外部 Metric View 不出现。
  - 身份：远端改名后引用号不变而名称更新；删表重建后旧引用不可见、新引用出现。
  - 授权变化：收回一张表的权限后再同步，该表不可见而其余保留。
  - 隔离：带缺陷的对象只隔离自身，修复后的下一次同步恢复可见。
  - 收缩：完全可见降为仅浏览时当次不可见，再同步一次才以 `partial` 出现。
  - 失败：远端 401 后实例 `untrusted` 且外部描述为空，审计不含远端正文中的标记；元存储 ID 不符的实例同步以 `unsupported` 失败。
  - 并存：同一份配置里的 Gravitino 实例照常同步，其对象的键集合恰为 060 的七个键。
- 远端请求记录只有 `GET`。

## H6106 `unity_live`

- 命令：`cargo test --locked -p metric-cli --test catalog unity_live -- --ignored --nocapture`，通过 1 项，约 47 秒（含容器启动与建 124 张表）。真实 Unity Catalog 0.8.0（启用授权）、`metric-server` 与临时 PostgreSQL。一份配置里七个实例，每个身份一个凭据别名，绑定同一个元存储。
- 管理员全量（范围 `[lab]`）：作业 `completed`，`objects` 124。可见对象恰为 `sales` 下的 `mv_sales`、`orders`、`types`、`v_orders` 与 `big` 下的 `t000`—`t119`。`orders` 的类型、字段、`id`（等于建表返回的 `table_id`）、`version`（等于 `updated_at`）逐项相等且没有 `definition`、`partial` 键；`types` 的 17 列逐项相等；`v_orders` 为 `view`，定义等于建表时的 SQL，依赖 `[["lab","sales","orders"]]`；`mv_sales` 为 `metric_view`，定义等于建表时的 YAML，依赖相同。
- `READ METADATA` 身份：四个对象，内容与管理员看到的逐项相同。
- `SELECT` 身份：恰为 `mv_sales`、`orders`，描述完整。撤销 `mv_sales` 的 `SELECT` 后再同步，恰为 `orders`。
- `BROWSE` 身份：实例 `fresh`，四个对象全部 `partial: true`、`unknown` 为定义与依赖，字段与 `id` 照常。
- 删表重建 `orders`：`table_id` 改变；再同步后对象集合不变，`orders` 的引用号改变，`id` 与字段取新表的值。
- 没有任何授权、未登记：作业 `failed/permission_denied`，停在协商；实例 `untrusted`，可见对象为空。过期令牌：`failed/auth`，同样 `untrusted`。
- 暂停容器：作业 `failed/transient`，停在协商（调用时限 5 秒到期）；实例仍可信，状态 `stale`，124 个对象仍可见。

作业摘要原文：

```text
admin run: {"bytes":10593,"category":null,"details":0,"duplicates":0,"mode":"full","objects":124,"pages":8,"phase":"commit","probes":0,"retries":0,"seq":1,"state":"completed"}
run as idle: {"bytes":0,"category":"permission_denied","details":0,"duplicates":0,"mode":"full","objects":0,"pages":0,"phase":"capabilities","probes":0,"retries":0,"seq":1,"state":"failed"}
run as ghost: {"bytes":0,"category":"permission_denied","details":0,"duplicates":0,"mode":"full","objects":0,"pages":0,"phase":"capabilities","probes":0,"retries":0,"seq":1,"state":"failed"}
run as expired: {"bytes":0,"category":"auth","details":0,"duplicates":0,"mode":"full","objects":0,"pages":0,"phase":"capabilities","probes":0,"retries":0,"seq":1,"state":"failed"}
run with Unity Catalog paused: {"bytes":0,"category":"transient","details":0,"duplicates":0,"mode":"full","objects":0,"pages":0,"phase":"capabilities","probes":0,"retries":0,"seq":3,"state":"failed"}
```

## 门禁

- 命令：`python3 scripts/check.py`，2026-12-18 在最终源码上运行，退出码 0，九个阶段全部通过。此后只做了变异核对（已还原）与本文件的补充。
- `test_harness.py` 15 项通过；`check_specs.py` “规格检查: 67个切片，0个错误”；`cargo fmt --all --check` 无差异；`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 无告警。
- `cargo test --workspace --all-features --locked`：39 组结果全部 `ok`，合计 294 通过、0 失败、46 忽略。被忽略的是需要本机 PostgreSQL、Docker 或 Doris 的测试，其中 H6105、H6106 已按上文单独运行并通过。
- 060 回归：门禁之外另行重跑 `external_entries`（H6005，通过，约 23 秒）与 `gravitino_live`（H6006，真实 Gravitino 2.0.0 与 Doris 4.1.3，通过，约 64 秒），两个测试文件的断言未改。其余被忽略的既有切片测试本次未重跑。
- `cargo doc --workspace --no-deps --locked` 生成成功；`check_split.py` 6 项、`check_tls.py` 6 项、`check_console.py` 9 项通过。
- 本文件写入前的第一次门禁运行在 `check_specs.py` 处失败（缺少 `evidence.md`），补上后重跑通过。
- 远端 CI 未运行。

## 未验证项

- 托管版（Databricks）：只按公开文档核对差异，未连接任何工作区。其专有表类型、`FOREIGN` 目录、行过滤与列掩码、公网端点均未验证；端点地址策略仍是 060 的私网与回环（U8）。
- 令牌交换、OAuth 与外部身份提供方。测试用服务端私钥自签令牌，只验证了服务对令牌的授权结果与过期处理；令牌刷新不在范围内，凭据过期后需要运维更换。
- OPA 等其他授权后端；只验证了默认的 Casbin。
- HTTPS 上的真实 Unity Catalog。TLS 校验只用 060 测试内的临时 CA 与回环服务核对过。
- 0.8.0 以外的版本。服务没有版本接口，适配器无法在线拒绝未实测的版本。
- `MANAGED` 表在真实服务上的同步（0.8.0 建表 500，只用预置样本的形状做了映射测试）；`MATERIALIZED_VIEW`、`STREAMING_TABLE` 在真实服务上建不出来，跳过分支只在脚本化远端上核对。
- 大规模目录：单个 Schema 上万张表时的同步时长与预算，一页超过 4 MiB 的应答。H6106 最大为 120 张单列表。
- H6106 没有做变异核对。
- 远端 CI：未在本机运行，推送后由仓库工作流执行。

## 2026-12-22 决策落地

- owner 于 2026-12-22 按推荐批准 U1—U8；`spec.toml` 状态由 `draft` 改为 `implemented`。状态核对的依据是以上各节记录的实际命令与结果，本次没有重跑 H6101—H6106。
- 命令：`python3 scripts/check_specs.py`（Python 3.12.5），结果：`规格检查: 69个切片，0个错误`，退出码 0。
- 未运行：完整门禁 `python3 scripts/check.py` 由验收官统一运行，本次没有运行。

## 2026-12-22 合同文字更正

- `spec.md` 第 179 行原写 `metric catalog list`，该命令不存在：CLI 的 `catalog` 子命令只有 `register`、`dependents`、`sync`、`external`（`crates/metric-cli/src/model.rs` 的 `Catalog`），列出可见模型的命令是 `metric model list`（同文件 `Model::List`）。已改为 `metric model list`，只更正命令名，行为与判定不变。
- 同一处文字在 `docs/operations.md` 第 318 行已由 T5 更正；本文件此前的历史记录不改写。
- 命令：`python3 scripts/check_specs.py`，结果：`规格检查: 69个切片，0个错误`，退出码 0。未运行：完整门禁、H6101—H6106。
