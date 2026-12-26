use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::common::ScalarValue;
use datafusion::datasource::source_as_provider;
use datafusion::logical_expr::LogicalPlan;
use metric_compiler::backend::*;
use metric_compiler::contract::CompileRequest;
use metric_compiler::{SchemaOnlySource, compile};

type TestResult<Value = ()> = Result<Value, Box<dyn std::error::Error>>;

fn request(name: &str) -> TestResult<CompileRequest> {
    let path = format!(
        "{}/../metric-cli/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Ok(CompileRequest::from_json(&std::fs::read(path)?)?)
}

fn target() -> BackendTarget {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
    target.time_zone = Some("+00:00".into());
    target
}

#[test]
fn emits_without_execution() -> TestResult {
    for name in [
        "request",
        "grouped",
        "sql_source",
        "derived_tables",
        "source_cte",
        "source_union",
        "temporal_types",
        "temporal_filter",
        "time_grain",
        "computed_dimension",
        "scalar_dimension",
        "arithmetic_dimension",
        "measure_input",
        "typed_aggregates",
        "dimension_only",
        "decimal_semantics",
        "decimal_arithmetic",
        "decimal_ratios",
        "aggregate_scalars",
        "derived_measures",
        "measure_filtering",
        "commerce_metrics",
        "advertising_metrics",
        "average_measures",
        "composite_measures",
    ] {
        let compiled = compile(&request(name)?)?;
        let plan = compiled.logical_plan().clone();
        let response = serde_json::to_value(compiled.response())?;
        let candidate = compiled.emit_doris(&target())?;
        assert_eq!(candidate, compiled.emit_doris(&target())?);
        assert_eq!(candidate.report, compiled.assess_backend(&target()));
        assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
        assert_eq!(candidate.output_schema, compiled.output_schema());
        assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
        assert!(candidate.sql.starts_with("SELECT "));
        for forbidden in [";", "?table?", "METRIC_", "checked_", "Decimal256", "Float"] {
            assert!(!candidate.sql.contains(forbidden), "{name}: {forbidden}");
        }
        assert_eq!(compiled.logical_plan(), &plan);
        assert_eq!(serde_json::to_value(compiled.response())?, response);
        let mut nodes = vec![&plan];
        while let Some(node) = nodes.pop() {
            if let LogicalPlan::TableScan(scan) = node {
                let provider = source_as_provider(&scan.source)?;
                let source = provider.downcast_ref::<SchemaOnlySource>().ok_or("scan")?;
                assert_eq!(source.scan_count(), 0);
            }
            nodes.extend(node.inputs());
        }
    }
    Ok(())
}

#[test]
fn emits_temporal_filter() -> TestResult {
    let compiled = compile(&request("temporal_filter")?)?;
    let candidate = compiled.emit_doris(&target())?;
    assert!(!candidate.sql.contains("2024-"));
    assert!(candidate.sql.contains(">= CAST(? AS DATE)"));
    assert_eq!(candidate.sql.matches("CAST(? AS DATETIME(6))").count(), 2);
    assert_eq!(
        candidate.params,
        [
            ScalarValue::Utf8(Some("America/New_York".into())),
            ScalarValue::Date32(Some(19782)),
            ScalarValue::TimestampMicrosecond(Some(1711944000000000), Some("UTC".into())),
            ScalarValue::TimestampMicrosecond(Some(1711857600000000), Some("UTC".into())),
        ]
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 0), false);
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("lost filter column")?
                .reason,
            Reason::DataLoss
        );
        snapshot.columns.clear();
        snapshot.time_zone = Some("+08:00".into());
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("bad zone")?
                .reason,
            Reason::SettingMismatch
        );
    }
    Ok(())
}

#[test]
fn emits_time_grain() -> TestResult {
    let mut input = request("time_grain")?;
    input.query =
        "SELECT local_week, year_start FROM sales_metrics GROUP BY local_week, year_start".into();
    let compiled = compile(&input)?;
    let candidate = compiled.emit_doris(&target())?;
    assert_eq!(
        candidate.params,
        [ScalarValue::Utf8(Some("America/New_York".into()))]
    );
    assert!(candidate.sql.contains("DATE_TRUNC(CAST(CONVERT_TZ("));
    assert!(candidate.sql.contains(", 'week') AS DATE)"));
    assert!(candidate.sql.contains(", 'year') AS DATETIME(6))"));
    for (grain, result) in [
        (TimeGrain::Week, DataType::Date32),
        (
            TimeGrain::Year,
            DataType::Timestamp(TimeUnit::Microsecond, Some("UTC".into())),
        ),
    ] {
        let detail = candidate
            .report
            .details
            .iter()
            .find(|detail| detail.operation == Operation::DateTrunc(grain))
            .ok_or("missing grain")?;
        assert_eq!(detail.phase, Phase::Row);
        assert_eq!(detail.sources, [(0, 1)]);
        assert_eq!(detail.conditions, [Condition::PreserveNulls]);
        assert_eq!(
            detail.result.as_ref().map(|value| &value.data_type),
            Some(&result)
        );
    }
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|detail| detail.operation == Operation::BusinessDate)
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 0), false);
        compiled.emit_doris(&snapshot)?;
        snapshot.columns.insert((0, 1), false);
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("lost time")?
                .reason,
            Reason::DataLoss
        );
        snapshot.columns.clear();
        snapshot.time_zone = Some("+08:00".into());
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("bad zone")?
                .reason,
            Reason::SettingMismatch
        );
    }
    Ok(())
}

#[test]
fn emits_temporal_types() -> TestResult {
    let compiled = compile(&request("temporal_types")?)?;
    let candidate = compiled.emit_doris(&target())?;
    assert!(candidate.sql.contains("CAST(CONVERT_TZ("));
    assert!(!candidate.sql.contains("America/New_York"));
    assert_eq!(
        candidate.params,
        [ScalarValue::Utf8(Some("America/New_York".into()))]
    );
    let conversion = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::BusinessDate)
        .ok_or("missing business date")?;
    assert_eq!(conversion.sources, [(0, 1)]);
    assert_eq!(conversion.conditions, [Condition::PreserveNulls]);
    assert_eq!(
        conversion.intermediate,
        Some(DataType::Timestamp(
            TimeUnit::Microsecond,
            Some("America/New_York".into())
        ))
    );
    assert_eq!(
        conversion.result.as_ref().map(|value| &value.data_type),
        Some(&DataType::Date32)
    );
    let mut input = request("temporal_types")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace(
            "expr: occurred_at",
            "expr: CASE WHEN recorded_on IS NOT NULL THEN occurred_at END",
        )
        .replace(
            "expr: recorded_on",
            "expr: CASE WHEN occurred_at IS NOT NULL THEN recorded_on END",
        );
    input.query = "SELECT recorded, instant FROM sales_metrics GROUP BY recorded, instant".into();
    let nullable = compile(&input)?.emit_doris(&target())?;
    assert!(nullable.sql.contains("CAST(? AS DATE)"));
    assert!(nullable.sql.contains("CAST(? AS DATETIME(6))"));
    assert_eq!(
        nullable.params,
        [
            ScalarValue::Date32(None),
            ScalarValue::TimestampMicrosecond(None, Some("UTC".into()))
        ]
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.time_zone = Some("-05:00".into());
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("non-UTC session")?
                .reason,
            Reason::SettingMismatch
        );
        snapshot.time_zone = None;
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("missing session")?
                .reason,
            Reason::MissingSetting
        );
        snapshot.time_zone = Some("+00:00".into());
        snapshot.columns.insert((0, 1), false);
        assert_eq!(
            compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("lost precision")?
                .reason,
            Reason::DataLoss
        );
    }
    Ok(())
}

#[test]
fn binds_sources_and_parameters() -> TestResult {
    let mut simple = request("request")?;
    simple.catalog.tables[0].name = "main.shop.sales".into();
    simple.metric_view.definition = simple
        .metric_view
        .definition
        .replace("sales", "main.shop.sales");
    let candidate = compile(&simple)?.emit_doris(&target())?;
    assert!(candidate.sql.contains("FROM `main`.`shop`.`sales`"));
    simple.query = simple.query.replace("AS total", "AS \"we`ird?\"");
    let escaped = compile(&simple)?.emit_doris(&target())?;
    assert!(escaped.sql.contains("AS `we``ird?`"));
    assert!(escaped.params.is_empty());
    for join in ["LEFT JOIN", "INNER JOIN"] {
        let mut input = request("dimension_only")?;
        input.metric_view.definition = input.metric_view.definition.replace("LEFT JOIN", join);
        input.query = input
            .query
            .replace("GROUP BY", "WHERE region = 'x''?;--' GROUP BY");
        let candidate = compile(&input)?.emit_doris(&target())?;
        assert!(candidate.sql.contains(&format!("{join} `customers`")));
        assert!(
            candidate
                .sql
                .contains("t0.`customer_id` = t1.`customer_id`")
        );
        assert!(candidate.sql.contains("UPPER(t1.`region`)"));
        assert!(!candidate.sql.contains("x'"));
        assert_eq!(
            candidate.params,
            [
                ScalarValue::Int64(Some(10)),
                ScalarValue::Int64(Some(-1)),
                ScalarValue::Boolean(Some(true)),
                ScalarValue::Int64(Some(0)),
                ScalarValue::Utf8(Some("x'?;--".into())),
            ]
        );
    }
    Ok(())
}

#[test]
fn lowers_checked_rows() -> TestResult {
    let candidate = compile(&request("measure_input")?)?.emit_doris(&target())?;
    for part in [
        " DIV ",
        " * ",
        "CASE WHEN",
        "COUNT(DISTINCT ",
        "UPPER(",
        "COALESCE(",
    ] {
        assert!(candidate.sql.contains(part), "{part}");
    }
    assert!(!candidate.sql.contains("NULLIF"));
    let division = candidate
        .report
        .details
        .iter()
        .find(|item| item.operation == Operation::IntegerDivision)
        .ok_or("division")?;
    for condition in [
        Condition::ZeroError,
        Condition::OverflowError,
        Condition::Truncate,
    ] {
        assert!(division.conditions.contains(&condition));
    }
    Ok(())
}

#[test]
fn shares_aggregates_by_grain() -> TestResult {
    let mut input = request("composite_measures")?;
    let candidate = compile(&input)?.emit_doris(&target())?;
    assert_eq!(candidate.sql.matches("SUM(").count(), 3);
    assert_eq!(candidate.sql.matches(" * ").count(), 1);
    assert!(candidate.sql.contains(" / NULLIF("));
    assert!(candidate.sql.contains("AS DECIMAL(23,4)"));
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|detail| detail.conditions.contains(&Condition::ZeroNull))
    );
    input.query = "SELECT MEASURE(weighted_price) AS price FROM sales_metrics".into();
    let global = compile(&input)?.emit_doris(&target())?;
    assert!(!global.sql.contains("GROUP BY"));
    assert_eq!(global.sql.matches("SUM(").count(), 2);
    let dimensions = compile(&request("dimension_only")?)?.emit_doris(&target())?;
    assert!(dimensions.sql.contains("GROUP BY"));
    assert!(!dimensions.sql.contains("SUM("));
    let mut counts = request("grouped")?;
    counts.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
    assert!(
        compile(&counts)?
            .emit_doris(&target())?
            .sql
            .contains("COUNT(*)")
    );
    Ok(())
}

#[test]
fn keeps_decimal_types() -> TestResult {
    let mut input = request("decimal_semantics")?;
    input.query = input
        .query
        .replace("GROUP BY", "WHERE cents >= 1.20 GROUP BY");
    let candidate = compile(&input)?.emit_doris(&target())?;
    assert_eq!(
        candidate.params,
        [ScalarValue::Decimal128(Some(120), 22, 2)]
    );
    for part in [
        "ROUND(",
        "DECIMAL(22,2)",
        "DECIMAL(32,3)",
        "SUM(",
        "MIN(",
        "MAX(",
    ] {
        assert!(candidate.sql.contains(part), "{part}");
    }
    let average = compile(&request("average_measures")?)?.emit_doris(&target())?;
    assert_eq!(average.sql.matches("AVG(").count(), 2);
    assert!(average.sql.contains("DECIMAL(26,7)"));
    assert!(average.sql.contains("DECIMAL(23,4)"));
    Ok(())
}

#[test]
fn validates_aggregate_scalars_nullability() -> TestResult {
    let mut input = request("aggregate_scalars")?;
    let candidate = compile(&input)?.emit_doris(&target())?;
    let mut wire = candidate.output_schema.clone();
    wire[1].nullable = true;
    let rows = [vec![None, Some(0), None]];
    assert_eq!(
        candidate.validate_result(&wire, &rows)?,
        candidate.output_schema
    );
    assert!(wire[1].nullable);
    assert_eq!(
        candidate.validate_result(&wire, &[vec![None::<i64>; 3]]),
        Err(DorisResultError::UnexpectedNull { row: 0, column: 1 })
    );
    wire[1].data_type = "decimal(22,3)".into();
    assert_eq!(
        candidate.validate_result(&wire, &rows),
        Err(DorisResultError::ColumnMismatch(1))
    );
    input.metric_view.definition = input.metric_view.definition.replace(
        "COALESCE(ROUND(SUM(amount), 2), 0)",
        "COALESCE(COUNT(amount), COUNT(*))",
    );
    let candidate = compile(&input)?.emit_doris(&target())?;
    let mut wire = candidate.output_schema.clone();
    wire[1].nullable = true;
    assert_eq!(
        candidate.validate_result(&wire, &rows),
        Err(DorisResultError::ColumnMismatch(1))
    );
    Ok(())
}

#[test]
fn emits_measure_filtering() -> TestResult {
    let compiled = compile(&request("measure_filtering")?)?;
    let candidate = compiled.emit_doris(&target())?;
    assert_eq!(candidate.sql.matches("SUM(").count(), 2);
    assert!(candidate.sql.contains("AS agg WHERE "));
    assert!(!candidate.sql.contains("MEASURE("));
    assert_eq!(
        candidate.params,
        [
            ScalarValue::Int64(Some(1)),
            ScalarValue::Int64(Some(100)),
            ScalarValue::Decimal128(Some(5000), 38, 2),
        ]
    );
    let filters = candidate
        .report
        .details
        .iter()
        .filter(|item| item.operation == Operation::Filter)
        .collect::<Vec<_>>();
    assert_eq!(filters.len(), 2);
    assert_eq!(filters[0].phase, Phase::Row);
    assert_eq!(filters[1].phase, Phase::PostAggregate);
    assert_eq!(filters[1].sources, [(0, 1), (0, 2)]);
    assert_eq!(filters[1].outputs, ["category", "total"]);
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|item| item.operation == Operation::Ratio && item.phase == Phase::PostAggregate)
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 2), false);
        let error = compiled
            .emit_doris(&snapshot)
            .err()
            .ok_or("unexpected SQL")?;
        assert_eq!(error.reason, Reason::DataLoss);
    }
    Ok(())
}

#[test]
fn emits_source_union() -> TestResult {
    let mut input = request("source_union")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("AS net FROM", "AS net, quantity FROM")
        .replace("views FROM", "views, clicks FROM")
        .replace("dimensions:", "filter: net > -10\ndimensions:");
    let all = compile(&input)?;
    let candidate = all.emit_doris(&target())?;
    assert!(candidate.sql.contains("`items` AS t0"));
    assert!(candidate.sql.contains(" UNION ALL "));
    assert!(candidate.sql.contains("`ad_events` AS t1"));
    assert!(!candidate.sql.contains("`clicks`"));
    assert_eq!(
        candidate.params,
        [0, 1, -10].map(|value| ScalarValue::Int64(Some(value)))
    );
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|detail| detail.operation == Operation::UnionAll)
    );
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|detail| detail.operation == Operation::Sum && detail.sources == [(0, 2), (1, 1)])
    );
    input.metric_view.definition = input.metric_view.definition.replace("UNION ALL", "UNION");
    let distinct = compile(&input)?;
    let candidate = distinct.emit_doris(&target())?;
    assert!(candidate.sql.contains(" UNION DISTINCT "));
    assert!(candidate.sql.contains("`clicks`"));
    assert!(
        candidate
            .report
            .details
            .iter()
            .any(|detail| detail.operation == Operation::UnionDistinct
                && detail.conditions.contains(&Condition::ExactDistinct))
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.approximate_distinct_only = true;
        all.emit_doris(&snapshot)?;
        let error = distinct
            .emit_doris(&snapshot)
            .err()
            .ok_or("accepted approximate row deduplication")?;
        assert_eq!(error.reason, Reason::LossyOperation);
        snapshot.approximate_distinct_only = false;
        for key in [(0, 3), (1, 2)] {
            snapshot.columns.insert(key, false);
            all.emit_doris(&snapshot)?;
            let error = distinct
                .emit_doris(&snapshot)
                .err()
                .ok_or("lost distinct key")?;
            assert_eq!(error.reason, Reason::DataLoss);
            snapshot.columns.remove(&key);
        }
        for key in [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 3)] {
            snapshot.columns.insert(key, false);
            let error = all.emit_doris(&snapshot).err().ok_or("lost input")?;
            assert_eq!(error.reason, Reason::DataLoss);
            snapshot.columns.remove(&key);
        }
    }
    let mut joined = request("source_cte")?;
    joined.metric_view.definition = joined.metric_view.definition.replace(
        "\ndimensions:",
        "\n  UNION ALL SELECT peer.group_id, peer.net, base.net AS other FROM peers peer JOIN eligible base ON peer.group_id = base.group_id\ndimensions:",
    );
    let candidate = compile(&joined)?.emit_doris(&target())?;
    assert!(
        candidate
            .sql
            .contains("`items` AS t2 INNER JOIN `items` AS t3")
    );
    Ok(())
}

#[test]
fn emits_source_cte() -> TestResult {
    let compiled = compile(&request("source_cte")?)?;
    let candidate = compiled.emit_doris(&target())?;
    assert!(
        candidate
            .sql
            .contains("`items` AS t0 LEFT JOIN `items` AS t1 ON t0.`bucket` = t1.`bucket`")
    );
    assert!(candidate.sql.contains("t0.`price` AS v0, t1.`price` AS v1"));
    assert!(!candidate.sql.contains("eligible"));
    assert_eq!(
        candidate.params,
        [0, 10, 0].map(|value| ScalarValue::Int64(Some(value)))
    );
    assert_eq!(
        candidate
            .report
            .details
            .iter()
            .filter(|detail| detail.operation == Operation::Scan(0))
            .count(),
        2
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 2), false);
        compiled.emit_doris(&snapshot)?;
        for key in [(0, 0), (0, 1), (0, 3)] {
            snapshot.columns.insert(key, false);
            let error = compiled.emit_doris(&snapshot).err().ok_or("lost column")?;
            assert_eq!(error.reason, Reason::DataLoss);
            snapshot.columns.remove(&key);
        }
    }
    Ok(())
}

#[test]
fn emits_derived_tables() -> TestResult {
    let mut input = request("derived_tables")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace(") AS matched", ") AS matched WHERE matched.price > -10");
    let compiled = compile(&input)?;
    let candidate = compiled.emit_doris(&target())?;
    let (joined, filtered) = candidate.sql.split_once(" WHERE ").ok_or("missing WHERE")?;
    assert!(
        joined.contains(
            "`items` AS t0 LEFT JOIN `ad_events` AS t1 ON t0.`bucket` = t1.`region` AND "
        )
    );
    assert!(joined.contains("t1.`channel`"));
    assert!(filtered.contains("t0.`cost`"));
    assert!(filtered.contains("t0.`price`"));
    assert!(!filtered.contains("t1.`channel`"));
    assert_eq!(
        candidate.params,
        [2, 100, 0, -10].map(|value| ScalarValue::Int64(Some(value)))
    );
    let join = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::LeftJoin)
        .ok_or("join")?;
    assert_eq!(join.sources, [(0, 0), (1, 0)]);
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 3), false);
        compiled.emit_doris(&snapshot)?;
        for key in [(0, 0), (1, 0), (0, 1), (1, 3)] {
            snapshot.columns.insert(key, false);
            let error = compiled.emit_doris(&snapshot).err().ok_or("lost column")?;
            assert_eq!(error.reason, Reason::DataLoss);
            snapshot.columns.remove(&key);
        }
    }
    Ok(())
}

#[test]
fn emits_derived_measures() -> TestResult {
    let compiled = compile(&request("derived_measures")?)?;
    let candidate = compiled.emit_doris(&target())?;
    assert_eq!(candidate.sql.matches("SUM(").count(), 2);
    assert!(!candidate.sql.to_ascii_uppercase().contains("MEASURE("));
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    let sums = candidate
        .report
        .details
        .iter()
        .filter(|detail| detail.operation == Operation::Sum)
        .collect::<Vec<_>>();
    assert_eq!(sums.len(), 2);
    for sum in sums {
        assert!(sum.outputs.iter().any(|name| name == "profit"));
        assert!(sum.outputs.iter().any(|name| name == "margin"));
    }
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut snapshot = target();
        snapshot.policy = policy;
        snapshot.columns.insert((0, 2), false);
        let error = compiled
            .emit_doris(&snapshot)
            .err()
            .ok_or("unexpected SQL")?;
        assert_eq!(error.reason, Reason::DataLoss);
    }
    Ok(())
}

#[test]
fn emits_aggregate_scalars() -> TestResult {
    use datafusion::arrow::datatypes::DataType;
    let candidate = compile(&request("aggregate_scalars")?)?.emit_doris(&target())?;
    for operation in [
        Operation::Case,
        Operation::Coalesce,
        Operation::Multiply,
        Operation::Round,
        Operation::Ratio,
    ] {
        assert!(candidate.report.details.iter().any(|detail| detail.phase == Phase::PostAggregate && detail.operation == operation));
    }
    assert_eq!(candidate.sql.matches("SUM(").count(), 1);
    assert_eq!(candidate.sql.matches("ROUND(").count(), 2);
    assert_eq!(
        candidate.params,
        [
            ScalarValue::Int64(Some(100)),
            ScalarValue::Decimal128(Some(0), 22, 2),
            ScalarValue::Decimal128(Some(2000), 22, 3),
            ScalarValue::Decimal128(None, 22, 3),
        ]
    );
    let mut input = request("aggregate_scalars")?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "ROUND(100 * (MAX(amount) / SUM(amount)), 2)",
        "ROUND(MAX(amount), 2) + 1",
    );
    let candidate = compile(&input)?.emit_doris(&target())?;
    let maximum = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::Max)
        .ok_or("缺少 MAX")?;
    assert_eq!(
        maximum.result.as_ref().ok_or("缺少类型")?.data_type,
        DataType::Decimal128(12, 3)
    );
    Ok(())
}

#[test]
fn emits_decimal_ratios() -> TestResult {
    use datafusion::arrow::datatypes::DataType;
    let candidate = compile(&request("decimal_ratios")?)?.emit_doris(&target())?;
    let ratio = candidate
        .report
        .details
        .iter()
        .find(|detail| detail.operation == Operation::Ratio)
        .ok_or("缺失比例")?;
    assert_eq!(ratio.phase, Phase::PostAggregate);
    assert_eq!(ratio.inputs[0].data_type, DataType::Decimal128(23, 3));
    assert_eq!(ratio.inputs[1].data_type, DataType::Decimal128(22, 3));
    assert_eq!(ratio.intermediate, Some(DataType::Decimal256(76, 3)));
    assert_eq!(
        ratio.result.as_ref().ok_or("结果")?.data_type,
        DataType::Decimal128(38, 6)
    );
    for condition in [
        Condition::PreserveNulls,
        Condition::ZeroNull,
        Condition::HalfAwayFromZero,
        Condition::OverflowError,
    ] {
        assert!(ratio.conditions.contains(&condition));
    }
    assert_eq!(candidate.sql.matches("SUM(").count(), 2);
    assert!(candidate.sql.contains("enable_decimal256=true"));
    assert!(candidate.sql.contains("DECIMAL(44,6)"));
    assert!(candidate.sql.contains("NULLIF("));
    assert!(candidate.sql.contains("DECIMAL(38,6)"));
    Ok(())
}

#[test]
fn emits_decimal_arithmetic() -> TestResult {
    use datafusion::arrow::datatypes::DataType;
    let candidate = compile(&request("decimal_arithmetic")?)?.emit_doris(&target())?;
    let details = &candidate.report.details;
    let product = details
        .iter()
        .find(|detail| {
            detail.phase == Phase::Row
                && detail.operation == Operation::Multiply
                && detail.inputs[1].data_type == DataType::Int64
        })
        .ok_or("缺失行级乘法")?;
    assert_eq!(product.inputs[0].data_type, DataType::Decimal128(12, 3));
    assert_eq!(product.intermediate, Some(DataType::Decimal256(12, 3)));
    assert_eq!(
        product.result.as_ref().ok_or("结果")?.data_type,
        DataType::Decimal128(31, 3)
    );
    assert!(product.conditions.contains(&Condition::OverflowError));
    assert!(
        details
            .iter()
            .any(|detail| detail.operation == Operation::Round)
    );
    assert!(
        details
            .iter()
            .any(|detail| detail.operation == Operation::Subtract)
    );
    assert!(candidate.sql.contains("DECIMAL(19,0)"));
    assert!(candidate.sql.contains("DECIMAL(31,3)"));
    assert!(!candidate.sql.contains("LARGEINT"));
    assert!(
        candidate
            .params
            .contains(&ScalarValue::Decimal128(Some(85), 2, 2))
    );
    Ok(())
}

#[test]
fn orders_nulls_before_limit() -> TestResult {
    let mut input = request("dimension_only")?;
    input.query.push_str(" DESC LIMIT 3");
    let sql = compile(&input)?.emit_doris(&target())?.sql;
    assert!(sql.ends_with(
        "ORDER BY `market` IS NULL ASC, `market` ASC, `bucket` IS NULL DESC, `bucket` DESC LIMIT 3"
    ));
    input.query = input.query.replace(
        "market, bucket DESC",
        "market NULLS FIRST, bucket DESC NULLS LAST",
    );
    let sql = compile(&input)?.emit_doris(&target())?.sql;
    assert!(sql.ends_with(
        "ORDER BY `market` IS NULL DESC, `market` ASC, `bucket` IS NULL ASC, `bucket` DESC LIMIT 3"
    ));
    Ok(())
}

#[test]
fn checks_each_integer_step() -> TestResult {
    let mut input = request("arithmetic_dimension")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("net / 10", "((net + 5) / (net - 3)) % 2");
    let candidate = compile(&input)?.emit_doris(&target())?;
    assert!(candidate.sql.contains("SET_VAR(enable_strict_cast=true)"));
    assert_eq!(candidate.sql.matches("ASSERT_TRUE(").count(), 2);
    assert!(candidate.sql.matches("AS LARGEINT").count() >= 8);
    assert_eq!(candidate.sql.matches('?').count(), candidate.params.len());
    assert_eq!(
        &candidate.params[..4],
        &[5, 3, 2, -1].map(|value| ScalarValue::Int64(Some(value)))
    );
    Ok(())
}

#[test]
fn validates_only_direct_count_outputs() -> TestResult {
    let mut input = request("grouped")?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "COUNT(*)}",
        "COUNT(*)}, {name: diff, expr: COUNT(*) - COUNT(amount)}",
    );
    input.query = "SELECT MEASURE(orders) AS first_count, MEASURE(diff) AS buyers, MEASURE(orders) AS other_count FROM sales_metrics".into();
    let candidate = compile(&input)?.emit_doris(&target())?;
    let mut wire = candidate.output_schema.clone();
    wire[0].nullable = true;
    wire[2].nullable = true;
    let rows = [vec![Some(3), Some(0), Some(3)]];
    assert_eq!(
        candidate.validate_result(&wire, &rows)?,
        candidate.output_schema
    );
    assert!(wire[0].nullable);
    let invalid = [rows[0].clone(), vec![Some(3), Some(0), None]];
    for schema in [&wire, &candidate.output_schema] {
        assert_eq!(
            candidate.validate_result(schema, &invalid),
            Err(DorisResultError::UnexpectedNull { row: 1, column: 2 })
        );
    }
    assert_eq!(
        candidate.validate_result(&wire, &[vec![Some(3)]]),
        Err(DorisResultError::RowWidth(0))
    );
    assert_eq!(
        candidate.validate_result(&wire[..2], &rows),
        Err(DorisResultError::ColumnCount)
    );
    wire[1].nullable = true;
    assert_eq!(
        candidate.validate_result(&wire, &rows),
        Err(DorisResultError::ColumnMismatch(1))
    );
    wire[1].nullable = false;
    wire.swap(0, 2);
    assert!(candidate.validate_result(&wire, &rows).is_err());
    wire.swap(0, 2);
    wire[0].data_type = "utf8".into();
    assert!(candidate.validate_result(&wire, &rows).is_err());
    Ok(())
}

#[test]
fn rejects_lossy_business_metrics() -> TestResult {
    for (model, amount) in [
        ("commerce_metrics", "unit_price"),
        ("advertising_metrics", "spend"),
    ] {
        let input = request(model)?;
        let compiled = compile(&input)?;
        let index = input.catalog.tables[0]
            .columns
            .iter()
            .position(|column| column.name == amount)
            .ok_or("missing amount")?;
        for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
            let mut snapshot = target();
            snapshot.policy = policy;
            snapshot.columns.insert((0, index), false);
            let error = compiled.emit_doris(&snapshot).err().ok_or("lost amount")?;
            assert_eq!(error.reason, Reason::DataLoss);
            if model == "commerce_metrics" {
                snapshot.columns.clear();
                snapshot.approximate_distinct_only = true;
                let error = compiled
                    .emit_doris(&snapshot)
                    .err()
                    .ok_or("approximation")?;
                assert_eq!(error.reason, Reason::LossyOperation);
            }
        }
    }
    Ok(())
}

#[test]
fn rejects_blocked_targets() -> TestResult {
    let compiled = compile(&request("typed_aggregates")?)?;
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        for reason in [
            Reason::UnknownEngine,
            Reason::UnknownBuild,
            Reason::MissingSetting,
            Reason::SettingMismatch,
            Reason::LossyOperation,
            Reason::DataLoss,
        ] {
            let mut snapshot = target();
            snapshot.policy = policy;
            match reason {
                Reason::UnknownEngine => snapshot.engine = Engine::Druid,
                Reason::UnknownBuild => snapshot.build = None,
                Reason::MissingSetting => snapshot.time_zone = None,
                Reason::SettingMismatch => snapshot.time_zone = Some("+08:00".into()),
                Reason::LossyOperation => snapshot.approximate_distinct_only = true,
                _ => {
                    snapshot.grain.insert(0, false);
                }
            }
            let error = compiled
                .emit_doris(&snapshot)
                .err()
                .ok_or("unexpected SQL")?;
            assert_eq!(error.reason, reason);
            assert_eq!(*error.report, compiled.assess_backend(&snapshot));
        }
    }
    Ok(())
}
