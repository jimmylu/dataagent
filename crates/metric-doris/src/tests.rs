use super::numeric::decimal;
use super::*;
use datafusion::common::ScalarValue;
use metric_compiler::backend::{BackendTarget, Conclusion, Engine, Policy, Reason};
use metric_compiler::contract::CompileRequest;
use metric_compiler::{CompiledQuery, compile};
use mysql::prelude::Queryable;
use mysql::{Opts, Value};

#[path = "../../test-support/doris.rs"]
mod cluster;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
const LIMITS: Limits = Limits {
    rows: 10,
    bytes: 1024,
    timeout_secs: 15,
};

fn target() -> BackendTarget {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(BUILD.into());
    target.time_zone = Some("+00:00".into());
    target
}

fn request() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!("items.json"))?)
}

#[test]
fn rejects_invalid_inputs() -> TestResult {
    let plan = compile(&request()?)?;
    let socket = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = socket.local_addr()?.port();
    for limits in [
        Limits { rows: 0, ..LIMITS },
        Limits { bytes: 0, ..LIMITS },
        Limits {
            timeout_secs: 0,
            ..LIMITS
        },
    ] {
        assert!(matches!(
            LocalReader::new(port, "secret", limits),
            Err(Error::Configuration)
        ));
    }
    assert!(matches!(
        LocalReader::new(0, "secret", LIMITS),
        Err(Error::Configuration)
    ));
    assert!(matches!(
        LocalReader::new(port, "", LIMITS),
        Err(Error::Configuration)
    ));
    let reader = LocalReader::new(port, "secret", LIMITS)?;
    let mut snapshot = target();
    snapshot.policy = Policy::AllowLocal;
    assert_eq!(reader.execute(&plan, &snapshot), Err(Error::Configuration));
    snapshot = target();
    snapshot.time_zone = Some("+08:00".into());
    assert_eq!(
        reader.execute(&plan, &snapshot),
        Err(Error::Rejected(Reason::SettingMismatch))
    );
    snapshot = target();
    snapshot.columns.insert((0, 1), false);
    assert_eq!(
        reader.execute(&plan, &snapshot),
        Err(Error::Rejected(Reason::DataLoss))
    );
    let dates = CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/time_grain.json"
    ))?;
    assert_eq!(
        reader.execute(&compile(&dates)?, &target()),
        Err(Error::UnsupportedType)
    );
    socket.set_nonblocking(true)?;
    assert!(
        matches!(socket.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    drop(socket);
    let error = reader
        .execute(&plan, &target())
        .err()
        .ok_or("expected failure")?;
    assert_eq!(error, Error::Connection);
    assert!(!format!("{error:?} {error}").contains("secret"));
    Ok(())
}

#[test]
fn preserves_numeric_values() -> TestResult {
    let mut input = request()?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("cost >= 0", "cost >= 7 AND amount < 1.010");
    let candidate = compile(&input)?.emit_doris(&target())?;
    assert_eq!(
        parameters(&candidate.params)?,
        [Value::Int(7), Value::Bytes(b"1.010".to_vec())]
    );
    assert_eq!(
        parameters(&[
            ScalarValue::Int64(None),
            ScalarValue::Decimal128(None, 3, 2)
        ])?,
        [Value::NULL, Value::NULL]
    );
    assert_eq!(
        parameters(&[ScalarValue::Boolean(Some(false))]),
        Err(Error::UnsupportedType)
    );
    assert_eq!(
        decimal(b"-0.001", 3, 3)?,
        ScalarValue::Decimal128(Some(-1), 3, 3)
    );
    let large = "9".repeat(38);
    assert_eq!(
        decimal(large.as_bytes(), 38, 0)?,
        ScalarValue::Decimal128(Some(large.parse()?), 38, 0)
    );
    for invalid in ["1.23", "1.2345", "100.000", "1e3", "NaN", "+1.000", ".000"] {
        assert_eq!(decimal(invalid.as_bytes(), 5, 3), Err(Error::Value));
    }
    Ok(())
}

#[test]
fn rejects_invalid_results() -> TestResult {
    let plan = compile(&request()?)?;
    let candidate = plan.emit_doris(&target())?;
    let mut wire = candidate.output_schema.clone();
    wire[2].nullable = true;
    let mut result = Output::new(
        &plan,
        Limits {
            rows: 1,
            bytes: 3,
            ..LIMITS
        },
    )?;
    let row = [Value::NULL, Value::NULL, Value::Int(0)];
    result.push(row.iter().map(Some))?;
    assert_eq!(result.push(row.iter().map(Some)), Err(Error::RowLimit));
    let mut result = Output::new(&plan, Limits { bytes: 2, ..LIMITS })?;
    assert_eq!(result.push(row.iter().map(Some)), Err(Error::ByteLimit));
    let mut result = Output::new(&plan, LIMITS)?;
    assert_eq!(
        result.push([Value::NULL, Value::NULL, Value::UInt(1)].iter().map(Some)),
        Err(Error::Value)
    );
    assert_eq!(
        result.push([Value::NULL].iter().map(Some)),
        Err(Error::Schema)
    );
    result.push([Value::NULL, Value::NULL, Value::NULL].iter().map(Some))?;
    assert_eq!(result.finish(&candidate, wire.clone()), Err(Error::Schema));
    wire[0].data_type = "decimal(23,3)".into();
    assert_eq!(
        Output::new(&plan, LIMITS)?.finish(&candidate, wire),
        Err(Error::Schema)
    );
    Ok(())
}

fn run(reader: &LocalReader, plan: &CompiledQuery) -> TestResult<QueryResult> {
    let candidate = plan.emit_doris(&target())?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    println!("sql={} params={:?}", candidate.sql, candidate.params);
    let result = reader.execute(plan, &target())?;
    println!("result={result:?}");
    assert_eq!(result.schema, plan.output_schema());
    Ok(result)
}

#[test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
fn executes_readonly_queries() -> TestResult {
    let (_container, options, mut admin) = cluster::start(BUILD)?;
    let port = Opts::from(options).get_tcp_port();
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    cluster::load_table(&mut admin, "items", cluster::items()?)?;
    let password: String = admin.query_first("SELECT UUID()")?.ok_or("missing uuid")?;
    assert!(
        password
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    );
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'")?;
    let reader = LocalReader::new(port, &password, LIMITS)?;
    let mut connection = reader.connect()?;
    let denied = connection.query_drop("INSERT INTO items SELECT * FROM items WHERE FALSE");
    assert!(
        matches!(denied, Err(mysql::Error::MySqlError(ref error)) if error.message.to_lowercase().contains("denied")),
        "{denied:?}"
    );
    drop(connection);
    let mut input = request()?;
    let global = compile(&input)?;
    let result = run(&reader, &global)?;
    assert!(result.wire[2].nullable && !result.schema[2].nullable);
    assert_eq!(
        result.rows,
        [vec![
            Some(ScalarValue::Decimal128(Some(85000), 23, 4)),
            Some(ScalarValue::Decimal128(Some(2006), 22, 3)),
            Some(ScalarValue::Int64(Some(2))),
        ]]
    );
    input.query.push_str(" WHERE category > 100");
    assert_eq!(
        run(&reader, &compile(&input)?)?.rows,
        [vec![None, None, Some(ScalarValue::Int64(Some(0)))]]
    );
    input.query = "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category".into();
    let grouped = compile(&input)?;
    assert_eq!(
        run(&reader, &grouped)?.rows,
        [
            vec![
                Some(ScalarValue::Int64(Some(1))),
                Some(ScalarValue::Decimal128(Some(166667), 23, 4))
            ],
            vec![
                Some(ScalarValue::Int64(Some(2))),
                Some(ScalarValue::Decimal128(Some(50000), 23, 4))
            ],
            vec![None, None],
        ]
    );
    for (limits, error) in [
        (Limits { rows: 1, ..LIMITS }, Error::RowLimit),
        (Limits { bytes: 1, ..LIMITS }, Error::ByteLimit),
    ] {
        assert_eq!(
            LocalReader::new(port, &password, limits)?.execute(&grouped, &target()),
            Err(error)
        );
    }
    input.catalog.tables[0].columns[0].data_type = "decimal(12,3)".into();
    assert_eq!(
        reader.execute(&compile(&input)?, &target()),
        Err(Error::Schema)
    );
    input.catalog.tables[0].columns[0].data_type = "int64".into();
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("expr: bucket", "expr: price + 9223372036854775807");
    assert_eq!(
        reader.execute(&compile(&input)?, &target()),
        Err(Error::Overflow)
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("price + 9223372036854775807", "price / quantity");
    assert_eq!(
        reader.execute(&compile(&input)?, &target()),
        Err(Error::DivideByZero)
    );
    let short = LocalReader::new(
        port,
        &password,
        Limits {
            timeout_secs: 1,
            ..LIMITS
        },
    )?;
    let mut slow = short.connect()?;
    assert_eq!(
        slow.query_drop("SELECT SLEEP(8)").map_err(query_error),
        Err(Error::Timeout)
    );
    drop(slow);
    assert_eq!(reader.execute(&global, &target())?, result);
    for row in admin.query::<mysql::Row, _>("SHOW PROCESSLIST")? {
        assert!(
            !row.get_opt::<String, _>("User")
                .ok_or("missing user")??
                .contains("metric_reader")
        );
    }
    Ok(())
}
