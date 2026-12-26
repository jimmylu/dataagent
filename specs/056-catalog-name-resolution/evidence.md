# 验证

变更前 `python3.14 scripts/check_console.py` 通过 8 项。

## 失败用例与专项

- H5601 首次运行 `cargo test --locked -p metric-compiler --lib catalog_targets` 时 `catalog_query` 尚未实现，编译失败。实现后重跑通过 1 项，覆盖限定名、列别名、字符串字面量、非法标识符、多语句与 JOIN。
- H5603 首次运行 `python3.14 scripts/check_console.py Console.test_namespace` 时 `USE SCHEMA missing` 被当作业务 SQL 发送。实现后 `python3.14 scripts/check_console.py` 通过 9 项。伪终端与批处理验证默认值、失败保留、切换 Catalog 清空 Schema、重连和 v2 请求正文。
- H5602、H5604 使用 `cargo test --workspace --locked --all-features --test catalog governance::objects -- --ignored --test-threads=1`，由真实 CLI 通过 SDK 和 HTTP 访问临时 PostgreSQL 上的独立服务。第一次 3 项通过，UUID 来源被解析为 `INVALID_REQUEST`，未进入预期的 `FORBIDDEN` 检查。实现后 4 项通过，补测计划一致性及撤权后再次通过 4 项。
- H5602 重复安装命名空间脚本，验证同名模型的描述、跨命名空间游标拒绝与执行权限。在两个 Schema 分别提交含未知列的查询，预期 `INVALID_QUERY`，核对 `metric.admissions` 中独立的存储名和发布号。用已保存快照比较短名与限定名的逻辑计划和输出列，两者一致。
- H5604 在临时库插入模拟 054 的版本化列合同。核对 UUID、版本和依赖，验证不支持的类型、别名不符、错误对象类型、权限撤销及模型检查。删除业务别名后仍能读取旧快照并离线重编译，快照不含物理路径与原生类型。

## 本地门禁

`cargo fmt --all` 后运行 `python3 scripts/check.py`，九阶段全部通过，退出码 0。检查 62 个切片，0 个错误。Rust 工作区测试通过 281 项，失败 0 项，默认跳过 33 项，包括单独执行的 4 项目录测试。`legacy_query_names` 和 `scoped_query_names` 覆盖格式 4 短名、v1 拒绝上下文、v2 缺省值和工作区注入拒绝。进程分离、TLS、控制台分别通过 6、6、9 项。

补齐 `upstream` 的必填字段后，验证结构合法的上游声明也不能随 UUID 表引用提交。增加不存在的版本，以及省略 `relation` 时按登记短名保存的用例。`cargo fmt --all --check` 首次提示新增测试行需换行，调整后通过。再次运行上述 PostgreSQL 专项命令，4 项全部通过。

最终复查 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过，`python3.14 scripts/check_specs.py` 检查 62 个切片，0 个错误。`git diff --check` 通过。

## 验证边界

未连接真实 Doris。查询准入测试在访问 Doris 前结束，未验证实际查询结果、新表动态绑定、容器部署、业务容量或生产恢复。056 尚未推送，未运行远端 CI。前一切片 055 的 [GitHub Actions](https://github.com/jimmylu/metric_view/actions/runs/49978919815) 已通过。
