# 计划

实现基线为 060 的提交。先写验收并看到因缺实现而失败，再写最小实现。

## 模块

| 模块 | 职责 | 依赖 |
|---|---|---|
| `crates/metric-providers/src/transport.rs` | 增加协议区分（`Accept` 与成功应答外形）与查询参数；其余规则不动 | 无新增 |
| `crates/metric-providers/src/unity.rs` | `CatalogProvider` 实现：协商、Schema 与表的列举、令牌游标、详情与 ID 核对 | `metric-catalog::provider` |
| `crates/metric-providers/src/unity/record.rs` | 表描述到 `ObjectRecord` 的纯映射：类型、字段、定义、依赖、仅浏览、对象缺陷 | `serde_json` |
| `crates/metric-providers/src/config.rs` | 按 `kind` 校验并组装两种实例；`unity` 的 `binding` | 无新增 |
| `crates/metric-api/src/catalog/external.rs` | 投影补充 `id`、`version`、`definition`、`dependencies`、`partial` | 无新增 |
| `crates/test-support/unity.rs` | 脚本化的 Unity Catalog 响应：元存储、目录、Schema、表描述、令牌分页、授权值、按目标覆盖 | `test-support/http.rs` |
| `crates/metric-cli/tests/catalog/governance/external/unity.rs` | H6105、H6106，作为 `external.rs` 的子模块复用其夹具。H6005 不改：`kind` 为 `unity` 而带 `metalake` 的样本在新规则下仍然无效 | 无新增 |

不新增 crate，不新增第三方依赖。`metric-catalog`、`metric-client`、`metric-cli`、`metric-server` 的产品代码不改。

## 数据流

1. 启动：`metric-server` 读配置 → 按 `kind` 构造 `GravitinoProvider` 或 `UnityProvider` → 登记实例（060 的路径）。
2. 同步：引擎协商 → 对每个范围根列命名空间与对象 → 适配器请求 `schemas`、`tables`（带 `max_results`、`include_browse`、`page_token`）→ 列表项映射为完整记录、部分可见记录或摘要 → 引擎对摘要与部分可见记录补读详情 → 提交。
3. 读取：`GET …/objects` 经 059 的已提交投影与可见性判定，输出补充后的键。

## 风险与验证

- 泛化传输层改坏 Gravitino：H6002（060）原样保留并通过；H6102 另外钉住两种协议的 `Accept` 与成功判定。
- `binding` 算法变化使已登记的 Gravitino 实例被迫升代：H6104 钉住基准配置的摘要与 060 相同。
- 把同名的新对象当成旧对象：详情核对 `table_id`；H6103、H6105、H6106 覆盖删表重建。
- 单个坏对象拖垮实例：对象缺陷走摘要加详情 `malformed`；H6103 与 H6105 断言其余对象照常提交。
- 仅浏览身份泄露或误判：部分可见记录的定义标为未知；H6105、H6106 断言没有 `definition` 键且 `unknown` 列出它。
- 外部 Metric View 混入本地模型：H6105 在同步前后对比本地列表。
- 远端令牌被当作可信输入：游标只做长度与 UTF-8 检查并原样回传，循环由引擎的令牌重复检测兜底；H6103 覆盖空串与超长令牌。
- 真实服务与接口描述不一致：H6106 以实测为准，差异写入证据。

## 验证命令

```sh
cargo test --locked -p metric-providers
cargo test --locked -p metric-cli --test catalog unity_entries -- --ignored --nocapture
cargo test --locked -p metric-cli --test catalog unity_live -- --ignored --nocapture
cargo test --locked -p metric-cli --test catalog external_entries -- --ignored --nocapture
python3 scripts/check.py
```
