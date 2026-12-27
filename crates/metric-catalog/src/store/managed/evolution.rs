use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use metric_compiler::contract::Column;
use metric_compiler::lineage::Lineage;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio_postgres::{IsolationLevel, Transaction};

use crate::{Deployment, Error, MAX_REQUEST_BYTES, Session, Snapshot, valid_name};

const MAX_DEPENDENTS: usize = 32;
const CORE: [&str; 3] = ["name", "type", "nullable"];

/// 查询直接固定某个表版本的模型版本；给出 `compare` 时附带差异与判定。
pub struct Dependents<'input> {
    pub target: &'input str,
    pub version: Option<i64>,
    pub compare: Option<i64>,
    pub model: Option<&'input str>,
}

/// 两版表合同的差异。`impacting` 是被删除或类型、可空、物理属性有变化的列。
pub(crate) struct Difference {
    pub table_changed: bool,
    pub changes: Vec<Value>,
    pub impacting: BTreeSet<String>,
}

/// 影响判定的对照版本。
pub(crate) struct Target<'input> {
    pub version: i64,
    pub contract: &'input Value,
    pub impacting: &'input BTreeSet<String>,
}

struct Field<'input> {
    name: &'input str,
    tag: &'input str,
    nullable: bool,
    body: &'input Map<String, Value>,
}

impl Field<'_> {
    fn summary(&self, ordinal: usize) -> Value {
        json!({"ordinal":ordinal,"type":self.tag,"nullable":self.nullable})
    }
}

fn fields(contract: &Value) -> Result<Vec<Field<'_>>, Error> {
    let items = contract
        .get("columns")
        .and_then(Value::as_array)
        .ok_or(Error::Unavailable)?;
    let mut names = BTreeSet::new();
    let mut fields = Vec::with_capacity(items.len());
    for item in items {
        let body = item.as_object().ok_or(Error::Unavailable)?;
        let text = |key: &str| body.get(key).and_then(Value::as_str);
        let field = Field {
            name: text("name").ok_or(Error::Unavailable)?,
            tag: text("type").ok_or(Error::Unavailable)?,
            nullable: body
                .get("nullable")
                .and_then(Value::as_bool)
                .ok_or(Error::Unavailable)?,
            body,
        };
        if !names.insert(field.name) {
            return Err(Error::Unavailable);
        }
        fields.push(field);
    }
    Ok(fields)
}

/// 忽略 `skipped` 中的键后比较两个对象，不依赖键的存放次序。
fn same(left: &Map<String, Value>, right: &Map<String, Value>, skipped: &[&str]) -> bool {
    let kept = |body: &Map<String, Value>| {
        body.keys()
            .filter(|key| !skipped.contains(&key.as_str()))
            .count()
    };
    kept(left) == kept(right)
        && left
            .iter()
            .filter(|(key, _)| !skipped.contains(&key.as_str()))
            .all(|(key, value)| right.get(key) == Some(value))
}

pub(crate) fn difference(before: &Value, after: &Value) -> Result<Difference, Error> {
    let old = fields(before)?;
    let new = fields(after)?;
    let (Some(left), Some(right)) = (before.as_object(), after.as_object()) else {
        return Err(Error::Unavailable);
    };
    let positions: BTreeMap<_, _> = new
        .iter()
        .enumerate()
        .map(|(index, field)| (field.name, index))
        .collect();
    let known: BTreeSet<_> = old.iter().map(|field| field.name).collect();
    let rank = |fields: &[Field<'_>], shared: &dyn Fn(&str) -> bool| -> BTreeMap<String, usize> {
        fields
            .iter()
            .filter(|field| shared(field.name))
            .enumerate()
            .map(|(index, field)| (field.name.to_owned(), index))
            .collect()
    };
    let before_rank = rank(&old, &|name| positions.contains_key(name));
    let after_rank = rank(&new, &|name| known.contains(name));
    let mut changes = Vec::new();
    let mut impacting = BTreeSet::new();
    for (ordinal, field) in old.iter().enumerate() {
        let Some(&position) = positions.get(field.name) else {
            changes.push(json!({"column":field.name,"change":"removed",
                "before":field.summary(ordinal)}));
            impacting.insert(field.name.to_owned());
            continue;
        };
        let next = &new[position];
        let mut attributes = Vec::new();
        if field.nullable != next.nullable {
            attributes.push("nullable");
        }
        if before_rank.get(field.name) != after_rank.get(field.name) {
            attributes.push("ordinal");
        }
        if !same(field.body, next.body, &CORE) {
            attributes.push("physical");
        }
        if field.tag != next.tag {
            attributes.push("type");
        }
        if attributes.is_empty() {
            continue;
        }
        if attributes != ["ordinal"] {
            impacting.insert(field.name.to_owned());
        }
        changes.push(
            json!({"column":field.name,"change":"changed","attributes":attributes,
            "before":field.summary(ordinal),"after":next.summary(position)}),
        );
    }
    for (ordinal, field) in new.iter().enumerate() {
        if !known.contains(field.name) {
            changes.push(json!({"column":field.name,"change":"added",
                "after":field.summary(ordinal)}));
        }
    }
    Ok(Difference {
        table_changed: !same(left, right, &["columns"]),
        changes,
        impacting,
    })
}

/// 从 `root` 出发沿血缘到达的、以 `prefix` 标识的表列。
fn reach(graph: &Lineage, root: &str, prefix: &str) -> BTreeSet<String> {
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    let mut columns = BTreeSet::new();
    while let Some(node) = pending.pop() {
        if !visited.insert(node) {
            continue;
        }
        if let Some(column) = node.strip_prefix(prefix) {
            columns.insert(column.to_owned());
        }
        if let Some(inputs) = graph.dependencies.get(node) {
            pending.extend(inputs.iter().map(String::as_str));
        }
    }
    columns
}

impl Snapshot {
    /// 第 `source` 个来源的表列被本版本使用的情况；给出对照版本时按 039 重新判定。
    pub(crate) fn impact(&self, source: usize, target: Option<Target<'_>>) -> Result<Value, Error> {
        let table = self.catalog.tables.get(source).ok_or(Error::Unavailable)?;
        if source >= self.sources.len() {
            return Err(Error::Unavailable);
        }
        let graph = self.graph().map_err(|_| Error::Unavailable)?;
        let prefix = format!("table/{}/column/", table.name);
        let mut roots: Vec<String> = graph.fields.keys().cloned().collect();
        if graph.dependencies.contains_key("model/filter") {
            roots.push("model/filter".into());
        }
        roots.extend(
            self.queries
                .iter()
                .map(|query| format!("query/{}", query.name)),
        );
        roots.sort();
        let mut columns = reach(&graph, "model/rows", &prefix);
        let mut reached = Vec::with_capacity(roots.len());
        for root in roots {
            let used = reach(&graph, &root, &prefix);
            columns.extend(used.iter().cloned());
            reached.push((root, used));
        }
        let mut body = json!({"columns":columns});
        let Some(target) = target else {
            return Ok(body);
        };
        let affected: Vec<_> = reached
            .iter()
            .filter_map(|(root, used)| {
                let hit: Vec<_> = used.intersection(target.impacting).collect();
                (!hit.is_empty()).then(|| json!({"path":root,"columns":hit}))
            })
            .collect();
        let mut candidate: Snapshot = serde_json::to_value(self)
            .and_then(serde_json::from_value)
            .map_err(|_| Error::Unavailable)?;
        candidate.sources[source].version = target.version;
        candidate.catalog.tables[source].columns = fields(target.contract)?
            .iter()
            .map(|field| Column {
                name: field.name.to_owned(),
                data_type: field.tag.to_owned(),
                nullable: field.nullable,
            })
            .collect();
        let (verdict, reasons) = match self.compare(&mut candidate) {
            Ok(report) => {
                let mut report = serde_json::to_value(&report).map_err(|_| Error::Unavailable)?;
                (report["verdict"].take(), report["changes"].take())
            }
            Err(Error::Model) => (
                json!("breaking"),
                json!({"model":{"verdict":"breaking","reason":"invalid_model"}}),
            ),
            Err(error) => return Err(error),
        };
        body["verdict"] = verdict;
        body["reasons"] = reasons;
        body["affected"] = Value::Array(affected);
        Ok(body)
    }
}

async fn contract(
    transaction: &Transaction<'_>,
    workspace: &str,
    id: &str,
    version: i64,
) -> Result<(Value, String), Error> {
    let row = transaction
        .query_opt(
            "SELECT s.table_contract,v.digest,v.source_id
             FROM metric.object_versions v
             JOIN metric.source_versions s USING(workspace,source_id,version)
             WHERE v.workspace=$1 AND v.object_id=$2::text::uuid AND v.version=$3",
            &[&workspace, &id, &version],
        )
        .await?
        .ok_or(Error::NotFound)?;
    let raw: &str = row.try_get(0)?;
    if row.try_get::<_, &[u8]>(1)? != &Sha256::digest(raw)[..] {
        return Err(Error::Unavailable);
    }
    let body = serde_json::from_str(raw).map_err(|_| Error::Unavailable)?;
    Ok((body, row.try_get(2)?))
}

const DEPENDENTS: &str = "SELECT model.legacy_key,d.version,d.ordinal,d.object_id::text,
        d.version=head.version
    FROM metric.dependencies d
    JOIN metric.objects model USING(workspace,object_id)
    CROSS JOIN LATERAL (
        SELECT max(version) AS version FROM metric.object_versions latest
        WHERE latest.workspace=d.workspace AND latest.object_id=d.object_id
    ) head
    WHERE d.workspace=$1 AND d.edge='source' AND d.upstream_id=$2::text::uuid
      AND d.upstream_version=$3 AND model.kind='METRIC_VIEW'
      AND model.legacy_key=ANY($4::text[]) AND ($5::text IS NULL OR model.legacy_key=$5)
      AND NOT EXISTS (
          SELECT FROM metric.retirements retired
          WHERE retired.workspace=d.workspace AND retired.object_id=d.object_id
      )
      AND (d.version=head.version OR EXISTS (
          SELECT FROM metric.publications pinned
          WHERE pinned.workspace=d.workspace AND pinned.object_id=d.object_id
            AND pinned.revision=d.version
      ))
    ORDER BY model.legacy_key COLLATE \"C\",d.version LIMIT $6";

const PUBLICATIONS: &str = "SELECT p.publication,p.binding_version,
        EXISTS (
            SELECT FROM metric.events event
            WHERE event.workspace=p.workspace AND event.object_id=p.object_id
              AND event.publication=p.publication
              AND event.action='revoke' AND event.outcome='accepted'
        ),
        p.publication=(
            SELECT max(publication) FROM metric.publications newest
            WHERE newest.workspace=p.workspace AND newest.object_id=p.object_id
        )
    FROM metric.publications p
    WHERE p.workspace=$1 AND p.object_id=$2::text::uuid AND p.revision=$3
    ORDER BY p.publication DESC LIMIT 100";

impl Session {
    /// 读取调用者可见的一个模型版本；无权读取或链接不可见时返回 `None`。
    async fn visible_definition(
        &self,
        transaction: &Transaction<'_>,
        name: &str,
        revision: i64,
    ) -> Result<Option<Snapshot>, Error> {
        let loaded = async {
            let snapshot = self.read(transaction, name, revision).await?.snapshot;
            self.verify_links(transaction, &snapshot).await?;
            Ok(snapshot)
        };
        match loaded.await {
            Ok(snapshot) => Ok(Some(snapshot)),
            // 依赖模型无权读取或不可见时按现状省略；这里不写审计事件（已知缺口）。
            Err(Error::NotFound | Error::NotAuthorized | Error::Forbidden) => Ok(None),
            Err(Error::Model) => Err(Error::Unavailable),
            Err(error) => Err(error),
        }
    }

    pub async fn dependents(
        &self,
        deployment: &Deployment,
        request: Dependents<'_>,
    ) -> Result<Value, Error> {
        if !self.directory.registry {
            return Err(Error::NotFound);
        }
        if !self.in_workspace(deployment) {
            // 跨工作区访问对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        let Dependents {
            target,
            version,
            compare,
            model,
        } = request;
        if [version, compare]
            .into_iter()
            .flatten()
            .any(|number| number < 1)
            || (compare.is_some() && compare == version)
            || model.is_some_and(|name| !valid_name(name))
        {
            return Err(Error::Invalid);
        }
        let access = self.principal.access.as_ref().ok_or(Error::Forbidden)?;
        let readable: &[String] = if access.read { &access.models } else { &[] };
        let workspace = &deployment.workspace;
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .read_only(true)
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let head = self
            .table_version(&transaction, deployment, target, None)
            .await?;
        let id: String = head.try_get("id")?;
        let latest: i64 = head.try_get("version")?;
        let version = version.unwrap_or(latest);
        if compare == Some(version) {
            return Err(Error::Invalid);
        }
        for number in [Some(version), compare].into_iter().flatten() {
            if number != latest {
                self.table_version(&transaction, deployment, target, Some(number))
                    .await?;
            }
        }
        let (current, source_id) = contract(&transaction, workspace, &id, version).await?;
        let mut body = json!({
            "object_id":id,
            "name":format!(
                "{}.{}.{}",
                head.try_get::<_, &str>("catalog_name")?,
                head.try_get::<_, &str>("schema_name")?,
                head.try_get::<_, &str>("local_name")?
            ),
            "version":version,
            "latest":latest
        });
        let comparison = match compare {
            Some(number) => {
                let (next, _) = contract(&transaction, workspace, &id, number).await?;
                let delta = difference(&current, &next)?;
                body["compare"] = json!(number);
                body["table_changed"] = json!(delta.table_changed);
                body["changes"] = json!(delta.changes);
                Some((number, next, delta.impacting))
            }
            None => None,
        };
        let rows = transaction
            .query(
                DEPENDENTS,
                &[
                    workspace,
                    &id,
                    &version,
                    &readable,
                    &model,
                    &(MAX_DEPENDENTS as i64 + 1),
                ],
            )
            .await?;
        if rows.len() > MAX_DEPENDENTS {
            return Err(Error::TooLarge);
        }
        let mut dependents = Vec::new();
        let mut pending = Vec::new();
        for row in &rows {
            let name: &str = row.try_get(0)?;
            let revision: i64 = row.try_get(1)?;
            let ordinal =
                usize::try_from(row.try_get::<_, i32>(2)?).map_err(|_| Error::Unavailable)?;
            let object: &str = row.try_get(3)?;
            let Some(snapshot) = self
                .visible_definition(&transaction, name, revision)
                .await?
            else {
                continue;
            };
            if !snapshot.sources.get(ordinal).is_some_and(|source| {
                source.version == version && (source.id == id || source.id == source_id)
            }) {
                return Err(Error::Unavailable);
            }
            let mut publications = Vec::new();
            for release in transaction
                .query(PUBLICATIONS, &[workspace, &object, &revision])
                .await?
            {
                let state = if release.try_get(2)? {
                    "revoked"
                } else if release.try_get(3)? {
                    "current"
                } else {
                    "superseded"
                };
                publications.push(json!({
                    "publication":release.try_get::<_, i64>(0)?,
                    "binding_version":release.try_get::<_, i64>(1)?,
                    "state":state
                }));
            }
            dependents.push(json!({
                "object_id":object,
                "model":name,
                "revision":revision,
                "head":row.try_get::<_, bool>(4)?,
                "publications":publications
            }));
            pending.push((snapshot, ordinal));
        }
        let permit = Arc::clone(&self.directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        let impacts = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            pending
                .iter()
                .map(|(snapshot, ordinal)| {
                    let target = comparison.as_ref().map(|(number, next, impacting)| Target {
                        version: *number,
                        contract: next,
                        impacting,
                    });
                    snapshot.impact(*ordinal, target)
                })
                .collect::<Result<Vec<_>, Error>>()
        })
        .await
        .map_err(|_| Error::Unavailable)??;
        for (dependent, impact) in dependents.iter_mut().zip(impacts) {
            let (Some(entry), Value::Object(impact)) = (dependent.as_object_mut(), impact) else {
                return Err(Error::Unavailable);
            };
            entry.extend(impact);
        }
        body["dependents"] = Value::Array(dependents);
        if serde_json::to_vec(&body)
            .map_err(|_| Error::Unavailable)?
            .len()
            > MAX_REQUEST_BYTES
        {
            return Err(Error::TooLarge);
        }
        Ok(body)
    }
}
