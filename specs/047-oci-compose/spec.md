# 047 受管服务镜像与 Docker Compose

基线 `ca11b6f`。在 Linux amd64 上交付单个受管服务。平台独立维护 PostgreSQL 格式 4、Doris 4.1.3、隔离网络和密钥。客户端继续单独分发 `metric`，通过双向 TLS 和 Bearer 访问。

## 合同

- `metric-server` 允许用 `METRIC_CATALOG_CONFIG_FILE`、`METRIC_MANAGED_CONFIG_FILE` 分别替代对应 JSON 环境变量。仅在启用相应模式时读取。每项只能有一个来源。文件须为非空 UTF-8 普通文件，最多 1 MiB，支持多行。冲突、读取失败或配置无效时在监听前退出 1，错误隐藏内容和路径。既有环境变量、密码与 TLS 合同不变。
- 从锁定依赖构建的 Linux x86_64 GNU Release 程序制作镜像。固定 Debian 基础镜像摘要，只复制服务端程序和 `LICENSE`、`THIRD_PARTY_LICENSES.md` 两份许可文件。UID/GID 65532，服务直接作为 PID 1 接受 SIGTERM。
- Compose 要求提供镜像、既有隔离网络和密钥目录。仅部署 `metric-api`，容器内 `8443` 强制 mTLS，无宿主端口映射。只读根文件系统，丢弃所有 capabilities，禁止提权。只读挂载两份 JSON、两个密码、服务证书链、私钥与客户端 CA。
- 更新及回退仅替换服务容器。先摘流和停旧进程，使用兼容目录格式及绑定，核对历史与业务查询。缺少文件或配置错误不得回退到明文或默认配置。
- `scripts/package_service.py --client-only` 在客户端目标平台只构建 `metric-cli`，生成独立归档，包含 `bin/metric`、集成手册、请求样例、构建信息、两份许可文件和校验清单。默认归档仍保留两个程序。
- 不建生产数据库、不迁移数据、不发布镜像。多架构、跨主机部署、自动故障转移、生产容量与灾备留在后续切片。

## 验收

- H4701 验证多行 JSON 文件、来源冲突、非法输入、上限、脱敏和旧环境配置。
- H4702 验证镜像入口、平台、UID、只读和权限限制，CLI 与密钥不随镜像交付。
- H4703 验证缺少参数、文件、错误配置拒绝，凭据不在渲染结果、容器配置或启动日志中。
- H4704 在隔离网络用独立 CLI 完成受管库存创建、发布、查询和审计。
- H4705 重建、切换运行时镜像、回退至原镜像，核对镜像 ID、历史、结果与原查询状态。
- H4706 独立客户端包按白名单交付，校验清单匹配，原生服务包继续可用。
- H4707 服务包与客户端包都包含 `LICENSE` 与 `THIRD_PARTY_LICENSES.md`，校验清单与仓库文件一致。
- H4708 镜像内 `/usr/share/licenses/metric/` 下的 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 对 UID 65532 可读。
