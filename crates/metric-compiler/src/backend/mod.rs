use std::collections::{BTreeMap, BTreeSet};

use datafusion::arrow::datatypes::DataType;
use datafusion::logical_expr::{Expr, Operator};

pub use crate::sql::grain::TimeGrain;
use crate::{CompiledQuery, contract::SEMANTIC_PROFILE};

mod doris;
mod emitter;
pub use emitter::{DorisCandidate, DorisError, DorisResultError};
mod requirements;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Doris,
    Druid,
    PrestoDb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    RemoteOnly,
    AllowLocal,
}

pub type SourceColumn = (usize, usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendTarget {
    pub engine: Engine,
    pub policy: Policy,
    pub build: Option<String>,
    pub time_zone: Option<String>,
    pub approximate_distinct_only: bool,
    pub grain: BTreeMap<usize, bool>,
    pub columns: BTreeMap<SourceColumn, bool>,
    pub readable: BTreeMap<usize, bool>,
}

impl BackendTarget {
    pub fn new(engine: Engine, policy: Policy) -> Self {
        Self {
            engine,
            policy,
            build: None,
            time_zone: None,
            approximate_distinct_only: false,
            grain: BTreeMap::new(),
            columns: BTreeMap::new(),
            readable: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Source,
    Row,
    Aggregate,
    PostAggregate,
    Sort,
    Limit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Scan(usize),
    InnerJoin,
    LeftJoin,
    UnionAll,
    UnionDistinct,
    Filter,
    Project,
    Group,
    Global,
    Predicate(Operator),
    Not,
    IsNull,
    IsNotNull,
    Case,
    Upper,
    Lower,
    Coalesce,
    BusinessDate,
    DateTrunc(TimeGrain),
    PeriodShift(TimeGrain),
    DaysBefore(i32),
    RunningSum(TimeGrain),
    ClosingDay,
    Rank {
        dense: bool,
        ascending: bool,
        nulls_first: bool,
    },
    Round,
    Add,
    Subtract,
    Multiply,
    IntegerDivision,
    Remainder,
    Sum,
    Average,
    Min,
    Max,
    CountAll,
    Count,
    CountDistinct,
    Ratio,
    Sort {
        ascending: bool,
        nulls_first: bool,
    },
    Limit(usize),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    PreserveGrain,
    PreserveNulls,
    IgnoreNulls,
    EmptyNull,
    EmptyZero,
    ExactDistinct,
    OverflowError,
    Truncate,
    ZeroError,
    ZeroNull,
    HalfAwayFromZero,
    WideAccumulator,
    NullOrdering,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    Native,
    Rewrite,
    Local,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Unverified,
    ProbeOnly,
    Verified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    UnknownEngine,
    UnknownBuild,
    MissingSetting,
    SettingMismatch,
    UnknownOperator,
    UnknownLineage,
    UnverifiedShape,
    MissingSourceFact,
    LossyOperation,
    DataLoss,
    PolicyBlocked,
    ReadBlocked,
    UnverifiedCombination,
    UnverifiedLocal,
    /// 请求的目录含多张表；受管读取器只绑定一张表。
    MultiSourceUnsupported,
    /// 请求的表名不等于读取器绑定的逻辑表名。
    SourceMismatch,
    /// 语义层不支持的请求语法（编译阶段 `ErrorCode::UnsupportedSyntax`）。
    UnsupportedSyntax,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusion {
    Native,
    Rewrite,
    Local,
    Unsupported,
    Unverified,
    DataLoss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueType {
    pub data_type: DataType,
    pub nullable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub node_path: Vec<usize>,
    pub expression_path: Vec<usize>,
    pub outputs: Vec<String>,
    pub sources: Vec<SourceColumn>,
    pub phase: Phase,
    pub operation: Operation,
    pub inputs: Vec<ValueType>,
    pub intermediate: Option<DataType>,
    pub result: Option<ValueType>,
    pub conditions: Vec<Condition>,
    pub candidate: Option<Candidate>,
    pub evidence: Evidence,
    pub rule: Option<&'static str>,
    pub reasons: BTreeSet<Reason>,
}

impl Detail {
    fn new(phase: Phase, operation: Operation) -> Self {
        Self {
            node_path: Vec::new(),
            expression_path: Vec::new(),
            outputs: Vec::new(),
            sources: Vec::new(),
            phase,
            operation,
            inputs: Vec::new(),
            intermediate: None,
            result: None,
            conditions: Vec::new(),
            candidate: None,
            evidence: Evidence::Unverified,
            rule: None,
            reasons: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityReport {
    pub target: BackendTarget,
    pub semantic_profile: &'static str,
    pub conclusion: Conclusion,
    pub details: Vec<Detail>,
    pub reasons: BTreeSet<Reason>,
}

impl CompiledQuery {
    fn aggregate_result(&self, expr: &Expr) -> Result<Option<&DataType>, Reason> {
        let Expr::Alias(alias) = expr else {
            return Err(Reason::UnknownLineage);
        };
        self.aggregate_results
            .get(&alias.name)
            .map(Option::as_ref)
            .ok_or(Reason::UnknownLineage)
    }

    pub fn assess_backend(&self, target: &BackendTarget) -> CapabilityReport {
        let mut details = requirements::collect(self);
        for detail in &mut details {
            doris::assess(target, detail);
        }
        summarize(target, details, Proof::default())
    }
}

#[derive(Default, Clone, Copy)]
struct Proof {
    combination: bool,
    local: bool,
}

fn summarize(target: &BackendTarget, mut details: Vec<Detail>, proof: Proof) -> CapabilityReport {
    let mut reasons = BTreeSet::new();
    let mut remote_verified = proof.combination && !details.is_empty();
    let mut rewrite = false;
    let mut blocked = false;
    let mut readable = true;
    for detail in &mut details {
        if let Operation::Scan(table) = detail.operation {
            let facts = std::iter::once(target.grain.get(&table)).chain(
                detail
                    .sources
                    .iter()
                    .map(|column| target.columns.get(column)),
            );
            for fact in facts {
                match fact {
                    Some(true) => continue,
                    Some(false) => {
                        detail.reasons.insert(Reason::DataLoss);
                        detail.candidate = Some(Candidate::Unsupported);
                    }
                    None => {
                        detail.reasons.insert(Reason::MissingSourceFact);
                    }
                }
            }
            if target.policy == Policy::AllowLocal {
                match target.readable.get(&table) {
                    Some(true) => {}
                    Some(false) => {
                        detail.reasons.insert(Reason::ReadBlocked);
                        readable = false;
                    }
                    None => {
                        detail.reasons.insert(Reason::UnverifiedLocal);
                        readable = false;
                    }
                }
            }
        }
        reasons.extend(&detail.reasons);
        remote_verified &= detail.evidence == Evidence::Verified
            && matches!(
                detail.candidate,
                Some(Candidate::Native | Candidate::Rewrite)
            );
        rewrite |= detail.candidate == Some(Candidate::Rewrite);
        blocked |= matches!(
            detail.candidate,
            Some(Candidate::Unsupported | Candidate::Local)
        );
    }
    let known = !reasons.contains(&Reason::MissingSourceFact)
        && !reasons.contains(&Reason::UnknownLineage)
        && !reasons.contains(&Reason::UnknownOperator)
        && !reasons.contains(&Reason::DataLoss);
    let local_candidate = known && target.policy == Policy::AllowLocal && readable;
    if local_candidate && blocked {
        for detail in &mut details {
            if detail.reasons.contains(&Reason::LossyOperation) {
                detail.candidate = Some(Candidate::Local);
                if !proof.local {
                    detail.reasons.insert(Reason::UnverifiedLocal);
                }
            }
        }
    }
    if !proof.combination {
        reasons.insert(Reason::UnverifiedCombination);
    }
    if target.policy == Policy::AllowLocal && !proof.local {
        reasons.insert(Reason::UnverifiedLocal);
    }
    let conclusion = if reasons.contains(&Reason::DataLoss) {
        Conclusion::DataLoss
    } else if known && remote_verified {
        if rewrite {
            Conclusion::Rewrite
        } else {
            Conclusion::Native
        }
    } else if local_candidate && proof.local {
        Conclusion::Local
    } else if blocked && target.policy == Policy::RemoteOnly {
        reasons.insert(Reason::PolicyBlocked);
        Conclusion::Unsupported
    } else if blocked && reasons.contains(&Reason::ReadBlocked) {
        Conclusion::Unsupported
    } else {
        Conclusion::Unverified
    };
    CapabilityReport {
        target: target.clone(),
        semantic_profile: SEMANTIC_PROFILE,
        conclusion,
        details,
        reasons,
    }
}
