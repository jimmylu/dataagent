# 047 实施计划

1. 在 `scripts/check_split.py` 和 `scripts/check_compose.py` 固化配置和部署验收，先在 046 复现缺口。
2. `metric-server::secret` 复用限长读取。JSON 独立校验，保持密码单行规则。部署文件不携带令牌或数据库密码，服务不通过 shell 导出配置。
3. `deploy/` 提供运行时 Dockerfile、专用构建上下文白名单与单服务 Compose。构建机负责生成 Release 二进制，服务容器无 Rust 工具链。扩展 `scripts/package_service.py` 提供 `--client-only`，向客户端单独交付 `metric`。
4. 本机 Docker 用随机项目名、临时 CA、两个独立数据库容器和 CLI 容器演练。对同一应用分别使用 Debian 12 和 13 验证镜像替换及回退。校验旧服务已退出，清理本次创建的资源。
5. 更新交付说明、路线图、运维和贡献手册，记录本地门禁、专项与限制。常规 CI 不依赖 Docker 数据库镜像。
