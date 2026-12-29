-- Shared profile symbols are independent of board revisions and editor rights.
CREATE TABLE workspace_avatars (
  email TEXT PRIMARY KEY NOT NULL,
  avatar TEXT NOT NULL CHECK(length(avatar) BETWEEN 1 AND 5)
);
CREATE INDEX workspace_members_by_space ON workspace_access(workspace,email);
