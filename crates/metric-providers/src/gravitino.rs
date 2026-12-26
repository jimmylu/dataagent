//! Apache Gravitino 2.0 的只读适配器。一个实例绑定一个 Metalake；命名空间 `[catalog]`
//! 只列 Schema，`[catalog, schema]` 只列表。远端列表不分页，这里按名称游标切页。

pub mod types;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use metric_catalog::provider::{
    BoxFuture, Capabilities, CatalogProvider, Field, ObjectKey, ObjectRecord, Page,
    ProviderContext, ProviderError, Visibility,
};
use serde_json::{Value, json};

use crate::transport::{Invalid, Site, Transport};

/// 一个实例的范围根至多涉及的目录数。
pub const MAX_CATALOGS: usize = 16;
const MAX_NAME_BYTES: usize = 255;
const TABLE: &str = "table";

/// 名称能否安全地成为一个路径段。
pub fn name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_NAME_BYTES
        && text != "."
        && text != ".."
        && !text.chars().any(char::is_control)
}

pub struct GravitinoProvider {
    transport: Transport,
    metalake: String,
}

impl GravitinoProvider {
    pub fn new(transport: Transport, metalake: &str) -> Result<Self, Invalid> {
        if !name(metalake) {
            return Err(Invalid);
        }
        Ok(Self {
            transport,
            metalake: metalake.to_owned(),
        })
    }

    async fn read(
        &self,
        tail: &[&str],
        site: Site,
        timeout: Duration,
    ) -> Result<Value, ProviderError> {
        let mut segments = vec!["api", "metalakes", self.metalake.as_str()];
        segments.extend_from_slice(tail);
        self.transport.get(&segments, site, timeout).await
    }

    async fn negotiate(&self, context: &ProviderContext) -> Result<Capabilities, ProviderError> {
        let mut catalogs = BTreeSet::new();
        for root in &context.scope {
            match root.as_slice() {
                [catalog] | [catalog, _] => catalogs.insert(catalog.as_str()),
                _ => return Err(ProviderError::Unsupported),
            };
        }
        if catalogs.is_empty() || catalogs.len() > MAX_CATALOGS {
            return Err(ProviderError::Unsupported);
        }
        // 全部读取共用一次调用的时限。
        let deadline = Instant::now() + context.timeout;
        let left = || {
            deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or(ProviderError::Transient)
        };
        let body = self
            .transport
            .get(&["api", "version"], Site::Other, left()?)
            .await?;
        let version = body["version"]["version"]
            .as_str()
            .ok_or(ProviderError::Malformed)?;
        let patch = version.strip_prefix("2.0.").unwrap_or_default();
        if patch.is_empty() || !patch.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ProviderError::Unsupported);
        }
        let body = self.read(&[], Site::Other, left()?).await?;
        let metalake = &body["metalake"];
        if metalake["name"] != self.metalake.as_str() {
            return Err(ProviderError::Malformed);
        }
        if metalake["properties"]["in-use"] == "false" {
            return Err(ProviderError::Unsupported);
        }
        for catalog in catalogs {
            let body = self
                .read(&["catalogs", catalog], Site::Other, left()?)
                .await?;
            let described = &body["catalog"];
            let (Some(kind), Some(provider)) =
                (described["type"].as_str(), described["provider"].as_str())
            else {
                return Err(ProviderError::Malformed);
            };
            if described["name"] != catalog {
                return Err(ProviderError::Malformed);
            }
            if kind != "relational"
                || provider != "jdbc-doris"
                || described["properties"]["in-use"] == "false"
            {
                return Err(ProviderError::Unsupported);
            }
        }
        Ok(Capabilities {
            kinds: [TABLE.to_owned()].into(),
            listing: true,
            paging: true,
            details: true,
            ..Capabilities::default()
        })
    }

    /// 读一个完整的标识符列表，按名称字节序排序去重后取游标之后的一页。
    async fn names(
        &self,
        context: &ProviderContext,
        tail: &[&str],
        inside: &[&str],
        cursor: Option<&[u8]>,
    ) -> Result<Page<String>, ProviderError> {
        let cursor = match cursor {
            None => None,
            Some(cursor) => Some(
                std::str::from_utf8(cursor)
                    .ok()
                    .filter(|text| name(text))
                    .ok_or(ProviderError::CursorExpired)?,
            ),
        };
        let body = self.read(tail, Site::Other, context.timeout).await?;
        let expected = json!(inside);
        let mut names = Vec::new();
        for identifier in body["identifiers"]
            .as_array()
            .ok_or(ProviderError::Malformed)?
        {
            let listed = identifier["name"]
                .as_str()
                .filter(|text| name(text))
                .ok_or(ProviderError::Malformed)?;
            if identifier["namespace"] != expected {
                return Err(ProviderError::Malformed);
            }
            names.push(listed.to_owned());
        }
        names.sort_unstable();
        names.dedup();
        let start = cursor.map_or(0, |cursor| {
            names.partition_point(|listed| listed.as_str() <= cursor)
        });
        let size = usize::try_from(context.page_size).unwrap_or(1).max(1);
        let more = names.len() - start > size;
        let items: Vec<String> = names.into_iter().skip(start).take(size).collect();
        let next = if more {
            items.last().map(|last| last.clone().into_bytes())
        } else {
            None
        };
        Ok(Page { items, next })
    }

    async fn detail(
        &self,
        context: &ProviderContext,
        key: &ObjectKey,
    ) -> Result<ObjectRecord, ProviderError> {
        let [catalog, schema] = key.namespace.as_slice() else {
            return Err(ProviderError::NotFound);
        };
        if key.kind != TABLE {
            return Err(ProviderError::NotFound);
        }
        if !(name(catalog) && name(schema) && name(&key.name)) {
            return Err(ProviderError::Malformed);
        }
        let tail = [
            "catalogs",
            catalog.as_str(),
            "schemas",
            schema.as_str(),
            "tables",
            key.name.as_str(),
        ];
        let body = self.read(&tail, Site::Detail, context.timeout).await?;
        let table = &body["table"];
        if table["name"] != key.name.as_str() {
            return Err(ProviderError::Malformed);
        }
        let mut fields = Vec::new();
        for (column, position) in table["columns"]
            .as_array()
            .ok_or(ProviderError::Malformed)?
            .iter()
            .zip(1u32..)
        {
            let nullable = match &column["nullable"] {
                Value::Null => true,
                Value::Bool(nullable) => *nullable,
                _ => return Err(ProviderError::Malformed),
            };
            let label = column["name"]
                .as_str()
                .filter(|text| {
                    !text.is_empty()
                        && text.len() <= MAX_NAME_BYTES
                        && !text.chars().any(char::is_control)
                })
                .ok_or(ProviderError::Malformed)?;
            fields.push(Field {
                name: label.to_owned(),
                native_type: types::render(&column["type"]).ok_or(ProviderError::Malformed)?,
                nullable,
                position,
            });
        }
        Ok(ObjectRecord {
            namespace: key.namespace.clone(),
            kind: TABLE.to_owned(),
            name: key.name.clone(),
            id: None,
            version: None,
            fields: Some(fields),
            definition: Some(String::new()),
            dependencies: Some(Vec::new()),
            unknown: BTreeSet::new(),
            visibility: Visibility::Full,
        })
    }
}

fn empty<Item>() -> Page<Item> {
    Page {
        items: Vec::new(),
        next: None,
    }
}

impl CatalogProvider for GravitinoProvider {
    fn capabilities<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> BoxFuture<'a, Result<Capabilities, ProviderError>> {
        Box::pin(self.negotiate(context))
    }

    fn list_namespaces<'a>(
        &'a self,
        context: &'a ProviderContext,
        parent: Option<&'a [String]>,
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<String>, ProviderError>> {
        Box::pin(async move {
            match parent {
                // Metalake 下的目录由范围根给出，不提供枚举。
                None => Err(ProviderError::Unsupported),
                Some([catalog]) if name(catalog) => {
                    self.names(
                        context,
                        &["catalogs", catalog, "schemas"],
                        &[&self.metalake, catalog],
                        cursor,
                    )
                    .await
                }
                Some([_]) => Err(ProviderError::Malformed),
                Some([_, _]) => Ok(empty()),
                Some(_) => Err(ProviderError::NotFound),
            }
        })
    }

    fn list_objects<'a>(
        &'a self,
        context: &'a ProviderContext,
        namespace: &'a [String],
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<ObjectRecord>, ProviderError>> {
        Box::pin(async move {
            let [catalog, schema] = namespace else {
                return match namespace {
                    [_] => Ok(empty()),
                    _ => Err(ProviderError::NotFound),
                };
            };
            if !(name(catalog) && name(schema)) {
                return Err(ProviderError::Malformed);
            }
            let page = self
                .names(
                    context,
                    &["catalogs", catalog, "schemas", schema, "tables"],
                    &[&self.metalake, catalog, schema],
                    cursor,
                )
                .await?;
            let unknown: BTreeSet<String> = ["definition", "dependencies", "fields"]
                .into_iter()
                .map(str::to_owned)
                .collect();
            Ok(Page {
                items: page
                    .items
                    .into_iter()
                    .map(|listed| ObjectRecord {
                        namespace: namespace.to_vec(),
                        kind: TABLE.to_owned(),
                        name: listed,
                        id: None,
                        version: None,
                        fields: None,
                        definition: None,
                        dependencies: None,
                        unknown: unknown.clone(),
                        visibility: Visibility::Full,
                    })
                    .collect(),
                next: page.next,
            })
        })
    }

    fn get_object<'a>(
        &'a self,
        context: &'a ProviderContext,
        key: &'a ObjectKey,
    ) -> BoxFuture<'a, Result<ObjectRecord, ProviderError>> {
        Box::pin(self.detail(context, key))
    }
}
