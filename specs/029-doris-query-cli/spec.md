# 029 Doris 查询 CLI

状态为 `implemented`，见[验收记录](evidence.md)和[实际查询响应](results.jsonl)。

[031](../031-doris-business-e2e/spec.md) 在下述配置中增加可选的 `model`，补充业务与日期计划。省略该字段时保持 029 的 `items` 合同。

`metric query --source local` 接受 [001](../001-semantic-compile/spec.md) 的两种输入合同。完整请求 `--request <文件|->`，或 `--name <名称> --metric-view <YAML文件> --catalog <JSON文件> --query <文件|->`。`-` 读取 stdin。沿用请求大小与结构预算。原 `metric compile` 和 HTTP 编译继续离线。

仅部署环境可配置 `METRIC_DORIS_CONFIG` JSON 和独立的 `METRIC_DORIS_PASSWORD`。前者含 `port`、`table`、`grain`、按列名声明保真的 `columns`、`max_rows`、`max_bytes`、`timeout_secs`。沿用 [027](../027-doris-readonly-execution/spec.md) 预算和 [028](../028-doris-execution-policy/spec.md) 许可。未选择数据源、配置缺失或无证明均不得自动执行。无自由地址、凭据参数、物理 SQL、请求内许可、其他模型、回退或新增 HTTP 路由。

成功退出 0，仅 stdout 一行 JSON。`query_id` 为每次调用新生成的 UUID v4，供应用关联，不作为 Doris 取消句柄。`schema` 为有序逻辑列，`rows` 为对应位置的完整行数组。NULL 使用 JSON null。int64 为十进制字符串，Decimal 为保留小数位和尾零的定点字符串。日期为 `YYYY-MM-DD`，UTC 微秒为 `YYYY-MM-DDTHH:MM:SS.ffffffZ`。时间类型只验证传输编码，未扩展 028 的执行许可。

失败 stdout 为空，stderr 仅一行 `{"query_id":"…","error":{"code":"…","stage":"…"}}`，不回显参数、SQL、路径、凭据和服务器消息。命令语法、输入、编译、未知数据源和策略拒绝退出 2。部署配置、连接、会话、结果校验、算术、超时及超限退出 1。`--help` 沿用 Clap 帮助。任何阶段失败均不输出部分行。

- H2901 必须显式选择 `local`，拒绝自带地址、凭据、非法请求和超预算输入，编译命令不受查询配置影响。
- H2902 在真实子进程中区分配置错误、未知或已损失的数据前提、未验证组合、连接失败，错误脱敏且标识独立。
- H2903 编码 int64 边界、38 位定点数、负数、尾零、日期、跨纪元 UTC 微秒与 NULL。拒绝错误类型、时区及超范围值。
- H2904 本机只读 Doris 在四种输入方式下返回相同 schema 和行，核对全局、空集、分组、预算失败及恢复。
