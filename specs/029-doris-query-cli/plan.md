# 设计与验证

1. 从 028 复跑 CLI、编译合同和只读执行测试，先写失败的子进程与编码测试。用 Docker 本机临时容器单独验收，默认测试不连接外部服务。
2. `metric-cli` 仅在 `query` 读取部署变量，复用 `compile::Inputs::load`、`LocalReader::bind_items` 和 `BoundReader::execute`。同步 CLI 在调用线程完成一次查询。解析、配置、许可和执行错误仅映射稳定机器码。输出前完成整批编码和 JSON 序列化。
3. `metric-doris` 利用已有 Arrow 类型和日期转换提供可复用编码。沿用锁定的 Serde 解析配置，UUID v4 生成关联标识，测试复用 014 已锁定的 mysql 和 DataFusion 夹具，核查依赖树和 Cargo.lock。
4. 复用 [028 的明细与实际 SQL](../028-doris-execution-policy/results.txt)。逐列对照价格 8.5000、金额 2.006、精确去重 2，空集 NULL、NULL、0，分类 1、2、NULL 的价格 16.6667、5.0000、NULL。证明行数或字节超限时 stdout 为空。
5. 运行专项、真实容器和 `python3 scripts/check.py`，记录错误、限制及未执行项。030 再处理 HTTP、身份与取消。
