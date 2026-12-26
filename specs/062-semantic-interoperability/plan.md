# 计划

实现基线为 061 的提交。先取得两侧的实际执行结果，再据此写规则与验收；评估器核心写在正式测试之前，期望值在运行前按设计与两侧输出手写，红灯状态由变异核对补证（见证据的流程说明）。

## 模块

| 模块 | 职责 | 依赖 |
|---|---|---|
| `validation/interop/` | 差分用例、Spark 参考结果、生成参考结果的脚本与依赖锁定。不进门禁 | PySpark 4.3.0（仅重跑时） |
| `crates/metric-interop/src/document.rs` | 把 YAML 或 JSON 文本读成受限的树：拒绝锚点、别名、tag、多文档、重复键，限制长度、嵌套与节点数 | `yaml-rust2` |
| `crates/metric-interop/src/rules.rs` | 规则目录：标识、种类、适用格式、摘要、对应的差分用例 | 无 |
| `crates/metric-interop/src/expression.rs` | 表达式与 SQL 来源对照已验证集合，推算标度上界 | `datafusion` 的 SQL 解析器 |
| `crates/metric-interop/src/unity.rs` | Metric View 的版本与结构规则、草稿生成、草稿的本地校验与路径回映 | `metric-compiler` |
| `crates/metric-interop/src/ossie.rs` | Ossie `0.2.0.dev0` 的结构规则、方言选择与字段引用 | 无新增 |
| `crates/metric-interop/src/lib.rs` | 请求、判定、条目与 `assess` | 上述模块 |
| `crates/metric-api/src/lib.rs` | `POST /v1/interop/assess`；请求体读取与并发名额同 `/v1/compile` 共用 | `metric-interop` |
| `crates/metric-client/src/lib.rs` | `Client::assess` 与应答外形校验 | 无新增 |
| `crates/metric-cli/src/{main.rs,input.rs}` | `metric assess` 的两种输入方式 | 无新增 |

新增 crate `metric-interop`：评估器有独立职责，不属于编译器（不改变本地语义），也不属于传输层。它依赖 `metric-compiler` 做草稿校验，反向没有依赖。

没有新增第三方 crate。`yaml-rust2 0.13.2`（关闭默认特性）已是 `metric-compiler` 的直接依赖，这里用它取得带事件的 YAML 解析，以便区分引号标量、发现锚点、别名、tag 与重复键；`datafusion`（SQL 解析）与 `serde` 也是工作区已有依赖。`Cargo.lock` 只增加 `metric-interop` 自身和它在 `metric-api` 的引用。

## 数据流

1. 请求体 → `AssessRequest::from_json`（形状与未知键）→ `document::read`（受限树）。
2. 按 `format` 进入 `unity::assess` 或 `ossie::assess`：结构规则产生条目，表达式交给 `expression::check`。
3. Metric View 且没有 `divergent`/`unsupported` 的结构问题时构造草稿；有 `catalog` 则经 `metric_compiler::validate_model` 校验。
4. 按条目种类归并判定；仅 `equivalent` 返回草稿。

## 风险与验证

- 规则是臆测而不是事实：H6201 把每个用例的对照类别钉在提交的参考结果上；H6202 要求评估器的规则集合与类别互相一致，并把判为等价的草稿在本地实际执行后与参考结果比较。
- 把没执行过的写法判为等价：白名单之外一律 `expression.unverified`；H6202 断言 `equivalent` 的用例类别只能是相同或两侧都报错。
- 草稿与原文不等价（转义出错）：`quoted_text_round_trips` 覆盖引号文本的往返；H6202 执行草稿。
- 规则目录、文档与样本各说各话：H6205 逐行核对。
- 新入口改坏编译入口：`/v1/compile` 的既有测试不改并通过；H6206 断言 `/readyz` 不变。
- 参考结果过期：`validation/README.md` 记录重跑命令与依赖锁定；证据记录各文件的 SHA-256。
- 文档解析成为攻击面：长度、嵌套、节点数有上限，锚点与别名被拒绝；H6203 覆盖每一种读取错误。

## 验证命令

```sh
cargo test --locked -p metric-interop
cargo test --locked -p metric-api --test assess
cargo test --locked -p metric-api --lib assess_shares_compiler_capacity
cargo test --locked -p metric-client --lib assess_responses_are_validated
cargo test --locked -p metric-cli --test assess
python3 scripts/check.py
```
