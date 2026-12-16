# 在自己电脑上部署 Metric View，用命令行查一次库存

准备一台电脑就够了。我们会编译两个程序，把服务端装进 Docker，把命令行客户端 `metric` 留在电脑上。最后用 `metric` 发布一个库存模型，查到 **12 件、12.60 元**。往数据库多写一天的库存，再查一次，应该变成 **14 件、14.80 元**。

| 在哪里运行 | 名字 | 用途 |
|---|---|---|
| 电脑的终端 | `metric` | 创建模型、发布、查库存、看查询记录 |
| Docker 容器 | `metric-api` | 接收客户端请求，连接下面两个库 |
| Docker 容器 | `metric-lab-pg` | PostgreSQL 保存模型版本、发布记录和审计记录 |
| Docker 容器 | `metric-lab-doris` | Doris 保存仓库每天的库存明细，计算查询结果 |

这套环境只供单机测试。服务通过隔离网络访问数据库，数据库连接未加密。电脑只在 `127.0.0.1:18443` 开放服务。测试账号同时有发布、执行和审计权限，证书有效期 30 天。不要接入公司数据库或放入真实业务数据。

**第一次做**，按顺序复制每个代码框里的完整命令，始终用同一个终端。有报错就停在这一步，先看文末的排错表。**已经做过一次**，直接去第 10 节，别再初始化数据库。

## 1. 准备电脑和源码

以下步骤适用于 Intel Mac 或 x86_64 Linux。实测机器是 Intel Mac，Docker 分配了约 8 GB 内存。建议预留 40 GB 磁盘空间。第一次编译和下载 Doris 镜像都需要联网，可能要等较长时间。Apple 芯片 Mac 和 ARM Linux 没有按本文验证。

1. Mac 安装并打开 [Docker Desktop](https://www.docker.com/products/docker-desktop/)，等引擎启动。安装 [Homebrew](https://brew.sh/)，在终端执行 `xcode-select --install` 安装编译工具（已安装可跳过），再执行 `brew install jq openssl@3 python@3.14 cmake`。
2. 如果用的是 Ubuntu，改用 [Docker Engine 安装说明](https://docs.docker.com/engine/install/ubuntu/) 安装 Docker 和 Compose 插件，确认当前用户能运行 `docker ps`。执行 `sudo apt update && sudo apt install -y build-essential pkg-config cmake jq openssl python3 curl ca-certificates`。
3. 按 [rustup](https://rustup.rs/) 的指引安装 Rust，选择默认安装，重新打开终端。项目会根据 `rust-toolchain.toml` 选择 Rust 1.98.1。
4. 取包含 **047 容器交付** 的源码。如果拿到的是 `metric-lab-source.tar.gz`，将它放到个人主目录，执行下面三行。已有源码的读者直接在源码根目录打开终端，跳过解压。

```bash
mkdir "$HOME/metric-src" &&
tar -xzf "$HOME/metric-lab-source.tar.gz" -C "$HOME/metric-src" &&
cd "$HOME/metric-src"
```

在源码目录执行 `bash` 并回车，后面的命令都在这个 Bash 里运行。先确认文件和工具齐全。

```bash
if [ "$(uname -s)" = Darwin ]; then
  export PATH="$(brew --prefix openssl@3)/bin:$PATH"
fi
uname -m
ls Cargo.lock rust-toolchain.toml deploy/{Dockerfile,Dockerfile.dockerignore,compose.yaml}
rustc --version
cargo --version
openssl version
jq --version
python3 --version
docker compose version
docker info --format '{{.OSType}} {{.Architecture}}'
docker context show
docker ps
docker ps -a --filter name=metric-lab
docker volume ls --filter name=metric-lab
docker network ls --filter name=metric-lab
```

第一行应为 `x86_64`，Docker 应为 `linux x86_64`，OpenSSL 用 3 或 4。缺 `deploy/compose.yaml` 或 `deploy/Dockerfile` 时先换源码，046 版没有这两个文件。以下操作使用本机 Docker，若当前连的是远程主机，请先切回本机。最后三条命令应该只有表头。若已经有同名容器、数据卷或网络，先确认它们属于哪个环境，别往已有库里导入数据。

## 2. 编译客户端和服务端

先编译你在终端用的客户端。结束时会显示 `metric 0.1.0`。

```bash
cargo build --locked --release -p metric-cli &&
./target/release/metric --version
```

服务端要在 Linux 容器里运行。**下面两段只选一段**。

**Intel Mac** 需要额外安装交叉编译工具。它们放在源码目录下的 `.artifacts` 中，关闭终端后不会改变系统的 Python。

```bash
rustup target add x86_64-unknown-linux-gnu &&
python3.14 -m venv .artifacts/lab-tools &&
.artifacts/lab-tools/bin/python -m pip install cargo-zigbuild==0.25.0 ziglang==0.14.1 &&
PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release \
  --target x86_64-unknown-linux-gnu.2.35 -p metric-server -j 6 &&
export SERVER_DIR="$PWD/target/x86_64-unknown-linux-gnu/release"
```

**Linux x86_64** 直接编译。

```bash
cargo build --locked --release -p metric-server &&
export SERVER_DIR="$PWD/target/release"
```

## 3. 打包容器镜像

先在个人主目录建一个专用目录 `metric-lab`，放客户端、镜像归档、密码和配置。这里的 `umask 077` 让新建的目录只有自己能打开。若目录已存在，先看第 10 节，避免覆盖旧密码。

```bash
umask 077
export LAB="$HOME/metric-lab"
mkdir "$LAB" &&
mkdir "$LAB/server" "$LAB/client" "$LAB/bin" &&
cp target/release/metric "$LAB/bin/" &&
cp deploy/compose.yaml "$LAB/" &&
cp crates/metric-doris/src/models/inventory_snapshots.json "$LAB/inventory.json" &&
cp crates/metric-cli/tests/fixtures/request.json "$LAB/compile.json"
```

用刚编译的 `metric-server` 生成镜像，导出一份可以搬走的 `metric-server.tar`。镜像不包含客户端、数据库和密码。

```bash
docker build --platform linux/amd64 -t metric-server:local-lab \
  -f deploy/Dockerfile "${SERVER_DIR:?请先完成第 2 节}" &&
docker image save -o "$LAB/metric-server.tar" metric-server:local-lab &&
docker run --rm --network none metric-server:local-lab --version
```

看到 `metric-server 0.1.0` 就可以继续。以后若本机镜像被清理，可以用 `docker image load -i "$LAB/metric-server.tar"` 恢复。

## 4. 准备网络和密码

下面把几条常用命令存进 `env.sh`，方便下次打开终端时接着用。`lab_api` 管服务容器，`lab_pg` 和 `lab_doris` 分别在两个测试容器里执行管理员 SQL。它们只用于部署和准备数据。查询库存会用到独立客户端 `metric`。

```bash
cat > "$LAB/env.sh" <<'BASH'
umask 077
set -o pipefail
export LAB="$HOME/metric-lab"
export PATH="$LAB/bin:$PATH"
export METRIC_IMAGE=metric-server:local-lab
export METRIC_NETWORK=metric-lab-db
export METRIC_SECRETS_DIR="$LAB/server"
export METRIC_CATALOG_ADDR=https://localhost:18443
export METRIC_CLIENT_CERT_FILE="$LAB/client/client.pem"
export METRIC_CLIENT_KEY_FILE="$LAB/client/client.key"
export METRIC_SERVER_CA_FILE="$LAB/client/servers.pem"
lab_api() {
  docker compose --env-file /dev/null -p metric-lab \
    -f "$LAB/compose.yaml" -f "$LAB/local.yaml" "$@"
}
lab_pg() {
  docker exec -i metric-lab-pg psql -X -v ON_ERROR_STOP=1 -U postgres -d metric_meta "$@"
}
lab_doris() {
  docker exec -i metric-lab-doris mysql --no-defaults -h127.0.0.1 -P9030 -uroot -B "$@"
}
lab_ready() {
  for attempt in {1..120}; do
    if docker exec metric-lab-pg pg_isready -h 127.0.0.1 -U postgres -d metric_meta >/dev/null &&
       lab_doris -e 'SHOW BACKENDS' </dev/null 2>/dev/null | awk -F '\t' '
         NR==1 {for (col=1;col<=NF;col++) pos[$col]=col}
         NR==2 && $(pos["Alive"])=="true" && $(pos["TotalCapacity"])+0>0 {ready=1}
         END {exit !(NR==2 && ready)}'; then
      echo 'PostgreSQL 和 Doris 已就绪'
      return 0
    fi
    sleep 2
  done
  echo '数据库还没准备好，请检查容器日志'
  return 1
}
lab_wait_api() {
  for attempt in {1..30}; do
    if metric model list 2>/dev/null; then
      return 0
    fi
    sleep 1
  done
  metric model list
}
lab_query() {
  local query_id
  query_id=$(python3 -c 'import uuid; print(uuid.uuid4())') || return 1
  printf '%s\n' "$query_id" > "$LAB/last.id" || return 1
  metric model query --request "$LAB/query.json" --id "$query_id"
}
export METRIC_CATALOG_TOKEN
METRIC_CATALOG_TOKEN=$(cat "$LAB/client/token")
BASH
```

创建隔离网络并生成四个互不相同的随机值。只运行一次。`pg-admin.pass` 供建库使用，服务只拿两个业务账号的密码，客户端只拿自己的令牌和证书。

```bash
docker network create --internal metric-lab-db &&
openssl rand -hex 24 > "$LAB/pg-admin.pass" &&
openssl rand -hex 24 > "$LAB/server/catalog.pass" &&
openssl rand -hex 24 > "$LAB/server/doris.pass" &&
openssl rand -hex 24 > "$LAB/client/token" &&
source "$LAB/env.sh"
```

## 5. 启动两台数据库，初始化 PostgreSQL

两个数据库都不向电脑开放端口。首次启动时 Docker 会自动下载缺少的镜像。`catalog-db` 和 `doris-fe` 是服务在隔离网络里找数据库时用的名字。

```bash
docker run -d --name metric-lab-pg --network "$METRIC_NETWORK" --network-alias catalog-db \
  -e POSTGRES_DB=metric_meta -e POSTGRES_PASSWORD_FILE=/run/pg-admin.pass \
  -v "$LAB/pg-admin.pass:/run/pg-admin.pass:ro" \
  -v metric-lab-pgdata:/var/lib/postgresql/data postgres:16-alpine
docker run -d --name metric-lab-doris --network "$METRIC_NETWORK" --network-alias doris-fe \
  apache/doris:all-in-one-4.1.3
lab_ready
```

等到两个库都显示已就绪再继续。Doris 启动较慢，`lab_ready` 最多等约四分钟。如果超时，先看第 11 节，再单独执行 `lab_ready`。不要重复运行 `docker run`。

在 PostgreSQL 里创建服务账号，然后依次导入源码附带的四份 SQL。**只对刚建好的空库执行一次**。如果中途有错误，不要继续授权。

```bash
(
  set -e
  printf "CREATE ROLE metric_service LOGIN PASSWORD '%s';\n" "$(cat "$LAB/server/catalog.pass")" | lab_pg
  for file in schema managed governance upgrade-042; do
    echo "导入 $file.sql"
    lab_pg < "crates/metric-catalog/$file.sql"
  done
)
```

给服务账号授予读写目录所需的权限，最后一行检查目录格式。

```bash
lab_pg <<'SQL'
GRANT USAGE ON SCHEMA metric TO metric_service;
GRANT SELECT ON metric.revisions, metric.source_versions, metric.format TO metric_service;
GRANT INSERT ON metric.revisions, metric.source_versions TO metric_service;
GRANT SELECT, INSERT ON metric.bindings, metric.publications, metric.admissions,
  metric.completions, metric.events, metric.retirements TO metric_service;
GRANT SELECT ON metric.query_state TO metric_service;
SELECT version FROM metric.format;
SQL
```

`version` 下方应为 `4`。这是项目的目录格式号，和 PostgreSQL 的版本号 `16` 含义不同。

## 6. 在 Doris 里建表，写入三条库存

仓库 10 有两天的数据，仓库 20 只有一天。我们用这三行检查服务能不能找出每个仓库最后一次盘点的数量。

```bash
lab_doris <<'SQL'
CREATE DATABASE readonly_lab;
CREATE TABLE readonly_lab.stock_detail (
  region BIGINT NULL,
  warehouse BIGINT NOT NULL,
  snapshot_day DATE NULL,
  approved BIGINT NOT NULL,
  quantity BIGINT NULL,
  amount DECIMAL(12,2) NULL
) DUPLICATE KEY(region)
DISTRIBUTED BY HASH(region) BUCKETS 1
PROPERTIES ("replication_num"="1");
INSERT INTO readonly_lab.stock_detail VALUES
  (1,10,'2024-02-28',1,3,3.20),
  (1,10,'2024-03-01',1,7,7.10),
  (1,20,'2024-02-29',1,5,5.50);
SELECT * FROM readonly_lab.stock_detail ORDER BY warehouse, snapshot_day;
SQL
```

确认输出恰好三条明细。接下来给服务创建只读账号，只允许它查这张表。

```bash
lab_doris <<SQL
CREATE USER 'metric_reader'@'%' IDENTIFIED BY '$(cat "$LAB/server/doris.pass")';
GRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%';
SQL
```

这两条语句成功时可能没有输出。不要重复插入样例，Doris 这张表会保留重复行。

## 7. 配置证书，启动服务

### 7.1 给服务和客户端各发一张证书

客户端要确认自己连到了 `localhost` 上的服务，服务也要验证客户端的证书。复制下面整段即可，不需要手填证书信息。签发用的私钥留在个人目录中，不会挂进容器。

```bash
(
  set -e
  mkdir "$LAB/ca"
  cd "$LAB/ca"
  for name in server client; do
    openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
      -subj "/CN=lab-$name-ca" -days 30 -keyout "$name-ca.key" -out "$name-ca.pem" \
      -addext 'basicConstraints=critical,CA:TRUE' -addext 'keyUsage=critical,keyCertSign,cRLSign'
    openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
      -subj "/CN=lab-$name" -keyout "$LAB/$name/$name.key" -out "$name.csr"
    printf 'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=%sAuth\n' \
      "$name" > "$name.ext"
    if [ "$name" = server ]; then
      echo 'subjectAltName=DNS:localhost,DNS:metric-api' >> "$name.ext"
    fi
    openssl x509 -req -in "$name.csr" -days 30 -extfile "$name.ext" \
      -CA "$name-ca.pem" -CAkey "$name-ca.key" -CAcreateserial -out "$LAB/$name/$name.pem"
  done
  cp server-ca.pem "$LAB/client/servers.pem"
  cp client-ca.pem "$LAB/server/clients.pem"
  openssl verify -CAfile server-ca.pem -verify_hostname localhost "$LAB/server/server.pem"
  openssl verify -CAfile client-ca.pem "$LAB/client/client.pem"
)
```

末尾两行都应有 `OK`。证书写的是 `localhost`，所以客户端地址请保留 `https://localhost:18443`。

### 7.2 告诉服务去哪里找表、谁能查

`catalog.json` 里要填 PostgreSQL 地址、数据源和测试账号。下面从样例文件取表结构，从令牌文件取登录凭据。生成后不要把这个文件发给别人。

```bash
jq -e --rawfile token "$LAB/client/token" '{
  database:{host:"catalog-db",port:5432,user:"metric_service",dbname:"metric_meta"},
  sources:[{workspace:"shop",id:"stock",version:1,table:.catalog.tables[0]}],
  identities:[{
    workspace:"shop",actor:"tester",token:($token|rtrimstr("\n")),write:true,sources:["stock"],
    access:{models:["inventory_metrics"],read:true,discover:true},
    managed:{publish:true,execute:true,sql:true,dynamic_sql:true,audit:true}
  }]
}' "$LAB/inventory.json" > "$LAB/server/catalog.json"
```

`managed.json` 把数据源 `stock` 指向 Doris 里的 `stock_detail`。这里给这份配置取了版本号 `7`，发布模型时还会用到它。

```bash
cat > "$LAB/server/managed.json" <<'JSON'
{
  "workspace":"shop","source":"stock","source_version":1,"quota":2,
  "bindings":[{
    "version":7,
    "reader":{
      "host":"doris-fe","port":9030,"model":"inventory_snapshots","table":"stock_detail",
      "grain":true,
      "columns":{"region":true,"warehouse":true,"snapshot_day":true,
                 "approved":true,"quantity":true,"amount":true},
      "max_rows":20,"max_bytes":4096,"timeout_secs":15
    }
  }]
}
JSON
chmod 700 "$LAB" "$LAB/server"
chmod 444 "$LAB/server"/{catalog.json,managed.json,catalog.pass,doris.pass,server.pem,server.key,clients.pem}
```

容器里的服务使用另一名用户运行，所以单独给挂进去的七个文件加了读取权限。外层目录保持 `700`，不要把这些文件移到共享目录。

### 7.3 只向本机开放 18443 端口

项目自带的 `compose.yaml` 默认不开放宿主机端口。加一份本机配置，让服务同时连接两个网络，一个接收电脑上的 CLI 请求，另一个连接数据库。

```bash
cat > "$LAB/local.yaml" <<'YAML'
services:
  metric-api:
    ports: ["127.0.0.1:18443:8443"]
    networks: [front]
networks:
  front: {}
YAML
lab_api config --quiet &&
lab_api up -d &&
lab_api ps -a
```

看到 `metric-api` 处于 `Up` 状态、端口为 `127.0.0.1:18443->8443/tcp` 后，用客户端试一下。服务启动需要几秒钟，`lab_wait_api` 会反复调用 `metric model list`，直到能读到模型列表。

```bash
command -v metric
lab_wait_api &&
metric compile --request "$LAB/compile.json" | jq -r '.output_schema[0].name'
```

第一行路径应以 `metric-lab/bin/metric` 结尾。空目录返回 `{"models":[]}`。最后一个命令会把一条简单的销售额查询发给服务编译，输出列名 `total`。到这里还没读库存表。

## 8. 用 CLI 创建模型、发布和查询

### 8.1 看一眼要发布的内容

```bash
jq -r '.metric_view.definition, .query' "$LAB/inventory.json"
```

`approved = 1` 表示只算已审核的记录。查询选取 2 月 28 日到 3 月 2 日的明细，按仓库找最后一个有记录的日期，再把各仓的数量和金额加起来。这就是示例中 `CLOSING_SUM` 的用途。

### 8.2 创建第一个版本

给这条查询起名 `regional`，以后按名字调用即可。`expected_head` 填 `0` 表示我们预期这个模型还不存在。

```bash
jq '{
  name:.metric_view.name,definition:.metric_view.definition,expected_head:0,
  sources:[{id:"stock",version:1}],queries:[{name:"regional",sql:.query}]
}' "$LAB/inventory.json" > "$LAB/draft.json" &&
metric model create --key stock-new --request "$LAB/draft.json" | jq '{revision}'
metric model list
```

创建结果里应有 `"revision":1`。列表中应能看到 `inventory_metrics`。这时模型已保存，还要发布才可以查询。

### 8.3 发布

```bash
printf '%s\n' '{"revision":1,"expected_publication":0,"expected_binding_version":7}' |
  metric model publish inventory_metrics --key stock-release-1 --request -
metric model history inventory_metrics
```

确认 `"publication":1`。这里发布的是第 1 版定义，使用第 7 节配置的 Doris 绑定 `7`。`--request -` 表示从管道读入请求。`--key` 用来识别同一次操作，遇到网络中断时可用相同的请求和键重试。

### 8.4 查库存

在终端运行 `metric`，看到 `metric>` 后逐行输入下面的命令。每行按一次回车。

```text
\d
\d inventory_metrics
\run inventory_metrics.regional
\status
```

第一条列出可用模型，第二条查看库存模型，第三条按地区查库存。表里应该只有一行，地区 `1`、件数 `12`、金额 `12.60`。最后一条显示查询编号和 `success`。

接下来直接把下面这条 SQL 粘贴到 `metric>` 后，按回车。这次不按地区分组，查的是全部仓库的合计。看到 `->` 说明还能继续输入，直到最后的分号。

```sql
SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
       CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
FROM inventory_metrics
WHERE snapshot_day >= DATE '2024-02-28'
  AND snapshot_day < DATE '2024-03-03';
```

结果是 `12` 和 `12.60`。输入 `\edit inventory_metrics.regional` 可以调出原来的查询，把光标移到想改的地方。按 `Ctrl+C` 清空编辑区。

第 7.2 节给 `tester` 开了 `dynamic_sql`。试着查有哪些仓库。整条粘贴到控制台后按回车。

```sql
SELECT region, warehouse FROM inventory_metrics
GROUP BY region, warehouse ORDER BY region, warehouse;
```

应看到地区 1 的两个仓库，编号分别是 10 和 20。再试一条，看看 2 月 29 日以来哪次盘点件数最多。

```sql
SELECT warehouse, snapshot_day, MEASURE(stock) AS units
FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-29'
GROUP BY warehouse, snapshot_day ORDER BY units DESC LIMIT 1;
```

初始数据会返回仓库 10、3 月 1 日、7 件。`MEASURE(stock)` 把组内明细相加，去掉日期分组会把多次盘点一起加起来。想取各仓库最后一次盘点的合计，请用前面的 `CLOSING_SUM`。输入 `\q` 退回 Bash。

**给脚本保存查询记录**。接下来用登记名再查一次，给第 8.5 节和第 9 节准备请求文件与编号。

```bash
echo '{"model":"inventory_metrics","query_name":"regional","publication":1}' > "$LAB/query.json"
python3 -c 'import uuid; print(uuid.uuid4())' > "$LAB/first.id"
metric model query --request "$LAB/query.json" --id "$(cat "$LAB/first.id")" |
  jq '{query_id,revision,publication,binding_version,rows}'
```

每次查询都要有一个新的编号。这里把第一次的编号存进 `first.id`，方便稍后查记录。看返回的 `rows`，应为 `[["1","12","12.60"]]`。三列分别是地区编号、件数和金额。

| 仓库 | 采用哪一天 | 件数 | 金额 |
|---|---|---:|---:|
| 10 | 3 月 1 日 | 7 | 7.10 |
| 20 | 2 月 29 日 | 5 | 5.50 |
| 地区 1 合计 | | **12** | **12.60** |

仓库 10 在 2 月 28 日还有 3 件。3 月 1 日又盘点过，所以这 3 件不会再加一次。

### 8.5 核对这笔查询的记录

```bash
metric model status "$(cat "$LAB/first.id")" | jq -r '.state'
metric audit list | jq --arg id "$(cat "$LAB/first.id")" \
  '.events[] | select(.query_id==$id and .action=="complete") | {action,outcome,publication}'
```

状态应为 `success`。审计里应该有一条 `complete`，结果为 `success`，发布号为 `1`。查状态只会返回执行记录，想再取一次数据就运行 `lab_query`。

## 9. 加一天库存，确认查到的是新数据

假设仓库 10 在 3 月 2 日又盘点了一次，这次有 9 件。用管理员命令写入这一条测试数据。**只插入一次**。

```bash
lab_doris <<'SQL'
INSERT INTO readonly_lab.stock_detail VALUES (1,10,'2024-03-02',1,9,9.30);
SELECT COUNT(*) FROM readonly_lab.stock_detail;
SQL
```

确认有 4 行后，直接用 CLI 查同一个发布版本。第 4 节保存的 `lab_query` 会自动生成新编号，写到 `last.id`，再执行同一条 `metric model query`。

```bash
lab_query | jq '{publication,rows}'
```

发布号仍然是 `1`，结果应变成 `[["1","14","14.80"]]`。仓库 10 现在取 9 件，仓库 20 还是 5 件。以后想再试，只需重复最后一条查询命令。

## 10. 明天接着用

**如果原来装的是 047 或 047a**，先在源码目录按第 2 节编译新版客户端和服务端。确认没人正在查询后，按下面的步骤更新。保留数据库、令牌和证书，不要重复建表、插入样例或发布模型。下面的授权仅用于这套单机实验环境。

```bash
source "$HOME/metric-lab/env.sh"
docker build --platform linux/amd64 -t metric-server:047b \
  -f deploy/Dockerfile "${SERVER_DIR:?请先完成第 2 节}" &&
cp "$LAB/server/catalog.json" "$LAB/catalog.before-047b.json" &&
lab_api stop metric-api &&
jq '(.identities[] | select(.workspace=="shop" and .actor=="tester") | .managed) += {sql:true,dynamic_sql:true}' \
  "$LAB/catalog.before-047b.json" > "$LAB/catalog.new" &&
chmod 444 "$LAB/catalog.new" &&
mv -f "$LAB/catalog.new" "$LAB/server/catalog.json" &&
export METRIC_IMAGE=metric-server:047b &&
lab_api up -d --force-recreate metric-api &&
lab_wait_api &&
cp target/release/metric "$LAB/bin/metric"
```

验证 `metric` 能进入控制台后，将 `$LAB/env.sh` 中的镜像设置改成 `export METRIC_IMAGE=metric-server:047b`，再按第 8.4 节试查。已有数据可能多于三行。需要回退时，停止服务，先用 `catalog.before-047b.json` 恢复 `server/catalog.json` 并设为 `444`，再切回旧镜像。047a 无法读取含 `dynamic_sql` 的配置。

**只关掉了终端**，容器还在跑。打开新终端，先输入 `bash`，再执行下面几行。此时在哪个目录都可以。

```bash
source "$HOME/metric-lab/env.sh"
metric model list
lab_query | jq '.rows'
```

**想关机或腾出内存**，先停服务，再停两个库。保留这三个容器，尤其是 Doris。PostgreSQL 的数据在 `metric-lab-pgdata` 卷中，Doris 明细保存在容器里，删掉 Doris 容器就会丢失。

```bash
source "$HOME/metric-lab/env.sh"
lab_api stop &&
docker stop -t 60 metric-lab-doris metric-lab-pg
```

**停机后再启动**，等 Docker 启动，打开 Bash，执行下面几行。数据库启动期间可能有一两分钟没有输出。

```bash
source "$HOME/metric-lab/env.sh"
docker start metric-lab-pg metric-lab-doris &&
lab_ready &&
lab_api up -d &&
lab_wait_api &&
metric model status "$(cat "$LAB/first.id")" | jq -r '.state' &&
lab_query | jq '.rows'
```

做完第 9 节的环境应能看到原模型、首次查询状态 `success` 和新库存 `[["1","14","14.80"]]`。如果只做到了第 8 节，库存仍是 12 件。

## 11. 卡住时先看这里

| 看到的现象 | 怎么处理 |
|---|---|
| 找不到 `cargo`、`docker`、`jq` | 确认第 1 节工具已装好，重新打开终端，回到源码根目录 |
| `cargo` 编译时被系统终止 | 先释放内存，在原编译命令末尾使用 `-j 2`，已有 `-j 6` 的换成 `-j 2` |
| `exec format error` | 确认 Docker 用 Linux amd64。Mac 要重新执行第 2 节的交叉编译，打包时用 `target/x86_64-unknown-linux-gnu/release` |
| `lab_api`、`lab_pg` 或 `lab_query` 找不到 | 进入 Bash，执行 `source "$HOME/metric-lab/env.sh"` |
| 容器名称冲突、表已存在 | 先用 `docker ps -a --filter name=metric-lab` 确认进度。已有完整环境就走第 10 节。不要重跑建表或插入 |
| 数据库一直没就绪 | 运行 `docker logs --tail 30 metric-lab-pg` 和 `docker logs --tail 30 metric-lab-doris`。确认 Docker 内存充足，两个容器都在运行，再执行 `lab_ready` |
| `18443` 端口被占用 | 确认占用者。若要换端口，把 `~/metric-lab/local.yaml` 和 `~/metric-lab/env.sh` 的 `18443` 同时改成空闲端口，再加载 `env.sh` 并执行 `lab_api up -d` |
| 刚进控制台能查，停十几秒再查就报 `CATALOG_UNAVAILABLE` | 记下查询编号。早期 047a 客户端会误用已关闭的连接。更新本机 CLI，输入 `\q` 后重新运行 `metric`。用 `\status 编号` 查原任务。`NOT_FOUND` 表示当前账号查不到该任务，结果不明时请先核对审计记录 |
| `CATALOG_UNAVAILABLE` 持续出现 | 在 Bash 执行 `lab_ready && lab_wait_api`。仍失败就看 `lab_api ps -a`、`lab_api logs --tail 30`，再用 `lab_pg -c 'SELECT version FROM metric.format'` 核对格式为 4 |
| 登记查询正常，按仓库分组却报 `POLICY_BLOCKED` | 确认已按第 10 节升级服务，并按第 7.2 节为测试账号开启 `execute`、`sql` 和 `dynamic_sql`。若第 8.4 节的分组查询能通过，请核对自写查询是否使用了尚未开放的分析运算 |
| 证书出错或服务刚启动就退出 | 检查电脑时间和 `openssl x509 -in "$LAB/client/client.pem" -noout -dates`。确认地址是 `https://localhost:18443`，第 7 节的七个文件都在。证书过期后按下方步骤换证 |
| 结果不对 | 用 `lab_doris -e 'SELECT * FROM readonly_lab.stock_detail ORDER BY warehouse,snapshot_day'` 检查是否重复插入。第 8 节有三行，第 9 节有四行 |

**换证时保留数据**。如果已经过了 30 天，先确认两个数据库都在运行，停掉服务，移走旧证书。

```bash
source "$HOME/metric-lab/env.sh"
if [ "$(uname -s)" = Darwin ]; then
  export PATH="$(brew --prefix openssl@3)/bin:$PATH"
fi
lab_api stop &&
mv "$LAB/ca" "$LAB/ca-$(date +%Y%m%d%H%M%S)" &&
chmod 600 "$LAB/server"/{server.pem,server.key,clients.pem}
```

重新执行第 7.1 节整段命令，看到两行 `OK` 后，执行下面这段。确认能查库存后，从 `metric-lab` 中删除刚才带时间戳的旧 `ca-` 目录，里面有旧签发私钥。

```bash
chmod 444 "$LAB/server"/{server.pem,server.key,clients.pem} &&
lab_api up -d --force-recreate &&
lab_wait_api &&
lab_query | jq '.rows'
```

**彻底清空，重新练习**。以下命令会删除这次练习的两套数据库和全部查询历史。只想停机请用第 10 节。先确认这些名字对应的都是自己按本手册建的资源。

```bash
source "$HOME/metric-lab/env.sh"
lab_api down &&
docker stop -t 60 metric-lab-doris metric-lab-pg &&
docker rm metric-lab-doris metric-lab-pg &&
docker volume rm metric-lab-pgdata &&
docker network rm metric-lab-db
```

最后在文件管理器中删除个人主目录里的 `metric-lab` 文件夹，里面有私钥和密码。若在服务启动前就中断了，尚未创建的资源可以跳过，只清理自己创建的那几项。源码和编译结果可以保留。
