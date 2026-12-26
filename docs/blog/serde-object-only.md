> **发布信息**（复制到公众号后台对应字段，正文从分隔线之后开始）

- **标题**：serde 进阶：把「必须是 JSON 对象」写进传输合同
- **摘要**：serde_json 默认允许用数组按位置反序列化结构体。本文用 newtype + deserialize_with + 自定义 Visitor，把「必须是 JSON 对象」变成可组合、可测试的契约。
- **关键词**：Rust、serde、JSON、API 契约、反序列化
- **封面建议**：`{ }` 与 `[ ]` 的对比图，或一张 contract.rs 的代码截图
- **代码位置**：metric_view 项目 `crates/metric-compiler/src/contract.rs`

---

**导语**

用 Rust 写 API 时，你有没有想过：客户端把一个 JSON 对象换成数组，服务端会照单全收？

serde_json 默认允许用数组「按位置」反序列化结构体。多数时候无伤大雅，但当 JSON 是对外契约时，它就是一个「合法却不该合法」的后门。

本文用一个不到 40 行的模式，把「必须是 JSON 对象」写进传输合同，并且做到零侵入、可组合、可测试。

## 一、一个被悄悄接受的请求

先看一个反直觉的现象。定义一个再普通不过的结构体：

```rust
#[derive(Deserialize)]
struct Table {
    name: String,
    columns: Vec<Column>,
}
```

下面这个对象能反序列化，这没问题：

```json
{"name": "sales", "columns": [...]}
```

**但下面这个数组也能**：

```json
["sales", [["amount", "int64", true]]]
```

serde_json 会按**字段声明顺序**，把数组元素逐个喂给结构体。

字段一旦调换声明顺序，同一份 JSON 的含义就变了；更糟的是，这种「位置式」写法从来不在我们的契约里，却能一路绿灯通过反序列化。

在 metric_view 项目里，这不是风格问题，而是合同问题。

请求体、catalog、每张表、每一列都有固定的对象形状。规格要求「未知 JSON 字段按合同拒绝」，自然也不允许「用数组冒充对象」。

## 二、为什么会这样：deserialize_struct ≠ deserialize_map

serde 的 `Deserializer` 不是「解析器」，而是一组**带期望的入口方法**。

结构体 derive 出来的实现，调用的是 `deserialize_struct`。而 serde_json 对它**很宽容**：

- 遇到 `{...}`，走 `visit_map`；
- 遇到 `[...]`，走 `visit_seq`，按位置依次填字段。

对比一下 `deserialize_map`：它只接受对象，遇到数组直接报错。

- `deserialize_struct`：对象 ✅ ／ 数组 ✅（按位置）
- `deserialize_map`：对象 ✅ ／ 数组 ❌

> 结论：只要把「默认走 deserialize_struct」换成「走 deserialize_map」，后门就堵住了。难点是怎么换——我们并不想给每个模型手写 `Deserialize`。

## 三、三行代码的解法

```rust
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Object<T>(#[serde(deserialize_with = "object")] T);
```

配套的两个函数（略去 use 导入）：

```rust
fn object<'de, Data, Model>(data: Data)
    -> Result<Model, Data::Error>
where
    Data: Deserializer<'de>,
    Model: Deserialize<'de>,
{
    struct ObjectVisitor<Model>(PhantomData<Model>);

    impl<'de, Model: Deserialize<'de>>
        Visitor<'de> for ObjectVisitor<Model>
    {
        type Value = Model;

        fn expecting(&self, f: &mut Formatter<'_>)
            -> fmt::Result
        {
            f.write_str("JSON对象")
        }

        fn visit_map<Map: MapAccess<'de>>(self, map: Map)
            -> Result<Model, Map::Error>
        {
            Model::deserialize(
                MapAccessDeserializer::new(map)
            )
        }
    }

    data.deserialize_map(ObjectVisitor(PhantomData))
}
```

用起来几乎零侵入：

```rust
pub struct CompileRequest {
    pub input_dialect: String,
    pub semantic_profile: String,
    #[serde(deserialize_with = "object")]
    pub metric_view: MetricViewInput,
    #[serde(deserialize_with = "object")]
    pub catalog: Catalog,
    pub query: String,
}

pub struct Catalog {
    #[serde(deserialize_with = "objects")]
    pub tables: Vec<Table>,
}
```

入口处再包住整个文档：

```rust
serde_json::from_slice::<Object<Self>>(bytes)
    .map(|request| request.0)
```

模型自己一个字的 `Deserialize` 都不用改。

## 四、逐层拆解这个模式

### 1. newtype 包装是「透明」的

`Object<T>` 是单字段元组结构体。serde 为它生成的实现是：

```rust
deserializer.deserialize_newtype_struct(
    "Object",
    visitor,
)
// visitor 里：
// fn visit_newtype_struct(d) { Ok(Object(字段反序列化(d))) }
```

而 serde_json 对 `deserialize_newtype_struct` 的实现是 `visitor.visit_newtype_struct(self)`——**原样透传**，不包装、不缓冲。

所以内层字段拿到的还是同一个 JSON deserializer。这正是我们想要的：wrapper 只负责「换入口」，不改变数据流。

为什么选 newtype，而不是给每个模型手写 `Deserialize`？

因为它**可组合**：能套在根（`Object<Self>`）、套在 `Vec` 元素（`Vec<Object<T>>`）、套在任意嵌套字段上；而模型本身的 derive 保持极简，只有 `deny_unknown_fields` 和 `rename`。

### 2. deserialize_with：换掉这个字段的反序列化

这是字段级属性，作用是把默认的 `T::deserialize(d)` 换成 `object(d)`。

serde 要求签名形如：

```rust
fn<'de, D: Deserializer<'de>>(D)
    -> Result<T, D::Error>
```

注意它是**自由函数**而非方法——derive 只是按路径调用它。

### 3. bound：别让 derive 猜你的约束

```rust
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
```

它覆盖 derive 自动生成的 where 子句，最终等价于：

```rust
impl<'de, T> Deserialize<'de> for Object<T>
where
    T: Deserialize<'de>,
{ /* … */ }
```

为什么要显式写？

因为**用了 `deserialize_with`，derive 就不知道自定义函数真正需要什么约束**，只能按字段类型去猜。这里内层 `object()` 需要 `Model: Deserialize<'de>`，写死它，等于把 wrapper 的真实契约固定下来。

一个常见场景：如果自定义函数需要的是 `T: FromStr` 这类完全不同的约束，默认推断出的 `T: Deserialize<'de>` 就是**错的**——那时 `bound` 不是装饰，而是必须的修正。

### 4. 自定义 Visitor：只实现 visit_map

serde 的 `Visitor` 是一个「我期望什么，你给我什么」的回调接口：

- `type Value`：产出什么；
- `visit_map` / `visit_seq` / `visit_str` / `visit_i64` …：各种输入形状的回调；
- **没实现的方法都有默认实现**，统一返回 `Err(invalid_type(Unexpected::X, &self))`。

所以「只实现 `visit_map`」就等于「只接受对象」。数组会走到默认的 `visit_seq`，直接变成类型错误。

`PhantomData<Model>` 只是为了携带类型参数——visitor 自己不存任何数据。

### 5. expecting：让错误信息说人话

```rust
f.write_str("JSON对象")
```

它的返回值会被拼进错误信息：`invalid type: sequence, expected JSON对象`。

如果不写，默认文案会是 `expected struct Table` 之类——把内部类型名暴露给调用方，而且会随重构漂移。固定成契约级的措辞，错误信息就稳定可测。

### 6. MapAccessDeserializer：不缓冲、不重解析

```rust
Model::deserialize(MapAccessDeserializer::new(map))
```

`map` 是**已经进入**的键值流（`MapAccess<'de>`）。`serde::de::value::MapAccessDeserializer` 把它适配成一个 `Deserializer`，它的 `deserialize_any` / `deserialize_struct` 等全部转发到 `visitor.visit_map(self.0)`。

这一行有两个效果：

1. **零额外分配**：不需要先转成 `serde_json::Value` 再解析，事件流直接喂给内层模型；
2. **内层模型也拿不到 seq 路径**：这个 deserializer 只能产出 map，即使内层 derive 允许数组也进不来——双重保险。

## 五、数组元素也要管

数组是另一个入口。

`Vec<T>::deserialize` 走 `deserialize_seq`，每个元素又回到结构体的 `deserialize_struct`，于是**数组元素同样能冒充对象**。

所以要把 wrapper 套进 `Vec`：

```rust
fn objects<'de, Data, Model>(data: Data)
    -> Result<Vec<Model>, Data::Error>
where
    Data: Deserializer<'de>,
    Model: Deserialize<'de>,
{
    let items = Vec::<Object<Model>>::deserialize(data)?;
    Ok(items
        .into_iter()
        .map(|item| item.0)
        .collect())
}
```

- 外层：`Vec` 要求序列 → 保证是 JSON 数组；
- 元素：按 `Object<Model>` 反序列化 → 每个元素强制 `deserialize_map`；
- 最后 `.0` 拆包，wrapper 只是约束，不进入模型。

## 六、数据流全景

```text
JSON 字节
  → from_slice::<Object<CompileRequest>>
  → deserialize_newtype_struct（serde_json 透传）
  → object(d)：d.deserialize_map(ObjectVisitor)
  → ObjectVisitor::visit_map(map)
  → MapAccessDeserializer::new(map)
  → CompileRequest::deserialize
      ├─ 字段 metric_view      → object()
      └─ 字段 catalog.tables   → objects()
```

## 七、怎么验证

这类「必须拒绝」的合同，最容易被无声破坏——后人加一个字段，忘了套 `objects`。

所以测试要**逐层**打。项目里的做法是：把每一层的对象替换成「按 key 顺序取值的数组」，再断言必须报错。

```rust
for (path, keys) in [
    ("", &["input_dialect", "semantic_profile",
           "metric_view", "catalog", "query"][..]),
    ("/metric_view", &["name", "definition"]),
    ("/catalog", &["tables"]),
    ("/catalog/tables/0", &["name", "columns"]),
    ("/catalog/tables/0/columns/0",
        &["name", "type", "nullable"]),
] {
    let mut input = request();
    let object = input.pointer_mut(path).unwrap();
    *object = Value::Array(
        keys.iter().map(|k| object[*k].clone()).collect()
    );
    let result =
        CompileRequest::from_json(&serde_json::to_vec(&input)?);
    assert!(result.is_err(), "{path}接受了数组");
}
```

这个测试同时锁定了一件事：**根、嵌套对象、数组元素三层都必须收紧**，漏掉任何一层都会红。

## 八、错误如何落到 wire 层

serde 的错误类型是 `Data::Error`（这里是 `serde_json::Error`，带行列号），一路保留到入口函数，再映射成项目自己的诊断：

```rust
fn invalid_json(path: &str, error: serde_json::Error)
    -> CompileError
{
    CompileError::new(
        ErrorCode::InvalidRequest,
        Stage::Request,
        path,
        error.to_string(),
    )
}
```

于是「数组冒充对象」最终表现为 `INVALID_REQUEST / request`，与「未知字段」「缺必填字段」同一类——它们都属于**形状层**。

而 `type: "decimal"`、写坏的 YAML 文本**故意不在这一层拦**，留给绑定器分类诊断。这条分层在测试里也有明确断言。

## 九、五个容易踩的坑

**1. 严格入口只有一个。**

只有 `from_json` 包了 `Object<Self>`。直接 `serde_json::from_value::<CompileRequest>(...)` 不经过根包装，根仍可能接受数组。字段上的 `object` / `objects` 则在任何入口都生效。

如果你的代码里有 `from_value` 的旁路，记得单独约束。

**2. 新增 `Vec` 字段时最容易漏。**

`Vec<Table>`、`Vec<Column>` 不会自动继承约束。加字段时问一句：这个数组的元素，能不能是数组？

**3. 它只管「值的形状」，不管「键的集合」。**

`deny_unknown_fields` 负责未知键，`object` / `objects` 负责「必须是对象」。两者互补，缺一不可——未知字段检查对 `["sales", [...]]` 完全无感。

**4. 别和 flatten 混用。**

`#[serde(flatten)]` 与 `deny_unknown_fields` 不兼容（serde 文档明确说明），也会打乱你用 `deserialize_with` 建立的形状约束。

遇到「既想展平、又要严格形状」的需求，先重新审视 DTO 设计。

**5. 别到处滥用。**

如果某个字段在语义上就是标量或数组（比如 `query: String`、`tags: Vec<String>`），套 `object` 只会把错误信息变差。它只该用在**本身是结构体**的位置。

## 十、可复用模板

```rust
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt::{self, Formatter};
use std::marker::PhantomData;

/// 强制单个值必须是「对象 / map」
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Object<T>(#[serde(deserialize_with = "object")] T);

fn object<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct V<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
        type Value = T;

        fn expecting(&self, f: &mut Formatter<'_>)
            -> fmt::Result
        {
            f.write_str("JSON对象")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A)
            -> Result<T, A::Error>
        {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    d.deserialize_map(V(PhantomData))
}

/// 强制是「数组，且每个元素是对象」
fn objects<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Vec::<Object<T>>::deserialize(d)?
        .into_iter()
        .map(|item| item.0)
        .collect())
}
```

如果你的约束不是「必须是对象」而是别的（比如「必须是字符串」），把 `deserialize_map` 换成 `deserialize_str` / `deserialize_seq` / `deserialize_any`，或者在 `visit_*` 里加自定义判断即可——骨架完全一样。

## 十一、小结

这个模式可以概括成一句话：

> 借 newtype 的透传语义，把「结构体默认走 deserialize_struct」偷换成「走 deserialize_map」，再用一个只实现 visit_map 的 Visitor 收口。

它的优点是：

- **零侵入**：模型照常 derive，约束集中在一处；
- **可组合**：根、嵌套字段、数组元素都能套；
- **零拷贝**：不引入 `Value` 中转，不重复解析；
- **错误可读**：`expecting` 决定文案，错误类型全程保留格式层信息。

最后提醒一句：这类约束的价值不在于「多写几行代码」，而在于它把一个**容易被默认行为悄悄绕过的合同**，变成了**编译期可组合、测试期可锁定**的东西。

serde 的默认行为在大多数时候正是我们想要的；只有在它与你的 wire 合同冲突时，才值得祭出这一招。

---

你觉得这个模式在你的项目里用得上吗？欢迎在评论区聊聊你遇到过的「serde 默认行为坑」。

如果这篇文章对你有帮助，欢迎**点赞、在看、分享**三连，也可以关注公众号，第一时间收到后续的 Rust 工程实践。

*本文示例代码来自 metric_view 项目的 `crates/metric-compiler/src/contract.rs` 与 `tests/contract.rs`，为便于阅读略去了部分导入。*
