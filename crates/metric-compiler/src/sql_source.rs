use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use datafusion::arrow::datatypes::{Schema, SchemaRef};
use datafusion::logical_expr::Expr;
use datafusion::prelude::DataFrame;
use datafusion::sql::sqlparser::ast::{
    Expr as AstExpr, GroupByExpr, Ident, Query, SelectItem, SetExpr,
};

use crate::contract::Catalog;
use crate::definition::{BoundTable, MAX_COLUMNS, SOURCE_PATH, bind_table, check_name};
use crate::sql::{self, ScalarType, Scope, fold};
use crate::{CompileError, ErrorCode, Stage};

pub(crate) struct BoundSelect {
    filter: Option<Expr>,
    projection: Vec<Expr>,
    pub columns: BTreeMap<String, (Expr, ScalarType)>,
    pub schema: SchemaRef,
}

impl BoundSelect {
    pub fn apply(&self, mut frame: DataFrame) -> Result<DataFrame, CompileError> {
        if let Some(filter) = &self.filter {
            frame = frame
                .filter(filter.clone())
                .map_err(CompileError::planner)?;
        }
        let frame = frame
            .select(self.projection.clone())
            .map_err(CompileError::planner)?;
        if frame.schema().fields() != self.schema.fields() {
            return Err(CompileError::internal("SQL来源投影与绑定的列不一致"));
        }
        Ok(frame)
    }
}

fn unsupported(message: &str) -> CompileError {
    CompileError::new(
        ErrorCode::UnsupportedSyntax,
        Stage::Definition,
        SOURCE_PATH,
        message,
    )
}

fn alias_name(alias: &Ident) -> Result<String, CompileError> {
    if !matches!(alias.quote_style, None | Some('"')) {
        return Err(unsupported("别名只接受PG标识符"));
    }
    let name = fold(alias);
    check_name(&name, SOURCE_PATH)?;
    Ok(name)
}

struct Projection<'a> {
    expr: &'a AstExpr,
    column: &'a Ident,
    alias: Option<&'a Ident>,
}

fn projection(item: &SelectItem) -> Result<Projection<'_>, CompileError> {
    let (expr, alias) = match item {
        SelectItem::UnnamedExpr(expr) => (expr, None),
        SelectItem::ExprWithAlias { expr, alias } => (expr, Some(alias)),
        _ => return Err(unsupported("SQL来源只支持显式列投影")),
    };
    let column = match expr {
        AstExpr::Identifier(column) => column,
        AstExpr::CompoundIdentifier(parts) if parts.len() == 2 => &parts[1],
        _ => return Err(unsupported("SQL来源只能投影输入列")),
    };
    Ok(Projection {
        expr,
        column,
        alias,
    })
}

pub(crate) fn bind(
    query: &Query,
    catalog: &Catalog,
) -> Result<(BoundTable, BoundSelect), CompileError> {
    let SetExpr::Select(select) = query.body.as_ref() else {
        return Err(unsupported("SQL来源只支持顶层SELECT"));
    };
    if let Some(clause) = sql::unsupported_clause(query, select) {
        return Err(unsupported(clause));
    }
    if query.order_by.is_some()
        || query.limit_clause.is_some()
        || !matches!(&select.group_by, GroupByExpr::Expressions(items, modifiers)
            if items.is_empty() && modifiers.is_empty())
    {
        return Err(unsupported("SQL来源不支持排序、分页或分组"));
    }
    let [from] = select.from.as_slice() else {
        return Err(unsupported("SQL来源需要一个FROM关系"));
    };
    if !from.joins.is_empty() {
        return Err(unsupported("SQL来源尚不支持JOIN"));
    }
    let (name, alias) = sql::plain_table(&from.relation)
        .ok_or_else(|| unsupported("SQL来源只支持catalog中的表"))?;
    let parts = sql::table_parts(name).ok_or_else(|| unsupported("表名只接受PG标识符"))?;
    let items = select
        .projection
        .iter()
        .map(projection)
        .collect::<Result<Vec<_>, _>>()?;
    if items.is_empty() {
        return Err(unsupported("SQL来源至少需要一个投影列"));
    }
    if items.len() > MAX_COLUMNS {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            SOURCE_PATH,
            format!("投影列数超过上限{MAX_COLUMNS}"),
        ));
    }
    let input = bind_table(&parts, catalog)?;
    let alias = alias.map(alias_name).transpose()?;
    let scope = Scope {
        columns: &input.columns,
        measures: &BTreeSet::new(),
        qualifier: alias
            .as_deref()
            .or_else(|| parts.last().map(String::as_str)),
        stage: Stage::Definition,
        type_stage: Stage::Definition,
        path: SOURCE_PATH,
    };
    let filter = select
        .selection
        .as_ref()
        .map(|expr| sql::bind_predicate(expr, &scope))
        .transpose()?;
    let mut columns = BTreeMap::new();
    let mut fields = Vec::new();
    let mut projection = Vec::new();
    for item in items {
        let (expr, data_type) = scope.column(item.expr)?;
        let column = fold(item.column);
        let output = match item.alias {
            Some(alias) => alias_name(alias)?,
            None => column.clone(),
        };
        if columns.contains_key(&output) {
            return Err(CompileError::new(
                ErrorCode::InvalidDefinition,
                Stage::Definition,
                SOURCE_PATH,
                format!("投影列{output}重复"),
            ));
        }
        let field = input
            .schema
            .field_with_name(&column)
            .map_err(|_| CompileError::internal("SQL来源输入列缺少schema"))?;
        fields.push(field.clone().with_name(&output));
        columns.insert(output.clone(), (sql::source_column(&output), data_type));
        projection.push(expr.alias(output));
    }
    Ok((
        input,
        BoundSelect {
            filter,
            projection,
            columns,
            schema: Arc::new(Schema::new(fields)),
        },
    ))
}
