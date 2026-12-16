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

#[tokio::test]
async fn reader_address() -> TestResult {
    let limits = Limits {
        rows: 10,
        bytes: 4096,
        timeout_secs: 3,
    };
    let host = metric_db_host::Host::try_from("172.19.0.3".to_string())?;
    let address = metric_db_host::Resolver::private().resolve(&host).await?;
    let reader = LocalReader::at(address, 9030, "secret", limits)?;
    let options = Opts::from(reader.options);
    assert_eq!(options.get_ip_or_hostname(), "172.19.0.3");
    assert_eq!(options.get_tcp_port(), 9030);
    assert!(!options.get_prefer_socket());
    let local = LocalReader::new(9030, "secret", limits)?;
    assert_eq!(Opts::from(local.options).get_ip_or_hostname(), "127.0.0.1");
    Ok(())
}

#[test]
fn approved_model_contracts() -> TestResult {
    use Model::*;
    let mut observed = String::new();
    for model in [
        Items,
        OrderLines,
        AdEvents,
        CalendarEvents,
        TemporalEvents,
        PeriodSales,
        ActivityEvents,
        RollingEvents,
        StoreSales,
        StoreLines,
        InventorySnapshots,
    ] {
        let (table, plans) = model.approved()?;
        for (id, plan) in plans {
            let candidate = plan.emit_doris(&target())?;
            let fields = candidate
                .output_schema
                .iter()
                .map(|column| format!("{}:{}:{}", column.name, column.data_type, column.nullable))
                .collect::<Vec<_>>()
                .join("|");
            observed.push_str(&format!(
                "{} {id} {:?} {fields}\n",
                table.name, candidate.params
            ));
        }
    }
    assert_eq!(observed, include_str!("models/expected.txt"));
    let mut request = CompileRequest::from_json(include_bytes!("models/inventory_snapshots.json"))?;
    let reader = LocalReader::new(1, "unused", LIMITS)?.bind(
        InventorySnapshots,
        ItemsBinding {
            table: "snapshots".into(),
            grain: Some(true),
            columns: request.catalog.tables[0]
                .columns
                .iter()
                .map(|column| (column.name.clone(), true))
                .collect(),
        },
    )?;
    reader.prepare(&request)?;
    request.query = request.query.replace("2024-02-28", "2024-02-27");
    assert_eq!(
        reader.prepare(&request).err(),
        Some(Error::Rejected(Reason::UnverifiedCombination))
    );
    Ok(())
}

const LIMITS: Limits = Limits {
    rows: 10,
    bytes: 1024,
    timeout_secs: 15,
};

#[test]
fn dynamic_plan_policy() -> TestResult {
    let mut request = CompileRequest::from_json(include_bytes!("models/inventory_snapshots.json"))?;
    let columns: std::collections::BTreeMap<_, _> = request.catalog.tables[0]
        .columns
        .iter()
        .map(|column| (column.name.clone(), true))
        .collect();
    let bind = |columns, grain| {
        LocalReader::new(1, "unused", LIMITS)?.bind(
            Model::InventorySnapshots,
            ItemsBinding {
                table: "snapshots".into(),
                grain,
                columns,
            },
        )
    };
    let reader = bind(columns.clone(), Some(true))?;
    request.query =
        "select region,warehouse from inventory_metrics group by region,warehouse;".into();
    let denied = Error::Rejected(Reason::UnverifiedCombination);
    assert_eq!(reader.prepare(&request).err(), Some(denied));
    let (_, candidate) = reader.prepare_dynamic(&request)?;
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    assert_eq!(candidate.params, [ScalarValue::Int64(Some(1))]);
    assert!(candidate.sql.contains("GROUP BY"));
    let mut wire = candidate.output_schema.clone();
    wire[1].nullable = true;
    assert_eq!(
        candidate.validate_result(&wire, &[vec![None, Some(10)]])?,
        candidate.output_schema
    );
    assert_eq!(
        candidate.validate_result(&wire, &[vec![None::<i64>, None]]),
        Err(metric_compiler::backend::DorisResultError::UnexpectedNull { row: 0, column: 1 })
    );
    wire.swap(0, 1);
    assert!(candidate.validate_result::<i64>(&wire, &[]).is_err());
    let mut missing = columns.clone();
    missing.remove("approved");
    assert_eq!(
        bind(missing, Some(true))?.prepare_dynamic(&request).err(),
        Some(Error::Rejected(Reason::MissingSourceFact))
    );
    assert_eq!(
        bind(columns, Some(false))?.prepare_dynamic(&request).err(),
        Some(Error::Rejected(Reason::DataLoss))
    );
    request.query = "SELECT approved FROM inventory_metrics".into();
    assert_eq!(
        reader.prepare_dynamic(&request).err(),
        Some(Error::InvalidRequest)
    );
    request.query = "SELECT region, warehouse, MEASURE(stock) AS units, RANK() OVER (PARTITION BY region ORDER BY MEASURE(stock) DESC NULLS LAST) AS place FROM inventory_metrics GROUP BY region, warehouse ORDER BY region, place".into();
    compile(&request)?;
    assert_eq!(
        reader.prepare_dynamic(&request).err(),
        Some(Error::Rejected(Reason::UnverifiedCombination))
    );
    Ok(())
}

#[test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
fn cancels_only_owned_connection() -> TestResult {
    use std::thread;
    use std::time::Instant;

    let (_container, options, mut admin) = cluster::start(BUILD)?;
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    let password: String = admin.query_first("SELECT UUID()")?.ok_or("uuid")?;
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'")?;
    let reader = LocalReader::new(Opts::from(options).get_tcp_port(), &password, LIMITS)?;
    let mut other = reader.connect()?;
    let mut worker = reader.connect()?;
    let id = worker.connection_id().to_string();
    let (cancel, control) = control();
    thread::scope(|scope| -> TestResult {
        let start = Instant::now();
        let task = scope.spawn(move || {
            control.run(&reader, &mut worker, |connection| {
                connection
                    .query_drop("SELECT SLEEP(8)")
                    .map_err(query_error)
            })
        });
        loop {
            let rows = other.query::<mysql::Row, _>("SHOW PROCESSLIST")?;
            if rows.iter().any(|row| {
                row.get::<String, _>("Id").as_ref() == Some(&id)
                    && row
                        .get::<String, _>("Info")
                        .is_some_and(|info| info.contains("SLEEP(8)"))
            }) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(4));
            thread::sleep(Duration::from_millis(25));
        }
        cancel.cancel();
        assert_eq!(task.join().map_err(|_| "worker")?, Err(Error::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(6));
        for row in other.query::<mysql::Row, _>("SHOW PROCESSLIST")? {
            assert_ne!(cluster::text(&row, "Id")?, id);
        }
        assert_eq!(other.query_first::<u32, _>("SELECT 1")?, Some(1));
        Ok(())
    })
}

#[test]
fn calendar_wire_contract() -> TestResult {
    let params = parameters(&[
        ScalarValue::Date32(Some(19782)),
        ScalarValue::TimestampMicrosecond(Some(-1), Some("UTC".into())),
        ScalarValue::Utf8(Some("America/New_York".into())),
    ])?;
    assert_eq!(
        params,
        [
            Value::from("2024-02-29"),
            Value::from("1969-12-31 23:59:59.999999"),
            Value::from("America/New_York"),
        ]
    );
    for invalid in [
        ScalarValue::Utf8(Some("untrusted".into())),
        ScalarValue::TimestampMicrosecond(Some(-1), None),
    ] {
        assert_eq!(parameters(&[invalid]), Err(Error::UnsupportedType));
    }
    let plan = compile(&CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/temporal_filter.json"
    ))?)?;
    let push = |date: Value, bytes| {
        let mut output = Output::new(&plan, Limits { bytes, ..LIMITS })?;
        output.push([Some(&date), Some(&Value::Int(2))].into_iter())
    };
    let leap = Value::Date(2024, 2, 29, 0, 0, 0, 0);
    push(leap.clone(), 11)?;
    assert_eq!(push(leap, 10), Err(Error::ByteLimit));
    for invalid in [
        Value::Date(2023, 2, 29, 0, 0, 0, 0),
        Value::Date(2024, 2, 29, 0, 0, 0, 1),
        Value::Date(0, 0, 0, 0, 0, 0, 0),
    ] {
        assert_eq!(push(invalid, 11), Err(Error::Value));
    }
    Ok(())
}

#[test]
fn encodes_lossless_rows() -> TestResult {
    let encode = |kind: &str, value: ScalarValue| {
        QueryResult {
            wire: Vec::new(),
            schema: vec![Column {
                name: "value".into(),
                data_type: kind.into(),
                nullable: true,
            }],
            rows: vec![vec![Some(value)], vec![None]],
        }
        .text_rows()
    };
    let large = "9".repeat(38);
    for (kind, value, expected) in [
        (
            "int64",
            ScalarValue::Int64(Some(i64::MAX)),
            "9223372036854775807",
        ),
        (
            "int64",
            ScalarValue::Int64(Some(i64::MIN)),
            "-9223372036854775808",
        ),
        (
            "decimal(38,0)",
            ScalarValue::Decimal128(Some(large.parse()?), 38, 0),
            large.as_str(),
        ),
        (
            "decimal(8,4)",
            ScalarValue::Decimal128(Some(-100), 8, 4),
            "-0.0100",
        ),
        ("date", ScalarValue::Date32(Some(-1)), "1969-12-31"),
        (
            "timestamp",
            ScalarValue::TimestampMicrosecond(Some(-1), Some("UTC".into())),
            "1969-12-31T23:59:59.999999Z",
        ),
        (
            "timestamp",
            ScalarValue::TimestampMicrosecond(Some(1), Some("UTC".into())),
            "1970-01-01T00:00:00.000001Z",
        ),
    ] {
        assert_eq!(
            encode(kind, value)?,
            [vec![Some(expected.to_owned())], vec![None]]
        );
    }
    assert_eq!(
        encode("date", ScalarValue::Date32(Some(i32::MAX))),
        Err(Error::Value)
    );
    assert_eq!(
        encode(
            "timestamp",
            ScalarValue::TimestampMicrosecond(Some(1), None)
        ),
        Err(Error::UnsupportedType)
    );
    assert_eq!(
        encode("int64", ScalarValue::Float64(Some(1.0))),
        Err(Error::UnsupportedType)
    );
    assert_eq!(
        encode("decimal(8,4)", ScalarValue::Decimal128(Some(1), 8, 3)),
        Err(Error::Schema)
    );
    Ok(())
}

fn target() -> BackendTarget {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(BUILD.into());
    target.time_zone = Some("+00:00".into());
    target
}

fn request() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!("items.json"))?)
}

fn binding() -> TestResult<ItemsBinding> {
    Ok(ItemsBinding {
        table: "sales_detail".into(),
        grain: Some(true),
        columns: request()?.catalog.tables[0]
            .columns
            .iter()
            .map(|column| (column.name.clone(), true))
            .collect(),
    })
}

fn offline(binding: ItemsBinding) -> Result<BoundReader, Error> {
    LocalReader::new(1, "secret", LIMITS)?.bind_items(binding)
}

#[test]
fn preflight_all_queries() -> TestResult {
    let reader = offline(binding()?)?;
    assert_eq!(reader.preflight(&[]), Err(Error::InvalidRequest));
    let mut other = request()?;
    other.query.push_str(" WHERE category > 101");
    assert_eq!(
        reader.preflight(&[request()?, other]),
        Err(Error::Rejected(Reason::UnverifiedCombination))
    );
    let mut lost = binding()?;
    lost.grain = Some(false);
    assert_eq!(
        offline(lost)?.preflight(&[request()?]),
        Err(Error::Rejected(Reason::DataLoss))
    );
    Ok(())
}

#[test]
fn restricts_source_binding() -> TestResult {
    for table in ["", "a.b", "a`b", "a b", "a' OR 1", "a\n"] {
        assert!(matches!(
            offline(ItemsBinding {
                table: table.into(),
                ..binding()?
            }),
            Err(Error::Configuration)
        ));
    }
    let reader = offline(binding()?)?;
    let mut input = request()?;
    let plan = compile(&input)?;
    assert_eq!(
        plan.emit_doris_for_table(&target(), "other", "sales_detail")
            .err()
            .ok_or("accepted unbound table")?
            .reason,
        Reason::ReadBlocked
    );
    input.catalog.tables[0].name = "sales_detail".into();
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("items", "sales_detail");
    assert_eq!(
        reader.execute(&input),
        Err(Error::Rejected(Reason::ReadBlocked))
    );
    let mut input = request()?;
    input.catalog.tables[0].columns.swap(0, 1);
    assert_eq!(reader.execute(&input), Err(Error::Schema));
    let mut input = request()?;
    input.catalog.tables[0].columns[3].nullable = true;
    assert_eq!(reader.execute(&input), Err(Error::Schema));
    let mut input = request()?;
    input.catalog.tables[0].columns[5].data_type = "decimal(13,3)".into();
    assert_eq!(reader.execute(&input), Err(Error::Schema));
    Ok(())
}

#[test]
fn checks_plans_and_lineage() -> TestResult {
    let reader = offline(binding()?)?;
    let mut input = request()?;
    let (_, candidate) = reader.prepare(&input)?;
    assert!(
        candidate
            .sql
            .contains("FROM `internal`.`readonly_lab`.`sales_detail` AS t0")
    );
    assert_eq!(candidate.params, [ScalarValue::Int64(Some(0))]);
    assert_eq!(candidate.report.conclusion, Conclusion::Unverified);
    for (original, changed) in [
        ("price * quantity", "price + quantity"),
        ("cost >= 0", "cost >= 1"),
        ("DISTINCT buyer", "buyer"),
    ] {
        let mut altered = request()?;
        altered.metric_view.definition = altered.metric_view.definition.replace(original, changed);
        assert_eq!(compile(&altered)?.output_schema(), candidate.output_schema);
        assert_eq!(
            reader.execute(&altered),
            Err(Error::Rejected(Reason::UnverifiedCombination))
        );
    }
    for (fact, reason) in [
        (None, Reason::MissingSourceFact),
        (Some(false), Reason::DataLoss),
    ] {
        let mut source = binding()?;
        source.grain = fact;
        assert_eq!(
            offline(source)?.execute(&input),
            Err(Error::Rejected(reason))
        );
        let mut source = binding()?;
        source.columns.remove("cost");
        if let Some(value) = fact {
            source.columns.insert("cost".into(), value);
        }
        assert_eq!(
            offline(source)?.execute(&input),
            Err(Error::Rejected(reason))
        );
    }
    input.query.push_str(" WHERE category > 100");
    assert_eq!(
        reader.prepare(&input)?.1.params,
        [ScalarValue::Int64(Some(0)), ScalarValue::Int64(Some(100))]
    );
    input.query = "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category".into();
    let mut source = binding()?;
    source.columns.remove("amount");
    source.columns.insert("buyer".into(), false);
    offline(source)?.prepare(&input)?;
    input.query.push_str(" DESC");
    assert_eq!(
        reader.execute(&input),
        Err(Error::Rejected(Reason::UnverifiedCombination))
    );
    Ok(())
}

#[test]
fn checks_runtime_facts() -> TestResult {
    let live = (BUILD.to_owned(), "true".to_owned());
    for nodes in [
        vec![],
        vec![live.clone(), live.clone()],
        vec![(BUILD.into(), "false".into())],
        vec![("5.7.99".into(), "true".into())],
    ] {
        assert_eq!(
            policy::check_node(&nodes),
            Err(Error::Rejected(Reason::UnknownBuild))
        );
    }
    policy::check_node(&[live])?;
    for settings in [
        ("+08:00".into(), 15, 0, 0, 0, i64::MAX, -1),
        ("+00:00".into(), 30, 0, 0, 0, i64::MAX, -1),
        ("+00:00".into(), 15, 0, 1, 0, i64::MAX, -1),
        ("+00:00".into(), 15, 0, 0, 0, 1, -1),
        ("+00:00".into(), 15, 0, 0, 0, i64::MAX, 1),
    ] {
        assert_eq!(policy::check_session(settings, 15), Err(Error::Session));
    }
    let input = request()?;
    let columns = &input.catalog.tables[0].columns;
    let mut actual = columns.clone();
    for kind in ["decimal(13,3)", "decimal(12,2)"] {
        actual[5].data_type = kind.into();
        assert_eq!(
            policy::check_table("DUP", &actual, columns),
            Err(Error::Schema)
        );
    }
    for model in ["UNI", "AGG"] {
        assert_eq!(
            policy::check_table(model, columns, columns),
            Err(Error::Rejected(Reason::DataLoss))
        );
    }
    assert_eq!(
        policy::check_table("UNKNOWN", columns, columns),
        Err(Error::Rejected(Reason::MissingSourceFact))
    );
    Ok(())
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
    let mut dates = CompileRequest::from_json(include_bytes!(
        "../../metric-cli/tests/fixtures/time_grain.json"
    ))?;
    dates.query = dates.query.replace("week_start", "day_start");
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
fn executes_bound_queries() -> TestResult {
    let (_container, options, mut admin) = cluster::start(BUILD)?;
    let port = Opts::from(options).get_tcp_port();
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    cluster::load_table(&mut admin, "sales_detail", cluster::items()?)?;
    admin.query_drop("CREATE TABLE items LIKE sales_detail")?;
    let password: String = admin.query_first("SELECT UUID()")?.ok_or("missing uuid")?;
    assert!(
        password
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    );
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    let grant = "GRANT SELECT_PRIV ON readonly_lab.sales_detail TO 'metric_reader'@'%'";
    admin.query_drop(grant)?;
    let reader = LocalReader::new(port, &password, LIMITS)?.bind_items(binding()?)?;
    let mut input = request()?;
    let execute = |request: &CompileRequest| -> TestResult<QueryResult> {
        let (plan, candidate) = reader.prepare(request)?;
        println!("sql={} params={:?}", candidate.sql, candidate.params);
        let result = reader.execute(request)?;
        println!("result={result:?}");
        assert_eq!(result.schema, plan.output_schema());
        Ok(result)
    };
    assert_eq!(
        execute(&input)?.rows,
        [vec![
            Some(ScalarValue::Decimal128(Some(85000), 23, 4)),
            Some(ScalarValue::Decimal128(Some(2006), 22, 3)),
            Some(ScalarValue::Int64(Some(2))),
        ]]
    );
    input.query.push_str(" WHERE category > 100");
    assert_eq!(
        execute(&input)?.rows,
        [vec![None, None, Some(ScalarValue::Int64(Some(0)))]]
    );
    input.query = "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category".into();
    assert_eq!(
        execute(&input)?.rows,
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
    admin.query_drop("REVOKE SELECT_PRIV ON readonly_lab.sales_detail FROM 'metric_reader'@'%'")?;
    assert_eq!(
        reader.execute(&input),
        Err(Error::Rejected(Reason::ReadBlocked))
    );
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.items TO 'metric_reader'@'%'")?;
    assert_eq!(
        reader.execute(&input),
        Err(Error::Rejected(Reason::ReadBlocked))
    );
    for (model, amount, cost, error) in [
        ("DUPLICATE", "12,2", "NOT NULL", Error::Schema),
        ("DUPLICATE", "13,3", "NOT NULL", Error::Schema),
        ("DUPLICATE", "12,3", "NULL", Error::Schema),
        (
            "UNIQUE",
            "12,3",
            "NOT NULL",
            Error::Rejected(Reason::DataLoss),
        ),
    ] {
        admin.query_drop("DROP TABLE sales_detail")?;
        admin.query_drop(format!(
            "CREATE TABLE sales_detail (bucket BIGINT NULL, price BIGINT NULL, quantity BIGINT NULL, cost BIGINT {cost}, buyer BIGINT NULL, amount DECIMAL({amount}) NULL) {model} KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1 PROPERTIES ('replication_num'='1')"
        ))?;
        admin.query_drop(grant)?;
        assert_eq!(reader.execute(&input), Err(error));
    }
    Ok(())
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
