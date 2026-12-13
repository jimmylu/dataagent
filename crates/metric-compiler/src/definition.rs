//! 定义绑定：视图名称、定义体YAML、source引用的catalog表、filter、维度和度量。
//! 全部定义都会校验，不因查询未引用而跳过；catalog中未被引用的表不校验。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use datafusion::arrow::datatypes::{Field, Schema, SchemaRef};
use datafusion::common::DFSchema;
use datafusion::functions_aggregate::count::count_all;
use datafusion::functions_aggregate::expr_fn::{count, count_distinct};
use datafusion::logical_expr::Expr;
use datafusion::sql::sqlparser::ast::{
    DuplicateTreatment, Expr as AstExpr, Function, FunctionArg, FunctionArgExpr, FunctionArguments,
};

use crate::contract::{Catalog, CompileRequest, SEMANTIC_PROFILE};
use crate::metric_view;
use crate::sql::{self, BoundColumn, Relation, ScalarType, Scope, fold, single_ident};
use crate::{CompileError, ErrorCode, Stage, checked_int64_sum, sql_source};

pub(crate) const MAX_COLUMNS: usize = 128;
pub(crate) const SOURCE_PATH: &str = "/metric_view/definition/source";
const MAX_NAME_BYTES: usize = 63;
/// catalog表全名的最大段数：catalog.schema.table。
const MAX_NAME_PARTS: usize = 3;
const VIEW_NAME_PATH: &str = "/metric_view/name";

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
    pub input: BoundTable,
    pub select: Option<sql_source::BoundSelect>,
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

/// 视图、表、列、维度和度量名称限制为小写ASCII标识符，单名1—63字节。
fn is_valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        && name.len() <= MAX_NAME_BYTES
}

pub(crate) fn check_name(name: &str, path: &str) -> Result<(), CompileError> {
    if is_valid_name(name) {
        Ok(())
    } else {
        Err(error(
            ErrorCode::InvalidDefinition,
            path,
            format!("非法名称{name}"),
        ))
    }
}

fn catalog_error(path: &str, message: impl Into<String>) -> CompileError {
    CompileError::new(ErrorCode::InvalidCatalog, Stage::Catalog, path, message)
}

/// source引用的catalog表：索引、可见列和schema。
pub(crate) struct BoundTable {
    pub index: usize,
    pub qualifier: String,
    pub columns: BTreeMap<String, BoundColumn>,
    pub schema: SchemaRef,
}

/// 解析source表名，在catalog中按全名逐段匹配恰好一张表并校验其元数据。
pub(crate) fn bind_table(parts: &[String], catalog: &Catalog) -> Result<BoundTable, CompileError> {
    let mut matches = catalog
        .tables
        .iter()
        .enumerate()
        .filter(|(_, table)| table.name.split('.').eq(parts.iter().map(String::as_str)));
    let Some((index, table)) = matches.next() else {
        return Err(error(
            ErrorCode::UnknownRelation,
            SOURCE_PATH,
            format!("catalog中没有表{}", parts.join(".")),
        ));
    };
    if let Some((duplicate, _)) = matches.next() {
        return Err(catalog_error(
            &format!("/catalog/tables/{duplicate}/name"),
            format!("表{}在catalog中重复", table.name),
        ));
    }

    let table_path = format!("/catalog/tables/{index}");
    if parts.len() > MAX_NAME_PARTS || !parts.iter().all(|part| is_valid_name(part)) {
        return Err(catalog_error(
            &format!("{table_path}/name"),
            format!("非法表名{}", table.name),
        ));
    }
    let columns_path = format!("{table_path}/columns");
    if table.columns.len() > MAX_COLUMNS {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            columns_path,
            format!("列数{}超过上限{MAX_COLUMNS}", table.columns.len()),
        ));
    }
    if table.columns.is_empty() {
        return Err(catalog_error(&columns_path, "表至少需要一列"));
    }
    let mut columns = BTreeMap::new();
    let mut fields = Vec::new();
    for (position, column) in table.columns.iter().enumerate() {
        let path = format!("{columns_path}/{position}");
        if !is_valid_name(&column.name) {
            return Err(catalog_error(
                &format!("{path}/name"),
                format!("非法列名{}", column.name),
            ));
        }
        if columns.contains_key(&column.name) {
            return Err(catalog_error(
                &format!("{path}/name"),
                format!("列{}重复", column.name),
            ));
        }
        let data_type = ScalarType::from_tag(&column.data_type).ok_or_else(|| {
            CompileError::new(
                ErrorCode::UnsupportedType,
                Stage::Catalog,
                format!("{path}/type"),
                format!("不支持的类型标签{}", column.data_type),
            )
        })?;
        columns.insert(
            column.name.clone(),
            BoundColumn {
                expr: sql::source_column(&column.name),
                data_type,
                nullable: column.nullable,
            },
        );
        fields.push(Field::new(
            column.name.clone(),
            data_type.data_type(),
            column.nullable,
        ));
    }
    Ok(BoundTable {
        index,
        qualifier: parts
            .last()
            .cloned()
            .ok_or_else(|| catalog_error(&format!("{table_path}/name"), "表名不能为空"))?,
        columns,
        schema: Arc::new(Schema::new(fields)),
    })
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
    columns: &BTreeMap<String, BoundColumn>,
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
    let data_type = columns
        .get(&column)
        .ok_or_else(|| error(ErrorCode::UnknownField, path, format!("源列{column}不存在")))?
        .data_type;
    match (is_sum, distinct) {
        (true, false) if data_type == ScalarType::Int64 => Ok(Aggregate::Sum(column)),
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

/// 按请求→定义体结构→source及其catalog表→filter、维度、度量的顺序校验并绑定。
pub(crate) fn bind(request: &CompileRequest) -> Result<BoundDefinition, CompileError> {
    check_profile(request)?;
    metric_view::check_size(&request.metric_view.definition)?;
    let name = &request.metric_view.name;
    check_name(name, VIEW_NAME_PATH)?;
    let view = metric_view::parse(&request.metric_view.definition)?;
    let (input, select) = match sql::parse_source(&view.source, SOURCE_PATH)? {
        sql::Source::Table(parts) => (bind_table(&parts, &request.catalog)?, None),
        sql::Source::Query(query) => {
            let (input, select) = sql_source::bind(&query, &request.catalog)?;
            (input, Some(select))
        }
    };
    let (columns, schema) = match &select {
        Some(select) => (&select.columns, &select.schema),
        None => (&input.columns, &input.schema),
    };
    // 查询的FROM只有视图名可见；与单段表名相同会让引用含义不明确。
    if request
        .catalog
        .tables
        .iter()
        .any(|table| table.name == *name)
    {
        return Err(error(
            ErrorCode::InvalidDefinition,
            VIEW_NAME_PATH,
            "视图名称不能与catalog中的表名相同",
        ));
    }

    let relations = [Relation {
        columns,
        qualifier: None,
    }];
    let measures = BTreeSet::new();
    let scope = Scope {
        relations: &relations,
        measures: &measures,
        stage: Stage::Definition,
        type_stage: Stage::Definition,
        path: metric_view::PATH,
    };
    let filter = match &view.filter {
        Some(text) => {
            let path = format!("{}/filter", metric_view::PATH);
            let ast = sql::parse_expression(text, Stage::Definition, &path)?;
            let scope = Scope {
                path: &path,
                ..scope
            };
            Some(sql::bind_predicate(&ast, &scope)?)
        }
        None => None,
    };

    let mut public = BTreeSet::new();
    let mut dimensions = Vec::new();
    let schema = DFSchema::try_from(Arc::clone(schema)).map_err(CompileError::planner)?;
    for (index, dimension) in view.dimensions.iter().enumerate() {
        let path = format!("{}/dimensions/{index}", metric_view::PATH);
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
        let scope = Scope {
            path: &expr_path,
            ..scope
        };
        let column = sql::bind_dimension(&ast, &scope, &schema)?;
        dimensions.push(BoundDimension {
            name: dimension.name.clone(),
            expr: column.expr,
            data_type: column.data_type,
            nullable: column.nullable,
        });
    }

    let mut measures = Vec::new();
    for (index, measure) in view.measures.iter().enumerate() {
        let path = format!("{}/measures/{index}", metric_view::PATH);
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
            aggregate: bind_measure(&ast, columns, &expr_path)?,
        });
    }

    Ok(BoundDefinition {
        name: name.clone(),
        input,
        select,
        filter,
        dimensions,
        measures,
    })
}
