BEGIN;
DO $$
BEGIN
    IF (SELECT version FROM metric.format) IS DISTINCT FROM 5 THEN
        RAISE EXCEPTION 'catalog format 5 required';
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS metric.object_aliases (
    workspace text NOT NULL,
    catalog_name text NOT NULL CHECK (catalog_name ~ '^[a-z_][a-z0-9_]{0,62}$'),
    schema_name text NOT NULL CHECK (schema_name ~ '^[a-z_][a-z0-9_]{0,62}$'),
    local_name text COLLATE "C" NOT NULL CHECK (local_name ~ '^[a-z_][a-z0-9_]{0,62}$'),
    object_id uuid NOT NULL,
    PRIMARY KEY (workspace,catalog_name,schema_name,local_name),
    FOREIGN KEY (workspace,catalog_name,schema_name) REFERENCES metric.schemas(workspace,catalog_name,schema_name),
    FOREIGN KEY (workspace,object_id) REFERENCES metric.objects,
    CHECK ((catalog_name,schema_name) <> ('local','default'))
);
CREATE INDEX IF NOT EXISTS alias_target ON metric.object_aliases(workspace,object_id);

CREATE OR REPLACE VIEW metric.named_objects AS
    SELECT obj.workspace,obj.schema_id,obj.object_id,obj.local_name,obj.kind,obj.legacy_key
    FROM metric.objects obj JOIN metric.schemas ns USING(workspace,schema_id)
    WHERE ns.catalog_name='local' AND ns.schema_name='default'
    UNION ALL
    SELECT entry.workspace,ns.schema_id,entry.object_id,entry.local_name,obj.kind,obj.legacy_key
    FROM metric.object_aliases entry
    JOIN metric.schemas ns USING(workspace,catalog_name,schema_name)
    JOIN metric.objects obj USING(workspace,object_id);
COMMIT;
