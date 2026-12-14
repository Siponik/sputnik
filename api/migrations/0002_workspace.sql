-- Isolated beta workspaces. One optimistic revision per small team.
CREATE TABLE cloud_sessions(
 digest TEXT PRIMARY KEY NOT NULL, email TEXT NOT NULL, expires INTEGER NOT NULL
);
CREATE INDEX session_expiry ON cloud_sessions(expires);
CREATE TABLE workspaces(
 id TEXT PRIMARY KEY NOT NULL, owner TEXT NOT NULL, rev INTEGER NOT NULL, body TEXT NOT NULL
);
CREATE INDEX workspace_owner ON workspaces(owner);
CREATE TABLE workspace_access(
 email TEXT NOT NULL, workspace TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
 PRIMARY KEY(email,workspace)
);
CREATE TABLE receipts(
 workspace TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE, request TEXT NOT NULL,
 rev INTEGER NOT NULL, actor TEXT NOT NULL, stamp INTEGER NOT NULL,
 PRIMARY KEY(workspace,request), UNIQUE(workspace,rev)
);
