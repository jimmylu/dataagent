use super::*;
use mysql::prelude::Queryable;
use objects::read;
use registration::{
    discovery, entry, laboratory, model, register, registered_request, result_rows, run_query,
};
use registry::{upgrade, verify};

const AUDITOR: &str = "3123456789abcdef0123456789abcdef";
const BLIND: &str = "4123456789abcdef0123456789abcdef";
const BULK: &str = "5123456789abcdef0123456789abcdef";

fn dependents(server: &Server, token: &str, args: &[&str]) -> TestResult<Output> {
    let mut all = vec!["dependents"];
    all.extend(args);
    invoke(&server.1, token, "catalog", &all, &Value::Null)
}

fn scalar(fixture: &Fixture, query: &str) -> TestResult<String> {
    let output = Command::new("psql")
        .args([
            "-X",
            "-At",
            "-h",
            &fixture.cluster.0,
            "-p",
            &fixture.port.to_string(),
            "-U",
            "postgres",
            "-d",
            "postgres",
            "-c",
            query,
        ])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[test]
fn dependents_cli() -> TestResult {
    let help = metric()
        .args(["catalog", "dependents", "--help"])
        .output()?;
    assert!(help.status.success(), "{help:?}");
    let text = String::from_utf8(help.stdout)?;
    assert!(text.contains("--version") && text.contains("--compare") && text.contains("--model"));
    // 本地拒绝必须发生在任何连接之前：监听端口在全部调用后仍无入站连接。
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?.to_string();
    for args in [
        vec![],
        vec!["a.b"],
        vec!["Sales"],
        vec!["00000000-0000-0000-0000-000000000000"],
        vec!["sales", "--version", "0"],
        vec!["sales", "--compare", "0"],
        vec!["sales", "--version", "two"],
        vec!["sales", "--version", "2", "--compare", "2"],
        vec!["sales", "--model", "Bad-Name"],
        vec!["sales", "--unknown", "1"],
    ] {
        let output = metric()
            .args(["catalog", "dependents"])
            .args(&args)
            .env("METRIC_CATALOG_ADDR", &address)
            .env("METRIC_CATALOG_TOKEN", TOKEN)
            .output()?;
        assert_eq!(output.status.code(), Some(2), "{args:?} {output:?}");
        rejected(output, 2, "INVALID_REQUEST")?;
    }
    assert_eq!(
        listener.accept().err().map(|error| error.kind()),
        Some(std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn dependents_visibility() -> TestResult {
    let mut fixture = registry::setup()?;
    let mut wider = fixture.config["sources"][0]["table"].clone();
    wider["columns"]
        .as_array_mut()
        .ok_or("columns")?
        .push(json!({"name":"batch","type":"int64","nullable":true}));
    let bulk: Vec<String> = (1..=33).map(|index| format!("bulk_{index:02}")).collect();
    {
        let sources = fixture.config["sources"].as_array_mut().ok_or("sources")?;
        sources.push(json!({"workspace":"shop","id":"stock","version":2,"table":wider}));
        fixture.config["identities"][0]["access"]["models"] =
            json!(["inventory_metrics", "hidden_metrics"]);
        let identities = fixture.config["identities"]
            .as_array_mut()
            .ok_or("identities")?;
        identities.push(
            json!({"workspace":"shop","actor":"bulk","token":BULK,"write":true,
            "sources":["stock"],"access":{"models":bulk,"read":true}}),
        );
    }
    let renamed = |name: &str| -> TestResult<Value> {
        let mut draft = fixture.draft.clone();
        draft["name"] = json!(name);
        let sql = draft["queries"][0]["sql"].as_str().ok_or("sql")?;
        draft["queries"][0]["sql"] = json!(sql.replace("inventory_metrics", name));
        Ok(draft)
    };
    let create = ["create", "--request", "-", "--key"];
    let server = fixture.start()?;
    // 格式 5 之前没有对象身份，入口按不存在处理。
    rejected(
        dependents(&server, TOKEN, &["inventory_snapshots"])?,
        2,
        "NOT_FOUND",
    )?;
    for name in ["inventory_metrics", "hidden_metrics"] {
        let mut args = create.to_vec();
        args.push(name);
        success(call(&server.1, TOKEN, &args, &renamed(name)?)?)?;
    }
    for name in &bulk {
        let mut args = create.to_vec();
        args.push(name);
        success(call(&server.1, BULK, &args, &renamed(name)?)?)?;
    }
    drop(server);
    fixture.run(&format!(
        "INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')))",
        fixture.reader
    ))?;
    fixture.run("INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
        SELECT 'shop','inventory_metrics',number,1,'stock',1,7,'owner',false,'{}','release'||number,sha256('test') FROM generate_series(1,3) number;
        INSERT INTO metric.events(workspace,actor,action,outcome,name,publication)
        VALUES ('shop','owner','revoke','accepted','inventory_metrics',1)")?;
    upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    let table = scalar(
        &fixture,
        "SELECT object_id FROM metric.objects WHERE workspace='shop' AND kind='TABLE'",
    )?;
    let view = scalar(
        &fixture,
        "SELECT object_id FROM metric.objects WHERE workspace='shop' AND legacy_key='inventory_metrics'",
    )?;
    let hidden = scalar(
        &fixture,
        "SELECT object_id FROM metric.objects WHERE workspace='shop' AND legacy_key='hidden_metrics'",
    )?;
    let full = json!({"id":table,"describe":true,"history":true});
    let both = json!(["inventory_metrics", "hidden_metrics"]);
    fixture.config["identities"][0]["access"] = json!({"models":["inventory_metrics"],"read":true,
        "discover":true,"objects":[full,{"id":view,"describe":true}]});
    fixture.config["identities"][1]["access"]["objects"] = json!([full]);
    fixture.config["identities"][2]["access"] =
        json!({"models":["inventory_metrics"],"objects":[{"id":table,"describe":true}]});
    fixture.config["identities"][3]["access"]["objects"] = json!([full]);
    {
        let identities = fixture.config["identities"]
            .as_array_mut()
            .ok_or("identities")?;
        identities.push(
            json!({"workspace":"shop","actor":"auditor","token":AUDITOR,"write":true,
            "sources":["stock"],"managed":{"retire":true},
            "access":{"models":both,"read":true,"objects":[full]}}),
        );
        identities.push(
            json!({"workspace":"shop","actor":"blind","token":BLIND,"write":false,
            "sources":[],"access":{"models":both,"read":true,"objects":[full]}}),
        );
    }
    let server = fixture.start()?;
    let mut next = fixture.draft.clone();
    next["expected_head"] = json!(1);
    next["sources"] = json!([{"id":"stock","version":2}]);
    success(call(
        &server.1,
        TOKEN,
        &[
            "save",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "second",
        ],
        &next,
    )?)?;

    let columns = json!([
        "amount",
        "approved",
        "quantity",
        "region",
        "snapshot_day",
        "warehouse"
    ]);
    let pinned = json!({"object_id":view,"model":"inventory_metrics","revision":1,"head":false,
        "publications":[
            {"publication":3,"binding_version":7,"state":"current"},
            {"publication":2,"binding_version":7,"state":"superseded"},
            {"publication":1,"binding_version":7,"state":"revoked"}],
        "columns":columns});
    let concealed = json!({"object_id":hidden,"model":"hidden_metrics","revision":1,"head":true,
        "publications":[],"columns":columns});
    let listing = |dependents: Value| {
        json!({"object_id":table,"name":"local.default.inventory_snapshots","version":1,
            "latest":2,"dependents":dependents})
    };

    // 只能读取一个模型的身份：另一个模型不出现，响应里也没有数量或提示。
    let old = ["--version", "1"];
    for target in [
        table.as_str(),
        "inventory_snapshots",
        "local.default.inventory_snapshots",
    ] {
        let mut args = vec![target];
        args.extend(old);
        assert_eq!(
            success(dependents(&server, TOKEN, &args)?)?,
            listing(json!([pinned]))
        );
    }
    let everything = [table.as_str(), "--version", "1"];
    assert_eq!(
        success(dependents(&server, AUDITOR, &everything)?)?,
        listing(json!([concealed, pinned]))
    );
    let mut only = everything.to_vec();
    only.extend(["--model", "hidden_metrics"]);
    assert_eq!(
        success(dependents(&server, AUDITOR, &only)?)?,
        listing(json!([concealed]))
    );
    only[4] = "absent_model";
    assert_eq!(
        success(dependents(&server, AUDITOR, &only)?)?,
        listing(json!([]))
    );
    // 没有来源引用权的身份读不到定义，同样只看到空列表。
    assert_eq!(
        success(dependents(&server, BLIND, &everything)?)?,
        listing(json!([]))
    );
    // 无定义读取权且无历史权限：最新版本可查但没有依赖，旧版本与对照按不存在处理。
    assert_eq!(
        success(dependents(&server, PEER, &[&table])?)?,
        json!({"object_id":table,"name":"local.default.inventory_snapshots","version":2,
            "latest":2,"dependents":[]})
    );
    success(dependents(&server, PEER, &[&table, "--version", "2"])?)?;
    for args in [
        [table.as_str(), "--version", "1"],
        [table.as_str(), "--compare", "1"],
    ] {
        rejected(dependents(&server, PEER, &args)?, 2, "NOT_FOUND")?;
    }
    // 跨工作区、指标视图目标、不存在的版本和对象。
    rejected(dependents(&server, OTHER, &[&table])?, 2, "NOT_FOUND")?;
    // 以 404 掩盖的模型授权拒绝仍落审计，事件带原因与路径里的模型名。
    read(&server, TOKEN, "assets/published/hidden_metrics", 404)?;
    for args in [
        vec![view.as_str()],
        vec!["inventory_metrics"],
        vec!["missing_table"],
        vec![table.as_str(), "--version", "9"],
        vec![table.as_str(), "--compare", "9"],
    ] {
        rejected(dependents(&server, TOKEN, &args)?, 2, "NOT_FOUND")?;
    }

    // 对照：新增列只需复核，旧版本上的模型不受影响；反向对照为删除未使用的列。
    let review = json!({"source/rows":{"verdict":"review","reason":"source_changed"}});
    let forward = success(dependents(
        &server,
        TOKEN,
        &[&table, "--version", "1", "--compare", "2"],
    )?)?;
    let mut expected = listing(json!([pinned]));
    expected["compare"] = json!(2);
    expected["table_changed"] = json!(false);
    expected["changes"] = json!([{"column":"batch","change":"added",
        "after":{"ordinal":6,"type":"int64","nullable":true}}]);
    expected["dependents"][0]["verdict"] = json!("review");
    expected["dependents"][0]["reasons"] = review.clone();
    expected["dependents"][0]["affected"] = json!([]);
    assert_eq!(forward, expected);
    let backward = success(dependents(&server, TOKEN, &[&table, "--compare", "1"])?)?;
    assert_eq!(
        backward,
        json!({"object_id":table,"name":"local.default.inventory_snapshots","version":2,
            "latest":2,"compare":1,"table_changed":false,
            "changes":[{"column":"batch","change":"removed",
                "before":{"ordinal":6,"type":"int64","nullable":true}}],
            "dependents":[{"object_id":view,"model":"inventory_metrics","revision":2,"head":true,
                "publications":[],"columns":columns,"verdict":"review","reasons":review,
                "affected":[]}]})
    );

    // 依赖版本超过 32 个时拒绝，用 model 收窄后可读。
    rejected(dependents(&server, BULK, &everything)?, 2, "RESOURCE_LIMIT")?;
    let mut narrowed = everything.to_vec();
    narrowed.extend(["--model", "bulk_07"]);
    let narrowed = success(dependents(&server, BULK, &narrowed)?)?;
    assert_eq!(narrowed["dependents"].as_array().map(Vec::len), Some(1));
    assert_eq!(narrowed["dependents"][0]["model"], "bulk_07");

    // 服务端参数校验：CLI 会在本地拦截的输入直接走 HTTP。
    for query in [
        "version=0",
        "version=abc",
        "version=",
        "version=1&compare=1",
        "compare=2",
        "extra=1",
        "version=1&version=1",
        "model=Bad-Name",
    ] {
        read(
            &server,
            TOKEN,
            &format!("catalog/objects/{table}/dependents?{query}"),
            400,
        )?;
    }
    read(&server, TOKEN, "catalog/objects/a.b/dependents", 400)?;
    read(
        &server,
        "ffffffffffffffffffffffffffffffff",
        &format!("catalog/objects/{table}/dependents"),
        401,
    )?;

    // 已退役模型不再列出。
    let retire = json!({"statement":"DROP VIEW hidden_metrics","expected_head":1});
    success(lifecycle::ddl(&server, AUDITOR, "retire", &retire)?)?;
    assert_eq!(
        success(dependents(&server, AUDITOR, &everything)?)?,
        listing(json!([pinned]))
    );
    // 读取不写目录状态；失败请求仍留有审计。
    verify(&fixture, "(SELECT count(*)=2 FROM metric.object_versions JOIN metric.objects USING(workspace,object_id)
            WHERE workspace='shop' AND objects.kind='TABLE')
        AND (SELECT count(*)=3 FROM metric.publications)
        AND EXISTS(SELECT FROM metric.events WHERE action='read' AND outcome='RESOURCE_LIMIT' AND actor='bulk'
            AND reason='rejected:validation:request_too_large:RESOURCE_LIMIT')
        AND EXISTS(SELECT FROM metric.events WHERE workspace='other' AND action='read' AND outcome='NOT_FOUND'
            AND reason='denied:authz:not_authorized:NOT_FOUND')
        AND EXISTS(SELECT FROM metric.events WHERE workspace='shop' AND actor='owner' AND action='read'
            AND outcome='NOT_FOUND' AND name='hidden_metrics'
            AND reason='denied:authz:not_authorized:NOT_FOUND')")?;
    drop(server);

    // 撤掉 describe 后同一张表按不存在处理。
    fixture.config["identities"][0]["access"]["objects"] = json!([{"id":table,"discover":true}]);
    let server = fixture.start()?;
    rejected(dependents(&server, TOKEN, &[&table])?, 2, "NOT_FOUND")?;
    Ok(())
}

fn buyer_model(id: &Value, version: i64) -> Value {
    json!({
        "name": "buyer_metrics",
        "expected_head": 0,
        "definition": "version: 0.1\nsource: sales\ndimensions: [{name: bucket, expr: bucket}]\nmeasures: [{name: buyers, expr: COUNT(DISTINCT buyer)}]\n",
        "sources": [{"id": id, "version": version}],
        "queries": [{"name": "reach",
            "sql": "SELECT bucket, MEASURE(buyers) AS b FROM buyer_metrics GROUP BY bucket"}]
    })
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn evolution_lifecycle() -> TestResult {
    // 手算样例：bucket=1 的 qty 合计 5、非空 2 行、买家 1 人；bucket=2 的 qty 全空、买家 1 人。
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    laboratory(&mut admin)?;
    admin.query_drop(
        "CREATE TABLE sale_detail (bucket bigint NULL, qty bigint NULL, buyer bigint NULL)
         DUPLICATE KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1 PROPERTIES('replication_num'='1')",
    )?;
    admin.query_drop("INSERT INTO sale_detail VALUES (1,2,10),(1,3,10),(2,NULL,11)")?;
    let mut fixture = discovery(mysql::Opts::from(options).get_tcp_port())?;
    let server = fixture.start()?;
    let first = success(register(
        &server.1,
        TOKEN,
        "sale",
        &registered_request("sales", "sale_detail", 0),
    )?)?;
    assert_eq!(first["version"], 1);
    drop(server);
    let id = first["object_id"].clone();
    let table = id.as_str().ok_or("object_id")?.to_owned();

    fixture.managed["quota"] = json!(2);
    for grant in ["publish", "rollback", "historical"] {
        fixture.config["identities"][0]["managed"][grant] = json!(true);
    }
    fixture.config["identities"][0]["access"] = json!({
        "models":["sales_metrics","buyer_metrics"],"read":true,"discover":true,
        "objects":[{"id":id,"reference":true,"describe":true,"history":true}]});
    fixture.config["identities"][0]["sources"] = json!(["stock", id]);
    let old_binding = entry(&first, 7, &["bucket", "qty", "buyer"])?;
    fixture.managed["registered"] = json!([old_binding]);
    let server = fixture.start()?;
    for (key, draft) in [
        ("sales", model("sales_metrics", "sales", &id, 1)),
        ("buyers", buyer_model(&id, 1)),
    ] {
        success(call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", key],
            &draft,
        )?)?;
    }
    let release = |server: &Server, name: &str, key: &str, body: Value| {
        call(
            &server.1,
            TOKEN,
            &["publish", name, "--request", "-", "--key", key],
            &body,
        )
    };
    let initial = json!({"revision":1,"expected_publication":0,"expected_binding_version":7,"reviewed":false});
    for name in ["sales_metrics", "buyer_metrics"] {
        let published = success(release(&server, name, name, initial.clone())?)?;
        assert_eq!(published["publication"], 1);
        assert_eq!(published["binding_version"], 7);
    }
    let regional = json!({"rows":[["1","5","2"],["2",null,"0"]]});
    let query = |server: &Server, model: &str, name: &str| {
        run_query(&server.1, model, name, &Uuid::new_v4().to_string())
    };
    assert_eq!(
        result_rows(&success(query(&server, "sales_metrics", "regional")?)?)?,
        result_rows(&regional)?
    );
    assert_eq!(
        result_rows(&success(query(&server, "buyer_metrics", "reach")?)?)?,
        result_rows(&json!({"rows":[["1","1"],["2","1"]]}))?
    );
    let current = json!([{"publication":1,"binding_version":7,"state":"current"}]);
    let before = success(dependents(&server, TOKEN, &["sales"])?)?;
    assert_eq!(before["version"], 1);
    assert_eq!(before["latest"], 1);
    assert_eq!(before.get("changes"), None);
    assert_eq!(before["dependents"][0]["model"], "buyer_metrics");
    assert_eq!(
        before["dependents"][0]["columns"],
        json!(["bucket", "buyer"])
    );
    assert_eq!(before["dependents"][0].get("verdict"), None);
    assert_eq!(before["dependents"][1]["model"], "sales_metrics");
    assert_eq!(before["dependents"][1]["columns"], json!(["bucket", "qty"]));
    assert_eq!(before["dependents"][1]["publications"], current);

    // 删列是异步作业：列数稳定为 2 后再继续。
    admin.query_drop("ALTER TABLE sale_detail DROP COLUMN buyer")?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while admin.query::<mysql::Row, _>("DESC sale_detail")?.len() != 2 {
        assert!(Instant::now() < deadline, "删列尚未生效");
        std::thread::sleep(Duration::from_millis(250));
    }
    // 实表已变：固定旧版本的两个发布都被拒绝，包括没有使用被删列的模型。
    for (model, name) in [("sales_metrics", "regional"), ("buyer_metrics", "reach")] {
        rejected(query(&server, model, name)?, 2, "POLICY_BLOCKED")?;
    }

    // 两个并发刷新只产生一个新版本，输掉的一方得到冲突。
    let refresh = registered_request("sales", "sale_detail", 1);
    let (left, right) = std::thread::scope(|scope| {
        let flight = scope.spawn(|| {
            register(&server.1, TOKEN, "refresh-a", &refresh).map_err(|error| error.to_string())
        });
        let right = register(&server.1, TOKEN, "refresh-b", &refresh);
        (flight.join(), right)
    });
    let left = left.map_err(|_| "thread")??;
    let right = right?;
    let (key, winner, loser) = if left.status.success() {
        ("refresh-a", left, right)
    } else {
        ("refresh-b", right, left)
    };
    let second = success(winner)?;
    assert_eq!(second["version"], 2);
    assert_eq!(second["object_id"], id);
    rejected(loser, 2, "CONFLICT")?;
    assert_eq!(success(register(&server.1, TOKEN, key, &refresh)?)?, second);
    verify(&fixture, "(SELECT count(*)=2 FROM metric.object_versions JOIN metric.objects USING(workspace,object_id)
        WHERE workspace='shop' AND local_name='sales')")?;

    // 差异与影响：被删列只被买家模型使用，判定指向其度量、登记查询和当前发布。
    let impact = success(dependents(
        &server,
        TOKEN,
        &["sales", "--version", "1", "--compare", "2"],
    )?)?;
    assert_eq!(
        impact,
        json!({"object_id":table,"name":"local.default.sales","version":1,"latest":2,"compare":2,
            "table_changed":false,
            "changes":[{"column":"buyer","change":"removed",
                "before":{"ordinal":2,"type":"int64","nullable":true}}],
            "dependents":[
                {"object_id":impact["dependents"][0]["object_id"],"model":"buyer_metrics",
                 "revision":1,"head":true,"publications":current,"columns":["bucket","buyer"],
                 "verdict":"breaking",
                 "reasons":{"model":{"verdict":"breaking","reason":"invalid_model"}},
                 "affected":[{"path":"measure/buyers","columns":["buyer"]},
                             {"path":"query/reach","columns":["buyer"]}]},
                {"object_id":impact["dependents"][1]["object_id"],"model":"sales_metrics",
                 "revision":1,"head":true,"publications":current,"columns":["bucket","qty"],
                 "verdict":"review",
                 "reasons":{"source/rows":{"verdict":"review","reason":"source_changed"}},
                 "affected":[]}]})
    );
    assert_eq!(
        success(dependents(&server, TOKEN, &["sales"])?)?,
        json!({"object_id":table,"name":"local.default.sales","version":2,"latest":2,"dependents":[]})
    );
    drop(server);

    // 新绑定就位：旧发布仍固定旧版本，不随部署切换。
    let new_binding = entry(&second, 8, &["bucket", "qty"])?;
    fixture.managed["registered"] = json!([old_binding, new_binding]);
    let server = fixture.start()?;
    rejected(
        query(&server, "sales_metrics", "regional")?,
        2,
        "POLICY_BLOCKED",
    )?;
    let mut broken = buyer_model(&id, 2);
    broken["expected_head"] = json!(1);
    rejected(
        call(
            &server.1,
            TOKEN,
            &["save", "buyer_metrics", "--request", "-", "--key", "broken"],
            &broken,
        )?,
        2,
        "INVALID_MODEL",
    )?;
    let mut next = model("sales_metrics", "sales", &id, 2);
    next["expected_head"] = json!(1);
    success(call(
        &server.1,
        TOKEN,
        &["save", "sales_metrics", "--request", "-", "--key", "next"],
        &next,
    )?)?;
    let mut promote = json!({"revision":2,"expected_publication":1,"expected_binding_version":8,"reviewed":false});
    rejected(
        release(&server, "sales_metrics", "unreviewed", promote.clone())?,
        2,
        "REVIEW_REQUIRED",
    )?;
    promote["reviewed"] = json!(true);
    let promoted = success(release(&server, "sales_metrics", "promote", promote)?)?;
    assert_eq!(promoted["publication"], 2);
    assert_eq!(promoted["binding_version"], 8);
    let fresh = success(query(&server, "sales_metrics", "regional")?)?;
    assert_eq!(fresh["binding_version"], 8);
    assert_eq!(result_rows(&fresh)?, result_rows(&regional)?);
    let old = success(dependents(&server, TOKEN, &["sales", "--version", "1"])?)?;
    assert_eq!(old["dependents"][1]["revision"], 1);
    assert_eq!(old["dependents"][1]["head"], false);
    assert_eq!(
        old["dependents"][1]["publications"],
        json!([{"publication":1,"binding_version":7,"state":"superseded"}])
    );
    let latest = success(dependents(&server, TOKEN, &["sales"])?)?;
    assert_eq!(latest["dependents"].as_array().map(Vec::len), Some(1));
    assert_eq!(latest["dependents"][0]["revision"], 2);
    assert_eq!(
        latest["dependents"][0]["publications"],
        json!([{"publication":2,"binding_version":8,"state":"current"}])
    );

    // 历史回放与回滚到旧发布都要通过旧绑定核对实表，被拒绝后当前发布不变。
    let history = |server: &Server| -> TestResult<Value> {
        success(call(
            &server.1,
            TOKEN,
            &["history", "sales_metrics"],
            &Value::Null,
        )?)
    };
    let recorded = history(&server)?;
    assert_eq!(recorded["publications"].as_array().map(Vec::len), Some(2));
    rejected(
        call(
            &server.1,
            TOKEN,
            &[
                "query",
                "--id",
                &Uuid::new_v4().to_string(),
                "--request",
                "-",
            ],
            &json!({"model":"sales_metrics","query_name":"regional","publication":1}),
        )?,
        2,
        "POLICY_BLOCKED",
    )?;
    let back = json!({"publication":1,"expected_publication":2,"reason":"schema_drift"});
    let rollback = |server: &Server, key: &str| {
        call(
            &server.1,
            TOKEN,
            &["rollback", "sales_metrics", "--request", "-", "--key", key],
            &back,
        )
    };
    rejected(rollback(&server, "back")?, 2, "POLICY_BLOCKED")?;
    assert_eq!(history(&server)?, recorded);
    assert_eq!(
        result_rows(&success(query(&server, "sales_metrics", "regional")?)?)?,
        result_rows(&regional)?
    );
    drop(server);

    // 移除旧绑定后，回滚在绑定核对处被拒绝；当前发布继续可用。
    fixture.managed["registered"] = json!([new_binding]);
    let server = fixture.start()?;
    rejected(rollback(&server, "unbound")?, 2, "BINDING_MISMATCH")?;
    assert_eq!(history(&server)?, recorded);
    let survivor = success(query(&server, "sales_metrics", "regional")?)?;
    assert_eq!(survivor["publication"], 2);
    assert_eq!(result_rows(&survivor)?, result_rows(&regional)?);
    Ok(())
}
