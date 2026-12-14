//! SQL解析、标识符折叠和谓词子集绑定。

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::common::{Column as DfColumn, ScalarValue};
use datafusion::logical_expr::{
    Expr, Operator, and, binary_expr, is_not_null, is_null, lit, not, or,
};
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, Expr as AstExpr, Function, FunctionArguments, Ident, ObjectName,
    ObjectNamePart, Query, Select, SelectFlavor, Statement, TableFactor, UnaryOperator, Value,
    Visit, Visitor, visit_expressions,
};
use datafusion::sql::sqlparser::dialect::{Dialect, PostgreSqlDialect};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::parser::{Parser, ParserError};
use datafusion::sql::sqlparser::tokenizer::{Token, TokenWithSpan};

use crate::{CompileError, ErrorCode, Stage};

pub(crate) mod grain;
mod row;
mod temporal;
pub(crate) use row::{
    CheckedOp, bind_row, bind_row_predicate, parse_field, round_type, typed_null,
};

/// 单个SQL字段的最大字节数。
pub(crate) const MAX_SQL_BYTES: usize = 16 * 1024;
/// 表达式深度包含叶节点。语句解析还会进入parse_statement和parse_query。
pub(crate) const MAX_AST_DEPTH: usize = 64;
const STATEMENT_RECURSION_LIMIT: usize = MAX_AST_DEPTH + 2;

/// 请求支持的标量类型标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScalarType {
    Utf8,
    Int64,
    Boolean,
    Date,
    Timestamp,
    Decimal(u8, i8),
}

impl ScalarType {
    fn decimal(precision: u8, scale: i8) -> Option<Self> {
        ((1..=38).contains(&precision) && (0..=precision as i8).contains(&scale))
            .then_some(Self::Decimal(precision, scale))
    }

    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "utf8" => Some(Self::Utf8),
            "int64" => Some(Self::Int64),
            "boolean" => Some(Self::Boolean),
            "date" => Some(Self::Date),
            "timestamp" => Some(Self::Timestamp),
            _ => {
                let (precision, scale) = tag
                    .strip_prefix("decimal(")?
                    .strip_suffix(')')?
                    .split_once(',')?;
                let decimal = Self::decimal(precision.parse().ok()?, scale.parse().ok()?)?;
                (decimal.tag() == tag).then_some(decimal)
            }
        }
    }

    pub(crate) fn from_data_type(data_type: &DataType) -> Option<Self> {
        match data_type {
            DataType::Utf8 => Some(Self::Utf8),
            DataType::Int64 => Some(Self::Int64),
            DataType::Boolean => Some(Self::Boolean),
            DataType::Date32 => Some(Self::Date),
            DataType::Timestamp(TimeUnit::Microsecond, Some(zone)) if zone.as_ref() == "UTC" => {
                Some(Self::Timestamp)
            }
            DataType::Decimal128(precision, scale) => Self::decimal(*precision, *scale),
            _ => None,
        }
    }

    pub(crate) fn tag(self) -> String {
        match self {
            Self::Utf8 => "utf8".into(),
            Self::Int64 => "int64".into(),
            Self::Boolean => "boolean".into(),
            Self::Date => "date".into(),
            Self::Timestamp => "timestamp".into(),
            Self::Decimal(precision, scale) => format!("decimal({precision},{scale})"),
        }
    }

    pub(crate) fn data_type(self) -> DataType {
        match self {
            Self::Utf8 => DataType::Utf8,
            Self::Int64 => DataType::Int64,
            Self::Boolean => DataType::Boolean,
            Self::Date => DataType::Date32,
            Self::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, Some("UTC".into())),
            Self::Decimal(precision, scale) => DataType::Decimal128(precision, scale),
        }
    }
}

/// PG规则折叠：未加引号的标识符转ASCII小写，双引号标识符精确匹配。
pub(crate) fn fold(ident: &Ident) -> String {
    if ident.quote_style.is_some() {
        ident.value.clone()
    } else {
        ident.value.to_ascii_lowercase()
    }
}

/// 对象名必须恰好是一个标识符部分。
pub(crate) fn single_ident(name: &datafusion::sql::sqlparser::ast::ObjectName) -> Option<&Ident> {
    match name.0.as_slice() {
        [ObjectNamePart::Identifier(ident)] => Some(ident),
        _ => None,
    }
}

pub(crate) fn is_plain_function(function: &Function) -> bool {
    !function.uses_odbc_syntax
        && matches!(function.parameters, FunctionArguments::None)
        && function.filter.is_none()
        && function.null_treatment.is_none()
        && function.over.is_none()
        && function.within_group.is_empty()
}

/// 解析恰好一条或多条语句；stage和path由调用方指定。
pub(crate) fn parse_statements(
    sql: &str,
    stage: Stage,
    path: &str,
) -> Result<Vec<Statement>, CompileError> {
    check_size(sql, path)?;
    let mut parser = Parser::new(&PostgreSqlDialect {})
        .with_recursion_limit(STATEMENT_RECURSION_LIMIT)
        .try_with_sql(sql)
        .map_err(|error| parse_error(stage, path, error))?;
    checked_statements(&mut parser, stage, path)
}

fn checked_statements(
    parser: &mut Parser<'_>,
    stage: Stage,
    path: &str,
) -> Result<Vec<Statement>, CompileError> {
    let statements = parser
        .parse_statements()
        .map_err(|error| parse_error(stage, path, error))?;
    if parser.peek_token_ref().token != Token::EOF {
        return Err(CompileError::new(
            ErrorCode::SqlParseError,
            stage,
            path,
            "SQL语句之后存在多余内容",
        ));
    }
    for statement in &statements {
        check_depth(statement, path)?;
    }
    Ok(statements)
}

fn parse_expression_with_dialect(
    sql: &str,
    stage: Stage,
    path: &str,
    dialect: &dyn Dialect,
) -> Result<AstExpr, CompileError> {
    check_size(sql, path)?;
    let tokenizer = Parser::new(&PostgreSqlDialect {})
        .try_with_sql(sql)
        .map_err(|error| parse_error(stage, path, error))?;
    let tokens = tokenizer.into_tokens();
    let has_case = tokens
        .iter()
        .any(|item| matches!(&item.token, Token::Word(word) if word.keyword == Keyword::CASE));
    if has_case {
        check_nesting(&tokens, path, MAX_AST_DEPTH - 1)?;
    }
    let mut parser = Parser::new(dialect)
        .with_recursion_limit(MAX_AST_DEPTH + usize::from(has_case))
        .with_tokens_with_locations(tokens);
    let expr = parser
        .parse_expr()
        .map_err(|error| parse_error(stage, path, error))?;
    if parser.peek_token().token != Token::EOF {
        return Err(CompileError::new(
            ErrorCode::SqlParseError,
            stage,
            path,
            "表达式之后存在多余内容",
        ));
    }
    check_depth(&expr, path)?;
    Ok(expr)
}

pub(crate) enum Source {
    Table(Vec<String>),
    Query(Box<Query>),
}

pub(crate) fn parse_source(text: &str, path: &str) -> Result<Source, CompileError> {
    check_size(text, path)?;
    if text.trim().is_empty() {
        return Err(CompileError::new(
            ErrorCode::InvalidDefinition,
            Stage::Definition,
            path,
            "source不能为空",
        ));
    }
    let mut parser = Parser::new(&PostgreSqlDialect {})
        .with_recursion_limit(STATEMENT_RECURSION_LIMIT)
        .try_with_sql(text)
        .map_err(|error| parse_error(Stage::Definition, path, error))?;
    if let Ok(name) = parser.parse_object_name(false)
        && parser.peek_token_ref().token == Token::EOF
        && let Some(parts) = table_parts(&name)
    {
        return Ok(Source::Table(parts));
    }
    let tokens = parser.into_tokens();
    check_nesting(&tokens, path, MAX_AST_DEPTH)?;
    let mut parser = Parser::new(&PostgreSqlDialect {})
        .with_recursion_limit(STATEMENT_RECURSION_LIMIT + 1)
        .with_tokens_with_locations(tokens);
    let mut statements = checked_statements(&mut parser, Stage::Definition, path)?;
    if statements.is_empty() {
        return Err(CompileError::new(
            ErrorCode::SqlParseError,
            Stage::Definition,
            path,
            "source既不是表名也不是SQL语句",
        ));
    }
    if statements.len() == 1
        && let Some(Statement::Query(query)) = statements.pop()
    {
        check_source_tokens(parser, path)?;
        return Ok(Source::Query(query));
    }
    Err(CompileError::new(
        ErrorCode::UnsupportedSyntax,
        Stage::Definition,
        path,
        "SQL来源只接受一条SELECT语句",
    ))
}

fn check_nesting(tokens: &[TokenWithSpan], path: &str, limit: usize) -> Result<(), CompileError> {
    let mut groups = Vec::new();
    let mut depth = 0;
    for item in tokens {
        match &item.token {
            Token::Whitespace(_)
            | Token::Period
            | Token::Eq
            | Token::Neq
            | Token::Lt
            | Token::LtEq
            | Token::Gt
            | Token::GtEq => continue,
            Token::LParen => {
                depth += 1;
                groups.push(depth);
            }
            Token::RParen => {
                groups.pop();
                depth = groups.last().copied().unwrap_or(0);
            }
            Token::Plus | Token::Minus => depth += 1,
            Token::Word(word) if word.keyword == Keyword::NOT => depth += 1,
            Token::Word(word) if matches!(word.keyword, Keyword::AND | Keyword::OR) => {
                depth = groups.last().copied().unwrap_or(0) + 1;
            }
            Token::Word(word)
                if !matches!(
                    word.keyword,
                    Keyword::WHERE | Keyword::ON | Keyword::WHEN | Keyword::THEN | Keyword::ELSE
                ) =>
            {
                continue;
            }
            _ => depth = groups.last().copied().unwrap_or(0),
        }
        if depth >= limit {
            return Err(depth_error(path));
        }
    }
    Ok(())
}

fn check_source_tokens(parser: Parser<'_>, path: &str) -> Result<(), CompileError> {
    let mut after_limit = false;
    let mut ended = false;
    for token in parser.into_tokens() {
        if matches!(token.token, Token::Whitespace(_)) {
            continue;
        }
        if ended
            || after_limit
                && matches!(&token.token, Token::Word(word) if word.keyword == Keyword::ALL)
        {
            return Err(CompileError::new(
                ErrorCode::UnsupportedSyntax,
                Stage::Definition,
                path,
                "SQL来源不支持LIMIT ALL或额外的语句分隔符",
            ));
        }
        ended = token.token == Token::SemiColon;
        after_limit = matches!(token.token, Token::Word(word) if word.keyword == Keyword::LIMIT);
    }
    Ok(())
}

pub(crate) fn table_parts(name: &ObjectName) -> Option<Vec<String>> {
    name.0
        .iter()
        .map(|part| match part {
            // 解析器也把单引号字符串当作标识符接受；表名只允许未引用或双引号。
            ObjectNamePart::Identifier(ident) if matches!(ident.quote_style, None | Some('"')) => {
                Some(fold(ident))
            }
            _ => None,
        })
        .collect()
}

pub(crate) fn unsupported_clause(query: &Query, select: &Select) -> Option<&'static str> {
    if query.with.is_some()
        || query.fetch.is_some()
        || !query.locks.is_empty()
        || query.for_clause.is_some()
        || query.settings.is_some()
        || query.format_clause.is_some()
        || !query.pipe_operators.is_empty()
    {
        return Some("CTE、FETCH、锁或管道操作");
    }
    if select.distinct.is_some() {
        return Some("SELECT DISTINCT");
    }
    if select.flavor != SelectFlavor::Standard
        || !select.optimizer_hints.is_empty()
        || select.select_modifiers.is_some()
        || select.top.is_some()
        || select.exclude.is_some()
        || select.into.is_some()
        || !select.lateral_views.is_empty()
        || select.prewhere.is_some()
        || !select.connect_by.is_empty()
        || !select.cluster_by.is_empty()
        || !select.distribute_by.is_empty()
        || !select.sort_by.is_empty()
        || !select.named_window.is_empty()
        || select.qualify.is_some()
        || select.value_table_mode.is_some()
    {
        return Some("WINDOW、QUALIFY等子句");
    }
    None
}

pub(crate) fn plain_table(relation: &TableFactor) -> Option<(&ObjectName, Option<&Ident>)> {
    let TableFactor::Table {
        name,
        alias,
        args: None,
        with_hints,
        version: None,
        with_ordinality: false,
        partitions,
        json_path: None,
        sample: None,
        index_hints,
    } = relation
    else {
        return None;
    };
    if !with_hints.is_empty()
        || !partitions.is_empty()
        || !index_hints.is_empty()
        || alias
            .as_ref()
            .is_some_and(|alias| !alias.columns.is_empty() || alias.at.is_some())
    {
        return None;
    }
    Some((name, alias.as_ref().map(|alias| &alias.name)))
}

fn check_size(sql: &str, path: &str) -> Result<(), CompileError> {
    if sql.len() > MAX_SQL_BYTES {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            path,
            format!("SQL字段超过{MAX_SQL_BYTES}字节"),
        ));
    }
    Ok(())
}

fn depth_error(path: &str) -> CompileError {
    CompileError::new(
        ErrorCode::ResourceLimit,
        Stage::Request,
        path,
        format!("AST深度超过上限{MAX_AST_DEPTH}"),
    )
}

fn parse_error(stage: Stage, path: &str, error: ParserError) -> CompileError {
    if matches!(error, ParserError::RecursionLimitExceeded) {
        return depth_error(path);
    }
    CompileError::new(ErrorCode::SqlParseError, stage, path, error.to_string())
}

/// 解析器递归上限不覆盖左结合长链，因此解析后再核对表达式嵌套深度。
fn check_depth<V: Visit>(node: &V, path: &str) -> Result<(), CompileError> {
    struct Depth {
        current: usize,
    }
    impl Visitor for Depth {
        type Break = ();

        fn pre_visit_expr(&mut self, _expr: &AstExpr) -> ControlFlow<()> {
            self.current += 1;
            if self.current > MAX_AST_DEPTH {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        }

        fn post_visit_expr(&mut self, _expr: &AstExpr) -> ControlFlow<()> {
            self.current -= 1;
            ControlFlow::Continue(())
        }
    }
    if node.visit(&mut Depth { current: 0 }).is_break() {
        return Err(depth_error(path));
    }
    Ok(())
}

/// 遍历AST中的全部表达式；闭包返回Break时提前结束。
pub(crate) fn for_each_expression<V, F>(node: &V, f: F) -> ControlFlow<()>
where
    V: datafusion::sql::sqlparser::ast::Visit,
    F: FnMut(&AstExpr) -> ControlFlow<()>,
{
    visit_expressions(node, f)
}

/// 引用解析结果。
pub(crate) enum Resolved<'a> {
    Column(&'a BoundColumn),
    /// 名称属于度量而非当前作用域的列。
    Measure,
}

#[derive(Clone)]
pub(crate) struct BoundColumn {
    pub expr: Expr,
    pub data_type: ScalarType,
    pub nullable: bool,
}

impl BoundColumn {
    pub(crate) fn expression(&self) -> (Expr, ScalarType) {
        (self.expr.clone(), self.data_type)
    }
}

pub(crate) struct Relation<'a> {
    pub qualifier: Option<&'a str>,
    pub columns: &'a BTreeMap<String, BoundColumn>,
}

/// 表达式绑定作用域：可见列、可见关系限定名和错误归属。
pub(crate) struct Scope<'a> {
    pub relations: &'a [Relation<'a>],
    pub measures: &'a BTreeSet<String>,
    pub stage: Stage,
    /// 类型不匹配使用的阶段。
    pub type_stage: Stage,
    pub path: &'a str,
}

impl Scope<'_> {
    fn error(&self, code: ErrorCode, stage: Stage, message: String) -> CompileError {
        CompileError::new(code, stage, self.path, message)
    }

    fn unsupported(&self, expr: &AstExpr) -> CompileError {
        self.error(
            ErrorCode::UnsupportedSyntax,
            self.stage,
            format!("不支持的语法: {expr}"),
        )
    }

    pub(crate) fn invalid_measure(&self, message: &str) -> CompileError {
        self.error(ErrorCode::InvalidMeasure, self.stage, message.to_owned())
    }

    pub(crate) fn type_error(&self, message: String) -> CompileError {
        self.error(ErrorCode::TypeError, self.type_stage, message)
    }

    /// 解析列引用；限定名必须恰好是当前可见关系。
    pub(crate) fn resolve(&self, expr: &AstExpr) -> Result<Resolved<'_>, CompileError> {
        let (relations, name) = match expr {
            AstExpr::Identifier(ident) => (self.relations, fold(ident)),
            AstExpr::CompoundIdentifier(parts) => {
                let [qualifier, ident] = parts.as_slice() else {
                    return Err(self.unsupported(expr));
                };
                // 定义作用域没有可见关系，限定引用属于子集之外。
                if self.relations.iter().all(|item| item.qualifier.is_none()) {
                    return Err(self.unsupported(expr));
                }
                let qualifier = fold(qualifier);
                let relation = self
                    .relations
                    .iter()
                    .find(|relation| relation.qualifier == Some(&qualifier))
                    .ok_or_else(|| {
                        self.error(
                            ErrorCode::UnknownRelation,
                            self.stage,
                            format!("关系{qualifier}不在当前作用域"),
                        )
                    })?;
                (std::slice::from_ref(relation), fold(ident))
            }
            _ => return Err(self.unsupported(expr)),
        };
        let mut matches = relations
            .iter()
            .filter_map(|relation| relation.columns.get(&name));
        if let Some(column) = matches.next() {
            if matches.next().is_some() {
                return Err(self.error(
                    ErrorCode::InvalidDefinition,
                    self.stage,
                    format!("字段{name}存在歧义，请使用限定名"),
                ));
            }
            return Ok(Resolved::Column(column));
        }
        if self.measures.contains(&name) {
            return Ok(Resolved::Measure);
        }
        Err(self.error(
            ErrorCode::UnknownField,
            self.stage,
            format!("字段{name}不在当前作用域"),
        ))
    }

    /// 解析列引用并拒绝度量名称。
    pub(crate) fn column(&self, expr: &AstExpr) -> Result<&BoundColumn, CompileError> {
        match self.resolve(expr)? {
            Resolved::Column(column) => Ok(column),
            Resolved::Measure => Err(self.invalid_measure("度量只能通过MEASURE()引用")),
        }
    }
}

enum Literal<'a> {
    Number(Cow<'a, str>),
    Str(String),
    Bool(bool),
    Temporal(temporal::TemporalLiteral<'a>),
}

impl Literal<'_> {
    fn into_typed(
        self,
        scope: &Scope<'_>,
        comparison_type: Option<ScalarType>,
    ) -> Result<(Expr, ScalarType), CompileError> {
        Ok(match self {
            Self::Number(text) => {
                if let Some(ScalarType::Decimal(precision, scale)) = comparison_type {
                    let value = decimal_coefficient(&text, precision, scale).ok_or_else(|| {
                        scope.type_error(format!("数字无法精确表示为decimal({precision},{scale})"))
                    })?;
                    (
                        lit(ScalarValue::Decimal128(Some(value), precision, scale)),
                        ScalarType::Decimal(precision, scale),
                    )
                } else {
                    let value = text.parse::<i64>().map_err(|_| {
                        scope.type_error("数字字面量必须是int64范围内的整数".to_owned())
                    })?;
                    (lit(value), ScalarType::Int64)
                }
            }
            Self::Str(text) => (lit(text), ScalarType::Utf8),
            Self::Bool(flag) => (lit(flag), ScalarType::Boolean),
            Self::Temporal(value) => value
                .bind()
                .ok_or_else(|| scope.type_error("日期、时间、微秒精度或时区偏移无效".into()))?,
        })
    }
}

pub(crate) fn bind_numeric_literal(
    text: Cow<'_, str>,
    target: Option<ScalarType>,
    scope: &Scope<'_>,
) -> Result<(Expr, ScalarType), CompileError> {
    let mut kind = target;
    if target.is_none()
        && let Some((whole, fraction)) = text.trim_start_matches('-').split_once('.')
    {
        let precision = (whole.trim_start_matches('0').len() + fraction.len()).max(1);
        if precision > 38 {
            return Err(scope.type_error("小数精度不能超过38位".into()));
        }
        kind = Some(ScalarType::Decimal(precision as u8, fraction.len() as i8));
    }
    Literal::Number(text).into_typed(scope, kind)
}

fn decimal_coefficient(text: &str, precision: u8, scale: i8) -> Option<i128> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let scale = usize::try_from(scale).ok()?;
    if fraction.len() > scale || whole.len() + scale > usize::from(precision) {
        return None;
    }
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let magnitude = format!("0{whole}{fraction:0<scale$}")
        .parse::<i128>()
        .ok()?;
    Some(sign * magnitude)
}

enum Operand<'a> {
    Column(Expr, ScalarType),
    Literal(Literal<'a>),
}

pub(crate) fn numeric_literal(expr: &AstExpr) -> Option<Cow<'_, str>> {
    match expr {
        AstExpr::Value(value) => match &value.value {
            Value::Number(text, _) => Some(Cow::Borrowed(text)),
            _ => None,
        },
        AstExpr::UnaryOp {
            op: UnaryOperator::Plus,
            expr,
        } => numeric_literal(expr),
        AstExpr::UnaryOp {
            op: UnaryOperator::Minus,
            expr,
        } => match expr.as_ref() {
            AstExpr::Value(value) => match &value.value {
                Value::Number(text, _) => Some(Cow::Owned(format!("-{text}"))),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

fn literal(expr: &AstExpr) -> Option<Literal<'_>> {
    if let Some(number) = numeric_literal(expr) {
        return Some(Literal::Number(number));
    }
    match expr {
        AstExpr::Value(value) => match &value.value {
            Value::SingleQuotedString(text) => Some(Literal::Str(text.clone())),
            Value::Boolean(flag) => Some(Literal::Bool(*flag)),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn source_reference(expr: &AstExpr) -> Option<(Option<&Ident>, &Ident)> {
    let valid = |ident: &Ident| matches!(ident.quote_style, None | Some('"'));
    match expr {
        AstExpr::Identifier(column) if valid(column) => Some((None, column)),
        AstExpr::CompoundIdentifier(parts) => match parts.as_slice() {
            [qualifier, column] if valid(qualifier) && valid(column) => {
                Some((Some(qualifier), column))
            }
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn comparison_operator(op: &BinaryOperator) -> Option<Operator> {
    match op {
        BinaryOperator::Eq => Some(Operator::Eq),
        BinaryOperator::NotEq => Some(Operator::NotEq),
        BinaryOperator::Lt => Some(Operator::Lt),
        BinaryOperator::LtEq => Some(Operator::LtEq),
        BinaryOperator::Gt => Some(Operator::Gt),
        BinaryOperator::GtEq => Some(Operator::GtEq),
        _ => None,
    }
}

fn predicate_literal(expr: &AstExpr) -> Option<Literal<'_>> {
    match expr {
        AstExpr::TypedString(value) => temporal::TemporalLiteral::new(value).map(Literal::Temporal),
        _ => literal(expr),
    }
}

pub(crate) fn supported_source_predicate(expr: &AstExpr) -> bool {
    match expr {
        AstExpr::Nested(inner)
        | AstExpr::UnaryOp {
            op: UnaryOperator::Not,
            expr: inner,
        } => supported_source_predicate(inner),
        AstExpr::BinaryOp {
            left,
            op: BinaryOperator::And | BinaryOperator::Or,
            right,
        } => supported_source_predicate(left) && supported_source_predicate(right),
        AstExpr::BinaryOp { left, op, right } if comparison_operator(op).is_some() => {
            source_reference(left).is_some() && predicate_literal(right).is_some()
                || predicate_literal(left).is_some() && source_reference(right).is_some()
        }
        AstExpr::IsNull(inner) | AstExpr::IsNotNull(inner) => source_reference(inner).is_some(),
        _ => false,
    }
}

fn operand<'expr>(
    expr: &'expr AstExpr,
    resolve: &mut impl FnMut(&AstExpr) -> Result<(Expr, ScalarType), CompileError>,
) -> Result<Operand<'expr>, CompileError> {
    if let Some(value) = predicate_literal(expr) {
        return Ok(Operand::Literal(value));
    }
    let (column, kind) = resolve(expr)?;
    Ok(Operand::Column(column, kind))
}

fn comparison(
    scope: &Scope<'_>,
    left: Operand<'_>,
    operator: Operator,
    right: Operand<'_>,
) -> Result<Expr, CompileError> {
    let (column, data_type, value, operator) = match (left, right) {
        (Operand::Column(column, data_type), Operand::Literal(value)) => {
            (column, data_type, value, operator)
        }
        (Operand::Literal(value), Operand::Column(column, data_type)) => {
            let reversed = match operator {
                Operator::Lt => Operator::Gt,
                Operator::LtEq => Operator::GtEq,
                Operator::Gt => Operator::Lt,
                Operator::GtEq => Operator::LtEq,
                other => other,
            };
            (column, data_type, value, reversed)
        }
        _ => {
            return Err(scope.error(
                ErrorCode::UnsupportedSyntax,
                scope.stage,
                "比较必须是一列与一个同类型字面量".to_owned(),
            ));
        }
    };
    let (value, literal_type) = value.into_typed(scope, Some(data_type))?;
    if data_type != literal_type {
        return Err(scope.type_error(format!("字面量类型与列类型{}不匹配", data_type.tag())));
    }
    if data_type == ScalarType::Boolean && !matches!(operator, Operator::Eq | Operator::NotEq) {
        return Err(scope.type_error("boolean列只支持=和<>".to_owned()));
    }
    Ok(binary_expr(column, operator, value))
}

/// 绑定谓词子集：列与同类型字面量比较、IS [NOT] NULL、AND/OR/NOT和括号。
pub(crate) fn bind_predicate(expr: &AstExpr, scope: &Scope<'_>) -> Result<Expr, CompileError> {
    bind_predicate_with(expr, scope, &mut |reference| {
        scope.column(reference).map(BoundColumn::expression)
    })
}

pub(crate) fn bind_predicate_with(
    expr: &AstExpr,
    scope: &Scope<'_>,
    resolve: &mut impl FnMut(&AstExpr) -> Result<(Expr, ScalarType), CompileError>,
) -> Result<Expr, CompileError> {
    match expr {
        AstExpr::Nested(inner) => bind_predicate_with(inner, scope, resolve),
        // 裸boolean列或字面量不在谓词子集内；boolean列只通过=和<>参与比较。
        AstExpr::Identifier(_) | AstExpr::CompoundIdentifier(_) | AstExpr::Value(_) => {
            Err(scope.unsupported(expr))
        }
        AstExpr::UnaryOp {
            op: UnaryOperator::Not,
            expr,
        } => Ok(not(bind_predicate_with(expr, scope, resolve)?)),
        AstExpr::BinaryOp { left, op, right } => match op {
            BinaryOperator::And => Ok(and(
                bind_predicate_with(left, scope, resolve)?,
                bind_predicate_with(right, scope, resolve)?,
            )),
            BinaryOperator::Or => Ok(or(
                bind_predicate_with(left, scope, resolve)?,
                bind_predicate_with(right, scope, resolve)?,
            )),
            _ => {
                let operator = comparison_operator(op).ok_or_else(|| scope.unsupported(expr))?;
                comparison(
                    scope,
                    operand(left, resolve)?,
                    operator,
                    operand(right, resolve)?,
                )
            }
        },
        AstExpr::IsNull(inner) => Ok(is_null(resolve(inner)?.0)),
        AstExpr::IsNotNull(inner) => Ok(is_not_null(resolve(inner)?.0)),
        _ => Err(scope.unsupported(expr)),
    }
}

/// 构造指向源列的DataFusion列引用。
pub(crate) fn source_column(name: &str) -> Expr {
    Expr::Column(DfColumn::new_unqualified(name))
}
