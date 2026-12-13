# Metric View Rust Backend

Rust语义层工程。[001语义编译切片](specs/001-semantic-compile/spec.md)提供HTTP与离线CLI入口，将Spark metric view 0.1结构的YAML定义、请求内catalog和PG查询编译为DataFusion类型化逻辑计划。`source` 接受表名和[受限的 SELECT](specs/002-sql-source/spec.md)，支持显式列投影、别名、WHERE 和一次 INNER 或 LEFT 等值 JOIN。当前不执行数据查询，不持久化模型。H101—H111已通过[本地验收](specs/001-semantic-compile/evidence.md)。依赖选择、语义差异与3项传递依赖停维风险见[计算基座记录](specs/001-semantic-compile/dependencies.md)。

## 开始

需要Rustup、Python 3.11+、Git。仓库固定Rust 1.98.1；Cargo.lock固定依赖。

```bash
python3 scripts/check.py
cargo run --locked -p metric-cli -- --help
fixtures=crates/metric-cli/tests/fixtures
cargo run --locked -p metric-cli -- compile --request "$fixtures/request.json"
cargo run --locked -p metric-cli -- compile --name sales_metrics \
  --metric-view "$fixtures/metrics.yaml" --catalog "$fixtures/catalog.json" \
  --query - < "$fixtures/query.sql"
cargo run --locked -p metric-cli -- serve --bind 127.0.0.1:8080
```

`--request -`和`--query -`从stdin读取。HTTP使用`POST /v1/compile`，以`application/json`发送同一份`request.json`。`GET /healthz`报告进程存活。服务启动前会编译本地样例，成功后`GET /readyz`返回200并仅声明`compile`能力。

[当前范围](docs/PROJECT.md) · [SDD流程](docs/engineering/sdd.md) · [工程验证](docs/engineering/harness.md) · [首个切片](specs/000-harness/spec.md) · [研究与选型](docs/research/2026-12-11-ai-coding-harness.md) · [实际验证证据](specs/000-harness/evidence.md)

CI配置位于.github/workflows；没有推送到远端前，不能将本地通过称为GitHub CI已通过。参考源码def/及虚拟环境不属于工程仓库。
