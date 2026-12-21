//! 规则目录：每条规则的种类、适用格式、依据与对应的差分用例。
use serde::Serialize;

/// 差异条目的种类，决定判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// 两侧执行过，结果不同。
    Divergent,
    /// 本地无法表达，或草稿没有通过本地校验。
    Unsupported,
    /// 没有执行依据。
    Unverified,
    /// 不影响结果的声明或描述，本地没有对应位置。
    Dropped,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Divergent => "divergent",
            Self::Unsupported => "unsupported",
            Self::Unverified => "unverified",
            Self::Dropped => "dropped",
        }
    }
}

/// 规则适用的外部格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applies {
    Both,
    Unity,
    Ossie,
}

/// 一条规则。`id` 是稳定的机器合同。
#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: &'static str,
    pub kind: Kind,
    pub applies: Applies,
    /// `validation/interop/cases.json` 中触发这条规则的用例。
    pub cases: &'static [&'static str],
    pub summary: &'static str,
}

macro_rules! rules {
    ($($name:ident = $id:literal, $kind:ident, $applies:ident, [$($case:literal),*], $summary:literal;)*) => {
        $(pub(crate) static $name: Rule = Rule {
            id: $id,
            kind: Kind::$kind,
            applies: Applies::$applies,
            cases: &[$($case),*],
            summary: $summary,
        };)*
        /// 全部规则，按支持矩阵的顺序。
        pub static RULES: &[&Rule] = &[$(&$name),*];
    };
}

rules! {
    DIVISION = "division.operator", Divergent, Both,
        ["ratio_int64", "ratio_int64_zero", "ratio_decimal", "ratio_decimal_zero", "ratio_decimal_count", "dim_int_division"],
        "除法的结果类型、舍入与除零行为不同";
    AVG = "aggregate.avg", Divergent, Both, ["avg_int64"],
        "AVG 只在参数是精度不超过 34 的 Decimal 列时一致";
    DECIMAL_SCALE = "decimal.scale", Divergent, Both, ["dim_decimal_scale"],
        "Decimal 算术的标度可能超过 6，结果精度超过 38 时两侧的标度不同";
    SESSION_ZONE = "time.session_zone", Divergent, Both, ["time_cast_date", "filter_timestamp"],
        "结果依赖外部会话时区，本地固定按 UTC";
    DATE_TRUNC = "time.date_trunc", Divergent, Both,
        ["time_week_timestamp", "time_week_date", "time_month_date"],
        "DATE_TRUNC 的结果类型与时区不同";
    UNVERIFIED = "expression.unverified", Unverified, Both,
        ["aggregate_filter_clause", "fn_try_divide", "fn_count_if", "fn_approx_distinct", "fn_trunc_week",
         "dim_concat", "dim_simple_case", "filter_in_list", "filter_between", "filter_like",
         "dimension_reference", "measure_over_dimension"],
        "写法不在已验证集合内";
    UNPARSED = "expression.unparsed", Unsupported, Both, ["fn_div_operator"],
        "本地解析器无法解析";
    NAME = "name.unsupported", Unsupported, Both, ["name_mixed_case"],
        "名称不是 1—63 字节的小写 ASCII 标识符";
    UNKNOWN_KEY = "structure.unknown_key", Unsupported, Both, [],
        "该版本没有定义的键";
    INVALID = "structure.invalid", Unsupported, Both, [],
        "必需的键缺失或类型不符";
    METADATA = "metadata.dropped", Dropped, Both, [],
        "描述性元数据在本地没有对应位置";
    LOCAL_VALIDATION = "local.validation", Unsupported, Unity,
        ["aggregate_filter_clause", "dim_boolean", "fn_try_divide", "fn_count_if", "fn_approx_distinct",
         "fn_trunc_week", "count_literal", "min_max_date", "min_text", "dim_concat", "dim_simple_case",
         "filter_in_list", "filter_between", "filter_like", "filter_int_decimal_literal", "filter_date_text",
         "filter_timestamp_text", "dimension_reference", "measure_over_dimension", "fn_div_operator"],
        "草稿没有通过本地模型校验";
    LOCAL_UNVALIDATED = "local.unvalidated", Unverified, Unity, [],
        "没有提供 catalog，草稿未经本地模型校验";
    VERSION_UNEXECUTED = "unity.version_unexecuted", Unverified, Unity, ["version_1_1"],
        "该版本没有可执行的参考：Apache Spark 4.3.0 只接受 0.1";
    VERSION_UNKNOWN = "unity.version_unknown", Unsupported, Unity, [],
        "不认识的版本";
    JOINS = "unity.joins", Unsupported, Unity, [],
        "1.1 的 joins 没有自动映射，草稿是 0.1 的单一 source 结构";
    WINDOW = "unity.window", Unsupported, Unity, [],
        "窗口度量没有自动映射";
    PARAMETERS = "unity.parameters", Unsupported, Unity, [],
        "本地模型没有参数";
    MATERIALIZATION = "unity.materialization", Dropped, Unity, [],
        "物化配置在本地没有对应位置";
    SOURCE_QUERY = "unity.source_query", Unverified, Unity, [],
        "SQL 来源不是已验证的单表 SELECT 形态";
    MEASURE_REFERENCE = "unity.measure_reference", Unverified, Unity, ["measure_reference"],
        "0.1 的度量引用度量在参考引擎上建视图失败，没有可对照的结果";
    OSSIE_UNEXECUTED = "ossie.unexecuted", Unverified, Ossie, [],
        "Ossie 没有可执行的参考：Gravitino 2.0.0 保存定义但不计算指标";
    OSSIE_VERSION = "ossie.version", Unverified, Ossie, [],
        "版本不是 Gravitino 2.0.0 导出的 0.2.0.dev0";
    OSSIE_DATASETS = "ossie.datasets", Unsupported, Ossie, [],
        "本地模型只有单一来源，文档必须恰有一个数据集";
    OSSIE_RELATIONSHIPS = "ossie.relationships", Unsupported, Ossie, [],
        "数据集间关系在草稿的单一 source 里没有对应位置";
    OSSIE_SOURCE = "ossie.source", Unsupported, Ossie, [],
        "来源不是三段的小写标识符";
    OSSIE_DIALECT_MISSING = "ossie.dialect_missing", Unsupported, Ossie, [],
        "表达式没有 ANSI_SQL 方言";
    OSSIE_DIALECT_IGNORED = "ossie.dialect_ignored", Dropped, Ossie, [],
        "其他方言的表达式不参与评估";
    OSSIE_UNKNOWN_FIELD = "ossie.unknown_field", Unsupported, Ossie, [],
        "指标引用的不是已声明的 数据集.字段";
    OSSIE_COMPUTED_FIELD = "ossie.computed_field", Unsupported, Ossie, [],
        "指标引用了计算字段，本地度量不能引用维度";
    OSSIE_DATATYPE = "ossie.datatype", Unsupported, Ossie, [],
        "本地没有对应的类型";
    OSSIE_DECLARATION = "ossie.declaration", Dropped, Ossie, [],
        "类型、时间维度与键的声明不参与映射，本地类型取自表元数据";
}
