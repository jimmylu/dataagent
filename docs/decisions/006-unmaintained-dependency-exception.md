# ADR-006 发布前停维传递依赖的书面风险例外

已接受 · 2026-12-22 · 决定人 owner · 依据 `docs/research/2026-12-22-unmaintained-deps-recheck.md` 第 7 节 (c)（本地分支 `jimmylu/deps-recheck`，提交 `255c655`，已合入 `main`）

## 背景

`Cargo.lock` 中三项传递依赖带有 RustSec `informational = "unmaintained"` 公告。三项都不是漏洞：最近一次扫描 401 个依赖，没有任何 `vulnerability` 条目，`cargo audit` 与 `cargo deny` 的结果一致。风险是"将来出现缺陷时无人修复"，不是"现在有缺陷"。

`dependency-security` 工作流在 2026-12-15 的提交 `2080809` 从 `cargo audit --file Cargo.lock` 收紧为 `--deny warnings`，三项停维警告因此从 `3 allowed warnings` 变成失败。2026-12-21 的定时运行 50780600378 在提交 `3e7f0ed` 上失败。

上游不会自行修复：三项公告的 `patched = []`，声明所有版本受影响；chrono 0.4.46 只增加了停维声明，chrono-tz 与 humantime 的仓库已归档。升级 DataFusion 56 只能去掉 humantime，chrono 与 chrono-tz 原样保留，闸门仍然是红的。没有任何 feature 开关或可选依赖路径能消除其中任何一项。发布被一个没有期限的上游条件阻塞，因此 owner 批准发布前的书面风险例外。

## 决策

Owner 于 2026-12-22 书面批准：对下列三项停维公告作发布前的风险例外，闸门调整为停维警告可见但不失败。

### 例外范围

| 编号 | 包与版本 | 类别 |
|---|---|---|
| RUSTSEC-2026-0543 | chrono 0.4.45 | `informational = "unmaintained"`，无修复版本 |
| RUSTSEC-2026-0555 | chrono-tz 0.10.4 | 同上 |
| RUSTSEC-2026-0542 | humantime 2.4.0 | 同上 |

例外只覆盖这三项公告在当前锁文件版本上的停维警告，不覆盖任何 `vulnerability` 公告，也不覆盖其他包或其他版本。

### 影响面

- 三项都在 `metric-server` 的运行时依赖图中，影响所有链接 DataFusion 的 workspace 产物。
- 没有已知漏洞。三项公告都不含可利用缺陷。
- chrono：arrow、DataFusion、object_store 的日期时间转换。object_store 的公共 API 直接暴露 `DateTime<Utc>`（[object_store issue 909](https://github.com/apache/arrow-rs-object-store/issues/909)）。
- chrono-tz：时区数据库冻结在 0.10.4（2025-07-11），不再更新，命名时区的规则会逐渐偏离 IANA。生产代码只在 `crates/metric-compiler/src/sql/temporal.rs:42` 与 `sql/row.rs:101` 用 arrow 的 `Tz` 解析与校验时区名；`Tz` 内部包装 `chrono_tz::Tz`。计算期望值的用法在 `crates/test-support/oracle/`。项目会话固定 UTC、Doris 会话固定 `+00:00`，所以命名时区的实际暴露面有限。
- humantime：只被 object_store 的 `src/config.rs` 用于解析时长类配置值，不在查询路径上。

### 补偿控制

1. 保持每周 `dependency-security` 运行，照常记录三项警告与 advisory-db 提交；不改用忽略列表把它们隐藏。停维警告可见依赖 cargo-audit 的默认 `informational_warnings`：仓库里不得出现 `audit.toml` 或 `.cargo/audit.toml`，一旦有配置收窄该列表，三项警告会从日志消失，本条补偿控制即失效；`scripts/test_harness.py` 的 `test_advisory_policy` 断言这两个文件不存在（0.22.1 从仓库读取的只有 `.cargo/audit.toml`，runner 上 `$CARGO_HOME/audit.toml` 不在仓库控制内）。改成 `--deny unsound` 之后，cargo-audit 查到的 cargo-audit 与 rustsec 自身的公告也降级为警告：0.22.1 只在 deny 含 `warnings` 时才因这类自检公告报错退出。
2. 三项中任何一项出现 `vulnerability` 类别的公告时，例外立即失效，重新评估。
3. 每次依赖变更后运行 `cargo deny check advisories` 交叉复核，并把结果写入切片 evidence。
4. 不新增对这三项的直接依赖；`Cargo.lock` 变更需要评审。
5. 若将来在生产路径启用命名时区，增加与 Doris 的夏令时边界对照测试。
6. 跟踪 [arrow-rs#9183](https://github.com/apache/arrow-rs/issues/9183)、[datafusion#23568](https://github.com/apache/datafusion/issues/23568)、[object_store#909](https://github.com/apache/arrow-rs-object-store/issues/909) 的状态。

### 复审时点（取最早发生者）

1. DataFusion 发布不再依赖 chrono 与 chrono-tz 的版本。
2. object_store 发布移除 chrono 公共 API 的 breaking release。
3. 固定日期 2027-03-22。
4. 三项中任何一项出现新的 `vulnerability` 公告。

### 闸门调整

- `.github/workflows/security.yml` 的审查命令从 `cargo audit --file Cargo.lock --deny warnings` 改为 `cargo audit --file Cargo.lock --deny unsound`。cargo-audit 固定 0.22.1 不变；不用 `--ignore`，不加忽略列表。
- 0.22.1 的 `--deny <KIND>` 只接受 `warnings`（任意警告）、`unmaintained`、`unsound`、`yanked`，没有单独的 notice 项。所以"停维放行、其余仍拒绝"在 0.22.1 里能做到的最窄形式是 `--deny unsound`：unsound 警告仍导致失败，unmaintained、notice 与 yanked 警告逐条打印但不导致失败。
- 效果：三项停维警告仍逐条出现在工作流日志里，结尾为 `warning: 3 allowed warnings found`。停维信号没有被隐藏，只是从"拒绝"改为"记录"。

### 退出条件

- 上游去掉 chrono 与 chrono-tz，或 object_store 发布移除 chrono 公共 API 的 breaking release。
- 退出条件触发后须按复审时点复审，由 owner 决定缩小或解除例外。本例外不自动解除。

### 发布后独立切片

"升级 DataFusion 56"排为发布后的独立依赖升级切片。它只去掉 humantime（RUSTSEC-2026-0542），把例外范围从 3 条缩小到 2 条，不解除本例外。复查已确认的工作量是 4 个文件、4 处编译错误，测试未运行，时间与 Decimal 语义变化需逐切片回归并运行 `scripts/check.py`。

## 备选与代价

等上游会让发布等待一个没有期限的条件，并在闸门保持 `--deny warnings` 的情况下长期红灯。发布前升级 DataFusion 56 只能去掉 3 条中的 1 条，做完仍需本例外，且测试未运行，无法给出可信工期。保持 `--deny warnings` 并不增加安全性：三项都不是漏洞。

代价是停维、notice 与 yanked 警告不再使 `dependency-security` 失败（0.22.1 的参数粒度所限），以及三项公告无修复版本期间"将来出现缺陷时无人修复"的风险由 owner 书面接受。补偿控制与复审时点用于限制这个代价。

## 验证条件

本机用 cargo-audit 0.22.1 和本机 advisory-db 提交 `52ec8d5`（1,667 条公告，401 个依赖）实测三条命令，命令与完整输出见 [043 验收记录](../../specs/043-doris-service-acceptance/evidence.md)。

| 命令 | 退出码 | 停维警告 |
|---|---|---|
| `--deny warnings`（改动前） | 1 | 3 条，`error: 3 denied warnings found!` |
| `--deny unsound`（改动后） | 0 | 3 条仍逐条打印，`warning: 3 allowed warnings found` |
| `--deny unmaintained` | 1 | 3 条，`error: 3 denied warnings found!` |

第三条证明闸门没有失效：停维警告仍可被拒绝。CI 上的结论要等改动合并并推送后由 workflow 给出。
