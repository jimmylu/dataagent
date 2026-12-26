# 验证

变更前运行 `python3.14 scripts/check_console.py`，原 7 项通过。

## 回归与专项

- H5501 首次运行 `cargo test --locked -p metric-catalog object_grants` 返回 `Error: Invalid`，原配置不接受有效对象授权。
- H5502、H5503 运行 `cargo test --workspace --locked --all-features --test catalog governance::objects -- --ignored --test-threads=1`。首次编译时 `unzip` 的向量类型推断失败，补全类型后通过。增加格式 4、绑定指纹与退役断言后再运行，两项通过。真实 CLI 经 SDK 和 HTTP 连接独立服务，使用临时 PostgreSQL。覆盖格式 5 升级、跨类型分页、游标隔离、撤权、跨工作区、仅描述、仅目录访问、草稿、固定版本、连续发布后撤销不回退和退役。
- H5504 运行 `python3.14 scripts/check_console.py Console.test_object_discovery`。首次缺失 `objects`，补测 SQL 文件注释时发现错误发送 `POST /v1/assets/sql`。复用语句扫描器后测试通过。伪终端与批处理使用同一 GET 请求，字段控制字符已转义，目录操作前后的查询编号一致。

## 本地门禁

`cargo fmt --all` 格式化后，`python3 scripts/check.py` 九阶段全部通过，退出码 0。工作区 Rust 测试 279 通过、0 失败、31 默认跳过，H5501 通过。H5502 和 H5503 包含在默认跳过数中，已按上面的专项命令独立通过。进程分离、TLS、控制台分别通过 6、6、8 项。`python3.14 scripts/check_specs.py` 检查 61 个切片，0 错误。`git diff --check` 通过。

## 范围

055 只读 PostgreSQL 元数据，未运行 Doris、Docker、生产部署或容量测试。未实测等待五分钟的游标过期。055 尚未推送，未运行远端 CI。前一切片 054 的 [GitHub Actions](https://github.com/jimmylu/metric_view/actions/runs/49973255297) 已通过。
