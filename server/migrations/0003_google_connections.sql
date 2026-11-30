-- Optional Google sign-in and separately consented data connections.
-- Apply after 0002_read_paths.sql.

CREATE TABLE oauth_identities (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL,
    email_at_link citext,
    linked_at timestamptz NOT NULL DEFAULT now(),
    last_login_at timestamptz,
    UNIQUE (provider, provider_subject),
    UNIQUE (user_id, provider, provider_subject)
);
CREATE INDEX oauth_identities_user_idx ON oauth_identities(user_id);

-- Refresh tokens are encrypted by the API using a key outside PostgreSQL.
-- Access tokens are short lived and need not be persisted here.
CREATE TABLE external_connections (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    user_id uuid NOT NULL,
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL,
    granted_scopes text[] NOT NULL DEFAULT '{}',
    refresh_token_ciphertext bytea,
    token_key_id text,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'reauthorization_required', 'revoked')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    UNIQUE (space_id, provider, provider_subject),
    UNIQUE (space_id, id),
    CHECK ((refresh_token_ciphertext IS NULL) = (token_key_id IS NULL)),
    FOREIGN KEY (space_id, user_id) REFERENCES space_members(space_id, user_id)
);
CREATE INDEX external_connections_user_idx ON external_connections(user_id, status);

CREATE TABLE external_sync_state (
    connection_id uuid NOT NULL REFERENCES external_connections(id) ON DELETE CASCADE,
    resource_kind text NOT NULL CHECK (resource_kind IN ('tasks', 'calendar', 'drive')),
    remote_cursor_ciphertext bytea,
    cursor_key_id text,
    last_success_at timestamptz,
    last_error text,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (connection_id, resource_kind),
    CHECK ((remote_cursor_ciphertext IS NULL) = (cursor_key_id IS NULL))
);

-- Maps an imported/synced Google object to one Sputnik object. The API
-- validates entity_kind/entity_id against the corresponding space table.
CREATE TABLE external_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    connection_id uuid NOT NULL,
    resource_kind text NOT NULL CHECK (resource_kind IN ('tasks', 'calendar', 'drive')),
    remote_id text NOT NULL,
    entity_kind text NOT NULL,
    entity_id uuid NOT NULL,
    remote_etag text,
    last_imported_hash bytea CHECK (last_imported_hash IS NULL OR octet_length(last_imported_hash) = 32),
    last_synced_at timestamptz,
    UNIQUE (connection_id, resource_kind, remote_id),
    UNIQUE (connection_id, entity_kind, entity_id),
    FOREIGN KEY (space_id, connection_id) REFERENCES external_connections(space_id, id) ON DELETE CASCADE
);
CREATE INDEX external_items_entity_idx ON external_items(space_id, entity_kind, entity_id);

ALTER TABLE import_runs ADD COLUMN connection_id uuid;
ALTER TABLE import_runs ADD CONSTRAINT import_runs_connection_fk
    FOREIGN KEY (space_id, connection_id) REFERENCES external_connections(space_id, id);
