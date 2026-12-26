# 计划

实现基线 `084dc95`。先写验收并看到因缺实现而失败，再写最小实现。

## 模块

| 模块 | 职责 | 依赖 |
|---|---|---|
| `crates/metric-providers/src/transport.rs` | 端点校验、固定地址、只读请求、时限、正文上限、状态码到 `ProviderError` 的映射 | `reqwest`（已在工作区，`rustls-no-provider`）、`metric-tls`、`metric-db-host` |
| `crates/metric-providers/src/gravitino.rs` | `CatalogProvider` 实现：协商、命名空间、名称游标分页、详情 | `metric-catalog::provider` |
| `crates/metric-providers/src/gravitino/types.rs` | 类型文本与 `doris_type` 对照，纯函数 | `serde_json` |
| `crates/metric-providers/src/config.rs` | 解析 `METRIC_PROVIDERS_CONFIG`，按别名读取凭据与信任根，计算 `binding`，组装实例 | `metric-db-host::Resolver` |
| `crates/metric-tls` | 增加只校验服务端证书的客户端配置（给定信任根，无客户端证书）与证书错误识别 | `rustls` |
| `crates/metric-catalog` | `ProviderInstance.binding`、`Grants.external`、`Session::sync_run`、`Session::external_objects` | 无新增 |
| `crates/metric-api/src/catalog/external.rs` | `/v1/catalog/external/…` 路由处理 | `metric-catalog` |
| `crates/metric-client`、`crates/metric-cli` | `CatalogRequest::External` 与 `ExternalRequest`，`metric catalog sync`、`metric catalog external` | 无新增；`metric-cli` 的测试依赖加 `metric-providers`（H6006 用 `doris_type` 对照） |
| `crates/metric-server/src/providers.rs` | 受管模式启动时读取配置并登记实例；仅目录模式给出配置则拒绝启动 | `metric-providers` |
| `crates/test-support/http.rs`、`gravitino.rs` | 回环脚本 HTTP 服务与脚本化 Gravitino 响应，只用标准库 | 无 |

新依赖：`metric-providers` 直接依赖 `reqwest 0.13.5` 与 `sha2 0.10.9`（均已在 `Cargo.lock`，版本与现有 crate 一致），测试依赖 `rustls 0.23.48`（已在锁文件）用于回环 HTTPS 服务。不新增第三方包。

## 数据流

1. 启动（`--enable-catalog --enable-managed`）：`metric-server` 读配置 → 解析端点地址（沿用 `Resolver` 策略）→ 读凭据与信任根 → 构造 `GravitinoProvider` → `Directory::register_provider(workspace, instance, generation, provider)`。
2. 同步：`POST …/sync` → `Session::start_sync` 登记作业并在后台驱动 → 引擎调用适配器 → 适配器经传输层 `GET` → 暂存、提交（059）。
3. 轮询：`GET …/sync/{run}` → `Session::sync_run` 一次读取。
4. 读取：`GET …/objects` → `Session::external_objects` → 059 的已提交投影与 `visible` 判定 → 只输出可见引用的载荷。

## 风险与验证

- 适配器把远端错误正文带出：错误类型只有类别；H6002 用带敏感标记的错误体核对返回值与调试输出不含该标记。
- 重定向或代理把请求带到白名单之外：禁用重定向与代理并固定解析地址；H6002 核对 302 不被跟随且目标未收到请求。
- 列表无分页导致页超限：适配器切页；H6003 用多于页大小的名称核对覆盖与顺序。
- 入口绕过可见性：对象读取只经 `external_refs` 的同一投影；H6005 在实例 `untrusted` 后断言描述为空。
- 配置回滚覆盖新代次：登记带预期代次；H6005 核对代次不符时拒绝启动。
- 真实服务与文档不一致：H6006 以实测为准，差异写入证据与规格的“实测依据”。

## 验证命令

```sh
cargo test --locked -p metric-providers
cargo test --locked -p metric-cli --test catalog external_entries -- --ignored --nocapture
cargo test --locked -p metric-cli --test catalog gravitino_live -- --ignored --nocapture
python3 scripts/check.py
```
