# 实施计划

H007 依据 quality #40 的磁盘耗尽和 #40—42 的链接器错误，收紧 GitHub Actions 的 Cargo 产物体积。在 `scripts/check.py` 中仅改变传给子进程的构建环境，记录各阶段磁盘余量。用模拟子进程验证 CI 和本地配置隔离、失败退出及日志，再执行共享入口和 push 后的 quality。

使用已安装的固定Rust1.98.1与Cargo.lock。metric-api提供Axum router，metric-cli提供help/version/serve；路由库可直接合同测试，无需占用固定端口。

先运行缺失路由/CLI行为的失败测试，再添加最小实现。测试通过后运行fmt、clippy、doc和规格检查。CI仅负责执行门槛，不作为“设计正确”的自动证明。

依赖按现有缓存与兼容性选择，实际锁文件为准。DataFusion/Arrow计算能力留给下一切片，避免初始CI为未使用依赖支付构建成本。
