-- One task belongs to one source list. Other boards store placements only.
CREATE TABLE projects (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL
);
CREATE TABLE members (
    project_id TEXT NOT NULL REFERENCES projects(id),
    user_id TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner','editor','viewer')),
    PRIMARY KEY (project_id,user_id)
);
CREATE INDEX member_projects ON members(user_id);
CREATE TABLE lists (
    project_id TEXT NOT NULL REFERENCES projects(id),
    id TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('board','pipeline','stickers','list')),
    PRIMARY KEY (project_id,id)
);
CREATE TABLE tasks (
    project_id TEXT NOT NULL,
    id TEXT NOT NULL,
    source_list TEXT NOT NULL,
    title TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    completed_at INTEGER,
    PRIMARY KEY (project_id,id),
    FOREIGN KEY (project_id,source_list) REFERENCES lists(project_id,id)
);
CREATE INDEX list_tasks ON tasks(project_id,source_list);
CREATE TABLE placements (
    project_id TEXT NOT NULL,
    list_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    column_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    PRIMARY KEY (project_id,list_id,task_id),
    FOREIGN KEY (project_id,list_id) REFERENCES lists(project_id,id),
    FOREIGN KEY (project_id,task_id) REFERENCES tasks(project_id,id)
);
CREATE INDEX task_placements ON placements(project_id,task_id);
-- The first unfinished step is active. Its assignee owns the current work.
CREATE TABLE steps (
    project_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    title TEXT NOT NULL,
    discipline TEXT NOT NULL,
    assignee TEXT,
    completed_at INTEGER,
    PRIMARY KEY (project_id,task_id,position),
    FOREIGN KEY (project_id,task_id) REFERENCES tasks(project_id,id),
    FOREIGN KEY (project_id,assignee) REFERENCES members(project_id,user_id)
);
CREATE INDEX open_steps ON steps(project_id,task_id,position) WHERE completed_at IS NULL;
CREATE VIEW active_steps AS
SELECT s.* FROM steps s
WHERE s.completed_at IS NULL AND s.position = (
    SELECT min(position) FROM steps
    WHERE project_id=s.project_id AND task_id=s.task_id AND completed_at IS NULL
);
CREATE TABLE handoffs (
    project_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    position INTEGER NOT NULL,
    actor TEXT NOT NULL,
    finished_at INTEGER NOT NULL,
    PRIMARY KEY (project_id,task_id,revision),
    FOREIGN KEY (project_id,task_id,position) REFERENCES steps(project_id,task_id,position)
);
-- One conditional UPDATE advances the task and records history atomically.
CREATE TRIGGER finish_step AFTER UPDATE OF completed_at ON steps
WHEN OLD.completed_at IS NULL AND NEW.completed_at IS NOT NULL
BEGIN
    UPDATE tasks SET revision=revision+1,
        completed_at=CASE WHEN NOT EXISTS (
            SELECT 1 FROM steps WHERE project_id=NEW.project_id
              AND task_id=NEW.task_id AND completed_at IS NULL
        ) THEN NEW.completed_at END
    WHERE project_id=NEW.project_id AND id=NEW.task_id;
    INSERT INTO handoffs(project_id,task_id,revision,position,actor,finished_at)
    SELECT project_id,id,revision,NEW.position,NEW.assignee,NEW.completed_at
    FROM tasks WHERE project_id=NEW.project_id AND id=NEW.task_id;
END;
