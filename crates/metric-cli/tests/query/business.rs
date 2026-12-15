use super::*;

#[path = "../../../test-support/oracle.rs"]
mod oracle;

const ORDERS: &str = include_str!("../fixtures/commerce_metrics.json");
const ADS: &str = include_str!("../fixtures/advertising_metrics.json");

fn source(port: u16, body: &str) -> TestResult<Value> {
    let request: Value = serde_json::from_str(body)?;
    let table = &request["catalog"]["tables"][0];
    let name = table["name"].as_str().ok_or("name")?;
    let mut source = config(port);
    source["model"] = json!(name);
    source["table"] = json!(format!("detail_{name}"));
    source["columns"] = json!({});
    for column in table["columns"].as_array().ok_or("columns")? {
        source["columns"][column["name"].as_str().ok_or("column")?] = json!(true);
    }
    Ok(source)
}

#[test]
fn business_policy_and_compile() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let config = source(listener.local_addr()?.port(), ORDERS)?;
    let server = serve(&config, "secret", true)?;
    for (request, code) in [
        (
            ORDERS.replace("paid = 1", "paid = 2"),
            "UNVERIFIED_COMBINATION",
        ),
        (ADS.to_owned(), "READ_BLOCKED"),
    ] {
        failure(
            run(query(&config, "secret").args(STDIN), &request)?,
            2,
            code,
            "policy",
        )?;
        let id = Uuid::new_v4();
        assert_eq!(
            response(server.post(id, &request)?, 422)?,
            json!({"query_id":id.to_string(),"error":{"code":code,"stage":"policy"}})
        );
    }
    let mut missing = config.clone();
    missing["columns"]
        .as_object_mut()
        .ok_or("columns")?
        .remove("paid");
    failure(
        run(query(&missing, "secret").args(STDIN), ORDERS)?,
        2,
        "MISSING_SOURCE_FACT",
        "policy",
    )?;
    missing["model"] = json!("other");
    failure(
        run(query(&missing, "secret").args(STDIN), ORDERS)?,
        1,
        "SOURCE_CONFIGURATION",
        "source",
    )?;
    let calendar = include_str!("../fixtures/temporal_filter.json");
    let mut events = source(listener.local_addr()?.port(), calendar)?;
    failure(
        run(
            query(&events, "secret").args(STDIN),
            &calendar.replace("04:00:00", "04:00:00.000001"),
        )?,
        2,
        "UNVERIFIED_COMBINATION",
        "policy",
    )?;
    events["columns"]["occurred_at"] = json!(false);
    failure(
        run(query(&events, "secret").args(STDIN), calendar)?,
        2,
        "DATA_LOSS",
        "policy",
    )?;
    let output = run(
        command()
            .env("METRIC_DORIS_CONFIG", config.to_string())
            .env("METRIC_DORIS_PASSWORD", "secret")
            .args(["compile", "--request", "-"]),
        ORDERS,
    )?;
    assert!(output.status.success());
    let compiled: Value = serde_json::from_slice(&output.stdout)?;
    assert!(compiled.get("logical_plan").is_some() && compiled.get("rows").is_none());
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        stream,
        "POST /v1/compile HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{ORDERS}",
        ORDERS.len()
    )?;
    assert_eq!(response(stream, 200)?, compiled);
    listener.set_nonblocking(true)?;
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

struct Lab {
    _container: cluster::Container,
    admin: mysql::Conn,
    password: String,
    port: u16,
}

impl Lab {
    fn new() -> TestResult<Self> {
        let (container, options, mut admin) = cluster::start(oracle::BUILD)?;
        admin.query_drop("CREATE DATABASE readonly_lab")?;
        admin.query_drop("USE readonly_lab")?;
        let password = Uuid::new_v4().to_string();
        admin.query_drop(format!(
            "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
        ))?;
        Ok(Self {
            _container: container,
            admin,
            password,
            port: Opts::from(options).get_tcp_port(),
        })
    }

    fn load(
        &mut self,
        model: &str,
        batch: datafusion::arrow::record_batch::RecordBatch,
    ) -> TestResult {
        let table = format!("detail_{model}");
        cluster::load_table(&mut self.admin, &table, batch)?;
        self.admin.query_drop(format!(
            "GRANT SELECT_PRIV ON readonly_lab.{table} TO 'metric_reader'@'%'"
        ))?;
        Ok(())
    }

    fn sessions(&mut self) -> TestResult<Vec<u32>> {
        let mut ids = Vec::new();
        for row in self.admin.query::<mysql::Row, _>("SHOW PROCESSLIST")? {
            if cluster::text(&row, "User")? == "metric_reader" {
                ids.push(cluster::text(&row, "Id")?.parse()?);
            }
        }
        Ok(ids)
    }
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn business_end_to_end() -> TestResult {
    let mut cases = oracle::business::business_cases().await?;
    cases.extend(oracle::calendar::temporal_filter().await?);
    assert_eq!(cases.len(), 23);
    let mut lab = Lab::new()?;
    lab.load("order_lines", oracle::business::order_lines()?)?;
    lab.load("ad_events", oracle::business::ad_events()?)?;
    lab.load("calendar_events", oracle::calendar::calendar_events()?)?;
    lab.load("temporal_events", oracle::temporal_events()?)?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn period_queries() -> TestResult {
    let cases = oracle::period::comparisons().await?;
    let mut lab = Lab::new()?;
    lab.load("period_sales", oracle::period::sales()?)?;
    let request = std::str::from_utf8(oracle::period::REQUEST)?;
    reject_range(&mut lab, request, "2024-02-28", "2024-02-27")?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn closing_sum_queries() -> TestResult {
    let cases = oracle::closing::cases().await?;
    let mut lab = Lab::new()?;
    lab.load("inventory_snapshots", oracle::closing::snapshots()?)?;
    let request = std::str::from_utf8(oracle::closing::REQUEST)?;
    reject_range(&mut lab, request, "2024-03-03", "2024-03-04")?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn fixed_grain_queries() -> TestResult {
    let cases = oracle::fixed::cases().await?;
    let mut lab = Lab::new()?;
    lab.load("store_lines", oracle::fixed::lines()?)?;
    let request = std::str::from_utf8(oracle::fixed::REQUEST)?;
    reject_range(&mut lab, request, "< 90", "< 89")?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn ranking_queries() -> TestResult {
    let cases = oracle::ranking::cases().await?;
    let mut lab = Lab::new()?;
    lab.load("store_sales", oracle::ranking::sales()?)?;
    let request = std::str::from_utf8(oracle::ranking::REQUEST)?;
    reject_range(&mut lab, request, "place <= 2", "place <= 1")?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn rolling_queries() -> TestResult {
    let cases = oracle::rolling::cases().await?;
    let mut lab = Lab::new()?;
    lab.load("rolling_events", oracle::rolling::events()?)?;
    let request = std::str::from_utf8(oracle::rolling::REQUEST)?;
    reject_range(&mut lab, request, "2024-03-09", "2024-03-08")?;
    compare_entries(&lab, cases)
}

#[tokio::test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
async fn to_date_queries() -> TestResult {
    let cases = oracle::to_date::cases().await?;
    let mut lab = Lab::new()?;
    lab.load("activity_events", oracle::to_date::events()?)?;
    let request = std::str::from_utf8(oracle::to_date::REQUEST)?;
    reject_range(&mut lab, request, "2024-02-01", "2024-01-31")?;
    compare_entries(&lab, cases)
}

fn reject_range(lab: &mut Lab, request: &str, from: &str, to: &str) -> TestResult {
    let config = source(lab.port, request)?;
    let changed = request.replace(from, to);
    failure(
        run(query(&config, &lab.password).args(STDIN), &changed)?,
        2,
        "UNVERIFIED_COMBINATION",
        "policy",
    )?;
    let server = serve(&config, &lab.password, true)?;
    let error = response(server.post(Uuid::new_v4(), &changed)?, 422)?;
    assert_eq!(error["error"]["code"], "UNVERIFIED_COMBINATION");
    assert!(lab.sessions()?.is_empty());
    Ok(())
}

fn compare_entries(lab: &Lab, cases: Vec<oracle::Case>) -> TestResult {
    let mut servers = std::collections::HashMap::new();
    for case in cases {
        println!("checking {}", case.name);
        let config = source(lab.port, &case.request)?;
        let model = config["model"].as_str().ok_or("model")?;
        let server = match servers.entry(model.to_owned()) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(serve(&config, &lab.password, true)?)
            }
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        let output = run(query(&config, &lab.password).args(STDIN), &case.request)?;
        let id = Uuid::new_v4();
        let post = server.post(id, &case.request)?;
        match case.expected {
            oracle::Outcome::Rows(rows) => {
                let schema = json!(case.candidate.output_schema);
                success(output, &schema, &json!(rows))?;
                assert_eq!(
                    response(post, 200)?,
                    json!({"query_id":id.to_string(),"schema":schema,"rows":rows})
                );
            }
            oracle::Outcome::Error(kind) => {
                assert_eq!(kind, "overflow");
                failure(output, 1, "OVERFLOW", "execute")?;
                assert_eq!(
                    response(post, 502)?,
                    json!({"query_id":id.to_string(),"error":{"code":"OVERFLOW","stage":"execute"}})
                );
            }
        }
        println!("{} CLI HTTP MATCH", case.name);
    }
    Ok(())
}

#[test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
fn business_session_recovery() -> TestResult {
    let mut lab = Lab::new()?;
    lab.load("order_lines", oracle::business::order_lines()?)?;
    let server = serve(&source(lab.port, ORDERS)?, &lab.password, true)?;
    let check = || -> TestResult {
        let result = response(server.post(Uuid::new_v4(), ORDERS)?, 200)?;
        assert_eq!(result["rows"][0][0], "46.01");
        Ok(())
    };
    check()?;
    let ids = lab.sessions()?;
    assert_eq!(ids.len(), 1);
    check()?;
    assert_eq!(lab.sessions()?, ids);
    lab.admin
        .query_drop(format!("KILL CONNECTION {}", ids[0]))?;
    check()?;
    let replacement = lab.sessions()?;
    assert_eq!(replacement.len(), 1);
    assert_ne!(replacement, ids);
    lab.admin
        .query_drop("ALTER TABLE detail_order_lines RENAME original_lines")?;
    lab.load("order_lines", cluster::items()?)?;
    let id = Uuid::new_v4();
    assert_eq!(
        response(server.post(id, ORDERS)?, 502)?,
        json!({"query_id":id.to_string(),"error":{"code":"SCHEMA_MISMATCH","stage":"execute"}})
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while !lab.sessions()?.is_empty() {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(20));
    }
    lab.admin.query_drop("DROP TABLE detail_order_lines")?;
    lab.admin
        .query_drop("ALTER TABLE original_lines RENAME detail_order_lines")?;
    check()?;
    Ok(())
}
