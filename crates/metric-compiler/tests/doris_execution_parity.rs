mod parity;

use parity::{Budget, Lab, Outcome, Result, business_cases, cases};

#[tokio::test]
async fn analysis_edge_cases() -> Result<()> {
    assert_eq!(parity::edges::cases().await?.len(), 4);
    Ok(())
}

#[tokio::test]
async fn checks_closing_sum() -> Result<()> {
    use datafusion::datasource::MemTable;
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, closing, rows};
    use std::sync::Arc;

    assert_eq!(closing::cases().await?.len(), 5);
    let batch = closing::snapshots()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(closing::REQUEST)?;
    request.query = "SELECT warehouse, CLOSING_SUM(stock, warehouse, snapshot_day) AS units \
        FROM inventory_metrics GROUP BY warehouse ORDER BY warehouse"
        .into();
    check_case(
        "closing_unbounded",
        &request,
        table,
        rows("11 1\n12 5\n21 NULL\n31 2\n51 6"),
    )
    .await?;
    Ok(())
}

#[test]
fn closing_sum_candidates() -> Result<()> {
    use datafusion::common::ScalarValue;
    use metric_compiler::backend::{
        BackendTarget, Conclusion, Engine, Operation, Phase, Policy, Reason,
    };
    use metric_compiler::contract::CompileRequest;

    let request = CompileRequest::from_json(parity::oracle::closing::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(parity::oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "inventory_snapshots", "lab.actual")?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 1);
    assert_eq!(candidate.sql.matches("MAX(").count(), 1);
    assert!(candidate.sql.contains("OVER (PARTITION BY"));
    assert_eq!(candidate.sql.matches("SUM(").count(), 2);
    assert_eq!(
        candidate.params,
        [
            ScalarValue::Int64(Some(1)),
            ScalarValue::Date32(Some(19781)),
            ScalarValue::Date32(Some(19785)),
        ]
    );
    let window = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::ClosingDay)
        .ok_or("missing closing day")?;
    assert_eq!(window.phase, Phase::Row);
    assert_eq!(window.sources, [(0, 0), (0, 1), (0, 2)]);
    for index in 0..6 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    target.grain.insert(0, false);
    assert_eq!(
        compiled.emit_doris(&target).err().ok_or("grain")?.reason,
        Reason::DataLoss
    );
    Ok(())
}

#[tokio::test]
async fn checks_fixed_grain() -> Result<()> {
    use datafusion::datasource::MemTable;
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, fixed, rows};
    use std::sync::Arc;

    assert_eq!(fixed::cases().await?.len(), 4);
    let batch = fixed::lines()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(fixed::REQUEST)?;
    request.query = "SELECT store_id, region, FIXED(buyers, region) AS users FROM line_metrics \
        WHERE store_id < 90 GROUP BY store_id, region ORDER BY store_id LIMIT 2"
        .into();
    check_case(
        "fixed_only",
        &request,
        table.clone(),
        rows("11 1 3\n12 1 3"),
    )
    .await?;
    request
        .metric_view
        .definition
        .push_str("  - name: mean_amount\n    expr: AVG(amount)\n");
    request.query =
        "SELECT region, store_id, MEASURE(buyers) AS shoppers, FIXED(mean_amount, region) AS mean \
        FROM line_metrics WHERE store_id < 90 GROUP BY region, store_id ORDER BY store_id LIMIT 2"
            .into();
    let case = check_case(
        "fixed_mean",
        &request,
        table,
        rows("1 11 2 22.500000\n1 12 2 22.500000"),
    )
    .await?;
    assert_eq!(case.candidate.output_schema[3].data_type, "decimal(16,6)");
    assert!(
        case.candidate
            .sql
            .contains("AVG(CAST(v0 AS DECIMAL(38,7)))")
    );
    Ok(())
}

#[test]
fn fixed_grain_candidates() -> Result<()> {
    use datafusion::common::ScalarValue;
    use metric_compiler::backend::{
        BackendTarget, Conclusion, Condition, DorisResultError, Engine, Operation, Policy, Reason,
    };
    use metric_compiler::contract::CompileRequest;

    let request = CompileRequest::from_json(parity::oracle::fixed::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(parity::oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "store_lines", "lab.actual")?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 2);
    assert_eq!(candidate.sql.matches("SUM(").count(), 3);
    assert_eq!(candidate.sql.matches("COUNT(DISTINCT").count(), 1);
    assert!(candidate.sql.contains(" <=> "));
    assert_eq!(
        candidate.params,
        [1, 90, 1, 90].map(|value| ScalarValue::Int64(Some(value)))
    );
    let join = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::InnerJoin)
        .ok_or("missing join")?;
    assert_eq!(join.sources, [(0, 0)]);
    assert!(join.conditions.contains(&Condition::PreserveNulls));
    let mut wire = candidate.output_schema.clone();
    wire[1].nullable = true;
    wire[6].nullable = true;
    assert_eq!(
        candidate.validate_result::<i64>(&wire, &[])?,
        candidate.output_schema
    );
    for column in [1, 6] {
        let mut row = vec![Some(1_i64); wire.len()];
        row[column] = None;
        assert_eq!(
            candidate.validate_result(&wire, &[row]),
            Err(DorisResultError::UnexpectedNull { row: 0, column })
        );
    }
    wire[0].nullable = false;
    assert_eq!(
        candidate.validate_result::<i64>(&wire, &[]),
        Err(DorisResultError::ColumnMismatch(0))
    );
    let mut reordered = CompileRequest::from_json(parity::oracle::fixed::REQUEST)?;
    reordered.query = "SELECT FIXED(buyers, region) AS users, region, store_id AS shop \
        FROM line_metrics GROUP BY region, store_id"
        .into();
    let reordered = metric_compiler::compile(&reordered)?.emit_doris(&target)?;
    let mut reordered_wire = reordered.output_schema.clone();
    reordered_wire[0].nullable = true;
    reordered_wire[2].nullable = true;
    assert_eq!(
        reordered.validate_result(&reordered_wire, &[vec![Some(2), None, Some(41)]])?,
        reordered.output_schema
    );
    reordered_wire.swap(0, 2);
    assert_eq!(
        reordered.validate_result::<i64>(&reordered_wire, &[]),
        Err(DorisResultError::ColumnMismatch(0))
    );
    let mut plain = request;
    plain.query =
        "SELECT store_id, MEASURE(gmv) AS sales FROM line_metrics GROUP BY store_id".into();
    let ordinary = metric_compiler::compile(&plain)?.emit_doris(&target)?;
    let mut ordinary_wire = ordinary.output_schema.clone();
    ordinary_wire[0].nullable = true;
    assert_eq!(
        ordinary.validate_result::<i64>(&ordinary_wire, &[]),
        Err(DorisResultError::ColumnMismatch(0))
    );
    for index in 0..6 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    target.approximate_distinct_only = true;
    assert_eq!(
        compiled
            .emit_doris(&target)
            .err()
            .ok_or("approximate")?
            .reason,
        Reason::LossyOperation
    );
    Ok(())
}

#[tokio::test]
async fn checks_ranking() -> Result<()> {
    use datafusion::datasource::MemTable;
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, ranking, rows};
    use std::sync::Arc;

    assert_eq!(ranking::cases().await?.len(), 5);
    let batch = ranking::sales()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(ranking::REQUEST)?;
    request.query = "SELECT region, store_id, RANK() OVER (PARTITION BY region ORDER BY \
        MEASURE(gmv) DESC) AS place FROM store_metrics WHERE store_id < 90 \
        GROUP BY region, store_id QUALIFY place <= 1"
        .into();
    let expected = rows("1 14 1\n2 23 1");
    check_case("ranking_hidden", &request, table, expected).await?;
    Ok(())
}

#[test]
fn ranking_candidates() -> Result<()> {
    use metric_compiler::backend::{BackendTarget, Conclusion, Engine, Operation, Policy, Reason};
    use metric_compiler::contract::CompileRequest;

    let request = CompileRequest::from_json(parity::oracle::ranking::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(parity::oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "store_sales", "lab.actual")?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 1);
    assert_eq!(candidate.sql.matches("SUM(").count(), 1);
    assert!(candidate.sql.contains("RANK() OVER (PARTITION BY g0"));
    assert!(!candidate.sql.contains("QUALIFY"));
    let window = candidate
        .report
        .details
        .iter()
        .find(|detail| matches!(detail.operation, Operation::Rank { .. }))
        .ok_or("missing ranking")?;
    assert_eq!(window.sources, [(0, 0), (0, 3)]);
    let mut wire = candidate.output_schema.clone();
    wire[3].nullable = true;
    assert!(
        candidate
            .validate_result(&wire, &[vec![None::<i64>; 4]])
            .is_err()
    );
    assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
    assert_eq!(
        candidate.params,
        [1, 90, 2].map(|value| datafusion::common::ScalarValue::Int64(Some(value)))
    );
    for index in 0..4 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    Ok(())
}

#[tokio::test]
async fn checks_rolling() -> Result<()> {
    use datafusion::arrow::compute::kernels::cast_utils::Parser;
    use datafusion::arrow::datatypes::Date32Type;
    use datafusion::common::ScalarValue;
    use datafusion::datasource::MemTable;
    use metric_compiler::backend::Operation;
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, rolling, rows};
    use std::sync::Arc;

    assert_eq!(rolling::cases().await?.len(), 4);
    let batch = rolling::events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(rolling::REQUEST)?;
    request.query = "SELECT business_day, ROLLING_7D(gmv) AS total, ROLLING_7D(gmv) AS repeated \
        FROM rolling_metrics WHERE business_day >= DATE '2024-03-10' AND business_day < DATE '2024-03-12' \
        GROUP BY business_day ORDER BY total DESC LIMIT 1".into();
    let expected = rows("2024-03-11 18.00 18.00");
    let case = check_case("rolling_short", &request, table, expected).await?;
    assert_eq!(case.candidate.sql.matches("SUM(").count(), 1);
    assert!(case.candidate.sql.contains("INTERVAL 6 DAY"));
    assert!(!case.candidate.sql.contains("INTERVAL 29 DAY"));
    let dates = case
        .candidate
        .params
        .iter()
        .filter(|value| matches!(value, ScalarValue::Date32(_)));
    let expected = ["2024-03-10", "2024-03-12", "2024-03-04", "2024-03-11"]
        .map(|day| ScalarValue::Date32(Date32Type::parse(day)));
    assert!(dates.eq(&expected));
    let shift = case
        .candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::DaysBefore(6))
        .ok_or("missing rolling bound")?;
    assert_eq!(shift.sources, [(0, 0)]);
    Ok(())
}

#[test]
fn rolling_candidates() -> Result<()> {
    use metric_compiler::backend::{BackendTarget, Conclusion, Engine, Policy, Reason};
    use metric_compiler::contract::CompileRequest;

    let request = CompileRequest::from_json(parity::oracle::rolling::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(parity::oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "rolling_events", "lab.actual")?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 2);
    assert_eq!(candidate.sql.matches("COUNT(DISTINCT").count(), 2);
    assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
    assert!(candidate.sql.contains("INTERVAL 29 DAY"));
    assert!(!candidate.sql.contains("2024-"));
    for index in 0..4 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    target.approximate_distinct_only = true;
    assert_eq!(
        compiled.emit_doris(&target).err().ok_or("approx")?.reason,
        Reason::LossyOperation
    );
    Ok(())
}

#[tokio::test]
async fn checks_to_date() -> Result<()> {
    assert_eq!(parity::oracle::to_date::cases().await?.len(), 4);
    Ok(())
}

#[tokio::test]
async fn to_date_single_window() -> Result<()> {
    use datafusion::arrow::compute::kernels::cast_utils::Parser;
    use datafusion::arrow::datatypes::Date32Type;
    use datafusion::common::ScalarValue;
    use datafusion::datasource::MemTable;
    use metric_compiler::backend::{Operation, TimeGrain};
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, rows, to_date};
    use std::sync::Arc;

    let batch = to_date::events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(to_date::REQUEST)?;
    for (function, unit, first, amount) in [
        ("MTD", TimeGrain::Month, "2024-03-01", "10.00"),
        ("YTD", TimeGrain::Year, "2024-01-01", "60.00"),
    ] {
        request.query = format!(
            "SELECT business_day, {function}(gmv) AS total, {function}(gmv) AS duplicate_total \
             FROM activity_metrics WHERE business_day = DATE '2024-03-03' \
             GROUP BY business_day ORDER BY total DESC LIMIT 1"
        );
        let expected = rows(&format!("2024-03-03 {amount} {amount}"));
        let case = check_case("to_date_one", &request, table.clone(), expected).await?;
        let candidate = case.candidate;
        assert_eq!(candidate.sql.matches(" OVER (").count(), 1);
        let window = candidate
            .report
            .details
            .iter()
            .find(|detail| detail.operation == Operation::RunningSum(unit))
            .ok_or("missing window")?;
        assert_eq!(window.outputs, ["total", "duplicate_total"]);
        assert_eq!(window.sources, [(0, 0), (0, 2)]);
        let dates = candidate
            .params
            .iter()
            .filter(|value| matches!(value, ScalarValue::Date32(_)));
        let expected = [first, "2024-03-03", "2024-03-03", "2024-03-03"]
            .map(|day| ScalarValue::Date32(Date32Type::parse(day)));
        assert!(dates.eq(&expected));
    }
    Ok(())
}

#[test]
fn to_date_candidates() -> Result<()> {
    use metric_compiler::backend::{BackendTarget, Conclusion, Engine, Policy, Reason};
    use metric_compiler::contract::CompileRequest;

    let request = CompileRequest::from_json(parity::oracle::to_date::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(parity::oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "activity_events", "lab.actual")?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 1);
    assert_eq!(candidate.sql.matches("SUM(").count(), 9);
    assert_eq!(candidate.sql.matches("ROWS BETWEEN").count(), 6);
    assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
    assert!(!candidate.sql.contains("2024-"));
    for index in 0..5 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    Ok(())
}

#[tokio::test]
async fn checks_period_comparison() -> Result<()> {
    let cases = parity::period::comparisons().await?;
    assert_eq!(cases.len(), 4);
    for case in cases {
        assert_eq!(
            case.candidate.report.conclusion,
            metric_compiler::backend::Conclusion::Unverified
        );
    }
    Ok(())
}

#[test]
fn period_candidates() -> Result<()> {
    use metric_compiler::backend::{BackendTarget, Engine, Policy, Reason};
    use metric_compiler::contract::CompileRequest;
    let request = CompileRequest::from_json(parity::period::REQUEST)?;
    let compiled = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris_for_table(&target, "period_sales", "lab.actual")?;
    assert_eq!(candidate.sql.matches("`lab`.`actual`").count(), 3);
    assert_eq!(candidate.sql.matches("LEFT JOIN").count(), 2);
    assert_eq!(candidate.sql.matches("SUM(").count(), 3);
    assert!(candidate.sql.contains("INTERVAL 1 DAY") && candidate.sql.contains("INTERVAL 1 YEAR"));
    assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
    assert!(!candidate.sql.contains("2024-"));
    for index in 0..3 {
        target.columns.insert((0, index), false);
        assert_eq!(
            compiled.emit_doris(&target).err().ok_or("loss")?.reason,
            Reason::DataLoss
        );
        target.columns.clear();
    }
    Ok(())
}

#[tokio::test]
async fn period_single_offset() -> Result<()> {
    use datafusion::arrow::compute::kernels::cast_utils::Parser;
    use datafusion::arrow::datatypes::Date32Type;
    use datafusion::common::ScalarValue;
    use datafusion::datasource::MemTable;
    use metric_compiler::backend::{Operation, Phase, TimeGrain};
    use metric_compiler::contract::CompileRequest;
    use parity::oracle::{check_case, rows};
    use std::sync::Arc;

    let batch = parity::period::sales()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(parity::period::REQUEST)?;
    for (unit, projection, date, previous, expected) in [
        (
            TimeGrain::Year,
            "YEAR_AGO(gmv) AS prior, YOY_GROWTH(gmv) AS growth",
            "2024-02-29",
            "2023-02-28",
            "2024-02-29 10.00 0.500000",
        ),
        (
            TimeGrain::Day,
            "PREVIOUS_PERIOD(gmv) AS prior",
            "2024-03-03",
            "2024-03-02",
            "2024-03-03 NULL",
        ),
    ] {
        request.query = format!(
            "SELECT business_day, {projection} FROM sales_metrics \
             WHERE business_day = DATE '{date}' GROUP BY business_day ORDER BY prior DESC LIMIT 1"
        );
        let case = check_case("offset", &request, table.clone(), rows(expected)).await?;
        let candidate = case.candidate;
        assert_eq!(candidate.sql.matches("LEFT JOIN").count(), 1);
        assert_eq!(candidate.sql.matches("`period_sales`").count(), 2);
        assert_eq!(candidate.sql.matches("`paid`").count(), 2);
        let sums = if unit == TimeGrain::Year { 2 } else { 1 };
        assert_eq!(candidate.sql.matches("SUM(").count(), sums);
        assert!(candidate.report.details.iter().any(|detail| {
            detail.operation == Operation::LeftJoin && detail.phase == Phase::PostAggregate
        }));
        let shifts = candidate.report.details.iter().filter_map(|detail| {
            if let Operation::PeriodShift(grain) = detail.operation {
                Some(grain)
            } else {
                None
            }
        });
        assert!(shifts.eq([unit]));
        let dates = candidate
            .params
            .iter()
            .filter(|param| matches!(param, ScalarValue::Date32(_)));
        let expected =
            [date, previous, previous].map(|day| ScalarValue::Date32(Date32Type::parse(day)));
        assert!(dates.eq(&expected));
    }
    Ok(())
}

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
    cases.extend(parity::period::comparisons().await?);
    cases.extend(parity::oracle::to_date::cases().await?);
    cases.extend(parity::oracle::rolling::cases().await?);
    cases.extend(parity::oracle::ranking::cases().await?);
    cases.extend(parity::oracle::fixed::cases().await?);
    cases.extend(parity::oracle::closing::cases().await?);
    cases.extend(parity::edges::cases().await?);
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
