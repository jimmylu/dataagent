BEGIN;
CREATE SCHEMA metric;
CREATE TABLE metric.format (
    version integer PRIMARY KEY CHECK (version = 2)
);
INSERT INTO metric.format VALUES (2);
CREATE TABLE metric.source_versions (
    workspace text NOT NULL,
    source_id text NOT NULL,
    version bigint NOT NULL CHECK (version > 0),
    table_contract text NOT NULL,
    PRIMARY KEY (workspace, source_id, version)
);
CREATE TABLE metric.revisions (
    workspace text NOT NULL,
    name text COLLATE "C" NOT NULL,
    revision bigint NOT NULL CHECK (revision > 0),
    actor text NOT NULL,
    is_create boolean NOT NULL CHECK (is_create = (revision = 1)),
    request_key text NOT NULL,
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    snapshot text NOT NULL CHECK (octet_length(snapshot) <= 262144),
    checksum bytea NOT NULL CHECK (octet_length(checksum) = 32),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, name, revision),
    UNIQUE (workspace, actor, is_create, request_key)
);
CREATE INDEX revisions_sources ON metric.revisions USING gin
    ((snapshot::jsonb -> 'sources') jsonb_path_ops);
COMMIT;
