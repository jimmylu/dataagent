# 语法与后端语义验证

本目录保存可重复执行的探针与原始结果，不是已实现的metric_view服务。

## DataFusion

```bash
uv venv validation/.venv --python python3.12
uv pip install --python validation/.venv/bin/python -r validation/requirements.lock
validation/.venv/bin/python -I validation/run_datafusion.py
```

实际验证版本记录在datafusion-results.json；安装完成后另保存依赖锁定清单。发布包不等同def/datafusion工作树构建。

结果字段分别记录parse、plan、execute和verdict。Python接口合并了解析与规划：规划成功说明解析成功；规划失败时根据诊断识别解析错误，无法直接观测的解析成功标记inferred_pass，不声称运行了独立parser测试。

用例中的PG期望人工编写，若没有PostgreSQL执行记录，不称为PG服务端差分验证。YAML探针将字段放入相应SQL上下文执行，证明表达式基础可用，不证明完整定义编译器已实现。MEASURE和metric DDL是负向探针，原生不支持并不代表未来产品应删掉该能力。

## 三后端

参见backends目录的脚本、实际版本、原始结果和运行报告。手写的目标方言SQL只证明适配思路可行，不证明自动SQL编译器存在。

严格区分：成功、语义不一致、语法/函数不支持、环境阻塞、未执行。环境阻塞不能计为兼容通过。

## 语义互操作（interop）

[062](../specs/062-semantic-interoperability/spec.md) 的差分资产。`interop/cases.json` 是用例：一张表、87 个 Metric View 定义与查询，每个用例钉住各会话时区的对照类别和评估器应触发的规则。`interop/spark-4.3.0.json` 是 Apache Spark 4.3.0（ANSI 开启）执行这些用例的参考结果，共 94 条。本地一侧由 `crates/metric-interop/tests/differential.rs` 在门禁里执行并与参考结果比较；Spark 不进门禁。

重跑参考结果（需要 Java 17 或 21；工作目录必须是新建的空目录）：

```bash
uv venv validation/.venv-interop --python python3.12
uv pip install --python validation/.venv-interop/bin/python -r validation/interop/requirements.lock
validation/.venv-interop/bin/python -I validation/interop/run_spark.py validation/interop/cases.json /tmp/spark-4.3.0.json "$(mktemp -d)/work"
cmp /tmp/spark-4.3.0.json validation/interop/spark-4.3.0.json
```

对照类别：`same`（类型与值相同）、`same_values`（值相同，仅 Decimal 精度宽度不同）、`both_fail`（两侧执行时都报错）、`differs`（结果不同）、`reference_fails`（Spark 执行报错而本地有结果）、`local_rejects`（Spark 接受而本地拒绝定义或查询）、`reference_rejects`（本地接受而 Spark 拒绝）、`both_reject`。只有前三类能支撑“等价”的结论；增删用例时先改 `cases.json` 并重跑 Spark，再改评估规则。虚拟环境不提交。
