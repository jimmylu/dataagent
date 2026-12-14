use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use datafusion::arrow::datatypes::{Field, Schema, SchemaRef};
use datafusion::common::{Column, JoinType};
use datafusion::logical_expr::Expr;
use datafusion::prelude::DataFrame;
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, Expr as AstExpr, GroupByExpr, Ident, Join, JoinConstraint, JoinOperator, Query,
    SelectItem, SetExpr, TableFactor,
};

use crate::contract::Catalog;
use crate::definition::{BoundTable, MAX_COLUMNS, SOURCE_PATH, bind_table, check_name};
use crate::sql::{self, BoundColumn, Relation, Scope, fold};
use crate::{CompileError, ErrorCode, Stage};

pub(crate) struct BoundSelect {
    pub join: Option<BoundJoin>,
    filter: Option<Expr>,
    projection: Vec<Expr>,
    pub columns: BTreeMap<String, BoundColumn>,
    pub schema: SchemaRef,
}

pub(crate) struct BoundJoin {
    pub right: BoundTable,
    pub kind: JoinType,
    pub left_key: String,
    pub right_key: String,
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

struct TableRef<'a> {
    parts: Vec<String>,
    alias: Option<&'a Ident>,
}

impl<'a> TableRef<'a> {
    fn parse(relation: &'a TableFactor) -> Result<Self, CompileError> {
        let (name, alias) =
            sql::plain_table(relation).ok_or_else(|| unsupported("SQL来源只支持catalog中的表"))?;
        let parts = sql::table_parts(name).ok_or_else(|| unsupported("表名只接受PG标识符"))?;
        Ok(Self { parts, alias })
    }

    fn bind(self, catalog: &Catalog) -> Result<BoundTable, CompileError> {
        let mut table = bind_table(&self.parts, catalog)?;
        if let Some(alias) = self.alias {
            table.qualifier = alias_name(alias)?;
        }
        for (name, column) in &mut table.columns {
            column.expr = Expr::Column(Column::new(Some(table.qualifier.as_str()), name));
        }
        Ok(table)
    }
}

struct JoinSpec<'a> {
    right: TableRef<'a>,
    kind: JoinType,
    first: (String, String),
    second: (String, String),
}

fn join_key(expr: &AstExpr) -> Result<(String, String), CompileError> {
    if let Some((Some(qualifier), column)) = sql::source_reference(expr) {
        return Ok((fold(qualifier), fold(column)));
    }
    Err(unsupported("ON的两端必须是带限定名的列"))
}

impl<'a> JoinSpec<'a> {
    fn parse(join: &'a Join) -> Result<Self, CompileError> {
        if join.global {
            return Err(unsupported("不支持GLOBAL JOIN"));
        }
        let (kind, constraint) = match &join.join_operator {
            JoinOperator::Join(on) | JoinOperator::Inner(on) => (JoinType::Inner, on),
            JoinOperator::Left(on) | JoinOperator::LeftOuter(on) => (JoinType::Left, on),
            _ => return Err(unsupported("只支持INNER JOIN和LEFT JOIN")),
        };
        let JoinConstraint::On(AstExpr::BinaryOp {
            left,
            op: BinaryOperator::Eq,
            right,
        }) = constraint
        else {
            return Err(unsupported("JOIN只支持单个等值ON条件"));
        };
        let first = join_key(left)?;
        let second = join_key(right)?;
        if first.0 == second.0 {
            return Err(unsupported("ON的两端必须来自不同的表"));
        }
        Ok(Self {
            right: TableRef::parse(&join.relation)?,
            kind,
            first,
            second,
        })
    }

    fn bind(self, left: &BoundTable, catalog: &Catalog) -> Result<BoundJoin, CompileError> {
        let mut right = self.right.bind(catalog)?;
        if left.index == right.index {
            return Err(unsupported("SQL来源不支持自连接"));
        }
        if left.qualifier == right.qualifier {
            return Err(CompileError::new(
                ErrorCode::InvalidDefinition,
                Stage::Definition,
                SOURCE_PATH,
                format!("限定名{}重复", left.qualifier),
            ));
        }
        let resolve = |(qualifier, name): &(String, String)| {
            let table = if *qualifier == left.qualifier {
                left
            } else if *qualifier == right.qualifier {
                &right
            } else {
                return Err(CompileError::new(
                    ErrorCode::UnknownRelation,
                    Stage::Definition,
                    SOURCE_PATH,
                    format!("关系{qualifier}不在当前作用域"),
                ));
            };
            let column = table.columns.get(name).ok_or_else(|| {
                CompileError::new(
                    ErrorCode::UnknownField,
                    Stage::Definition,
                    SOURCE_PATH,
                    format!("字段{qualifier}.{name}不存在"),
                )
            })?;
            Ok((table.index, column.data_type))
        };
        let (first_table, first_type) = resolve(&self.first)?;
        let (_, second_type) = resolve(&self.second)?;
        if first_type != second_type {
            return Err(CompileError::new(
                ErrorCode::TypeError,
                Stage::Definition,
                SOURCE_PATH,
                "连接键类型不一致",
            ));
        }
        let (left_key, right_key) = if first_table == left.index {
            (self.first.1, self.second.1)
        } else {
            (self.second.1, self.first.1)
        };
        if self.kind == JoinType::Left {
            for column in right.columns.values_mut() {
                column.nullable = true;
            }
        }
        Ok(BoundJoin {
            right,
            kind: self.kind,
            left_key,
            right_key,
        })
    }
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
    let (_, column) =
        sql::source_reference(expr).ok_or_else(|| unsupported("SQL来源只能投影输入列"))?;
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
        || select.having.is_some()
        || !matches!(&select.group_by, GroupByExpr::Expressions(items, modifiers)
            if items.is_empty() && modifiers.is_empty())
    {
        return Err(unsupported("SQL来源不支持排序、分页或分组"));
    }
    let [from] = select.from.as_slice() else {
        return Err(unsupported("SQL来源需要一个FROM关系"));
    };
    let table = TableRef::parse(&from.relation)?;
    let join = match from.joins.as_slice() {
        [] => None,
        [join] => Some(JoinSpec::parse(join)?),
        _ => return Err(unsupported("SQL来源最多支持一次JOIN")),
    };
    let items = select
        .projection
        .iter()
        .map(projection)
        .collect::<Result<Vec<_>, _>>()?;
    if items.is_empty() {
        return Err(unsupported("SQL来源至少需要一个投影列"));
    }
    if select
        .selection
        .as_ref()
        .is_some_and(|expr| !sql::supported_source_predicate(expr))
    {
        return Err(unsupported("SQL来源的WHERE谓词超出支持范围"));
    }
    if items.len() > MAX_COLUMNS {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            SOURCE_PATH,
            format!("投影列数超过上限{MAX_COLUMNS}"),
        ));
    }
    let input = table.bind(catalog)?;
    let join = join.map(|spec| spec.bind(&input, catalog)).transpose()?;
    let relations = std::iter::once(&input)
        .chain(join.as_ref().map(|join| &join.right))
        .map(|table| Relation {
            columns: &table.columns,
            qualifier: Some(&table.qualifier),
        })
        .collect::<Vec<_>>();
    let scope = Scope {
        relations: &relations,
        measures: &BTreeSet::new(),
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
        let column = scope.column(item.expr)?;
        let output = match item.alias {
            Some(alias) => alias_name(alias)?,
            None => fold(item.column),
        };
        if columns.contains_key(&output) {
            return Err(CompileError::new(
                ErrorCode::InvalidDefinition,
                Stage::Definition,
                SOURCE_PATH,
                format!("投影列{output}重复"),
            ));
        }
        fields.push(Field::new(
            &output,
            column.data_type.data_type(),
            column.nullable,
        ));
        columns.insert(
            output.clone(),
            BoundColumn {
                expr: sql::source_column(&output),
                data_type: column.data_type,
                nullable: column.nullable,
            },
        );
        projection.push(column.expr.clone().alias(output));
    }
    Ok((
        input,
        BoundSelect {
            join,
            filter,
            projection,
            columns,
            schema: Arc::new(Schema::new(fields)),
        },
    ))
}
