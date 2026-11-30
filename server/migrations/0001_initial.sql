-- Sputnik server data model v1. Requires PostgreSQL 15+.
-- Apply as one transaction with the migration runner. Application writes must
-- also append change_events in the same transaction.
CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS citext;

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email citext NOT NULL UNIQUE,
    display_name text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    email_verified_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE password_credentials (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    password_hash text NOT NULL,
    hash_version integer NOT NULL DEFAULT 1 CHECK (hash_version > 0),
    changed_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE devices (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name text NOT NULL DEFAULT '',
    last_seen_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, id)
);

CREATE TABLE sessions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    device_id uuid NOT NULL,
    refresh_token_hash bytea NOT NULL UNIQUE CHECK (octet_length(refresh_token_hash) = 32),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    FOREIGN KEY (user_id, device_id) REFERENCES devices(user_id, id) ON DELETE CASCADE
);
CREATE INDEX sessions_user_active_idx ON sessions(user_id, expires_at) WHERE revoked_at IS NULL;

CREATE TABLE password_reset_tokens (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE spaces (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('personal', 'team')),
    name text NOT NULL,
    owner_user_id uuid NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);
CREATE UNIQUE INDEX one_personal_space_per_user ON spaces(owner_user_id)
    WHERE kind = 'personal' AND deleted_at IS NULL;

CREATE TABLE space_members (
    space_id uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users(id),
    role text NOT NULL CHECK (role IN ('owner', 'admin', 'editor', 'viewer')),
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'removed')),
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, user_id)
);

CREATE TABLE space_invites (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    email citext NOT NULL,
    role text NOT NULL CHECK (role IN ('admin', 'editor', 'viewer')),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    invited_by uuid NOT NULL REFERENCES users(id),
    expires_at timestamptz NOT NULL,
    accepted_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE spheres (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    name text NOT NULL,
    color text,
    sort_key numeric NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id)
);

CREATE TABLE board_templates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    name text NOT NULL,
    view_kind text NOT NULL CHECK (view_kind IN ('list', 'kanban', 'pipe', 'stickers')),
    definition jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(definition) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id)
);

CREATE TABLE boards (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    sphere_id uuid,
    template_id uuid,
    name text NOT NULL,
    view_kind text NOT NULL DEFAULT 'list' CHECK (view_kind IN ('list', 'kanban', 'pipe', 'stickers')),
    sort_key numeric NOT NULL DEFAULT 0,
    settings jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(settings) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, sphere_id) REFERENCES spheres(space_id, id),
    FOREIGN KEY (space_id, template_id) REFERENCES board_templates(space_id, id)
);

CREATE TABLE board_columns (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    board_id uuid NOT NULL,
    name text NOT NULL,
    color text,
    sort_key numeric NOT NULL DEFAULT 0,
    is_done boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    UNIQUE (space_id, board_id, id),
    FOREIGN KEY (space_id, board_id) REFERENCES boards(space_id, id)
);

CREATE TABLE tasks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    board_id uuid NOT NULL,
    column_id uuid,
    parent_id uuid,
    title text NOT NULL,
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'archived')),
    priority smallint NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 4),
    assignee_user_id uuid,
    due_at timestamptz,
    planned_start_at timestamptz,
    planned_end_at timestamptz,
    completed_at timestamptz,
    recurrence jsonb CHECK (recurrence IS NULL OR jsonb_typeof(recurrence) = 'object'),
    custom_fields jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(custom_fields) = 'object'),
    sort_key numeric NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_by uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    UNIQUE (space_id, board_id, id),
    CHECK (parent_id IS NULL OR parent_id <> id),
    FOREIGN KEY (space_id, board_id) REFERENCES boards(space_id, id),
    FOREIGN KEY (space_id, board_id, column_id) REFERENCES board_columns(space_id, board_id, id),
    FOREIGN KEY (space_id, board_id, parent_id) REFERENCES tasks(space_id, board_id, id),
    FOREIGN KEY (space_id, assignee_user_id) REFERENCES space_members(space_id, user_id)
);
CREATE INDEX tasks_board_order_idx ON tasks(space_id, board_id, sort_key) WHERE deleted_at IS NULL;
CREATE INDEX tasks_due_idx ON tasks(space_id, due_at) WHERE deleted_at IS NULL AND due_at IS NOT NULL;
CREATE INDEX tasks_assignee_idx ON tasks(space_id, assignee_user_id) WHERE deleted_at IS NULL;

CREATE TABLE task_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    task_id uuid NOT NULL,
    actor_user_id uuid REFERENCES users(id),
    action text NOT NULL,
    old_value jsonb,
    new_value jsonb,
    occurred_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (space_id, task_id) REFERENCES tasks(space_id, id)
);
CREATE INDEX task_history_task_idx ON task_history(space_id, task_id, occurred_at DESC);

CREATE TABLE task_time_entries (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    task_id uuid NOT NULL,
    user_id uuid NOT NULL,
    started_at timestamptz NOT NULL,
    ended_at timestamptz,
    note text NOT NULL DEFAULT '',
    CHECK (ended_at IS NULL OR ended_at > started_at),
    FOREIGN KEY (space_id, task_id) REFERENCES tasks(space_id, id),
    FOREIGN KEY (space_id, user_id) REFERENCES space_members(space_id, user_id)
);

CREATE TABLE task_comments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    task_id uuid NOT NULL,
    author_user_id uuid NOT NULL REFERENCES users(id),
    body text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    FOREIGN KEY (space_id, task_id) REFERENCES tasks(space_id, id)
);

CREATE TABLE habits (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    source_task_id uuid,
    title text NOT NULL,
    schedule jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(schedule) = 'object'),
    goal jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(goal) = 'object'),
    timezone text NOT NULL DEFAULT 'UTC',
    sort_key numeric NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, source_task_id) REFERENCES tasks(space_id, id)
);

CREATE TABLE habit_marks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    habit_id uuid NOT NULL,
    day date NOT NULL,
    state text NOT NULL CHECK (state IN ('done', 'skipped')),
    value numeric,
    note text NOT NULL DEFAULT '',
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (habit_id, day),
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, habit_id) REFERENCES habits(space_id, id)
);

CREATE TABLE calendars (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    name text NOT NULL,
    color text,
    timezone text NOT NULL DEFAULT 'UTC',
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id)
);

CREATE TABLE calendar_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    calendar_id uuid NOT NULL,
    title text NOT NULL,
    description text NOT NULL DEFAULT '',
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    timezone text NOT NULL DEFAULT 'UTC',
    all_day boolean NOT NULL DEFAULT false,
    recurrence jsonb CHECK (recurrence IS NULL OR jsonb_typeof(recurrence) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CHECK (ends_at > starts_at),
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, calendar_id) REFERENCES calendars(space_id, id)
);
CREATE INDEX calendar_events_range_idx ON calendar_events(space_id, starts_at, ends_at) WHERE deleted_at IS NULL;

CREATE TABLE event_attendees (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    event_id uuid NOT NULL,
    user_id uuid REFERENCES users(id),
    email citext NOT NULL,
    response text NOT NULL DEFAULT 'pending' CHECK (response IN ('pending', 'accepted', 'declined')),
    UNIQUE (event_id, email),
    FOREIGN KEY (space_id, event_id) REFERENCES calendar_events(space_id, id)
);

CREATE TABLE reminders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    user_id uuid NOT NULL,
    task_id uuid,
    event_id uuid,
    habit_id uuid,
    remind_at timestamptz NOT NULL,
    delivered_at timestamptz,
    CHECK (num_nonnulls(task_id, event_id, habit_id) = 1),
    FOREIGN KEY (space_id, user_id) REFERENCES space_members(space_id, user_id),
    FOREIGN KEY (space_id, task_id) REFERENCES tasks(space_id, id),
    FOREIGN KEY (space_id, event_id) REFERENCES calendar_events(space_id, id),
    FOREIGN KEY (space_id, habit_id) REFERENCES habits(space_id, id)
);
CREATE INDEX reminders_pending_idx ON reminders(remind_at) WHERE delivered_at IS NULL;

CREATE TABLE note_folders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    parent_id uuid,
    name text NOT NULL,
    sort_key numeric NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    CHECK (parent_id IS NULL OR parent_id <> id),
    FOREIGN KEY (space_id, parent_id) REFERENCES note_folders(space_id, id)
);
CREATE UNIQUE INDEX note_folder_name_idx ON note_folders(space_id, parent_id, name) NULLS NOT DISTINCT
    WHERE deleted_at IS NULL;

CREATE TABLE notes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    folder_id uuid,
    title text NOT NULL,
    body_markdown text NOT NULL DEFAULT '',
    properties jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(properties) = 'object'),
    sort_key numeric NOT NULL DEFAULT 0,
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_by uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, folder_id) REFERENCES note_folders(space_id, id)
);
CREATE INDEX notes_folder_order_idx ON notes(space_id, folder_id, sort_key) WHERE deleted_at IS NULL;

CREATE TABLE note_revisions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    note_id uuid NOT NULL,
    version bigint NOT NULL CHECK (version > 0),
    title text NOT NULL,
    body_markdown text NOT NULL,
    properties jsonb NOT NULL DEFAULT '{}'::jsonb,
    actor_user_id uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (note_id, version),
    FOREIGN KEY (space_id, note_id) REFERENCES notes(space_id, id)
);

CREATE TABLE note_links (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    source_note_id uuid NOT NULL,
    target_note_id uuid NOT NULL,
    label text NOT NULL DEFAULT '',
    UNIQUE (source_note_id, target_note_id, label),
    FOREIGN KEY (space_id, source_note_id) REFERENCES notes(space_id, id),
    FOREIGN KEY (space_id, target_note_id) REFERENCES notes(space_id, id)
);

CREATE TABLE canvases (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    folder_id uuid,
    title text NOT NULL,
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(metadata) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, folder_id) REFERENCES note_folders(space_id, id)
);

CREATE TABLE canvas_nodes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    canvas_id uuid NOT NULL,
    external_id text NOT NULL,
    kind text NOT NULL,
    x numeric NOT NULL,
    y numeric NOT NULL,
    width numeric NOT NULL CHECK (width > 0),
    height numeric NOT NULL CHECK (height > 0),
    note_id uuid,
    asset_id uuid,
    data jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(data) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    UNIQUE (space_id, canvas_id, external_id),
    FOREIGN KEY (space_id, canvas_id) REFERENCES canvases(space_id, id),
    FOREIGN KEY (space_id, note_id) REFERENCES notes(space_id, id)
);

CREATE TABLE canvas_edges (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    canvas_id uuid NOT NULL,
    external_id text NOT NULL,
    from_node_id text NOT NULL,
    to_node_id text NOT NULL,
    data jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(data) = 'object'),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    deleted_at timestamptz,
    UNIQUE (space_id, id),
    UNIQUE (space_id, canvas_id, external_id),
    FOREIGN KEY (space_id, canvas_id) REFERENCES canvases(space_id, id),
    FOREIGN KEY (space_id, canvas_id, from_node_id) REFERENCES canvas_nodes(space_id, canvas_id, external_id),
    FOREIGN KEY (space_id, canvas_id, to_node_id) REFERENCES canvas_nodes(space_id, canvas_id, external_id)
);

CREATE TABLE assets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    object_key text NOT NULL UNIQUE,
    original_name text NOT NULL,
    media_type text NOT NULL,
    byte_size bigint NOT NULL CHECK (byte_size >= 0),
    sha256 bytea CHECK (sha256 IS NULL OR octet_length(sha256) = 32),
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'ready', 'rejected')),
    uploaded_by uuid NOT NULL REFERENCES users(id),
    version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    ready_at timestamptz,
    deleted_at timestamptz,
    UNIQUE (space_id, id)
);
ALTER TABLE canvas_nodes ADD CONSTRAINT canvas_nodes_asset_fk
    FOREIGN KEY (space_id, asset_id) REFERENCES assets(space_id, id);

CREATE TABLE asset_uploads (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    asset_id uuid NOT NULL,
    requested_by uuid NOT NULL REFERENCES users(id),
    expires_at timestamptz NOT NULL,
    completed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (space_id, asset_id) REFERENCES assets(space_id, id)
);

CREATE TABLE asset_links (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    asset_id uuid NOT NULL,
    note_id uuid,
    task_id uuid,
    canvas_id uuid,
    event_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (num_nonnulls(note_id, task_id, canvas_id, event_id) = 1),
    FOREIGN KEY (space_id, asset_id) REFERENCES assets(space_id, id),
    FOREIGN KEY (space_id, note_id) REFERENCES notes(space_id, id),
    FOREIGN KEY (space_id, task_id) REFERENCES tasks(space_id, id),
    FOREIGN KEY (space_id, canvas_id) REFERENCES canvases(space_id, id),
    FOREIGN KEY (space_id, event_id) REFERENCES calendar_events(space_id, id)
);
CREATE INDEX asset_links_asset_idx ON asset_links(space_id, asset_id);

CREATE TABLE user_settings (
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key text NOT NULL,
    value jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, key)
);

CREATE TABLE space_settings (
    space_id uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key text NOT NULL,
    value jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, key)
);

CREATE TABLE notifications (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL,
    user_id uuid NOT NULL,
    kind text NOT NULL,
    payload jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(payload) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    read_at timestamptz,
    FOREIGN KEY (space_id, user_id) REFERENCES space_members(space_id, user_id)
);
CREATE INDEX notifications_unread_idx ON notifications(user_id, created_at DESC) WHERE read_at IS NULL;

-- Writers lock this row with UPDATE ... RETURNING next_seq. The lock is held
-- through commit, so a client cursor never passes an uncommitted event.
CREATE TABLE space_change_counters (
    space_id uuid PRIMARY KEY REFERENCES spaces(id),
    next_seq bigint NOT NULL DEFAULT 1 CHECK (next_seq > 0)
);

CREATE FUNCTION create_space_change_counter() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO space_change_counters (space_id) VALUES (NEW.id);
    RETURN NEW;
END;
$$;
CREATE TRIGGER spaces_change_counter_after_insert
    AFTER INSERT ON spaces FOR EACH ROW EXECUTE FUNCTION create_space_change_counter();

CREATE TABLE change_events (
    seq bigint NOT NULL CHECK (seq > 0),
    space_id uuid NOT NULL REFERENCES spaces(id),
    entity_type text NOT NULL,
    entity_id uuid NOT NULL,
    operation text NOT NULL CHECK (operation IN ('create', 'update', 'delete')),
    entity_version bigint NOT NULL CHECK (entity_version > 0),
    actor_user_id uuid REFERENCES users(id),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(payload) = 'object'),
    occurred_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, seq)
);

CREATE TABLE client_mutations (
    user_id uuid NOT NULL,
    device_id uuid NOT NULL,
    mutation_id uuid NOT NULL,
    space_id uuid NOT NULL REFERENCES spaces(id),
    response jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, device_id, mutation_id),
    FOREIGN KEY (user_id, device_id) REFERENCES devices(user_id, id)
);
CREATE INDEX client_mutations_created_idx ON client_mutations(created_at);

CREATE TABLE import_runs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    space_id uuid NOT NULL REFERENCES spaces(id),
    provider text NOT NULL,
    started_by uuid NOT NULL REFERENCES users(id),
    status text NOT NULL CHECK (status IN ('running', 'completed', 'failed')),
    summary jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(summary) = 'object'),
    started_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    UNIQUE (space_id, id)
);

CREATE TABLE legacy_ids (
    space_id uuid NOT NULL REFERENCES spaces(id),
    provider text NOT NULL,
    entity_kind text NOT NULL,
    external_id text NOT NULL,
    entity_id uuid NOT NULL,
    import_run_id uuid,
    PRIMARY KEY (space_id, provider, entity_kind, external_id),
    FOREIGN KEY (space_id, import_run_id) REFERENCES import_runs(space_id, id)
);
