CREATE FUNCTION metric.legacy_id(tenant text, category text, old_key text)
RETURNS uuid LANGUAGE sql STABLE STRICT AS $$
    SELECT object_id FROM metric.objects
    WHERE workspace=tenant AND kind=category AND legacy_key=old_key
$$;

ALTER TABLE metric.bindings ADD COLUMN source_object_id uuid;
UPDATE metric.bindings SET source_object_id=metric.legacy_id(workspace,'TABLE',source_id);
ALTER TABLE metric.bindings ALTER COLUMN source_object_id SET NOT NULL,
    ADD UNIQUE(workspace,source_object_id,source_version,version),
    ADD FOREIGN KEY(workspace,source_object_id,source_version) REFERENCES metric.object_versions;

ALTER TABLE metric.publications ADD COLUMN object_id uuid, ADD COLUMN source_object_id uuid;
UPDATE metric.publications SET object_id=metric.legacy_id(workspace,'METRIC_VIEW',name),
    source_object_id=metric.legacy_id(workspace,'TABLE',source_id);
ALTER TABLE metric.publications ALTER COLUMN object_id SET NOT NULL,
    ALTER COLUMN source_object_id SET NOT NULL,
    ADD UNIQUE(workspace,object_id,publication),
    ADD FOREIGN KEY(workspace,object_id,revision) REFERENCES metric.object_versions,
    ADD FOREIGN KEY(workspace,object_id,revision,source_object_id,source_version)
        REFERENCES metric.dependencies(workspace,object_id,version,source_object_id,upstream_version),
    ADD FOREIGN KEY(workspace,object_id,rollback_to)
        REFERENCES metric.publications(workspace,object_id,publication),
    ADD FOREIGN KEY(workspace,source_object_id,source_version,binding_version)
        REFERENCES metric.bindings(workspace,source_object_id,source_version,version);

ALTER TABLE metric.admissions ADD COLUMN object_id uuid;
UPDATE metric.admissions SET object_id=metric.legacy_id(workspace,'METRIC_VIEW',name);
ALTER TABLE metric.admissions ALTER COLUMN object_id SET NOT NULL,
    ADD FOREIGN KEY(workspace,object_id,publication)
        REFERENCES metric.publications(workspace,object_id,publication);
ALTER TABLE metric.retirements ADD COLUMN object_id uuid;
UPDATE metric.retirements SET object_id=metric.legacy_id(workspace,'METRIC_VIEW',name);
ALTER TABLE metric.retirements ALTER COLUMN object_id SET NOT NULL,
    ADD UNIQUE(workspace,object_id),
    ADD FOREIGN KEY(workspace,object_id,revision) REFERENCES metric.object_versions;
ALTER TABLE metric.events ADD COLUMN object_id uuid;
UPDATE metric.events SET object_id=metric.legacy_id(workspace,'METRIC_VIEW',name) WHERE name IS NOT NULL;
ALTER TABLE metric.events ADD CHECK ((name IS NULL)=(object_id IS NULL)),
    ADD CHECK (action<>'revoke' OR outcome<>'accepted' OR (object_id IS NOT NULL AND publication IS NOT NULL)),
    ADD FOREIGN KEY(workspace,object_id,revision) REFERENCES metric.object_versions,
    ADD FOREIGN KEY(workspace,object_id,publication)
        REFERENCES metric.publications(workspace,object_id,publication);
CREATE UNIQUE INDEX revoked_objects ON metric.events(workspace,object_id,publication)
    WHERE action='revoke' AND outcome='accepted';

CREATE FUNCTION metric.identify_history() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME<>'bindings' THEN
        NEW.object_id := metric.legacy_id(NEW.workspace,'METRIC_VIEW',NEW.name);
    END IF;
    IF TG_TABLE_NAME IN ('bindings','publications') THEN
        NEW.source_object_id := metric.legacy_id(NEW.workspace,'TABLE',NEW.source_id);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER identify BEFORE INSERT ON metric.bindings
    FOR EACH ROW EXECUTE FUNCTION metric.identify_history();
CREATE TRIGGER identify BEFORE INSERT ON metric.publications
    FOR EACH ROW EXECUTE FUNCTION metric.identify_history();
CREATE TRIGGER identify BEFORE INSERT ON metric.admissions
    FOR EACH ROW EXECUTE FUNCTION metric.identify_history();
CREATE TRIGGER identify BEFORE INSERT ON metric.events
    FOR EACH ROW EXECUTE FUNCTION metric.identify_history();
CREATE TRIGGER identify BEFORE INSERT ON metric.retirements
    FOR EACH ROW EXECUTE FUNCTION metric.identify_history();

DO $$
BEGIN
    IF EXISTS (SELECT FROM metric.publications current_release
        JOIN metric.publications target ON target.workspace=current_release.workspace
            AND target.object_id=current_release.object_id AND target.publication=current_release.rollback_to
        WHERE (current_release.revision,current_release.source_object_id,current_release.source_version,current_release.binding_version)
            IS DISTINCT FROM (target.revision,target.source_object_id,target.source_version,target.binding_version)) THEN
        RAISE EXCEPTION 'publication mismatch';
    END IF;
END $$;

CREATE OR REPLACE VIEW metric.query_state AS
SELECT a.workspace,a.query_id,a.actor,a.name,a.publication,p.revision,p.source_id,
    p.source_version,p.binding_version,
    CASE WHEN reviewed.event_id IS NOT NULL THEN 'reviewed'
         WHEN c.outcome='unconfirmed' THEN 'pending_review'
         WHEN c.outcome IS NOT NULL THEN c.outcome
         WHEN cancelled.event_id IS NOT NULL OR revoked.event_id IS NOT NULL THEN 'cancelling'
         WHEN running.event_id IS NOT NULL THEN 'running'
         ELSE 'admitted' END AS state
FROM metric.admissions a JOIN metric.publications p USING(workspace,object_id,publication)
LEFT JOIN metric.completions c USING(workspace,query_id)
LEFT JOIN metric.events reviewed ON reviewed.workspace=a.workspace AND reviewed.query_id=a.query_id
    AND reviewed.action='recover' AND reviewed.outcome='accepted'
LEFT JOIN metric.events cancelled ON cancelled.workspace=a.workspace AND cancelled.query_id=a.query_id
    AND cancelled.action='cancel' AND cancelled.outcome='accepted'
LEFT JOIN metric.events running ON running.workspace=a.workspace AND running.query_id=a.query_id
    AND running.action='run' AND running.outcome='accepted'
LEFT JOIN metric.events revoked ON revoked.workspace=a.workspace AND revoked.object_id=a.object_id
    AND revoked.publication=a.publication AND revoked.action='revoke' AND revoked.outcome='accepted';

ALTER TABLE metric.format DROP CONSTRAINT format_version_check;
UPDATE metric.format SET version=5;
ALTER TABLE metric.format ADD CHECK (version=5);
