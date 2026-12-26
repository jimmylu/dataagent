# 验证记录

## 环境和方法

2026-12-15，Darwin x86_64，Intel Core i9-9880H，16 个逻辑核，32 GiB 内存。Rust 1.98.1，DataFusion 55.2.0，Python 3.14。对照提交 `ec527ca` 与本次工作区共用锁文件和 Release 配置。

从 `git archive HEAD Cargo.toml Cargo.lock crates` 解出对照源码。在仓库根目录运行 `cargo build --release --locked --manifest-path .artifacts/m6-base.4DSYj5/Cargo.toml -p metric-cli --target-dir "$PWD/target"`，保留二进制为 `.artifacts/metric-ec527ca`。再运行 `cargo build --release --locked -p metric-cli` 构建工作区。编译用时受缓存影响，不作对照。

H3761 初次 `test_compile_benchmark` 因脚本尚未实现报 `ModuleNotFoundError`。实现后 `python3.14 scripts/test_harness.py` 通过 9 项，含最近秩分位数、响应内容变化及同一输入响应大小不稳定的检测。`python3.14 scripts/benchmark_compile.py --reference .artifacts/metric-ec527ca --samples 4` 冒烟通过。

```sh
for round in 1 2 3; do
  python3.14 scripts/benchmark_compile.py --binary .artifacts/metric-ec527ca --samples 30 >".artifacts/037f-base-$round.json"
  python3.14 scripts/benchmark_compile.py --reference .artifacts/metric-ec527ca --samples 30 >".artifacts/037f-new-$round.json"
done
for round in 4 5 6; do
  python3.14 scripts/benchmark_compile.py --reference .artifacts/metric-ec527ca --samples 30 >".artifacts/037f-new-$round.json"
  python3.14 scripts/benchmark_compile.py --binary .artifacts/metric-ec527ca --samples 30 >".artifacts/037f-base-$round.json"
done
```

每轮为每个版本启动一个回环 HTTP 进程。每种夹具用对照 CLI 生成预期，发送一次 HTTP 预热请求，随后分测 CLI 单并发和 HTTP 并发 1、4。每个组合 30 次，按返回 JSON 完整比较，含计划文本。CLI 每次创建进程，文件缓存可能已热。HTTP 每次创建 TCP 连接，不包括服务启动。单请求计时到收到完整响应，吞吐还包括 Python 调度和 JSON 校验。字节数取实际响应体。

峰值取 `getrusage(RUSAGE_CHILDREN).ru_maxrss`，包括对照 CLI 在内的最大单个子进程值，无法单独归因于常驻服务。未测模型复用的孤立收益、Doris 查询吞吐、慢请求、内存分配次数、多机负载或其他引擎。样本量仅用于建立本机基线，未设 CI 延迟阈值。

## 六轮结果

各列取六轮独立统计值的中位数，按 `ec527ca → 工作区` 列出。单轮数据见[原始统计](results.csv)。

| 请求 | 入口和并发 | 字节 | p50 毫秒 | p95 毫秒 | 请求每秒 |
|---|---|---:|---:|---:|---:|
| request | cli 1 | 396 | 17.060 → 16.535 | 18.111 → 17.060 | 57.9 → 59.5 |
| request | http 1 | 395 | 0.609 → 0.589 | 0.855 → 0.778 | 1454.3 → 1501.5 |
| request | http 4 | 395 | 1.304 → 1.250 | 1.712 → 1.648 | 2795.1 → 2862.2 |
| derived_measures | cli 1 | 1350 | 18.078 → 17.342 | 18.517 → 17.825 | 54.7 → 57.0 |
| derived_measures | http 1 | 1349 | 1.000 → 0.990 | 1.142 → 1.118 | 931.8 → 955.6 |
| derived_measures | http 4 | 1349 | 1.804 → 1.843 | 2.378 → 2.311 | 2016.8 → 2003.2 |
| source_cte | cli 1 | 1468 | 18.155 → 17.323 | 18.573 → 17.662 | 54.6 → 57.0 |
| source_cte | http 1 | 1467 | 0.981 → 1.002 | 1.108 → 1.118 | 947.8 → 952.1 |
| source_cte | http 4 | 1467 | 1.751 → 1.711 | 2.197 → 2.191 | 2065.2 → 2121.8 |
| rolling_events | cli 1 | 2682 | 18.188 → 17.455 | 19.224 → 18.031 | 54.1 → 56.2 |
| rolling_events | http 1 | 2681 | 1.096 → 1.077 | 1.183 → 1.205 | 865.1 → 876.9 |
| rolling_events | http 4 | 2681 | 1.869 → 1.744 | 2.318 → 2.221 | 1949.6 → 2065.3 |
| store_lines | cli 1 | 1886 | 18.160 → 17.317 | 18.988 → 18.067 | 54.2 → 56.7 |
| store_lines | http 1 | 1885 | 1.022 → 1.036 | 1.199 → 1.127 | 918.7 → 909.2 |
| store_lines | http 4 | 1885 | 1.845 → 1.696 | 2.295 → 2.138 | 1952.3 → 2097.9 |
| inventory_snapshots | cli 1 | 1114 | 18.014 → 17.205 | 18.879 → 17.706 | 54.4 → 57.5 |
| inventory_snapshots | http 1 | 1113 | 0.853 → 0.851 | 0.975 → 0.970 | 1083.2 → 1088.2 |
| inventory_snapshots | http 4 | 1113 | 1.672 → 1.601 | 2.099 → 2.002 | 2184.1 → 2281.7 |

两版共 6,480 次计时请求，全部通过 JSON 对照。相同入口、夹具的响应字节数一致。每轮最大子进程 RSS 的中位数从 15.44 MiB 变为 15.19 MiB。

六类 CLI 请求的 p50 都下降，工作区为 16.54—17.46 毫秒。HTTP 单并发 p95 为 0.78—1.21 毫秒，CTE 与滚动窗口分别增加约 0.01、0.02 毫秒。最初三轮派生度量 HTTP 并发 4 的 p95 上升约 9.9%，补测三轮并反转启动顺序后，六轮中位数下降约 2.9%。版本间的差值易受轮次影响，现有数据不足以断言稳定提速。

## 037a—037f 共同门禁

在仓库根目录运行 `python3 scripts/check.py`。最终 Rust 代码的 `.artifacts/037-recheck.log` 覆盖 9 项 Python 测试、45 个切片的规格映射、格式、Clippy、247 项 Rust 测试和文档构建，六阶段退出码均为 0。14 项默认忽略的容器测试分别执行并通过，见 [037a 严格差分](../037a-analysis-regression/evidence.md)、[037c 双入口](../037c-explicit-permits/evidence.md)和 [037e 查询控制](../037e-query-lifecycle/evidence.md)。`git diff --check` 和 `git diff --cached --check` 通过。

仅在本机验证。未运行远端 CI、独立依赖审计或部署。未改变锁文件。复盘中列出的传递依赖维护风险仍需单独跟进。
