-- 059 外部目录同步附加表的离线清理。由库所有者在同步服务停止后执行，可重复执行。
-- 不能放在事务块里：每批最多 500 行，逐批提交。
--
-- 只处理终态已满 7 天的作业与满 90 天的审计事件：
--   任务队列、未被提交索引选中的暂存观测、未成为提交快照的候选索引、检查点内容。
-- 始终保留：作业行（幂等键与终态摘要）、每个成功作业的最终快照及其指向的观测、
--   全部隔离行、实例行。运行中的作业整体跳过。服务角色没有删除权，不能执行本脚本。
CREATE INDEX IF NOT EXISTS external_refs_cleanup
    ON metric.external_refs(observation_id);

DO $$
DECLARE
    affected bigint;
    total bigint;
BEGIN
    total := 0;
    LOOP
        DELETE FROM metric.sync_work w
        WHERE w.ctid IN (
            SELECT w.ctid FROM metric.sync_work w
            JOIN metric.sync_runs r USING (workspace, instance, run_id)
            WHERE r.state <> 'running'
              AND r.finished_at <= clock_timestamp() - interval '7 days'
            LIMIT 500);
        GET DIAGNOSTICS affected = ROW_COUNT;
        COMMIT;
        EXIT WHEN affected = 0;
        total := total + affected;
        RAISE NOTICE 'cleanup batch sync_work %', affected;
    END LOOP;
    RAISE NOTICE 'cleanup total sync_work %', total;

    -- 候选索引：失败、取消、被替代作业的全部扫描，以及成功作业中被废弃的扫描。
    total := 0;
    LOOP
        DELETE FROM metric.external_refs f
        WHERE f.ctid IN (
            SELECT f.ctid FROM metric.external_refs f
            JOIN metric.sync_runs r USING (workspace, instance, run_id)
            WHERE r.state <> 'running'
              AND r.finished_at <= clock_timestamp() - interval '7 days'
              AND (r.state <> 'completed' OR f.scan_id <> r.scan_id)
            LIMIT 500);
        GET DIAGNOSTICS affected = ROW_COUNT;
        COMMIT;
        EXIT WHEN affected = 0;
        total := total + affected;
        RAISE NOTICE 'cleanup batch external_refs %', affected;
    END LOOP;
    RAISE NOTICE 'cleanup total external_refs %', total;

    -- 暂存观测：没有任何保留下来的引用指向它。
    total := 0;
    LOOP
        DELETE FROM metric.external_observations o
        WHERE o.ctid IN (
            SELECT o.ctid FROM metric.external_observations o
            JOIN metric.sync_runs r USING (workspace, instance, run_id)
            WHERE r.state <> 'running'
              AND r.finished_at <= clock_timestamp() - interval '7 days'
              AND NOT EXISTS (SELECT FROM metric.external_refs f
                  WHERE f.observation_id = o.observation_id)
            LIMIT 500);
        GET DIAGNOSTICS affected = ROW_COUNT;
        COMMIT;
        EXIT WHEN affected = 0;
        total := total + affected;
        RAISE NOTICE 'cleanup batch external_observations %', affected;
    END LOOP;
    RAISE NOTICE 'cleanup total external_observations %', total;

    -- 检查点内容：游标、候选水位与进度不再有用，作业行本身保留。
    total := 0;
    LOOP
        UPDATE metric.sync_runs r
        SET checkpoint = '{}', cursor = NULL, candidate = NULL
        WHERE r.ctid IN (
            SELECT r.ctid FROM metric.sync_runs r
            WHERE r.state <> 'running'
              AND r.finished_at <= clock_timestamp() - interval '7 days'
              AND (r.checkpoint <> '{}' OR r.cursor IS NOT NULL OR r.candidate IS NOT NULL)
            LIMIT 500);
        GET DIAGNOSTICS affected = ROW_COUNT;
        COMMIT;
        EXIT WHEN affected = 0;
        total := total + affected;
        RAISE NOTICE 'cleanup batch sync_runs %', affected;
    END LOOP;
    RAISE NOTICE 'cleanup total sync_runs %', total;

    total := 0;
    LOOP
        DELETE FROM metric.sync_events e
        WHERE e.ctid IN (
            SELECT e.ctid FROM metric.sync_events e
            WHERE e.created_at <= clock_timestamp() - interval '90 days'
            LIMIT 500);
        GET DIAGNOSTICS affected = ROW_COUNT;
        COMMIT;
        EXIT WHEN affected = 0;
        total := total + affected;
        RAISE NOTICE 'cleanup batch sync_events %', affected;
    END LOOP;
    RAISE NOTICE 'cleanup total sync_events %', total;
END $$;

DROP INDEX IF EXISTS metric.external_refs_cleanup;
