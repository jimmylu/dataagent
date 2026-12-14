# 026 验收记录

2026-12-14。Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0。沿用[完整请求](../../crates/metric-cli/tests/fixtures/temporal_filter.json)的 PostgreSQL 方言和语义 profile，未新增依赖。

## 基线与失败

- `cargo test --workspace --all-features --locked --test sql_source --test doris_execution_parity -- temporal_types time_grain` 通过 6 项。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/temporal_filter.json` 在旧版可解析，但来源 WHERE 校验拒绝日期比较，报 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/source`。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- temporal_filter emits_without_execution` 在旧版 6 项均失败。除来源错误外，定义 filter 拒绝 DATE_TRUNC，非法闰日被归为不支持的语法。实现中首次构建的字节数组与切片比较报 E0277，统一为切片后重跑同一命令，6 项通过。

## H2601—H2604

- 表名和 SELECT 来源均在 DataFusion 执行。日期分桶可判断空值，行 CASE 可按 UTC 日期比较。反向比较、布尔组合、负一微秒、闰日、1500 年和 2500 年均符合手算。非法日期、闰秒、超过六位的小数、缺少或越界的偏移、UTC 年份溢出、混型、不可见列和未开放的函数均按合同拒绝。
- `target/debug/metric serve --bind 127.0.0.1:0` 启动临时服务，用 Python 3.14 对照 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON。成功返回 HTTP 200、退出 0，输出可空 date `local_quarter` 和非空 int64 `events`。偏移改为 `-04:60` 后 HTTP 422、退出 2，`TYPE_ERROR/plan` 定位 `/query`。已结束服务。Router 和四种 CLI 输入也通过对照。
- 另用 Python 3.14 `datetime` 对照 CLI 计划，`0001-01-01 14:00:00+14:00`、`9999-12-31T09:59:59.999999-14:00`、纪元后 123 毫秒、纪元前 1 微秒及 `2024-03-01 00:00:00+05:45` 得到的 UTC 微秒分别为 -62135596800000000、253402300799999999、123000、-1、1709230500000000。
- 候选按 SQL 位置绑定纽约时区、记录日期、UTC 上界和下界，保留仅用于来源过滤的列。两种策略都拒绝所需列损失和非 UTC 会话。编译及生成候选的扫描次数为零。

## H2605—H2606

`TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 运行专项构建的集成测试。重建可用 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture`。本机镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。使用[日历明细](../../crates/metric-compiler/tests/parity/calendar.rs)与[夏令时事件](../../crates/metric-compiler/tests/parity/mod.rs)。测试驱动将 DATE 和 UTC DATETIME(6) 以规范文本绑定到占位符，后者固定六位小数，由候选 SQL 显式转换。

| 场景 | 手算、DataFusion 和 Doris 的共同结果 |
|---|---|
| 纽约季末时间范围与季度分桶 | 两种筛选均为第一季度 2 行，含结束前一微秒，排除结束时刻 |
| 纽约春季与秋季 | 23 小时区间和业务日期均为 3 行，25 小时区间和业务日期均为 4 行 |
| 回拨和 NULL | 两个当地 01:30 是两个不同时间点，NULL 单独分组，非空计数 0 |
| 负微秒和闰日 | 分别命中 1 行 |
| 空集 | 全局计数为 0，分组没有行 |

全套 81 例适配后匹配，含 13 个预期执行错误。预算、超时和取消检查通过。37 例原始协议缺少非空标记。用 Python 逐一核对[新增 11 例的 SQL、参数与原始结果](results.txt)，行值均相同，协议差异仅涉及直接计数列的非空标记，按原规则校验。

未运行 `DORIS_STRICT_WIRE=1`、远端 CI、Druid、PrestoDB 或生产部署。极端年份未在 Doris 验证，未证明任意时区和物理存储均保真。生产保留 `Unverified`，没有本地补偿执行。

## 工程门禁

`python3 scripts/check.py` 六项命令均退出 0。7 项 Python 工程测试、27 个切片规格、格式、严格 Clippy、199 项 Rust 测试和严格 rustdoc 通过。默认忽略的 1 项 Docker 测试已单独通过。另运行 `cargo fmt --all --check`、`git diff --check` 和 `python3.14 scripts/check_specs.py` 通过。

## M4 收尾复核

2026-12-14 调整[后续路线图](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)，优先推进 Doris 端到端查询，随后进入 M6、M7，最后恢复 M5。本次仅调整规划，`python3 scripts/check.py` 六项门禁再次通过，199 项 Rust 测试通过。未重跑默认忽略的 Docker 差分或远端 CI，未实施 027。
