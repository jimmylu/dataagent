use super::*;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[path = "governance/evolution.rs"]
mod evolution;
#[path = "governance/external.rs"]
mod external;
#[path = "governance/lifecycle.rs"]
mod lifecycle;
#[path = "governance/objects.rs"]
mod objects;
#[path = "governance/registration.rs"]
mod registration;
#[path = "governance/registry.rs"]
mod registry;

const PEER: &str = "2123456789abcdef0123456789abcdef";

pub(super) fn audit(server: &Server, token: &str) -> TestResult<Output> {
    Ok(metric()
        .args(["audit", "list"])
        .env("METRIC_CATALOG_ADDR", &server.1)
        .env("METRIC_CATALOG_TOKEN", token)
        .output()?)
}

struct Fixture {
    cluster: Cluster,
    port: u16,
    config: Value,
    managed: Value,
    draft: Value,
    reader: String,
}

impl Fixture {
    fn restore_backup(&mut self) -> TestResult {
        self.run("CREATE DATABASE restored")?;
        let port = self.port.to_string();
        let connection = ["-h", &self.cluster.0, "-p", &port, "-U", "postgres"];
        let backup = format!("{}/before.dump", self.cluster.0);
        for (program, args) in [
            (
                "pg_dump",
                vec!["-Fc", "-n", "metric", "-f", &backup, "postgres"],
            ),
            (
                "pg_restore",
                vec!["--exit-on-error", "-d", "restored", &backup],
            ),
        ] {
            let output = Command::new(program).args(connection).args(args).output()?;
            assert!(output.status.success(), "{output:?}");
        }
        self.config["database"]["dbname"] = json!("restored");
        Ok(())
    }

    fn run(&self, script: &str) -> TestResult {
        sql(&self.cluster, &self.port.to_string(), script)
    }

    fn new(backend: u16) -> TestResult<Self> {
        let fixture = Self::base(backend)?;
        for file in ["managed", "governance", "upgrade-042"] {
            fixture.run(&std::fs::read_to_string(format!(
                "../metric-catalog/{file}.sql"
            ))?)?;
        }
        fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
        Ok(fixture)
    }

    fn base(backend: u16) -> TestResult<Self> {
        let (cluster, port) = database()?;
        let input: Value = serde_json::from_slice(oracle::closing::REQUEST)?;
        let table = &input["catalog"]["tables"][0];
        let access = json!({"models":["inventory_metrics"],"read":true,"discover":true});
        let config = json!({
            "database":{"port":port,"user":"catalog_test","dbname":"postgres"},
            "sources":[{"workspace":"shop","id":"stock","version":1,"table":table},
                       {"workspace":"other","id":"stock","version":1,"table":table}],
            "identities":[
                {"workspace":"shop","actor":"owner","token":TOKEN,"write":true,"sources":["stock"],"access":access,
                 "managed":{"execute":true,"cancel_others":true,"audit":true,"recover":true,"revoke":true,"retire":true}},
                {"workspace":"other","actor":"owner","token":OTHER,"write":true,"sources":["stock"],"access":access,
                 "managed":{"execute":true,"audit":true}},
                {"workspace":"shop","actor":"peer","token":PEER,"write":false,"sources":["stock"],
                 "access":{"models":["inventory_metrics"]},"managed":{"execute":true}}
            ]
        });
        let reader = format!(
            r#"{{"model":"inventory_snapshots","port":{backend},"table":"stock_detail","grain":true,"columns":{{"amount":true,"approved":true,"quantity":true,"region":true,"snapshot_day":true,"warehouse":true}},"max_rows":20,"max_bytes":4096,"timeout_secs":15}}"#
        );
        let managed = json!({"workspace":"shop","source":"stock","source_version":1,"quota":1,
            "bindings":[{"version":7,"reader":serde_json::from_str::<Value>(&reader)?}]});
        let draft = json!({"name":"inventory_metrics","definition":input["metric_view"]["definition"],
            "expected_head":0,"sources":[{"id":"stock","version":1}],
            "queries":[{"name":"regional","sql":input["query"]}]});
        Ok(Self {
            cluster,
            port,
            config,
            managed,
            draft,
            reader,
        })
    }

    fn start(&self) -> TestResult<Server> {
        start(Some(&self.config), Some((&self.managed, "temporary")))
    }
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn workspace_access() -> TestResult {
    let mut fixture = Fixture::new(9030)?;
    assert!(serve(Some(&fixture.config)).is_err());
    let server = fixture.start()?;
    assert!(fixture.start().is_err());
    let create = ["create", "--request", "-", "--key", "same"];
    fixture.run("REVOKE INSERT ON metric.events FROM catalog_test")?;
    rejected(
        call(&server.1, TOKEN, &create, &fixture.draft)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    fixture.run("GRANT INSERT ON metric.events TO catalog_test")?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?["models"],
        json!([])
    );
    for (token, workspace) in [(TOKEN, "shop"), (OTHER, "other")] {
        let created = success(call(&server.1, token, &create, &fixture.draft)?)?;
        assert_eq!(created["snapshot"]["workspace"], workspace);
    }
    let show = ["show", "inventory_metrics", "1"];
    rejected(call(&server.1, PEER, &show, &Value::Null)?, 2, "FORBIDDEN")?;
    rejected(
        call(&server.1, PEER, &["list"], &Value::Null)?,
        2,
        "FORBIDDEN",
    )?;
    rejected(audit(&server, PEER)?, 2, "FORBIDDEN")?;
    let report = success(audit(&server, TOKEN)?)?;
    let events = report["events"].as_array().ok_or("events")?;
    assert!(events.iter().all(|event| event["workspace"] == "shop"));
    assert!(
        events
            .iter()
            .any(|event| event["action"] == "create" && event["revision"] == 1)
    );
    assert!(events.iter().any(|event| event["outcome"] == "FORBIDDEN"));
    for secret in [
        TOKEN,
        PEER,
        "SELECT",
        "definition",
        "temporary",
        "rows",
        "snapshot_day",
    ] {
        assert!(!report.to_string().contains(secret));
    }
    drop(server);
    fixture.config["identities"][0]["access"]["models"] = json!([]);
    fixture.config["identities"][1]["sources"] = json!([]);
    let server = fixture.start()?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?["models"],
        json!([])
    );
    rejected(
        call(&server.1, TOKEN, &create, &fixture.draft)?,
        2,
        "NOT_FOUND",
    )?;
    rejected(call(&server.1, OTHER, &show, &Value::Null)?, 2, "FORBIDDEN")?;
    Ok(())
}

fn submit(server: &Server, listener: &TcpListener, id: &str) -> TestResult<(TcpStream, TcpStream)> {
    stall(
        server,
        listener,
        id,
        "queries",
        r#"{"model":"inventory_metrics","query_name":"regional"}"#,
    )
}

fn stall(
    server: &Server,
    listener: &TcpListener,
    id: &str,
    path: &str,
    body: &str,
) -> TestResult<(TcpStream, TcpStream)> {
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(Duration::from_secs(6)))?;
    write!(
        stream,
        "POST /v1/assets/{path}/{id} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {PEER}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if let Ok((worker, _)) = listener.accept() {
            return Ok((stream, worker));
        }
        if Instant::now() > deadline {
            let mut result = String::new();
            stream.read_to_string(&mut result)?;
            return Err(format!("missing worker {result}").into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires temporary PostgreSQL and loopback sockets"]
fn sql_publication_race() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let mut fixture = Fixture::new(listener.local_addr()?.port())?;
    fixture.config["identities"][2]["managed"]["sql"] = json!(true);
    let server = fixture.start()?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &fixture.draft,
    )?)?;
    fixture.run(&format!("INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')))",fixture.reader))?;
    let publish = |number: i64| {
        fixture.run(&format!("INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
        VALUES ('shop','inventory_metrics',{number},1,'stock',1,7,'owner',false,'{{}}','release{number}',sha256('test'))"))
    };
    publish(1)?;
    let id = Uuid::new_v4().to_string();
    let request = json!({"sql":fixture.draft["queries"][0]["sql"]}).to_string();
    let (mut post, worker) = stall(&server, &listener, &id, "sql", &request)?;
    publish(2)?;
    let status = || success(call(&server.1, PEER, &["status", &id], &Value::Null)?);
    let running = status()?;
    assert_eq!(running["state"], "running");
    assert_eq!(running["publication"], 1);
    assert_eq!(running["binding_version"], 7);
    rejected(
        call(
            &server.1,
            PEER,
            &["query", "--request", "-"],
            &json!({"model":"inventory_metrics","query_name":"regional"}),
        )?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    success(call(&server.1, PEER, &["cancel", &id], &Value::Null)?)?;
    drop(worker);
    let mut response = String::new();
    post.read_to_string(&mut response)?;
    assert!(response.starts_with("HTTP/1.1 409") && response.contains("CANCELLED"));
    assert!(!response.contains("CLOSING_SUM"));
    assert_eq!(status()?["state"], "cancelled");
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL and loopback sockets"]
fn controlled_queries() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let fixture = Fixture::new(listener.local_addr()?.port())?;
    let server = fixture.start()?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &fixture.draft,
    )?)?;
    fixture.run(&format!("INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')));
        INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
        VALUES ('shop','inventory_metrics',1,1,'stock',1,7,'owner',false,'{{}}','test',sha256('test'))",fixture.reader))?;
    let id = Uuid::new_v4().to_string();
    let (mut post, worker) = submit(&server, &listener, &id)?;
    let status = ["status", &id];
    assert_eq!(
        success(call(&server.1, PEER, &status, &Value::Null)?)?["state"],
        "running"
    );
    rejected(
        call(&server.1, TOKEN, &status, &Value::Null)?,
        2,
        "NOT_FOUND",
    )?;
    rejected(
        call(&server.1, OTHER, &["cancel", &id], &Value::Null)?,
        2,
        "NOT_FOUND",
    )?;
    let mut stalled = Vec::new();
    for _ in 0..8 {
        let mut slow = TcpStream::connect(&server.1)?;
        write!(
            slow,
            "POST /v1/assets/models HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{{"
        )?;
        stalled.push(slow);
    }
    let mut health = TcpStream::connect(&server.1)?;
    health.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        health,
        "GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )?;
    let mut reply = String::new();
    health.read_to_string(&mut reply)?;
    assert!(reply.starts_with("HTTP/1.1 200"));
    success(call(&server.1, TOKEN, &["cancel", &id], &Value::Null)?)?;
    assert_eq!(
        success(call(&server.1, PEER, &status, &Value::Null)?)?["state"],
        "cancelling"
    );
    drop(stalled);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !get(&server, TOKEN)?.starts_with("HTTP/1.1 200") {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    let body = json!({"model":"inventory_metrics","query_name":"regional"});
    let query = ["query", "--request", "-"];
    rejected(
        call(&server.1, PEER, &query, &body)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    drop(worker);
    let mut response = String::new();
    post.read_to_string(&mut response)?;
    assert!(
        response.starts_with("HTTP/1.1 409") && response.contains("CANCELLED"),
        "{response}"
    );
    assert_eq!(
        success(call(&server.1, PEER, &status, &Value::Null)?)?["state"],
        "cancelled"
    );
    let crash = Uuid::new_v4().to_string();
    let (post, worker) = submit(&server, &listener, &crash)?;
    drop(post);
    drop(server);
    drop(worker);
    let uncertain = Uuid::new_v4().to_string();
    fixture.run(&format!("INSERT INTO metric.admissions(workspace,query_id,actor,name,publication,query_name)
        VALUES('shop','{uncertain}','peer','inventory_metrics',1,'regional');
        INSERT INTO metric.completions(workspace,query_id,outcome) VALUES ('shop','{uncertain}','unconfirmed')"))?;
    let server = fixture.start()?;
    let runtime = &success(audit(&server, TOKEN)?)?["runtime"];
    assert_eq!(
        runtime["pending_review"].as_array().ok_or("pending")?.len(),
        2
    );
    assert_eq!(runtime["blocked"], true);
    let retire = json!({"statement":"DROP VIEW inventory_metrics","expected_head":1});
    lifecycle::blocked(&server, &retire, &["publication", "query"])?;
    rejected(
        call(&server.1, PEER, &["cancel", &crash], &Value::Null)?,
        2,
        "CONFLICT",
    )?;
    assert_eq!(
        success(call(&server.1, PEER, &["status", &crash], &Value::Null)?)?["state"],
        "pending_review"
    );
    rejected(
        call(&server.1, PEER, &query, &body)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    let recover = ["recover", &crash, "--request", "-"];
    let reason = json!({"reason":"verified_stopped"});
    rejected(call(&server.1, PEER, &recover, &reason)?, 2, "FORBIDDEN")?;
    success(call(&server.1, TOKEN, &recover, &reason)?)?;
    rejected(call(&server.1, TOKEN, &recover, &reason)?, 2, "CONFLICT")?;
    rejected(
        call(&server.1, PEER, &query, &body)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    assert_eq!(
        success(call(&server.1, PEER, &["status", &crash], &Value::Null)?)?["state"],
        "reviewed"
    );
    success(call(
        &server.1,
        TOKEN,
        &["recover", &uncertain, "--request", "-"],
        &reason,
    )?)?;
    assert_eq!(
        success(audit(&server, TOKEN)?)?["runtime"]["blocked"],
        false
    );
    rejected(
        call(
            &server.1,
            PEER,
            &["query", "--id", &crash, "--request", "-"],
            &body,
        )?,
        2,
        "CONFLICT",
    )?;
    assert!(listener.accept().is_err());
    let last = Uuid::new_v4().to_string();
    let (mut post, worker) = submit(&server, &listener, &last)?;
    lifecycle::blocked(&server, &retire, &["publication", "query"])?;
    rejected(
        call(
            &server.1,
            PEER,
            &["revoke", "inventory_metrics", "--request", "-"],
            &json!({"publication":1,"reason":"incident"}),
        )?,
        2,
        "FORBIDDEN",
    )?;
    success(call(
        &server.1,
        TOKEN,
        &["revoke", "inventory_metrics", "--request", "-"],
        &json!({"publication":1,"reason":"incident"}),
    )?)?;
    lifecycle::blocked(&server, &retire, &["query"])?;
    drop(worker);
    response.clear();
    post.read_to_string(&mut response)?;
    assert!(response.contains("CANCELLED"));
    rejected(call(&server.1, PEER, &query, &body)?, 2, "FORBIDDEN")?;
    success(lifecycle::ddl(&server, TOKEN, "retire", &retire)?)?;
    rejected(call(&server.1, PEER, &query, &body)?, 2, "NOT_FOUND")?;
    assert!(listener.accept().is_err());
    Ok(())
}
