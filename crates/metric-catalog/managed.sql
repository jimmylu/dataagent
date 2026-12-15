BEGIN;
CREATE TABLE metric.bindings (
    workspace text NOT NULL,
    source_id text NOT NULL,
    source_version bigint NOT NULL,
    version bigint NOT NULL CHECK (version > 0),
    fingerprint bytea NOT NULL CHECK (octet_length(fingerprint) = 32),
    PRIMARY KEY (workspace, source_id, source_version, version),
    FOREIGN KEY (workspace, source_id, source_version)
        REFERENCES metric.source_versions (workspace, source_id, version)
);
CREATE TABLE metric.publications (
    workspace text NOT NULL,
    name text COLLATE "C" NOT NULL,
    publication bigint NOT NULL CHECK (publication > 0),
    revision bigint NOT NULL,
    source_id text NOT NULL,
    source_version bigint NOT NULL,
    binding_version bigint NOT NULL,
    actor text NOT NULL,
    rollback_to bigint CHECK (rollback_to < publication),
    reason text CHECK ((reason IS NULL) = (rollback_to IS NULL)),
    reviewed boolean NOT NULL,
    removed_queries text[] NOT NULL,
    request_key text NOT NULL,
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, name, publication),
    FOREIGN KEY (workspace, name, revision) REFERENCES metric.revisions,
    FOREIGN KEY (workspace, name, rollback_to) REFERENCES metric.publications,
    FOREIGN KEY (workspace, source_id, source_version, binding_version) REFERENCES metric.bindings
);
CREATE UNIQUE INDEX publication_requests ON metric.publications
    (workspace, actor, (rollback_to IS NOT NULL), request_key);
CREATE TABLE metric.admissions (
    workspace text NOT NULL,
    query_id text NOT NULL,
    actor text NOT NULL,
    name text COLLATE "C" NOT NULL,
    publication bigint NOT NULL,
    query_name text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, query_id),
    FOREIGN KEY (workspace, name, publication) REFERENCES metric.publications
);
CREATE TABLE metric.completions (
    workspace text NOT NULL,
    query_id text NOT NULL,
    outcome text NOT NULL CHECK (outcome IN ('success','failed','unconfirmed')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace, query_id),
    FOREIGN KEY (workspace, query_id) REFERENCES metric.admissions
);
COMMIT;
