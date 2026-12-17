# 052 验收记录

2026-12-17，基线 `bad0705`。`cargo test --locked -p metric-catalog --lib` 原有 7 项通过。

## 基线与失败测试

- `git push origin main` 后，`git rev-parse HEAD` 与 `git ls-remote origin refs/heads/main` 均为 `bad0705d3efdc64ca0c578d5ffbc274ece09942f`。`gh run view 49944950120 --json status,conclusion,url` 重试后确认[文档 CI](https://github.com/jimmylu/metric_view/actions/runs/49944950120) 成功，仅涵盖 M9 设计提交。
- 为强类型对象身份直接复用工作区已锁定的 `uuid 1.29.3`。本地包清单的 `badges.maintenance` 为 `actively-developed`。`Cargo.lock` 仅增加 `metric-catalog` 到该包的依赖关系。未新增包或启用随机生成特性，未刷新安全公告库。
- 增加用例后运行 `cargo test --locked -p metric-catalog --lib tests::domain`，退出 101。`E0432` 对应缺失的 `crate::domain`，`E0599` 对应尚未实现的 `Query::model`。

## 实施后

`cargo test --locked -p metric-catalog --lib` 通过 12 项。以下 [5 项新增用例](../../crates/metric-catalog/src/tests/domain.rs) 在最终全仓检查中全部通过。

| 验收 | 用例 | 结果 |
|---|---|---|
| H5201 | `namespace_resolution` | 一到三段按上下文解析，缺省拒绝、切换和克隆互不污染 |
| H5202 | `canonical_segments` | 每段严格执行 63 字节边界及小写 ASCII 规则，拒绝非法段数 |
| H5203 | `shared_names` | 同名跨类型与同 ID 换名均冲突，冲突后索引不残留，跨工作区和 Schema 可复用名称 |
| H5204 | `versioned_fields` | 空 UUID、非正版本、字段角色错配被拒绝，字段身份区分版本、位置和工作区 |
| H5205 | `legacy_query_names` | 两个旧入口使用 `shop.local.default` 下的同名模型，限定名仍被拒绝，跨工作区准入返回 `NotFound` |

- 系统 `python3 scripts/check_specs.py` 缺少 `tomllib`。`python3.14 scripts/check_specs.py` 检查 58 个切片，零错误。`python3 scripts/check.py` 自动选用 Python 3.14，九阶段均退出 0，含格式、Clippy、Rust 测试和文档构建。Rust 275 项通过、0 项失败、22 项默认忽略。Python 基础、进程拆分、TLS 和控制台分别通过 15、6、6、7 项。`git diff --check` 通过。
- 此次未部署服务，未运行真实 PostgreSQL、Doris、Compose、全量忽略测试或 052 远端 CI。批内唯一性不覆盖数据库并发，事务和旧库迁移留给 053。目录领域层支持解析限定名，旧 HTTP 和 CLI 仍只接收单段模型名。
