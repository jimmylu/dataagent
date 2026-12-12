# 验证证据

## 001 T5替代说明（2026-12-12）

H002、H003的初始503和404仅适用于下文的骨架阶段。001 T5接入真实编译入口后，活动测试改为初始化成功时`/readyz`返回200且仅声明compile，以及`POST /v1/compile`传空JSON正文返回400与INVALID_REQUEST。`cargo test --offline --locked -p metric-api -p metric-cli --no-fail-fast`通过，含H001—H005。详见[001证据](../001-semantic-compile/evidence.md)。

## 骨架历史

日期：2026-12-12；平台macOS x86_64；固定Rust1.98.1，Python检查实际使用3.14（入口发现系统Python3.9后自动选择已安装的3.11+）。

## 红灯

- `cargo test --workspace --offline`：编译成功，healthz期待200但得到404；readyz期待503但得到404；退出101。
- `cargo test -p metric-cli --locked --offline`：version输出缺失，非法bind期待退出2但得到0；退出101。
- missing compiler的404测试最初已通过，是边界回归测试，不冒充红灯测试。

## 绿灯与运行

- `python3 scripts/check.py`：规格映射、2个门禁反例测试、fmt、Clippy（-D warnings）、5个Rust合同测试与rustdoc全部通过。
- `cargo build --workspace --locked`：通过。
- 真实启动`metric serve --bind 127.0.0.1:0`：GET /healthz=200，GET /readyz=503，POST /v1/compile=404；SIGINT后进程退出0。
- 原始本地输出在`.artifacts/check.log`和`.artifacts/http-smoke.json`，为本地工件，忽略提交。
- 项目技能已出现在本会话可用技能列表；CLAUDE.md和.claude/skills链接到同一份指引，未复制维护两套规则。
- 更新切片状态和H006验收映射后，再次执行`python3 scripts/check.py`，退出0：1个切片、0个规格错误、2个门禁测试及5个Rust合同测试通过，fmt、Clippy和rustdoc通过。
- 独立静态只读审查覆盖Cargo/toolchain、API/CLI、检查脚本、CI、首切片及agent指引，未发现有充分证据支持的重要缺陷；该审查未运行测试，不作为运行验证的替代。

## 未执行与限制

- 尚无remote；GitHub Actions远端运行、分支保护没有验证或启用。
- 本机未安装cargo-audit，在线漏洞扫描未执行；security workflow已配置固定0.22.1版本，该版本存在性经官方registry核对。
- 没有DataFusion/Arrow编译功能、YAML导入、模型管理、UI或后端连接。readyz保持503体现该状态。
- 未commit/push；只初始化本地Git。既有Spark/DataFusion参考源码未修改。

研究依据：[AI工程harness研究](../../docs/research/2026-12-11-ai-coding-harness.md)。本证据记录执行事实，不等同生产服务验收。
