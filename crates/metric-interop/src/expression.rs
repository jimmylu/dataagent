//! 表达式检查：只放行两侧执行结果相同的写法，其余逐项归到规则。
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, CastKind, DataType, DuplicateTreatment, Expr, Function, FunctionArg,
    FunctionArgExpr, FunctionArguments, Ident, ObjectNamePart, SelectItem, SetExpr, Statement,
    TableFactor, UnaryOperator, Value,
};
use datafusion::sql::sqlparser::dialect::PostgreSqlDialect;
use datafusion::sql::sqlparser::parser::Parser;
use datafusion::sql::sqlparser::tokenizer::Token;

use crate::rules::{self, Rule};
use crate::{Facts, Findings};

/// Spark 在结果精度超过 38 时保留的最小标度；标度不超过它就不会被缩减。
const SAFE_SCALE: usize = 6;

/// 表达式里的标识符指什么。
pub(crate) enum Scope<'a> {
    /// 来源列。`measures` 说明 `MEASURE(x)` 如何处理。
    Columns { measures: Measures },
    /// Ossie 指标：必须写成 `数据集.字段`。每个数据集给出字段名与它是否就是同名列。
    Fields(&'a [(String, Vec<(String, bool)>)]),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measures {
    /// 参考引擎拒绝，记为未执行。
    Unexecuted,
    /// 所在版本允许，由版本规则覆盖。
    Allowed,
    /// 该格式没有这个函数。
    Unknown,
}

struct Scan<'a> {
    scope: &'a Scope<'a>,
    facts: &'a Facts,
    path: &'a str,
    out: &'a mut Findings,
}

/// 名称能否不加引号地被两侧同样解析。
fn bare(ident: &Ident) -> bool {
    ident.quote_style.is_none()
        && ident
            .value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn function_name(function: &Function) -> Option<String> {
    match function.name.0.as_slice() {
        [ObjectNamePart::Identifier(ident)] if bare(ident) => {
            Some(ident.value.to_ascii_uppercase())
        }
        _ => None,
    }
}

/// 没有修饰的参数列表：是否带 `DISTINCT`，以及各个参数。
fn arguments(function: &Function) -> Option<(bool, Vec<&FunctionArgExpr>)> {
    let FunctionArguments::List(list) = &function.args else {
        return None;
    };
    let plain = function.filter.is_none()
        && function.over.is_none()
        && function.null_treatment.is_none()
        && function.within_group.is_empty()
        && matches!(function.parameters, FunctionArguments::None)
        && list.clauses.is_empty();
    if !plain {
        return None;
    }
    let distinct = match list.duplicate_treatment {
        None => false,
        Some(DuplicateTreatment::Distinct) => true,
        Some(DuplicateTreatment::All) => return None,
    };
    let mut arguments = Vec::new();
    for argument in &list.args {
        let FunctionArg::Unnamed(argument) = argument else {
            return None;
        };
        arguments.push(argument);
    }
    Some((distinct, arguments))
}

/// 各个方法检查一个节点并返回它的值的标度上界；不是 Decimal 的值为 0。
impl Scan<'_> {
    fn add(&mut self, rule: &'static Rule, detail: impl std::fmt::Display) {
        self.out.add(rule, self.path, detail);
    }

    fn unverified(&mut self, what: impl std::fmt::Display) -> usize {
        self.add(&rules::UNVERIFIED, what);
        0
    }

    /// 引用来源表的一列。知道表的列却找不到这一列时，它指的是什么没有依据。
    fn column(&mut self, ident: &Ident) -> usize {
        if !bare(ident) {
            return self.unverified(format_args!("加引号或非 ASCII 的标识符 {ident}"));
        }
        match self.facts.scale(&ident.value) {
            Some(scale) => scale,
            None if self.facts.known() => self.unverified(format_args!("{ident} 不是来源表的列")),
            None => 0,
        }
    }

    /// 表达式是否就是一个平均值在两侧相同的来源列。
    fn averages(&self, expr: &Expr) -> bool {
        match (self.scope, expr) {
            (Scope::Columns { .. }, Expr::Identifier(ident)) => {
                bare(ident) && self.facts.averages(&ident.value)
            }
            (Scope::Fields(datasets), Expr::CompoundIdentifier(parts)) => match parts.as_slice() {
                [dataset, field] => {
                    datasets.iter().any(|(name, fields)| {
                        *name == dataset.value && fields.contains(&(field.value.clone(), true))
                    }) && self.facts.averages(&field.value)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn identifier(&mut self, parts: &[Ident]) -> usize {
        match (self.scope, parts) {
            (Scope::Columns { .. }, [ident]) => self.column(ident),
            (Scope::Columns { .. }, _) => self.unverified("带限定的标识符"),
            (Scope::Fields(datasets), [dataset, field]) if bare(dataset) && bare(field) => {
                let found = datasets
                    .iter()
                    .find(|(name, _)| *name == dataset.value)
                    .and_then(|(_, fields)| fields.iter().find(|(name, _)| *name == field.value));
                let rule = match found {
                    Some((_, true)) => return self.column(field),
                    Some((_, false)) => &rules::OSSIE_COMPUTED_FIELD,
                    None => &rules::OSSIE_UNKNOWN_FIELD,
                };
                self.add(rule, format_args!("{}.{}", dataset.value, field.value));
                0
            }
            (Scope::Fields(_), parts) => {
                let text = parts
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(".");
                self.add(&rules::OSSIE_UNKNOWN_FIELD, text);
                0
            }
        }
    }

    fn literal(&mut self, value: &Value) -> usize {
        match value {
            Value::Number(number, false) => {
                let text = number.to_string();
                let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
                let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
                if whole.is_empty() || !digits(whole) || !digits(fraction) || text.ends_with('.') {
                    self.unverified(format_args!("数字字面量 {text}"))
                } else {
                    fraction.len()
                }
            }
            Value::SingleQuotedString(text) if !text.contains('\\') => 0,
            other => self.unverified(format_args!("字面量 {other}")),
        }
    }

    fn function(&mut self, function: &Function) -> usize {
        let shape = function_name(function).zip(arguments(function));
        let Some((name, (distinct, arguments))) = shape else {
            return self.unverified(format_args!("函数调用 {function}"));
        };
        let expressions = arguments
            .iter()
            .filter_map(|argument| match argument {
                FunctionArgExpr::Expr(expr) => Some(expr),
                _ => None,
            })
            .collect::<Vec<_>>();
        let all = expressions.len() == arguments.len();
        match (name.as_str(), expressions.as_slice()) {
            ("COUNT", []) if !distinct && matches!(arguments[..], [FunctionArgExpr::Wildcard]) => 0,
            ("COUNT", [argument]) if all => {
                self.walk(argument);
                0
            }
            ("SUM" | "MIN" | "MAX", [argument]) if all && !distinct => self.walk(argument),
            ("AVG", [argument]) if all && !distinct => {
                if !self.averages(argument) {
                    self.add(&rules::AVG, function);
                }
                // 两侧都把 Decimal 平均值的标度加 4。
                self.walk(argument) + 4
            }
            ("ROUND", [argument, Expr::Value(places)])
                if all
                    && !distinct
                    && matches!(&places.value, Value::Number(number, false)
                        if number.to_string().bytes().all(|byte| byte.is_ascii_digit())) =>
            {
                self.walk(argument)
            }
            ("COALESCE", [_, ..]) if all && !distinct => {
                let mut scale = 0;
                for argument in expressions {
                    scale = scale.max(self.walk(argument));
                }
                scale
            }
            ("UPPER" | "LOWER", [argument]) if all && !distinct => {
                self.walk(argument);
                0
            }
            ("DATE_TRUNC", _) => {
                self.add(&rules::DATE_TRUNC, function);
                0
            }
            ("MEASURE", [Expr::Identifier(ident)]) if all && !distinct && bare(ident) => {
                match self.scope {
                    Scope::Columns {
                        measures: Measures::Allowed,
                    } => {}
                    Scope::Columns {
                        measures: Measures::Unexecuted,
                    } => self.add(&rules::MEASURE_REFERENCE, function),
                    _ => return self.unverified(format_args!("函数调用 {function}")),
                }
                0
            }
            _ => self.unverified(format_args!("函数调用 {function}")),
        }
    }

    /// 算术结果的标度。参考引擎在结果精度超过 38 时把标度缩到不低于 6，
    /// 所以标度不超过 6 的结果不会被缩减。
    fn arithmetic(&mut self, expr: &Expr, scale: usize) -> usize {
        if scale > SAFE_SCALE && self.facts.known() {
            self.add(
                &rules::DECIMAL_SCALE,
                format_args!("{expr} 的标度可达 {scale}"),
            );
        }
        scale
    }

    fn walk(&mut self, expr: &Expr) -> usize {
        match expr {
            Expr::Identifier(ident) => self.identifier(std::slice::from_ref(ident)),
            Expr::CompoundIdentifier(parts) => self.identifier(parts),
            Expr::Value(value) => self.literal(&value.value),
            Expr::TypedString(typed) => match (&typed.data_type, &typed.value.value) {
                (DataType::Date, Value::SingleQuotedString(text)) if calendar(text) => 0,
                (DataType::Timestamp(..), _) => {
                    self.add(&rules::SESSION_ZONE, expr);
                    0
                }
                _ => self.unverified(format_args!("字面量 {expr}")),
            },
            Expr::Nested(inner) => self.walk(inner),
            Expr::IsNull(inner) | Expr::IsNotNull(inner) => {
                self.walk(inner);
                0
            }
            Expr::UnaryOp {
                op: UnaryOperator::Minus | UnaryOperator::Plus,
                expr,
            } => self.walk(expr),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => {
                self.walk(expr);
                0
            }
            Expr::BinaryOp { left, op, right } => {
                let (left, right) = (self.walk(left), self.walk(right));
                match op {
                    BinaryOperator::Multiply => self.arithmetic(expr, left + right),
                    BinaryOperator::Plus | BinaryOperator::Minus | BinaryOperator::Modulo => {
                        self.arithmetic(expr, left.max(right))
                    }
                    BinaryOperator::Divide => {
                        self.add(&rules::DIVISION, expr);
                        0
                    }
                    BinaryOperator::Eq
                    | BinaryOperator::NotEq
                    | BinaryOperator::Lt
                    | BinaryOperator::LtEq
                    | BinaryOperator::Gt
                    | BinaryOperator::GtEq
                    | BinaryOperator::And
                    | BinaryOperator::Or => 0,
                    other => self.unverified(format_args!("运算符 {other}")),
                }
            }
            Expr::Case {
                operand: None,
                conditions,
                else_result,
                ..
            } => {
                let mut scale = 0;
                for branch in conditions {
                    self.walk(&branch.condition);
                    scale = scale.max(self.walk(&branch.result));
                }
                if let Some(otherwise) = else_result {
                    scale = scale.max(self.walk(otherwise));
                }
                scale
            }
            Expr::Cast {
                kind: CastKind::Cast,
                expr: inner,
                data_type: DataType::Date,
                array: false,
                format: None,
            } => {
                self.add(&rules::SESSION_ZONE, expr);
                self.walk(inner);
                0
            }
            Expr::Function(function) => self.function(function),
            other => self.unverified(other),
        }
    }
}

/// `YYYY-MM-DD` 形式的日期文本。
fn calendar(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

fn parsed(text: &str) -> Option<Expr> {
    let mut parser = Parser::new(&PostgreSqlDialect {}).try_with_sql(text).ok()?;
    let expr = parser.parse_expr().ok()?;
    (parser.peek_token().token == Token::EOF).then_some(expr)
}

fn scanned(exprs: &[&Expr], path: &str, scope: &Scope<'_>, facts: &Facts, out: &mut Findings) {
    let mut scan = Scan {
        scope,
        facts,
        path,
        out,
    };
    for expr in exprs {
        scan.walk(expr);
    }
}

/// 检查一个表达式文本，把差异记到 `out`。
pub(crate) fn check(text: &str, path: &str, scope: &Scope<'_>, facts: &Facts, out: &mut Findings) {
    match parsed(text) {
        Some(expr) => scanned(&[&expr], path, scope, facts, out),
        None => out.add(&rules::UNPARSED, path, text.trim()),
    }
}

/// 表达式是否就是给定名称的裸标识符。
pub(crate) fn names(text: &str, name: &str) -> bool {
    matches!(parsed(text), Some(Expr::Identifier(ident)) if bare(&ident) && ident.value == name)
}

/// 已验证形态的 SQL 来源：`SELECT 列… FROM 单表 [WHERE 条件]`。
pub(crate) struct Query {
    /// `FROM` 的表名。
    pub(crate) table: String,
    filter: Option<Expr>,
}

impl Query {
    /// 检查 `WHERE` 条件。投影只有列名，视图里的列就是表里的同名列。
    pub(crate) fn check(&self, path: &str, facts: &Facts, out: &mut Findings) {
        let scope = Scope::Columns {
            measures: Measures::Unknown,
        };
        let exprs = self.filter.iter().collect::<Vec<_>>();
        scanned(&exprs, path, &scope, facts, out);
    }
}

/// 读取 SQL 来源。不属于已验证形态时记下条目并返回 `None`。
pub(crate) fn query(text: &str, path: &str, out: &mut Findings) -> Option<Query> {
    let Ok(statements) = Parser::parse_sql(&PostgreSqlDialect {}, text) else {
        out.add(&rules::UNPARSED, path, "SQL 来源");
        return None;
    };
    let shaped = || {
        let [Statement::Query(query)] = statements.as_slice() else {
            return None;
        };
        let SetExpr::Select(select) = query.body.as_ref() else {
            return None;
        };
        let [from] = select.from.as_slice() else {
            return None;
        };
        let TableFactor::Table { name, .. } = &from.relation else {
            return None;
        };
        let mut parts = Vec::new();
        for part in &name.0 {
            match part {
                ObjectNamePart::Identifier(ident) if bare(ident) => {
                    parts.push(ident.value.as_str())
                }
                _ => return None,
            }
        }
        let mut items = Vec::new();
        for item in &select.projection {
            let column = match item {
                SelectItem::UnnamedExpr(Expr::Identifier(ident)) => bare(ident),
                SelectItem::Wildcard(_) => item.to_string() == "*",
                _ => false,
            };
            if !column {
                return None;
            }
            items.push(item.to_string());
        }
        // 把认识的部分重新拼出来；与原查询的规范文本不同就说明还有别的子句。
        let table = parts.join(".");
        let filter = select
            .selection
            .as_ref()
            .map(|expr| format!(" WHERE {expr}"))
            .unwrap_or_default();
        let rebuilt = format!("SELECT {} FROM {table}{filter}", items.join(", "));
        (rebuilt == query.to_string()).then(|| Query {
            table,
            filter: select.selection.clone(),
        })
    };
    let query = shaped();
    if query.is_none() {
        out.add(&rules::SOURCE_QUERY, path, "");
    }
    query
}

#[cfg(test)]
mod tests {
    use metric_compiler::contract::{Catalog, Column, Table};

    use super::*;

    fn facts() -> Facts {
        let column = |name: &str, tag: &str| Column {
            name: name.to_owned(),
            data_type: tag.to_owned(),
            nullable: true,
        };
        let catalog = Catalog {
            tables: vec![Table {
                name: "t".to_owned(),
                columns: vec![
                    column("n", "int64"),
                    column("s", "utf8"),
                    column("d", "date"),
                    column("a", "decimal(12,2)"),
                    column("fine", "decimal(34,3)"),
                    column("wide", "decimal(35,3)"),
                    column("deep", "decimal(20,7)"),
                ],
            }],
        };
        Facts::new(Some(&catalog), Some("t"))
    }

    fn rules_of(text: &str, scope: &Scope<'_>, facts: &Facts) -> Vec<&'static str> {
        let mut out = Findings::default();
        check(text, "/x", scope, facts, &mut out);
        out.0
            .iter()
            .map(|finding| {
                assert_eq!(finding.path, "/x");
                finding.rule
            })
            .collect()
    }

    /// H6203 的表达式部分：已验证集合的边界，逐个写法对应到规则。
    #[test]
    fn classifies_expressions() {
        let facts = facts();
        let columns = |measures| Scope::Columns { measures };
        let plain = columns(Measures::Unknown);
        let none: [&str; 0] = [];
        for text in [
            "n",
            "N + 1",
            "-n * 2 % 3",
            "(n)",
            "a * n",
            "a * 1.5",
            "a + a - a",
            "fine * 1.25",
            "a * 0.0001",
            "a * a * a",
            "deep",
            "SUM(deep)",
            "COALESCE(deep, 0)",
            "CASE WHEN deep > 0.00000001 THEN 1 ELSE 0 END * 2",
            "SUM(a)",
            "sum(a * n)",
            "MIN(n)",
            "MAX(a)",
            "COUNT(*)",
            "COUNT(s)",
            "COUNT(DISTINCT s)",
            "AVG(a)",
            "AVG(fine)",
            "ROUND(SUM(a), 1)",
            "COALESCE(SUM(a), 0)",
            "UPPER(s)",
            "LOWER(s)",
            "CASE WHEN n > 0 AND s = 'x' OR NOT (n <> 1) THEN 1 ELSE 0 END",
            "s IS NULL",
            "s IS NOT NULL",
            "n >= 1",
            "n <= 1",
            "n < 1",
            "d >= DATE '2024-01-31'",
            "s = 'it''s'",
            "+n",
        ] {
            assert_eq!(rules_of(text, &plain, &facts), none, "{text}");
        }
        let cases: &[(&str, &[&str])] = &[
            ("n / 2", &["division.operator"]),
            ("SUM(a) / COUNT(*)", &["division.operator"]),
            ("AVG(n)", &["aggregate.avg"]),
            ("AVG(wide)", &["aggregate.avg"]),
            ("AVG(a + 1)", &["aggregate.avg"]),
            ("AVG(DISTINCT a)", &["expression.unverified"]),
            ("deep + 1", &["decimal.scale"]),
            ("a * a * a * a", &["decimal.scale"]),
            ("a * 0.00001", &["decimal.scale"]),
            ("SUM(deep) - 1", &["decimal.scale"]),
            ("AVG(fine) * 1", &["decimal.scale"]),
            ("fine * fine * fine", &["decimal.scale"]),
            ("CAST(d AS DATE)", &["time.session_zone"]),
            (
                "d > TIMESTAMP '2024-01-01 00:00:00'",
                &["time.session_zone"],
            ),
            ("DATE_TRUNC('month', d)", &["time.date_trunc"]),
            ("SUM(n", &["expression.unparsed"]),
            ("n n", &["expression.unparsed"]),
            ("", &["expression.unparsed"]),
            ("missing + 1", &["expression.unverified"]),
            ("\"n\"", &["expression.unverified"]),
            ("t.n", &["expression.unverified"]),
            ("NULL", &["expression.unverified"]),
            ("TRUE", &["expression.unverified"]),
            ("1e3", &["expression.unverified"]),
            ("E'a\\n'", &["expression.unverified"]),
            ("s = 'a\\b'", &["expression.unverified"]),
            ("DATE '2024-1-31'", &["expression.unverified"]),
            ("CAST(n AS BIGINT)", &["expression.unverified"]),
            ("n::date", &["expression.unverified"]),
            ("TRY_CAST(s AS DATE)", &["expression.unverified"]),
            ("s || s", &["expression.unverified"]),
            ("n IN (1, 2)", &["expression.unverified"]),
            ("n BETWEEN 1 AND 2", &["expression.unverified"]),
            ("s LIKE 'a%'", &["expression.unverified"]),
            ("CASE n WHEN 1 THEN 2 END", &["expression.unverified"]),
            ("SUM(DISTINCT n)", &["expression.unverified"]),
            ("COUNT(ALL n)", &["expression.unverified"]),
            ("COUNT(n, n)", &["expression.unverified"]),
            ("SUM(n) FILTER (WHERE n > 0)", &["expression.unverified"]),
            ("SUM(n) OVER ()", &["expression.unverified"]),
            ("ROUND(a)", &["expression.unverified"]),
            ("ROUND(a, -1)", &["expression.unverified"]),
            ("ROUND(a, n)", &["expression.unverified"]),
            ("COALESCE()", &["expression.unverified"]),
            ("ABS(n)", &["expression.unverified"]),
            ("pg_catalog.upper(s)", &["expression.unverified"]),
            ("MEASURE(n)", &["expression.unverified"]),
            ("EXISTS (SELECT 1)", &["expression.unverified"]),
            (
                "n / 2 + CAST(d AS DATE)",
                &["division.operator", "time.session_zone"],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(rules_of(text, &plain, &facts), *expected, "{text}");
        }

        // 度量引用：0.1 没有可对照的结果，1.1 由版本规则覆盖。
        let reference = "MEASURE(total) - MEASURE(n)";
        let unexecuted = columns(Measures::Unexecuted);
        assert_eq!(
            rules_of(reference, &unexecuted, &facts),
            ["unity.measure_reference"]
        );
        assert_eq!(
            rules_of(reference, &columns(Measures::Allowed), &facts),
            none
        );
        assert_eq!(
            rules_of("MEASURE(t.n)", &unexecuted, &facts),
            ["expression.unverified"]
        );

        // 没有 catalog：不知道列的类型，平均值按不一致处理，标度不作判断。
        let blind = Facts::new(None, None);
        assert_eq!(rules_of("AVG(a)", &plain, &blind), ["aggregate.avg"]);
        assert_eq!(rules_of("deep * deep + missing", &plain, &blind), none);

        // Ossie 指标：只能引用已声明且就是来源列的 数据集.字段。
        let datasets = vec![(
            "t".to_owned(),
            vec![("a".to_owned(), true), ("day".to_owned(), false)],
        )];
        let fields = Scope::Fields(&datasets);
        assert_eq!(rules_of("SUM(t.a)", &fields, &facts), none);
        assert_eq!(rules_of("AVG(t.a)", &fields, &facts), none);
        assert_eq!(rules_of("AVG(t.a)", &fields, &blind), ["aggregate.avg"]);
        for (text, rule) in [
            ("COUNT(t.day)", "ossie.computed_field"),
            ("SUM(t.b)", "ossie.unknown_field"),
            ("SUM(u.a)", "ossie.unknown_field"),
            ("SUM(a)", "ossie.unknown_field"),
            ("SUM(c.t.a)", "ossie.unknown_field"),
            ("MEASURE(a)", "expression.unverified"),
        ] {
            assert_eq!(rules_of(text, &fields, &facts), [rule], "{text}");
        }

        assert!(names("a", "a"));
        assert!(!names("A", "a"));
        assert!(!names("\"a\"", "a"));
        assert!(!names("a + 0", "a"));
    }

    fn source(text: &str, facts: &Facts) -> (Option<String>, Vec<&'static str>) {
        let mut out = Findings::default();
        let query = query(text, "/source", &mut out);
        if let Some(query) = &query {
            query.check("/source", facts, &mut out);
        }
        let rules = out.0.iter().map(|finding| finding.rule).collect();
        (query.map(|query| query.table), rules)
    }

    /// H6203 的 SQL 来源部分：只有单表的列投影与 WHERE 属于已验证的形态。
    #[test]
    fn classifies_source_queries() {
        let facts = facts();
        for (text, table) in [
            ("SELECT n, a FROM t", "t"),
            ("select * from t where n > 0", "t"),
            (
                "SELECT n FROM c.s.t WHERE s IS NOT NULL AND n % 2 = 0",
                "c.s.t",
            ),
        ] {
            assert_eq!(
                source(text, &facts),
                (Some(table.to_owned()), vec![]),
                "{text}"
            );
        }
        // 条件里的写法照样逐项检查。
        assert_eq!(
            source("SELECT n FROM t WHERE n / 2 > 1", &facts),
            (Some("t".to_owned()), vec!["division.operator"])
        );
        for text in [
            "SELECT n AS m FROM t",
            "SELECT n + 1 FROM t",
            "SELECT t.n FROM t",
            "SELECT \"n\" FROM t",
            "SELECT DISTINCT n FROM t",
            "SELECT n FROM t AS x",
            "SELECT n FROM \"T\"",
            "SELECT n FROM t, u",
            "SELECT n FROM t JOIN u ON t.n = u.n",
            "SELECT n FROM (SELECT n FROM t) AS x",
            "SELECT n FROM t GROUP BY n",
            "SELECT n FROM t WHERE n > 0 HAVING n > 1",
            "SELECT n FROM t ORDER BY n",
            "SELECT n FROM t LIMIT 1",
            "SELECT n FROM t UNION ALL SELECT n FROM t",
            "WITH x AS (SELECT n FROM t) SELECT n FROM x",
            "SELECT n FROM t; SELECT n FROM t",
            "SELECT 1",
            "DELETE FROM t",
        ] {
            assert_eq!(
                source(text, &facts),
                (None, vec!["unity.source_query"]),
                "{text}"
            );
        }
        // 本地解析器不认识的写法。
        for text in ["SELECT n FROM (", "SELECT * EXCLUDE (n) FROM t"] {
            assert_eq!(
                source(text, &facts),
                (None, vec!["expression.unparsed"]),
                "{text}"
            );
        }
    }
}
