BEGIN;
DO $$
BEGIN
    IF (SELECT version FROM metric.format) IS DISTINCT FROM 5 THEN
        RAISE EXCEPTION 'catalog format 5 required';
    END IF;
END $$;
CREATE TABLE IF NOT EXISTS metric.table_observations (
    workspace text NOT NULL,
    actor text NOT NULL,
    request_key text NOT NULL,
    request_hash bytea NOT NULL CHECK (octet_length(request_hash)=32),
    source_id text NOT NULL,
    version bigint NOT NULL,
    observed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, actor, request_key),
    FOREIGN KEY (workspace, source_id, version) REFERENCES metric.source_versions
);
CREATE INDEX IF NOT EXISTS table_observations_version
    ON metric.table_observations(workspace,source_id,version);
COMMIT;
