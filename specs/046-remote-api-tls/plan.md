# 046 设计与实施

沿用 `metric-cli → metric-client → HTTP(S) → metric-server → metric-api`。TLS 在 HTTP 路由之前提供统一认证，新增路由自动受保护。每个服务使用独立的客户端 CA 信任域，平台负责发放、私钥隔离和轮换。保留已有的业务授权边界，编译调用继续不发送 Bearer。

1. 先运行 045 黑盒基线，用 OpenSSL 生成短期测试 CA、证书和错误身份，在旧程序验证失败。只有测试生成证书需要 OpenSSL。
2. 用 `metric-tls` 共享 PEM 读取上限、信任库和加密提供者，避免 SDK 依赖服务实现。使用 rustls 0.23、aws-lc-rs、tokio-rustls 0.26，核对本机源码和 RustSec 公告，锁定依赖后复查。rustls 0.23.48 已弃用 ring 的默认配置。reqwest 继续承担请求，显式构建 rustls 配置，避免修改嵌入进程的全局提供者。
3. `metric-server` 用现有 Hyper 与 hyper-util 的 HTTP/1 适配和优雅停机机制服务同一 Axum Router。限制并发连接、握手和请求头等待时间，拒绝明文与匿名访问。普通回环路径保持原样。
4. SDK 统一构造来源地址，禁止代理、重定向与降级。CLI 只装配命令、环境与文件路径。测试覆盖现有编译、查询、目录、审计和 DDL 的请求边界。
5. 在本机 Docker 内部网络中分离客户端、服务端和数据库，验证真实 TLS 和 Bearer。更新手册、设计指引与路线图。运行全仓门禁，记录未验证项。
