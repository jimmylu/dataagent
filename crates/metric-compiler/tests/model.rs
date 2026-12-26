use datafusion::datasource::source_as_provider;
use datafusion::logical_expr::LogicalPlan;
use metric_compiler::contract::CompileRequest;
use metric_compiler::{ErrorCode, ModelInput, SchemaOnlySource, Stage, compile, validate_model};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn source_lineage() -> TestResult {
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/derived_measures.json"
    ))?;
    let mut graph = |source: &str| {
        request.metric_view.definition =
            format!("version: 0.1\nsource: {source}\nmeasures: [{{name: rows, expr: COUNT(*)}}]\n");
        validate_model(ModelInput::from(&request))?.lineage()
    };
    let joined = graph(
        "WITH entries AS (SELECT bucket, amount FROM sales WHERE bucket > 1) SELECT lhs.amount AS first_value, rhs.amount AS second_value FROM entries lhs JOIN entries rhs ON lhs.bucket = rhs.bucket",
    )?;
    let edges = joined.dependencies;
    assert!(edges["source/column/first_value"].contains("source/left/column/amount"));
    assert!(edges["source/column/second_value"].contains("source/right/column/amount"));
    assert!(edges["source/rows"].contains("source/right/column/bucket"));
    assert!(edges["source/left/rows"].contains("source/left/left/column/bucket"));
    assert!(edges["measure/rows"].contains("model/rows"));
    let union = graph("SELECT amount, cost FROM sales UNION ALL SELECT cost, amount FROM sales")?;
    let inputs = &union.dependencies["source/column/amount"];
    assert!(inputs.contains("source/right/column/cost"));
    assert!(!inputs.contains("source/right/column/amount"));
    Ok(())
}

#[test]
fn model_lineage() -> TestResult {
    let request = CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/derived_measures.json"
    ))?;
    let model = validate_model(ModelInput::from(&request))?;
    let mut graph = model.lineage()?;
    model.trace_query(&mut graph, "report", "SELECT category, MEASURE(margin) AS cost FROM sales_metrics WHERE category > 0 GROUP BY category HAVING MEASURE(revenue) > 1 ORDER BY cost")?;
    let edges = graph.dependencies;
    assert!(edges["measure/margin"].contains("measure/profit"));
    assert!(!edges["measure/margin"].contains("measure/cost"));
    assert!(edges["measure/profit"].contains("measure/cost"));
    assert!(edges["measure/cost"].contains("source/column/cost"));
    assert!(edges["query/report/output/cost"].contains("measure/margin"));
    assert!(edges["query/report/having"].contains("measure/revenue"));
    assert!(edges["query/report/where"].contains("dimension/category"));
    assert!(edges["query/report/group"].contains("dimension/category"));
    assert!(edges["query/report/order"].contains("query/report/output/cost"));
    let inventory = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/inventory_snapshots.json"
    ))?;
    let model = validate_model(ModelInput::from(&inventory))?;
    let mut graph = model.lineage()?;
    model.trace_query(&mut graph, "regions", &inventory.query)?;
    assert!(graph.dependencies["model/filter"].contains("source/column/approved"));
    let inputs = &graph.dependencies["query/regions/output/units"];
    for field in [
        "measure/stock",
        "dimension/warehouse",
        "dimension/snapshot_day",
    ] {
        assert!(inputs.contains(field));
    }
    Ok(())
}

#[test]
fn validated_model_reuse() -> TestResult {
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/derived_measures.json"
    ))?;
    let model = validate_model(ModelInput {
        input_dialect: &request.input_dialect,
        semantic_profile: &request.semantic_profile,
        catalog: &request.catalog,
        metric_view: &request.metric_view,
    })?;
    let first = model.compile(&request.query)?;
    assert_eq!(first.logical_plan(), compile(&request)?.logical_plan());
    assert!(model.compile("INVALID").is_err());
    request.query = "SELECT MEASURE(margin) AS margin FROM sales_metrics".into();
    let next = model.compile(&request.query)?;
    assert_eq!(next.logical_plan(), compile(&request)?.logical_plan());
    assert_eq!(next.output_schema().len(), 1);
    assert_eq!(first.output_schema().len(), 3);
    for compiled in [first, next] {
        let _response = compiled.response();
        let mut plan = compiled.logical_plan();
        while let [input] = plan.inputs().as_slice() {
            plan = input;
        }
        let LogicalPlan::TableScan(scan) = plan else {
            return Err("missing scan".into());
        };
        let provider = source_as_provider(&scan.source)?;
        let source = provider
            .downcast_ref::<SchemaOnlySource>()
            .ok_or("unexpected provider")?;
        assert_eq!(source.scan_count(), 0);
    }
    Ok(())
}

#[test]
fn validation_precedes_query() -> TestResult {
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/inventory_snapshots.json"
    ))?;
    request.query.clear();
    request
        .metric_view
        .definition
        .push_str("  - name: unused\n    expr: SUM(missing)\n");
    let invalid = |request: &CompileRequest| {
        validate_model(ModelInput::from(request))
            .err()
            .ok_or("accepted invalid model")
    };
    let error = invalid(&request)?;
    assert_eq!(error.code, ErrorCode::UnknownField);
    assert_eq!(error.stage, Stage::Definition);
    assert_eq!(error.path, "/metric_view/definition/measures/4/expr");
    assert_eq!(
        compile(&request).err().ok_or("missing error")?.path,
        error.path
    );
    request.catalog.tables[0].columns[0].data_type = "invalid".into();
    assert_eq!(invalid(&request)?.stage, Stage::Catalog);
    request.semantic_profile.clear();
    assert_eq!(invalid(&request)?.code, ErrorCode::UnsupportedProfile);
    Ok(())
}
