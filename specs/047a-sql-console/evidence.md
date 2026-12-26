# 047a 实施与验证记录

2026-12-16 本机验收通过。`python3 scripts/check.py` 首次在 Clippy 的错误码处理检查处失败，改成白名单过滤后重跑，9 阶段均退出 0。Rust 测试通过 269、失败 0、默认忽略 22，其中 `sql_publication_race` 已单独运行。脚本自测通过 15 项，规格检查覆盖 56 个切片。格式、Clippy、文档构建通过，进程拆分、TLS、控制台各通过 6 项。`git diff --check` 通过。

047a 未推送，未运行远端 CI。终端试用由自动化完成，未进行新手真人试用、生产容量或长稳评估。未重跑依赖安全审计。048—051 与 M5 仍暂停。

## H4718 空闲后首次查询失败

2026-12-16 在同一台 Mac 的 `metric-lab` 上核对用户报告的两个编号。`metric model status` 都返回 `NOT_FOUND`，`metric.admissions` 中匹配 0 行。两次请求均未进入受管执行。未重放原编号。

用 `PYTHONPATH=scripts python3.14` 调用 `check_console.Terminal`，在同一会话先等 15 秒运行 `\run inventory_metrics.regional`，再等 30 秒粘贴 `~/metric-lab/total.sql`，最后等 65 秒再运行登记查询。每次都紧接着执行 `\status`。旧 CLI 三次都返回 `CATALOG_UNAVAILABLE` 和 `NOT_FOUND`，立即执行或等 6 秒可以查询。原 `python3.14 scripts/check_console.py -v` 的 6 项均通过，原来的 HTTP/1.0 测试未覆盖连接复用。

服务端 mTLS 的 HTTP/1.1 请求头等待上限为 10 秒。旧 CLI 的 `readline_with_initial` 占用 Tokio 单线程运行时，等待输入时无法处理连接关闭。新测试主动关闭空闲连接的发送端，旧 CLI 5 秒内仍未处理断开。将终端读取移至 `spawn_blocking` 后，网络任务可及时清理连接池。保留原有服务端超时、身份验证及查询编号规则，没有新增重试。

`cargo build --locked -p metric-cli`、`python3.14 scripts/check_console.py -v` 和 `cargo build --locked --release -p metric-cli` 通过。用 `check_console.BIN` 分别指向备份及新安装的本机 release CLI，`Console.test_idle_disconnect` 在前者失败、后者通过。测试还验证收到 POST 后丢失响应只提示核实，保留原编号且没有重复提交。

备份后原子替换 `~/metric-lab/bin/metric`。无需重启服务，已打开的终端会话需退出 `metric` 再启动。原 15、30、65 秒的复现流程三次均返回 23 件、24.10 元，状态 `success`。`metric.events` 按新编号分组，每个编号各有一次准入和一次成功完成。未修改业务数据。

修复后 `python3 scripts/check.py` 的 9 个阶段均退出 0。Rust 测试通过 269 项、失败 0 项、默认忽略 22 项，控制台通过 7 项。`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。本次复测使用 macOS CLI 和原 Linux 服务镜像，未重建 Linux CLI、重跑隔离 Compose 套件或远端 CI。

## 本机实验环境升级

2026-12-16 在 Intel Mac 的 Docker Desktop 上升级已有 `metric-lab`。升级前运行 `lab_ready`、`lab_pg -c 'SELECT version FROM metric.format'`、`lab_doris -e 'SELECT COUNT(*) FROM readonly_lab.stock_detail'`、`metric model history inventory_metrics` 和 `metric model query --request "$LAB/query.json"`。目录格式为 4，明细已有 5 行，`regional` 返回 `[["1","23","24.10"]]`。沿用已有初始化结果，未重复导入样例或发布模型。

```bash
cargo build --locked --release -p metric-cli
docker build --platform linux/amd64 --pull=false -t metric-server:console -f deploy/Dockerfile target/x86_64-unknown-linux-gnu/release
docker run --rm --network none metric-server:console --version
docker image save -o "$HOME/metric-lab/metric-server-047a.tar" metric-server:console
```

复用本切片隔离验收的 Linux 服务端二进制，镜像 ID 前缀 `4243e81cfda9`。备份原配置与 CLI，保留旧镜像。`metric audit list` 确认无运行中或待复核任务后，用 `lab_api stop metric-api` 停服务，仅为工作区 `shop` 的 `tester` 开启 `managed.sql`。切换镜像后运行 `lab_api up -d --no-build --force-recreate metric-api`、`lab_wait_api`，原客户端成功列出模型。两个数据库容器 ID 均未变。

将本机 release CLI 安装到 `~/metric-lab/bin/metric`，从 `~/.local/bin/metric` 链接到该文件。`~/.config/metric/client.json` 权限为 `600`，仅存地址和凭据路径。新开 zsh 执行 `metric -c "$(cat ~/metric-lab/total.sql)" --format json`，另运行 `metric -f "$HOME/metric-lab/total.sql" --format table`，均返回 23 件、24.10 元。

在本机伪终端直接运行 `metric`，依次验证 `\d`、`\d inventory_metrics`、`\run inventory_metrics.regional`、粘贴第 8.4 节总计 SQL、`\status`、`\q`。登记查询结果与升级前一致，总计与批处理一致。状态及对应的 `complete` 审计均为 `success`。复查明细仍为 5 行、发布 1、定义 1、绑定 7。服务只映射本机回环端口，未测试主机重启和本机旧版本回退。Doris 数据仍在原容器内，本次备份不含数据库。

清空继承的环境变量后启动登录 zsh，可通过 `~/.local/bin/metric` 直接执行示例文件。部署期间重跑 `python3 scripts/check.py`，9 个阶段全部通过，Rust 测试 269 项通过、0 项失败、22 项默认忽略。`git diff --check` 通过。

## 工作区实施

基线为 `13bee4c`。047 已推送到 `origin/main`，`gh run list --limit 1` 确认远端 `quality` 运行 `49737394346` 成功。该结果只覆盖 047。

- `cargo test --locked -p metric-client` 在改动前通过 1 项。旧客户端运行 `python3.14 scripts/check_console.py` 时初始 4 项全部失败，`-f` 报 `INVALID_ARGUMENTS`。编译器单包冷构建中止后，用 `rustc --test --edition=2024` 链接原 `metric_compiler` 调用 `single_model_select`，得到 E0432，缺少 `query_model`。旧 Linux 服务运行 `python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release Delivery.test_console_inventory` 在加入新授权后提前退出。
- `cargo info rustyline` 检查行编辑库 19.0.0，MIT，未声明最低 Rust 版本。禁用默认功能，用内存历史和括号粘贴。`cargo info --offline unicode-width` 确认显示宽度库 0.2.3，MIT 或 Apache-2.0，Rust 1.66。`cargo tree --locked -p metric-cli -e normal --prefix none` 确认运行依赖不含 DataFusion、数据库驱动和后端 crate。开发构建的本机 CLI 由约 19 MiB 增至约 21 MiB。未据此推断发布包体积或生产性能。
- `cargo build --locked -p metric-cli` 和 `python3.14 scripts/check_console.py -v` 通过 6 项。真实 PTY 配本机 HTTP 测试服务。修复了测试中等待进程退出前未读取终端输出引起的阻塞。覆盖表格、精度、空集、异常响应、配置来源、粘贴、编辑、补全、历史、错误恢复、无权编辑、EOF 和同编号取消。

## 隔离容器验收

在 Intel Mac 上交叉编译 Linux amd64，使用本地 Docker 的随机内部网络。运行时只使用新建目录和一次性数据库，没有重启或写入个人实验库。

```bash
PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release -p metric-server --target x86_64-unknown-linux-gnu.2.35 -j 6
PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release -p metric-cli --target x86_64-unknown-linux-gnu.2.35 -j 4
python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v
```

两个构建成功，Linux CLI 约 7.0 MiB。Compose 两项通过，用时 115.907 秒。PostgreSQL 16、Doris 4.1.3、目录格式 4、绑定 7，CLI 通过双向 TLS 调用服务。`test_lifecycle` 验证两套基础镜像的替换、重建和回退，使用同一版服务代码。未演练旧版应用回退。`test_console_inventory` 在临时容器 PTY 中执行 `metric`、`\d`、`\run inventory_metrics.regional` 和下列手写 SQL，随后以 `-c` 核对 JSON。

```sql
SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
       CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
FROM inventory_metrics
WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'
```

- H4713 四个身份分别验证仅执行、发现、定义读取、临时查询。保存草稿 2 后仍只显示发布 1 的定义 1。无读取权看不到查询 SQL 或维度。无发现权可凭已知登记名执行。
- H4714 多语句返回 `INVALID_SQL`，额外发布字段返回 `INVALID_REQUEST`，隐藏列 `approved` 返回 `INVALID_QUERY`，截止日期改为 `2024-04-03` 返回 `POLICY_BLOCKED`。两个 422 均记为失败终态。没有放宽许可或新增下推路径。
- H4715 首次登记查询得到 `[["1","12","12.60"]]`，只登记 `regional` 时未登记的全局查询得到 `[["12","12.60"]]`。对应两个仓库的 7 + 5 和 7.10 + 5.50。追加仓库 10 在 3 月 2 日的 9 件、9.30 元后，同一 SQL 新编号得到 `[["14","14.80"]]`。发布历史保持一致。
- H4716 同一 UUID 跨入口提交返回 409。查询状态与审计终态可核对，无临时 SQL 文本。撤销发布后模型从列表消失，临时查询被拒绝。

## 独立客户端和任务竞态

`python3.14 scripts/check_split.py target/debug -v` 和 `python3.14 scripts/check_tls.py target/debug -v` 各通过 6 项。用 `package_service.package` 的 `client_only=True` 将本机 debug 客户端打包到临时目录，解包并核对 `SHA256SUMS`、包内无服务端。首轮 EOF 退出时偶发阻塞，改为退出前持续读取 PTY 后，解包客户端连续四轮各通过 6 项。`python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release Delivery.test_console_inventory -v` 再次通过，用时 50.131 秒。没有发布包或上传镜像。

工作区测试默认跳过需要 PostgreSQL 的竞态场景。单独的 Cargo 测试命令触发依赖重编译，中止后改用同一轮工作区已构建的测试程序。下列命令在临时 PostgreSQL 和回环测试连接上通过 1 项。重建后按 `check.log` 中 `Running tests/catalog.rs` 对应的文件名替换哈希。

```bash
BIN="$PWD/target/debug"
cd crates/metric-cli
METRIC_TEST_SERVER_BIN="$BIN/metric-server" METRIC_TEST_BIN="$BIN/metric" \
  "$BIN/deps/catalog-982c639a1f4296cf" --ignored --exact governance::sql_publication_race
```

临时查询运行中插入发布 2。状态仍指向发布 1、绑定 7，共用配额 1 时登记查询被拒绝。用原编号取消，原请求返回 409 `CANCELLED`，持久状态为 `cancelled`。测试用回环监听器延迟后端响应，未对真实 Doris 执行长查询取消。

## 设计阶段基线

2026-12-16。基线 `ca11b6f` 加工作区 047 改动。当前阶段只做产品设计与合同，未实现控制台。以下记录来自原客户端和本机既有测试环境。

```bash
source "$HOME/metric-lab/env.sh"
metric --help
metric </dev/null
metric -c 'select 1'
metric model query --help
metric model list
metric model show inventory_metrics 1 | jq '.snapshot.queries[0] | {name,sql}'
metric model history inventory_metrics | jq '.publications | map({publication,revision,binding_version})'
metric model status "$(cat "$LAB/first.id")"
metric model query --request "$LAB/query.json" | jq '{query_name,publication,rows}'
```

原程序要求子命令。空参数和 `-c` 均返回 `INVALID_ARGUMENTS`，退出 2。`model query` 必须给请求，ID 可省略。模型列表给出 `head_revision=1`，历史显示发布 1、定义 1、绑定 7。首次任务状态 `success`。复盘时已有环境的 `regional` 结果为 `[["1","23","24.10"]]`，与手册初始三行样例不是同一数据状态。未重置或写入业务明细，受管查询按原合同产生任务与审计记录。未验证数据差异原因。

阅读了仓库中 DataFusion CLI 使用说明、044/040/041 合同、消费解析、发布准入、Doris 许可及 SDK。未运行 DataFusion CLI。未运行新命令的成功路径、权限矩阵、PTY、真人试用或新接口的 Doris 验收。`spec.toml` 中的待建映射不计作通过。

从产品稿抽取总计 SQL，去掉提示符后替换 `$LAB/inventory.json` 在内存中的 `query` 字段，经 `metric compile --request - | jq '.output_schema'` 实测得到 `units int64` 和 `amount decimal(22,2)`，两列均可空。此步骤只验证现有编译接口，没有执行临时 SQL。

`python3.14 scripts/check_specs.py` 通过，56 个切片、0 个结构错误。`python3 scripts/check.py >.artifacts/047a-design-check.log 2>&1` 的 8 个阶段均退出 0，现有 Rust 测试通过 266、失败 0、忽略 21，进程与 TLS 测试各通过 6 项。`git diff --check` 通过。Python 核对产品边界、路线图、设计稿及切片文档的 214 个本地路径并解析配置示例，均通过。
