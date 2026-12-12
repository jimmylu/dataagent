//! 请求内定义绑定：名称、源schema、filter、维度和度量。
//! 全部定义都会校验，不因查询未引用而跳过。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use datafusion::arrow::datatypes::{Field, Schema, SchemaRef};
use datafusion::functions_aggregate::count::count_all;
use datafusion::functions_aggregate::expr_fn::{count, count_distinct};
use datafusion::logical_expr::Expr;
use datafusion::sql::sqlparser::ast::{
    DuplicateTreatment, Expr as AstExpr, Function, FunctionArg, FunctionArgExpr, FunctionArguments,
};

use crate::contract::{CompileRequest, SEMANTIC_PROFILE};
use crate::sql::{self, ScalarType, Scope, fold, single_ident};
use crate::{CompileError, ErrorCode, Stage, checked_int64_sum};

const MAX_COLUMNS: usize = 128;
const MAX_DIMENSIONS: usize = 32;
const MAX_MEASURES: usize = 32;
const MAX_NAME_BYTES: usize = 63;

/// 已绑定到源列的公开维度。
pub(crate) struct BoundDimension {
    pub name: String,
    /// 源列上的DataFusion表达式。
    pub expr: Expr,
    pub data_type: ScalarType,
    pub nullable: bool,
}

/// 首切片支持的度量聚合；列名是源列。
pub(crate) enum Aggregate {
    Sum(String),
    CountAll,
    Count(String),
    CountDistinct(String),
}

impl Aggregate {
    /// 构造聚合表达式；SUM使用受检转换，避免int64绕回。
    pub(crate) fn expr(&self) -> Expr {
        match self {
            Self::Sum(column) => checked_int64_sum(sql::source_column(column)),
            Self::CountAll => count_all(),
            Self::Count(column) => count(sql::source_column(column)),
            Self::CountDistinct(column) => count_distinct(sql::source_column(column)),
        }
    }
}

pub(crate) struct BoundMeasure {
    pub name: String,
    pub aggregate: Aggregate,
}

pub(crate) struct BoundDefinition {
    pub name: String,
    /// 请求声明的源schema；不读取真实表。
    pub schema: SchemaRef,
    /// 源列上的定义过滤，聚合之前生效。
    pub filter: Option<Expr>,
    pub dimensions: Vec<BoundDimension>,
    pub measures: Vec<BoundMeasure>,
}

fn error(code: ErrorCode, path: &str, message: impl Into<String>) -> CompileError {
    CompileError::new(code, Stage::Definition, path, message)
}

fn unsupported(path: &str, expr: &AstExpr) -> CompileError {
    error(
        ErrorCode::UnsupportedSyntax,
        path,
        format!("不支持的语法: {expr}"),
    )
}

/// 定义和schema名称限制为小写ASCII标识符，单名1—63字节。
fn check_name(name: &str, path: &str) -> Result<(), CompileError> {
    let mut bytes = name.bytes();
    let valid = matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        && name.len() <= MAX_NAME_BYTES;
    if valid {
        Ok(())
    } else {
        Err(error(
            ErrorCode::InvalidDefinition,
            path,
            format!("非法名称{name}"),
        ))
    }
}

fn check_profile(request: &CompileRequest) -> Result<(), CompileError> {
    if request.input_dialect != "postgresql" {
        return Err(CompileError::new(
            ErrorCode::UnsupportedProfile,
            Stage::Request,
            "/input_dialect",
            "只接受postgresql方言",
        ));
    }
    if request.semantic_profile != SEMANTIC_PROFILE {
        return Err(CompileError::new(
            ErrorCode::UnsupportedProfile,
            Stage::Request,
            "/semantic_profile",
            "不支持的semantic_profile",
        ));
    }
    Ok(())
}

fn check_budgets(request: &CompileRequest) -> Result<(), CompileError> {
    let limits = [
        (
            request.definition.source.columns.len(),
            MAX_COLUMNS,
            "/definition/source/columns",
        ),
        (
            request.definition.dimensions.len(),
            MAX_DIMENSIONS,
            "/definition/dimensions",
        ),
        (
            request.definition.measures.len(),
            MAX_MEASURES,
            "/definition/measures",
        ),
    ];
    for (count, limit, path) in limits {
        if count > limit {
            return Err(CompileError::new(
                ErrorCode::ResourceLimit,
                Stage::Request,
                path,
                format!("元素数量{count}超过上限{limit}"),
            ));
        }
    }
    Ok(())
}

/// 函数调用不得带FILTER、OVER、WITHIN GROUP、参数化等修饰。
fn is_plain_function(function: &Function) -> bool {
    !function.uses_odbc_syntax
        && matches!(function.parameters, FunctionArguments::None)
        && function.filter.is_none()
        && function.null_treatment.is_none()
        && function.over.is_none()
        && function.within_group.is_empty()
}

fn bind_measure(
    expr: &AstExpr,
    columns: &BTreeMap<String, (Expr, ScalarType)>,
    path: &str,
) -> Result<Aggregate, CompileError> {
    let AstExpr::Function(function) = expr else {
        return Err(unsupported(path, expr));
    };
    let FunctionArguments::List(list) = &function.args else {
        return Err(unsupported(path, expr));
    };
    let Some(ident) = single_ident(&function.name) else {
        return Err(unsupported(path, expr));
    };
    let is_sum = match fold(ident).as_str() {
        "sum" => true,
        "count" => false,
        _ => return Err(unsupported(path, expr)),
    };
    let distinct = match list.duplicate_treatment {
        None => false,
        Some(DuplicateTreatment::Distinct) => true,
        Some(DuplicateTreatment::All) => return Err(unsupported(path, expr)),
    };
    if !is_plain_function(function) || !list.clauses.is_empty() || list.args.len() != 1 {
        return Err(unsupported(path, expr));
    }
    let column = match &list.args[0] {
        FunctionArg::Unnamed(FunctionArgExpr::Wildcard) if !is_sum && !distinct => {
            return Ok(Aggregate::CountAll);
        }
        FunctionArg::Unnamed(FunctionArgExpr::Expr(AstExpr::Identifier(ident))) => fold(ident),
        _ => return Err(unsupported(path, expr)),
    };
    let (_, data_type) = columns
        .get(&column)
        .ok_or_else(|| error(ErrorCode::UnknownField, path, format!("源列{column}不存在")))?;
    match (is_sum, distinct) {
        (true, false) if *data_type == ScalarType::Int64 => Ok(Aggregate::Sum(column)),
        (true, false) => Err(error(
            ErrorCode::TypeError,
            path,
            format!("SUM只接受int64列，{column}为{}", data_type.tag()),
        )),
        (false, false) => Ok(Aggregate::Count(column)),
        (false, true) => Ok(Aggregate::CountDistinct(column)),
        (true, true) => Err(unsupported(path, expr)),
    }
}

/// 按请求→定义声明顺序校验并绑定全部定义。
pub(crate) fn bind(request: &CompileRequest) -> Result<BoundDefinition, CompileError> {
    check_profile(request)?;
    check_budgets(request)?;
    let definition = &request.definition;
    check_name(&definition.name, "/definition/name")?;
    check_name(&definition.source.name, "/definition/source/name")?;
    if definition.name == definition.source.name {
        return Err(error(
            ErrorCode::InvalidDefinition,
            "/definition/name",
            "定义名称不能与源名称相同",
        ));
    }
    if definition.source.columns.is_empty() {
        return Err(error(
            ErrorCode::InvalidDefinition,
            "/definition/source/columns",
            "源至少需要一列",
        ));
    }

    let mut columns: BTreeMap<String, (Expr, ScalarType)> = BTreeMap::new();
    let mut fields = Vec::new();
    for (index, column) in definition.source.columns.iter().enumerate() {
        let path = format!("/definition/source/columns/{index}");
        check_name(&column.name, &format!("{path}/name"))?;
        if columns.contains_key(&column.name) {
            return Err(error(
                ErrorCode::InvalidDefinition,
                &format!("{path}/name"),
                format!("源列{}重复", column.name),
            ));
        }
        let data_type = ScalarType::from_tag(&column.data_type).ok_or_else(|| {
            error(
                ErrorCode::UnsupportedType,
                &format!("{path}/type"),
                format!("不支持的类型标签{}", column.data_type),
            )
        })?;
        columns.insert(
            column.name.clone(),
            (sql::source_column(&column.name), data_type),
        );
        fields.push(Field::new(
            column.name.clone(),
            data_type.data_type(),
            column.nullable,
        ));
    }
    let schema = Arc::new(Schema::new(fields));

    let filter = match &definition.filter {
        Some(text) => {
            let ast = sql::parse_expression(text, Stage::Definition, "/definition/filter")?;
            let scope = Scope {
                columns: &columns,
                measures: &BTreeSet::new(),
                qualifier: None,
                stage: Stage::Definition,
                type_stage: Stage::Definition,
                path: "/definition/filter",
            };
            Some(sql::bind_predicate(&ast, &scope)?)
        }
        None => None,
    };

    let mut public = BTreeSet::new();
    let mut dimensions = Vec::new();
    for (index, dimension) in definition.dimensions.iter().enumerate() {
        let path = format!("/definition/dimensions/{index}");
        check_name(&dimension.name, &format!("{path}/name"))?;
        if !public.insert(dimension.name.clone()) {
            return Err(error(
                ErrorCode::InvalidDefinition,
                &format!("{path}/name"),
                format!("公开名称{}重复", dimension.name),
            ));
        }
        let expr_path = format!("{path}/expr");
        let ast = sql::parse_expression(&dimension.expr, Stage::Definition, &expr_path)?;
        let AstExpr::Identifier(ident) = &ast else {
            return Err(unsupported(&expr_path, &ast));
        };
        let source_name = fold(ident);
        let (expr, data_type) = columns.get(&source_name).ok_or_else(|| {
            error(
                ErrorCode::UnknownField,
                &expr_path,
                format!("源列{source_name}不存在"),
            )
        })?;
        let nullable = schema
            .field_with_name(&source_name)
            .is_ok_and(|field| field.is_nullable());
        dimensions.push(BoundDimension {
            name: dimension.name.clone(),
            expr: expr.clone(),
            data_type: *data_type,
            nullable,
        });
    }

    if definition.measures.is_empty() {
        return Err(error(
            ErrorCode::InvalidDefinition,
            "/definition/measures",
            "至少需要一个度量",
        ));
    }
    let mut measures = Vec::new();
    for (index, measure) in definition.measures.iter().enumerate() {
        let path = format!("/definition/measures/{index}");
        check_name(&measure.name, &format!("{path}/name"))?;
        if !public.insert(measure.name.clone()) {
            return Err(error(
                ErrorCode::InvalidDefinition,
                &format!("{path}/name"),
                format!("公开名称{}重复", measure.name),
            ));
        }
        let expr_path = format!("{path}/expr");
        let ast = sql::parse_expression(&measure.expr, Stage::Definition, &expr_path)?;
        measures.push(BoundMeasure {
            name: measure.name.clone(),
            aggregate: bind_measure(&ast, &columns, &expr_path)?,
        });
    }

    Ok(BoundDefinition {
        name: definition.name.clone(),
        schema,
        filter,
        dimensions,
        measures,
    })
}
