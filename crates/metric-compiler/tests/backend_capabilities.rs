use std::sync::Arc;

use datafusion::arrow::array::Int64Array;
use datafusion::arrow::datatypes::DataType;
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use datafusion::datasource::{MemTable, source_as_provider};
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::SessionContext;
use metric_compiler::backend::*;
use metric_compiler::contract::{CompileRequest, SEMANTIC_PROFILE};
use metric_compiler::{ErrorCode, SchemaOnlySource, Stage, compile, compile_with_source};

type TestResult<Value = ()> = Result<Value, Box<dyn std::error::Error>>;

fn request(name: &str) -> TestResult<CompileRequest> {
    let path = format!(
        "{}/../metric-cli/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Ok(CompileRequest::from_json(&std::fs::read(path)?)?)
}

fn doris() -> BackendTarget {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
    target.time_zone = Some("+00:00".into());
    target
}

fn detail(report: &CapabilityReport, operation: Operation) -> TestResult<&Detail> {
    report
        .details
        .iter()
        .find(|entry| entry.operation == operation)
        .ok_or_else(|| format!("缺少 {operation:?}").into())
}

#[test]
fn assesses_compiled_queries_without_scanning_or_mutating() -> TestResult {
    for table in [false, true] {
        let mut input = request("composite_measures")?;
        if table {
            input.metric_view.definition = input
                .metric_view
                .definition
                .replace("SELECT bucket, price, quantity, cost FROM items", "items");
        }
        let compiled = compile(&input)?;
        let plan = compiled.logical_plan().clone();
        let before = serde_json::to_value(compiled.response())?;
        let report = compiled.assess_backend(&doris());
        assert_eq!(report.semantic_profile, SEMANTIC_PROFILE);
        assert_eq!(report.target, doris());
        assert_eq!(report, compiled.assess_backend(&doris()));
        assert_eq!(compiled.logical_plan(), &plan);
        assert_eq!(before, serde_json::to_value(compiled.response())?);
        assert_eq!(before["diagnostics"], serde_json::json!([]));
        assert!(matches!(report.details[0].operation, Operation::Scan(0)));
        let mut nodes = vec![compiled.logical_plan()];
        let mut sources = 0;
        while let Some(node) = nodes.pop() {
            if let LogicalPlan::TableScan(scan) = node {
                let provider = source_as_provider(&scan.source)?;
                let source = provider
                    .downcast_ref::<SchemaOnlySource>()
                    .ok_or("来源错误")?;
                assert_eq!(source.scan_count(), 0);
                sources += 1;
            }
            nodes.extend(node.inputs());
        }
        assert_eq!(sources, 1);
        input.query = "SELECT MEASURE(missing) AS price FROM sales_metrics".into();
        let error = compile(&input).err().ok_or("未知度量被接受")?;
        assert_eq!(
            (error.code, error.stage, error.path.as_str()),
            (ErrorCode::InvalidMeasure, Stage::QueryBind, "/query")
        );
    }
    Ok(())
}

#[test]
fn distinguishes_checked_division_from_aggregate_ratios() -> TestResult {
    let row = compile(&request("arithmetic_dimension")?)?.assess_backend(&doris());
    let division = detail(&row, Operation::IntegerDivision)?;
    assert_eq!(division.phase, Phase::Row);
    assert_eq!(division.rule, Some("integer_division"));
    assert_eq!(division.candidate, Some(Candidate::Rewrite));
    for condition in [
        Condition::OverflowError,
        Condition::ZeroError,
        Condition::Truncate,
    ] {
        assert!(division.conditions.contains(&condition));
    }
    let report = compile(&request("composite_measures")?)?.assess_backend(&doris());
    let sums: Vec<_> = report
        .details
        .iter()
        .filter(|entry| entry.operation == Operation::Sum)
        .collect();
    assert_eq!(sums.len(), 3);
    assert_eq!(sums[0].outputs, ["profit", "price"]);
    assert_eq!(sums[0].phase, Phase::Aggregate);
    assert_eq!(
        detail(&report, Operation::Multiply)?.outputs,
        sums[0].outputs
    );
    let ratio = detail(&report, Operation::Ratio)?;
    assert_eq!(ratio.phase, Phase::PostAggregate);
    assert_eq!(ratio.rule, None);
    assert_eq!(ratio.outputs, ["price"]);
    assert!(ratio.conditions.contains(&Condition::ZeroNull));
    assert!(ratio.conditions.contains(&Condition::HalfAwayFromZero));
    assert_eq!(
        ratio.result,
        Some(ValueType {
            data_type: DataType::Decimal128(23, 4),
            nullable: true
        })
    );
    assert!(
        ratio
            .inputs
            .iter()
            .all(|input| input.data_type == DataType::Int64)
    );
    assert_eq!(ratio.inputs.len(), 2);
    assert!(!report.reasons.contains(&Reason::UnknownOperator));
    let mut repeated = request("composite_measures")?;
    repeated.query = "SELECT MEASURE(weighted_price) AS first_price, MEASURE(weighted_price) AS second_price FROM sales_metrics".into();
    let shared = compile(&repeated)?.assess_backend(&doris());
    let mut count = 0;
    for entry in &shared.details {
        if entry.operation == Operation::Sum {
            assert_eq!(entry.outputs, ["first_price", "second_price"]);
            count += 1;
        }
    }
    assert_eq!(count, 2);
    repeated.metric_view.definition = repeated
        .metric_view
        .definition
        .replace("SUM(price * quantity) - SUM(cost)", "MAX(cost)");
    assert_eq!(shared, compile(&repeated)?.assess_backend(&doris()));
    Ok(())
}

#[test]
fn scopes_doris_hints_to_matching_evidence() -> TestResult {
    let mut input = request("composite_measures")?;
    for (order, ascending, first, rule) in [
        ("ASC", true, false, Some("null_sort")),
        ("DESC", false, true, None),
        ("DESC NULLS LAST", false, false, None),
        ("ASC NULLS FIRST", true, true, None),
    ] {
        input.query = format!(
            "SELECT category, MEASURE(profit) AS profit FROM sales_metrics GROUP BY category ORDER BY profit {order} LIMIT 1"
        );
        let plan = compile(&input)?;
        let report = plan.assess_backend(&doris());
        let sort = detail(
            &report,
            Operation::Sort {
                ascending,
                nulls_first: first,
            },
        )?;
        assert_eq!(sort.rule, rule);
        assert_eq!(sort.outputs, ["profit"]);
        assert_eq!(report.conclusion, Conclusion::Unverified);
        if rule.is_some() {
            assert_eq!(sort.evidence, Evidence::ProbeOnly);
            assert_eq!(sort.candidate, Some(Candidate::Rewrite));
        }
        for (engine, build, zone, reason) in [
            (
                Engine::Doris,
                Some("4.1.3"),
                Some("+00:00"),
                Reason::UnknownBuild,
            ),
            (Engine::Doris, None, Some("+00:00"), Reason::UnknownBuild),
            (
                Engine::Doris,
                doris().build.as_deref(),
                None,
                Reason::MissingSetting,
            ),
            (
                Engine::Doris,
                doris().build.as_deref(),
                Some("UTC"),
                Reason::SettingMismatch,
            ),
            (Engine::Druid, None, None, Reason::UnknownEngine),
            (Engine::PrestoDb, None, None, Reason::UnknownEngine),
        ] {
            let target = BackendTarget {
                engine,
                build: build.map(String::from),
                time_zone: zone.map(String::from),
                ..doris()
            };
            let unknown = plan.assess_backend(&target);
            assert!(unknown.reasons.contains(&reason));
            assert!(unknown.details.iter().all(|entry| entry.rule.is_none()));
            assert_eq!(unknown.conclusion, Conclusion::Unverified);
        }
    }
    Ok(())
}

#[test]
fn tracks_required_columns_and_query_shape() -> TestResult {
    let mut input = request("dimension_only")?;
    input.query = input
        .query
        .replace("GROUP BY", "WHERE bucket >= 0 GROUP BY")
        + " LIMIT 2";
    input.catalog.tables.swap(0, 1);
    let report = compile(&input)?.assess_backend(&doris());
    assert_eq!(report.details[0].operation, Operation::Scan(1));
    assert_eq!(
        detail(&report, Operation::Scan(1))?.sources,
        [(1, 0), (1, 1), (1, 2)]
    );
    assert_eq!(
        detail(&report, Operation::Scan(0))?.sources,
        [(0, 0), (0, 1)]
    );
    let join = detail(&report, Operation::LeftJoin)?;
    assert_eq!(join.sources, [(0, 0), (1, 0)]);
    let upper = detail(&report, Operation::Upper)?;
    assert_eq!(upper.sources, [(0, 1)]);
    assert!(upper.inputs[0].nullable);
    assert_eq!(upper.outputs, ["market"]);
    let filters: Vec<_> = report
        .details
        .iter()
        .filter(|entry| entry.operation == Operation::Filter)
        .collect();
    assert_eq!(filters.len(), 3);
    assert_eq!(filters[0].sources, [(1, 2)]);
    assert_eq!(filters[1].sources, [(1, 1)]);
    assert_eq!(filters[2].sources, [(1, 1)]);
    assert!(detail(&report, Operation::Sum).is_err());
    assert_eq!(
        report.details.last().ok_or("空报告")?.operation,
        Operation::Limit(2)
    );
    assert!(!report.reasons.contains(&Reason::UnknownLineage));
    assert!(!report.reasons.contains(&Reason::UnknownOperator));
    let mut target = doris();
    target.columns.insert((0, 1), false);
    input.query = "SELECT bucket FROM sales_metrics GROUP BY bucket".into();
    let compiled = compile(&input)?;
    assert_eq!(
        compiled.assess_backend(&target).conclusion,
        Conclusion::Unverified
    );
    target.columns.insert((0, 0), false);
    assert_eq!(
        compiled.assess_backend(&target).conclusion,
        Conclusion::DataLoss
    );
    Ok(())
}

#[test]
fn preserves_decimal_contracts_across_stages() -> TestResult {
    for (precision, scale, total, mean) in [(22, 3, (32, 3), (26, 7)), (38, 38, (38, 38), (38, 38))]
    {
        let tag = format!("decimal({precision},{scale})");
        let mut input = request("decimal_semantics")?;
        input.catalog.tables[0].columns[0].data_type = tag.clone();
        let report = compile(&input)?.assess_backend(&doris());
        let round = detail(&report, Operation::Round)?;
        assert_eq!(
            round.result.as_ref().ok_or("ROUND")?.data_type,
            DataType::Decimal128(precision, 2)
        );
        assert!(round.conditions.contains(&Condition::HalfAwayFromZero));
        let mut averages = request("average_measures")?;
        averages.catalog.tables[0].columns[1].data_type = tag;
        let averages = compile(&averages)?.assess_backend(&doris());
        for (entry, expected, guard) in [
            (detail(&report, Operation::Sum)?, total, scale),
            (detail(&averages, Operation::Average)?, mean, scale + 1),
        ] {
            assert_eq!(
                entry.inputs[0].data_type,
                DataType::Decimal128(precision, scale)
            );
            assert_eq!(entry.intermediate, Some(DataType::Decimal256(76, guard)));
            assert_eq!(
                entry.result,
                Some(ValueType {
                    data_type: DataType::Decimal128(expected.0, expected.1),
                    nullable: true
                })
            );
            assert!(entry.conditions.contains(&Condition::EmptyNull));
            assert_eq!(entry.evidence, Evidence::Unverified);
        }
        let integer = averages
            .details
            .iter()
            .find(|entry| {
                entry.operation == Operation::Average
                    && entry.inputs[0].data_type == DataType::Int64
            })
            .ok_or("整数均值")?;
        assert_eq!(
            integer.result.as_ref().ok_or("AVG")?.data_type,
            DataType::Decimal128(23, 4)
        );
    }
    Ok(())
}

#[test]
fn distinguishes_lost_inputs_from_lossy_operations() -> TestResult {
    let mut input = request("typed_aggregates")?;
    let strings = compile(&input)?.assess_backend(&doris());
    assert_eq!(detail(&strings, Operation::CountDistinct)?.rule, None);
    input.metric_view.definition = input.metric_view.definition.replace("UPPER(area)", "net");
    let compiled = compile(&input)?;
    let distinct = compiled.assess_backend(&doris());
    assert_eq!(
        detail(&distinct, Operation::CountDistinct)?.rule,
        Some("count_distinct")
    );
    let mut target = doris();
    target.approximate_distinct_only = true;
    let report = compiled.assess_backend(&target);
    assert_eq!(report.conclusion, Conclusion::Unsupported);
    assert!(report.reasons.contains(&Reason::LossyOperation));
    assert!(report.reasons.contains(&Reason::PolicyBlocked));
    let druid = BackendTarget {
        engine: Engine::Druid,
        ..target.clone()
    };
    assert_eq!(
        compiled.assess_backend(&druid).conclusion,
        Conclusion::Unverified
    );
    target.policy = Policy::AllowLocal;
    assert_eq!(
        compiled.assess_backend(&target).conclusion,
        Conclusion::Unverified
    );
    for table in 0..2 {
        target.grain.insert(table, true);
        target.readable.insert(table, true);
        for column in 0..input.catalog.tables[table].columns.len() {
            target.columns.insert((table, column), true);
        }
    }
    let local = compiled.assess_backend(&target);
    assert_eq!(local.conclusion, Conclusion::Unverified);
    assert_eq!(
        detail(&local, Operation::CountDistinct)?.candidate,
        Some(Candidate::Local)
    );
    assert!(local.reasons.contains(&Reason::UnverifiedLocal));
    target.readable.insert(1, false);
    assert_eq!(
        compiled.assess_backend(&target).conclusion,
        Conclusion::Unsupported
    );
    target.columns.insert((0, 1), false);
    assert_eq!(
        compiled.assess_backend(&target).conclusion,
        Conclusion::DataLoss
    );
    for policy in [Policy::RemoteOnly, Policy::AllowLocal] {
        let mut target = BackendTarget { policy, ..doris() };
        let decimal = compile(&request("decimal_semantics")?)?;
        target.columns.insert((0, 0), false);
        assert_eq!(
            decimal.assess_backend(&target).conclusion,
            Conclusion::DataLoss
        );
        let mut ratio = request("composite_measures")?;
        ratio.query = "SELECT MEASURE(weighted_price) AS price FROM sales_metrics".into();
        target.columns.insert((0, 3), false);
        assert_eq!(
            compile(&ratio)?.assess_backend(&target).conclusion,
            Conclusion::DataLoss
        );
        ratio.metric_view.definition = ratio
            .metric_view
            .definition
            .replace("filter: cost >= 0\n", "");
        let report = compile(&ratio)?.assess_backend(&target);
        assert_eq!(report.conclusion, Conclusion::Unverified);
        assert!(report.reasons.contains(&Reason::MissingSourceFact));
        assert_eq!(
            detail(&report, Operation::Scan(0))?.sources,
            [(0, 1), (0, 2)]
        );
        ratio.metric_view.definition =
            "version: 0.1\nsource: items\nmeasures: [{name: weighted_price, expr: COUNT(*)}]\n"
                .into();
        target.grain.insert(0, false);
        let counts = compile(&ratio)?.assess_backend(&target);
        assert_eq!(counts.conclusion, Conclusion::DataLoss);
        assert!(detail(&counts, Operation::Scan(0))?.sources.is_empty());
        assert!(
            detail(&counts, Operation::CountAll)?
                .conditions
                .contains(&Condition::EmptyZero)
        );
    }
    Ok(())
}

#[tokio::test]
async fn keeps_weighted_price_results_and_compile_contract() -> TestResult {
    let batch = RecordBatch::try_from_iter_with_nullable([
        (
            "bucket",
            Arc::new(Int64Array::from(vec![1, 1, 2, 2])) as _,
            false,
        ),
        (
            "price",
            Arc::new(Int64Array::from(vec![10, 20, 5, 100])) as _,
            true,
        ),
        (
            "quantity",
            Arc::new(Int64Array::from(vec![1, 2, 7, 10])) as _,
            true,
        ),
        (
            "cost",
            Arc::new(Int64Array::from(vec![4, 9, 10, -1])) as _,
            false,
        ),
    ])?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut input = request("composite_measures")?;
    let price = |coefficient| ScalarValue::Decimal128(coefficient, 23, 4);
    let integer = |value| ScalarValue::Int64(Some(value));
    for (index, expected) in [
        vec![
            vec![integer(1), integer(37), price(Some(166667))],
            vec![integer(2), integer(25), price(Some(50000))],
        ],
        vec![vec![price(Some(85000))]],
        vec![vec![price(None)]],
    ]
    .into_iter()
    .enumerate()
    {
        if index == 2 {
            input.metric_view.definition = input
                .metric_view
                .definition
                .replace("/ SUM(quantity)", "/ (SUM(quantity) - SUM(quantity))");
        }
        let compiled = compile_with_source(&input, table.clone())?;
        let execute = || async {
            let batches = SessionContext::new()
                .execute_logical_plan(compiled.logical_plan().clone())
                .await?
                .collect()
                .await?;
            let mut rows = Vec::new();
            for batch in batches {
                for row in 0..batch.num_rows() {
                    let mut values = Vec::new();
                    for column in batch.columns() {
                        values.push(ScalarValue::try_from_array(column, row)?);
                    }
                    rows.push(values);
                }
            }
            TestResult::Ok(rows)
        };
        assert_eq!(execute().await?, expected);
        assert_eq!(
            compiled.assess_backend(&doris()).conclusion,
            Conclusion::Unverified
        );
        assert_eq!(execute().await?, expected);
        input.query = "SELECT MEASURE(weighted_price) AS price FROM sales_metrics".into();
    }
    Ok(())
}
