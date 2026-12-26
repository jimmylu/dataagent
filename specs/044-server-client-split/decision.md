# 044 决策 · 两个进程与一个 Rust SDK

2026-12-15，已采纳。

## 背景

043 的 `metric` 同时启动服务、离线编译、直连 Doris 和调用目录 API。调用方需要根据子命令判断凭据归属和执行位置。044 初版再加一个业务程序后，同一条查询有了两种交付路径，使用者仍需区分客户端和兼容程序。

## 决定

```text
语义开发人员、分析人员、Agent
          │ 文件、stdin、JSON、退出码
          ▼
  metric 进程
  metric-cli ── Rust 调用 ──► metric-client
                                  │ HTTP
                                  ▼
                            metric-server 进程
                                  │
                             编译、目录、Doris
```

- `metric-cli` 提供面向人和 Agent 的命令。维护者用 `compile`、`model check`、`create`、`save`、`publish` 和 `ddl` 管理定义与发布，消费者用 `model list`、`show`、`lineage` 和 `query` 发现与使用模型。授权身份还可执行审计和治理命令。
- `metric-client` 只提供 Rust 库。Rust 应用可直接调用同一个 SDK，接收结构化错误，自行决定如何记录或展示。SDK 不读取文件或环境变量，不自行决定业务重试。
- `metric-server` 独立启动。服务端掌握数据库配置、模型授权、编译规则和执行许可。服务不可用时，客户端报告失败，不切换到本地执行。

## 影响

`metric serve` 脚本迁移到 `metric-server`。原 `compile` 和 `query` 调用方配置 `METRIC_CATALOG_ADDR`，独立查询额外配置 `METRIC_QUERY_TOKEN`。目录继续用 `METRIC_CATALOG_TOKEN`。旧版离线编译基准与新 CLI 的 HTTP 耗时分开记录。离线能力仍由 `metric-compiler` 提供。

CLI 和 SDK 可独立于后端编译。测试通过真实进程、依赖树和归档清单约束边界。044 只支持可信回环，后续远程传输、TLS 和部署方式按 [M8 路线图](../../docs/plans/2026-12-13-semantic-compile-roadmap.md#m8-容器化交付)推进。
