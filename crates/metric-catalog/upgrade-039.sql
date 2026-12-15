BEGIN;
LOCK TABLE metric.format, metric.revisions IN ACCESS EXCLUSIVE MODE;
ALTER TABLE metric.format DROP CONSTRAINT format_version_check;
UPDATE metric.format SET version = 2 WHERE version = 1;
ALTER TABLE metric.format ADD CHECK (version = 2);
CREATE INDEX revisions_sources ON metric.revisions USING gin
    ((snapshot::jsonb -> 'sources') jsonb_path_ops);
COMMIT;
