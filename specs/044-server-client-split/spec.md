# 044 服务端与 HTTP 客户端拆分

基线 `2080809`。自然人和 Agent 通过 `metric` 维护定义、检查变更、发布目录、发现和消费模型。运维独立启动 `metric-server`。CLI 的业务请求统一经进程内 Rust SDK `metric-client` 调用回环 HTTP。保留 HTTP 路由、授权、目录格式、编译结果、执行许可和数据库连接策略。

## 命令合同

- `metric-server [--bind 地址] [--enable-query | --enable-catalog [--enable-managed]]` 直接启动，默认 `127.0.0.1:8080`，仅允许回环。保留服务环境变量、SIGINT 和 SIGTERM 处理。非法参数退出 2，启动失败退出 1。
- `metric model ...`、`metric audit list`、`metric ddl ...` 复用 038—042 的请求、令牌、幂等键、响应及退出码。`METRIC_CATALOG_ADDR` 为显式回环 IP 和非零端口。目录命令需 `METRIC_CATALOG_TOKEN`。
- `metric compile --request 文件或-` 向同一地址的 `/v1/compile` 发送原始 JSON，不携带令牌。`metric query --source local --request 文件或-` 使用 `METRIC_QUERY_TOKEN` 和新 UUID v4 请求 `/v1/query/local/{id}`。两者也支持 `--name --metric-view --catalog --query` 组合。受管执行使用 `model query`。禁止客户端读取数据库配置、直接执行、代理、重定向和自动回退。
- 输入最多 256 KiB，响应上限为 256 KiB 加 1024 字节，单次超时 12 秒。成功 JSON 写 stdout，退出 0。编译响应须有 `output_schema` 数组，独立查询须有匹配的 `query_id` 以及 `schema`、`rows` 数组。参数、输入或 HTTP 4xx 退出 2，配置、传输、协议或 HTTP 5xx 退出 1。错误 JSON 写 stderr，客户端仅转发允许的错误字段，不显示凭据或原始异常。编译和独立查询传输异常报 `SERVICE_UNAVAILABLE`，目录保留 `CATALOG_UNAVAILABLE`。
- 保留编译 4xx 诊断、查询 UUID 与错误阶段。命令参数错误也返回 JSON。移除 `metric serve`、离线 CLI 与独立 `metric-client` 程序。离线编译、直连仅供后端库和测试使用。远程地址、TLS、容器构建与运维指标留给 045—048。

## 验收

- H4401 独立服务可启动、探活和优雅停机，拒绝冲突模式、缺失配置和非回环受管监听。
- H4402 仅交付 `metric`、`metric-server`。CLI 直接依赖 SDK，禁止直接 HTTP 或启动服务。SDK 仅有库目标且不依赖 Clap。两者正常依赖不含服务、编译器、DataFusion 或数据库驱动。
- H4403 客户端通过 HTTP 编译与查询，核对路径、认证隔离、UUID、正文与错误码。限制请求和响应，拒绝非回环地址、重定向及异常响应。
- H4404 目录客户端保留写入幂等键、路径约束、授权和脱敏错误。用独立服务回归编译诊断、执行许可和目录治理。
