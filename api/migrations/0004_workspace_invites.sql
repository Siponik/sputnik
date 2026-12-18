-- Only the hash is stored. The plaintext code is returned once to its creator.
CREATE TABLE IF NOT EXISTS workspace_invites(
 digest TEXT PRIMARY KEY NOT NULL,
 workspace TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
 role TEXT NOT NULL CHECK(role IN ('viewer','editor')),
 expires INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS invite_expiry ON workspace_invites(expires);
