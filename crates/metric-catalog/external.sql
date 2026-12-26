-- 059 外部目录同步的附加表。由库所有者在格式 5 上执行，可重复执行。
-- 版本标记最后写入；服务角色的授权在安装后单独授予，见 docs/operations.md。
BEGIN;
DO $$
BEGIN
    IF (SELECT version FROM metric.format) IS DISTINCT FROM 5 THEN
        RAISE EXCEPTION 'catalog format 5 required';
    END IF;
    IF to_regclass('metric.sync_format') IS NOT NULL THEN
        IF EXISTS (SELECT FROM metric.sync_format WHERE version <> 1) THEN
            RAISE EXCEPTION 'unknown sync format';
        END IF;
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS metric.provider_instances (
    workspace text NOT NULL,
    instance text NOT NULL CHECK (instance ~ '^[a-z_][a-z0-9_]{0,62}$'),
    generation bigint NOT NULL DEFAULT 0 CHECK (generation >= 0),
    config_digest bytea CHECK (config_digest IS NULL OR octet_length(config_digest) = 32),
    config text,
    enabled boolean NOT NULL DEFAULT false,
    last_seq bigint NOT NULL DEFAULT 0,
    current_run uuid,
    lease_epoch bigint NOT NULL DEFAULT 0,
    committed_seq bigint NOT NULL DEFAULT 0,
    committed_run uuid,
    committed_scan integer,
    committed_at timestamptz,
    watermark bytea CHECK (watermark IS NULL OR octet_length(watermark) <= 4096),
    last_full_seq bigint,
    last_full_at timestamptz,
    block_seq bigint NOT NULL DEFAULT 0,
    covered_block_seq bigint NOT NULL DEFAULT 0,
    event_seq bigint NOT NULL DEFAULT 0,
    last_ref bigint NOT NULL DEFAULT 0,
    drift bigint,
    PRIMARY KEY (workspace, instance),
    CHECK (committed_seq <= last_seq AND covered_block_seq <= block_seq)
);

CREATE TABLE IF NOT EXISTS metric.sync_runs (
    workspace text NOT NULL,
    instance text NOT NULL,
    run_id uuid NOT NULL,
    run_seq bigint NOT NULL CHECK (run_seq >= 1),
    actor text NOT NULL,
    request_key text NOT NULL CHECK (request_key ~ '^[A-Za-z0-9_-]{1,64}$'),
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    generation bigint NOT NULL,
    config_digest bytea NOT NULL CHECK (octet_length(config_digest) = 32),
    config text NOT NULL,
    state text NOT NULL CHECK (state IN ('running','completed','failed','cancelled','superseded')),
    category text,
    mode text NOT NULL DEFAULT 'full' CHECK (mode IN ('full','incremental')),
    phase text NOT NULL DEFAULT 'capabilities',
    scan_id integer NOT NULL DEFAULT 1,
    lease_epoch bigint NOT NULL,
    holder uuid NOT NULL,
    lease_until timestamptz NOT NULL,
    deadline timestamptz NOT NULL,
    inflight text,
    cursor bytea CHECK (cursor IS NULL OR octet_length(cursor) <= 4096),
    candidate bytea CHECK (candidate IS NULL OR octet_length(candidate) <= 4096),
    checkpoint text NOT NULL DEFAULT '{}' CHECK (octet_length(checkpoint) <= 8192),
    sealed_block_seq bigint,
    pages bigint NOT NULL DEFAULT 0,
    bytes bigint NOT NULL DEFAULT 0,
    objects bigint NOT NULL DEFAULT 0,
    duplicates bigint NOT NULL DEFAULT 0,
    probes bigint NOT NULL DEFAULT 0,
    details bigint NOT NULL DEFAULT 0,
    retries bigint NOT NULL DEFAULT 0,
    drift bigint,
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    finished_at timestamptz,
    PRIMARY KEY (workspace, instance, run_id),
    UNIQUE (workspace, instance, run_seq),
    UNIQUE (workspace, instance, actor, request_key),
    FOREIGN KEY (workspace, instance) REFERENCES metric.provider_instances,
    CHECK ((state = 'running') = (finished_at IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS sync_runs_running
    ON metric.sync_runs(workspace, instance) WHERE state = 'running';

-- 分行队列与游标摘要。kind=cursor 的行只用于同一扫描内的循环检测。
CREATE TABLE IF NOT EXISTS metric.sync_work (
    workspace text NOT NULL,
    instance text NOT NULL,
    run_id uuid NOT NULL,
    scan_id integer NOT NULL,
    kind text NOT NULL CHECK (kind IN ('namespace','objects','detail','probe','cursor')),
    position bigint NOT NULL CHECK (position >= 1),
    target text COLLATE "C" NOT NULL,
    name text,
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','done','denied')),
    epoch bigint NOT NULL,
    PRIMARY KEY (workspace, instance, run_id, scan_id, kind, position),
    UNIQUE (workspace, instance, run_id, scan_id, kind, target),
    FOREIGN KEY (workspace, instance, run_id) REFERENCES metric.sync_runs
);

-- 即时隔离。只追加；成功全量把已覆盖的序号纳入 covered_block_seq。
CREATE TABLE IF NOT EXISTS metric.sync_blocks (
    workspace text NOT NULL,
    instance text NOT NULL,
    block_seq bigint NOT NULL CHECK (block_seq >= 1),
    scope text NOT NULL CHECK (scope IN ('instance','prefix','identity')),
    target text COLLATE "C" NOT NULL,
    reason text NOT NULL,
    generation bigint NOT NULL,
    origin text NOT NULL,
    reset_missing boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, instance, block_seq),
    UNIQUE (workspace, instance, origin, scope, target, reason),
    FOREIGN KEY (workspace, instance) REFERENCES metric.provider_instances
);

-- 暂存载荷与已提交观测。被提交引用选中的行成为只读历史。
CREATE TABLE IF NOT EXISTS metric.external_observations (
    observation_id bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
    workspace text NOT NULL,
    instance text NOT NULL,
    run_id uuid NOT NULL,
    scan_id integer NOT NULL,
    identity text COLLATE "C" NOT NULL,
    namespace text COLLATE "C" NOT NULL,
    name text NOT NULL,
    outcome text NOT NULL CHECK (outcome IN ('seen','not_found','denied','unverified','deleted','malformed','replaced')),
    digest bytea CHECK (digest IS NULL OR octet_length(digest) = 32),
    payload text CHECK (payload IS NULL OR octet_length(payload) <= 262144),
    contract bytea CHECK (contract IS NULL OR octet_length(contract) = 32),
    partial boolean NOT NULL DEFAULT false,
    unknown text NOT NULL DEFAULT '',
    width integer NOT NULL DEFAULT 0,
    duplicates bigint NOT NULL DEFAULT 0,
    conflict boolean NOT NULL DEFAULT false,
    epoch bigint NOT NULL,
    observed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, instance, run_id, scan_id, identity),
    FOREIGN KEY (workspace, instance, run_id) REFERENCES metric.sync_runs,
    CHECK ((outcome = 'seen') = (digest IS NOT NULL AND payload IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS external_observations_name
    ON metric.external_observations(workspace, instance, run_id, scan_id, namespace, name);

-- 每个快照（作业、扫描号）一份完整引用索引。提交后不可改。
CREATE TABLE IF NOT EXISTS metric.external_refs (
    workspace text NOT NULL,
    instance text NOT NULL,
    run_id uuid NOT NULL,
    scan_id integer NOT NULL,
    ref_no bigint NOT NULL CHECK (ref_no >= 1),
    identity text COLLATE "C" NOT NULL,
    namespace text COLLATE "C" NOT NULL,
    name text NOT NULL,
    state text NOT NULL CHECK (state IN ('active','unverified','permission_denied','review',
        'absent','deleted','out_of_scope','identity_changed')),
    reason text,
    observation_id bigint REFERENCES metric.external_observations(observation_id),
    review_digest bytea CHECK (review_digest IS NULL OR octet_length(review_digest) = 32),
    missing_count integer NOT NULL DEFAULT 0 CHECK (missing_count BETWEEN 0 AND 2),
    last_missing_full_seq bigint,
    missing_generation bigint,
    tombstone boolean NOT NULL DEFAULT false,
    replaced boolean NOT NULL DEFAULT false,
    last_seen timestamptz,
    epoch bigint NOT NULL,
    PRIMARY KEY (workspace, instance, run_id, scan_id, ref_no),
    FOREIGN KEY (workspace, instance, run_id) REFERENCES metric.sync_runs
);
CREATE UNIQUE INDEX IF NOT EXISTS external_refs_current
    ON metric.external_refs(workspace, instance, run_id, scan_id, identity) WHERE NOT replaced;
CREATE INDEX IF NOT EXISTS external_refs_identity
    ON metric.external_refs(workspace, instance, run_id, scan_id, identity, ref_no);

-- 脱敏审计：只有动作、结果、类别和计数。
CREATE TABLE IF NOT EXISTS metric.sync_events (
    workspace text NOT NULL,
    instance text NOT NULL,
    event_seq bigint NOT NULL CHECK (event_seq >= 1),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    run_id uuid,
    actor text NOT NULL,
    action text NOT NULL,
    outcome text NOT NULL,
    category text,
    amount bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (workspace, instance, event_seq),
    FOREIGN KEY (workspace, instance) REFERENCES metric.provider_instances
);

CREATE TABLE IF NOT EXISTS metric.sync_format (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    version integer NOT NULL
);
INSERT INTO metric.sync_format (version) VALUES (1) ON CONFLICT DO NOTHING;
COMMIT;
