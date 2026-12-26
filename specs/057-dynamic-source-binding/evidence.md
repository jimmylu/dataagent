# 验证记录

验证按 H5701 至 H5703 分开记录。

## 环境

- 工作区 `/Users/jimmylu/orca/workspaces/metric_view/metric_view`，分支 `jimmylu/metric_view`，先执行 `git merge --ff-only origin/main` 到 `cce0f5b`（带入 054—056），再从主检出复制本切片规格。主检出未写入。
- Doris 由测试夹具启动的临时容器，构建 `doris-4.1.3-rc02-7126cf65d96`；PostgreSQL 为 `initdb` 临时实例，目录格式 5。
- 未推送、未开 PR、未运行远端 CI。

## H5701 `registered_plan_policy`

- 命令：`cargo test --locked -p metric-doris --lib registered_plan_policy`，结果通过 1 项；`cargo test --locked -p metric-doris --lib` 通过 15 项、0 失败、3 项忽略。
- 允许集合：分组聚合、全局聚合、`COUNT(*)`、精确 `COUNT(DISTINCT 列)`、纯维度分组、`LIMIT`，生成 SQL 指向 `internal.readonly_lab.sale_detail`。
- 拒绝集合：查询与定义筛选、排序、CASE 计算键、行表达式聚合参数、AVG，以及未匹配登记计划的临时 SQL，均为 `UNVERIFIED_COMBINATION`。
- 保真：粒度或列声明为不保真返回 `DataLoss`；粒度缺失、列声明集合不符在绑定时返回 `Configuration`。
- 过期：`expires_at` 已过的绑定在 `prepare_registered` 与 `preflight_registered` 都返回 `PolicyBlocked`，拒绝发生在连接之前，不访问业务数据。
- 物理身份漂移：`check_identity` 对表或库 ID 变化返回 `Schema`。
- 配置校验：`policy` 非 `bigint_v1`、`evidence` 为空、`expires_at` 非正、路径不在 `internal.readonly_lab`、表模型非 DUP、列类型非 bigint 均拒绝绑定。
- 登记绑定不开放内置计划与 047b 动态路径，返回 `Configuration`。
- 变异核对：分别放宽 Filter、Sort、Case+Predicate、算术与聚合来源数、Average 后重跑该测试，五次均失败，说明每条规则都被实际执行。
- 该测试在实现前无法编译（`bind_registered` 等接口不存在），未单独保留编译失败输出。

## H5702 `registered_permissions`

- 命令：`cargo test --locked -p metric-cli --test catalog registered_permissions -- --ignored --nocapture --test-threads=1`，结果通过 1 项，单次约 45 至 55 秒。
- 真实 Doris 上登记 `sale_detail` 与 `goods_detail` 两张非内置表；`sale_detail` 追加列后登记得到来源版本 2。
- 启动校验：策略、复核记录、有效期、合同漂移、越界路径、重复键与 33 项上限均拒绝启动。
- 来源版本隔离：部署只声明 `sale_detail` 的版本 2，引用版本 1 的模型发布返回 `BINDING_MISMATCH`。
- 两个来源使用同一绑定号 7 发布成功，核对 `metric.bindings` 两行、`metric.publications` 两行且 `source_object_id` 互不相同。
- 授权：身份 `sources` 缺少表 UUID 时，查询该来源的发布返回 `FORBIDDEN`。
- 过期：追加绑定号 8 且 `expires_at` 已过，发布返回 `POLICY_BLOCKED`，既有发布仍按绑定号 7 保留。
- 实现中发现并修复：登记合同 `name` 是字符串而非三段数组；`check_registered` 的对象参数需按文本转换 UUID；同一来源的多个绑定号必须并存，`Deployment::registered` 改为合并指纹。

## H5703 `registered_execution`

- 命令：`cargo test --locked -p metric-cli --test catalog registered_execution -- --ignored --nocapture --test-threads=1`，结果通过 1 项，单次约 49 秒。
- 合并复跑：`cargo test --locked -p metric-cli --test catalog registered_ -- --ignored --nocapture --test-threads=1`，结果通过 3 项（`registered_execution`、`registered_permissions`、054/056 遗留的 `governance::objects::namespaces::pinned_registered_table`），单次约 97 秒。
- 环境：测试夹具启动的临时 Doris 容器 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`；PostgreSQL 为 `initdb` 临时实例，目录格式 5。
- 数据：CLI 注册两张非内置表。`sale_detail` 16 行手算样例（含 NULL 分组键、NULL 度量输入、重复买家），`goods_detail` 为空表。两个模型使用同一绑定号 7 发布成功。
- 并发查询：两个线程分别提交 `sales_metrics.regional` 与 `goods_metrics.overall`，各 2 次，配额 2；四次结果都与手算值一致，`query_id`、`model`、`query_name`、`binding_version` 逐项核对。
- 手算样例与自动发射结果一致：分组 `SUM`/`COUNT`/`COUNT(*)`/精确 `COUNT(DISTINCT)` 13 组（`1→30/2/2/2`、`2→105/2/3/2`、NULL 键 `→-5/1/1/1`，其余单行桶逐条列出）；全局 `297/15/16/14`；纯维度分组 13 行。
- 空集语义：`goods_detail` 全局聚合返回 `SUM` 为 NULL、`COUNT` 与精确去重为 0；分组、维度与 `LIMIT` 查询返回零行。
- `LIMIT 5` 无序结果：断言返回 5 行、每行都属于完整分组结果且分组键互不重复，不假定固定子集。
- 重启：停止服务后重新启动，六个登记查询用新 ID 重新执行，结果与重启前一致。
- 重建表后旧发布不可执行：`DROP TABLE goods_detail FORCE` 后同名重建，轮询 `information_schema.metadata_name_ids` 确认表 ID 变化，再查询旧发布返回 `POLICY_BLOCKED`（退出码 2），`model status` 为 `failed`；同一时刻 `sales_metrics` 仍可执行。
- 撤销：撤销 `sales_metrics` 发布 1 后查询返回 `FORBIDDEN`。
- 审计：`audit list` 中四个并发查询 ID 均有 `complete`/`success` 事件，身份漂移查询有 `complete`/`failed` 事件，`sales_metrics` 发布 1 有 `revoke`/`accepted` 事件。
- 发射形状（离线核对）：`SUM` 以 `SUM(CAST(列 AS DECIMAL(38,0)))` 精确累加后 `CAST` 回 `BIGINT`，`COUNT(DISTINCT 列)` 原样发射，会话已关闭 `rewrite_count_distinct_to_bitmap_hll`，未使用近似去重。

## 本地门禁

- `python3 scripts/check.py` 退出码 0，九阶段全部通过（`.artifacts/check.log` 中九个阶段均为 `exit=0`）。
- 补充运维手册与本文件后再次运行 `python3 scripts/check.py`，退出码仍为 0，九阶段全部 `exit=0`。
- 门禁内的 `scripts/check_specs.py` 检查 63 个切片，0 个错误；`H5703` 的 `pending` 已改为 `false` 并映射到真实测试。
- `cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过。
- `cargo test --workspace --all-features --locked` 全部通过，其中 `metric-doris` 15 项通过、3 项忽略；`metric-cli` 目录测试默认跳过。
- `cargo doc --workspace --no-deps --locked` 通过；`check_split.py` 6 项、`check_tls.py` 6 项、`check_console.py` 9 项通过。
- 直接运行 `python3 scripts/check_specs.py` 会因默认 `python3` 低于 3.11 缺少 `tomllib` 而失败；`scripts/check.py` 会自动改用 `python3.14` 执行该阶段。

## 运维手册

- 路径：`docs/operations.md` 第 4 节新增 `### 动态来源绑定（057）`，第 3 节“可选开启 Doris 表注册”末尾增加指向该节的交叉引用。
- 覆盖内容：审批与 `bigint_v1` 已确认许可边界、配置字段与启动校验、授权、轮换、过期与旧发布处理、回退、核验与审计方法。示例不含凭据，未执行任何实际部署或轮换。
- 每条操作都对照实现核对，未写入未实现的能力：
  - 配置字段、32 项上限、连接与路径白名单、缺少 `discovery` 拒绝启动：`crates/metric-server/src/binding.rs`。
  - 策略、复核记录、有效期、路径、表模型、列类型与声明集合校验：`crates/metric-doris/src/registered.rs`。
  - 目录格式 5 与合同、摘要一致性：`crates/metric-catalog/src/store/registration.rs` 的 `check_registered`。
  - 计划匹配、过期在连接前拒绝、执行前复核物理身份：`crates/metric-doris/src/policy.rs`。
  - 发布取最高绑定号、预检先于提交、预检失败不写发布与绑定：`crates/metric-catalog/src/store/managed/publish.rs`。
  - 移除登记项后引用该来源的发布返回 `BINDING_MISMATCH`：`crates/metric-catalog/src/store/managed.rs` 的 `Deployment::verify` 与 `binding`。
  - 审计动作、终态与 `runtime` 字段：`crates/metric-catalog/src/store/managed/governance.rs` 与 `crates/metric-catalog/governance.sql`。
- 手册中由 H5701—H5703 实测支撑的行为：许可正反例、配置错误拒绝启动、来源版本隔离、过期阻止发布而既有发布保留、身份漂移后旧发布不可执行、撤销后不可执行、审计事件与终态。
- 手册中未实测的表述：`SUM` 溢出按执行错误处理，依据是发射 SQL 的 `DECIMAL(38,0)` 累加与错误映射，未在真实 Doris 上构造溢出样例。

## 未验证与未完成

- `bigint_v1` 的 `SUM` 溢出检查未在真实 Doris 上验证：H5703 样例不含溢出数据，溢出路径仍只有离线形状核对。
- 近似去重、排序、筛选、行表达式等拒绝路径只在 H5701 离线验证，未在真实 Doris 上执行。
- 并发只覆盖两个来源各 2 次查询的提交与结果核对，未做吞吐、容量或故障恢复验证。
- 未运行其他 Doris 版本、跨集群或生产部署。
- 运维手册未做实际部署或轮换演练，仅按实现与已通过的测试记录操作步骤。
- 未运行远端 CI。
