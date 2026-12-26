use super::*;

pub(super) fn assess(target: &BackendTarget, detail: &mut Detail) {
    if detail.operation == Operation::Unknown {
        detail.reasons.insert(Reason::UnknownOperator);
    }
    let reason = if target.engine != Engine::Doris {
        Reason::UnknownEngine
    } else if target.build.as_deref() != Some("doris-4.1.3-rc02-7126cf65d96") {
        Reason::UnknownBuild
    } else if target.time_zone.is_none() {
        Reason::MissingSetting
    } else if target.time_zone.as_deref() != Some("+00:00") {
        Reason::SettingMismatch
    } else if target.approximate_distinct_only
        && detail.conditions.contains(&Condition::ExactDistinct)
    {
        detail.candidate = Some(Candidate::Unsupported);
        Reason::LossyOperation
    } else {
        let integer = ValueType {
            data_type: DataType::Int64,
            nullable: true,
        };
        let hint = match (detail.phase, detail.operation, detail.inputs.as_slice()) {
            (Phase::Row, Operation::IntegerDivision, [left, right])
                if left.data_type == DataType::Int64 && right.data_type == DataType::Int64 =>
            {
                Some(("integer_division", Candidate::Rewrite))
            }
            (
                Phase::Sort,
                Operation::Sort {
                    ascending: true,
                    nulls_first: false,
                },
                [key],
            ) if key == &integer => Some(("null_sort", Candidate::Rewrite)),
            (Phase::Aggregate, Operation::CountDistinct, [key]) if key == &integer => {
                Some(("count_distinct", Candidate::Native))
            }
            _ => None,
        };
        if let Some((rule, candidate)) = hint {
            detail.candidate = Some(candidate);
            detail.rule = Some(rule);
            detail.evidence = Evidence::ProbeOnly;
        }
        Reason::UnverifiedShape
    };
    detail.reasons.insert(reason);
}
