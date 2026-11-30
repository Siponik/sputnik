-- Read paths for bounded task and note lists. Requires PostgreSQL 15+.
-- Run after 0001_initial.sql. CREATE INDEX is transactional here; for a live,
-- populated deployment use a separate CONCURRENTLY migration instead.

-- Active board view: keyset (sort_key, id), without scanning archived tasks.
CREATE INDEX tasks_active_board_page_idx
    ON tasks(space_id, board_id, sort_key, id)
    WHERE deleted_at IS NULL AND status IN ('open', 'done');

-- Archived tasks are requested separately, newest first.
CREATE INDEX tasks_archive_page_idx
    ON tasks(space_id, board_id, updated_at DESC, id DESC)
    WHERE deleted_at IS NULL AND status = 'archived';

-- The "modified" filter across boards uses this order.
CREATE INDEX tasks_modified_page_idx
    ON tasks(space_id, updated_at DESC, id DESC)
    WHERE deleted_at IS NULL AND status IN ('open', 'done');

-- Folder contents and the "modified" filter for notes.
CREATE INDEX notes_folder_page_idx
    ON notes(space_id, folder_id, sort_key, id)
    WHERE deleted_at IS NULL AND folder_id IS NOT NULL;
-- PostgreSQL does not preserve the desired pathkey through folder_id IS NULL
-- with the combined index; root notes need their own ordered access path.
CREATE INDEX notes_root_page_idx
    ON notes(space_id, sort_key, id)
    WHERE deleted_at IS NULL AND folder_id IS NULL;
CREATE INDEX notes_modified_page_idx
    ON notes(space_id, updated_at DESC, id DESC)
    WHERE deleted_at IS NULL;
DROP INDEX notes_folder_order_idx;

-- Old revisions are paged by version rather than loaded with every note.
CREATE INDEX note_revisions_page_idx
    ON note_revisions(space_id, note_id, version DESC);
