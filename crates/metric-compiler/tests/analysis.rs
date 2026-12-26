use datafusion::arrow::compute::kernels::cast_utils::Parser;
use datafusion::arrow::datatypes::Date32Type;
use datafusion::common::ScalarValue;
use metric_compiler::backend::{BackendTarget, DorisCandidate, DorisResultError, Engine, Policy};
use metric_compiler::contract::CompileRequest;
use metric_compiler::{ErrorCode, Stage, compile};

type TestResult<Value = ()> = Result<Value, Box<dyn std::error::Error>>;

fn request(outputs: &str) -> TestResult<CompileRequest> {
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/period_sales.json"
    ))?;
    request.query = format!(
        "SELECT {outputs}, business_day FROM sales_metrics \
         WHERE business_day = DATE '2024-03-01' GROUP BY business_day"
    );
    Ok(request)
}

fn candidate(outputs: &str) -> TestResult<DorisCandidate> {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
    target.time_zone = Some("+00:00".into());
    Ok(compile(&request(outputs)?)?.emit_doris(&target)?)
}

fn assert_invalid(request: &CompileRequest) -> TestResult {
    let error = compile(request).err().ok_or("accepted invalid analysis")?;
    assert_eq!(error.code, ErrorCode::InvalidQuery, "{}", request.query);
    assert_eq!(error.stage, Stage::QueryBind);
    assert_eq!(error.path, "/query");
    Ok(())
}

#[test]
fn closing_day_grain() -> TestResult {
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/inventory_snapshots.json"
    ))?;
    let definition = request.metric_view.definition.clone();
    for unit in ["week", "month", "quarter", "year", "day"] {
        request.metric_view.definition = definition.replace(
            "expr: snapshot_day",
            &format!("expr: DATE_TRUNC('day', DATE_TRUNC('{unit}', snapshot_day))"),
        );
        if unit == "day" {
            compile(&request)?;
        } else {
            assert_invalid(&request)?;
        }
    }
    Ok(())
}

#[test]
fn analysis_combinations() -> TestResult {
    let rank = "RANK() OVER (ORDER BY MEASURE(gmv))";
    let modes = ["YEAR_AGO(gmv)", "MTD(gmv)", "ROLLING_7D(gmv)", rank];
    for first in modes {
        let outputs = format!("{first} AS result, MEASURE(gmv) AS sales");
        compile(&request(&outputs)?)?;
        for second in modes {
            if first != second || first == rank {
                assert_invalid(&request(&format!("{first} AS one, {second} AS two"))?)?;
            }
        }
        let mut monthly = request(&format!("{first} AS result"))?;
        monthly.query = monthly.query.replace("business_day", "business_month");
        if first == "MTD(gmv)" || first == "ROLLING_7D(gmv)" {
            assert_invalid(&monthly)?;
        } else {
            compile(&monthly)?;
        }
    }
    Ok(())
}

#[test]
fn history_is_independent_of_projection_order() -> TestResult {
    for (short, long, scans, start) in [
        ("ROLLING_7D", "ROLLING_30D", 2, "2024-02-01"),
        ("MTD", "YTD", 1, "2024-01-01"),
    ] {
        let narrow = format!("{short}(gmv) AS narrow");
        let wide = format!("{long}(gmv) AS wide");
        let first = candidate(&format!("{wide}, {narrow}"))?;
        let second = candidate(&format!("{narrow}, {wide}"))?;
        assert_eq!(first.params, second.params);
        let lower = ScalarValue::Date32(Date32Type::parse(start));
        for actual in [first, second, candidate(&wide)?] {
            assert!(actual.params.contains(&lower));
            assert_eq!(actual.sql.matches("`period_sales`").count(), scans);
        }
    }
    Ok(())
}

#[test]
fn rank_wire_contract_follows_its_projection() -> TestResult {
    let ranked = candidate("DENSE_RANK() OVER (ORDER BY MEASURE(gmv)) AS place")?;
    let mut wire = ranked.output_schema.clone();
    wire[0].nullable = true;
    assert_eq!(
        ranked.validate_result(&wire, &[vec![Some(1), None]])?,
        ranked.output_schema
    );
    assert_eq!(
        ranked.validate_result(&wire, &[vec![None::<i64>, None]]),
        Err(DorisResultError::UnexpectedNull { row: 0, column: 0 })
    );
    wire[1].nullable = false;
    assert_eq!(
        ranked.validate_result::<i64>(&wire, &[]),
        Err(DorisResultError::ColumnMismatch(1))
    );
    Ok(())
}
