mod parity;

use parity::{Budget, Lab, Outcome, Result, business_cases, cases};

#[tokio::test]
async fn checks_temporal_filter() -> Result<()> {
    let cases = parity::temporal_filter().await?;
    assert_eq!(cases.len(), 11);
    for case in cases {
        metric_compiler::contract::CompileRequest::from_json(case.request.as_bytes())?;
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_time_grain() -> Result<()> {
    let cases = parity::time_grain().await?;
    assert_eq!(cases.len(), 9);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_temporal_types() -> Result<()> {
    let cases = parity::temporal_types().await?;
    assert_eq!(cases.len(), 6);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_source_union() -> Result<()> {
    let cases = parity::source_union().await?;
    assert_eq!(cases.len(), 6);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_source_cte() -> Result<()> {
    let cases = parity::source_cte().await?;
    assert_eq!(cases.len(), 3);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_derived_tables() -> Result<()> {
    let cases = parity::derived_tables().await?;
    assert_eq!(cases.len(), 3);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_business_metrics() -> Result<()> {
    let cases = business_cases().await?;
    assert_eq!(cases.len(), 12);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn checks_local_oracle() -> Result<()> {
    let cases = cases().await?;
    assert_eq!(cases.len(), 31);
    for case in cases {
        assert!(!case.candidate.params.is_empty());
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[tokio::test]
async fn rejects_metadata_and_row_drift() -> Result<()> {
    let cases = cases().await?;
    let case = &cases[0];
    let Outcome::Rows(rows) = &case.expected else {
        return Err("expected grouped rows".into());
    };
    let mut schema = case.candidate.output_schema.clone();
    let mut changed = rows.clone();
    changed.swap(0, 1);
    assert!(case.compare(&schema, &changed).is_err());
    changed = rows.clone();
    changed[0][1] = Some("16.6666".into());
    assert!(case.compare(&schema, &changed).is_err());
    schema[1].data_type = "decimal(22,4)".into();
    assert!(case.compare(&schema, rows).is_err());
    schema[1].data_type = "decimal(23,3)".into();
    assert!(case.compare(&schema, rows).is_err());
    schema[1] = case.candidate.output_schema[1].clone();
    schema[1].nullable = false;
    assert!(case.compare(&schema, rows).is_err());
    Ok(())
}

#[test]
fn rejects_partial_results() -> Result<()> {
    let mut rows = Budget::new(1, 10);
    rows.charge(1)?;
    assert!(rows.charge(1).is_err());
    let mut bytes = Budget::new(10, 3);
    bytes.charge(3)?;
    assert!(bytes.charge(1).is_err());
    Ok(())
}

#[tokio::test]
#[ignore = "requires local Docker and apache/doris:all-in-one-4.1.3"]
async fn executes_doris_candidates() -> Result<()> {
    let mut cases = cases().await?;
    cases.extend(business_cases().await?);
    cases.extend(parity::derived_tables().await?);
    cases.extend(parity::source_cte().await?);
    cases.extend(parity::source_union().await?);
    cases.extend(parity::temporal_types().await?);
    cases.extend(parity::time_grain().await?);
    cases.extend(parity::temporal_filter().await?);
    let mut lab = Lab::start()?;
    let mut failures = Vec::new();
    for case in &cases {
        match lab.compare(case) {
            Ok(()) => println!("{} MATCH", case.name),
            Err(error) => failures.push((case.name, error)),
        }
    }
    enforces_limits_and_cancellation(&mut lab, &cases[0])?;
    if !failures.is_empty() {
        return Err(format!("unexpected differences: {failures:?}").into());
    }
    Ok(())
}

#[tokio::test]
async fn checks_arithmetic_errors() -> Result<()> {
    let cases = cases().await?;
    let errors = cases
        .iter()
        .filter(|case| matches!(case.expected, Outcome::Error(_)))
        .collect::<Vec<_>>();
    assert_eq!(errors.len(), 11);
    for case in errors {
        assert!(
            case.compare(&case.candidate.output_schema, &vec![vec![None]])
                .is_err()
        );
    }
    Ok(())
}

fn enforces_limits_and_cancellation(lab: &mut Lab, case: &parity::Case) -> Result<()> {
    lab.check_budget(case, Budget::new(1, 1024))?;
    lab.check_budget(case, Budget::new(10, 1))?;
    lab.check_timeout()?;
    lab.check_cancel()
}
