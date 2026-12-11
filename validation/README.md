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
