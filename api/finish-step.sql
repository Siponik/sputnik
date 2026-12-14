-- Bind project, task, position, authenticated user, expected revision, server timestamp.
UPDATE steps SET completed_at=?6
WHERE project_id=?1 AND task_id=?2 AND position=?3 AND assignee=?4
  AND completed_at IS NULL
  AND EXISTS (SELECT 1 FROM members WHERE project_id=?1 AND user_id=?4 AND role IN ('owner','editor'))
  AND EXISTS (SELECT 1 FROM tasks WHERE project_id=?1 AND id=?2 AND revision=?5 AND completed_at IS NULL)
  AND NOT EXISTS (SELECT 1 FROM steps WHERE project_id=?1 AND task_id=?2 AND position<?3 AND completed_at IS NULL)
RETURNING position;
