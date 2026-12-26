use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use metric_compiler::backend::{CapabilityReport, Operation, Phase, Policy, Reason};
use metric_compiler::contract::Column;
use serde::{Deserialize, Serialize};

use super::Error;

/// 首版独立执行许可；部署配置只接受该值。
pub const POLICY: &str = "bigint_v1";

/// 054 登记返回的完整表合同。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    pub name: String,
    pub connection: String,
    pub path: [String; 3],
    pub database_id: i64,
    pub table_id: i64,
    pub model: String,
    pub columns: Vec<ContractColumn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContractColumn {
    pub name: String,
    pub native_type: String,
    #[serde(rename = "type")]
    pub mapped: String,
    pub precision: Option<u16>,
    pub scale: Option<u16>,
    pub nullable: bool,
    pub key: bool,
    pub extra: String,
}

/// 部署配置中的一项登记绑定。
pub struct RegisteredBinding {
    pub contract: Contract,
    pub policy: String,
    pub evidence: String,
    pub expires_at: i64,
    pub grain: Option<bool>,
    pub columns: BTreeMap<String, bool>,
}

pub(super) struct Registered {
    contract: Contract,
    expires_at: i64,
    pub(super) columns: Vec<Column>,
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// 当前时间；无法确定时按已过期处理，拒绝新执行。
pub(super) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(i64::MAX, |elapsed| elapsed.as_secs() as i64)
}

impl RegisteredBinding {
    pub(super) fn validate(&self) -> Result<Registered, Error> {
        if self.policy != POLICY || self.evidence.trim().is_empty() || self.expires_at <= 0 {
            return Err(Error::Configuration);
        }
        let [catalog, database, table] = &self.contract.path;
        if catalog != "internal"
            || database != "readonly_lab"
            || !valid_identifier(table)
            || self.contract.model != "DUP"
            || self.contract.database_id <= 0
            || self.contract.table_id <= 0
            || self.contract.columns.is_empty()
            || self.grain.is_none()
        {
            return Err(Error::Configuration);
        }
        let mut columns = Vec::new();
        let mut names = BTreeSet::new();
        for column in &self.contract.columns {
            if column.native_type != "bigint"
                || column.mapped != "int64"
                || column.precision.is_some()
                || column.scale.is_some()
                || !valid_identifier(&column.name)
                || !names.insert(column.name.as_str())
            {
                return Err(Error::Configuration);
            }
            columns.push(Column {
                name: column.name.clone(),
                data_type: "int64".into(),
                nullable: column.nullable,
            });
        }
        if self
            .columns
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != names
        {
            return Err(Error::Configuration);
        }
        Ok(Registered {
            contract: self.contract.clone(),
            expires_at: self.expires_at,
            columns,
        })
    }
}

impl Registered {
    pub(super) fn table(&self) -> &str {
        &self.contract.path[2]
    }

    pub(super) fn expired(&self, now: i64) -> bool {
        now >= self.expires_at
    }

    /// 物理身份漂移：同名重建或换表后旧绑定不再适用。
    pub(super) fn check_identity(&self, database_id: i64, table_id: i64) -> Result<(), Error> {
        if database_id == self.contract.database_id && table_id == self.contract.table_id {
            Ok(())
        } else {
            Err(Error::Schema)
        }
    }
}

/// `bigint_v1` 计划形状：一次扫描、直接投影、直接分组键或全局聚合、
/// 直接引用列的 SUM 与 COUNT、精确去重计数与 LIMIT。
pub(super) fn supports(report: &CapabilityReport) -> bool {
    use Operation::*;
    if report.target.policy != Policy::RemoteOnly
        || report.target.approximate_distinct_only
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
    for detail in &report.details {
        match (detail.phase, detail.operation) {
            (Phase::Source, Scan(0)) => scans += 1,
            (Phase::Source | Phase::Row | Phase::Aggregate | Phase::PostAggregate, Project) => {}
            (Phase::Aggregate, Group) if detail.sources.len() == 1 => {}
            (Phase::Aggregate, Global | CountAll) => {}
            (Phase::Aggregate, Sum | Count | CountDistinct) if detail.sources.len() == 1 => {}
            (Phase::Limit, Limit(_)) => {}
            _ => return false,
        }
    }
    scans == 1
}
