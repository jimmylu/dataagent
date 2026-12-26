BEGIN;
ALTER TABLE metric.format DROP CONSTRAINT format_version_check;
UPDATE metric.format SET version=3 WHERE version=2;
ALTER TABLE metric.format ADD CHECK (version=3);
ALTER TABLE metric.completions DROP CONSTRAINT completions_outcome_check;
ALTER TABLE metric.completions ADD CHECK (outcome IN ('success','failed','unconfirmed','cancelled'));

CREATE TABLE metric.events (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    workspace text NOT NULL,
    actor text NOT NULL,
    action text NOT NULL,
    outcome text NOT NULL,
    duration_ms bigint NOT NULL DEFAULT
        greatest(0, (extract(epoch FROM clock_timestamp()-transaction_timestamp())*1000)::bigint),
    name text COLLATE "C",
    revision bigint,
    publication bigint,
    source_id text,
    source_version bigint,
    binding_version bigint,
    query_id text,
    reason text
);
CREATE INDEX recent_events ON metric.events(workspace,created_at DESC,event_id);
CREATE UNIQUE INDEX revoked_publications ON metric.events(workspace,name,publication)
    WHERE action='revoke' AND outcome='accepted';
CREATE UNIQUE INDEX query_transitions ON metric.events(workspace,query_id,action)
    WHERE action IN ('run','cancel','recover') AND outcome='accepted';

CREATE FUNCTION metric.record_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME='revisions' THEN
        INSERT INTO metric.events(workspace,actor,action,outcome,name,revision)
        VALUES(NEW.workspace,NEW.actor,CASE WHEN NEW.is_create THEN 'create' ELSE 'save' END,
               'success',NEW.name,NEW.revision);
    ELSIF TG_TABLE_NAME='publications' THEN
        INSERT INTO metric.events(workspace,actor,action,outcome,name,revision,publication,
            source_id,source_version,binding_version)
        VALUES(NEW.workspace,NEW.actor,CASE WHEN NEW.rollback_to IS NULL THEN 'publish' ELSE 'rollback' END,
               'success',NEW.name,NEW.revision,NEW.publication,NEW.source_id,NEW.source_version,NEW.binding_version);
    ELSE
        INSERT INTO metric.events(workspace,actor,action,outcome,name,revision,publication,
            source_id,source_version,binding_version,query_id,duration_ms)
        SELECT a.workspace,a.actor,CASE WHEN c.outcome IS NULL THEN 'admit' ELSE 'complete' END,
            coalesce(c.outcome,'success'),a.name,p.revision,a.publication,p.source_id,p.source_version,
            p.binding_version,a.query_id,
            greatest(0,(extract(epoch FROM clock_timestamp()-
                CASE WHEN c.outcome IS NULL THEN transaction_timestamp() ELSE a.created_at END)*1000)::bigint)
        FROM metric.admissions a JOIN metric.publications p USING(workspace,name,publication)
        LEFT JOIN metric.completions c USING(workspace,query_id)
        WHERE a.workspace=NEW.workspace AND a.query_id=NEW.query_id;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER revision_event AFTER INSERT ON metric.revisions
    FOR EACH ROW EXECUTE FUNCTION metric.record_change();
CREATE TRIGGER publication_event AFTER INSERT ON metric.publications
    FOR EACH ROW EXECUTE FUNCTION metric.record_change();
CREATE TRIGGER admission_event AFTER INSERT ON metric.admissions
    FOR EACH ROW EXECUTE FUNCTION metric.record_change();
CREATE TRIGGER completion_event AFTER INSERT ON metric.completions
    FOR EACH ROW EXECUTE FUNCTION metric.record_change();

CREATE VIEW metric.query_state AS
SELECT a.workspace,a.query_id,a.actor,a.name,a.publication,p.revision,p.source_id,
    p.source_version,p.binding_version,
    CASE WHEN reviewed.event_id IS NOT NULL THEN 'reviewed'
         WHEN c.outcome='unconfirmed' THEN 'pending_review'
         WHEN c.outcome IS NOT NULL THEN c.outcome
         WHEN cancelled.event_id IS NOT NULL OR revoked.event_id IS NOT NULL THEN 'cancelling'
         WHEN running.event_id IS NOT NULL THEN 'running'
         ELSE 'admitted' END AS state
FROM metric.admissions a JOIN metric.publications p USING(workspace,name,publication)
LEFT JOIN metric.completions c USING(workspace,query_id)
LEFT JOIN metric.events reviewed ON reviewed.workspace=a.workspace AND reviewed.query_id=a.query_id
    AND reviewed.action='recover' AND reviewed.outcome='accepted'
LEFT JOIN metric.events cancelled ON cancelled.workspace=a.workspace AND cancelled.query_id=a.query_id
    AND cancelled.action='cancel' AND cancelled.outcome='accepted'
LEFT JOIN metric.events running ON running.workspace=a.workspace AND running.query_id=a.query_id
    AND running.action='run' AND running.outcome='accepted'
LEFT JOIN metric.events revoked ON revoked.workspace=a.workspace AND revoked.name=a.name
    AND revoked.publication=a.publication AND revoked.action='revoke' AND revoked.outcome='accepted';
COMMIT;
