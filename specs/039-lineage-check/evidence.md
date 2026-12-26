# 039 验收记录

基线 `c896858`，Darwin x86_64，Rust 1.98.1，临时 PostgreSQL。未增加依赖。

## 失败证据与专项

- `cargo test --workspace --all-features --locked --lib --test model -- validates_snapshot restricts_access validated_model_reuse` 通过 3 项。
- 同一工作区选项下，`--test catalog -- lineage_commands` 在旧命令上返回 `INVALID_REQUEST`，`--test model -- lineage` 因缺少 `lineage` 和 `trace_query` 编译失败。`--lib -- change_check` 初次缺 `prepare` 和 `compare`，`--test catalog -- --include-ignored postgres_lineage` 初次将悬空声明当作未知字段。补测表列映射时 `table.name` 为 null，已增加完整有序映射。
- `cargo test --workspace --all-features --locked --lib -- change_check` 通过。H3903 包含 Decimal 精度、可空性、未选维度、模型过滤、旧查询失效路径和非法声明。
- `cargo test --workspace --all-features --locked --test model --test catalog -- --include-ignored --nocapture` 通过 8 项。H3901、H3902 覆盖重用 CTE、JOIN 键、过滤、UNION 列位置、行集、多级引用、HAVING、排序别名和库存分析键。H3904 通过真实 CLI、HTTP 和两个临时 PostgreSQL 实例验证固定版本、跨层权限、悬空、自环、并发环、反向影响、旧指针和重启。删除 `warehouse` 后报告指向该维度，保留原查询保存被拒绝。
- 升级测试用无声明快照恢复格式 1 约束并移除索引，验证新服务拒绝旧格式，再执行 `upgrade-039.sql` 并成功重放原创建请求。未在生产库、历史二进制或不同 PostgreSQL 大版本上运行。

## 共同门禁

`python3 scripts/check.py` 六阶段退出 0。Python 9 项通过，47 个切片规格零错误，格式、严格 Clippy 与 rustdoc 通过。Rust 254 项通过，0 失败，16 项默认跳过，其中两项 PostgreSQL 已在专项运行。`git diff --cached --check` 通过。039 未运行 Doris、远端 CI 或性能压测。
