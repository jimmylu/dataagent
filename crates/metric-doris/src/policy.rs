use std::collections::BTreeMap;

use metric_compiler::backend::{
    BackendTarget, CapabilityReport, DorisCandidate, Engine, Operation, Phase, Policy, Reason,
};
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{CompiledQuery, compile};
use mysql::prelude::Queryable;
use mysql::{Conn, Row};

use super::{Control, Error, LocalReader, Model, QueryResult};

const BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
const DENIED: Error = Error::Rejected(Reason::ReadBlocked);
const UNKNOWN_BUILD: Error = Error::Rejected(Reason::UnknownBuild);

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
        })
    }
}

impl BoundReader {
    pub fn preflight(&self, requests: &[CompileRequest]) -> Result<(), Error> {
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
        self.run(self.prepare(request)?, None)
    }

    pub fn execute_controlled(
        &self,
        request: &CompileRequest,
        control: Control,
    ) -> Result<QueryResult, Error> {
        self.run(self.prepare(request)?, Some(control))
    }

    pub fn execute_dynamic_controlled(
        &self,
        request: &CompileRequest,
        control: Control,
    ) -> Result<QueryResult, Error> {
        self.run(self.prepare_dynamic(request)?, Some(control))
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
        self.prepare_with(request, Permission::Fixed)
    }

    pub(super) fn prepare_dynamic(
        &self,
        request: &CompileRequest,
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        self.prepare_with(request, Permission::Dynamic)
    }

    fn prepare_with(
        &self,
        request: &CompileRequest,
        permission: Permission,
    ) -> Result<(CompiledQuery, DorisCandidate), Error> {
        let [table] = request.catalog.tables.as_slice() else {
            return Err(DENIED);
        };
        if table.name != self.logical {
            return Err(DENIED);
        }
        if table.columns != self.columns {
            return Err(Error::Schema);
        }
        let plan = compile(request).map_err(|_| Error::InvalidRequest)?;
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
