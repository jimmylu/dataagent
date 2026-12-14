# 026 时间过滤与日期函数

状态为 `implemented`，见[验收记录](evidence.md)。

沿用 [001](../001-semantic-compile/spec.md) 的 HTTP、CLI、语义 profile、能力标识和零扫描约定。来源 WHERE、定义 filter、搜索式行 CASE 的 WHEN 和消费 WHERE 支持时间列与同类型字面量双向比较。沿用六种比较、布尔组合与三值逻辑，`>=` 与 `<` 可组合为左闭右开区间。

- `DATE 'YYYY-MM-DD'` 对应公历 date。
- `TIMESTAMP 'YYYY-MM-DD HH:MM:SS[.ffffff]'` 按 UTC 解释。允许大写 T 分隔日期和时间，小数限 1 至 6 位。
- `TIMESTAMPTZ` 和 `TIMESTAMP WITH TIME ZONE` 在同样格式后必须紧接 `Z` 或 `±HH:MM`，绝对偏移最多 14 小时。绑定为同一 UTC 微秒类型。输入和归一化后的年份均限 0001 至 9999。拒绝闰秒、非法日期、隐式转换和精度截断。

定义 filter 和行 CASE 的 WHEN 可将 [024 取日](../024-temporal-types/spec.md) 和 [025 分桶](../025-time-grain/spec.md) 作为比较或空值判断的列侧。来源只引用输入列，消费只引用公开维度。暂不扩展 BETWEEN、任意函数、动态时间、时间算术和结果位置的字面量。

格式、范围与类型错误为 `TYPE_ERROR`，定义和来源定位 `definition` 的对应字段，消费定位 `plan` 的 `/query`。越权列和额外语法沿用 `UNKNOWN_FIELD`、`UNSUPPORTED_SYNTAX`。HTTP 422，CLI 退出 2。

- H2601 两类来源执行区间、反向比较、日期函数及行 CASE，覆盖纪元前微秒、闰日和纳秒范围外时间。
- H2602 拒绝非法值、精度、混型与越权表达式，核对阶段与路径。
- H2603 Router 与四种 CLI 输入的成功和错误响应一致。
- H2604 Doris 参数类型、顺序、过滤血缘和零扫描可核对，两种策略拒绝必要列损失及错误会话。
- H2605 DataFusion 与手算对照纽约跳时与回拨、季度端点、空值和空集。
- H2606 固定构建 Doris 执行自动候选，比较值、类型与顺序，记录协议差异，生产仍为 `Unverified`。
