//! Unity Catalog（开源 0.8.0 的 `/api/2.1/unity-catalog`）只读适配器。一个实例绑定一个
//! 元存储；命名空间 `[catalog]` 只列 Schema，`[catalog, schema]` 只列表、视图与 Metric View。
//! 列表项就是完整描述，远端的分页令牌原样作为游标。

pub mod record;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use metric_catalog::provider::{
    BoxFuture, Capabilities, CatalogProvider, MAX_CURSOR_BYTES, ObjectKey, ObjectRecord, Page,
    ProviderContext, ProviderError,
};
use serde_json::Value;

use crate::transport::{Invalid, Site, Transport, Wire};
use record::{METRIC_VIEW, Mapped, TABLE, VIEW, name};

/// 一个实例的范围根至多涉及的目录数。
pub const MAX_CATALOGS: usize = 16;
/// 单次列表请求的条数上限，取接口描述给出的表列表上限。
pub const MAX_RESULTS: i64 = 50;
const MAX_METASTORE_BYTES: usize = 255;
const PREFIX: [&str; 3] = ["api", "2.1", "unity-catalog"];
const KINDS: [&str; 3] = [TABLE, VIEW, METRIC_VIEW];
const BROWSE: [(&str, &str); 1] = [("include_browse", "true")];

/// 元存储 ID 能否写进配置并与远端比较。
pub fn metastore(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_METASTORE_BYTES && !text.chars().any(char::is_control)
}

pub struct UnityProvider {
    transport: Transport,
    metastore: String,
}

/// 分页令牌原样往返：非空、不超过游标上限、没有控制字符。
fn token(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_CURSOR_BYTES && !text.chars().any(char::is_control)
}

fn empty<Item>() -> Page<Item> {
    Page {
        items: Vec::new(),
        next: None,
    }
}

impl UnityProvider {
    pub fn new(transport: Transport, id: &str) -> Result<Self, Invalid> {
        if !metastore(id) {
            return Err(Invalid);
        }
        Ok(Self {
            transport: transport.wire(Wire::Unity),
            metastore: id.to_owned(),
        })
    }

    async fn read(
        &self,
        tail: &[&str],
        pairs: &[(&str, &str)],
        site: Site,
        timeout: Duration,
    ) -> Result<Value, ProviderError> {
        let mut segments = PREFIX.to_vec();
        segments.extend_from_slice(tail);
        self.transport.query(&segments, pairs, site, timeout).await
    }

    async fn negotiate(&self, context: &ProviderContext) -> Result<Capabilities, ProviderError> {
        let mut catalogs = BTreeSet::new();
        for root in &context.scope {
            if !(1..=2).contains(&root.len()) || !root.iter().all(|part| name(part)) {
                return Err(ProviderError::Unsupported);
            }
            catalogs.extend(root.first().map(String::as_str));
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
            .read(&["metastore_summary"], &[], Site::Other, left()?)
            .await?;
        let bound = body["metastore_id"]
            .as_str()
            .ok_or(ProviderError::Malformed)?;
        if bound != self.metastore {
            return Err(ProviderError::Unsupported);
        }
        for catalog in catalogs {
            // 只有 BROWSE 的身份不带该开关读不到目录；仅浏览的目录照常同步。
            let body = self
                .read(&["catalogs", catalog], &BROWSE, Site::Other, left()?)
                .await?;
            if body["name"] != catalog {
                return Err(ProviderError::Malformed);
            }
        }
        Ok(Capabilities {
            kinds: KINDS.into_iter().map(str::to_owned).collect(),
            listing: true,
            paging: true,
            details: true,
            stable_ids: true,
            versions: true,
            definitions: true,
            incremental: false,
            watermark: None,
        })
    }

    /// 读一页列表：`filters` 之后依次是条数、仅浏览开关与令牌。
    async fn page(
        &self,
        context: &ProviderContext,
        resource: &str,
        filters: &[(&str, &str)],
        cursor: Option<&[u8]>,
    ) -> Result<Page<Value>, ProviderError> {
        let cursor = match cursor {
            None => None,
            Some(cursor) => Some(
                std::str::from_utf8(cursor)
                    .ok()
                    .filter(|text| token(text))
                    .ok_or(ProviderError::CursorExpired)?,
            ),
        };
        let size = context.page_size.clamp(1, MAX_RESULTS).to_string();
        let mut pairs = filters.to_vec();
        pairs.push(("max_results", &size));
        pairs.extend(BROWSE);
        pairs.extend(cursor.map(|cursor| ("page_token", cursor)));
        let mut body = self
            .read(&[resource], &pairs, Site::Other, context.timeout)
            .await?;
        // 空页可以不带列表键；后续令牌缺失才表示末页。
        let items = match body.get_mut(resource).map(Value::take) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items,
            Some(_) => return Err(ProviderError::Malformed),
        };
        let next = match body.get("next_page_token") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) if token(text) => Some(text.clone().into_bytes()),
            Some(_) => return Err(ProviderError::Malformed),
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
        if !KINDS.contains(&key.kind.as_str()) {
            return Err(ProviderError::NotFound);
        }
        if !(name(catalog) && name(schema) && name(&key.name)) {
            return Err(ProviderError::Malformed);
        }
        let full = format!("{catalog}.{schema}.{}", key.name);
        let body = self
            .read(&["tables", &full], &BROWSE, Site::Detail, context.timeout)
            .await?;
        if body["name"] != key.name.as_str() {
            return Err(ProviderError::Malformed);
        }
        match record::map(&key.namespace, &body)? {
            // 同名位置上是另一个对象：被探测的对象不在了。
            Mapped::Skipped => Err(ProviderError::NotFound),
            Mapped::Defective(_) => Err(ProviderError::Malformed),
            Mapped::Record(found) => {
                let same = found.kind == key.kind && (key.id.is_none() || found.id == key.id);
                if same {
                    Ok(found)
                } else {
                    Err(ProviderError::NotFound)
                }
            }
        }
    }
}

impl CatalogProvider for UnityProvider {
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
            let catalog = match parent {
                // 元存储下的目录由范围根给出，不提供枚举。
                None => return Err(ProviderError::Unsupported),
                Some([catalog]) if name(catalog) => catalog,
                Some([_]) => return Err(ProviderError::Malformed),
                Some([_, _]) => return Ok(empty()),
                Some(_) => return Err(ProviderError::NotFound),
            };
            let page = self
                .page(context, "schemas", &[("catalog_name", catalog)], cursor)
                .await?;
            let mut items = Vec::with_capacity(page.items.len());
            for schema in &page.items {
                let listed = schema["name"]
                    .as_str()
                    .filter(|text| name(text))
                    .ok_or(ProviderError::Malformed)?;
                if schema["catalog_name"] != catalog.as_str() {
                    return Err(ProviderError::Malformed);
                }
                items.push(listed.to_owned());
            }
            Ok(Page {
                items,
                next: page.next,
            })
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
            let filters = [("catalog_name", catalog.as_str()), ("schema_name", schema)];
            let page = self.page(context, "tables", &filters, cursor).await?;
            let mut items = Vec::with_capacity(page.items.len());
            for table in &page.items {
                match record::map(namespace, table)? {
                    Mapped::Skipped => {}
                    // 缺陷只隔离该对象：摘要让引擎去读详情，详情位置再报畸形。
                    Mapped::Record(found) | Mapped::Defective(found) => items.push(found),
                }
            }
            Ok(Page {
                items,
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
