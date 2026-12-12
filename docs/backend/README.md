# Metric View Rust Backend

Rust语义层工程。当前交付工程harness与API/CLI骨架，指标编译、执行和模型管理尚未实现。[001语义编译切片](specs/001-semantic-compile/spec.md)已有编译器核心（定义体/catalog/查询绑定、MEASURE展开、类型化逻辑计划）：定义体采用Spark metric view 0.1的YAML结构，source为表名，物理表元数据由请求内独立的catalog文档提供；source写SQL尚未支持。H101—H107、H111通过，H110的分组/排序核心已由编译器测试覆盖；目前为draft，H108—H110的API/CLI部分及compile入口待实现。依赖选择及语义差异见[计算基座记录](specs/001-semantic-compile/dependencies.md)。

## 开始

需要Rustup、Python 3.11+、Git。仓库固定Rust 1.98.1；Cargo.lock固定依赖。

```bash
python3 scripts/check.py
cargo run --locked -p metric-cli -- --help
cargo run --locked -p metric-cli -- serve --bind 127.0.0.1:8080
```

`GET /healthz`为进程存活；`GET /readyz`当前返回503，表示语义引擎尚未配置。没有伪装成功的compile接口。

[当前范围](docs/PROJECT.md) · [SDD流程](docs/engineering/sdd.md) · [工程验证](docs/engineering/harness.md) · [首个切片](specs/000-harness/spec.md) · [研究与选型](docs/research/2026-12-11-ai-coding-harness.md) · [实际验证证据](specs/000-harness/evidence.md)

CI配置位于.github/workflows；没有推送到远端前，不能将本地通过称为GitHub CI已通过。参考源码def/及虚拟环境不属于工程仓库。
