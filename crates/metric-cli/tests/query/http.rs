use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::*;

#[path = "business.rs"]
mod business;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";

struct Server(Child, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(source: &Value, password: &str, enabled: bool) -> TestResult<Server> {
    let mut cmd = command();
    cmd.args(["serve", "--bind", "127.0.0.1:0"]);
    if enabled {
        cmd.arg("--enable-query");
    }
    let mut server = Server(
        cmd.env("METRIC_DORIS_CONFIG", source.to_string())
            .env("METRIC_DORIS_PASSWORD", password)
            .env("METRIC_QUERY_TOKEN", TOKEN)
            .stderr(Stdio::piped())
            .spawn()?,
        String::new(),
    );
    let mut line = String::new();
    BufReader::new(server.0.stderr.take().ok_or("stderr")?).read_line(&mut line)?;
    server.1 = line
        .trim()
        .strip_prefix("metric listening on ")
        .ok_or_else(|| format!("server failed: {line}"))?
        .to_owned();
    Ok(server)
}

impl Server {
    fn send(&self, method: &str, path: &str, token: &str, body: &str) -> TestResult<TcpStream> {
        let mut stream = TcpStream::connect(&self.1)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        write!(
            stream,
            "{method} /v1/query/{path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )?;
        Ok(stream)
    }

    fn post(&self, id: Uuid, body: &str) -> TestResult<TcpStream> {
        self.send("POST", &format!("local/{id}"), TOKEN, body)
    }

    fn cancel(&self, id: Uuid, status: u16) -> TestResult {
        response(
            self.send("DELETE", &format!("local/{id}"), TOKEN, "")?,
            status,
        )?;
        Ok(())
    }
}

fn response(mut stream: TcpStream, status: u16) -> TestResult<Value> {
    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;
    assert!(raw.starts_with(&format!("HTTP/1.1 {status} ")), "{raw}");
    let (_, body) = raw.split_once("\r\n\r\n").ok_or("response")?;
    if body.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_str(body)?)
}

#[test]
fn query_access() -> TestResult {
    let id = Uuid::new_v4();
    let source = config(1);
    let offline = serve(&source, "secret", false)?;
    response(offline.post(id, ITEMS)?, 404)?;
    for (bind, token) in [("0.0.0.0:0", TOKEN), ("127.0.0.1:0", "short")] {
        let output = command()
            .args(["serve", "--bind", bind, "--enable-query"])
            .env("METRIC_DORIS_CONFIG", source.to_string())
            .env("METRIC_DORIS_PASSWORD", "secret")
            .env("METRIC_QUERY_TOKEN", token)
            .output()?;
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8(output.stderr)?;
        assert!(!error.contains(token) && !error.contains("secret"));
    }
    let server = serve(&source, "secret", true)?;
    for (headers, status) in [
        (String::new(), 401),
        (
            format!("Authorization: Bearer {TOKEN}\r\nAuthorization: Bearer {TOKEN}\r\n"),
            401,
        ),
        (format!("Authorization: Bearer {TOKEN}\r\n"), 415),
    ] {
        let mut stream = TcpStream::connect(&server.1)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(
            stream,
            "POST /v1/query/local/{id} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Type: text/plain\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )?;
        let error = response(stream, status)?;
        assert!(!error.to_string().contains(TOKEN));
    }
    for method in ["POST", "DELETE"] {
        response(server.send(method, &format!("local/{id}"), "bad", "")?, 401)?;
        response(server.send(method, &format!("other/{id}"), TOKEN, "")?, 403)?;
        response(server.send(method, "local/not-an-id", TOKEN, "")?, 400)?;
    }
    for (body, status, code) in [
        ("{\"password\":\"secret\"}".into(), 400, "INVALID_REQUEST"),
        ("x".repeat(262145), 413, "RESOURCE_LIMIT"),
        (
            ITEMS.replace("cost >= 0", "cost >= 1"),
            422,
            "UNVERIFIED_COMBINATION",
        ),
    ] {
        let error = response(server.post(id, &body)?, status)?;
        assert_eq!(error["error"]["code"], code);
        assert_eq!(error["query_id"], id.to_string());
        assert!(!error.to_string().contains("secret"));
        assert!(error.get("rows").is_none());
    }
    Ok(())
}

fn handshake(listener: &TcpListener) -> TestResult<TcpStream> {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Ok(stream),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until =>
            {
                sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn disconnect_cleanup(port: u16, password: &str, admin: &mut mysql::Conn) -> TestResult {
    use std::io::copy;
    use std::net::Shutdown;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let server = serve(&config(listener.local_addr()?.port()), password, true)?;
    let timeout = Some(Duration::from_secs(6));
    let relay = |mut upstream: TcpStream, mut downstream: TcpStream| {
        let _ = copy(&mut upstream, &mut downstream);
        let _ = downstream.shutdown(Shutdown::Write);
    };
    let connect = || -> TestResult<(TcpStream, TcpStream)> {
        let local = handshake(&listener)?;
        local.set_nonblocking(false)?;
        let remote = TcpStream::connect(("127.0.0.1", port))?;
        local.set_read_timeout(timeout)?;
        remote.set_read_timeout(timeout)?;
        Ok((local, remote))
    };
    let sessions = |admin: &mut mysql::Conn| -> TestResult<usize> {
        Ok(admin
            .query::<mysql::Row, _>("SHOW PROCESSLIST")?
            .iter()
            .filter(|row| row.get::<String, _>("User").as_deref() == Some("metric_reader"))
            .count())
    };
    for (disconnect, break_control) in [(true, false), (false, false), (false, true)] {
        let id = Uuid::new_v4();
        let post = server.post(id, ITEMS)?;
        let (mut local, mut remote) = connect().map_err(|error| format!("worker: {error}"))?;
        thread::scope(|scope| -> TestResult {
            let upstream = remote.try_clone()?;
            let downstream = local.try_clone()?;
            scope.spawn(move || relay(upstream, downstream));
            loop {
                let mut header = [0; 4];
                local
                    .read_exact(&mut header)
                    .map_err(|error| format!("packet: {error}"))?;
                let length = u32::from_le_bytes([header[0], header[1], header[2], 0]);
                assert!(length < 65536);
                let mut packet = vec![0; length as usize];
                local.read_exact(&mut packet)?;
                if packet == b"\x03USE readonly_lab" {
                    break;
                }
                remote.write_all(&header)?;
                remote.write_all(&packet)?;
            }
            assert_eq!(sessions(admin)?, 1);
            if !break_control {
                let pending = if disconnect {
                    drop(post);
                    None
                } else {
                    server.cancel(id, 202)?;
                    Some(post)
                };
                let (control, backend) = connect().map_err(|error| format!("control: {error}"))?;
                let upstream = backend.try_clone()?;
                let downstream = control.try_clone()?;
                scope.spawn(move || relay(upstream, downstream));
                relay(control, backend);
                let deadline = Instant::now() + Duration::from_secs(2);
                while sessions(admin)? != 0 {
                    assert!(Instant::now() < deadline, "reader still connected");
                    sleep(Duration::from_millis(20));
                }
                if let Some(post) = pending {
                    assert_eq!(response(post, 409)?["error"]["code"], "CANCELLED");
                }
            } else {
                server.cancel(id, 202)?;
                drop(handshake(&listener).map_err(|error| format!("cancel: {error}"))?);
                remote.shutdown(Shutdown::Both)?;
                let error = response(post, 502)?;
                assert_eq!(error["error"]["code"], "CANCEL_UNCONFIRMED");
                let blocked = response(server.post(Uuid::new_v4(), ITEMS)?, 503)?;
                assert_eq!(blocked["error"]["code"], "CANCEL_UNCONFIRMED");
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn query_lifecycle() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let mut source = config(listener.local_addr()?.port());
    source["timeout_secs"] = json!(2);
    let server = serve(&source, "secret", true)?;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let post = server.post(first, ITEMS)?;
    let held = handshake(&listener)?;
    response(server.post(first, ITEMS)?, 409)?;
    let disconnected = server.post(second, ITEMS)?;
    let other = handshake(&listener)?;
    server.cancel(first, 202)?;
    drop(disconnected);
    response(server.post(Uuid::new_v4(), ITEMS)?, 503)?;
    drop(held);
    assert_eq!(response(post, 409)?["error"]["code"], "CANCELLED");
    server.cancel(first, 404)?;
    drop(other);
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let mut check = server.send("DELETE", &format!("local/{second}"), TOKEN, "")?;
        let mut raw = String::new();
        check.read_to_string(&mut raw)?;
        if raw.starts_with("HTTP/1.1 404 ") {
            break;
        }
        assert!(raw.starts_with("HTTP/1.1 202 ") && Instant::now() < deadline);
        sleep(Duration::from_millis(10));
    }
    let post = server.post(first, ITEMS)?;
    let slow = handshake(&listener)?;
    let start = Instant::now();
    assert_eq!(response(post, 504)?["error"]["code"], "TIMEOUT");
    assert!(start.elapsed() < Duration::from_secs(4));
    response(server.post(first, ITEMS)?, 409)?;
    drop(slow);
    drop(listener);
    response(server.post(second, ITEMS)?, 502)?;
    Ok(())
}

#[test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
fn http_queries_local_doris() -> TestResult {
    let (_container, options, mut admin) = cluster::start("doris-4.1.3-rc02-7126cf65d96")?;
    let port = Opts::from(options).get_tcp_port();
    let source = config(port);
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    cluster::load_table(&mut admin, "sales_detail", cluster::items()?)?;
    let password = Uuid::new_v4().to_string();
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.sales_detail TO 'metric_reader'@'%'")?;
    let server = serve(&source, &password, true)?;
    let mut request: Value = serde_json::from_str(ITEMS)?;
    let sql = request["query"].as_str().ok_or("query")?.to_owned();
    for statement in [
        sql.clone(),
        format!("{sql} WHERE category > 100"),
        "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category".into(),
    ] {
        request["query"] = json!(statement);
        let body = request.to_string();
        let output = run(query(&source, &password).args(STDIN), &body)?;
        assert!(output.status.success());
        let mut expected: Value = serde_json::from_slice(&output.stdout)?;
        let id = Uuid::new_v4();
        expected["query_id"] = json!(id.to_string());
        let actual = response(server.post(id, &body)?, 200)?;
        assert_eq!(actual, expected);
        println!("{actual}");
    }
    for (key, limit, code) in [
        ("max_rows", 1, "ROW_LIMIT"),
        ("max_bytes", 12, "BYTE_LIMIT"),
    ] {
        let mut limited = source.clone();
        limited[key] = json!(limit);
        let server = serve(&limited, &password, true)?;
        let id = Uuid::new_v4();
        let error = response(server.post(id, &request.to_string())?, 502)?;
        assert_eq!(
            error,
            json!({"query_id":id.to_string(),"error":{"code":code,"stage":"execute"}})
        );
        assert_eq!(
            response(server.post(Uuid::new_v4(), ITEMS)?, 200)?["rows"],
            json!([["8.5000", "2.006", "2"]])
        );
    }
    for (setting, default) in [
        ("sql_select_limit", i64::MAX),
        ("default_order_by_limit", -1),
    ] {
        admin.query_drop(format!("SET GLOBAL {setting}=1"))?;
        let body = request.to_string();
        let error = response(server.post(Uuid::new_v4(), &body)?, 502)?;
        assert_eq!(error["error"]["code"], "SESSION_FAILED");
        assert!(error.get("rows").is_none());
        failure(
            run(query(&source, &password).args(STDIN), &body)?,
            1,
            "SESSION_FAILED",
            "execute",
        )?;
        admin.query_drop(format!("SET GLOBAL {setting}={default}"))?;
    }
    let recovered = response(server.post(Uuid::new_v4(), &request.to_string())?, 200)?;
    assert_eq!(recovered["rows"].as_array().ok_or("rows")?.len(), 3);
    disconnect_cleanup(port, &password, &mut admin)?;
    Ok(())
}
