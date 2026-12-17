use std::collections::BTreeMap;

use metric_compiler::contract::Table;
use tokio_postgres::GenericClient;

use crate::{Draft, Error, Session, snapshot::Reference, valid_id};

impl Session {
    pub(super) async fn registered_tables(
        &self,
        client: &impl GenericClient,
        draft: &Draft,
    ) -> Result<BTreeMap<String, Table>, Error> {
        self.principal.authorize(&draft.sources)?;
        let mut tables = BTreeMap::new();
        for source in draft.sources.iter().filter(|source| valid_id(&source.id)) {
            let table = self.registered_table(client, source).await?;
            if tables.insert(source.id.clone(), table).is_some() {
                return Err(Error::Invalid);
            }
        }
        Ok(tables)
    }

    pub(super) async fn registered_table(
        &self,
        client: &impl GenericClient,
        source: &Reference,
    ) -> Result<Table, Error> {
        if !self.directory.registry {
            return Err(Error::NotFound);
        }
        let parts = source
            .relation
            .as_deref()
            .unwrap_or("local.default")
            .split('.')
            .collect::<Vec<_>>();
        let [catalog, schema, rest @ ..] = parts.as_slice() else {
            return Err(Error::Invalid);
        };
        let sql = format!(
            "SELECT jsonb_build_object(
                'name',obj.local_name,
                'columns',(SELECT jsonb_agg(jsonb_build_object(
                     'name',field->'name','type',field->'type','nullable',field->'nullable'
                 ) ORDER BY pos) FROM jsonb_array_elements(s.table_contract::jsonb->'columns')
                     WITH ORDINALITY AS fields(field,pos))
             )::text
             FROM {} obj JOIN metric.schemas ns USING(workspace,schema_id)
             JOIN metric.object_versions v USING(workspace,object_id)
             JOIN metric.source_versions s USING(workspace,source_id,version)
             WHERE obj.workspace=$1 AND obj.object_id=$2::text::uuid AND v.version=$3
               AND obj.kind='TABLE' AND ns.catalog_name=$4 AND ns.schema_name=$5
               AND ($6::text IS NULL OR obj.local_name=$6)
               AND sha256(convert_to(s.table_contract,'UTF8'))=v.digest",
            self.directory.named_objects()
        );
        let row = client
            .query_opt(
                &sql,
                &[
                    &self.principal.workspace,
                    &source.id,
                    &source.version,
                    catalog,
                    schema,
                    &rest.first().copied(),
                ],
            )
            .await?
            .ok_or(Error::NotFound)?;
        let mut table: Table = serde_json::from_str(row.try_get(0)?).map_err(|_| Error::Model)?;
        if let Some(relation) = &source.relation {
            table.name.clone_from(relation);
        }
        Ok(table)
    }
}
