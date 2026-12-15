use datafusion::datasource::source_as_provider;
use datafusion::logical_expr::LogicalPlan;
use metric_compiler::contract::CompileRequest;
use metric_compiler::{ErrorCode, ModelInput, SchemaOnlySource, Stage, compile, validate_model};

type TestResult = Result<(), Box<dyn std::error::Error>>;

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
