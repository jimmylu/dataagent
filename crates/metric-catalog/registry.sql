CREATE TABLE metric.catalogs (
    workspace text NOT NULL,
    catalog_name text NOT NULL,
    PRIMARY KEY (workspace,catalog_name)
);
CREATE TABLE metric.schemas (
    workspace text NOT NULL,
    catalog_name text NOT NULL,
    schema_name text NOT NULL,
    schema_id uuid NOT NULL DEFAULT gen_random_uuid(),
    PRIMARY KEY (workspace,schema_id),
    UNIQUE (workspace,catalog_name,schema_name),
    FOREIGN KEY (workspace,catalog_name) REFERENCES metric.catalogs
);
CREATE TABLE metric.objects (
    workspace text NOT NULL,
    schema_id uuid NOT NULL,
    object_id uuid NOT NULL DEFAULT gen_random_uuid(),
    local_name text COLLATE "C" NOT NULL CHECK (local_name ~ '^[a-z_][a-z0-9_]{0,62}$'),
    kind text NOT NULL CHECK (kind IN ('TABLE','METRIC_VIEW')),
    legacy_key text NOT NULL CHECK (legacy_key ~ '^[a-z_][a-z0-9_]{0,62}$'),
    registered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace,object_id),
    UNIQUE (workspace,schema_id,local_name),
    UNIQUE (workspace,kind,legacy_key),
    UNIQUE (workspace,object_id,kind,legacy_key),
    FOREIGN KEY (workspace,schema_id) REFERENCES metric.schemas,
    CHECK (kind='TABLE' OR local_name=legacy_key)
);
CREATE TABLE metric.object_versions (
    workspace text NOT NULL,
    object_id uuid NOT NULL,
    version bigint NOT NULL CHECK (version>0),
    kind text NOT NULL,
    legacy_key text NOT NULL,
    source_id text GENERATED ALWAYS AS (CASE WHEN kind='TABLE' THEN legacy_key END) STORED,
    name text GENERATED ALWAYS AS (CASE WHEN kind='METRIC_VIEW' THEN legacy_key END) STORED,
    digest bytea NOT NULL CHECK (octet_length(digest)=32),
    encoding integer NOT NULL DEFAULT 1 CHECK (encoding=1),
    actor text,
    registered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace,object_id,version),
    UNIQUE (workspace,source_id,version),
    UNIQUE (workspace,name,version),
    FOREIGN KEY (workspace,object_id,kind,legacy_key)
        REFERENCES metric.objects(workspace,object_id,kind,legacy_key),
    FOREIGN KEY (workspace,source_id,version) REFERENCES metric.source_versions,
    FOREIGN KEY (workspace,name,version) REFERENCES metric.revisions
);
CREATE TABLE metric.object_fields (
    workspace text NOT NULL,
    object_id uuid NOT NULL,
    version bigint NOT NULL,
    role text NOT NULL CHECK (role IN ('COLUMN','DIMENSION','MEASURE')),
    ordinal integer NOT NULL CHECK (ordinal>=0),
    field_name text NOT NULL,
    data_type text NOT NULL,
    nullable boolean NOT NULL,
    PRIMARY KEY (workspace,object_id,version,role,ordinal),
    FOREIGN KEY (workspace,object_id,version) REFERENCES metric.object_versions
);
CREATE TABLE metric.dependencies (
    workspace text NOT NULL,
    object_id uuid NOT NULL,
    version bigint NOT NULL,
    edge text NOT NULL CHECK (edge IN ('source','declared')),
    ordinal integer NOT NULL,
    upstream_id uuid NOT NULL,
    upstream_version bigint NOT NULL,
    source_object_id uuid GENERATED ALWAYS AS (CASE WHEN edge='source' THEN upstream_id END) STORED,
    PRIMARY KEY (workspace,object_id,version,edge,ordinal),
    UNIQUE (workspace,object_id,version,source_object_id,upstream_version),
    FOREIGN KEY (workspace,object_id,version) REFERENCES metric.object_versions,
    FOREIGN KEY (workspace,upstream_id,upstream_version) REFERENCES metric.object_versions
);
CREATE INDEX dependency_consumers ON metric.dependencies(workspace,upstream_id,upstream_version);

CREATE FUNCTION metric.register_version(
    tenant text, category text, old_key text, local_key text, number bigint,
    checksum bytea, author text
) RETURNS uuid LANGUAGE plpgsql AS $$
DECLARE
    identity_id uuid;
BEGIN
    INSERT INTO metric.catalogs VALUES (tenant,'local') ON CONFLICT DO NOTHING;
    INSERT INTO metric.schemas(workspace,catalog_name,schema_name)
        VALUES (tenant,'local','default') ON CONFLICT DO NOTHING;
    INSERT INTO metric.objects(workspace,schema_id,kind,legacy_key,local_name)
        SELECT tenant,schema_id,category,old_key,local_key FROM metric.schemas
        WHERE workspace=tenant AND catalog_name='local' AND schema_name='default'
        ON CONFLICT DO NOTHING;
    SELECT object_id INTO identity_id FROM metric.objects
        WHERE workspace=tenant AND kind=category AND legacy_key=old_key AND local_name=local_key;
    IF identity_id IS NULL THEN
        RAISE EXCEPTION 'catalog identity conflict' USING ERRCODE='MV053';
    END IF;
    INSERT INTO metric.object_versions(workspace,object_id,version,kind,legacy_key,digest,actor)
        VALUES (tenant,identity_id,number,category,old_key,checksum,author);
    RETURN identity_id;
END $$;

CREATE FUNCTION metric.register_source(body metric.source_versions) RETURNS void LANGUAGE plpgsql AS $$
DECLARE
    identity_id uuid;
BEGIN
    identity_id := metric.register_version(body.workspace,'TABLE',body.source_id,
        body.table_contract::jsonb->>'name',body.version,sha256(convert_to(body.table_contract,'UTF8')),NULL);
    INSERT INTO metric.object_fields
        SELECT body.workspace,identity_id,body.version,'COLUMN',position-1,
            field->>'name',field->>'type',(field->>'nullable')::boolean
        FROM jsonb_array_elements(body.table_contract::jsonb->'columns') WITH ORDINALITY AS fields(field,position);
END $$;

SELECT metric.register_source(body) FROM metric.source_versions body;
SELECT metric.register_version(workspace,'METRIC_VIEW',name,name,revision,checksum,actor)
    FROM metric.revisions;

ALTER TABLE metric.revisions ADD FOREIGN KEY (workspace,name,revision)
    REFERENCES metric.object_versions(workspace,name,version) DEFERRABLE INITIALLY DEFERRED;
ALTER TABLE metric.source_versions ADD FOREIGN KEY (workspace,source_id,version)
    REFERENCES metric.object_versions(workspace,source_id,version) DEFERRABLE INITIALLY DEFERRED;

CREATE FUNCTION metric.register_body() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME='revisions' THEN
        PERFORM metric.register_version(NEW.workspace,'METRIC_VIEW',NEW.name,NEW.name,
            NEW.revision,NEW.checksum,NEW.actor);
    ELSE
        PERFORM metric.register_source(NEW);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER register_revision AFTER INSERT ON metric.revisions
    FOR EACH ROW EXECUTE FUNCTION metric.register_body();
CREATE TRIGGER register_source AFTER INSERT ON metric.source_versions
    FOR EACH ROW EXECUTE FUNCTION metric.register_body();
