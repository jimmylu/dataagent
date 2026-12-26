use std::collections::BTreeMap;

use metric_compiler::backend::{
    BackendTarget, CapabilityReport, DorisCandidate, Engine, Operation, Phase, Policy, Reason,
};
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{CompiledQuery, compile};
use mysql::prelude::Queryable;
use mysql::{Conn, Row};

use super::registered::{self, Registered, RegisteredBinding};
use super::{Control, Error, LocalReader, Model, QueryResult};

const BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
const DENIED: Error = Error::Rejected(Reason::ReadBlocked);
const UNKNOWN_BUILD: Error = Error::Rejected(Reason::UnknownBuild);

/// 编译失败按错误码分流：语义层不支持的语法单独成判定原因，其余仍是「请求无效」。
/// `stage`/`path` 本轮不保留，对外码串与阶段由 `text::classification` 与
/// `metric_api::catalog::managed` 的显式映射保持不变。
fn compile_error(error: metric_compiler::CompileError) -> Error {
    match error.code {
        metric_compiler::ErrorCode::UnsupportedSyntax => Error::Rejected(Reason::UnsupportedSyntax),
        _ => Error::InvalidRequest,
    }
}

#[derive(Clone, Copy)]
enum Permission {
    Fixed,
    Dynamic,
}

fn supports_dynamic(report: &CapabilityReport) -> bool {
    use Operation::*;
    if report.target.policy != Policy::RemoteOnly
        || report.reasons.iter().any(|reason| {
            !matches!(
                reason,
                Reason::UnverifiedShape | Reason::UnverifiedCombination
            )
        })
    {
        return false;
    }
    let mut scans = 0;
    let mut aggregate = false;
    for detail in &report.details {
        match (detail.phase, detail.operation) {
            (Phase::Source, Scan(0)) => scans += 1,
            (Phase::Aggregate, Group | Global) => aggregate = true,
            (Phase::Aggregate, Sum | Average | Min | Max | CountAll | Count | CountDistinct)
            | (Phase::Row, ClosingDay | BusinessDate | DateTrunc(_))
            | (
                Phase::Row | Phase::PostAggregate,
                Project | Filter | Predicate(_) | Not | IsNull | IsNotNull,
            )
            | (
                Phase::Row | Phase::PostAggregate,
                Case | Coalesce | Add | Subtract | Multiply | Round,
            )
            | (Phase::PostAggregate, Ratio)
            | (Phase::Sort, Sort { .. })
            | (Phase::Limit, Limit(_)) => {}
            _ => return false,
        }
    }
    scans == 1 && aggregate
}

pub struct ItemsBinding {
    pub table: String,
    pub grain: Option<bool>,
    pub columns: BTreeMap<String, bool>,
}

pub struct BoundReader {
    reader: LocalReader,
    logical: String,
    table: String,
    columns: Vec<Column>,
    target: BackendTarget,
    approved: Vec<super::models::Permit>,
    registered: Option<Registered>,
}

impl LocalReader {
    pub fn bind_items(self, binding: ItemsBinding) -> Result<BoundReader, Error> {
        self.bind(Model::Items, binding)
    }

    pub fn bind(mut self, model: Model, binding: ItemsBinding) -> Result<BoundReader, Error> {
        let table = binding.table;
        if table.is_empty()
            || table.len() > 64
            || !table
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(Error::Configuration);
        }
        let (logical, approved) = model.approved()?;
        let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
        target.build = Some(BUILD.into());
        target.time_zone = Some("+00:00".into());
        if let Some(grain) = binding.grain {
            target.grain.insert(0, grain);
        }
        for (index, column) in logical.columns.iter().enumerate() {
            if let Some(preserved) = binding.columns.get(&column.name) {
                target.columns.insert((0, index), *preserved);
            }
        }
        if target.columns.len() != binding.columns.len() {
            return Err(Error::Configuration);
        }
        if model != Model::Items {
            self.idle = Some(std::sync::Mutex::new(None));
        }
        Ok(BoundReader {
            reader: self,
            logical: logical.name,
            table,
            columns: logical.columns,
            target,
            approved,
            registered: None,
        })
    }

    /// 绑定 054 登记的表；只接受 `bigint_v1` 独立执行许可。
    pub fn bind_registered(mut self, binding: RegisteredBinding) -> Result<BoundReader, Error> {
        let state = binding.validate()?;
        let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
        target.build = Some(BUILD.into());
        target.time_zone = Some("+00:00".into());
        if let Some(grain) = binding.grain {
            target.grain.insert(0, grain);
        }
        for (index, column) in state.columns.iter().enumerate() {
            let preserved = binding
                .columns
                .get(&column.name)
                .copied()
                .ok_or(Error::Configuration)?;
            target.columns.insert((0, index), preserved);
        }
        self.idle = Some(std::sync::Mutex::new(None));
        Ok(BoundReader {
            reader: self,
            logical: String::new(),
            table: state.table().to_owned(),
            columns: state.columns.clone(),
            target,
            approved: Vec::new(),
            registered: Some(state),
        })
    }
}

impl BoundReader {
    pub fn is_registered(&self) -> bool {
        self.registered.is_some()
    }

    pub fn preflight(&self, requests: &[CompileRequest]) -> Result<(), Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        if requests.is_empty() {
            return Err(Error::InvalidRequest);
        }
        for request in requests {
            self.prepare(request)?;
        }
        self.verify(&mut self.reader.connect()?)
    }

    pub fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.reader.limits.timeout_secs.into())
    }

    pub fn execute(&self, request: &CompileRequest) -> Result<QueryResult, Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        self.run(self.prepare(request)?, None)
    }

    pub fn execute_controlled(
        &self,
        request: &CompileRequest,
        control: Control,
    ) -> Result<QueryResult, Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        self.run(self.prepare(request)?, Some(control))
    }

    pub fn execute_dynamic_controlled(
        &self,
        request: &CompileRequest,
        control: Control,
    ) -> Result<QueryResult, Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        self.run(self.prepare_dynamic(request)?, Some(control))
    }

    /// 发布时检查全部登记计划，并在同一连接复核物理身份。
    pub fn preflight_registered(&self, requests: &[CompileRequest]) -> Result<(), Error> {
        if self.registered.is_none() {
            return Err(Error::Configuration);
        }
        if requests.is_empty() {
            return Err(Error::InvalidRequest);
        }
        for request in requests {
            self.prepare_registered(request, requests)?;
        }
        self.verify(&mut self.reader.connect()?)
    }

    /// 查询时重建计划；临时 SQL 也必须匹配登记计划和输出。
    pub fn execute_registered_controlled(
        &self,
        request: &CompileRequest,
        registered: &[CompileRequest],
        control: Control,
    ) -> Result<QueryResult, Error> {
        self.run(self.prepare_registered(request, registered)?, Some(control))
    }

    fn run(
        &self,
        (plan, candidate): (CompiledQuery, DorisCandidate),
        control: Option<Control>,
    ) -> Result<QueryResult, Error> {
        self.reader.run(&plan, candidate, control, |connection| {
            self.verify(connection)
        })
    }

    pub(super) fn prepare(
        &self,
        request: &CompileRequest,
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        self.prepare_with(request, Permission::Fixed)
    }

    pub(super) fn prepare_dynamic(
        &self,
        request: &CompileRequest,
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        if self.registered.is_some() {
            return Err(Error::Configuration);
        }
        self.prepare_with(request, Permission::Dynamic)
    }

    pub(super) fn prepare_registered(
        &self,
        request: &CompileRequest,
        registered: &[CompileRequest],
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        let state = self.registered.as_ref().ok_or(Error::Configuration)?;
        if state.expired(registered::now()) {
            return Err(Error::Rejected(Reason::PolicyBlocked));
        }
        let [table] = request.catalog.tables.as_slice() else {
            return Err(Error::Rejected(Reason::MultiSourceUnsupported));
        };
        if table.columns != self.columns {
            return Err(Error::Schema);
        }
        let plan = compile(request).map_err(compile_error)?;
        let matched = registered
            .iter()
            .filter_map(|input| compile(input).ok())
            .any(|approved| {
                plan.logical_plan() == approved.logical_plan()
                    && plan.output_schema() == approved.output_schema()
            });
        if !matched {
            return Err(Error::Rejected(Reason::UnverifiedCombination));
        }
        let physical = format!("internal.readonly_lab.{}", self.table);
        let candidate = plan
            .emit_doris_for_table(&self.target, &table.name, &physical)
            .map_err(|error| Error::Rejected(error.reason))?;
        if candidate
            .report
            .reasons
            .contains(&Reason::MissingSourceFact)
        {
            return Err(Error::Rejected(Reason::MissingSourceFact));
        }
        if !registered::supports(&candidate.report) {
            return Err(Error::Rejected(Reason::UnverifiedCombination));
        }
        Ok((plan, candidate))
    }

    fn prepare_with(
        &self,
        request: &CompileRequest,
        permission: Permission,
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        let [table] = request.catalog.tables.as_slice() else {
            return Err(Error::Rejected(Reason::MultiSourceUnsupported));
        };
        if table.name != self.logical {
            return Err(Error::Rejected(Reason::SourceMismatch));
        }
        if table.columns != self.columns {
            return Err(Error::Schema);
        }
        let plan = compile(request).map_err(compile_error)?;
        let fixed = self.approved.iter().any(|(_, approved)| {
            plan.logical_plan() == approved.logical_plan()
                && plan.output_schema() == approved.output_schema()
        });
        if !fixed && matches!(permission, Permission::Fixed) {
            return Err(Error::Rejected(Reason::UnverifiedCombination));
        }
        let physical = format!("internal.readonly_lab.{}", self.table);
        let candidate = plan
            .emit_doris_for_table(&self.target, &self.logical, &physical)
            .map_err(|error| Error::Rejected(error.reason))?;
        if candidate
            .report
            .reasons
            .contains(&Reason::MissingSourceFact)
        {
            return Err(Error::Rejected(Reason::MissingSourceFact));
        }
        if !fixed && !supports_dynamic(&candidate.report) {
            return Err(Error::Rejected(Reason::UnverifiedCombination));
        }
        Ok((plan, candidate))
    }

    fn verify(&self, connection: &mut Conn) -> Result<(), Error> {
        for statement in ["SHOW FRONTENDS", "SHOW BACKENDS"] {
            let nodes = connection
                .query::<Row, _>(statement)
                .map_err(|_| UNKNOWN_BUILD)?
                .iter()
                .map(|row| {
                    let version = text(row, "Version").ok_or(UNKNOWN_BUILD)?;
                    let alive = text(row, "Alive").ok_or(UNKNOWN_BUILD)?;
                    Ok((version, alive))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            check_node(&nodes)?;
        }
        if let Some(state) = &self.registered {
            let ids = connection
                .query_opt::<(i64, i64), _>(format!(
                    "SELECT DATABASE_ID,TABLE_ID FROM information_schema.metadata_name_ids \
                     WHERE CATALOG_NAME='internal' AND DATABASE_NAME='readonly_lab' \
                     AND TABLE_NAME='{}' LIMIT 2",
                    self.table
                ))
                .map_err(|_| DENIED)?;
            let [Ok((database_id, table_id))] = ids.as_slice() else {
                return Err(DENIED);
            };
            state.check_identity(*database_id, *table_id)?;
        }
        let models = connection
            .query_opt::<String, _>(format!(
                "SELECT TABLE_MODEL FROM information_schema.table_options \
                 WHERE TABLE_CATALOG='internal' AND TABLE_SCHEMA='readonly_lab' AND TABLE_NAME='{}'",
                self.table
            ))
            .map_err(|_| DENIED)?;
        let [Ok(model)] = models.as_slice() else {
            return Err(DENIED);
        };
        let columns = connection
            .query::<Row, _>(format!("DESC `internal`.`readonly_lab`.`{}`", self.table))
            .map_err(|_| DENIED)?
            .iter()
            .map(describe)
            .collect::<Result<Vec<_>, _>>()?;
        check_table(model, &columns, &self.columns)
    }
}

fn text(row: &Row, field: &str) -> Option<String> {
    row.get_opt(field)?.ok()
}

fn describe(row: &Row) -> Result<Column, Error> {
    let kind = text(row, "Type").ok_or(Error::Schema)?;
    Ok(Column {
        name: text(row, "Field").ok_or(Error::Schema)?,
        data_type: match kind.as_str() {
            "bigint" => "int64".into(),
            "datetime(6)" => "timestamp".into(),
            "date" => kind,
            decimal if decimal.starts_with("decimal(") => kind,
            _ => return Err(Error::Schema),
        },
        nullable: match text(row, "Null").as_deref() {
            Some("Yes") => true,
            Some("No") => false,
            _ => return Err(Error::Schema),
        },
    })
}

type Settings = (String, u16, u8, u8, u8, i64, i64);

pub(super) fn check_session(
    (zone, timeout, views, sketches, decimal256, rows, ordered): Settings,
    expected_timeout: u16,
) -> Result<(), Error> {
    if zone != "+00:00"
        || timeout != expected_timeout
        || (views, sketches, decimal256) != (0, 0, 0)
        || (rows, ordered) != (i64::MAX, -1)
    {
        return Err(Error::Session);
    }
    Ok(())
}

pub(super) fn check_node(nodes: &[(String, String)]) -> Result<(), Error> {
    match nodes {
        [(version, alive)] if version == BUILD && alive == "true" => Ok(()),
        _ => Err(UNKNOWN_BUILD),
    }
}

pub(super) fn check_table(
    model: &str,
    actual: &[Column],
    expected: &[Column],
) -> Result<(), Error> {
    match model {
        "DUP" if actual == expected => Ok(()),
        "DUP" => Err(Error::Schema),
        "UNI" | "AGG" => Err(Error::Rejected(Reason::DataLoss)),
        _ => Err(Error::Rejected(Reason::MissingSourceFact)),
    }
}
