# 停维传递依赖复查：chrono / chrono-tz / humantime

- 复查日期：2026-12-22（本地 CST）。GitHub Actions 与 API 的时间戳为 UTC。
- 范围：只读调研。**没有修改** `Cargo.toml`、`Cargo.lock`、`crates/`，没有执行 `cargo update`，没有添加忽略项，没有打标签、推送或合并。
- 状态：研究结论，供 owner 决定是否批准发布前的书面风险例外。本文不构成例外本身。
- 证据标注：每条结论标【实测】（本机或 CI 实际命令输出）、【读文档】（一手来源原文）或【推断】（由前两者推出，尚未验证）。
- 访问日期：除特别注明外，所有 URL 的访问日期均为 2026-12-22。
- 外部检索只使用了通用包名、版本号与官方 URL；读取本项目 CI 日志与 PR 使用本仓库自身的 `gh` 权限。

## 1. 结论摘要

1. 三项都是 `informational = "unmaintained"` 的**停维公告，不是漏洞**。最近一次 CI 扫描 401 个依赖，输出里没有任何 `vulnerability` 条目，只有 3 条停维警告；本机 `cargo deny check advisories` 结果一致。【实测】
2. CI 变红的直接原因不是新公告，而是 2026-12-15 的提交 `2080809` 把 workflow 从 `cargo audit --file Cargo.lock` 改成了 `--deny warnings`。三项警告在 2026-12-14 的运行里已经存在，当时是 `3 allowed warnings`。【实测】
3. 上游不会自行修复：三项公告的 `patched = []`，声明所有版本受影响。chrono 维护者自 2026-01 起软弃用，chrono-tz 与 humantime 的 GitHub 仓库已归档；chrono 0.4.46（2026-12-10）只增加了停维声明。【读文档】
4. **升级 DataFusion 56 只能消除 humantime**（object_store 0.14.3 用内部拷贝替换了它）。chrono 与 chrono-tz 在该分支的锁文件里原样保留，`cargo deny` 仍报 2 条停维警告，`--deny warnings` 闸门仍然是红的。【实测】
5. **没有任何 feature 开关或可选依赖路径能消除其中任何一项**：三项都存在非可选依赖边，或被 DataFusion 的非可选 `arrow` 依赖无条件打开了 feature。【实测】
6. 建议：**选 (c) 书面风险例外**作为发布决定；(b) 作为发布后的独立依赖升级切片按需排期；(a) 作为例外的退出条件。理由见第 7 节。

## 2. 严格审查的实际输出

### 2.1 本机 `cargo audit`：未运行

本机没有安装 `cargo-audit`（`cargo audit --version` 返回 `error: no such command: audit`）。按任务约束没有安装新工具。`~/.cargo/bin` 中有 `cargo-deny 0.20.2`，用作交叉复核。

### 2.2 GitHub Actions `dependency-security` 最近一次运行【实测】

- 运行：[50780600378](https://github.com/jimmylu/metric_view/actions/runs/50780600378)，`schedule` 触发，2026-12-21T10:29:06Z，提交 `3e7f0ed`，结论 failure。
- 取日志方式：`gh run view --log` 与 `--log-failed` 返回空，改用 `gh api repos/.../actions/runs/50780600378/logs` 下载日志压缩包后读取。
- 步骤 `cargo audit --file Cargo.lock --deny warnings` 的输出（删去依赖树）：

```
    Fetching advisory database from `https://github.com/RustSec/advisory-db.git`
      Loaded 1667 security advisories (from /home/runner/.cargo/advisory-db)
    Updating crates.io index
    Scanning Cargo.lock for vulnerabilities (401 crate dependencies)
Crate:     chrono
Version:   0.4.45
Warning:   unmaintained
Title:     chrono is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0543
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0543
Dependency tree:
chrono 0.4.45
├── object_store 0.13.2
...
error: 3 denied warnings found!
...
Crate:     chrono-tz
Version:   0.10.4
Warning:   unmaintained
Title:     chrono-tz is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0555
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0555
...
Crate:     humantime
Version:   2.4.0
Warning:   unmaintained
Title:     humantime is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0542
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0542
...
##[error]Process completed with exit code 1.
```

- 退出码 1。输出里没有 `Warning: vulnerability` 条目，唯一的汇总行是 `error: 3 denied warnings found!`。
- 公告库提交：日志只打印 `Loaded 1667 security advisories`，**没有记录 advisory-db 的提交哈希**。访问时 GitHub 上 `RustSec/advisory-db` 的 `main` 为 `52ec8d597d85924860284d81c7d210cffe204b07`（2026-12-21T15:47:14Z）。
- workflow 固定的工具版本是 `cargo-audit 0.22.1`（[security.yml](../../.github/workflows/security.yml)）。

### 2.3 本机 `cargo deny check advisories`【实测】

在当前 worktree 运行，退出码 1，无配置文件（默认配置）。摘要：

```
error[unmaintained]: chrono is unmaintained
   ├ ID: RUSTSEC-2026-0543
   ├ Solution: No safe upgrade is available!
   ├ chrono v0.4.45                      (Cargo.lock:51)

error[unmaintained]: chrono-tz is unmaintained
   ├ ID: RUSTSEC-2026-0555
   ├ Solution: No safe upgrade is available!
   ├ chrono-tz v0.10.4                   (Cargo.lock:52)

error[unmaintained]: humantime is unmaintained
    ├ ID: RUSTSEC-2026-0542
    ├ Solution: No safe upgrade is available!
    ├ humantime v2.4.0                   (Cargo.lock:155)

advisories FAILED
```

本机 advisory-db 克隆的 HEAD 为 `5d94d31d658764648610f41b095c1408ac29fa34`（2026-12-18T23:52:29+01:00）。与 CI 结论一致：同样三项，无漏洞。

### 2.4 时间线：为什么 12-14 通过、12-21 失败【实测】

| 时间（UTC） | 事件 |
|---|---|
| 2026-09-14 | chrono 维护者在 [issue 1768](https://github.com/chronotope/chrono/issues/1768) 宣布提交 [advisory-db PR 3214](https://github.com/RustSec/advisory-db/pull/3214)。公告 `date` 字段为这一天。 |
| 2026-11-17 | PR 3214 合入（`merged_at` 2026-11-17T09:46:01Z），提交 `233155b4` 分配编号 RUSTSEC-2026-0542/0543/0555。 |
| 2026-12-14 | 运行 [49368454819](https://github.com/jimmylu/metric_view/actions/runs/49368454819) 成功。当时的 workflow 没有 `--deny warnings`，日志为 `warning: 3 allowed warnings found!`，三项 ID 与今天相同；锁文件含 314 个依赖。 |
| 2026-12-15 | 提交 `2080809`（"feat: 验收 Doris 独立服务交付、容量与故障恢复（043）"）把命令改为 `cargo audit --file Cargo.lock --deny warnings`。 |
| 2026-12-21 | 运行 50780600378 失败，`3 denied warnings found!`，锁文件含 401 个依赖。 |

也就是说：公告自 11-17 起就在库里，**变红是 12-15 收紧闸门的结果**。`--deny warnings` 的语义见 [cargo-audit 的 audit.toml.example](https://github.com/RustSec/cargo-audit/blob/main/cargo-audit/audit.toml.example)：`warnings` 会把所有 informational 类别（notice、unmaintained、unsound）都列为拒绝对象。

当前分支 `jimmylu/deps-recheck` 的 `Cargo.lock` 与 `main` 无差异（`git diff --stat main..HEAD -- Cargo.lock Cargo.toml` 为空）。

## 3. 引入路径【实测】

命令（均加 `--locked`，不写锁文件）：

```sh
cargo tree --locked -i chrono -e normal --depth 1
cargo tree --locked -i chrono-tz -e normal --depth 1
cargo tree --locked -i humantime -e normal --depth 1
cargo tree --locked -p metric-server -e normal -i <包名>
```

三项都出现在 `metric-server` 的 **normal（运行时）**依赖图里，不只是 dev 依赖。项目的 `crates/*/Cargo.toml` 里没有任何一项的直接声明，全部是传递依赖。

| 停维项 | 锁文件版本 | 直接依赖它的 crate | 引入它的 feature | 到项目的最短路径 |
|---|---|---|---|---|
| chrono | 0.4.45 | arrow-arith、arrow-array、arrow-cast、arrow-csv、arrow-json、chrono-tz、datafusion、datafusion-common、datafusion-datasource、datafusion-expr、datafusion-functions、datafusion-optimizer、datafusion-physical-expr-common、datafusion-sql、object_store | chrono 侧：`alloc,clock,iana-time-zone,now,std,winapi,windows-link` | metric-compiler → datafusion 55.2.0 → datafusion-common → chrono |
| chrono-tz | 0.10.4 | arrow-array、datafusion-functions | `arrow-array/chrono-tz`；datafusion-functions 的 `datetime_expressions` | metric-compiler → datafusion → arrow 59.3.2 → arrow-array（feature `chrono-tz`）→ chrono-tz |
| humantime | 2.4.0 | object_store 0.13.2 | 无（非可选依赖）；object_store 侧启用 `fs,tokio,walkdir` | metric-compiler → datafusion → object_store → humantime |

补充事实：

- `datafusion` 55.2.0 对 `arrow` 的依赖声明为非可选，且 `features = ["prettyprint", "chrono-tz"]`；对 `object_store` 为非可选（`default-features = false`）。来源：[crates.io API `datafusion/55.2.0/dependencies`](https://crates.io/api/v1/crates/datafusion/55.2.0/dependencies) 与本机 registry 中的 `datafusion-55.2.0/Cargo.toml`。
- `datafusion-functions` 55.2.0 的 `datetime_expressions = ["chrono-tz"]`，并包含在它的 `default` feature 里。本机 registry 的 `datafusion-functions-55.2.0/Cargo.toml`。
- `object_store` 0.13.2 中 humantime 只在 `src/config.rs` 使用（`use humantime::{format_duration, parse_duration};`），用于解析时长类配置值。本机 registry 源码。
- 项目在 `crates/metric-compiler/src/planner.rs:105` 设置 `datafusion.execution.time_zone = "UTC"`；`crates/metric-doris/src/lib.rs:166` 对 Doris 会话执行 `SET time_zone = '+00:00'`。

## 4. 上游现状

### 4.1 公告本身【读文档】

来源：advisory-db `main` 分支的原文文件（访问日期 2026-12-22）。

| 编号 | 包 | `informational` | `patched` | 原文要点 | 来源 |
|---|---|---|---|---|---|
| RUSTSEC-2026-0543 | chrono | `unmaintained` | `[]` | "The chrono crate is unmaintained; all versions are affected." 推荐替代：jiff、time | [原文](https://raw.githubusercontent.com/RustSec/advisory-db/main/crates/chrono/RUSTSEC-2026-0543.md)、[页面](https://rustsec.org/advisories/RUSTSEC-2026-0543) |
| RUSTSEC-2026-0555 | chrono-tz | `unmaintained` | `[]` | "all versions are affected" | [原文](https://raw.githubusercontent.com/RustSec/advisory-db/main/crates/chrono-tz/RUSTSEC-2026-0555.md)、[页面](https://rustsec.org/advisories/RUSTSEC-2026-0555) |
| RUSTSEC-2026-0542 | humantime | `unmaintained` | `[]` | "Because chrono is now unmaintained and humantime wraps chrono, it is also unmaintained; all versions are affected" | [原文](https://raw.githubusercontent.com/RustSec/advisory-db/main/crates/humantime/RUSTSEC-2026-0542.md)、[页面](https://rustsec.org/advisories/RUSTSEC-2026-0542) |

三条的 `url` 都指向 [chronotope/chrono#1768](https://github.com/chronotope/chrono/issues/1768)。**没有任何修复版本**，升级到更高版本号不会让公告消失。

### 4.2 三个 crate 自身的维护状态【读文档】

- **chrono**：维护者 djc 在 [issue 1768](https://github.com/chronotope/chrono/issues/1768)（2026-01-22 开，2026-11-17 关闭）宣布软弃用，原话是"inclined to wind down maintenance of chrono and chrono-tz in the coming months"，并推荐 jiff。2026-09-15 的评论："chrono, chrono-tz and humantime are still soft-deprecated and unlikely to merge any more changes." 2026-11-17 的评论确认公告由他本人提交。仓库未归档，最近提交为 `e7742ad3` "Remove Dependabot config"（2026-12-14）和 `99a1d562` "Add unmaintained notices in more places"（2026-12-10）。
- **chrono 0.4.46**：[crates.io API](https://crates.io/api/v1/crates/chrono) 显示 2026-12-10T16:37:33Z 发布，发布时间与提交 `99a1d562` 相差不到一分钟，GitHub 上没有对应的 release。【推断】0.4.46 只是带上了停维声明，不表示维护恢复。README 顶部已写明 "Chrono is deprecated and no longer maintained"，并称 chrono-tz "will also no longer receive timezone database updates"。来源：[README](https://github.com/chronotope/chrono/blob/main/README.md)。
- **chrono-tz**：仓库已归档（GitHub API `archived: true`），最后提交 2025-10-10。最新版本 0.10.4，发布于 2025-07-11（[crates.io API](https://crates.io/api/v1/crates/chrono-tz)）。维护者在 issue 1768 中确认时区数据库不再更新。
- **humantime**：仓库已归档，最后提交 `997ff566` "no longer actively developed"（2026-10-07）。最新版本 2.4.0，发布于 2026-07-02（[crates.io API](https://crates.io/api/v1/crates/humantime)）。[README](https://github.com/chronotope/humantime/blob/main/README.md) 写明不再接受新功能，推荐 jiff。

### 4.3 DataFusion / arrow / object_store 的最新版本与依赖【读文档】

来源：crates.io API `https://crates.io/api/v1/crates/<包名>` 与 `.../<包名>/<版本>/dependencies`，访问日期 2026-12-22。

| crate | 锁文件版本 | 最新已发布版本 | 发布日期 | 最新版是否仍依赖三项 |
|---|---|---|---|---|
| datafusion | 55.2.0（2026-10-07） | 56.0.0 | 2026-11-24 | chrono：仍是非可选 normal 依赖；arrow 依赖仍带 `chrono-tz` feature；object_store 要求 `^0.14.2` |
| arrow | 59.3.2（2026-10-26） | 60.2.0 | 2026-11-21 | `arrow-array`、`arrow-arith` 的 chrono 仍是非可选 normal 依赖；chrono-tz 仍是 `arrow-array` 的可选依赖 |
| object_store | 0.13.2（2026-03-24） | 0.14.3 | 2026-12-13 | 0.14.3 **不再依赖 humantime**；chrono 仍是非可选 normal 依赖（feature `clock`） |

细节：

- DataFusion 55.3.0（2026-11-17，MSRV 1.94.0）与 55.2.0 的依赖声明相同：`chrono ^0.4.45` 非可选、`arrow` 带 `chrono-tz`、`object_store ^0.13.2`。**升级到 55.3.0 不能消除 humantime。**
- object_store 0.14.0、0.14.1、0.14.2 仍然依赖 humantime；只有 0.14.3 去掉了。
- DataFusion 56.0.0 的 MSRV 是 1.95.0；object_store 0.14.3 的 MSRV 是 1.95；arrow 60.2.0 的 MSRV 是 1.88。本项目 `rust-toolchain.toml` 固定 1.98.1，满足全部要求，**不需要换工具链**。

### 4.4 上游迁移进展【读文档】

| 上游 | 议题 | 状态 | 关键原文 |
|---|---|---|---|
| arrow-rs | [issue 9183 "Replace `chrono` w/ `jiff`"](https://github.com/apache/arrow-rs/issues/9183) | open，2026-11-23 最后更新 | andygrove（2026-11-17）：先接手 #11482，再逐 crate 迁移内部实现，"Switching the default and removing `chrono` are separate later decisions."；alamb："put a compatibility layer in place (e.g. a `chrono` feature that enables all the old APIs, but deprecate them)" |
| arrow-rs | [PR 11482 "feat: add `jiff` feature to resolve named timezones"](https://github.com/apache/arrow-rs/pull/11482) | **已合入** 2026-11-25 | 提供可选的 jiff 命名时区解析；这是 opt-in，不去掉 chrono |
| arrow-rs | [issue 12343](https://github.com/apache/arrow-rs/issues/12343) | closed 2026-11-19 | parquet 去掉必需的 chrono 依赖（只用于格式化 DATE/TIMESTAMP） |
| DataFusion | [issue 23568 "Consider moving from chrono (deprecated) to jiff"](https://github.com/apache/datafusion/issues/23568) | open | andygrove（2026-11-25）："The main dependency for this is arrow-rs, since chrono types appear in arrow's public API... DataFusion's own chrono usage can be migrated once arrow offers a jiff-based API." |
| object_store | [issue 909 "RUSTSEC-2026-0543: chrono is unmaintained"](https://github.com/apache/arrow-rs-object-store/issues/909) | open | 维护者 alamb（2026-12-04）："We'll remove time specific stuff from the API and use jiff internally"，计划在"next breaking release" |
| object_store | [PR 938 "replace unmaintained humantime dependency with a copy"](https://github.com/apache/arrow-rs-object-store/pull/938) | **已合入** 2026-12-05 | "removes the dependency without changing behavior, by copying the small amount of `humantime` code we use into this crate. The plan is to switch to `jiff` in the next major release." |
| object_store | [PR 908 "replace unmaintained humantime with jiff"](https://github.com/apache/arrow-rs-object-store/pull/908) | closed，未合入 | 改用 jiff 会改变可接受的时长字符串与格式化方式，因此被 #938 取代 |

结论：**上游没有给出任何时间表**。chrono 的消除顺序是 arrow-rs 先提供 jiff API（破坏性变更）→ DataFusion 跟随 → object_store 下一个 breaking release。jiff 当前最新为 1.1.1（2026-12-09），MSRV 1.85。【读文档】

## 5. 不升级 DataFusion 的消除路径（逐项核查）【实测】

依据：crates.io API 的依赖声明（`optional` 与 `kind` 字段）、本机 registry 的 Cargo.toml、`cargo tree -e features`。

| 停维项 | 非可选依赖边 | feature 开关 | 可选依赖 | 替换 crate | 结论 |
|---|---|---|---|---|---|
| chrono | `arrow-array`、`arrow-arith`（59.3.2 与 60.2.0 均为 normal、非可选）；`datafusion-common` 等 7 个 DataFusion 子 crate（55.2.0、55.3.0、56.0.0 均非可选）；`object_store` 0.13.2 至 0.14.3 均非可选 | 无。cargo feature 只能加不能减 | 无 | 不可行：依赖由上游 crate 声明 | **无法消除** |
| chrono-tz | `datafusion-functions` 的 `chrono-tz` 是可选依赖（feature `datetime_expressions`） | `arrow-array` 的 `chrono-tz` feature 由 DataFusion 对 `arrow` 的**非可选**依赖无条件打开（`features = ["prettyprint", "chrono-tz"]`），feature 统一后无法关闭 | 有，但被上面一条锁死 | 不可行 | **无法消除** |
| humantime | `object_store` 0.13.2 至 0.14.2 均非可选；`datafusion` 55.2.0、55.3.0 都要求 `object_store ^0.13.2` | 无 | 无 | 不可行，除非 fork object_store 并用 `[patch.crates-io]` 指向（不建议） | **不升级 DataFusion 就无法消除** |

唯一的消除路径是 **DataFusion ≥ 56.0.0 且 object_store ≥ 0.14.3**（0.14.2 仍带 humantime）。它只解决 humantime 一项。

## 6. dependabot 分支 `dependabot/cargo/datafusion-56.0.0` 只读评估

### 6.1 分支与锁文件【实测】

- 只读取得：`git fetch origin dependabot/cargo/datafusion-56.0.0`，未 checkout、未提交。对应 [PR #5](https://github.com/jimmylu/metric_view/pull/5)，状态 OPEN，创建于 2026-12-18，head `6abd018`。
- 分支基点是 `f7708f9`（main 的祖先）。main 之后又有 6 个提交（063 目录验收切片、文档重整、PR #8 合并），**分支落后于 main，合并前需要更新**。
- 分支相对基点只改了 5 个文件：`Cargo.lock` 和 4 个 `crates/*/Cargo.toml`（`=55.2.0` → `=56.0.0`）。

| 包 | main 锁文件 | 分支锁文件 |
|---|---|---|
| datafusion（及 31 个子 crate） | 55.2.0 | 56.0.0 |
| arrow（及 14 个子 crate，新增 arrow-cmp） | 59.3.2 | 60.2.0 |
| object_store | 0.13.2 | 0.14.3 |
| sqlparser / sqlparser_derive | 0.62.0 / 0.5.0 | 0.63.0 / 0.6.0 |
| zstd / zstd-safe / zstd-sys | 0.13.5 / 7.4.1 / 2.1.3 | 0.14.5 / 8.4.0 / 2.2.0 |
| itertools | 0.14.0 | 已移除 |
| **humantime** | 2.4.0 | **不存在** |
| **chrono** | 0.4.45 | 0.4.45（不变） |
| **chrono-tz** | 0.10.4 | 0.10.4（不变） |

- 对分支锁文件运行 `cargo deny check advisories`（在 `/tmp` 副本中）：退出码 1，**只剩 chrono 与 chrono-tz 两条停维警告**，没有新增公告。【实测】
- 结论：合并这个 PR 之后，`cargo audit --deny warnings` 仍会以 `2 denied warnings` 失败。

### 6.2 升级说明要点【读文档】

来源：[DataFusion 56.0.0 发布博客](https://datafusion.apache.org/blog/2026/11/29/datafusion-56.0.0/)、[56.0.0 升级指南](https://datafusion.apache.org/versions/56.0.0/library-user-guide/upgrading/56.0.0.html)、[arrow 60.0.0 发布说明](https://github.com/apache/arrow-rs/releases/tag/60.0.0)、[sqlparser 0.63.0 变更日志](https://github.com/apache/datafusion-sqlparser-rs/blob/v0.63.0/changelog/0.63.0.md)。

- **MSRV**：DataFusion 56.0.0 为 1.95.0。项目固定 1.98.1，不需要变更。
- **配套大版本**：arrow 与 parquet 升到 60，object_store 升到 0.14，sqlparser 升到 0.63。
- arrow 60 的破坏性变更共 24 条（[CHANGELOG 60.0.0](https://github.com/apache/arrow-rs/blob/60.0.0/CHANGELOG.md)）。与本项目相关的是 `Metadata` 类型取代 `HashMap<String, String>`（PR #10075）。
- DataFusion 56 升级指南列出约 60 个条目。与本项目使用面相关的如下：

| 变更 | 升级指南原文要点 | 项目使用面 |
|---|---|---|
| 会话时区用于混合时间戳运算 | 设置 `datafusion.execution.time_zone` 后，naive 与 aware 时间戳的比较、`IN`、`BETWEEN`、`CASE WHEN`、`IN` 子查询、`ANY/ALL` 都按会话时区解释；`Timestamp(tz) - Timestamp(naive)` 的 naive 操作数改按 aware 一侧的时区读取 | **直接命中**：项目设置了 `time_zone = "UTC"`（planner.rs:105） |
| `get_coerce_type_for_list` / `get_coerce_type_for_case_when` 弃用 | 规划器不再调用 | 未使用 |
| `LogicalPlan` 新增 `MaterializedCte` 变体；`DescribeTable` 被 `Show` 取代 | 穷尽匹配需要加分支 | 项目的匹配都有兜底分支（requirements.rs:394、emitter.rs 多处 `_ => Err(Reason::UnknownOperator)`） |
| `LogicalPlan::map_expressions` 重新推导 Projection 的 schema | 重命名类改写会改变返回计划的 schema | 项目用 `TreeNode`/`Transformed`（planner.rs 等），未见 `map_expressions`/`with_new_exprs` |
| `Field`/schema metadata 改用 arrow `Metadata` 类型 | `DFSchema::metadata` 等返回 `&Metadata` | 项目没有对 arrow `Field`/schema metadata 的使用（`.metadata()` 只在 metric-tls 出现） |
| `floor`/`ceil` UDF 输出类型改为 rescaled 类型 | `Decimal32(7,2)` 的 floor 返回 `Decimal32(6,0)` | 项目代码与测试中没有以 SQL 函数形式使用 floor/ceil |
| `date_bin` 拒绝非正步长 | 负步长现在报错 | 没有使用 `date_bin` |
| `log(base, value)` 按较宽浮点类型计算 | `log(2, float32_col)` 现在返回 Float64 | 没有使用 |
| `map_extract` / `element_at` 对不存在的键返回空列表 | 原先返回 `[NULL]` | 没有使用 |
| `TableProvider::scan` 签名变化 | 见 6.3 | `SchemaOnlySource` 实现了该 trait |
| `AggregateExec::input_order_mode()` 改为 `group_clustering_mode()` | | 只在 `tests/sql_source/average_measures.rs` 出现 `AggregateExec` |

### 6.3 实际编译结果【实测】

**(1) PR #5 的 CI**：[运行 50344948601](https://github.com/jimmylu/metric_view/actions/runs/50344948601)（push）与 [50344961919](https://github.com/jimmylu/metric_view/actions/runs/50344961919)（pull_request）在 `Shared local and CI gate` 步骤失败，`metric-compiler` 库有 4 个编译错误：

| 文件:行 | 错误 | 原因 |
|---|---|---|
| `crates/metric-compiler/src/source.rs:46` | E0053 `scan` 方法签名与 trait 不符 | `_projection: Option<&Vec<usize>>`，DataFusion 56 期望 `Option<&[usize]>` |
| `crates/metric-compiler/src/query/ranking.rs:61` | E0609 `OrderByOptions` 没有字段 `asc` | sqlparser 0.63 把 `asc: Option<bool>` 换成 `sort: Option<OrderBySort>`（[PR 2246](https://github.com/apache/datafusion-sqlparser-rs/pull/2246)） |
| `crates/metric-compiler/src/query.rs:636` | E0609 同上 | 同上 |
| `crates/metric-compiler/src/sql/row.rs:84` | E0026 `Expr::Cast` 没有字段 `array` | sqlparser 0.63 移除了 `array: bool`（0.62 的 `Cast { kind, expr, data_type, array, format }` 变为 `Cast { kind, expr, data_type, format }`） |

**(2) 本机 `/tmp` 独立副本**：`git archive origin/dependabot/cargo/datafusion-56.0.0` 导出到 `/tmp/mv_df56_exp`，运行 `CARGO_TARGET_DIR=/tmp/mv_df56_target cargo check --workspace --locked --all-targets`，退出码 101，报出**与 CI 完全相同的 4 个错误**。副本与编译产物已在复查结束后清理。

**(3) 未覆盖的部分**：编译在 `metric-compiler` 库失败后停止，`metric-interop` 与全部测试目标都没有被编译到。已知还有一处未到达的同类改动点：`crates/metric-interop/src/expression.rs:325` 的 `array: false`。测试代码里是否还有 `asc` / `array` / `scan` 相关的用法，**没有验证**。

**(4) 迁移时需要注意的语义点**【推断】：`options.asc.unwrap_or(true)` 换成 `options.sort` 后，`None` 仍是默认升序，但新增的 `OrderBySort::Using(op)`（PostgreSQL `ORDER BY ... USING <operator>`）不能简单当作升序，应显式拒绝为不支持，否则排序切片（035-ranking-top-n）的行为会改变。

### 6.4 可能影响哪些切片与测试【推断】

以下基于升级指南条目与代码检索得出，**测试没有运行**（该分支不经修改无法编译，见 6.3）。

| 切片 | 风险点 | 依据 |
|---|---|---|
| 024-temporal-types、026-temporal-filter、032-period-comparison、033-period-to-date、034-rolling-window | 会话时区变更。项目固定 `time_zone = "UTC"`，混合 naive/aware 时间戳的比较与减法现在统一按 UTC 解释；原先可能按 aware 一侧的时区或按原始值相减 | 升级指南"time zone"三节；planner.rs:105 |
| 025-time-grain、032、033、034 | 同上；另外若测试里用 `date_bin` 的非正步长会由"接受"变为"报错" | 升级指南；代码检索未见 `date_bin` |
| 009-decimal-semantics、015-decimal-arithmetic、016-decimal-ratios、010-average-measures | `floor`/`ceil` 的 Decimal 输出精度变化 | 升级指南；代码检索未见以 SQL 函数形式使用 |
| 035-ranking-top-n | `ORDER BY` 解析的 `asc` → `sort` 迁移 | 6.3 |
| 001-semantic-compile、002-sql-source、013-doris-sql-emitter 等 | `Expr::Cast` 构造方式变化 | 6.3 |
| 063-catalog-acceptance（main 上新增，分支尚未包含） | 依赖 metric-compiler，升级后需一并回归 | 分支落后 main 6 个提交 |

## 7. 三个选项与代价

### (a) 等上游

- 做法：保持现状，等 arrow-rs、DataFusion、object_store 去掉 chrono 与 chrono-tz。
- 代价：`--deny warnings` 闸门在此期间持续失败，**没有可用的上游时间表**（4.4）。如果该闸门是发布前置条件，发布会被无限期阻塞。公告不会因为时间推移而消失（`patched = []`）。
- 适用：只有当 owner 决定该闸门不阻塞发布、并且接受长期红灯时才成立。

### (b) 发布前可消除的路径与工作量

- 能消除的只有 **humantime**：升级 DataFusion 56.0.0 并使用 object_store ≥ 0.14.3。
- 已确认的工作量（6.3）：4 个文件、4 处编译错误的机械修改，另有 1 处已知未到达的同类改动。工具链不需要变更。
- 未确认的工作量：分支需先更新到 main；测试目标未编译，可能还有改动点；6.4 列出的时间与 Decimal 语义变化需要逐切片回归，并运行 `scripts/check.py`。**测试没有运行，无法给出可信工期**。
- 关键限制：**做完之后闸门仍然是红的**（剩 chrono 与 chrono-tz 两条警告），仍然需要 (c) 或调整闸门。因此 (b) 不能单独作为发布方案，只能把例外范围从 3 条缩小到 2 条。

### (c) 书面风险例外

- 做法：owner 书面批准对三项停维公告的例外，闸门在例外范围内放行。
- 代价：文档与流程成本；需要明确范围、补偿控制与复审时点。工程改动最小。
- 建议覆盖范围：

**公告编号**

| 编号 | 包与版本 | 类别 |
|---|---|---|
| RUSTSEC-2026-0543 | chrono 0.4.45 | `informational = "unmaintained"`，无修复版本 |
| RUSTSEC-2026-0555 | chrono-tz 0.10.4 | 同上 |
| RUSTSEC-2026-0542 | humantime 2.4.0 | 同上 |

**影响面**

- 三项都在 `metric-server` 的运行时依赖图中（第 3 节），影响所有链接 DataFusion 的 workspace 产物。
- 没有已知漏洞。三项公告都不含可利用缺陷，`cargo audit` 与 `cargo deny` 都没有报告任何 `vulnerability`。风险是"将来出现缺陷时无人修复"，不是"现在有缺陷"。
- chrono：arrow、DataFusion、object_store 的日期时间转换。object_store 的公共 API 直接暴露 `DateTime<Utc>`（[object_store issue 909](https://github.com/apache/arrow-rs-object-store/issues/909)）。
- chrono-tz：时区数据库冻结在 0.10.4（2025-07-11），不再更新，命名时区的规则会逐渐偏离 IANA。生产代码只在 `crates/metric-compiler/src/sql/temporal.rs:42` 与 `sql/row.rs:101` 用 arrow 的 `Tz` 解析与校验时区名；`Tz` 内部包装 `chrono_tz::Tz`。计算期望值的用法在 `crates/test-support/oracle/`。项目会话固定 UTC、Doris 会话固定 `+00:00`，所以命名时区的实际暴露面有限。
- humantime：只被 object_store 的 `src/config.rs` 用于解析时长类配置值，不在查询路径上。

**补偿控制**

1. 保持每周 `dependency-security` 运行，照常记录三项警告与 advisory-db 提交；不改用忽略列表把它们隐藏。
2. 三项中任何一项出现 `vulnerability` 类别的公告时，例外立即失效，重新评估。
3. 每次依赖变更后运行 `cargo deny check advisories` 交叉复核，并把结果写入切片 evidence。
4. 不新增对这三项的直接依赖；`Cargo.lock` 变更需要评审。
5. 若将来在生产路径启用命名时区，增加与 Doris 的夏令时边界对照测试。
6. 跟踪 [arrow-rs#9183](https://github.com/apache/arrow-rs/issues/9183)、[datafusion#23568](https://github.com/apache/datafusion/issues/23568)、[object_store#909](https://github.com/apache/arrow-rs-object-store/issues/909) 的状态。

**复审时点**（取最早发生者）

1. DataFusion 发布不再依赖 chrono 与 chrono-tz 的版本。
2. object_store 发布移除 chrono 公共 API 的 breaking release。
3. 固定日期：建议 2027-03-22（90 天后）。
4. 三项中任何一项出现新的 `vulnerability` 公告。

**闸门如何放行**（供 owner 决定，本次没有实施，也没有添加任何忽略项）：`cargo audit` 的 README 记录了 `--ignore <ID>`，但更贴合"不隐藏信号"的做法是回到 12-14 之前的形式，让停维警告以 `allowed warnings` 出现并登记在案。`--deny warnings` 目前同时拒绝 notice、unmaintained、unsound 三类 informational 警告，放行范围需要 owner 明确。

### 建议

**选 (c)**。理由：闸门变红是收紧策略造成的，不是出现了漏洞；上游没有时间表；(b) 做完也只去掉 3 条中的 1 条，仍需例外；(a) 会让发布等待一个没有期限的条件。同时把 (b) 排为发布后的独立依赖升级切片，把 (a) 写进例外的退出条件。

## 8. 未运行的命令

| 命令 | 原因 |
|---|---|
| `cargo audit --file Cargo.lock --deny warnings`（本机） | 本机未安装 `cargo-audit`，按约束没有安装。实际输出来自 CI 运行 50780600378。 |
| `cargo test`（`/tmp` 副本） | 该分支不经修改无法编译（6.3），且任务范围是只读评估。 |
| `python3 scripts/check.py` | 本次是研究文档，没有改动工程代码，不属于切片交付。 |
| `cargo update`（任何形式） | 任务禁止写回仓库。 |
| 在 dependabot 分支上提交 | 任务禁止。 |

## 9. 实际运行的命令

```sh
# 引入路径
cargo tree --locked -i chrono -e normal --depth 1
cargo tree --locked -i chrono-tz -e normal --depth 1
cargo tree --locked -i humantime -e normal --depth 1
cargo tree --locked -p metric-server -e normal -i <包名>

# 交叉复核（本机，退出码 1）
cargo deny check advisories

# CI 日志与 PR（只读）
gh run list --workflow dependency-security --limit 8
gh api repos/.../actions/runs/50780600378/logs
gh api repos/.../actions/runs/49368454819/logs
gh pr view 5 / gh pr checks 5

# 上游（只读）
crates.io API：/api/v1/crates/<包名> 与 /<包名>/<版本>/dependencies
gh api repos/chronotope/chrono/issues/1768 及评论
gh api repos/chronotope/{chrono,chrono-tz,humantime}
gh api repos/RustSec/advisory-db/pulls/3214
gh api repos/apache/arrow-rs/issues/9183
gh api repos/apache/datafusion/issues/23568
gh api repos/apache/arrow-rs-object-store/{issues/909,pulls/938,pulls/908}

# dependabot 分支（只读）
git fetch origin dependabot/cargo/datafusion-56.0.0
git show origin/dependabot/cargo/datafusion-56.0.0:Cargo.lock
git archive origin/dependabot/cargo/datafusion-56.0.0 | tar -x -C /tmp/mv_df56_exp
cargo check --workspace --locked --all-targets      # 在 /tmp 副本中，退出码 101
cargo deny check advisories                        # 在 /tmp 副本中，退出码 1，剩 2 条
```

`/tmp` 下的副本、编译产物与下载的日志在复查结束后已删除。
