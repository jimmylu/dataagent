BEGIN;
SELECT pg_advisory_xact_lock(41001);
LOCK TABLE metric.format IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF (SELECT version FROM metric.format) IS DISTINCT FROM 3 THEN
        RAISE EXCEPTION 'expected metric format 3';
    END IF;
END $$;
CREATE TABLE metric.retirements (
    workspace text NOT NULL,
    name text COLLATE "C" NOT NULL,
    revision bigint NOT NULL,
    actor text NOT NULL,
    request_key text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace,name),
    UNIQUE (workspace,actor,request_key),
    FOREIGN KEY (workspace,name,revision) REFERENCES metric.revisions
);
ALTER TABLE metric.format DROP CONSTRAINT format_version_check;
UPDATE metric.format SET version=4;
ALTER TABLE metric.format ADD CHECK (version=4);
COMMIT;
