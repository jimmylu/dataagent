# 打开终端，查一个指标

2026-12-16 · [047a 交互式 SQL 控制台](../../specs/047a-sql-console/spec.md) · 产品设计

## 从第一次查库存开始

假设你刚接手库存报表。管理员已发给你客户端和连接配置，模型作者已发布 `inventory_metrics`。你还不知道有哪些指标，也不知道同事把查询取了什么名字。

以下终端画面说明操作顺序。`metric>` 表示可以输入新命令，`    ->` 表示这一句还没写完。数字取自[部署手册](../cli-deployment.md)第 8 节的三行样例，排版和耗时仅作示意。使用前请同时升级客户端和受管服务。

```text
$ metric
Metric · shop · https://localhost:18443 · 只读
输入 SQL，以 ; 结束。  \d 看模型   \? 帮助   \q 退出

metric> \d
模型                 当前发布
inventory_metrics    1

metric> \d inventory_metrics
inventory_metrics   发布 1   定义 1
维度   region  warehouse  snapshot_day
度量   stock  balance  mean_balance  locations
查询   regional
输入 \run inventory_metrics.regional 直接查看结果
输入 \edit inventory_metrics.regional 将 SQL 放入编辑区

metric> \run inventory_metrics.regional
+--------+-------+--------+
| region | units | amount |
+--------+-------+--------+
|      1 |    12 |  12.60 |
+--------+-------+--------+
1 行 · 86 ms · inventory_metrics 发布 1

metric> SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
    ->        CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
    -> FROM inventory_metrics
    -> WHERE snapshot_day >= DATE '2024-02-28'
    ->   AND snapshot_day < DATE '2024-03-03';
+-------+--------+
| units | amount |
+-------+--------+
|    12 |  12.60 |
+-------+--------+
1 行 · 74 ms · inventory_metrics 发布 1

metric> \q
```

第二次查询去掉了地区分组，直接算总库存。模型只登记了 `regional`，这个总计没有登记。执行它需要临时 SQL 权限和现有的 `closing_global` 许可。**知道模型名的人可以从第一行 SELECT 开始**。不用先选库、下载 YAML、保存请求文件或生成查询编号。第一次接触模型的人可以先跑 `\run`，再用 `\edit` 调出完整 SQL，删改后按回车。

## 复盘现有体验

在 047 的本机环境中，用独立 `metric` 重走了手册第 8 节。当前能持续查库存，实际操作中有四处容易卡住。

| 用户想做的事 | 047 的实际体验 | 新交互 |
|---|---|---|
| 打开客户端 | 空参数返回 `INVALID_ARGUMENTS`，帮助先列编译、查询、模型、审计和 DDL | 终端直接到提示符，首屏只提示查询、发现、帮助和退出 |
| 找到一个能用的模型 | `model list` 给出最新保存的定义版本。`history` 需要发布或回滚权，保存的草稿可能比上线版本新 | `\d` 展示可消费的发布。`\d 名称` 只说明当前发布可见的信息 |
| 快速跑一次再改条件 | `model query` 要给 JSON 和登记名。`query --source local` 属于另一种服务模式。手册另写了 `lab_query` 帮忙生成编号和记住文件 | `\run` 先看结果，`\edit` 修改示例，直接键入 SQL 发起新查询。编号由客户端保留 |
| 看结果、查错 | 要把 `schema` 和二维 `rows` 对齐。失败时需要知道错误码和下一条命令 | 终端显示列名、值、行数、耗时和发布号。失败给出下一步，保留会话和查询编号 |

`model query` 本来就能自动生成 UUID。手册显式保存 UUID 是为了随后查状态。控制台应在发送前保存，网络中断时用户也能找到这一笔。

设计参考仓库内 DataFusion CLI 的 `def/datafusion/docs/source/user-guide/cli/usage.md`，沿用 `\d`、`\?`、`\q`、`-c`、`-f` 和终端表格。这里的 `FROM` 指向已发布的语义模型。客户端没有本地数据库会话，也不加载文件表、执行系统命令或连接 Doris。

## 一套客户端，三种使用方式

| 谁在用 | 常用入口 | 用户需要知道什么 |
|---|---|---|
| 分析人员 | `metric` 或 `metric shell` | 会用 SQL 或知道一个登记查询名就能开始 |
| 模型作者 | 在控制台试查，回到 `metric model check/save/publish` 维护 | 一次临时查询不会变成发布配置。要分享稳定口径，仍须登记、检查并发布 |
| Agent 和脚本 | `metric -f report.sql --format json` 或 `metric -f -` | 单次输入、单个 JSON、确定的退出码。现有自动化继续使用原命令 |

运维通过 `metric-server` 配置数据源、账户和授权。终端帮助按“查指标、维护模型、管理任务”分组。旧的 `compile`、`query --source local` 在帮助中注明适用模式，保留原有参数和输出。作者工作流后续可考虑 SQL 文件登记、差异预览和发布确认。本切片的交互区只做读取，不把一次粘贴变成目录写入。

### 第一次连接

管理员交付客户端、地址、令牌文件和必要的三份 TLS 文件。建议提供用户私有的 `~/.config/metric/client.json`，由交付方随环境生成。文件只引用凭据路径，不写明文令牌。下面以 Mac 为例，请把目录替换为自己的绝对路径。

```json
{
  "address": "https://localhost:18443",
  "token_file": "/Users/mei/metric-lab/client/token",
  "client_cert_file": "/Users/mei/metric-lab/client/client.pem",
  "client_key_file": "/Users/mei/metric-lab/client/client.key",
  "server_ca_file": "/Users/mei/metric-lab/client/servers.pem"
}
```

现有 `source "$HOME/metric-lab/env.sh"` 用户直接运行 `metric`。未配置时显示缺失项和配置示例入口。已配置时只验证一次连接与能力，不要求列目录权限。启动不会发业务查询，进入会话后复用同一客户端。

### 键盘操作

| 输入 | 行为 |
|---|---|
| 回车 | 有完整结束分号就提交，否则换行。空行不发送 |
| 左右键、上下键 | 编辑当前语句、找回本次会话输入。多行 SQL 作为一条历史记录 |
| Tab | 在空闲提示符补全命令，在 `FROM` 后补全已发现的模型。只用已授权的本次会话缓存 |
| `Ctrl+C` | 编辑时清空输入。执行中申请取消本次任务，显示确认结果 |
| `Ctrl+D`、`\q` | 空输入退出。未完成的 SQL 不会在退出时执行 |
| `\?`、`\status` | 查看本账号可用命令、最近一次查询编号与状态 |

只读命令独占一行，无需分号。`\edit` 只把当前发布的查询文本放进编辑区，等待用户确认。终端历史不落盘。提示符空闲时不会自动刷新或运行上一条 SQL。

### 失败后怎么继续

```text
metric> SELECT * FROM readonly_lab.stock_detail;
请输入单个语义模型名。用 \d 查看模型。 [INVALID_SQL]

metric> \edit inventory_metrics.regional
```

假如把示例的截止日期改成尚未许可的日期，系统不能偷偷改回原日期或重新执行 `regional`。

```text
该查询未获执行许可。按 ↑ 修改，或用 \run inventory_metrics.regional 查看已发布结果。
[POLICY_BLOCKED]  查询编号 …
metric>
```

普通消费账号没有临时 SQL 权限时，首屏直接显示“仅可运行登记查询”，提示 `\run 模型.查询名`。没有发现权限时不展示其他模型，也不因列举失败退出。没有读取定义权限时不显示示例 SQL。网络中断时显示“未确认执行结果，请用 `\status` 核实”，不代用户重发。

## 为什么要改服务端

现有受管请求只收 `model`、`query_name` 和可选发布号。服务端从固定发布里拿到登记 SQL，执行前还会把逻辑计划和输出列与许可逐项核对。仅在客户端做文本匹配，用户连省去分组算总量都可能无法完成。把请求转给独立查询接口又会失去受管目录的任务记录与权限约束。

建议新增**默认关闭的临时语义 SQL 权限** `managed.sql`。同时具备 `execute` 和 `sql` 的账号可以对授权模型当前发布发起单条 SELECT，无须为每次提问创建登记名。服务端解析模型名、固定发布及绑定、复用已有执行与审计路径。已登记的 `\run` 只需原执行权。现有账号升级后保持原有执行范围。

这项决定意味着授权者允许该账号执行当前模型符合已有 Doris 许可的其他计划，可能超出作者登记的查询集合。试用环境可显式给测试身份开启。生产授权要考虑这些额外口径。现有 11 个模型和 52 个计划仍限制可执行范围，日期、列和别名都可能影响许可。任意日期筛选、任意指标组合和原生 Doris SQL 都不在本次承诺内。

### 给不同用户看到什么

假设四个账号都能执行 `inventory_metrics`，也都能访问它的数据源。管理员可以按需要独立组合权限。

| 在执行权之外再授予 | 首屏建议 | 能做的事 |
|---|---|---|
| 无 | `\run 模型.查询名` | 已知模型名可查登记名，不能浏览模型清单、看 SQL 或临时提问 |
| `discover` | `\d` | 可以从清单找到模型，再挑登记查询运行 |
| `discover`、`read` | `\d inventory_metrics` | 还能查看维度、度量和已登记 SQL。可以读示例，不能提交改写后的 SQL |
| `discover`、`read`、`sql` | 直接输入 SQL，或 `\edit inventory_metrics.regional` | 可以编辑示例、查总计、再回到按地区查看。无需发布权限 |

建议给手册中的测试账号使用最后一组。账号可写 SQL 但无 `read` 时，允许直接输入已知字段，不展示定义或示例。`\edit` 需要同时有 `read` 和有效的临时 SQL 权限。`\d 模型` 在只读定义模式下展示可查看的查询文本，不提示编辑。

## 试用验收

给第一次接触项目的人一台已经配置好的电脑，只说“查一下每个地区的期末库存，再查总计”。观察他能否从 `metric` 首屏找到模型和示例，看到第一张表，再改出第二个结果。记录从启动到第一张表的时间、是否打开开发文档、是否向他人索取 JSON 或查询编号、出错后能否自行继续。目标为不借助开发者完成两次查询。尚未进行真人试用。

接口、键盘细节和失败条件见[切片合同](../../specs/047a-sql-console/spec.md)。原定 048—051 与 M5 继续暂停。
