WITH candidates AS (
    SELECT obj.workspace, obj.object_id, obj.local_name, obj.kind, allowed.history,
           ns.catalog_name, ns.schema_name,
           head.version AS latest, active.revision AS published
    FROM unnest($2::text[], $3::boolean[]) AS allowed(id, history)
    JOIN {names} obj ON obj.workspace=$1 AND obj.object_id=allowed.id::uuid
    JOIN metric.schemas ns USING (workspace, schema_id)
    CROSS JOIN LATERAL (
        SELECT version FROM metric.object_versions
        WHERE workspace=obj.workspace AND object_id=obj.object_id
        ORDER BY version DESC LIMIT 1
    ) head
    LEFT JOIN LATERAL (
        SELECT current_release.revision FROM (
            SELECT * FROM metric.publications
            WHERE workspace=obj.workspace AND object_id=obj.object_id
            ORDER BY publication DESC LIMIT 1
        ) current_release
        JOIN metric.bindings binding ON
            (binding.workspace,binding.source_object_id,binding.source_version,binding.version)
            =(current_release.workspace,current_release.source_object_id,current_release.source_version,current_release.binding_version)
        JOIN unnest($9::text[], $10::bigint[], $11::bigint[], $12::bytea[])
            AS deployed(source_id, source_version, version, fingerprint)
            ON deployed.source_id=current_release.source_id
            AND deployed.source_version=current_release.source_version
            AND deployed.version=binding.version AND deployed.fingerprint=binding.fingerprint
        WHERE NOT EXISTS (
            SELECT FROM metric.events event
            WHERE event.workspace=obj.workspace AND event.object_id=obj.object_id
              AND event.publication=current_release.publication
              AND event.action='revoke' AND event.outcome='accepted'
        )
    ) active ON obj.kind='METRIC_VIEW'
    WHERE ($15::text IS NULL OR ns.catalog_name=$15) AND ($16::text IS NULL OR ns.schema_name=$16)
      AND ($4::text IS NULL OR obj.kind=$4)
      AND ($5::text IS NULL OR obj.local_name=$5)
      AND ($6::text IS NULL OR obj.object_id=$6::text::uuid)
      AND (obj.local_name, obj.object_id) > ($7, $8::text::uuid)
      AND NOT EXISTS (
          SELECT FROM metric.retirements retired
          WHERE retired.workspace=obj.workspace AND retired.object_id=obj.object_id
      )
), visible AS (
SELECT object_id::text AS id, local_name, catalog_name, schema_name, candidates.kind, version,
    CASE WHEN candidates.kind='TABLE' AND version=latest THEN 'registered'
         WHEN version=published THEN 'published'
         WHEN version=latest THEN 'draft'
         ELSE 'historical' END AS status
FROM candidates JOIN metric.object_versions USING (workspace, object_id)
WHERE version=CASE WHEN history THEN coalesce($13::bigint,latest)
                   WHEN candidates.kind='TABLE' THEN latest ELSE published END
  AND ($13 IS NULL OR version=$13)
)
{projection} LIMIT $14
