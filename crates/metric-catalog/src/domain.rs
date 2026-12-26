use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use uuid::Uuid;

use crate::{Error, valid_name};

fn segment(value: &str) -> Result<Arc<str>, Error> {
    valid_name(value)
        .then(|| Arc::from(value))
        .ok_or(Error::Invalid)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ObjectName {
    workspace: Arc<str>,
    catalog: Arc<str>,
    schema: Arc<str>,
    local_name: Arc<str>,
}

impl ObjectName {
    pub fn legacy(workspace: &str, name: &str) -> Result<Self, Error> {
        Namespace::new(workspace)?.resolve(&["local", "default", name])
    }

    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    pub fn catalog(&self) -> &str {
        &self.catalog
    }

    pub fn schema(&self) -> &str {
        &self.schema
    }

    pub fn local_name(&self) -> &str {
        &self.local_name
    }
}

#[derive(Clone, Debug)]
pub struct Namespace {
    workspace: Arc<str>,
    catalog: Option<Arc<str>>,
    schema: Option<Arc<str>>,
}

impl Namespace {
    pub fn new(workspace: &str) -> Result<Self, Error> {
        Ok(Self {
            workspace: segment(workspace)?,
            catalog: None,
            schema: None,
        })
    }

    pub fn select_catalog(&mut self, catalog: &str) -> Result<(), Error> {
        self.catalog = Some(segment(catalog)?);
        self.schema = None;
        Ok(())
    }

    pub fn select_schema(&mut self, schema: &str) -> Result<(), Error> {
        self.catalog.as_ref().ok_or(Error::Invalid)?;
        self.schema = Some(segment(schema)?);
        Ok(())
    }

    pub fn resolve(&self, parts: &[&str]) -> Result<ObjectName, Error> {
        let (catalog, schema, name) = match parts {
            [name] => (
                self.catalog.clone().ok_or(Error::Invalid)?,
                self.schema.clone().ok_or(Error::Invalid)?,
                name,
            ),
            [schema, name] => (
                self.catalog.clone().ok_or(Error::Invalid)?,
                segment(schema)?,
                name,
            ),
            [catalog, schema, name] => (segment(catalog)?, segment(schema)?, name),
            _ => return Err(Error::Invalid),
        };
        Ok(ObjectName {
            workspace: Arc::clone(&self.workspace),
            catalog,
            schema,
            local_name: segment(name)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Table,
    MetricView,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ObjectId {
    workspace: Arc<str>,
    uuid: Uuid,
}

impl ObjectId {
    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    pub fn uuid(&self) -> Uuid {
        self.uuid
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogObject {
    name: ObjectName,
    id: ObjectId,
    kind: ObjectKind,
}

impl CatalogObject {
    pub fn new(name: ObjectName, uuid: Uuid, kind: ObjectKind) -> Result<Self, Error> {
        if uuid.is_nil() {
            return Err(Error::Invalid);
        }
        let id = ObjectId {
            workspace: Arc::clone(&name.workspace),
            uuid,
        };
        Ok(Self { name, id, kind })
    }

    pub fn name(&self) -> &ObjectName {
        &self.name
    }

    pub fn id(&self) -> &ObjectId {
        &self.id
    }

    pub fn kind(&self) -> ObjectKind {
        self.kind
    }

    pub fn version(&self, number: i64) -> Result<ObjectVersion, Error> {
        if number < 1 {
            return Err(Error::Invalid);
        }
        Ok(ObjectVersion {
            id: self.id.clone(),
            kind: self.kind,
            number,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectVersion {
    id: ObjectId,
    kind: ObjectKind,
    number: i64,
}

impl ObjectVersion {
    pub fn id(&self) -> &ObjectId {
        &self.id
    }

    pub fn number(&self) -> i64 {
        self.number
    }

    pub fn field(&self, role: FieldRole, ordinal: u32) -> Result<FieldId, Error> {
        match (self.kind, role) {
            (ObjectKind::Table, FieldRole::Column)
            | (ObjectKind::MetricView, FieldRole::Dimension | FieldRole::Measure) => Ok(FieldId {
                version: self.clone(),
                role,
                ordinal,
            }),
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRole {
    Column,
    Dimension,
    Measure,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldId {
    version: ObjectVersion,
    role: FieldRole,
    ordinal: u32,
}

impl FieldId {
    pub fn version(&self) -> &ObjectVersion {
        &self.version
    }

    pub fn role(&self) -> FieldRole {
        self.role
    }

    pub fn ordinal(&self) -> u32 {
        self.ordinal
    }
}

#[derive(Default)]
pub struct ObjectIndex {
    objects: BTreeMap<ObjectName, CatalogObject>,
    ids: BTreeSet<ObjectId>,
}

impl ObjectIndex {
    pub fn insert(&mut self, object: CatalogObject) -> Result<(), Error> {
        let Entry::Vacant(slot) = self.objects.entry(object.name.clone()) else {
            return Err(Error::Conflict);
        };
        if !self.ids.insert(object.id.clone()) {
            return Err(Error::Conflict);
        }
        slot.insert(object);
        Ok(())
    }

    pub fn lookup(&self, name: &ObjectName, kind: ObjectKind) -> Result<&CatalogObject, Error> {
        self.objects
            .get(name)
            .filter(|object| object.kind == kind)
            .ok_or(Error::NotFound)
    }
}
