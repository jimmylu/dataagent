# 架构复盘验证记录

2026-12-15，提交 `ec527ca98b7a19a377805ea0589284b0fd8650f1`。Darwin x86_64，Rust 1.98.1，DataFusion 55.2.0，Python 3.14.8。此次仅走查与归档，未改 Rust、测试、依赖、许可或 038 规格。

## 范围与门禁

- `git diff ec9eb0c...HEAD --shortstat` 显示 035a 之后改动 45 个文件。`git log ec9eb0c..HEAD --oneline` 包含 `5e19489`、`ec527ca`。用 `git show --format= --name-only` 分别统计 `/src/` 下的 `.rs` 文件。全仓规模用 Python `Path('crates').rglob('*.rs')` 逐文件 `splitlines()` 统计。`git log --format= --name-only -- 'crates/*/src/*.rs'` 统计历史变更，`backend/emitter.rs` 出现 15 次、`backend/requirements/expression.rs` 14 次。历史频次仅用于选择走查重点。
- `python3 scripts/check.py` 六阶段退出 0。8 项 Python、39 份切片规格、格式、Clippy、237 项 Rust 测试和文档构建通过。14 项容器测试默认跳过。本地日志 `.artifacts/m6-review-check.log`。`gh run list --limit 1 --json number,status,conclusion,headSha` 确认基线 Quality #47 成功。
- `cargo test --workspace --all-features --locked -- --list` 列出 251 个测试实例。追加 `--ignored` 列出 14 个。用 Python `tomllib` 读取 `specs/*/spec.toml`，242 条映射共 219 个不同的文件与测试名组合。按测试短名交叉核对，240 条映射到 Rust，另外两条对应 Python。36 条指向被忽略的测试，其中 `executes_doris_candidates` 对应 22 条。`closing_sum_merge_state` 在两个 Rust 测试程序各运行一次。短名匹配不能证明某一业务分支被执行，`scripts/check_specs.py:38` 目前只检查测试名子串是否存在。
- 沿用 [037 本机验收](../../../specs/037-semi-additive/evidence.md)。用 `rg -c ' MATCH$' .artifacts/037-strict.log` 复核 107 例匹配，`rg -c ' WIRE_MISMATCH' .artifacts/037-strict.log` 有 50 条原始协议差异，`rg -c ' CLI HTTP MATCH$' .artifacts/037-query.log` 有 49 个业务计划匹配。本次没有重新启动容器或执行远端数据库操作。
- `cargo deny --frozen check advisories` 使用 0.20.2 默认配置和本机离线公告库，退出 1。`chrono 0.4.45`、`chrono-tz 0.10.4`、`humantime 2.4.0` 被标记为 `unmaintained`。见 `.artifacts/m6-review-deny.log` 与[原依赖记录](../../../specs/001-semantic-compile/dependencies.md)。`cargo audit --version` 显示未安装，未执行在线审计。停维提示不代表已证实的可利用漏洞。

## 离线复现

通过 `target/debug/metric compile --request -` 运行。均在内存修改 `crates/metric-doris/src/models/inventory_snapshots.json` 的副本，不写入模型目录。

1. 日期维度。仅替换 YAML 的 `expr: snapshot_day`。对照查询为 `SELECT snapshot_day, MEASURE(stock) AS units FROM inventory_metrics GROUP BY snapshot_day`，实验查询为模板原文。

| 表达式 | 对照退出码 | 期末退出码 |
|---|---:|---:|
| `snapshot_day` | 0 | 0 |
| `DATE_TRUNC('day',snapshot_day)` | 0 | 0 |
| `DATE_TRUNC('day',DATE_TRUNC('day',snapshot_day))` | 0 | 2 |
| `DATE_TRUNC('day',DATE_TRUNC('month',snapshot_day))` | 0 | 2 |
| `CASE WHEN approved=1 THEN snapshot_day END` | 0 | 2 |

后三行均报 `INVALID_QUERY/query_bind`，路径 `/query`。重复日截断保留日粒度，月桶再截日为反例，CASE 的支持范围待确认。

2. 许可变体。按 `models.rs:75` 的规则，用 Python 生成原始区域、闰日截止、区域空集、全局空集、全局五个请求。先保留原始模板，再仅将模板下界从 `2024-02-28` 改为 `2024-02-27`，派生规则保持不变。分别编译并对 `logical_plan.text` 去重，结果为 5 和 3。两次空集替换退化为原查询。这是对模板漂移的模拟，未修改生产清单，未用调试文本替代执行许可判等。

3. 响应体积。保留库存模板的 catalog 和视图名。定义和请求生成方法如下，使用 Python 紧凑 JSON，记录 CLI 标准输出字节数，含换行。

```python
import json
import subprocess
from pathlib import Path

request = json.loads(Path("crates/metric-doris/src/models/inventory_snapshots.json").read_text())
expr = "SUM(quantity)"
for depth in range(6):
    expr = f"({expr} + {expr})"
request["metric_view"]["definition"] = (
    "version: 0.1\nsource: inventory_snapshots\nmeasures:\n"
    "  - name: stock\n    expr: " + expr + "\n"
)
for count in (1, 8, 32):
    fields = ", ".join(f"MEASURE(stock) AS total_{index}" for index in range(count))
    request["query"] = f"SELECT {fields} FROM inventory_metrics"
    body = json.dumps(request, separators=(",", ":")).encode()
    result = subprocess.run(["target/debug/metric", "compile", "--request", "-"],
                            input=body, capture_output=True, check=True)
    print(count, len(body), len(result.stdout), result.stdout.count(b"sum("))
```

| 投影数 | 请求字节 | 响应字节 | `sum(` 出现次数 |
|---:|---:|---:|---:|
| 1 | 1,800 | 3,048 | 1 |
| 8 | 1,989 | 22,200 | 1 |
| 32 | 2,659 | 87,908 | 1 |

本次只测了编码体积，未运行 release 基准、负载测试、内存剖析或跨引擎差分。未把调试构建的运行时间作为性能依据。
