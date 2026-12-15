# M7 整体设计核对记录

2026-12-15，基线 `fe3326a50a6254008485ad72943b738e0119a305`。[设计草案](README.md) 待人工评审。这份记录仅覆盖文档核对和既有行为回归。

## 提交与范围

- `git diff --cached --check` 和 `git diff --cached --stat` 核对阅读指引，提交仅含 `docs/blog/rust-code-reading-guide.md`。`git push origin main` 成功，`git rev-parse HEAD` 与 `git ls-remote origin refs/heads/main` 返回同一提交。
- 阅读[项目边界](../../PROJECT.md)、[路线图](../2026-12-13-semantic-compile-roadmap.md)、[架构复盘](../2026-12-15-m6-architecture-review/README.md)，对照 001、018、028—031、037、037b—037f 的规格与计划。核对编译器、显式许可、部署配置和 HTTP 查询登记。未更改任何切片状态、Rust 代码、依赖、数据或接口。

## 库存示例

用 `python3` 在内存读取[库存夹具](../../../crates/metric-doris/src/models/inventory_snapshots.json)并分别调用 `target/debug/metric compile --request -`。以下三项均退出 0，`output_schema` 与 [037 区域查询记录](../../../specs/037-semi-additive/results.jsonl) 一致。夹具本身未修改。

| 输入 | 日期范围，左闭右开 | 核对范围 |
|---|---|---|
| 原始查询 | 2024-02-28 至 2024-03-03 | 已核对历史 `closing_regions` 区域 1、2 的结果行 |
| 仅替换截止日 | 2024-02-28 至 2024-03-01 | 已核对历史 `closing_leap` 区域 1 的结果行 |
| 仅替换起始日 | 2024-02-27 至 2024-03-03 | 本次核对离线编译。执行拒绝依据为 [037c H3731](../../../specs/037c-explicit-permits/evidence.md) |

## 本地检查

- `python3 scripts/check.py` 退出 0。`.artifacts/check.log` 中六个阶段均为 `exit=0`。Python 测试 9 项通过，45 份切片规格零错误，格式、Clippy、Rust 测试和 rustdoc 通过。汇总 `test result` 行得到 247 项通过、0 项失败、14 项默认跳过。
- `git diff --check` 通过。使用 `python3` 检查设计、核对记录、项目索引和路线图中的相对链接目标文件、代码围栏及新增文档行尾空白，并用 `json.loads` 解析两段 JSON 示例，均通过。未自动检查 Markdown 锚点或渲染 Mermaid。

## 验证边界

未启动 PostgreSQL 或 Doris 容器，未运行真实数据库差分、迁移、服务压测或远端 CI 核验。草案中的版本号、发布时序、命令及验收场景只用于设计评审。M7 功能尚未实现。
